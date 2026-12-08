//! Compilation: assignments and the places they write to.

use super::*;

impl Compiler<'_> {
    /// The initial value of `let` or the right-hand side of `=`. If the whole is `@command(...)`, the return value is
    /// received.
    pub(in crate::compile) fn rhs(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        match e {
            Expr::Command(call) => {
                if self.registry.find_command(&call.name).is_none()
                    && let Some(r) = self.fn_statement(call, true)
                {
                    return r;
                }
                self.bound_command(call)
            }
            other => self.expr_ir(other, hint),
        }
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
        let target = self.target(module, name, path, pos);
        // A compound assignment to a type with an operator implementation, and a bit operation, is `x = x + value`
        if let Some(bin) = compound_binop(op)
            && let Some(TargetInfo { ty: Some(t), .. }) = &target
            && ((bin.is_bit() && matches!(t, Ty::Int | Ty::Bool))
                || (!numeric_ok(t, false)
                    && crate::compile::expr::operators::OpTrait::of_binary(bin)
                        .is_some_and(|ot| self.op_impls.iter().any(|o| o.op == ot))))
        {
            let place = place_expr(module, name, path, pos);
            let whole = Expr::Binary(bin, Box::new(place), Box::new(value.clone()), pos);
            self.assign((module, name, path), AssignOp::Set, &whole, pos, out);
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
        let (found, value_id) = if op == AssignOp::Set {
            self.rhs(value, hint.as_ref())
        } else {
            self.expr_ir(value, hint.as_ref())
        };
        let Some(TargetInfo {
            place,
            ty,
            steps,
            indices,
        }) = target
        else {
            return;
        };
        let operand = Operand::of(ty.as_ref());
        let place_ty = ty.clone();
        if let Some(t) = ty {
            if op == AssignOp::Set {
                if let Some(f) = found
                    && f != t
                {
                    self.type_mismatch(value.pos(), &t.name(), &f.name());
                }
            } else if !numeric_ok(&t, op == AssignOp::Rem) {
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
            && self.ctx().locals[slot as usize].ty.contains_fn()
        {
            self.fn_access(slot, steps.is_empty() && arith.is_none());
        }
        let kind = if !steps.is_empty() {
            let room = steps.len() as u32;
            let (_, value_id) = self.depth_checked((place_ty, value_id), room);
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

    /// Decides the target of an assignment or update (the variable and how to follow fields and indices). Index expressions
    /// are compiled here (evaluated before the value). If it cannot be resolved, emits a diagnostic and returns `None`.
    pub(in crate::compile) fn target(
        &mut self,
        module: Option<&(String, Pos)>,
        name: &str,
        path: &[PathElem],
        pos: Pos,
    ) -> Option<TargetInfo> {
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
                // outermost scope)
                if local
                    && self.cur.as_ref().is_some_and(|c| {
                        c.name == crate::compile::expr::lambda::LAMBDA_NAME
                            && c.scopes
                                .first()
                                .and_then(|s| s.get(v))
                                .is_some_and(|(sl, _)| *sl == slot)
                    })
                {
                    self.name_error(pos, DiagCode::AssignInLambda, v);
                    return None;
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
                    Target::Module(midx) => match self.modules[midx].global_map.get(name) {
                        Some((slot, ty)) => (PlaceRef::Global(*slot), Some(ty.clone())),
                        None if self.modules[midx].consts.contains_key(name) => {
                            self.name_error(pos, DiagCode::AssignToConst, &format!("{m}::{name}"));
                            return None;
                        }
                        None => {
                            self.unknown_qualified(midx, m, name, pos);
                            return None;
                        }
                    },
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
        for item in items {
            let Some(t) = ty.take() else {
                // Variables whose type is not decided (a diagnostic was emitted) cannot be followed
                if let PathItem::Index(e, _) = item {
                    self.expr(e);
                }
                return None;
            };
            match item {
                PathItem::Field(f, fp) if expr::is_tuple_index(f) || matches!(t, Ty::Tuple(_)) => {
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
                    match fields.iter().position(|(fname, _)| fname == f) {
                        Some(i) => {
                            steps.push(PathStep::Field(i as u32));
                            ty = Some(fields[i].1.clone());
                        }
                        None => {
                            let found = suggest(f, fields.iter().map(|(n, _)| n.as_str()));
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
                        let room = steps.len() as u32 + 1;
                        let (_, id) = self.depth_checked((Some(*k), id), room);
                        steps.push(PathStep::Key);
                        indices.push(id);
                        ty = Some(*v);
                        continue;
                    }
                    let (it, id) = self.expr(e);
                    self.expect_ty(e, it, Ty::Int);
                    indices.push(id);
                    let Ty::List(el) = t else {
                        self.error(
                            ip,
                            DiagCode::InvalidOperation,
                            vec![("op", s("[]")), ("type", s(&t.name()))],
                        );
                        return None;
                    };
                    steps.push(PathStep::Index);
                    ty = Some(*el);
                }
            }
        }
        Some(TargetInfo {
            place,
            ty,
            steps,
            indices,
        })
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
                        fields.into_iter().find(|(n, _)| n == f).map(|(_, t)| t)
                    }
                    _ => None,
                },
                (Ty::Tuple(ts), PathElem::Field(f, _)) => {
                    f.parse::<usize>().ok().and_then(|i| ts.get(i).cloned())
                }
                (Ty::List(e), PathElem::Index(..)) => Some(*e),
                (Ty::Map(_, v), PathElem::Index(..)) => Some(*v),
                _ => None,
            };
        }
        ty
    }
}
