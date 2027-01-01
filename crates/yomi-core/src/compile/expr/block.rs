//! Compilation: block arguments (`f(…) { … }`). A collecting block becomes a hidden `list` that its expression lines push
//! to; a function block becomes a lambda whose body is a value block.

use crate::compile::*;
use crate::syntax::ast::{
    BlockArg, CondTerm, ExprArm, IfCond, IfExpr, Lambda, LambdaParam, MatchExpr, ValueBlock,
    is_stop_call,
};

/// The name of the receiver of a receiver block whose receiver is not named (no script can write it).
pub(in crate::compile) const RECEIVER_NAME: &str = "$recv";

/// The block argument of a call written as the expression `e`, or of the call `e` is reached from through `.`, `[ ]` and
/// `?` (where its stop points can be hoisted into statements).
pub(in crate::compile) fn head_block(mut e: &Expr) -> Option<&BlockArg> {
    loop {
        let args = match e {
            Expr::Call(_, a, ..)
            | Expr::Method(_, _, a, _, _)
            | Expr::CallValue(_, a, _)
            | Expr::QueryCall(_, _, a, ..) => Some(a),
            Expr::Command(c) => Some(&c.args),
            _ => None,
        };
        if let Some(Expr::Block(b)) = args.and_then(|a| a.last()) {
            return Some(b);
        }
        e = match e {
            Expr::Field(x, ..) | Expr::Index(x, ..) | Expr::Try(x, ..) | Expr::Method(x, ..) => x,
            _ => return None,
        };
    }
}

/// Whether the expression is a call that can stop, with or without `?`, or `x.send(v)`.
fn stops(e: &Expr) -> bool {
    match e {
        Expr::Try(e, _) => is_stop_call(e),
        Expr::Method(_, name, args, ..) if name == "send" => args.len() == 1,
        e => is_stop_call(e),
    }
}

/// Whether the statements contain a statement that can stop (or move away): such a block is hoisted so that no temporary
/// is in use at its stop points.
fn can_stop(body: &[Stmt]) -> bool {
    body.iter().any(|st| {
        let mut found = stmt_can_stop(st);
        // Nothing in a value block stops, but `jump` and `end` move away
        if !found {
            crate::syntax::visit::bodies_of_stmt(st, &mut |b, holder| {
                found = found || (holder != crate::syntax::visit::Holder::Block && can_stop(b));
            });
        }
        found
    })
}

fn stmt_can_stop(st: &Stmt) -> bool {
    match st {
        Stmt::Choice { .. }
        | Stmt::Sugar(_)
        | Stmt::Jump { .. }
        | Stmt::End(_)
        | Stmt::Call(_)
        | Stmt::Command(_)
        | Stmt::Yield { .. } => true,
        Stmt::MethodCall(e, _) => stops(e),
        Stmt::Tail(t) => t
            .stmt
            .as_ref()
            .is_some_and(|s| can_stop(core::slice::from_ref(s))),
        Stmt::Let { init: e, .. } | Stmt::Assign { value: e, .. } | Stmt::Collect(e, _) => {
            stops(e) || head_block(e).is_some_and(|b| can_stop(&b.body))
        }
        Stmt::If {
            arms, else_body, ..
        } => arms.iter().any(|(_, b)| can_stop(b)) || can_stop(else_body),
        Stmt::IfChain {
            body, else_body, ..
        } => can_stop(body) || can_stop(else_body),
        Stmt::While { body, .. } | Stmt::For { body, .. } => can_stop(body),
        Stmt::WhileLet { terms, body, .. } => {
            matches!(&terms[..], [CondTerm::Let(_, e)] if is_stop_call(e)) || can_stop(body)
        }
        Stmt::Match {
            scrutinee, arms, ..
        } => is_stop_call(scrutinee) || arms.iter().any(|a| can_stop(&a.body)),
        Stmt::Select { .. } => true,
        Stmt::Scope { body, .. } => can_stop(body),
        Stmt::LetElse {
            init, else_body, ..
        } => stops(init) || can_stop(else_body),
        Stmt::LetStruct { init, .. } | Stmt::LetTuple { init, .. } => stops(init),
        Stmt::ListMethod { method, args, .. }
            if (crate::syntax::ast::is_wait_name(method) && args.is_empty())
                || (method == "send" && args.len() == 1) =>
        {
            true
        }
        Stmt::ListMethod { .. }
        | Stmt::Break(..)
        | Stmt::Continue(..)
        | Stmt::Return { .. }
        | Stmt::Use { .. }
        | Stmt::LocalFn { .. }
        | Stmt::Defer { .. } => false,
    }
}

/// A `loop` read as an expression, as the statement.
#[inline(never)]
fn loop_stmt(l: &crate::syntax::ast::LoopExpr) -> Stmt {
    Stmt::While {
        cond: Expr::Bool(true, l.pos),
        body: l.body.clone(),
        label: l.label.clone(),
        is_loop: true,
        pos: l.pos,
    }
}

/// The items of a function block as a value block: the last item is an expression line, or an `if` with `else` or a
/// `match` whose every branch ends in such a value (read as an `if` / `match` expression).
pub(in crate::compile) fn value_block_of(body: &[Stmt], pos: Pos) -> Option<ValueBlock> {
    let (last, stmts) = body.split_last()?;
    let value = match last {
        Stmt::Collect(e, false) => e.clone(),
        other => value_stmt(other)?,
    };
    Some(ValueBlock {
        stmts: stmts.to_vec(),
        value: Some(value),
        pos,
        src: Default::default(),
    })
}

/// [`value_block_of`] for a branch, which can also end with a statement that leaves.
fn branch_of(body: &[Stmt], pos: Pos) -> Option<ValueBlock> {
    if body.last().is_some_and(Stmt::leaves) {
        return Some(ValueBlock {
            stmts: body.to_vec(),
            value: None,
            pos,
            src: Default::default(),
        });
    }
    value_block_of(body, pos)
}

/// An `if` / `match` statement as an expression, when every branch ends in a value or leaves (and not all of them leave).
fn value_stmt(st: &Stmt) -> Option<Expr> {
    let e = value_stmt_branches(st)?;
    let gives = match &e {
        Expr::If(i) => i.then.value.is_some() || i.otherwise.value.is_some(),
        Expr::Match(m) => m.arms.iter().any(|a| a.body.value.is_some()),
        _ => true,
    };
    gives.then_some(e)
}

fn value_stmt_branches(st: &Stmt) -> Option<Expr> {
    match st {
        Stmt::IfChain {
            terms,
            body,
            else_body,
            pos,
        } if !else_body.is_empty() => Some(Expr::If(Box::new(IfExpr {
            cond: IfCond::Chain(terms.clone()),
            then: branch_of(body, *pos)?,
            otherwise: branch_of(else_body, *pos)?,
            pos: *pos,
        }))),
        Stmt::If {
            arms,
            else_body,
            pos,
        } if !else_body.is_empty() => {
            let mut otherwise = branch_of(else_body, *pos)?;
            for (cond, body) in arms.iter().rev() {
                let then = branch_of(body, cond.pos())?;
                let ie = IfExpr {
                    cond: IfCond::Expr(cond.clone()),
                    then,
                    otherwise,
                    pos: cond.pos(),
                };
                otherwise = ValueBlock {
                    stmts: Vec::new(),
                    value: Some(Expr::If(Box::new(ie))),
                    pos: cond.pos(),
                    src: Default::default(),
                };
            }
            otherwise.value
        }
        Stmt::Match {
            scrutinee,
            arms,
            pos,
        } => {
            let arms = arms
                .iter()
                .map(|a| {
                    Some(ExprArm {
                        pattern: a.pattern.clone(),
                        guard: a.guard.clone(),
                        body: branch_of(&a.body, a.pos)?,
                        pos: a.pos,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Expr::Match(Box::new(MatchExpr {
                scrutinee: scrutinee.clone(),
                arms,
                pos: *pos,
                src: Default::default(),
            })))
        }
        _ => None,
    }
}

impl Compiler<'_> {
    /// Compiles a statement whose expression is a call with a collecting block that can stop: the arguments are stored in
    /// hidden local variables and the block runs as statements, before the statement itself. Returns false (compiling
    /// nothing) for other statements.
    pub(in crate::compile) fn hoisted_stmt(&mut self, st: &Stmt, out: &mut Vec<StmtId>) -> bool {
        let head = match st {
            Stmt::Let { init: e, .. }
            | Stmt::LetStruct { init: e, .. }
            | Stmt::Assign { value: e, .. }
            | Stmt::Collect(e, false) => head_block(e),
            Stmt::Command(c) => match c.args.last() {
                Some(Expr::Block(b)) => Some(&**b),
                _ => None,
            },
            _ => None,
        };
        let Some(b) = head else {
            return false;
        };
        if self.restricted() || !can_stop(&b.body) {
            return false;
        }
        let saved_hoist = self.ctx().hoist.replace(b.pos);
        let saved_pre = core::mem::take(&mut self.ctx().pre);
        let mut tmp = Vec::new();
        self.stmt_in_place(st, &mut tmp);
        let pre = core::mem::replace(&mut self.ctx().pre, saved_pre);
        self.ctx().hoist = saved_hoist;
        out.extend(pre);
        out.extend(tmp);
        true
    }

    /// While hoisting the call whose arguments are `args`: stores the value of the `i`-th argument (not the block) in a
    /// hidden local variable and gives an expression that reads it, so that it is evaluated before the block. Otherwise
    /// returns `id` as is.
    pub(in crate::compile) fn hoist_arg(
        &mut self,
        args: &[Expr],
        i: usize,
        ty: Option<&Ty>,
        id: ExprId,
    ) -> ExprId {
        let hoisting = match (self.cur.as_ref().and_then(|c| c.hoist), args.last()) {
            (Some(at), Some(Expr::Block(b))) => b.pos == at && i + 1 < args.len(),
            _ => false,
        };
        if !hoisting {
            return id;
        }
        let line = args[i].pos().line;
        let slot = self.hidden_local("arg", ty.cloned().unwrap_or(Ty::Int));
        let st = self.ctx().ir.stmt(
            StmtKind::Store {
                place: PlaceRef::Local(slot),
                value: id,
            },
            line,
        );
        self.ctx().pre.push(st);
        self.node(ExprKind::Var(PlaceRef::Local(slot)), line)
    }

    /// A hidden local variable (`$blk<number>.<what>`; it cannot collide with script names).
    pub(in crate::compile) fn hidden_local(&mut self, what: &str, ty: Ty) -> u32 {
        let c = self.ctx();
        let n = c
            .locals
            .iter()
            .filter(|l| l.name.starts_with("$blk"))
            .count();
        c.locals.push(LocalInfo {
            name: format!("$blk{n}.{what}"),
            ty,
        });
        c.locals.len() as u32 - 1
    }

    /// A block argument in the place of a parameter of type `hint`.
    pub(in crate::compile) fn block_arg(&mut self, b: &BlockArg, hint: Option<&Ty>) -> Typed {
        match hint {
            Some(Ty::List(elem)) => self.collect_block(b, Some(elem), None),
            Some(Ty::Fn(ps, r)) => self.fn_block(b, Some(ps), Some(r)),
            Some(other) => {
                let t = other.name();
                self.error(
                    b.pos,
                    DiagCode::BlockArgumentType,
                    vec![("name", s(&b.callee)), ("type", s(&t))],
                );
                self.failed()
            }
            None => {
                self.error(b.pos, DiagCode::CannotInferType, vec![]);
                self.failed()
            }
        }
    }

    /// The built-in `collect(items)`: gives `items` as is (with a block argument, collects values of any type).
    pub(in crate::compile) fn collect_call(
        &mut self,
        args: &[Expr],
        hint: Option<&Ty>,
        p: Pos,
    ) -> Typed {
        if args.len() != 1 || matches!(args[0], Expr::Named(..)) {
            self.discard_exprs(args);
            self.arg_count_error("collect", 1, args.len(), p);
            return self.failed();
        }
        let (t, id) = match (&args[0], hint) {
            (Expr::Block(b), Some(Ty::List(elem))) => self.collect_block(b, Some(elem), None),
            (Expr::Block(b), _) => self.collect_block(b, None, None),
            (a, _) => self.expr_ir(a, hint),
        };
        match t {
            Some(Ty::List(_)) | None => (t, id),
            Some(other) => {
                self.type_mismatch(args[0].pos(), "list<_>", &other.name());
                self.failed()
            }
        }
    }

    /// A function block: a lambda whose body is the block as a value block.
    pub(in crate::compile) fn fn_block(
        &mut self,
        b: &BlockArg,
        params: Option<&[Ty]>,
        ret: Option<&Ty>,
    ) -> Typed {
        let mut body = b.clone();
        body.params.clear();
        body.value = true;
        // A receiver block: the first parameter is `&mut T`; it may be left unnamed (the others are then named)
        let receiver = match params.map(|ps| (ps.first(), ps.len())) {
            Some((Some(Ty::MutRef(t)), n)) => Some(((**t).clone(), n)),
            _ => None,
        };
        let mut names = b.params.clone();
        if let Some((_, n)) = &receiver
            && names.len() + 1 == *n
        {
            names.insert(0, (RECEIVER_NAME.to_string(), b.pos));
        }
        if let Some(first) = names.first_mut()
            && receiver.is_some()
            && first.0 == "_"
        {
            first.0 = RECEIVER_NAME.to_string();
        }
        let pushed = match (&receiver, names.first()) {
            (Some((t, n)), Some((name, _))) if names.len() == *n => {
                self.receivers.push((name.clone(), t.clone()));
                self.receiver_blocks.push((self.cur_mod, b.pos, t.clone()));
                true
            }
            _ => false,
        };
        let l = Lambda {
            params: names
                .iter()
                .map(|(name, pos)| LambdaParam {
                    name: name.clone(),
                    pos: *pos,
                    mutable: None,
                    ty: None,
                    pat: None,
                })
                .collect(),
            ret: None,
            body: Expr::Block(Box::new(body)),
            pos: b.pos,
        };
        let r = self.lambda_expr(&l, params, ret);
        if pushed {
            self.receivers.pop();
        }
        r
    }

    /// The name of the receiver to call the method `name` on, when `name(…)` written without a path inside a receiver
    /// block is a method of the innermost receiver's type (a local variable named `name` comes first).
    pub(in crate::compile) fn receiver_for(&self, name: &str) -> Option<String> {
        let (recv, ty) = self.receivers.last()?;
        if self.cur.is_none() || matches!(self.lookup(name), Some((true, ..))) {
            return None;
        }
        // Still the receiver (not hidden by a variable of the same name)
        if !matches!(self.lookup(recv), Some((true, _, Some(t))) if t == *ty) {
            return None;
        }
        self.receiver_has_method(ty, name).then(|| recv.clone())
    }

    /// Whether `ty` has a method `name` that a receiver block can call without the receiver: a method of an inherent `impl`
    /// of the type, or of a visible trait the type implements.
    fn receiver_has_method(&self, ty: &Ty, name: &str) -> bool {
        if let Ty::Struct(tn, _) | Ty::Enum(tn, _) = ty
            && self.inherent_fn(tn, name).is_some_and(|f| f.has_self)
        {
            return true;
        }
        self.visible_traits().into_iter().any(|(_, t)| {
            self.traits[t]
                .methods
                .iter()
                .any(|m| m.name == name && m.has_self)
                && self.implements(ty, &self.traits[t].name)
        })
    }

    /// A line `name(…)` of a block that calls a method of the receiver: the statement `receiver.name(…)`. False if the line
    /// is not such a call.
    pub(in crate::compile) fn receiver_stmt(&mut self, e: &Expr, out: &mut Vec<StmtId>) -> bool {
        let Expr::Call(name, args, p, _) = e else {
            return false;
        };
        let Some(recv) = self.receiver_for(name) else {
            return false;
        };
        let call = Expr::Method(
            Box::new(Expr::Name(recv, *p)),
            name.clone(),
            args.clone(),
            *p,
            crate::syntax::ast::Sep::Dot,
        );
        self.method_call_stmt(&call, *p, out);
        true
    }

    /// The body of a function block: its items as a value block (the last item is the value).
    pub(in crate::compile) fn block_value(&mut self, b: &BlockArg, hint: Option<&Ty>) -> Typed {
        if let Some(Stmt::Collect(e, true)) = b.body.last() {
            self.expr(e);
            self.error(e.pos(), DiagCode::SpreadOutsideCollect, vec![]);
            return self.failed();
        }
        // The block body of a lambda (or a function block) that returns `()` can end without an expression
        let unit_ok = match &self.ctx().ret {
            RetTy::Ty(t) => *t == Ty::Unit,
            RetTy::Bad => self.ctx().lambda_returns.is_some(),
            RetTy::None | RetTy::Never => false,
        };
        // A last line calling a method of the receiver is then a statement too
        let last_is_call = unit_ok
            && matches!(b.body.last(), Some(Stmt::Collect(Expr::Call(name, ..), false)) if self.receiver_for(name).is_some());
        let vb = match value_block_of(&b.body, b.pos) {
            _ if last_is_call => {
                let mut body = b.body.clone();
                body.push(Stmt::Collect(Expr::Tuple(Vec::new(), b.pos), false));
                value_block_of(&body, b.pos)
            }
            None if unit_ok => {
                let mut body = b.body.clone();
                body.push(Stmt::Collect(Expr::Tuple(Vec::new(), b.pos), false));
                value_block_of(&body, b.pos)
            }
            vb => vb,
        };
        let Some(vb) = vb else {
            let at = match b.body.last() {
                Some(Stmt::Let { pos, .. }) => *pos,
                _ => b.pos,
            };
            self.error(at, DiagCode::ValueBlockWithoutValue, vec![]);
            return self.failed();
        };
        self.value_block(&vb, hint)
    }

    /// A collecting block: runs its items and gives the `list` of the values of its expression lines. `elem` is the element
    /// type (`None` while a type parameter is still open: decided by the first item).
    /// `shape` is the element type with type parameters not yet decided (it gives the module whose names can be written
    /// without `module::`).
    pub(in crate::compile) fn collect_block(
        &mut self,
        b: &BlockArg,
        elem: Option<&Ty>,
        shape: Option<&Ty>,
    ) -> Typed {
        if !b.params.is_empty() {
            self.name_error(b.pos, DiagCode::BlockParamsNotAllowed, &b.callee);
        }
        let hoisted = self.cur.as_ref().and_then(|c| c.hoist) == Some(b.pos);
        let line = b.pos.line;
        let slot = self.hidden_local("list", Ty::list(elem.cloned().unwrap_or(Ty::Int)));
        let empty = self.node(ExprKind::List(Vec::new()), line);
        let mut stmts = Vec::new();
        self.push_stmt(
            &mut stmts,
            StmtKind::Store {
                place: PlaceRef::Local(slot),
                value: empty,
            },
            line,
        );
        let module = elem.or(shape).and_then(|t| self.omit_module(t));
        self.block_modules.push((
            self.cur_mod,
            b.pos,
            module.as_ref().map(|m| m.script.clone()),
        ));
        self.omit.push(module);
        self.ctx().collect.push(Some(Collecting {
            slot,
            elem: elem.cloned(),
        }));
        if !hoisted {
            self.value_depth += 1;
            self.value_kinds.push(true);
        }
        let ids = self.block(&b.body);
        stmts.extend(ids);
        if !hoisted {
            self.value_depth -= 1;
            self.value_kinds.pop();
        }
        let done = self.ctx().collect.pop().flatten();
        self.omit.pop();
        let elem = done.and_then(|c| c.elem);
        let Some(elem) = elem else {
            self.error(b.pos, DiagCode::CannotInferType, vec![]);
            return self.failed();
        };
        let ty = Ty::list(elem);
        self.ctx().locals[slot as usize].ty = ty.clone();
        let value = self.node(ExprKind::Var(PlaceRef::Local(slot)), line);
        if hoisted {
            self.ctx().pre.extend(stmts);
            return (Some(ty), value);
        }
        (Some(ty), self.node(ExprKind::Block { stmts, value }, line))
    }

    /// An expression line of a block argument: pushed to the innermost collecting block's `list`.
    pub(in crate::compile) fn collect_stmt(&mut self, e: &Expr, out: &mut Vec<StmtId>) {
        let target = self.ctx().collect.last().cloned().flatten();
        let Some(c) = target else {
            // `'a: loop {` can be a value or a statement: here nothing takes its value
            if let Expr::Loop(l) = e
                && !l.block
            {
                self.stmt(&loop_stmt(l), out);
                return;
            }
            self.expr(e);
            self.error(e.pos(), DiagCode::UnusedBlockValue, vec![]);
            return;
        };
        let (got, id) = self.expr_ir(e, c.elem.as_ref());
        let want = match &c.elem {
            Some(w) => w.clone(),
            None => {
                let Some(g) = got.clone() else {
                    return;
                };
                if let Some(Some(top)) = self.ctx().collect.last_mut() {
                    top.elem = Some(g.clone());
                }
                g
            }
        };
        self.expect_ty(e, got, want.clone());
        let (_, id) = self.depth_checked((Some(want), id), 1);
        let kind = StmtKind::Mutate {
            place: PlaceRef::Local(c.slot),
            path: Vec::new(),
            indices: Vec::new(),
            operands: vec![id],
            action: Action::Push,
        };
        self.push_stmt(out, kind, e.pos().line);
    }

    /// A `..expr` line of a collecting block: collects every element, as `for x in expr { x }`.
    pub(in crate::compile) fn spread_stmt(&mut self, e: &Expr, out: &mut Vec<StmtId>) {
        let pos = e.pos();
        if !matches!(self.ctx().collect.last(), Some(Some(_))) {
            self.expr(e);
            self.error(pos, DiagCode::SpreadOutsideCollect, vec![]);
            return;
        }
        // The items can decide the type of a literal
        let elem = if matches!(e, Expr::List(..)) || self.position_only(e) {
            let target = self.ctx().collect.last().cloned().flatten();
            target.and_then(|c| c.elem)
        } else {
            None
        };
        let iter = match elem {
            Some(t) => {
                let (got, id) = self.expr_ir(e, Some(&Ty::list(t)));
                Expr::Compiled(got, crate::base::ops::PreparedExpr(id.raw()), pos)
            }
            None => e.clone(),
        };
        let each = Stmt::For {
            key: None,
            var: "$spread".to_string(),
            var_pos: pos,
            muts: None,
            pat: None,
            iter,
            body: vec![Stmt::Collect(Expr::Name("$spread".to_string(), pos), false)],
            label: None,
            pos,
        };
        self.stmt(&each, out);
    }

    /// The module (or package) that declares `elem`, when its names can be written without `module.` in a collecting block
    /// (it is `use`d, and it is not this module).
    fn omit_module(&self, elem: &Ty) -> Option<Omitted> {
        let (Ty::Struct(name, _) | Ty::Enum(name, _)) = elem else {
            return None;
        };
        let (real, _) = name.rsplit_once("::")?;
        let named = |i: usize| {
            let found = self.md().imports.iter().find(|(_, m)| **m == i);
            found.map(|(script, _)| script.clone())
        };
        let owner = self.type_modules.get(&name[..]).copied();
        if let Some(i) = owner.filter(|i| self.pkg_modules.get(real) != Some(i)) {
            let script = named(i).filter(|_| i != self.cur_mod)?;
            return Some(Omitted {
                script,
                rival: None,
            });
        }
        // A module can have the name of a package with a namespace, and be `use`d under another one (`use gfx as mine`)
        self.md().pkg_imports.contains(real).then(|| Omitted {
            script: real.to_string(),
            rival: self.module_index.get(real).and_then(|&i| named(i)),
        })
    }

    /// The module (script name) whose `fn` or query command `name` a call `name(…)` refers to without `module.` inside a
    /// collecting block.
    pub(in crate::compile) fn omitted_fn(&self, name: &str) -> Option<String> {
        let m = &self.omit.last()?.as_ref()?.script;
        let found = match self.import_or_path(m) {
            Some(i) => self.modules[i].fn_map.contains_key(name),
            None => {
                self.pkg_modules
                    .get(m)
                    .is_some_and(|&i| self.modules[i].fn_map.contains_key(name))
                    || self
                        .registry
                        .find_command(&format!("{m}::{name}"))
                        .is_some_and(|c| c.kind == CommandKind::Query)
            }
        };
        found.then(|| m.clone())
    }

    /// The same for a `const` `name`.
    pub(in crate::compile) fn omitted_const(&mut self, name: &str) -> Option<String> {
        let m = self.omit.last()?.as_ref()?.script.clone();
        let i = match self.import_or_path(&m) {
            Some(i) => i,
            None => *self.pkg_modules.get(&m)?,
        };
        self.const_get(i, name).is_some().then_some(m)
    }

    /// Reports `ambiguous_name` when the module of the package's name has the `fn` or `const` `name` too, for a name of
    /// the package `m` written without `module.` (`gfx::dot` of `sketch::gfx`, and `mine::dot` of `use gfx as mine`).
    pub(in crate::compile) fn omitted_clash(&mut self, m: &str, name: &str, pos: Pos) -> bool {
        let rival = self.omit.last().and_then(|o| o.as_ref()?.rival.clone());
        let Some(rival) = rival else {
            return false;
        };
        let Some(i) = self.import_or_path(&rival) else {
            return false;
        };
        if !self.modules[i].fn_map.contains_key(name) && self.const_get(i, name).is_none() {
            return false;
        }
        let paths = [m, rival.as_str()].map(|p| crate::base::ident::join(p, name));
        self.error(
            pos,
            DiagCode::AmbiguousName,
            vec![
                ("name", s(name)),
                ("candidates", DiagArg::List(paths.into())),
            ],
        );
        true
    }
}
