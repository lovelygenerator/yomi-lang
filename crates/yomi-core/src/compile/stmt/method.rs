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
        let unnamed = self.reject_named(method, args);
        let args = unnamed.as_slice();
        if method == "retain" {
            self.retain_stmt((module, name, path), args, (method_pos, pos), out);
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
            if self.ctx().locals[slot as usize].ty.contains_fn() {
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
        let room = t.steps.len() as u32 + 1;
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
    /// update, then its removed value. `None` when it is not such a method on a place of a `list` or `map`.
    pub(in crate::compile) fn rewriting_method(
        &mut self,
        base: &Expr,
        name: &str,
        args: &[Expr],
        pos: Pos,
        want_value: bool,
    ) -> Option<Typed> {
        if !crate::syntax::ast::STATEMENT_METHODS.contains(&name) {
            return None;
        }
        let (module, var, path) = place_of(base)?;
        if module.is_none() && !self.var_exists(&var) {
            return None;
        }
        if !matches!(
            self.place_ty(module.as_ref(), &var, &path),
            None | Some(Ty::List(_) | Ty::Map(..))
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
        let value = if ty.is_some() {
            self.node(ExprKind::Taken, line)
        } else {
            if want_value && !stmts.is_empty() && !matches!(name, "pop" | "remove") {
                self.name_error(pos, DiagCode::CallWithoutValue, name);
            }
            self.node(ExprKind::Const(Value::Unit), line)
        };
        let id = self.node(ExprKind::Block { stmts, value }, line);
        Some((ty, id))
    }

    /// `@receiver.method(args)`: a method-form call as a statement (the value is discarded).
    pub(in crate::compile) fn method_call_stmt(
        &mut self,
        e: &Expr,
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let Expr::Method(base, name, args, mpos, sep) = e else {
            self.expr(e);
            self.error(e.pos(), DiagCode::UnexpectedToken, vec![("found", s("."))]);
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
            && let Some((module, var, path)) = place_of(base)
            && (module.is_some() || self.var_exists(&var))
            && matches!(
                self.place_ty(module.as_ref(), &var, &path),
                None | Some(Ty::List(_) | Ty::Map(..))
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
        let (_, id) = self.method_expr(base, name, args, *mpos, false);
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
        let mut fixed_path = Vec::new();
        for p in path {
            match p {
                PathElem::Index(e, ip) if !matches!(e, Expr::Int(..) | Expr::Name(..)) => {
                    let (t, id) = self.expr_ir(e, None);
                    let slot = self.hidden_local("idx", t.unwrap_or(Ty::Int));
                    let st = StmtKind::Store {
                        place: PlaceRef::Local(slot),
                        value: id,
                    };
                    self.push_stmt(out, st, ip.line);
                    let hidden = self.ctx().locals[slot as usize].name.clone();
                    self.ctx()
                        .scopes
                        .last_mut()
                        .expect("スコープ")
                        .insert(hidden.clone(), (slot, None));
                    fixed_path.push(PathElem::Index(Expr::Name(hidden, *ip), *ip));
                }
                other => fixed_path.push(other.clone()),
            }
        }
        let place = place_expr(module, name, &fixed_path, pos);
        let filtered = Expr::Method(
            Box::new(place),
            "filter".to_string(),
            args.to_vec(),
            method_pos,
            Sep::Dot,
        );
        self.assign(
            (module, name, &fixed_path),
            AssignOp::Set,
            &filtered,
            pos,
            out,
        );
    }
}
