//! Compilation: statements (control, assignment, local variables, return).

pub(in crate::compile) mod assign;
mod control;
mod defer;
mod method;
pub(super) use method::in_place_value_method;

pub(super) mod body;
pub(super) mod command;
pub(super) mod shape;
pub(super) mod text;

use super::*;

/// The result of the part of a `for` before the body (the expression, how to iterate, the two hidden local variables, the
/// index or key variable, the element variable).
type ForParts = (ExprId, ForKind, u32, u32, Option<u32>, u32);

impl Compiler<'_> {
    /// Looks up a name. If found, (whether local, slot, type). For names whose type could not be decided, the type is `None`.
    pub(super) fn lookup(&self, name: &str) -> Option<(bool, u32, Option<Ty>)> {
        let c = self.cur.as_ref().expect("ラベルの中");
        for scope in c.scopes.iter().rev() {
            if let Some((slot, ty)) = scope.get(name) {
                return Some((true, *slot, self.settled_opt(ty.clone())));
            }
        }
        self.md()
            .global_map
            .get(name)
            .map(|(slot, ty)| (false, *slot, Some(ty.clone())))
            .or_else(|| self.repl_lookup(name))
    }

    /// Records that a local variable is read (for the warning `unused_variable`).
    pub(super) fn mark_read(&mut self, slot: u32) {
        let c = self.ctx();
        c.lets.read.insert(slot);
        if c.defer_at.is_some() {
            c.pinned.insert(slot);
        }
    }

    /// The diagnostic for an undeclared name (with candidate close names). Not emitted for names whose declaration failed.
    pub(super) fn unknown_name(&mut self, name: &str, pos: Pos) {
        if self.md().poisoned.contains(name) || self.ambiguous_glob(name, pos) {
            return;
        }
        let c = self.cur.as_ref().expect("ラベルの中");
        let mut names: Vec<&str> = self.md().global_map.keys().map(String::as_str).collect();
        for scope in &c.scopes {
            names.extend(scope.keys().map(String::as_str));
        }
        names.extend(self.repl_var_names());
        let found = suggest(name, names);
        let in_label = (!c.in_fn)
            .then(|| self.md().label_map.get(&c.name).copied())
            .flatten();
        let at = self.diags.len();
        self.error(pos, DiagCode::UnknownName, name_args(name, found));
        if let Some(flat) = in_label
            && self.diags.len() > at
        {
            self.unknown_in_labels.push((at, flat, name.to_string()));
        }
    }

    /// `self.member` where there is no `self` (outside a method): reports `unknown_name` for `self`, suggesting
    /// `self::member` when this module declares `member` (the module path is written with `::`). Returns whether it
    /// reported.
    pub(super) fn self_outside_method(&mut self, base: &Expr, member: &str) -> bool {
        let Expr::Name(n, pos) = base else {
            return false;
        };
        if n != "self" || self.lookup("self").is_some() {
            return false;
        }
        let md = self.md();
        let declared = md.global_map.contains_key(member)
            || md.consts.contains_key(member)
            || md.fn_map.contains_key(member)
            || md.label_map.contains_key(member)
            || md.identities.contains_key(member);
        let found = if declared {
            vec![format!("self::{member}")]
        } else {
            Vec::new()
        };
        self.error(*pos, DiagCode::UnknownName, name_args("self", found));
        true
    }

    /// Compiles a sequence of statements in a new scope.
    pub(super) fn block(&mut self, body: &[Stmt]) -> Vec<StmtId> {
        self.ctx().scopes.push(HashMap::default());
        let outer = self.fn_block_enter();
        self.defer_block_enter();
        let local = self.local_names_enter(body);
        let mut out = Vec::new();
        for st in body {
            self.stmt(st, &mut out);
        }
        self.local_names_exit(local);
        self.defer_block_exit(&mut out);
        self.fn_block_exit(outer);
        self.ctx().scopes.pop();
        out
    }

    /// Checks a condition and makes an IR expression.
    pub(super) fn condition(&mut self, cond: &Expr) -> ExprId {
        let (t, id) = self.expr(cond);
        if let Some(t) = t
            && t != Ty::Bool
        {
            self.error(
                cond.pos(),
                DiagCode::ConditionNotBool,
                vec![("found", s(&t.name()))],
            );
        }
        id
    }

    /// Compiles one statement and adds it to `out`. Only nesting statements (`if`, `while`, `choice`) are dispatched here; the
    /// others are left to [`Compiler::simple_stmt`] (so that nesting up to the limit fits in the 1 MiB stack of debug
    /// builds).
    pub(super) fn stmt(&mut self, st: &Stmt, out: &mut Vec<StmtId>) {
        let outer = self.fn_stmt_start();
        if !self.hoisted_stmt(st, out) {
            self.stmt_in_place(st, out);
        }
        self.fn_stmt_end(outer);
    }

    /// A statement, without hoisting the stop points of a block argument in it (`hoisted_stmt`).
    pub(super) fn stmt_in_place(&mut self, st: &Stmt, out: &mut Vec<StmtId>) {
        match st {
            Stmt::If {
                arms,
                else_body,
                pos,
            } => self.if_stmt(arms, else_body, *pos, out),
            Stmt::While {
                cond,
                body,
                label,
                is_loop,
                pos,
            } => {
                if *is_loop && self.ctx().next_loop.is_none() {
                    self.ctx().next_loop = Some(LoopKind::Stmt);
                }
                self.while_stmt(cond, body, label.as_deref(), *pos, out)
            }
            Stmt::IfChain {
                terms,
                body,
                else_body,
                pos,
            } => self.if_chain_stmt(terms, body, else_body, *pos, out),
            Stmt::WhileLet {
                terms,
                body,
                label,
                pos,
            } => self.while_let_stmt(terms, body, label.as_deref(), *pos, out),
            Stmt::For { .. } => self.for_ast(st, out),
            Stmt::Choice { options, pos } => {
                if self.restricted() {
                    self.not_allowed_in_fn("choice", *pos);
                } else {
                    self.choice(options, *pos, out);
                }
            }
            Stmt::Match {
                scrutinee,
                arms,
                pos,
            } => self.match_stmt(scrutinee, arms, *pos, out),
            Stmt::Select {
                arms,
                else_body,
                pos,
            } => self.select_stmt(arms, else_body.as_deref(), *pos, out),
            Stmt::Scope { body, pos } => self.scope_stmt(body, *pos, out),
            Stmt::LetElse {
                pattern,
                init,
                else_body,
                pos,
            } => self.let_else_stmt(pattern, init, else_body, *pos, out),
            Stmt::LetStruct {
                ty,
                binds,
                init,
                pos,
            } => self.let_struct_stmt(ty.as_ref(), binds, init, *pos, out),
            Stmt::LetTuple {
                pattern,
                ty,
                init,
                pos,
            } => self.let_tuple_stmt(pattern, ty.as_ref(), init, *pos, out),
            _ => self.simple_stmt(st, out),
        }
    }

    /// `for` (with the element written as a tuple pattern, the pattern is bound from a hidden variable). Kept off the
    /// recursive path ([`Compiler::stmt`]).
    #[inline(never)]
    fn for_ast(&mut self, st: &Stmt, out: &mut Vec<StmtId>) {
        if let Stmt::For {
            key,
            var,
            var_pos,
            muts,
            pat,
            iter: Expr::MutRef(inner, _),
            body,
            label,
            pos,
        } = st
        {
            self.ctx().loop_muts = muts.as_deref().copied().unwrap_or_default();
            self.for_mut_stmt(
                key.as_ref(),
                ((var, *var_pos), pat.as_deref()),
                inner,
                (body, label.as_deref()),
                *pos,
                out,
            );
            return;
        }
        match st {
            Stmt::For {
                key,
                var,
                var_pos,
                muts,
                pat: None,
                iter,
                body,
                label,
                pos,
            } => {
                self.ctx().loop_muts = muts.as_deref().copied().unwrap_or_default();
                self.for_stmt(
                    key.as_ref(),
                    (var, *var_pos),
                    iter,
                    (body, label.as_deref()),
                    *pos,
                    out,
                )
            }
            Stmt::For {
                key,
                var,
                var_pos,
                muts,
                pat: Some(pat),
                iter,
                body,
                label,
                pos,
            } => {
                let mut with_bind = Vec::with_capacity(body.len() + 1);
                with_bind.push(Stmt::LetTuple {
                    pattern: (**pat).clone(),
                    ty: None,
                    init: Expr::Name(var.clone(), *var_pos),
                    pos: *var_pos,
                });
                with_bind.extend(body.iter().cloned());
                self.ctx().loop_muts = muts.as_deref().copied().unwrap_or_default();
                self.for_stmt(
                    key.as_ref(),
                    (var, *var_pos),
                    iter,
                    (&with_bind, label.as_deref()),
                    *pos,
                    out,
                )
            }
            _ => unreachable!("for の文"),
        }
    }

    /// Compiles statements that do not nest. The frame is large, so it is kept off the recursive path
    /// ([`Compiler::stmt`]).
    #[inline(never)]
    pub(super) fn simple_stmt(&mut self, st: &Stmt, out: &mut Vec<StmtId>) {
        match st {
            Stmt::Let {
                name,
                name_pos,
                mutable,
                ty,
                init,
                pos,
            } => {
                let declared = ty.as_ref().and_then(|t| self.ty_from_name(t));
                let open = if declared.is_none() && ty.is_none() && !self.repl_is_top_level() {
                    self.open_let_hint(init)
                } else {
                    None
                };
                let (found, value) = self.rhs(init, declared.as_ref().or(open.as_ref()));
                self.open_call = None;
                let ty_final = match (declared, found) {
                    (Some(d), Some(f)) if d != f => {
                        self.type_mismatch(init.pos(), &d.name(), &f.name());
                        Some(d)
                    }
                    (Some(d), _) => Some(d),
                    (None, f) => f,
                };
                if self.repl_is_top_level() {
                    // A top-level `let` of REPL input becomes a REPL variable (a variable of the `<repl>` module)
                    let slot = self.repl_let(name, *name_pos, ty_final);
                    let place = PlaceRef::Global(slot);
                    self.push_stmt(out, StmtKind::Store { place, value }, pos.line);
                    return;
                }
                let alias = self.param_source(init);
                if self.hides_non_local(name) {
                    self.name_error(*name_pos, DiagCode::DuplicateName, name);
                }
                self.warn_if_builtin(name, *name_pos);
                if let Some(t) = &ty_final {
                    let m = self.cur_mod;
                    self.local_types.push((m, *name_pos, t.name()));
                }
                let c = self.ctx();
                let slot = c.locals.len() as u32;
                c.locals.push(LocalInfo {
                    name: name.clone(),
                    // When the type could not be decided, it is not used (there is a diagnostic, so it does not run)
                    ty: ty_final.clone().unwrap_or(Ty::Int),
                });
                c.scopes
                    .last_mut()
                    .expect("スコープ")
                    .insert(name.clone(), (slot, ty_final.clone()));
                if let Some(m) = mutable {
                    c.muts.insert(slot, Some(*m));
                    if let Expr::Field(..) | Expr::Index(..) = init
                        && let Some(from) = control::copied_place(init)
                    {
                        self.watch_copy(slot, &ty_final, from);
                    }
                }
                let c = self.ctx();
                c.decl_at.insert(slot, *name_pos);
                if !name.starts_with('_') {
                    c.lets.decls.push((slot, name.clone(), *name_pos));
                }
                if matches!(
                    ty_final,
                    Some(Ty::Int | Ty::Float | Ty::Fixed | Ty::Bool | Ty::Char | Ty::Str)
                ) {
                    let follow = self.ctx().name != crate::compile::expr::lambda::LAMBDA_NAME;
                    if let (Some(value), trace) = self.traced_const(init, ty_final.as_ref(), follow)
                    {
                        self.ctx().lets.values.insert(
                            slot,
                            LetValue {
                                value,
                                at: *name_pos,
                                slots: trace.slots,
                                origins: trace.origins,
                            },
                        );
                    }
                }
                if let Some((param, mut slots)) = alias {
                    slots.push(slot);
                    self.ctx().lets.aliases.insert(slot, (param, slots));
                }
                let place = PlaceRef::Local(slot);
                self.push_stmt(out, StmtKind::Store { place, value }, pos.line);
            }
            Stmt::Assign {
                module,
                name,
                path,
                op,
                value,
                pos,
            } => self.assign((module.as_ref(), name, path), *op, value, *pos, out),
            Stmt::ListMethod {
                module,
                name,
                path,
                method,
                method_pos,
                args,
                pos,
            } => {
                self.method_stmt(
                    (module.as_ref(), name, path),
                    (method, *method_pos),
                    args,
                    *pos,
                    out,
                );
            }
            Stmt::Break(pos, label, value) => {
                self.break_stmt(true, "break", label.as_deref(), value.as_deref(), *pos, out);
            }
            Stmt::Continue(pos, label) => {
                self.break_stmt(false, "continue", label.as_deref(), None, *pos, out);
            }
            Stmt::Jump { pos, .. } if !self.can_leave_label() => {
                self.cannot_leave_label("jump", *pos)
            }
            Stmt::Jump { pos, .. } if !self.ctx().label_blocks.is_empty() => {
                self.error(
                    *pos,
                    DiagCode::NotAllowedInLabelBlock,
                    vec![("what", s("jump"))],
                );
            }
            Stmt::Yield { args, pos } => self.yield_stmt(args, *pos, out),
            Stmt::Jump { target, pos } => {
                let errors = self.error_count();
                self.reject_script_syntax("jump", *pos);
                let Some((flat, sig)) = self.resolve_label(target, *pos) else {
                    return;
                };
                if sig.callable() {
                    self.name_error(*pos, DiagCode::JumpToCallableLabel, &target.written());
                } else if !matches!(self.ctx().ret, RetTy::None) {
                    // Leaving a label with a return type would make it impossible to return a value to the caller
                    let name = self.ctx().name.clone();
                    self.name_error(*pos, DiagCode::JumpInReturningLabel, &name);
                }
                if self.error_count() == errors
                    && let Some(m) = self
                        .modules
                        .iter()
                        .position(|m| m.label_map.get(&target.name) == Some(&flat))
                {
                    self.record_label_transition(
                        m,
                        &target.name,
                        crate::tooling::source_map::TransitionKind::Jump,
                        *pos,
                    );
                }
                self.ctx().refs.targets.push(flat);
                let c = self.ctx();
                let in_scope: Vec<String> =
                    c.scopes.iter().flat_map(|s| s.keys().cloned()).collect();
                let from = crate::program::written_label(&c.name).to_string();
                self.jump_locals.push((flat, from, in_scope));
                out.extend(self.deferred(0));
                self.push_stmt(out, StmtKind::JumpLabel(flat), pos.line);
            }
            Stmt::Call(call) => {
                // For `call` inside a `fn`, `label_call` emits the diagnostic
                let (_, expr) = self.label_call(call, false);
                self.push_stmt(out, StmtKind::Eval(expr), call.pos.line);
            }
            Stmt::Return { pos, .. } if self.ctx().defer_at.is_some() => {
                self.error(
                    *pos,
                    DiagCode::NotAllowedInDefer,
                    vec![("what", s("return"))],
                );
            }
            Stmt::Return { pos, .. } if !self.ctx().label_blocks.is_empty() => {
                self.error(
                    *pos,
                    DiagCode::NotAllowedInLabelBlock,
                    vec![("what", s("return"))],
                );
            }
            Stmt::Return { value, pos } => self.return_stmt(value.as_ref(), *pos, out),
            Stmt::End(pos) if !self.can_leave_label() => self.cannot_leave_label("end", *pos),
            Stmt::End(pos) => {
                let checks = self.invariant_checks(*pos);
                out.extend(checks);
                self.push_stmt(out, StmtKind::End, pos.line);
            }
            Stmt::Command(call) => self.command(call, out),
            Stmt::MethodCall(e, pos) => self.method_call_stmt(e, *pos, out),
            Stmt::Sugar(line) => self.sugar_line(line, out),
            Stmt::Collect(Expr::Turbofish(t), false)
                if self.ctx().collect.last().is_none_or(Option::is_none)
                    && self.turbofish_stmt(t, out) => {}
            Stmt::Collect(e, false)
                if self.ctx().collect.last().is_none_or(Option::is_none)
                    && self.receiver_stmt(e, out) => {}
            Stmt::Collect(e, false) => self.collect_stmt(e, out),
            Stmt::Collect(e, true) => self.spread_stmt(e, out),
            Stmt::Tail(t) => match (&t.stmt, &t.expr) {
                (Some(s), _) => self.stmt(s, out),
                (None, Expr::Turbofish(tf))
                    if self.ctx().collect.last().is_none_or(Option::is_none)
                        && self.turbofish_stmt(tf, out) => {}
                (None, e) => self.collect_stmt(e, out),
            },
            Stmt::Defer { body, pos, .. } => self.defer_stmt(body, *pos, out),
            // Their names are put in the tables when the block starts (`local_names_enter`)
            Stmt::Use { .. } | Stmt::LocalFn { .. } => {}
            // Nesting statements are dispatched by `stmt`
            Stmt::If { .. }
            | Stmt::IfChain { .. }
            | Stmt::WhileLet { .. }
            | Stmt::While { .. }
            | Stmt::For { .. }
            | Stmt::Choice { .. }
            | Stmt::LetElse { .. }
            | Stmt::LetStruct { .. }
            | Stmt::LetTuple { .. }
            | Stmt::Match { .. }
            | Stmt::Select { .. }
            | Stmt::Scope { .. } => {
                unreachable!("stmt が振り分ける")
            }
        }
    }

    /// `let [Type] { field, field as name } = expr`: keeps the value in a hidden local, then binds each field with an
    /// ordinary `let` (so names, scopes, REPL variables and diagnostics are those of `let`).
    pub(super) fn let_struct_stmt(
        &mut self,
        ty: Option<&TyName>,
        binds: &[FieldBind],
        init: &Expr,
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let declared = ty.and_then(|t| self.ty_from_name(t));
        let (found, value) = self.rhs(init, declared.as_ref());
        let value_ty = match (declared, found) {
            (Some(d), Some(f)) if d != f => {
                self.type_mismatch(init.pos(), &d.name(), &f.name());
                return;
            }
            (Some(d), _) => d,
            (None, Some(f)) => f,
            (None, None) => return,
        };
        if !matches!(value_ty, Ty::Struct(..)) {
            self.error(
                init.pos(),
                DiagCode::DestructureNotStruct,
                vec![("type", s(&value_ty.name()))],
            );
            return;
        }
        if let Ty::Struct(n, _) = &value_ty
            && let Some(idx) = crate::value::type_index(&self.types, &n[..])
            && self.private_type_use(idx as u32, init.pos())
        {
            return;
        }
        // A name starting with `$` is not an identifier (scripts cannot refer to it) and is hidden from tools, like other
        // compiler-made locals
        let c = self.ctx();
        let slot = c.locals.len() as u32;
        let hidden = c.hidden_name("$let");
        c.locals.push(LocalInfo {
            name: hidden.clone(),
            ty: value_ty.clone(),
        });
        c.scopes
            .last_mut()
            .expect("スコープ")
            .insert(hidden.clone(), (slot, Some(value_ty)));
        self.push_stmt(
            out,
            StmtKind::Store {
                place: PlaceRef::Local(slot),
                value,
            },
            pos.line,
        );
        let mut seen: Vec<&str> = Vec::new();
        let mut names: Vec<&str> = Vec::new();
        for b in binds {
            if seen.contains(&b.field.as_str()) {
                self.name_error(b.field_pos, DiagCode::DuplicateField, &b.field);
                continue;
            }
            seen.push(&b.field);
            if names.contains(&b.name.as_str()) {
                self.name_error(b.name_pos, DiagCode::DuplicateName, &b.name);
                continue;
            }
            names.push(&b.name);
            let field = Expr::Field(
                Box::new(Expr::Name(hidden.clone(), b.field_pos)),
                b.field.clone(),
                b.field_pos,
                Sep::Dot,
            );
            let st = Stmt::Let {
                name: b.name.clone(),
                name_pos: b.name_pos,
                mutable: b.mutable,
                ty: None,
                init: field,
                pos,
            };
            self.simple_stmt(&st, out);
        }
    }

    /// The diagnostic for statements that cannot be written inside a `fn` (or a value block).
    pub(super) fn not_allowed_in_fn(&mut self, what: &str, pos: Pos) {
        let code = if self.in_fn() {
            DiagCode::NotAllowedInFn
        } else if self
            .cur
            .as_ref()
            .and_then(|c| c.defer_at)
            .is_some_and(|(_, v)| v == self.value_depth)
        {
            DiagCode::NotAllowedInDefer
        } else if self.head_depths.last() == Some(&self.value_depth) {
            DiagCode::StopInMutHead
        } else if self.value_kinds.last() == Some(&true) {
            DiagCode::StopInBlockArgument
        } else {
            DiagCode::NotAllowedInValueBlock
        };
        self.error(pos, code, vec![("what", s(what))]);
    }

    /// The diagnostic for `jump` and `end` where [`Compiler::can_leave_label`] is false.
    fn cannot_leave_label(&mut self, what: &str, pos: Pos) {
        let code = if self.in_fn() {
            DiagCode::NotAllowedInFn
        } else if self.ctx().defer_at.is_some() {
            DiagCode::NotAllowedInDefer
        } else {
            DiagCode::StopInBlockArgument
        };
        self.error(pos, code, vec![("what", s(what))]);
    }

    /// `yield` / `yield(expr, …)`: runs the block of the call of this label.
    fn yield_stmt(&mut self, args: &[Expr], pos: Pos, out: &mut Vec<StmtId>) {
        if self.restricted() || self.ctx().collect.iter().any(Option::is_some) {
            self.discard_exprs(args);
            self.not_allowed_in_fn("yield", pos);
            return;
        }
        if !self.ctx().label_blocks.is_empty() {
            self.discard_exprs(args);
            self.error(
                pos,
                DiagCode::NotAllowedInLabelBlock,
                vec![("what", s("yield"))],
            );
            return;
        }
        let Some(yields) = self.ctx().yields.clone() else {
            self.discard_exprs(args);
            self.error(pos, DiagCode::YieldOutsideYieldsLabel, vec![]);
            return;
        };
        let (types, ids): (Vec<Option<Ty>>, Vec<ExprId>) = args
            .iter()
            .enumerate()
            .map(|(i, a)| self.expr_ir(a, yields.get(i).and_then(Option::as_ref)))
            .unzip();
        if yields.len() != args.len() {
            self.arg_count_error("yield", yields.len(), args.len(), pos);
            return;
        }
        for (i, ((want, got), a)) in yields.iter().zip(&types).zip(args).enumerate() {
            self.check_arg_type(("yield", i, None), a, want.as_ref(), got.as_ref());
        }
        let written_args = crate::syntax::canon::args(args);
        let hash = crate::program::fnv1a(&[b"yield", written_args.as_bytes()]);
        let (_, fn_seq) = self.fn_stop(pos);
        let kind = StmtKind::Yield {
            args: ids,
            hash,
            fn_seq,
        };
        self.push_stmt(out, kind, pos.line);
    }

    /// Whether the body of a `fn` is being compiled now.
    pub(super) fn in_fn(&self) -> bool {
        self.cur.as_ref().is_some_and(|c| c.in_fn)
    }

    /// If `@name(...)` is a call of a `fn`, compiles it (called only when it is not a command name). `None` if it is not a
    /// `fn` (the caller makes it `unknown_command`). If `bind` is true, the return value is received (the type is returned);
    /// if false, the return value is discarded.
    pub(super) fn fn_statement(&mut self, call: &CommandCall, bind: bool) -> Option<Typed> {
        let name = call.name.as_str();
        let pos = call.pos;
        let builtin = self.is_statement_builtin(name);
        if let Some(sid) = &call.id
            && (builtin || self.lookup_fn(name).is_some() || self.module_part(name).is_some())
        {
            self.error(
                sid.pos,
                DiagCode::StableIdNotAllowed,
                vec![("id", s(&sid.id)), ("reason", s("fn"))],
            );
        }
        if builtin {
            if bind {
                self.misplaced_command(call, "mid_expr");
                return Some(self.failed());
            }
            return Some(if name == "todo" {
                self.todo_call(&call.args, None, pos)
            } else {
                self.assert_call(name, &call.args, &call.spans, pos)
            });
        }
        if let Some(recv) = self.receiver_for(name) {
            return Some(self.method_expr(&Expr::Name(recv, pos), name, &call.args, pos, bind));
        }
        if let Some(flat) = self.lookup_fn(name) {
            let (ty, id) = self.fn_call(flat, name, &call.args, (pos, bind), Some(&call.spans));
            return Some((ty, id));
        }
        if matches!(self.lookup(name), Some((_, _, Some(Ty::Fn(..))))) {
            return Some(self.call(name, &call.args, pos, Some(&call.spans)));
        }
        let (m, member) = name.rsplit_once("::")?;
        let head = match m.rsplit_once("::") {
            Some((a, b)) => Expr::Qualified(a.to_string(), b.to_string(), pos),
            None => Expr::Name(m.to_string(), pos),
        };
        if let Some(f) = self.inherent_path(&head, member) {
            return Some(self.inherent_path_call(f, &call.args, pos, bind));
        }
        if let Some(r) = self.assoc_fn_call(&head, member, &call.args, pos, bind) {
            return Some(r);
        }
        // `module.name` where the module exists but the `fn` does not
        if let Some(midx) = self.peek_module(m) {
            self.discard_exprs(&call.args);
            self.unknown_function(midx, m, member, pos);
            return Some(self.failed());
        }
        if self.module_last.contains_key(m) && !self.registry.has_namespace(m) {
            self.discard_exprs(&call.args);
            self.module_not_imported(pos, m);
            return Some(self.failed());
        }
        None
    }

    /// If the `module` of `module.name` is a module (this one, `use`d or not), its index.
    pub(super) fn module_part(&self, written: &str) -> Option<usize> {
        let (m, _) = written.rsplit_once("::")?;
        self.module_named(m)
    }

    /// Whether a new local variable `name` would hide a module variable, a host or REPL variable, an import or a `const`
    /// (local variables, parameters and bound names can be hidden).
    pub(super) fn hides_non_local(&self, name: &str) -> bool {
        matches!(self.lookup(name), Some((false, ..)))
            || self.is_import(name)
            || self.is_const(name)
    }

    pub(super) fn declare_local(&mut self, name: &str, pos: Pos, ty: Option<Ty>) -> u32 {
        if self.hides_non_local(name) {
            self.name_error(pos, DiagCode::DuplicateName, name);
        }
        self.warn_if_builtin(name, pos);
        if let Some(t) = &ty {
            let m = self.cur_mod;
            self.local_types.push((m, pos, t.name()));
        }
        let c = self.ctx();
        let slot = c.locals.len() as u32;
        c.locals.push(LocalInfo {
            name: name.to_string(),
            ty: ty.clone().unwrap_or(Ty::Int),
        });
        c.scopes
            .last_mut()
            .expect("スコープ")
            .insert(name.to_string(), (slot, ty));
        if let Some(m) = c.bind_mut.take() {
            c.muts.insert(slot, Some(m));
        }
        c.decl_at.insert(slot, pos);
        slot
    }

    /// Compiles `return`. Checks whether there is a return value, and its type, against the declaration of the label or `fn`.
    pub(super) fn return_stmt(&mut self, value: Option<&Expr>, pos: Pos, out: &mut Vec<StmtId>) {
        let ret = self.ctx().ret.clone();
        let value = match (ret, value) {
            (RetTy::Ty(t), Some(e)) => {
                let (found, id) = self.rhs(e, Some(&t));
                self.expect_ty(e, found, t);
                Some(id)
            }
            (RetTy::Ty(t), None) => {
                self.error(
                    pos,
                    DiagCode::MissingReturnValue,
                    vec![("expected", s(&t.name()))],
                );
                None
            }
            (RetTy::Bad, Some(e)) => {
                let (t, id) = self.rhs(e, None);
                if let Some(rs) = &mut self.ctx().lambda_returns {
                    rs.push((e.pos(), t));
                }
                Some(id)
            }
            (RetTy::Bad, None) => {
                if let Some(rs) = &mut self.ctx().lambda_returns {
                    rs.push((pos, Some(Ty::Unit)));
                }
                None
            }
            (RetTy::None, Some(e)) => {
                self.rhs(e, None);
                self.error(e.pos(), DiagCode::UnexpectedReturnValue, vec![]);
                None
            }
            (RetTy::None, None) => None,
            (RetTy::Never, value) => {
                if let Some(e) = value {
                    self.rhs(e, None);
                }
                let name = self.ctx().name.clone();
                self.name_error(pos, DiagCode::NeverReturns, &name);
                None
            }
        };
        let value = self.contract_exit(value, pos.line, out);
        let value = self.before_return(value, pos, out);
        self.push_stmt(out, StmtKind::Return(value), pos.line);
    }
}

/// The operator of a compound assignment (`+=` is `+`).
fn compound_binop(op: AssignOp) -> Option<BinOp> {
    Some(match op {
        AssignOp::Set => return None,
        AssignOp::Add => BinOp::Add,
        AssignOp::Sub => BinOp::Sub,
        AssignOp::Mul => BinOp::Mul,
        AssignOp::Div => BinOp::Div,
        AssignOp::Rem => BinOp::Rem,
        AssignOp::BitAnd => BinOp::BitAnd,
        AssignOp::BitOr => BinOp::BitOr,
        AssignOp::BitXor => BinOp::BitXor,
        AssignOp::Shl => BinOp::Shl,
        AssignOp::Shr => BinOp::Shr,
    })
}

/// The expression that reads a place written as `module::name` or `name` followed by fields and indices.
pub(super) fn place_expr(
    module: Option<&(String, Pos)>,
    name: &str,
    path: &[PathElem],
    pos: Pos,
) -> Expr {
    let mut place = match module {
        Some((m, mp)) => Expr::Qualified(m.clone(), name.to_string(), *mp),
        None => Expr::Name(name.to_string(), pos),
    };
    for p in path {
        place = match p {
            PathElem::Field(f, fp) => Expr::Field(Box::new(place), f.clone(), *fp, Sep::Dot),
            PathElem::Index(e, ip) => Expr::Index(Box::new(place), Box::new(e.clone()), *ip),
        };
    }
    place
}

/// The place an expression reads, when it is a variable followed by fields and indices (`a.b[i]`).
/// A place written as an optional module, a variable and a path.
pub(super) type Place = (Option<(String, Pos)>, String, Vec<PathElem>);

pub(super) fn place_of(e: &Expr) -> Option<Place> {
    match e {
        Expr::Name(n, _) => Some((None, n.clone(), Vec::new())),
        Expr::Qualified(m, n, mp) => Some((Some((m.clone(), *mp)), n.clone(), Vec::new())),
        Expr::Field(b, f, fp, Sep::Dot) => {
            let (m, n, mut path) = place_of(b)?;
            path.push(PathElem::Field(f.clone(), *fp));
            Some((m, n, path))
        }
        Expr::Index(b, i, ip) => {
            let (m, n, mut path) = place_of(b)?;
            path.push(PathElem::Index((**i).clone(), *ip));
            Some((m, n, path))
        }
        _ => None,
    }
}
