//! Compilation: fibers (`spawn`, `Fiber<T>` and its methods) and channels (`channel()`, `Sender<T>`, `Receiver<T>`).

use crate::compile::*;
use crate::ir::LabelCallee;
use crate::program::{ARM_LABEL, ChanOp};
use crate::syntax::ast::{ExprArm, LabelCall, MatchExpr, ValueBlock};
use crate::value::{FIBER_TYPE, RECEIVER_TYPE, SENDER_TYPE};

/// The methods of `Fiber<T>`.
pub(in crate::compile) const FIBER_METHODS: &[&str] = &["join", "cancel", "is_done"];

/// The methods of `Sender<T>`.
pub(in crate::compile) const SENDER_METHODS: &[&str] = &[
    "send",
    "try_send",
    "subscribe",
    "capacity",
    "is_full",
    "close",
    "is_closed",
];

/// The methods of `Receiver<T>`.
pub(in crate::compile) const RECEIVER_METHODS: &[&str] = &[
    "recv",
    "try_recv",
    "capacity",
    "is_full",
    "len",
    "is_empty",
    "is_closed",
    "lagged",
];

/// Which end of a channel a handle type is (`true` for `Sender<T>`), and its `T`.
pub(in crate::compile) fn channel_end(ty: &Ty) -> Option<(bool, &Ty)> {
    match ty {
        Ty::Struct(n, args) if &n[..] == SENDER_TYPE => Some((true, args.first()?)),
        Ty::Struct(n, args) if &n[..] == RECEIVER_TYPE => Some((false, args.first()?)),
        _ => None,
    }
}

/// Whether `name` is a method of the handle type `ty` (`Fiber`, `Sender`, `Receiver`). `None` when `ty` is not one.
pub(in crate::compile) fn handle_method(ty: &Ty, name: &str) -> Option<bool> {
    if fiber_result(ty).is_some() {
        return Some(FIBER_METHODS.contains(&name));
    }
    let (send, _) = channel_end(ty)?;
    Some(
        if send {
            SENDER_METHODS
        } else {
            RECEIVER_METHODS
        }
        .contains(&name),
    )
}

/// `Fiber<t>`.
pub(in crate::compile) fn fiber_ty(t: Ty) -> Ty {
    Ty::Struct(FIBER_TYPE.into(), vec![t].into())
}

/// The result type of `Fiber<T>`.
pub(in crate::compile) fn fiber_result(ty: &Ty) -> Option<&Ty> {
    match ty {
        Ty::Struct(n, args) if &n[..] == FIBER_TYPE => args.first(),
        _ => None,
    }
}

/// The type of `join` on a `Fiber<T>`: `Result<T, JoinError>`.
fn join_result(result: &Ty) -> Ty {
    let error = Ty::Enum(crate::value::JOIN_ERROR_TYPE.into(), Shared::default());
    Ty::result(result.clone(), error)
}

/// The type of what the wait of `join_next` gives: the index in the `list` and the result, or `None` for an empty `list`.
fn next_wait(result: &Ty) -> Ty {
    Ty::option(Ty::Tuple(vec![Ty::Int, join_result(result)].into()))
}

/// After the wait of `join_next` gave the variable `next`: the statement that removes the fiber from the `list` at the place,
/// and the expression of the value (with `unit`, that of a `Fiber<()>`, whose flow may return something else).
fn next_parts(
    next: &str,
    (name, path): (String, Vec<PathElem>),
    unit: bool,
    pos: Pos,
) -> (Stmt, Expr) {
    let var = |n: &str| Expr::Name(n.to_string(), pos);
    let bind = |n: &str| Pattern::Bind(n.to_string(), pos);
    let some = |index, result| {
        let pair = Pattern::Tuple(vec![index, result], pos);
        Pattern::Some(Box::new(pair), pos)
    };
    let remove = Stmt::ListMethod {
        module: None,
        name,
        path,
        method: "remove".to_string(),
        method_pos: pos,
        args: vec![var("$at")],
        pos,
    };
    let arm = |pattern, body| MatchArm {
        pattern,
        guard: None,
        body,
        pos,
    };
    let remove = Stmt::Match {
        scrutinee: var(next),
        arms: vec![
            arm(some(bind("$at"), Pattern::Wild(pos)), vec![remove]),
            arm(Pattern::Wild(pos), Vec::new()),
        ],
        pos,
    };
    let of = |name: &str, content| Pattern::Variant {
        head: None,
        name: name.to_string(),
        args: vec![content],
        pos,
    };
    let ctor = |name: &str, content| {
        let spans = Box::default();
        Expr::Some(
            Box::new(Expr::Call(name.to_string(), vec![content], pos, spans)),
            pos,
        )
    };
    let wild = || Pattern::Wild(pos);
    let mut arms = if unit {
        vec![
            (
                some(wild(), of("Ok", wild())),
                ctor("Ok", Expr::Tuple(Vec::new(), pos)),
            ),
            (
                some(wild(), of("Err", bind("$end"))),
                ctor("Err", var("$end")),
            ),
        ]
    } else {
        let got = Expr::Some(Box::new(var("$end")), pos);
        vec![(some(wild(), bind("$end")), got)]
    };
    arms.push((Pattern::None(pos), Expr::None(pos)));
    let arms = arms
        .into_iter()
        .map(|(pattern, value)| ExprArm {
            pattern,
            guard: None,
            body: ValueBlock {
                stmts: Vec::new(),
                value: Some(value),
                pos,
                src: Default::default(),
            },
            pos,
        })
        .collect();
    let value = Expr::Match(Box::new(MatchExpr {
        scrutinee: var(next),
        arms,
        pos,
        src: Default::default(),
    }));
    (remove, value)
}

impl Compiler<'_> {
    /// `spawn label(args)` once its label and arguments are checked: the handle of the new fiber.
    #[inline(never)]
    pub(in crate::compile) fn spawn_node(
        &mut self,
        call: &LabelCall,
        written: &str,
        (flat, sig): (u32, &Sig),
        args: Vec<ExprId>,
    ) -> Typed {
        if sig.yields.is_some() {
            self.name_error(call.pos, DiagCode::SpawnYieldsLabel, written);
            return (None, self.error_node());
        }
        if let Some(b) = &call.block {
            self.name_error(b.pos, DiagCode::UnexpectedLabelBlock, written);
            return (None, self.error_node());
        }
        let ret = match &sig.ret {
            RetTy::None | RetTy::Never => Some(Ty::Unit),
            RetTy::Ty(t) => Some(t.clone()),
            RetTy::Bad => None,
        };
        let id = self.node(
            ExprKind::Spawn {
                label: LabelCallee::Label(flat),
                args,
            },
            call.pos.line,
        );
        (ret.map(fiber_ty), id)
    }

    /// Compiles an inline `spawn { ... }` block by synthesizing a hidden label and capturing outer locals by value copy.
    #[inline(never)]
    pub(in crate::compile) fn spawn_block(&mut self, call: &LabelCall) -> Typed {
        let Some(block) = &call.block else {
            return (None, self.error_node());
        };
        self.deprecated_syntax(call.pos, "spawn_block");
        self.spawn_seq += 1;
        let seq = self.spawn_seq;
        let name = format!("{}$spawn{seq}", self.ctx().name);
        let (label, ty, args) = self.hidden_label(name, &block.body, call.pos);
        let id = self.node(ExprKind::Spawn { label, args }, call.pos.line);
        (Some(fiber_ty(ty)), id)
    }

    /// The hidden label `synth_name` that runs `body`: with its return type, and the values of the local variables it takes
    /// from around it.
    fn hidden_label(
        &mut self,
        synth_name: String,
        body: &[Stmt],
        pos: Pos,
    ) -> (LabelCallee, Ty, Vec<ExprId>) {
        let mut bound = Vec::new();
        let mut free = Vec::new();
        super::lambda::free::free_block(body, None, &mut bound, &mut free);
        let mut seen = HashSet::default();
        let mut captures: Vec<(String, u32, Option<Ty>)> = Vec::new();
        for name in free {
            if !seen.insert(name.clone()) {
                continue;
            }
            if let Some((true, slot, ty)) = self.lookup(&name) {
                captures.push((name, slot, ty));
            }
        }
        let flat = self.sigs.len() as u32;
        let slot_idx = self.spawn_labels.len();
        let sig = Sig {
            params: captures.iter().map(|(_, _, ty)| ty.clone()).collect(),
            names: captures.iter().map(|(n, _, _)| n.clone()).collect(),
            ret: RetTy::Bad,
            ..Sig::default()
        };
        self.sigs.push(sig.clone());
        self.spawn_labels.push(None);
        let params: Vec<crate::syntax::ast::Param> = captures
            .iter()
            .map(|(n, _, _)| crate::syntax::ast::Param {
                name: n.clone(),
                pos,
                mut_ref: None,
                mutable: None,
                amp: None,
                ty: crate::syntax::ast::TyName {
                    name: String::new(),
                    args: Vec::new(),
                    pos,
                },
                default: None,
            })
            .collect();
        let decl = crate::syntax::ast::LabelDecl {
            name: synth_name.clone(),
            type_params: Vec::new(),
            params,
            ret: None,
            yields: None,
            body: body.to_vec(),
            pos,
            infix: None,
            const_fn: None,
        };
        let saved_cur = self.cur.take();
        let saved_unit = self.unit.take();
        let saved_dicts = core::mem::take(&mut self.body_dicts);
        let saved_infer = core::mem::replace(&mut self.infer_spawn_ret, true);
        let (mut ctx, lowered, falls) = self.body(&decl, &sig, false);
        self.infer_spawn_ret = saved_infer;
        self.body_dicts = saved_dicts;
        self.unit = saved_unit;
        let returns = ctx.lambda_returns.take().unwrap_or_default();
        let mut ret_ty: Option<Ty> = None;
        for (rpos, rty) in returns {
            if let Some(t) = rty {
                match &ret_ty {
                    None => ret_ty = Some(t),
                    Some(prev) if prev == &t => {}
                    Some(prev) => {
                        self.type_mismatch(rpos, &t.name(), &prev.name());
                    }
                }
            }
        }
        let final_ty = ret_ty.unwrap_or(Ty::Unit);
        if falls && final_ty != Ty::Unit {
            self.name_error(pos, DiagCode::MissingReturn, &synth_name);
        }
        let refs = core::mem::take(&mut ctx.refs);
        let code = crate::program::LabelCode {
            module: self.cur_mod as u32,
            name: synth_name,
            reg: lowered.reg,
            lines: lowered.lines,
            locals: ctx.locals,
            params: captures.len() as u32,
            ret: (final_ty != Ty::Unit).then(|| final_ty.clone()),
            stops: lowered.stops,
            calls: lowered.calls,
            local_history: false,
            explore_skip: false,
        };
        self.spawn_labels[slot_idx] = Some((code, falls, refs, self.cur_mod, pos));
        self.cur = saved_cur;
        let mut args = Vec::with_capacity(captures.len());
        for (_, slot, _) in captures {
            self.ctx().lets.read.insert(slot);
            args.push(self.node(ExprKind::Var(PlaceRef::Local(slot)), pos.line));
        }
        (LabelCallee::Label(flat), final_ty, args)
    }

    /// The `select` arm `@command(args) #id` as a hidden label that calls the command: the label, the values of the local
    /// variables it takes, and the type of the return value.
    fn command_arm(&mut self, call: &CommandCall, binds: bool) -> (ExprId, ExprId, Option<Ty>) {
        let line = call.pos.line;
        let failed = |c: &mut Self| {
            let unit = c.node(ExprKind::Const(Value::Unit), line);
            (c.error_node(), unit, None)
        };
        if let Some(kind) = (self.registry.find_command(&call.name))
            .map(|i| i.kind)
            .filter(|k| *k != CommandKind::Stop)
        {
            self.discard_exprs(&call.args);
            self.invalid_command_use(call.pos, &call.name, kind.name(), "select_arm");
            return failed(self);
        }
        // The `#id` is one of the label around the `select`
        let parent = self.ctx().name.clone();
        let name = match &call.id {
            Some(id) => {
                self.ctx().refs.stop_ids.push(id.id.clone());
                if !self.ctx().ids.insert(id.id.clone()) {
                    let args = vec![("id", s(&id.id))];
                    self.error(id.pos, DiagCode::DuplicateStableId, args);
                }
                format!("{parent}{ARM_LABEL}#{}", id.id)
            }
            None => {
                self.ctx().arms += 1;
                format!("{parent}{ARM_LABEL}{}", self.ctx().arms)
            }
        };
        let body = if binds {
            let (var, pos) = ("$value".to_string(), call.pos);
            vec![
                Stmt::Let {
                    name: var.clone(),
                    name_pos: pos,
                    mutable: None,
                    ty: None,
                    init: Expr::Command(Box::new(call.clone())),
                    pos,
                },
                Stmt::Return {
                    value: Some(Expr::Name(var, pos)),
                    pos,
                },
            ]
        } else {
            vec![Stmt::Command(call.clone())]
        };
        let known = self.registry.find_command(&call.name).is_some();
        let errors = self.error_count();
        let (label, ty, args) = self.hidden_label(name, &body, call.pos);
        if !known && self.error_count() == errors {
            // `@f(…)` and `@x.method(…)` never stop
            self.invalid_command_use(call.pos, &call.name, "fn", "select_arm");
            return failed(self);
        }
        let LabelCallee::Label(flat) = label else {
            return failed(self);
        };
        let label = Value::Label(crate::value::LabelId(flat));
        let label = self.node(ExprKind::Const(label), line);
        let args = match args.len() {
            0 => self.node(ExprKind::Const(Value::Unit), line),
            _ => self.node(ExprKind::Tuple(args), line),
        };
        (label, args, Some(ty))
    }

    /// `await x` (`prefix`) or `x.await` of another language. `None` when the type of `x` decides (`x.await`, which can also
    /// be a field).
    #[cold]
    #[inline(never)]
    pub(in crate::compile) fn awaited_expr(
        &mut self,
        x: &Expr,
        prefix: bool,
        pos: Pos,
    ) -> Option<Typed> {
        let called = match x {
            Expr::Call(name, args, ..) if self.lookup(name).is_none() => {
                Some((self.awaited_call(None, name), args))
            }
            Expr::QueryCall(module, name, args, ..) if !self.var_exists(module) => {
                Some((self.awaited_call(Some(module), name), args))
            }
            _ => None,
        };
        if let Some((Some(new), args)) = called {
            self.discard_exprs(args);
            return Some(self.report_await(Some(new), pos));
        }
        // `await h.join()`: the call waits by itself
        if self.wait_head(x, None).is_some() {
            return Some(self.report_await(Some(""), pos));
        }
        if !prefix {
            return None;
        }
        let (ty, _) = self.expr_ir(x, None);
        Some(self.awaited_value(ty.as_ref(), pos))
    }

    /// `await` of a value of the type `ty` (`None` when it is not known).
    #[cold]
    #[inline(never)]
    pub(in crate::compile) fn awaited_value(&mut self, ty: Option<&Ty>, pos: Pos) -> Typed {
        let new = ty.map(|t| {
            ["join", "recv"]
                .into_iter()
                .find(|m| handle_method(t, m) == Some(true))
                .unwrap_or("")
        });
        self.report_await(new, pos)
    }

    /// What to write before a call of a label or a stop command. `None` for other calls.
    fn awaited_call(&self, module: Option<&str>, name: &str) -> Option<&'static str> {
        let (midx, full) = match module {
            None => (Some(self.cur_mod), name.to_string()),
            Some(m) => (
                self.peek_module(m).or_else(|| self.pkg_source(m)),
                format!("{m}::{name}"),
            ),
        };
        if let Some(i) = midx {
            if self.modules[i].fn_map.contains_key(name) {
                return None;
            }
            if self.modules[i].label_map.contains_key(name) {
                return Some("call");
            }
        }
        self.registry
            .find_command(&full)
            .filter(|c| c.kind == CommandKind::Stop)
            .map(|_| "@")
    }

    fn report_await(&mut self, new: Option<&str>, pos: Pos) -> Typed {
        let found = ("await", new.map(ToString::to_string));
        let args = crate::syntax::parser::foreign::args(found);
        self.error(pos, DiagCode::ForeignSyntax, args);
        self.failed()
    }

    /// Whether `head::name` is `Fiber::current` or `Fiber::parent`.
    pub(in crate::compile) fn is_fiber_self(&self, head: &str, name: &str) -> bool {
        matches!(name, "current" | "parent")
            && !self.var_exists(head)
            && (self.md().type_map.get(head))
                .is_some_and(|&t| &self.types[t as usize].name[..] == FIBER_TYPE)
    }

    /// `Fiber::current()` or `Fiber::parent()` (`name`): an `Option<Fiber<()>>`.
    pub(in crate::compile) fn fiber_self(&mut self, name: &str, args: &[Expr], p: Pos) -> Typed {
        let ty = Some(Ty::option(fiber_ty(Ty::Unit)));
        if !args.is_empty() {
            self.discard_exprs(args);
            self.arg_count_error(&format!("Fiber::{name}"), 0, args.len(), p);
            return (ty, self.error_node());
        }
        let parent = name == "parent";
        (ty, self.node(ExprKind::FiberSelf { parent }, p.line))
    }

    /// A method of `Fiber<T>` (`result` is `T`). The receiver is compiled already; `recv` is how it is written.
    #[inline(never)]
    pub(in crate::compile) fn fiber_method(
        &mut self,
        (result, b): (&Ty, ExprId),
        name: &str,
        args: &[Expr],
        pos: Pos,
        recv: Option<&Expr>,
    ) -> Typed {
        if name == "await" {
            self.discard_exprs(args);
            return self.awaited_value(Some(&fiber_ty(result.clone())), pos);
        }
        if !FIBER_METHODS.contains(&name) {
            self.discard_exprs(args);
            self.error(
                pos,
                DiagCode::UnknownMethod,
                vec![
                    ("name", s(name)),
                    ("type", s(&fiber_ty(result.clone()).name())),
                ],
            );
            return self.failed();
        }
        if !args.is_empty() {
            self.discard_exprs(args);
            self.arg_count_error(name, 0, args.len(), pos);
            return self.failed();
        }
        match name {
            "join" => self.wait_node("join", (result, b), pos, recv),
            _ => {
                let done = name == "is_done";
                let id = self.node(ExprKind::FiberOp { fiber: b, done }, pos.line);
                (Some(if done { Ty::Bool } else { Ty::Unit }), id)
            }
        }
    }

    /// Whether the wait `what` can be written at `pos` (reported if not).
    fn can_wait(&mut self, what: &str, pos: Pos) -> bool {
        if self.restricted() {
            self.not_allowed_in_fn(what, pos);
        } else if self.in_repl_module() {
            self.error(pos, DiagCode::ReplNotAllowed, vec![("what", s(what))]);
        } else if self.join_at != Some(pos) {
            self.error(pos, DiagCode::WaitInExpression, vec![("what", s(what))]);
        } else {
            return true;
        }
        false
    }

    /// `xs.join_next()` of a `list` of fibers with the result `result` (`list` is compiled already, `recv` is how it is
    /// written): waits for the first to end, removes it from `xs`, and gives its result as an `Option`.
    #[inline(never)]
    pub(in crate::compile) fn join_next(
        &mut self,
        (result, list): (&Ty, ExprId),
        pos: Pos,
        recv: Option<&Expr>,
    ) -> Typed {
        if !self.can_wait("join_next", pos) {
            return self.failed();
        }
        let Some(place) = self.fibers_place(recv, pos) else {
            return self.failed();
        };
        let (_, fn_seq) = self.fn_stop(pos);
        let line = pos.line;
        let written = recv.map(crate::syntax::canon::expr).unwrap_or_default();
        let unit = self.node(ExprKind::Const(Value::Unit), line);
        let wait = ExprKind::JoinNext {
            items: [list, unit],
            hash: fnv1a(&[b"join_next", written.as_bytes()]),
            fn_seq,
        };
        let wait = self.node(wait, line);
        let mut stmts = Vec::new();
        let next = self.bind_hidden("next", next_wait(result), wait, line, &mut stmts);
        let (remove, value) = next_parts(&next, place, *result == Ty::Unit, pos);
        self.stmt(&remove, &mut stmts);
        let ty = Ty::option(join_result(result));
        let (_, value) = self.expr_ir(&value, Some(&ty));
        let id = self.node(ExprKind::Block { stmts, value }, line);
        (Some(ty), id)
    }

    /// The place of the `list` of a `join_next`: a local variable or a field of one, which no other flow can change during
    /// the wait. `None` (reported) for others.
    fn fibers_place(&mut self, list: Option<&Expr>, pos: Pos) -> Option<(String, Vec<PathElem>)> {
        let place = list.and_then(crate::compile::stmt::place_of);
        if let Some((None, name, path)) = place
            && matches!(self.lookup(&name), Some((true, ..)))
            && path.iter().all(|p| matches!(p, PathElem::Field(..)))
        {
            return Some((name, path));
        }
        self.error(pos, DiagCode::JoinNextNotLocal, vec![]);
        None
    }

    /// `join` or `recv` (`what`): waits in the VM; written only where a stop point can be. Gives `Option<result>`.
    fn wait_node(
        &mut self,
        what: &str,
        (result, b): (&Ty, ExprId),
        pos: Pos,
        recv: Option<&Expr>,
    ) -> Typed {
        if !self.can_wait(what, pos) {
            return self.failed();
        }
        let (_, fn_seq) = self.fn_stop(pos);
        let written = recv.map(crate::syntax::canon::expr).unwrap_or_default();
        let hash = fnv1a(&[what.as_bytes(), written.as_bytes()]);
        let mut id = self.node(
            ExprKind::Join {
                fiber: b,
                hash,
                fn_seq,
            },
            pos.line,
        );
        let ty = if what == "join" {
            if *result == Ty::Unit {
                id = self.node(ExprKind::DropOk(id), pos.line);
            }
            join_result(result)
        } else {
            Ty::option(result.clone())
        };
        (Some(ty), id)
    }

    /// `channel()` / `channel(cap)` / `broadcast()` / `broadcast(cap)`: the element type comes from `hint`, which must be
    /// `(Sender<T>, Receiver<T>)`.
    #[inline(never)]
    pub(in crate::compile) fn channel_call(
        &mut self,
        args: &[Expr],
        hint: Option<&Ty>,
        p: Pos,
        broadcast: bool,
    ) -> Typed {
        let name = if broadcast { "broadcast" } else { "channel" };
        if broadcast {
            self.deprecated_syntax(p, "broadcast");
        }
        if args.len() > 1 || args.iter().any(|a| matches!(a, Expr::Named(..))) {
            self.discard_exprs(args);
            self.arg_count_error(name, 1, args.len(), p);
            return self.failed();
        }
        let cap = args.first().map(|a| {
            let (got, id) = self.expr_ir(a, Some(&Ty::Int));
            self.expect_ty(a, got, Ty::Int);
            id
        });
        let elem = match hint {
            Some(Ty::Tuple(ts)) if ts.len() == 2 => {
                match (channel_end(&ts[0]), channel_end(&ts[1])) {
                    (Some((true, a)), Some((false, b))) if a == b => Some(a.clone()),
                    _ => None,
                }
            }
            _ => None,
        };
        let Some(elem) = elem else {
            match hint {
                Some(t) => self.type_mismatch(p, &t.name(), "(Sender<_>, Receiver<_>)"),
                None => self.error(p, DiagCode::CannotInferType, vec![]),
            }
            return self.failed();
        };
        let id = self.node(
            ExprKind::ChannelNew {
                cap,
                broadcast,
                ty: Box::new(elem.clone()),
            },
            p.line,
        );
        let ty = Ty::Tuple(
            vec![
                Ty::Struct(SENDER_TYPE.into(), vec![elem.clone()].into()),
                Ty::Struct(RECEIVER_TYPE.into(), vec![elem].into()),
            ]
            .into(),
        );
        (Some(ty), id)
    }

    /// A method of `Sender<T>` (`send`) or `Receiver<T>` (`elem` is `T`). The receiver is compiled already.
    #[inline(never)]
    pub(in crate::compile) fn channel_method(
        &mut self,
        (send, elem, b): (bool, &Ty, ExprId),
        name: &str,
        args: &[Expr],
        pos: Pos,
        recv: Option<&Expr>,
    ) -> Typed {
        let methods = if send {
            SENDER_METHODS
        } else {
            RECEIVER_METHODS
        };
        let ty_name = if send { SENDER_TYPE } else { RECEIVER_TYPE };
        if name == "await" {
            self.discard_exprs(args);
            let ty = Ty::Struct(ty_name.into(), vec![elem.clone()].into());
            return self.awaited_value(Some(&ty), pos);
        }
        if !methods.contains(&name) {
            self.discard_exprs(args);
            self.error(
                pos,
                DiagCode::UnknownMethod,
                vec![
                    ("name", s(name)),
                    (
                        "type",
                        s(&Ty::Struct(ty_name.into(), vec![elem.clone()].into()).name()),
                    ),
                ],
            );
            return self.failed();
        }
        let want = usize::from(matches!(name, "send" | "try_send"));
        if args.len() != want || args.iter().any(|a| matches!(a, Expr::Named(..))) {
            self.discard_exprs(args);
            self.arg_count_error(name, want, args.len(), pos);
            return self.failed();
        }
        if name == "recv" {
            return self.wait_node("recv", (elem, b), pos, recv);
        }
        if name == "send" {
            if self.restricted() {
                self.discard_exprs(args);
                self.not_allowed_in_fn("send", pos);
                return self.failed();
            }
            if self.in_repl_module() {
                self.discard_exprs(args);
                self.error(pos, DiagCode::ReplNotAllowed, vec![("what", s("send"))]);
                return self.failed();
            }
            if self.join_at != Some(pos) {
                self.discard_exprs(args);
                self.error(pos, DiagCode::WaitInExpression, vec![("what", s("send"))]);
                return self.failed();
            }
            let a = &args[0];
            let (got, value) = self.expr_ir(a, Some(elem));
            self.expect_ty(a, got, elem.clone());
            let (_, fn_seq) = self.fn_stop(pos);
            let written = recv.map(crate::syntax::canon::expr).unwrap_or_default();
            let hash = fnv1a(&[b"send", written.as_bytes()]);
            let id = self.node(
                ExprKind::ChannelSend {
                    chan: b,
                    value,
                    hash,
                    fn_seq,
                },
                pos.line,
            );
            return (Some(Ty::Unit), id);
        }
        if matches!(name, "subscribe" | "lagged") {
            self.deprecated_syntax(pos, name);
        }
        let (op, ret) = match name {
            "try_send" => (ChanOp::TrySend, Ty::Bool),
            "subscribe" => (
                ChanOp::Subscribe,
                Ty::Struct(RECEIVER_TYPE.into(), vec![elem.clone()].into()),
            ),
            "capacity" => (ChanOp::Capacity, Ty::option(Ty::Int)),
            "is_full" => (ChanOp::IsFull, Ty::Bool),
            "close" => (ChanOp::Close, Ty::Unit),
            "is_closed" => (ChanOp::IsClosed, Ty::Bool),
            "try_recv" => (ChanOp::TryRecv, Ty::option(elem.clone())),
            "len" => (ChanOp::Len, Ty::Int),
            "lagged" => (ChanOp::Lagged, Ty::Int),
            _ => (ChanOp::IsEmpty, Ty::Bool),
        };
        let arg = match args.first() {
            Some(a) => {
                let (got, id) = self.expr_ir(a, Some(elem));
                self.expect_ty(a, got, elem.clone());
                Some(id)
            }
            None => None,
        };
        let id = self.node(ExprKind::ChannelOp { chan: b, op, arg }, pos.line);
        (Some(ret), id)
    }

    /// Warns about a deprecated form of the language, once at each position (a `pub(…)` on a `use` of several names is
    /// resolved for each name).
    pub(in crate::compile) fn deprecated_syntax(&mut self, pos: Pos, what: &str) {
        let module = &self.modules[self.cur_mod].name;
        let seen = self.diags.iter().any(|d| {
            d.code == DiagCode::DeprecatedSyntax
                && (d.line, d.col) == (pos.line, pos.col)
                && d.module == *module
        });
        if !seen {
            self.warn(pos, DiagCode::DeprecatedSyntax, vec![("what", s(what))]);
        }
    }

    /// Compiles `select { ... }`.
    pub(in crate::compile) fn select_stmt(
        &mut self,
        arms: &[crate::syntax::ast::SelectArm],
        else_body: Option<&[Stmt]>,
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        if self.restricted() {
            self.not_allowed_in_fn("select", pos);
            return;
        }
        if self.in_repl_module() {
            self.error(pos, DiagCode::ReplNotAllowed, vec![("what", s("select"))]);
            return;
        }
        let (_, fn_seq) = self.fn_stop(pos);
        let mut hash_parts: Vec<u8> = b"select".to_vec();
        let mut targets = Vec::with_capacity(arms.len() * 2);
        let mut res_tys = Vec::with_capacity(arms.len());
        for arm in arms {
            if matches!(arm.kind, crate::syntax::ast::SelectArmKind::Send(_)) {
                self.deprecated_syntax(arm.pos, "select_send");
            }
            if let Some(g) = &arm.guard {
                self.deprecated_syntax(g.pos(), "select_guard");
            }
            match &arm.kind {
                crate::syntax::ast::SelectArmKind::Recv => hash_parts.push(b'r'),
                crate::syntax::ast::SelectArmKind::Join => hash_parts.push(b'j'),
                crate::syntax::ast::SelectArmKind::JoinNext => hash_parts.push(b'n'),
                crate::syntax::ast::SelectArmKind::Send(v) => {
                    hash_parts.push(b's');
                    hash_parts.extend_from_slice(crate::syntax::canon::expr(v).as_bytes());
                }
                crate::syntax::ast::SelectArmKind::Command => hash_parts.push(b'c'),
            }
            match &arm.target {
                // An arm with an ID is the same arm after its arguments change
                Expr::Command(call) if call.id.is_some() => {
                    let id = call.id.as_ref().map_or("", |i| &i.id);
                    hash_parts.extend_from_slice(id.as_bytes());
                }
                target => {
                    hash_parts.extend_from_slice(crate::syntax::canon::expr(target).as_bytes());
                }
            }
            let guard_slot = arm.guard.as_ref().map(|g| {
                hash_parts.push(b'g');
                hash_parts.extend_from_slice(crate::syntax::canon::expr(g).as_bytes());
                let (got, gid) = self.expr_ir(g, Some(&Ty::Bool));
                self.expect_ty(g, got, Ty::Bool);
                let c = self.ctx();
                let slot = c.locals.len() as u32;
                let hidden = c.hidden_name("$selg");
                c.locals.push(LocalInfo {
                    name: hidden,
                    ty: Ty::Bool,
                });
                self.push_stmt(
                    out,
                    StmtKind::Store {
                        place: PlaceRef::Local(slot),
                        value: gid,
                    },
                    arm.pos.line,
                );
                slot
            });
            let (ty, tid) = match &arm.target {
                Expr::Command(_) => (None, self.error_node()),
                target => self.expr(target),
            };
            let mut tid = tid;
            let mut next = None;
            let (vid, res_ty) = match &arm.kind {
                crate::syntax::ast::SelectArmKind::Command => {
                    let Expr::Command(call) = &arm.target else {
                        unreachable!("コマンドの腕");
                    };
                    if else_body.is_some() {
                        self.error(call.pos, DiagCode::SelectElseWithCommand, vec![]);
                    }
                    let labels = self.sigs.len();
                    let (label, args, ty) = self.command_arm(call, arm.pattern.is_some());
                    // The arm takes its values from the save, so it fits only while it takes the same variables
                    for name in self.sigs.get(labels).into_iter().flat_map(|s| &s.names) {
                        hash_parts.push(b'v');
                        hash_parts.extend_from_slice(name.as_bytes());
                    }
                    tid = label;
                    (args, ty)
                }
                crate::syntax::ast::SelectArmKind::Recv => {
                    let elem = match &ty {
                        Some(t) => match channel_end(t) {
                            Some((false, e)) => Some(e.clone()),
                            _ => {
                                self.type_mismatch(arm.target.pos(), &t.name(), "Receiver<_>");
                                None
                            }
                        },
                        None => None,
                    };
                    let unit = self.node(ExprKind::Const(Value::Unit), arm.pos.line);
                    (unit, elem.map(Ty::option))
                }
                crate::syntax::ast::SelectArmKind::Join => {
                    let elem = match &ty {
                        Some(t) => match fiber_result(t) {
                            Some(e) => Some(e.clone()),
                            None => {
                                self.type_mismatch(arm.target.pos(), &t.name(), "Fiber<_>");
                                None
                            }
                        },
                        None => None,
                    };
                    let unit = self.node(ExprKind::Const(Value::Unit), arm.pos.line);
                    (unit, elem.as_ref().map(join_result))
                }
                crate::syntax::ast::SelectArmKind::JoinNext => {
                    let elem = match &ty {
                        Some(Ty::List(t)) => fiber_result(t).cloned(),
                        _ => None,
                    };
                    if let (Some(t), None) = (&ty, &elem) {
                        self.type_mismatch(arm.target.pos(), &t.name(), "list<Fiber<_>>");
                    }
                    if elem.is_some() {
                        next = self
                            .fibers_place(Some(&arm.target), arm.target.pos())
                            .zip(elem.clone());
                    }
                    let unit = self.node(ExprKind::Const(Value::Unit), arm.pos.line);
                    let elem = elem.filter(|_| next.is_some());
                    (unit, elem.as_ref().map(next_wait))
                }
                crate::syntax::ast::SelectArmKind::Send(v) => {
                    let elem = match &ty {
                        Some(t) => match channel_end(t) {
                            Some((true, e)) => Some(e.clone()),
                            _ => {
                                self.type_mismatch(arm.target.pos(), &t.name(), "Sender<_>");
                                None
                            }
                        },
                        None => None,
                    };
                    let (got, vid) = self.expr_ir(v, elem.as_ref());
                    if let Some(expected) = elem {
                        self.expect_ty(v, got, expected);
                    }
                    (vid, Some(Ty::Unit))
                }
            };
            let (tid, vid) = if let Some(slot) = guard_slot {
                let cond1 = self.node(ExprKind::Var(PlaceRef::Local(slot)), arm.pos.line);
                let unit1 = self.node(ExprKind::Const(Value::Unit), arm.pos.line);
                let guarded_tid = self.node(
                    ExprKind::If {
                        cond: cond1,
                        then: tid,
                        otherwise: unit1,
                    },
                    arm.pos.line,
                );
                let guarded_vid = if matches!(
                    arm.kind,
                    crate::syntax::ast::SelectArmKind::Send(_)
                        | crate::syntax::ast::SelectArmKind::Command
                ) {
                    let cond2 = self.node(ExprKind::Var(PlaceRef::Local(slot)), arm.pos.line);
                    let unit2 = self.node(ExprKind::Const(Value::Unit), arm.pos.line);
                    self.node(
                        ExprKind::If {
                            cond: cond2,
                            then: vid,
                            otherwise: unit2,
                        },
                        arm.pos.line,
                    )
                } else {
                    vid
                };
                (guarded_tid, guarded_vid)
            } else {
                (tid, vid)
            };
            targets.push(tid);
            targets.push(vid);
            res_tys.push((res_ty, next));
        }
        if else_body.is_some() {
            hash_parts.push(b'e');
        }
        let mut ir_arms = Vec::with_capacity(arms.len());
        for (arm, (res_ty, next)) in arms.iter().zip(res_tys) {
            self.ctx().scopes.push(HashMap::default());
            let pat = arm
                .pattern
                .as_ref()
                .filter(|_| next.is_none())
                .map(|p| self.lower_irrefutable(p, res_ty.as_ref()));
            let (pat, body) = match next {
                None => (pat, self.block(&arm.body)),
                Some((place, result)) => {
                    // The body first removes the fiber from the list, then binds its result
                    let pos = arm.pos;
                    let given = Pattern::Bind("$next".to_string(), pos);
                    let pat = self.lower_irrefutable(&given, res_ty.as_ref());
                    let unit = result == Ty::Unit;
                    let (remove, value) = next_parts("$next", place, unit, arm.target.pos());
                    let mut body = Vec::new();
                    self.stmt(&remove, &mut body);
                    let mut rest = Vec::new();
                    if let Some(p) = &arm.pattern {
                        // The value alone does not give the type of its error
                        let ty = Ty::option(join_result(&result));
                        let (_, value) = self.expr_ir(&value, Some(&ty));
                        let got = self.bind_hidden("got", ty, value, pos.line, &mut body);
                        rest.push(Stmt::LetTuple {
                            pattern: p.clone(),
                            ty: None,
                            init: Expr::Name(got, pos),
                            pos,
                        });
                    }
                    rest.extend(arm.body.iter().cloned());
                    body.extend(self.block(&rest));
                    (Some(pat), body)
                }
            };
            self.ctx().scopes.pop();
            ir_arms.push(crate::ir::SelectArm {
                pat,
                drop_ok: res_ty == Some(join_result(&Ty::Unit)),
                body,
                line: arm.pos.line,
            });
        }
        let else_ir = else_body.map(|eb| {
            self.ctx().scopes.push(HashMap::default());
            let body = self.block(eb);
            self.ctx().scopes.pop();
            body
        });
        if arms.is_empty() {
            return;
        }
        let hash = fnv1a(&[&hash_parts]);
        self.push_stmt(
            out,
            StmtKind::Select(Box::new(crate::ir::Select {
                targets,
                arms: ir_arms,
                else_body: else_ir,
                hash,
                fn_seq,
            })),
            pos.line,
        );
    }

    /// Compiles `scope { ... }` by emitting `ScopeEnter` and registering `ScopeExit` via the `defer` machinery.
    pub(in crate::compile) fn scope_stmt(
        &mut self,
        body: &[Stmt],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        if self.restricted() {
            self.not_allowed_in_fn("scope", pos);
            return;
        }
        if self.in_repl_module() {
            self.error(pos, DiagCode::ReplNotAllowed, vec![("what", s("scope"))]);
            return;
        }
        self.deprecated_syntax(pos, "scope");
        self.push_stmt(out, StmtKind::ScopeEnter, pos.line);
        self.defer_block_enter();
        let exit_id = self.ctx().ir.stmt(StmtKind::ScopeExit, pos.line);
        let exit_body = vec![exit_id];
        self.push_stmt(out, StmtKind::Defer(exit_body.clone()), pos.line);
        if let Some(b) = self.ctx().defers.last_mut() {
            b.bodies.push(exit_body);
        }
        self.ctx().scopes.push(HashMap::default());
        let inner = self.block(body);
        self.ctx().scopes.pop();
        out.extend(inner);
        self.defer_block_exit(out);
    }
}
