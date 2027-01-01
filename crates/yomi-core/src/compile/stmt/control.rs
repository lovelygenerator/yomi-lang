//! Compilation: `if`, `while`, `loop` and `for` statements.

use super::*;
use crate::compile::heads::Binding;

impl Compiler<'_> {
    /// `if`, `else if`, `else`.
    pub(in crate::compile) fn if_stmt(
        &mut self,
        arms: &[(Expr, Vec<Stmt>)],
        else_body: &[Stmt],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let mut ir_arms = Vec::new();
        for (i, (cond, body)) in arms.iter().enumerate() {
            let line = if i == 0 { pos.line } else { cond.pos().line };
            let cond = self.condition(cond);
            let body = self.block(body);
            ir_arms.push(IfArm { cond, body, line });
        }
        let else_body = self.block(else_body);
        self.push_stmt(
            out,
            StmtKind::If {
                arms: ir_arms,
                else_body,
            },
            pos.line,
        );
    }

    /// `while`.
    pub(in crate::compile) fn while_stmt(
        &mut self,
        cond: &Expr,
        body: &[Stmt],
        label: Option<&LoopLabel>,
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        self.fn_loop_enter();
        let cond = self.condition(cond);
        let body = self.loop_block(body, label);
        self.fn_loop_exit();
        self.push_stmt(out, StmtKind::While { cond, body }, pos.line);
    }

    /// The terms of a condition joined with `&&`, in the current scope (the names a `let` binds are seen by the terms after
    /// it and by the body that the caller compiles before popping the scope).
    /// Also gives whether a `let` has a `&mut` place.
    pub(in crate::compile) fn cond_terms(
        &mut self,
        terms: &[crate::syntax::ast::CondTerm],
        what: &str,
    ) -> (Vec<crate::ir::CondTerm>, bool) {
        let mut is_mut = false;
        let mut b = crate::compile::expr::pattern::Binder::new();
        let terms = terms
            .iter()
            .map(|t| match t {
                crate::syntax::ast::CondTerm::Bool(e) => {
                    crate::ir::CondTerm::Bool(self.condition(e))
                }
                crate::syntax::ast::CondTerm::Let(p, e) => {
                    let (sty, sid, subject) = self.subject(e, what, false);
                    let from = b.bound.len();
                    let mut low = self.lower_pattern(p, sty.as_ref(), true, &mut b);
                    self.bind_subject(&subject, &mut low.pat, &Binding(&b.bound, from));
                    is_mut |= subject.is_mut();
                    crate::ir::CondTerm::Let {
                        scrutinee: sid,
                        pat: low.pat,
                    }
                }
            })
            .collect();
        (terms, is_mut)
    }

    /// An `if` whose condition joins `let` and other terms with `&&`.
    pub(super) fn if_chain_stmt(
        &mut self,
        terms: &[crate::syntax::ast::CondTerm],
        body: &[Stmt],
        else_body: &[Stmt],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        self.ctx().scopes.push(HashMap::default());
        let (terms, is_mut) = self.cond_terms(terms, "if let");
        let body = self.in_head(is_mut, |c| c.block(body));
        self.ctx().scopes.pop();
        let else_body = self.block(else_body);
        self.push_stmt(
            out,
            StmtKind::IfChain {
                terms,
                body,
                else_body,
            },
            pos.line,
        );
    }

    /// A `while` whose condition has a `let`.
    pub(super) fn while_let_stmt(
        &mut self,
        terms: &[crate::syntax::ast::CondTerm],
        body: &[Stmt],
        label: Option<&LoopLabel>,
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        self.fn_loop_enter();
        self.ctx().scopes.push(HashMap::default());
        let (terms, is_mut) = match terms {
            [crate::syntax::ast::CondTerm::Let(p, e)] => {
                let (sty, sid, subject) = self.subject(e, "while let", true);
                let mut b = crate::compile::expr::pattern::Binder::new();
                let mut pat = self.lower_pattern(p, sty.as_ref(), true, &mut b).pat;
                self.bind_subject(&subject, &mut pat, &Binding(&b.bound, 0));
                let term = crate::ir::CondTerm::Let {
                    scrutinee: sid,
                    pat,
                };
                (vec![term], subject.is_mut())
            }
            _ => self.cond_terms(terms, "while let"),
        };
        let body = self.in_head(is_mut, |c| c.loop_block(body, label));
        self.ctx().scopes.pop();
        self.fn_loop_exit();
        self.push_stmt(out, StmtKind::WhileChain { terms, body }, pos.line);
    }

    /// The body of a loop (`break` and `continue` can be written).
    pub(in crate::compile) fn loop_block(
        &mut self,
        body: &[Stmt],
        label: Option<&LoopLabel>,
    ) -> Vec<StmtId> {
        if let Some((name, pos)) = label
            && self
                .ctx()
                .loop_labels
                .iter()
                .any(|l| l.as_deref() == Some(name))
        {
            self.error(*pos, DiagCode::DuplicateName, vec![("name", s(name))]);
        }
        let c = self.ctx();
        c.loop_depth += 1;
        c.loop_labels.push(label.map(|(n, _)| n.clone()));
        let kind = c.next_loop.take().unwrap_or(LoopKind::While);
        c.loop_kinds.push(kind);
        let ids = self.block(body);
        let c = self.ctx();
        c.loop_kinds.pop();
        c.loop_labels.pop();
        c.loop_depth -= 1;
        ids
    }

    /// `break` / `continue`, with or without a loop label. The IR counts the loops to leave from the innermost one.
    pub(in crate::compile) fn break_stmt(
        &mut self,
        is_break: bool,
        what: &str,
        label: Option<&LoopLabel>,
        value: Option<&Expr>,
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let c = self.ctx();
        let depth = c.loop_depth;
        if depth == 0 {
            self.error(pos, DiagCode::OutsideLoop, vec![("what", s(what))]);
            return;
        }
        let outer = match label {
            None => 0,
            Some((name, lpos)) => {
                match c
                    .loop_labels
                    .iter()
                    .rev()
                    .position(|l| l.as_deref() == Some(name))
                {
                    Some(i) => i as u32,
                    None => {
                        let found = crate::diag::suggest::suggest(
                            name,
                            c.loop_labels.iter().flatten().map(String::as_str),
                        );
                        self.error(*lpos, DiagCode::UnknownLoopLabel, name_args(name, found));
                        return;
                    }
                }
            }
        };
        // The loop reached must be inside the innermost block of a label call
        let c = self.ctx();
        if let Some(&start) = c.label_blocks.last()
            && depth - outer <= start
        {
            self.error(
                pos,
                DiagCode::NotAllowedInLabelBlock,
                vec![("what", s(what))],
            );
            return;
        }
        if self.ctx().defer_at.is_some_and(|(d, _)| depth - outer <= d) {
            self.error(pos, DiagCode::NotAllowedInDefer, vec![("what", s(what))]);
            return;
        }
        if is_break && !self.break_value(value, depth - 1 - outer, pos, out) {
            return;
        }
        out.extend(self.deferred(depth - outer));
        let kind = if is_break {
            StmtKind::Break(outer)
        } else {
            StmtKind::Continue(outer)
        };
        self.push_stmt(out, kind, pos.line);
    }

    /// The value of a `break` that leaves the loop at `index` (from the outermost): stores it for a `loop` expression.
    /// `false` (after a diagnostic) when the value does not fit the loop.
    fn break_value(
        &mut self,
        value: Option<&Expr>,
        index: u32,
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) -> bool {
        let kind = self.ctx().loop_kinds[index as usize];
        let reason = match (kind, value) {
            (LoopKind::Value(i), None) => {
                self.ctx().value_loops[i].any = true;
                "missing"
            }
            (LoopKind::Value(i), Some(v)) => {
                self.store_break_value(i, v, pos, out);
                return true;
            }
            (_, None) => return true,
            (LoopKind::While, Some(_)) => "while",
            (LoopKind::For, Some(_)) => "for",
            (LoopKind::Stmt, Some(_)) => "stmt",
        };
        self.error(
            pos,
            DiagCode::InvalidBreakValue,
            vec![("reason", s(reason))],
        );
        false
    }

    /// Stores the value `v` of a `break` that leaves the `loop` expression `i`. While all the values so far are literals, the
    /// first one of another type decides theirs.
    #[inline(never)]
    fn store_break_value(&mut self, i: usize, v: &Expr, pos: Pos, out: &mut Vec<StmtId>) {
        let vl = &mut self.ctx().value_loops[i];
        vl.any = true;
        let (slot, ty, hint, decided) = (vl.slot, vl.ty.clone(), vl.hint.clone(), vl.decided);
        let place = PlaceRef::Local(slot);
        let literal = !decided && self.takes_later_type(v);
        let value = if literal && ty.is_none() && self.position_only(v) {
            self.error_node()
        } else {
            let want = ty.as_ref().or(hint.as_ref());
            let own = !decided && !literal && !self.position_only(v);
            let (found, id) = self.expr_ir(v, want.filter(|_| !own));
            match (ty, found) {
                (Some(t), Some(f)) if !own || f == t => self.expect_ty(v, Some(f), t),
                (t, Some(f)) => {
                    let (errors, before) = (self.error_count(), self.diags.len());
                    for (e, stmt) in self.ctx().value_loops[i].literals.clone() {
                        let (got, value) = self.expr_ir(&e, Some(&f));
                        self.expect_ty(&e, got, f.clone());
                        self.ctx().ir.stmts[stmt].kind = StmtKind::Store { place, value };
                    }
                    if let Some(t) = t.filter(|_| self.error_count() > errors) {
                        // They cannot have the type of this one
                        self.diags.truncate(before);
                        self.expect_ty(v, Some(f), t);
                    } else {
                        self.ctx().value_loops[i].ty = Some(f);
                    }
                }
                _ => {}
            }
            id
        };
        self.push_stmt(out, StmtKind::Store { place, value }, pos.line);
        let vl = &mut self.ctx().value_loops[i];
        match out.last() {
            Some(&stmt) if literal => vl.literals.push((v.clone(), stmt)),
            _ => vl.decided = true,
        }
    }

    /// Whether `e` is a literal whose type the type expected where it is can change, and that means the same anywhere in
    /// the body.
    fn takes_later_type(&self, e: &Expr) -> bool {
        match e {
            Expr::Int(..) | Expr::None(_) => true,
            Expr::Unary(UnOp::Neg, x, _) => matches!(**x, Expr::Int(..)),
            Expr::Some(x, _) => self.takes_later_type(x),
            Expr::List(xs, _) | Expr::Tuple(xs, _) => xs.iter().all(|x| self.takes_later_type(x)),
            Expr::Map(entries, _) => entries
                .iter()
                .all(|(k, v)| self.takes_later_type(k) && self.takes_later_type(v)),
            _ => self
                .as_variant_ref(e)
                .is_some_and(|vr| vr.args.iter().all(|x| self.takes_later_type(x))),
        }
    }

    /// `for name in expr { ... }`. Evaluates the expression (a `list`), puts it in hidden local variables (the copied `list`
    /// and the next position), and takes elements one by one. It iterates the copy, so changes in the body do not affect the
    /// iteration. The hidden local variables are named `$for<number>.list` and `$for<number>.idx` (they do not collide with
    /// script names).
    pub(in crate::compile) fn for_stmt(
        &mut self,
        key: Option<&(String, Pos)>,
        var: (&str, Pos),
        iter: &Expr,
        (body, label): (&[Stmt], Option<&LoopLabel>),
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let is_mut = self.ctx().loop_muts[1].is_some();
        let from = if is_mut { copied_place(iter) } else { None };
        let (iter, kind, list, idx, key, var) = self.for_prepare(key, var, iter);
        if let Some(from) = from
            && matches!(kind, ForKind::List | ForKind::Map)
        {
            let ty = Some(self.local_ty(var));
            self.watch_copy(var, &ty, from);
        }
        // When iterating a `list` that contains function types, the hidden `list` stays in use during the iteration
        let list_ty = self.local_ty(list);
        let hidden = self.holds_iter(&list_ty);
        if hidden {
            self.ctx().live.hidden.push((list, list_ty.name()));
        }
        self.ctx().live.fors.push(list);
        self.fn_loop_enter();
        self.ctx().next_loop = Some(LoopKind::For);
        let body = self.loop_block(body, label);
        if hidden {
            self.fn_use(list);
            self.ctx().live.hidden.pop();
        }
        self.ctx().live.fors.pop();
        self.fn_loop_exit();
        self.ctx().scopes.pop();
        self.push_stmt(
            out,
            StmtKind::For {
                iter,
                list,
                idx,
                var,
                key,
                kind,
                body,
            },
            pos.line,
        );
    }

    /// The part of a `for` before the body (the expression, hidden local variables, variable declarations). Returns with the
    /// body's scope still open (closed by [`Compiler::for_stmt`]). Returns the expression and the slots of the hidden local
    /// variables and of the variable that receives elements.
    /// The frame is large, so it is kept off the recursive path (`for_stmt`).
    #[inline(never)]
    pub(in crate::compile) fn for_prepare(
        &mut self,
        key: Option<&(String, Pos)>,
        var: (&str, Pos),
        iter: &Expr,
    ) -> ForParts {
        let (mut found, mut iter_id) = self.expr(iter);
        // One variable over a `map`: the `(K, V)` pairs in insertion order (`m.entries()`, made when the loop starts)
        if key.is_none() && matches!(found, Some(Ty::Map(..))) {
            let pairs = Expr::Method(
                Box::new(iter.clone()),
                "entries".to_string(),
                Vec::new(),
                iter.pos(),
                crate::syntax::ast::Sep::Dot,
            );
            (found, iter_id) = self.expr(&pairs);
        }
        let mut kind = ForKind::List;
        // (index type, element type, type of the hidden `list`)
        let (key_ty, elem, hidden_ty): (Option<Ty>, Option<Ty>, Option<Ty>) = match found {
            Some(Ty::List(t)) => {
                // `range(a, b)` with one variable is iterated without building a list
                if key.is_none()
                    && let ExprKind::Builtin {
                        builtin: Builtin::Range,
                        args,
                    } = &self.ctx().ir.exprs[iter_id].kind
                    && let [a, b] = args[..]
                {
                    iter_id = a;
                    kind = ForKind::Range { end: b };
                    (None, Some(Ty::Int), Some(Ty::Int))
                } else {
                    (Some(Ty::Int), Some((*t).clone()), Some(Ty::List(t)))
                }
            }
            Some(Ty::Struct(n, _))
                if n == crate::compile::decl::traits::RANGE.into() && key.is_none() =>
            {
                // `a..b` written in place: its two values are the start and the end
                if let ExprKind::Struct {
                    order,
                    fields,
                    base: None,
                    ..
                } = &self.ctx().ir.exprs[iter_id].kind
                    && let ([0, 1], [a, b]) = (&order[..], &fields[..])
                {
                    let (a, b) = (*a, *b);
                    iter_id = a;
                    kind = ForKind::Range { end: b };
                } else {
                    kind = ForKind::RangeValue;
                }
                (None, Some(Ty::Int), Some(Ty::Int))
            }
            Some(t) if crate::compile::expr::iter::iter_elem(&t).is_some() => {
                kind = ForKind::Iter;
                let elem = crate::compile::expr::iter::iter_elem(&t).cloned();
                (Some(Ty::Int), elem, Some(t))
            }
            // A script's type that implements `Iterator`: the iterator its `next` makes
            Some(t) if let Some((slot, item)) = self.user_iter(&t) => {
                kind = ForKind::Iter;
                iter_id = self.user_iter_node((&t, iter_id), slot, iter.pos());
                let ity = crate::compile::expr::iter::iter_ty(item.clone());
                (Some(Ty::Int), Some(item), Some(ity))
            }
            Some(Ty::Map(k, v)) if key.is_some() => {
                kind = ForKind::Map;
                (Some((*k).clone()), Some((*v).clone()), Some(Ty::Map(k, v)))
            }
            Some(other) => {
                let expected = if key.is_some() {
                    "list<_> | map<_, _> | Iter<_>"
                } else {
                    "list<_> | map<_, _> | Range | Iter<_>"
                };
                self.type_mismatch(iter.pos(), expected, &other.name());
                (None, None, None)
            }
            None => (None, None, None),
        };
        let (list_slot, idx_slot) = {
            let c = self.ctx();
            let n = c
                .locals
                .iter()
                .filter(|l| l.name.starts_with("$for"))
                .count()
                / 2;
            let list_slot = c.locals.len() as u32;
            c.locals.push(LocalInfo {
                name: format!("$for{n}.list"),
                ty: hidden_ty.unwrap_or_else(|| Ty::list(Ty::Int)),
            });
            c.locals.push(LocalInfo {
                name: format!("$for{n}.idx"),
                ty: Ty::Int,
            });
            (list_slot, list_slot + 1)
        };
        // Variables are local variables of the body (not visible outside the body)
        self.ctx().scopes.push(HashMap::default());
        let [key_mut, var_mut] = core::mem::take(&mut self.ctx().loop_muts);
        let key_slot = key.map(|(name, pos)| {
            self.ctx().bind_mut = key_mut;
            self.declare_loop_var(name, *pos, key_ty)
        });
        self.ctx().bind_mut = var_mut;
        if key.is_some_and(|(k, _)| k == var.0 && k != "_") {
            self.name_error(var.1, DiagCode::DuplicateName, var.0);
        }
        let var_slot = self.declare_loop_var(var.0, var.1, elem);
        self.ctx().bind_mut = None;
        (iter_id, kind, list_slot, idx_slot, key_slot, var_slot)
    }

    /// Declares a variable to bind (such as `Some(x)` of `match`) as a local variable. Returns the slot.
    /// Declares a loop variable. `_` is a name that discards: it only takes a place for the value and is not put in scope (it
    /// can be written any number of times and cannot be referred to from the body).
    pub(in crate::compile) fn declare_loop_var(
        &mut self,
        name: &str,
        pos: Pos,
        ty: Option<Ty>,
    ) -> u32 {
        if name != "_" {
            return self.declare_local(name, pos, ty);
        }
        let c = self.ctx();
        c.locals.push(LocalInfo {
            name: "$_".to_string(),
            ty: ty.unwrap_or(Ty::Int),
        });
        c.locals.len() as u32 - 1
    }
}

/// The place that a value is a copy of, as written.
pub(super) fn copied_place(e: &Expr) -> Option<String> {
    let e = match e {
        Expr::Ref(inner, _) => inner,
        e => e,
    };
    place_of(e).map(|_| crate::syntax::canon::expr(e))
}
