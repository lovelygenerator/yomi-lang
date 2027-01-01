//! Compilation: assignments and the places they write to.

use super::*;

/// How diagnostics name the receiver of a receiver block that is not named.
const RECEIVER_SHOWN: &str = "<receiver>";

impl Compiler<'_> {
    /// The initial value of `let` or the right-hand side of `=`. If the whole is `@command(...)`, the return value is
    /// received.
    pub(in crate::compile) fn rhs(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        if self.open.is_empty() {
            return self.rhs_expected(e, hint);
        }
        let expected = hint.and_then(|h| self.settled_hint(h, e));
        let typed = self.rhs_expected(e, expected.as_ref());
        self.settle_expr(typed, hint, e.pos())
    }

    fn rhs_expected(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        if let Some(t) = self.wait_head(e, hint) {
            return t;
        }
        match e {
            Expr::Try(inner, at) if crate::syntax::ast::is_stop_call(inner) => {
                let wrapped = self.try_hint(hint, true);
                let typed = self.rhs(inner, wrapped.as_ref());
                self.try_typed(typed, inner.pos(), *at)
            }
            Expr::Command(call) if call.question => self.question_command(call, hint),
            Expr::Command(call) => {
                if self.registry.find_command(&call.name).is_none()
                    && let Some(r) = self.fn_statement(call, true)
                {
                    return r;
                }
                self.bound_command(call, hint)
            }
            other => self.expr_ir(other, hint),
        }
    }

    /// `@command(…)?`: the value of the call with `?` applied (as `e?` on an expression).
    pub(in crate::compile) fn question_command(
        &mut self,
        call: &CommandCall,
        hint: Option<&Ty>,
    ) -> Typed {
        let at = call.spans.end;
        let plain = CommandCall {
            question: false,
            ..call.clone()
        };
        let wrapped = self.try_hint(hint, true);
        let typed = self.rhs(&Expr::Command(Box::new(plain)), wrapped.as_ref());
        self.try_typed(typed, call.pos, at)
    }

    /// The subject of a `match`, `if let` or `while let` statement, evaluated before anything else of the statement (so the
    /// whole of it can be a call that stops).
    pub(in crate::compile) fn head(&mut self, e: &Expr) -> Typed {
        if crate::syntax::ast::is_stop_call(e) {
            self.rhs(e, None)
        } else {
            self.expr(e)
        }
    }

    /// `x.join()` or `x.recv()` where it can wait. `None` for other expressions.
    pub(in crate::compile) fn wait_head(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Typed> {
        match e {
            Expr::Method(_, _, _, mpos, _) if crate::syntax::ast::is_wait(e) => {
                Some(self.join_rhs(e, *mpos, hint))
            }
            _ => None,
        }
    }

    /// The right-hand side `x.join()` or `x.recv()`, which can wait.
    #[inline(never)]
    fn join_rhs(&mut self, e: &Expr, mpos: Pos, hint: Option<&Ty>) -> Typed {
        let outer = self.join_at.replace(mpos);
        let r = self.expr_ir(e, hint);
        self.join_at = outer;
        r
    }

    /// `suspicious_assignment`: the value starts with a prefix operator written right after the `=` and followed by a
    /// space (`x =+ 1`), which reads as a compound assignment with its two characters in the wrong order.
    fn warn_suspicious_assignment(&mut self, value: &Expr) {
        let Expr::Unary(_, _, at) = value else {
            return;
        };
        let Some(src) = self.sources.get(self.cur_mod) else {
            return;
        };
        let Some(line) = src.lines().nth(at.line.saturating_sub(1) as usize) else {
            return;
        };
        let mut chars = line.chars().skip((at.col as usize).saturating_sub(2));
        let (Some('='), Some(op @ ('+' | '-')), Some(' ' | '\t')) =
            (chars.next(), chars.next(), chars.next())
        else {
            return;
        };
        let new = format!("{op}=");
        self.warn(
            *at,
            DiagCode::SuspiciousAssignment,
            vec![("written", s(&format!("={op}"))), ("new", s(&new))],
        );
    }

    /// Compiles an assignment or compound assignment. If the whole right-hand side of `=` is `@command(...)`, its return value
    /// is received.
    pub(in crate::compile) fn assign(
        &mut self,
        (module, name, path): (Option<&(String, Pos)>, &str, &[PathElem]),
        op: AssignOp,
        value: &Expr,
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        if op == AssignOp::Set {
            self.warn_suspicious_assignment(value);
        }
        if op != AssignOp::Set
            && let Expr::Command(call) | Expr::MisplacedCommand(call) = value
        {
            self.target(module, name, path, pos);
            self.misplaced_command(call, "compound_assign");
            return;
        }
        // `s += t` of a `str` is `s.push_str(t)`
        if op == AssignOp::Add && self.place_ty(module, name, path) == Some(Ty::Str) {
            self.method_stmt(
                (module, name, path),
                ("push_str", pos),
                core::slice::from_ref(value),
                pos,
                out,
            );
            return;
        }
        let target = self.target(module, name, path, pos);
        // A compound assignment to a type with an operator implementation, and a bit operation, is `x = x + value`
        if let Some(bin) = compound_binop(op)
            && let Some(TargetInfo { ty: Some(t), .. }) = &target
            && ((bin.is_bit() && matches!(t, Ty::Int | Ty::Bool))
                || (!numeric_ok(t, false)
                    && crate::compile::expr::operators::OpTrait::of_binary(bin)
                        .is_some_and(|ot| self.op_impls.iter().any(|o| o.op == ot))))
        {
            let hint = t.clone();
            let (indices, tys) = target
                .as_ref()
                .map(|t| (t.indices.clone(), t.index_tys.clone()))
                .unwrap_or_default();
            // The place is written twice, but its indices are evaluated once
            let mut done = indices.into_iter().zip(tys);
            let path: Vec<PathElem> = path
                .iter()
                .map(|p| match p {
                    PathElem::Index(e, ip) => {
                        let e = match done.next() {
                            Some((id, ty)) if !reads_only(e) => self.held(id, ty, e.pos(), out),
                            _ => e.clone(),
                        };
                        PathElem::Index(e, *ip)
                    }
                    field => field.clone(),
                })
                .collect();
            // As in the other compound assignments, the value is evaluated before the place is read
            let value = if bin.is_bit() && matches!(hint, Ty::Int | Ty::Bool) && !reads_only(value)
            {
                match self.expr_ir(value, Some(&hint)) {
                    (Some(ty), id) => self.held(id, ty, value.pos(), out),
                    (None, _) => return,
                }
            } else {
                value.clone()
            };
            let place = place_expr(module, name, &path, pos);
            let whole = Expr::Binary(bin, Box::new(place), Box::new(value), pos);
            self.assign((module, name, &path), AssignOp::Set, &whole, pos, out);
            return;
        }
        if let Some(TargetInfo {
            place: PlaceRef::Local(slot),
            ..
        }) = &target
        {
            self.ctx().lets.assigned.insert(*slot);
        }
        // Only a plain `x = value` does not read `x`. A compound assignment and a write into a part of `x` do
        if let Some(TargetInfo {
            place: PlaceRef::Local(slot),
            ..
        }) = &target
            && (op != AssignOp::Set || !path.is_empty() || module.is_some())
        {
            self.mark_read(*slot);
        }
        let hint = target.as_ref().and_then(|t| t.ty.clone());
        // An `@command(...)` that is the whole right-hand side of `=` receives the return value. The right-hand side of a compound
        // assignment is an expression
        let written = core::mem::take(&mut self.ctx().written);
        let (found, value_id) = if op == AssignOp::Set {
            self.rhs(value, hint.as_ref())
        } else {
            self.expr_ir(value, hint.as_ref())
        };
        let by_value = core::mem::replace(&mut self.ctx().written, written);
        self.ctx().written.extend(&by_value);
        let Some(mut target) = target else {
            return;
        };
        let value_id = if op == AssignOp::Set
            && !target.indices.is_empty()
            && self.can_stop(value, value_id)
        {
            self.keep_across_stop(&mut target, path, value_id, &by_value, out)
        } else {
            value_id
        };
        let TargetInfo {
            place,
            ty,
            steps,
            indices,
            field,
            ..
        } = target;
        if let Some((t, f)) = &field {
            let written = (op == AssignOp::Set).then_some(value);
            self.check_field_value(t, f, written, value.pos());
        }
        if let (PlaceRef::Global(_), Some(t)) = (&place, &ty)
            && let Some(at) = written_lambda(value)
        {
            self.fn_not_saveable(t, "lambda", at);
        }
        let operand = Operand::of(ty.as_ref());
        let place_ty = ty.clone();
        if let Some(t) = ty {
            if op == AssignOp::Set {
                if let Some(f) = found
                    && f != t
                {
                    self.type_mismatch(value.pos(), &t.name(), &f.name());
                }
            } else if !numeric_ok(&t, false) {
                self.error(
                    pos,
                    DiagCode::InvalidOperation,
                    vec![("op", s(assign_op_name(op))), ("type", s(&t.name()))],
                );
            } else if let Some(f) = found
                && f != t
            {
                self.type_mismatch(value.pos(), &t.name(), &f.name());
            }
        }
        let arith = match op {
            AssignOp::Set => None,
            AssignOp::Add => Some(ArithOp::Add),
            AssignOp::Sub => Some(ArithOp::Sub),
            AssignOp::Mul => Some(ArithOp::Mul),
            AssignOp::Div => Some(ArithOp::Div),
            AssignOp::Rem => Some(ArithOp::Rem),
            // Bit operations on `int` and `bool` were made `x = x op value` above; other types were reported
            _ => None,
        };
        // A whole-value assignment to a variable of a function type does not use the previous value (even after a stop point, it
        // can be used once reassigned)
        if let PlaceRef::Local(slot) = place
            && {
                let t = self.local_ty(slot);
                self.holds_iter(&t)
            }
        {
            self.fn_access(slot, steps.is_empty() && arith.is_none());
        }
        let outside = self.ctx().places.depth(place);
        let value_id = match steps.len() as u32 + outside {
            0 => value_id,
            room => self.depth_checked((place_ty, value_id), room).1,
        };
        let kind = if !steps.is_empty() {
            // Updates through fields and indices rewrite the place in place
            StmtKind::Mutate {
                place,
                path: steps,
                indices,
                operands: vec![value_id],
                action: arith.map_or(Action::Set, Action::Arith),
            }
        } else if let Some(op) = arith {
            StmtKind::Compound {
                place,
                op,
                ty: operand,
                value: value_id,
            }
        } else {
            StmtKind::Store {
                place,
                value: value_id,
            }
        };
        self.push_stmt(out, kind, pos.line);
    }

    /// Stores the value `id` in a hidden variable, and gives the expression that reads it.
    fn held(&mut self, id: ExprId, ty: Ty, pos: Pos, out: &mut Vec<StmtId>) -> Expr {
        let slot = self.hold("$held", (id, ty.clone()), pos, out);
        let c = self.ctx();
        let name = c.locals[slot as usize].name.clone();
        if let Some(scope) = c.scopes.last_mut() {
            scope.insert(name.clone(), (slot, Some(ty)));
        }
        Expr::Name(name, pos)
    }

    /// For `xs[i] = <a call that can stop>`: a save made while it waits keeps only the variables, so the indices must not
    /// be in temporaries then. Those whose value cannot change are evaluated again after the call, and the others and the
    /// value go into hidden variables. `written`: the local variables that the value writes. Gives the value to put in.
    #[inline(never)]
    fn keep_across_stop(
        &mut self,
        target: &mut TargetInfo,
        path: &[PathElem],
        value: ExprId,
        written: &HashSet<u32>,
        out: &mut Vec<StmtId>,
    ) -> ExprId {
        let Some(ty) = target.ty.clone() else {
            return value;
        };
        let exprs = path.iter().filter_map(|p| match p {
            PathElem::Index(e, _) => Some(e),
            PathElem::Field(..) => None,
        });
        for ((e, id), t) in exprs.zip(&mut target.indices).zip(&target.index_tys) {
            let pos = e.pos();
            if matches!(self.ctx().ir.exprs[*id].kind, ExprKind::Const(_)) {
                continue;
            }
            if !self.stays(e, written) {
                let slot = self.hold("$held", (*id, t.clone()), pos, out);
                *id = self.node(ExprKind::Var(PlaceRef::Local(slot)), pos.line);
                continue;
            }
            // Its error comes before the call
            if !matches!(e, Expr::Name(..)) {
                self.push_stmt(out, StmtKind::Eval(*id), pos.line);
                let diags = self.diags.len();
                (_, *id) = self.expr_ir(e, Some(t));
                self.diags.truncate(diags);
            }
        }
        let line = self.ctx().ir.exprs[value].line;
        let slot = self.hold("$got", (value, ty), Pos { line, col: 1 }, out);
        let got = self.node(ExprKind::Var(PlaceRef::Local(slot)), line);
        self.ctx().ir.movable.insert(got);
        got
    }

    /// Whether the right-hand side `e`, compiled to `id`, can stop: a stop call, also with `?`. The other commands do not.
    fn can_stop(&mut self, e: &Expr, id: ExprId) -> bool {
        match e {
            Expr::Try(inner, _) => crate::syntax::ast::is_stop_call(inner),
            Expr::Command(call) if !call.question => {
                matches!(self.ctx().ir.exprs[id].kind, ExprKind::Stop(_))
            }
            e => crate::syntax::ast::is_stop_call(e),
        }
    }

    /// Whether the index `e` has the same value after a call that wrote the local variables `written`: made of literals,
    /// `const`s and other local variables.
    fn stays(&self, e: &Expr, written: &HashSet<u32>) -> bool {
        match e {
            Expr::Name(n, _) => match self.lookup(n) {
                Some((local, slot, _)) => local && !written.contains(&slot),
                None => self.is_const(n),
            },
            Expr::Field(base, _, _, Sep::Dot) => self.stays(base, written),
            Expr::Unary(_, x, _) => self.stays(x, written),
            Expr::Binary(_, a, b, _) | Expr::Index(a, b, _) => {
                self.stays(a, written) && self.stays(b, written)
            }
            Expr::Qualified(..) => false,
            _ => reads_only(e),
        }
    }

    /// Stores a value in a new hidden variable.
    fn hold(
        &mut self,
        prefix: &str,
        (id, ty): (ExprId, Ty),
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) -> u32 {
        let name = self.ctx().hidden_name(prefix);
        let slot = self.contract_local(name, ty);
        self.push_stmt(
            out,
            StmtKind::Store {
                place: PlaceRef::Local(slot),
                value: id,
            },
            pos.line,
        );
        slot
    }

    /// Decides the target of an assignment or update (the variable and how to follow fields and indices). Index expressions
    /// are compiled here (evaluated before the value). If it cannot be resolved, emits a diagnostic and returns `None`.
    pub(in crate::compile) fn target(
        &mut self,
        module: Option<&(String, Pos)>,
        name: &str,
        path: &[PathElem],
        pos: Pos,
    ) -> Option<TargetInfo> {
        if self.contract_impure(pos, "write", name) {
            return None;
        }
        let (base_var, mut items): (Option<&str>, Vec<PathItem<'_>>) = match module {
            Some(_) => (None, Vec::new()),
            None => (Some(name), Vec::new()),
        };
        items.extend(path.iter().map(|p| match p {
            PathElem::Field(f, fp) => PathItem::Field(f, *fp),
            PathElem::Index(e, ip) => PathItem::Index(e, *ip),
        }));
        let (place, mut ty) = match base_var {
            Some(v) => {
                let Some((local, slot, ty)) = self.lookup(v) else {
                    if let Some(PathElem::Field(member, _)) = path.first()
                        && self.self_outside_method(&Expr::Name(v.to_string(), pos), member)
                    {
                        return None;
                    }
                    if let Some(PathElem::Field(member, _)) = path.first()
                        && self.is_path_head(v)
                    {
                        self.legacy_dot(v, member, pos);
                    } else if self.md().consts.contains_key(v) {
                        self.name_error(pos, DiagCode::AssignToConst, v);
                    } else {
                        self.unknown_name(v, pos);
                    }
                    return None;
                };
                // A lambda cannot change its parameters or the outer variables it captured (its own `let`s are not in the
                // outermost scope). Nor can the hidden label of a command arm of `select` or of a `spawn` block.
                if local
                    && self.cur.as_ref().is_some_and(|c| {
                        !c.muts.contains_key(&slot)
                            && (c.name == crate::compile::expr::lambda::LAMBDA_NAME
                                || !c.in_fn && c.lambda_returns.is_some())
                            && c.scopes
                                .first()
                                .and_then(|s| s.get(v))
                                .is_some_and(|(sl, _)| *sl == slot)
                    })
                {
                    let shown = if v == crate::compile::expr::block::RECEIVER_NAME {
                        RECEIVER_SHOWN
                    } else {
                        v
                    };
                    self.name_error(pos, DiagCode::AssignInLambda, shown);
                    return None;
                }
                if local {
                    let c = self.ctx();
                    let hidden = c.locals[slot as usize].name.starts_with('$');
                    if !hidden && !c.muts.contains_key(&slot) {
                        let at = c.decl_at.get(&slot).copied();
                        let mut args = vec![("name", s(v))];
                        if let Some(at) = at {
                            args.push(("decl_line", DiagArg::Int(i64::from(at.line))));
                            args.push(("decl_col", DiagArg::Int(i64::from(at.col))));
                        }
                        self.error(pos, DiagCode::AssignToImmutable, args);
                        return None;
                    }
                    c.written.insert(slot);
                    self.fn_write(slot);
                } else {
                    self.deprecated_use(&crate::compile::attrs::DepKey::Global(slot), pos);
                }
                (
                    if local {
                        PlaceRef::Local(slot)
                    } else {
                        PlaceRef::Global(slot)
                    },
                    ty,
                )
            }
            None => {
                let (m, mpos) = module.expect("モジュールの変数");
                match self.resolve_target(m, *mpos)? {
                    Target::Module(midx) if self.private_use(midx, name, pos) => return None,
                    Target::Module(midx) => {
                        match self.modules[midx].global_map.get(name).cloned() {
                            Some((slot, ty)) => {
                                self.deprecated_use(
                                    &crate::compile::attrs::DepKey::Global(slot),
                                    pos,
                                );
                                (PlaceRef::Global(slot), Some(ty))
                            }
                            None if self.modules[midx].consts.contains_key(name) => {
                                self.name_error(
                                    pos,
                                    DiagCode::AssignToConst,
                                    &format!("{m}::{name}"),
                                );
                                return None;
                            }
                            None => {
                                self.unknown_qualified(midx, m, name, pos);
                                return None;
                            }
                        }
                    }
                    Target::Package => match self.host_var(m, name, pos) {
                        Some((_, _, true)) => {
                            self.error(
                                pos,
                                DiagCode::AssignToReadOnly,
                                vec![("name", s(&format!("{m}::{name}")))],
                            );
                            return None;
                        }
                        Some((idx, ty, false)) => (PlaceRef::Host(idx), Some(ty)),
                        None => return None,
                    },
                }
            }
        };
        // A `fn` can read module variables and host-declared variables, but cannot write them (it can write only its own local
        // variables)
        if self.in_fn() && !matches!(place, PlaceRef::Local(_)) {
            let written = match (base_var, module) {
                (Some(v), _) => v.to_string(),
                (None, Some((m, _))) => format!("{m}::{name}"),
                (None, None) => name.to_string(),
            };
            self.name_error(pos, DiagCode::AssignInFn, &written);
            return None;
        }
        if let (Some(v), Some(PathItem::Field(f, fp))) = (base_var, items.first())
            && expr::is_tuple_index(f)
        {
            self.note_tuple_index(v, *fp);
        }
        let mut steps = Vec::new();
        let mut indices = Vec::new();
        let mut index_tys = Vec::new();
        let mut field = None;
        for item in items {
            field = None;
            let Some(t) = ty.take() else {
                // Variables whose type is not decided (a diagnostic was emitted) cannot be followed
                if let PathItem::Index(e, _) = item {
                    self.expr(e);
                }
                return None;
            };
            match item {
                // (`id.0` of a tuple struct is a field)
                PathItem::Field(f, fp)
                    if matches!(t, Ty::Tuple(_))
                        || (expr::is_tuple_index(f) && !matches!(t, Ty::Struct(..))) =>
                {
                    let Ty::Tuple(ts) = &t else {
                        self.error(
                            fp,
                            DiagCode::InvalidOperation,
                            vec![("op", s(".")), ("type", s(&t.name()))],
                        );
                        return None;
                    };
                    let i = self.tuple_elem(ts, f, fp)?;
                    steps.push(PathStep::Field(i as u32));
                    ty = Some(ts[i].clone());
                }
                PathItem::Field(f, fp) => {
                    let Ty::Struct(n, _) = &t else {
                        self.error(
                            fp,
                            DiagCode::InvalidOperation,
                            vec![("op", s(".")), ("type", s(&t.name()))],
                        );
                        return None;
                    };
                    let Some(TypeKind::Struct { fields }) = self.kind_of(&t) else {
                        return None;
                    };
                    match fields.iter().position(|(fname, _)| **fname == *f) {
                        Some(i) => {
                            // Reported, but the field's type is kept so the right-hand side gets no follow-on errors
                            if self.hidden_field(n, f) {
                                self.private_field_error(fp, n, f);
                            }
                            steps.push(PathStep::Field(i as u32));
                            ty = Some(fields[i].1.clone());
                            field = Some((n.to_string(), f.to_string()));
                        }
                        None => {
                            let found = suggest(f, fields.iter().map(|(n, _)| n.as_ref()));
                            let mut args = vec![("name", s(f)), ("type", s(n))];
                            if !found.is_empty() {
                                args.push(("suggestions", DiagArg::List(found)));
                            }
                            self.error(fp, DiagCode::UnknownField, args);
                            return None;
                        }
                    }
                }
                PathItem::Index(e, ip) => {
                    if let Ty::Map(k, v) = t {
                        let (it, id) = self.expr_ir(e, Some(&k));
                        self.expect_ty(e, it.clone(), (*k).clone());
                        index_tys.push((*k).clone());
                        let room = steps.len() as u32 + 1;
                        let (_, id) =
                            self.depth_checked((Some(Shared::unwrap_or_clone(k)), id), room);
                        steps.push(PathStep::Key);
                        indices.push(id);
                        ty = Some(Shared::unwrap_or_clone(v));
                        continue;
                    }
                    let (it, id) = self.expr(e);
                    self.expect_ty(e, it, Ty::Int);
                    indices.push(id);
                    index_tys.push(Ty::Int);
                    let Ty::List(el) = t else {
                        self.error(
                            ip,
                            DiagCode::InvalidOperation,
                            vec![("op", s("[]")), ("type", s(&t.name()))],
                        );
                        return None;
                    };
                    steps.push(PathStep::Index);
                    ty = Some(Shared::unwrap_or_clone(el));
                }
            }
        }
        let target = TargetInfo {
            place,
            ty,
            steps,
            indices,
            index_tys,
            field,
        };
        self.note_place_write(&target, path, (name, pos));
        Some(target)
    }

    /// The type of a place written as a variable with fields and indices, without compiling it (`None` when it is not known
    /// here, such as a variable of another module).
    pub(super) fn place_ty(
        &self,
        module: Option<&(String, Pos)>,
        name: &str,
        path: &[PathElem],
    ) -> Option<Ty> {
        if module.is_some() {
            return None;
        }
        let (_, _, mut ty) = self.lookup(name)?;
        for p in path {
            ty = match (ty?, p) {
                (t @ Ty::Struct(..), PathElem::Field(f, _)) => match self.kind_of(&t) {
                    Some(TypeKind::Struct { fields }) => {
                        fields.into_iter().find(|(n, _)| **n == **f).map(|(_, t)| t)
                    }
                    _ => None,
                },
                (Ty::Tuple(ts), PathElem::Field(f, _)) => {
                    f.parse::<usize>().ok().and_then(|i| ts.get(i).cloned())
                }
                (Ty::List(e), PathElem::Index(..)) => Some(Shared::unwrap_or_clone(e)),
                (Ty::Map(_, v), PathElem::Index(..)) => Some(Shared::unwrap_or_clone(v)),
                _ => None,
            };
        }
        ty
    }
}

/// Where a lambda is written as the value or inside the literal of the value.
pub(in crate::compile) fn written_lambda(e: &Expr) -> Option<Pos> {
    match e {
        Expr::Lambda(l) => Some(l.pos),
        Expr::Some(inner, _) => written_lambda(inner),
        Expr::List(items, _) | Expr::Tuple(items, _) => items.iter().find_map(written_lambda),
        Expr::Map(entries, _) => entries.iter().find_map(|(_, v)| written_lambda(v)),
        Expr::StructLit(_, fields, ..) => fields.iter().find_map(|f| written_lambda(&f.value)),
        Expr::Call(n, args, ..) if n == "Ok" || n == "Err" => args.iter().find_map(written_lambda),
        _ => None,
    }
}

/// Whether evaluating the expression again gives the same value and does nothing else: literals and variables, and what is
/// made of them.
fn reads_only(e: &Expr) -> bool {
    match e {
        Expr::Int(..) | Expr::Bool(..) | Expr::Name(..) | Expr::Qualified(..) => true,
        Expr::Str(parts, ..) => parts.iter().all(|p| matches!(p, StrPart::Text(..))),
        Expr::Field(base, _, _, Sep::Dot) => reads_only(base),
        Expr::Unary(_, x, _) => reads_only(x),
        Expr::Binary(_, a, b, _) | Expr::Index(a, b, _) => reads_only(a) && reads_only(b),
        _ => false,
    }
}
