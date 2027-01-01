//! Compilation: method calls written as statements (methods that rewrite their receiver).

use super::*;

impl Compiler<'_> {
    /// Statements with methods that update a variable (`xs.push(x)`, `xs.insert(i, x)`, `xs.remove(i)`, `xs.clear()`,
    /// `m.remove(k)`, `m.clear()`).
    pub(in crate::compile) fn method_stmt(
        &mut self,
        (module, name, path): (Option<&(String, Pos)>, &str, &[PathElem]),
        (method, method_pos): (&str, Pos),
        args: &[Expr],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) -> Option<Ty> {
        if let Some(t) = self.place_ty(module, name, path)
            && crate::compile::expr::fiber::handle_method(&t, method).is_some()
        {
            let recv = place_expr(module, name, path, pos);
            let outer = self.join_at.replace(method_pos);
            let (_, id) = self.method_expr(&recv, method, args, method_pos, false);
            self.join_at = outer;
            self.push_stmt(out, StmtKind::Eval(id), pos.line);
            return None;
        }
        // A type of the script may have a method of the same name (`deck.shuffle()`)
        if self
            .place_ty(module, name, path)
            .is_some_and(|t| !matches!(t, Ty::List(_) | Ty::Map(..) | Ty::Str))
        {
            let recv = place_expr(module, name, path, pos);
            let (_, id) = self.method_expr(&recv, method, args, method_pos, false);
            self.push_stmt(out, StmtKind::Eval(id), pos.line);
            return None;
        }
        if is_fiber_method(method) {
            // `xs.join(sep)` written as a statement: its value is not used
            let recv = place_expr(module, name, path, pos);
            let outer = self.join_at.replace(method_pos);
            let (_, id) = self.method_expr(&recv, method, args, method_pos, false);
            self.join_at = outer;
            self.push_stmt(out, StmtKind::Eval(id), pos.line);
            return None;
        }
        let unnamed = self.reject_named(method, args);
        let ranged;
        let args = match method {
            "drain" | "split_off" => {
                ranged = self.range_operands(method, &unnamed, method_pos)?;
                ranged.as_slice()
            }
            _ => unnamed.as_slice(),
        };
        if method == "retain" {
            self.retain_stmt((module, name, path), args, (method_pos, pos), out);
            return None;
        }
        if let Some(value_name) = in_place_value_method(method)
            && let Some(Ty::List(_)) = self.place_ty(module, name, path)
        {
            // `xs.sort()` is `xs = xs.sorted()`
            let fixed_path = self.fixed_path(path, out);
            let place = place_expr(module, name, &fixed_path, pos);
            let value = Expr::Method(
                Box::new(place),
                value_name.to_string(),
                args.to_vec(),
                method_pos,
                Sep::Dot,
            );
            let first = self.diags.len();
            self.assign((module, name, &fixed_path), AssignOp::Set, &value, pos, out);
            // Diagnostics name the method as written, not the one it is compiled to
            for d in &mut self.diags[first..] {
                for (_, arg) in &mut d.args {
                    if matches!(arg, DiagArg::Str(s) if s == value_name) {
                        *arg = DiagArg::Str(method.to_string());
                    }
                }
            }
            return None;
        }
        if method == "insert"
            && let Some(Ty::Map(k, v)) = self.place_ty(module, name, path)
        {
            let (_, id) = self.map_insert((module, name, path), (&k, &v), args, (method_pos, pos));
            self.push_stmt(out, StmtKind::Eval(id), pos.line);
            return None;
        }
        // An unknown method is reported before whether the place can be rewritten
        if let Some(ty) = self.place_ty(module, name, path)
            && !rewrites_receiver(&ty, method)
        {
            self.discard_exprs(args);
            self.error(
                method_pos,
                DiagCode::UnknownMethod,
                vec![("name", s(method)), ("type", s(&ty.name()))],
            );
            return None;
        }
        let Some(t) = self.target(module, name, path, pos) else {
            self.discard_exprs(args);
            return None;
        };
        let written: Vec<Option<i64>> = path
            .iter()
            .map(|p| match p {
                PathElem::Index(Expr::Int(n, ..), _) => Some(*n),
                _ => None,
            })
            .collect();
        self.log_place(&t, &written, name);
        if let PlaceRef::Local(slot) = t.place {
            self.mark_read(slot);
            let t = self.local_ty(slot);
            if self.holds_iter(&t) {
                self.fn_use(slot);
            }
        }
        let Some(ty) = t.ty.clone() else {
            self.discard_exprs(args);
            return None;
        };
        let (want, action, value): (Vec<Ty>, Action, Option<Ty>) = match (&ty, method) {
            (Ty::List(elem), "push") => (vec![(**elem).clone()], Action::Push, None),
            (Ty::List(elem), "insert") => (vec![Ty::Int, (**elem).clone()], Action::Insert, None),
            (Ty::List(elem), "remove") => (vec![Ty::Int], Action::Remove, Some((**elem).clone())),
            (Ty::Map(k, v), "remove") => (
                vec![(**k).clone()],
                Action::Remove,
                Some(Ty::Option(v.clone())),
            ),
            (Ty::List(_) | Ty::Map(..), "clear") => (Vec::new(), Action::Clear, None),
            (Ty::List(_), "shuffle") => (Vec::new(), Action::Shuffle, None),
            (Ty::List(_), "extend") => (vec![ty.clone()], Action::Extend, None),
            (Ty::List(_), "truncate") => (vec![Ty::Int], Action::Truncate, None),
            (Ty::List(_), "swap") => (vec![Ty::Int, Ty::Int], Action::Swap, None),
            (Ty::List(elem), "pop") => (Vec::new(), Action::Pop, Some(Ty::Option(elem.clone()))),
            (Ty::Str, "push_str") => (vec![Ty::Str], Action::PushStr, None),
            (Ty::Str, "push") => (vec![Ty::Char], Action::PushStr, None),
            (Ty::List(elem), "swap_remove") => {
                (vec![Ty::Int], Action::SwapRemove, Some((**elem).clone()))
            }
            (Ty::List(_), "drain" | "split_off") => {
                (vec![Ty::Int, Ty::Int], Action::Drain, Some(ty.clone()))
            }
            _ => {
                self.discard_exprs(args);
                self.error(
                    method_pos,
                    DiagCode::UnknownMethod,
                    vec![("name", s(method)), ("type", s(&ty.name()))],
                );
                return None;
            }
        };
        if want.len() != args.len() {
            self.discard_exprs(args);
            self.arg_count_error(method, want.len(), args.len(), method_pos);
            return None;
        }
        let mut operands = Vec::new();
        let room = t.steps.len() as u32 + self.ctx().places.depth(t.place) + 1;
        for (a, w) in args.iter().zip(&want) {
            let (got, id) = self.expr_ir(a, Some(w));
            self.expect_ty(a, got, w.clone());
            let (_, id) = self.depth_checked((Some(w.clone()), id), room);
            operands.push(id);
        }
        let kind = StmtKind::Mutate {
            place: t.place,
            path: t.steps,
            indices: t.indices,
            operands,
            action,
        };
        self.push_stmt(out, kind, pos.line);
        value
    }

    /// A built-in method that rewrites its receiver (`xs.push(x)`, `xs.pop()`, `m.remove(k)`, …) written in an expression: the
    /// update, then its removed value. `None` when it is not such a method on a place of a `list`, `map` or `str`.
    pub(in crate::compile) fn rewriting_method(
        &mut self,
        base: &Expr,
        name: &str,
        args: &[Expr],
        pos: Pos,
        want_value: bool,
    ) -> Option<Typed> {
        if !crate::syntax::ast::STATEMENT_METHODS.contains(&name) || is_fiber_method(name) {
            return None;
        }
        let (module, var, path) = place_of(base)?;
        if module.is_none() && !self.var_exists(&var) {
            return None;
        }
        if name == "insert"
            && let Some(Ty::Map(k, v)) = self.place_ty(module.as_ref(), &var, &path)
        {
            let unnamed = self.reject_named(name, args);
            return Some(self.map_insert(
                (module.as_ref(), &var, &path),
                (&k, &v),
                &unnamed,
                (pos, pos),
            ));
        }
        if !matches!(
            self.place_ty(module.as_ref(), &var, &path),
            None | Some(Ty::List(_) | Ty::Map(..) | Ty::Str)
        ) {
            return None;
        }
        let mut stmts = Vec::new();
        let ty = self.method_stmt(
            (module.as_ref(), &var, &path),
            (name, pos),
            args,
            pos,
            &mut stmts,
        );
        let line = pos.line;
        let unit =
            ty.is_none() && want_value && !stmts.is_empty() && !matches!(name, "pop" | "remove");
        if unit {
            self.warn(pos, DiagCode::CallWithoutValue, vec![("name", s(name))]);
        }
        let value = if ty.is_some() {
            self.node(ExprKind::Taken, line)
        } else {
            self.node(ExprKind::Const(Value::Unit), line)
        };
        let id = self.node(ExprKind::Block { stmts, value }, line);
        Some((if unit { Some(Ty::Unit) } else { ty }, id))
    }

    /// `@receiver.method(args)`: a method-form call as a statement (the value is discarded).
    pub(in crate::compile) fn method_call_stmt(
        &mut self,
        e: &Expr,
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        if let Expr::Turbofish(t) = e
            && self.turbofish_stmt(t, out)
        {
            return;
        }
        if matches!(e, Expr::Try(..)) {
            let (_, id) = self.rhs(e, None);
            self.push_stmt(out, StmtKind::Eval(id), pos.line);
            return;
        }
        let Expr::Method(base, name, args, mpos, sep) = e else {
            self.expr(e);
            self.error(pos, DiagCode::ExpectedCallAfterAt, vec![]);
            return;
        };
        // `@name.member(…)` where `name` is not a variable is the old way of writing `@name::member(…)`
        if let Expr::Name(head, hp) = base.as_ref()
            && !self.var_exists(head)
        {
            self.discard_exprs(args);
            self.legacy_dot(head, name, *hp);
            return;
        }
        if self.misused_sep(base, name, *sep, *mpos) {
            self.discard_exprs(args);
            return;
        }
        if crate::syntax::ast::STATEMENT_METHODS.contains(&name.as_str())
            && !is_fiber_method(name)
            && let Some((module, var, path)) = place_of(base)
            && (module.is_some() || self.var_exists(&var))
            && matches!(
                self.place_ty(module.as_ref(), &var, &path),
                None | Some(Ty::List(_) | Ty::Map(..) | Ty::Str)
            )
        {
            self.method_stmt(
                (module.as_ref(), &var, &path),
                (name, *mpos),
                args,
                pos,
                out,
            );
            return;
        }
        let outer = self.join_at.replace(*mpos);
        let (_, id) = self.method_expr(base, name, args, *mpos, false);
        self.join_at = outer;
        self.push_stmt(out, StmtKind::Eval(id), pos.line);
    }

    /// `target.retain(f)`: `target = target.filter(f)`, with the indices of the target evaluated once (into hidden local
    /// variables) before both.
    pub(super) fn retain_stmt(
        &mut self,
        (module, name, path): (Option<&(String, Pos)>, &str, &[PathElem]),
        args: &[Expr],
        (method_pos, pos): (Pos, Pos),
        out: &mut Vec<StmtId>,
    ) {
        let fixed_path = self.fixed_path(path, out);
        let place = place_expr(module, name, &fixed_path, pos);
        let filtered = match self.place_ty(module, name, &fixed_path) {
            Some(Ty::Map(k, v)) => {
                let Some(keep) = self.map_retain_fn(args, (&k, &v), (method_pos, pos), out) else {
                    return;
                };
                let method = |recv: Expr, name: &str, args: Vec<Expr>| {
                    Expr::Method(Box::new(recv), name.to_string(), args, method_pos, Sep::Dot)
                };
                let iter = method(place, "iter", Vec::new());
                method(method(iter, "filter", vec![keep]), "collect", Vec::new())
            }
            _ => Expr::Method(
                Box::new(place),
                "filter".to_string(),
                args.to_vec(),
                method_pos,
                Sep::Dot,
            ),
        };
        self.assign(
            (module, name, &fixed_path),
            AssignOp::Set,
            &filtered,
            pos,
            out,
        );
    }

    /// For `m.retain(f)` of a `map<K, V>`: stores `f` (a `fn(K, V) -> bool`) in a hidden local variable and returns the
    /// lambda `|kv| f(kv.0, kv.1)` that filters the pairs. `None` (after reporting) when the argument is wrong.
    fn map_retain_fn(
        &mut self,
        args: &[Expr],
        (k, v): (&Ty, &Ty),
        (method_pos, pos): (Pos, Pos),
        out: &mut Vec<StmtId>,
    ) -> Option<Expr> {
        if args.len() != 1 {
            self.discard_exprs(args);
            self.arg_count_error("retain", 1, args.len(), method_pos);
            return None;
        }
        let params = [k.clone(), v.clone()];
        let (_, f) = self.fn_arg(&args[0], &params, Some(&Ty::Bool));
        let fn_ty = Ty::Fn(params.into(), Shared::new(Ty::Bool));
        let hidden = self.bind_hidden("retain", fn_ty, f, pos.line, out);
        let pair = format!("{hidden}.kv");
        let part = |i: &str| {
            Expr::Field(
                Box::new(Expr::Name(pair.clone(), pos)),
                i.to_string(),
                pos,
                Sep::Dot,
            )
        };
        let call = Expr::CallValue(
            Box::new(Expr::Name(hidden, pos)),
            vec![part("0"), part("1")],
            pos,
        );
        Some(Expr::Lambda(Box::new(crate::syntax::ast::Lambda {
            params: vec![crate::syntax::ast::LambdaParam {
                name: pair,
                pos,
                mutable: None,
                ty: None,
                pat: None,
            }],
            ret: None,
            body: call,
            pos,
        })))
    }

    /// The path with its computed indices evaluated once, into hidden local variables (so that reading and then writing
    /// the place evaluates them once).
    pub(in crate::compile) fn fixed_path(
        &mut self,
        path: &[PathElem],
        out: &mut Vec<StmtId>,
    ) -> Vec<PathElem> {
        let mut fixed = Vec::new();
        for p in path {
            match p {
                PathElem::Index(e, ip) if !matches!(e, Expr::Int(..) | Expr::Name(..)) => {
                    let (t, id) = self.expr_ir(e, None);
                    let hidden = self.bind_hidden("idx", t.unwrap_or(Ty::Int), id, ip.line, out);
                    fixed.push(PathElem::Index(Expr::Name(hidden, *ip), *ip));
                }
                other => fixed.push(other.clone()),
            }
        }
        fixed
    }

    /// Stores `value` in a new hidden local variable that later expressions can name, and returns its name.
    pub(in crate::compile) fn bind_hidden(
        &mut self,
        what: &str,
        ty: Ty,
        value: ExprId,
        line: u32,
        out: &mut Vec<StmtId>,
    ) -> String {
        let slot = self.hidden_local(what, ty.clone());
        let st = StmtKind::Store {
            place: PlaceRef::Local(slot),
            value,
        };
        self.push_stmt(out, st, line);
        let hidden = self.ctx().locals[slot as usize].name.clone();
        self.ctx()
            .scopes
            .last_mut()
            .expect("スコープ")
            .insert(hidden.clone(), (slot, Some(ty)));
        hidden
    }

    /// `o.take()` and `o.replace(x)` of a place of type `Option<T>`: the old value, after the place is set to `None` or
    /// `Some(x)` (the indices of the place are evaluated first, then `x`). `None` when the receiver is not such a place.
    pub(in crate::compile) fn option_swap(
        &mut self,
        base: &Expr,
        name: &str,
        args: &[Expr],
        pos: Pos,
    ) -> Option<Typed> {
        let (module, var, path) = place_of(base)?;
        if module.is_none() && !self.var_exists(&var) {
            return None;
        }
        let Some(Ty::Option(inner)) = self.place_ty(module.as_ref(), &var, &path) else {
            return None;
        };
        let unnamed = self.reject_named(name, args);
        let args = unnamed.as_slice();
        let want = usize::from(name == "replace");
        if args.len() != want {
            self.discard_exprs(args);
            self.arg_count_error(name, want, args.len(), pos);
            return Some(self.failed());
        }
        let line = pos.line;
        let mut stmts = Vec::new();
        // The indices of the place come before the value, as in an assignment
        let fixed = self.fixed_path(&path, &mut stmts);
        let new = match args.first() {
            Some(x) => {
                let (got, id) = self.expr_ir(x, Some(&inner));
                self.expect_ty(x, got, (*inner).clone());
                let hidden = self.bind_hidden("replace", (*inner).clone(), id, line, &mut stmts);
                Expr::Some(Box::new(Expr::Name(hidden, pos)), pos)
            }
            None => Expr::None(pos),
        };
        let option = Ty::Option(inner);
        let (_, old) = self.expr_ir(&place_expr(module.as_ref(), &var, &fixed, pos), None);
        let old = self.bind_hidden("old", option.clone(), old, line, &mut stmts);
        self.assign(
            (module.as_ref(), &var, &fixed),
            AssignOp::Set,
            &new,
            pos,
            &mut stmts,
        );
        let (_, value) = self.expr_ir(&Expr::Name(old, pos), None);
        let id = self.node(ExprKind::Block { stmts, value }, line);
        Some((Some(option), id))
    }

    /// The methods of an iterator that advance a receiver that is a place (`it.next()`, `it.nth(n)`, `it.find(f)`,
    /// `it.position(f)`, `it.any(f)`, `it.all(f)`): the result, after the place is set to what follows the last element
    /// used. `None` when the receiver is not such a place.
    pub(in crate::compile) fn iter_step(
        &mut self,
        base: &Expr,
        name: &str,
        args: &[Expr],
        pos: Pos,
    ) -> Option<Typed> {
        use crate::base::ops::IterOp;
        if !matches!(name, "next" | "nth" | "find" | "position" | "any" | "all") {
            return None;
        }
        let (module, var, path) = place_of(base)?;
        if module.is_none() && !self.var_exists(&var) {
            return None;
        }
        let iter = self.place_ty(module.as_ref(), &var, &path)?;
        let elem = crate::compile::expr::iter::iter_elem(&iter)?.clone();
        let unnamed = self.reject_named(name, args);
        let args = unnamed.as_slice();
        let want = usize::from(name != "next");
        if args.len() != want {
            self.discard_exprs(args);
            self.arg_count_error(name, want, args.len(), pos);
            return Some(self.failed());
        }
        let line = pos.line;
        let mut stmts = Vec::new();
        let fixed = self.fixed_path(&path, &mut stmts);
        let (_, recv) = self.expr_ir(&place_expr(module.as_ref(), &var, &fixed, pos), None);
        let found = Ty::option(elem.clone());
        let (op, ty, extra) = match name {
            "next" => (IterOp::StepNext, found, Vec::new()),
            "nth" => {
                let (got, n) = self.expr_ir(&args[0], Some(&Ty::Int));
                self.expect_ty(&args[0], got, Ty::Int);
                (IterOp::StepNth, found, vec![n])
            }
            _ => {
                let (_, f) = self.fn_arg(&args[0], core::slice::from_ref(&elem), Some(&Ty::Bool));
                let (op, ty) = match name {
                    "find" => (IterOp::StepFind, found),
                    "position" => (IterOp::StepPosition, Ty::option(Ty::Int)),
                    "any" => (IterOp::StepAny, Ty::Bool),
                    _ => (IterOp::StepAll, Ty::Bool),
                };
                (op, ty, vec![f])
            }
        };
        let mut ids = vec![recv];
        ids.extend(extra);
        let step = self.iter_node(op, ids, pos);
        let pair = Ty::Tuple(vec![ty.clone(), iter].into());
        let hidden = self.bind_hidden("step", pair, step, line, &mut stmts);
        let part = |i: &str| {
            Expr::Field(
                Box::new(Expr::Name(hidden.clone(), pos)),
                i.to_string(),
                pos,
                Sep::Dot,
            )
        };
        self.assign(
            (module.as_ref(), &var, &fixed),
            AssignOp::Set,
            &part("1"),
            pos,
            &mut stmts,
        );
        let (_, value) = self.expr_ir(&part("0"), None);
        let id = self.node(ExprKind::Block { stmts, value }, line);
        Some((Some(ty), id))
    }

    /// `m.insert(k, v)` of a place of type `map<K, V>`: the old value (`m.get(k)`), after `m[k] = v`. The indices of the
    /// place, `k` and `v` are evaluated once, in that order.
    fn map_insert(
        &mut self,
        (module, name, path): (Option<&(String, Pos)>, &str, &[PathElem]),
        (k, v): (&Ty, &Ty),
        args: &[Expr],
        (method_pos, pos): (Pos, Pos),
    ) -> Typed {
        if args.len() != 2 {
            self.discard_exprs(args);
            self.arg_count_error("insert", 2, args.len(), method_pos);
            return self.failed();
        }
        let line = pos.line;
        let mut stmts = Vec::new();
        let fixed = self.fixed_path(path, &mut stmts);
        let mut hidden = Vec::new();
        for (a, (what, want)) in args.iter().zip([("key", k), ("value", v)]) {
            let (got, id) = self.expr_ir(a, Some(want));
            self.expect_ty(a, got, want.clone());
            hidden.push(self.bind_hidden(what, want.clone(), id, line, &mut stmts));
        }
        let key = Expr::Name(hidden[0].clone(), pos);
        let get = Expr::Method(
            Box::new(place_expr(module, name, &fixed, pos)),
            "get".to_string(),
            vec![key.clone()],
            method_pos,
            Sep::Dot,
        );
        let option = Ty::option(v.clone());
        let (_, old) = self.expr_ir(&get, None);
        let old = self.bind_hidden("old", option.clone(), old, line, &mut stmts);
        let mut at = fixed;
        at.push(PathElem::Index(key, pos));
        self.assign(
            (module, name, &at),
            AssignOp::Set,
            &Expr::Name(hidden[1].clone(), pos),
            pos,
            &mut stmts,
        );
        let (_, value) = self.expr_ir(&Expr::Name(old, pos), None);
        let id = self.node(ExprKind::Block { stmts, value }, line);
        (Some(option), id)
    }
}

/// The statement methods of fibers and channels (the others rewrite their receiver).
fn is_fiber_method(name: &str) -> bool {
    matches!(
        name,
        "join" | "join_next" | "cancel" | "send" | "try_send" | "close" | "recv"
    )
}

impl Compiler<'_> {
    /// The start and end operands of `xs.drain(range)` and `xs.split_off(i)` (an end not written is `i64::MAX`, the end
    /// of the list). `None` (reported) if the arguments do not fit.
    fn range_operands(&mut self, method: &str, args: &[Expr], pos: Pos) -> Option<Vec<Expr>> {
        let [arg] = args else {
            self.discard_exprs(args);
            self.arg_count_error(method, 1, args.len(), pos);
            return None;
        };
        let p = arg.pos();
        let end = |e: Option<&Expr>, inclusive: bool| match e {
            None => Expr::Int(i64::MAX, p, Default::default()),
            Some(e) if inclusive => Expr::Binary(
                crate::syntax::ast::BinOp::Add,
                Box::new(e.clone()),
                Box::new(Expr::Int(1, p, Default::default())),
                p,
            ),
            Some(e) => e.clone(),
        };
        Some(match (method, arg) {
            ("split_off", _) => vec![arg.clone(), end(None, false)],
            (_, Expr::Range(lo, hi, inclusive, _)) => {
                vec![(**lo).clone(), end(Some(hi), *inclusive)]
            }
            (_, Expr::OpenRange(lo, hi, inclusive, _)) => vec![
                lo.as_deref()
                    .cloned()
                    .unwrap_or(Expr::Int(0, p, Default::default())),
                end(hi.as_deref(), *inclusive),
            ],
            _ => {
                let (t, _) = self.expr_ir(arg, None);
                if let Some(t) = t {
                    self.type_mismatch(p, "Range", &t.name());
                }
                return None;
            }
        })
    }
}

/// Whether `method` is a built-in method that rewrites a receiver of type `ty` (the methods of the statement form).
fn rewrites_receiver(ty: &Ty, method: &str) -> bool {
    matches!(
        (ty, method),
        (
            Ty::List(_),
            "push"
                | "insert"
                | "remove"
                | "clear"
                | "shuffle"
                | "extend"
                | "truncate"
                | "swap"
                | "sort"
                | "sort_unstable"
                | "sort_by"
                | "sort_by_key"
                | "reverse"
                | "dedup"
                | "pop"
                | "swap_remove"
                | "drain"
                | "split_off"
        ) | (Ty::Map(..), "remove" | "clear")
            | (Ty::Str, "push_str" | "push")
    )
}

/// For a `list` method that sorts, reverses or removes duplicates in place, the method that gives the new list (`dedup`'s is
/// hidden, as only the in-place form is written).
pub(in crate::compile) fn in_place_value_method(method: &str) -> Option<&'static str> {
    Some(match method {
        "sort" | "sort_unstable" => "sorted",
        "sort_by" => "sorted_by",
        "sort_by_key" => "sorted_by_key",
        "reverse" => "reversed",
        "dedup" => "$dedup",
        _ => return None,
    })
}
