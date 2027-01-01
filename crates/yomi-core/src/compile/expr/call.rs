//! Compilation: calls of functions and labels, and built-in functions.

use crate::compile::decl::generic::Bindings;
use crate::compile::*;
use crate::ir::LabelCallee;

impl Compiler<'_> {
    /// Arranges the arguments of a call (positional and named) in the order of the callee's parameters. Omitted arguments are
    /// filled with default values (`Expr::Default`). Errors (unknown names, duplicates, wrong order, positional arguments after
    /// named ones, missing ones) emit diagnostics and fill that place with `()` (so as not to also report the number of
    /// arguments).
    ///
    /// When there are no named arguments and no parameters with defaults, returns them as is (a count mismatch becomes
    /// `arg_count` on the caller's side). When there are too many positional arguments, returns only the positional ones.
    pub(in crate::compile) fn arrange_args(
        &mut self,
        callee: &str,
        args: &[Expr],
        params: &[ParamSpec],
        pos: Pos,
    ) -> Vec<Expr> {
        // A block argument fills the last parameter
        if let Some((block @ Expr::Block(b), rest)) = args.split_last()
            && let Some((last, others)) = params.split_last()
        {
            let mut rest = rest.to_vec();
            if let Some(name) = &last.name {
                rest.retain(|a| match a {
                    Expr::Named(arg, _, p) if arg == name => {
                        self.error(
                            *p,
                            DiagCode::DuplicateArgument,
                            vec![("name", s(callee)), ("arg", s(arg))],
                        );
                        false
                    }
                    _ => true,
                });
            }
            // One written in the `( )` by its place
            let named = rest.iter().any(|a| matches!(a, Expr::Named(..)));
            if !named
                && rest.len() == params.len()
                && let (Some(arg), Some(twice)) = (&last.name, rest.pop())
            {
                self.error(
                    twice.pos(),
                    DiagCode::DuplicateArgument,
                    vec![("name", s(callee)), ("arg", s(arg))],
                );
            }
            let mut out = self.arrange_args(callee, &rest, others, b.pos);
            out.push(block.clone());
            return out;
        }
        let named = args.iter().any(|a| matches!(a, Expr::Named(..)));
        let has_default = params.iter().any(|p| p.default.is_some());
        if !named && (!has_default || args.len() >= params.len()) {
            return args.to_vec();
        }
        let positional: Vec<&Expr> = args
            .iter()
            .filter(|a| !matches!(a, Expr::Named(..)))
            .collect();
        if positional.len() > params.len() {
            return positional.into_iter().cloned().collect();
        }
        let mut slots: Vec<Option<Expr>> = vec![None; params.len()];
        let mut last: Option<usize> = None;
        let mut after_named = false;
        let mut reported_positional = false;
        let mut k = 0;
        for a in args {
            match a {
                Expr::Named(arg, value, p) => {
                    after_named = true;
                    let Some(i) = params.iter().position(|q| q.name.as_deref() == Some(arg)) else {
                        self.error(
                            *p,
                            DiagCode::UnknownArgument,
                            vec![("name", s(callee)), ("arg", s(arg))],
                        );
                        continue;
                    };
                    if slots[i].is_some() {
                        self.error(
                            *p,
                            DiagCode::DuplicateArgument,
                            vec![("name", s(callee)), ("arg", s(arg))],
                        );
                    } else if last.is_some_and(|l| l > i) {
                        self.error(
                            *p,
                            DiagCode::ArgumentOutOfOrder,
                            vec![("name", s(callee)), ("arg", s(arg))],
                        );
                        slots[i] = Some(Expr::Default(Value::Unit, *p));
                    } else {
                        slots[i] = Some((**value).clone());
                        last = Some(i);
                    }
                }
                _ => {
                    if after_named {
                        if !reported_positional {
                            self.name_error(a.pos(), DiagCode::PositionalAfterNamed, callee);
                            reported_positional = true;
                        }
                        continue;
                    }
                    slots[k] = Some(a.clone());
                    last = Some(k);
                    k += 1;
                }
            }
        }
        slots
            .into_iter()
            .zip(params)
            .enumerate()
            .map(|(i, (slot, spec))| {
                slot.unwrap_or_else(|| match (&spec.literal, &spec.default) {
                    (Some(lit), _) => Expr::DefaultLiteral(Box::new(lit.clone()), pos),
                    (None, Some(v)) => Expr::Default(v.clone(), pos),
                    (None, None) => {
                        let arg = spec.name.clone().unwrap_or_else(|| i.to_string());
                        self.error(
                            pos,
                            DiagCode::MissingArgument,
                            vec![("name", s(callee)), ("arg", s(&arg))],
                        );
                        Expr::Default(Value::Unit, pos)
                    }
                })
            })
            .collect()
    }

    /// The parameter names and default values of a registry command.
    pub(in crate::compile) fn command_specs(
        params: &[Option<String>],
        defaults: &[Option<Value>],
    ) -> Vec<ParamSpec> {
        params
            .iter()
            .zip(defaults)
            .map(|(n, d)| ParamSpec {
                name: n.clone(),
                default: d.clone(),
                literal: None,
            })
            .collect()
    }

    /// Whether a call written as a statement by this name does not return: the built-in `todo`, or a label or `fn` whose
    /// return type is `!` (`spec/language/03-items/01-functions.md` 3.1).
    pub(in crate::compile) fn diverging_call(&self, written: &str) -> bool {
        if written == "todo" {
            return self.is_builtin_generic("todo");
        }
        if self.lookup(written).is_some() || self.registry.find_command(written).is_some() {
            return false;
        }
        if let Some(f) = self.lookup_fn(written) {
            return matches!(self.fn_sigs[f as usize].ret, RetTy::Never);
        }
        let label = match written.rsplit_once("::") {
            None => self.md().label_map.get(written).copied(),
            Some((m, member)) => {
                let midx = self.peek_module(m).or_else(|| self.pkg_source(m));
                midx.and_then(|i| self.modules[i].label_map.get(member).copied())
            }
        };
        label.is_some_and(|l| matches!(self.sigs[l as usize].ret, RetTy::Never))
    }

    /// Looks up the name of a `fn` written in a script (`name` or `module.name`) without emitting diagnostics.
    /// A plain name is a `fn` of this module. `module.name` is a `fn` of this module or an `use`d module.
    pub(in crate::compile) fn lookup_fn(&self, written: &str) -> Option<u32> {
        match written.rsplit_once("::") {
            None => self.md().fn_map.get(written).copied(),
            Some((m, member)) => {
                let midx = self.peek_module(m).or_else(|| self.pkg_source(m))?;
                self.modules[midx].fn_map.get(member).copied()
            }
        }
    }

    /// A call of a `fn`. If `want_value` is true, the return value is used (a `fn` without a return value gives
    /// `call_without_value`). Returns the return type and the IR expression. With `spans` (a call written by name), a
    /// call without errors is recorded for `Program::unit_calls`.
    pub(in crate::compile) fn fn_call(
        &mut self,
        flat: u32,
        written: &str,
        args: &[Expr],
        (pos, want_value): (Pos, bool),
        spans: Option<&CallSpans>,
    ) -> (Option<Ty>, ExprId) {
        self.deprecated_use(&crate::compile::attrs::DepKey::Fn(flat), pos);
        let errors = self.error_count();
        let r = self.fn_call_checked(flat, written, args, (pos, want_value), Bindings::default());
        if let Some(spans) = spans
            && self.error_count() == errors
        {
            self.record_fn_call(flat, written, args, pos, spans);
        }
        r
    }

    /// Records the arguments of a call for the tools. Apart from `fn_call`, which is on the stack once per nesting level.
    #[inline(never)]
    fn record_fn_call(
        &mut self,
        flat: u32,
        written: &str,
        args: &[Expr],
        pos: Pos,
        spans: &CallSpans,
    ) {
        let name = written.rsplit("::").next().unwrap_or(written);
        if let Some(m) = self
            .modules
            .iter()
            .position(|m| m.fn_map.get(name) == Some(&flat))
        {
            let sig = self.fn_sigs[flat as usize].clone();
            self.record_unit_call(
                (m, name, crate::tooling::source_map::UnitKind::Fn),
                (&sig.names, &sig.params),
                args,
                spans,
                pos,
            );
        }
    }

    /// The number of errors emitted so far.
    pub(in crate::compile) fn error_count(&self) -> usize {
        self.diags
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count()
    }

    /// A call of the `fn` `flat` with some of its type parameters already decided (`seed`, by the name renamed with
    /// `fresh`): those of an `impl` decided by the type it is called on (`Pair::<One>::size()`).
    pub(in crate::compile) fn fn_call_checked(
        &mut self,
        flat: u32,
        written: &str,
        args: &[Expr],
        (pos, want_value): (Pos, bool),
        seed: Bindings,
    ) -> (Option<Ty>, ExprId) {
        if self.impure_use(pos, "fn")
            || self.private_fn_use(written, pos)
            || self.const_fn_callee(flat, written, pos)
        {
            self.discard_exprs(args);
            return self.failed();
        }
        let sig = self.fn_sigs[flat as usize].clone();
        let arranged = self.arrange_args(written, args, &sig.specs(), pos);
        let args = arranged.as_slice();
        if self.is_generic(flat) {
            return self.generic_call(flat, written, args, (pos, want_value), seed);
        }
        let start = self.ref_log.len();
        let mut direct = Vec::new();
        let (types, ids): (Vec<Option<Ty>>, Vec<ExprId>) = args
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let Some(hint) = sig.params.get(i) else {
                    self.discard_exprs(core::slice::from_ref(a));
                    return (None, self.error_node());
                };
                let hint = hint.as_ref();
                let name = sig.names.get(i).map(String::as_str);
                let is_mut = sig.is_mut(i);
                let (t, id) = self.arg_ir((written, i, name), a, hint, is_mut, &mut direct);
                let id = if is_mut {
                    id
                } else {
                    self.hoist_arg(args, i, t.as_ref(), id)
                };
                (t, id)
            })
            .unzip();
        self.check_ref_conflicts(start, &direct, pos);
        self.fn_call_made((flat, written, &sig), args, (types, ids), (pos, want_value))
    }

    /// Checks the types of the compiled arguments and makes the call. Apart from `fn_call_checked`, which is on the stack
    /// once per nesting level.
    #[inline(never)]
    fn fn_call_made(
        &mut self,
        (flat, written, sig): (u32, &str, &Sig),
        args: &[Expr],
        (types, ids): (Vec<Option<Ty>>, Vec<ExprId>),
        (pos, want_value): (Pos, bool),
    ) -> Typed {
        if sig.params.len() != args.len() {
            self.arg_count_error(written, sig.params.len(), args.len(), pos);
        } else {
            for (i, ((want, got), a)) in sig.params.iter().zip(&types).zip(args).enumerate() {
                let param = sig.names.get(i).map(String::as_str);
                self.check_arg_type((written, i, param), a, want.as_ref(), got.as_ref());
            }
        }
        let id = self.node(ExprKind::CallFn { f: flat, args: ids }, pos.line);
        match &sig.ret {
            RetTy::None => {
                if want_value {
                    return self.unit_of_call(pos, written, id);
                }
                (None, id)
            }
            RetTy::Ty(t) => (Some(t.clone()), id),
            RetTy::Never => (Some(self.call_hint(pos).unwrap_or(Ty::Unit)), id),
            RetTy::Bad => (None, id),
        }
    }

    /// The diagnostic for an undeclared `fn` (`module.name`). Close names are chosen from that module's `fn`s.
    pub(in crate::compile) fn unknown_function(
        &mut self,
        midx: usize,
        module: &str,
        member: &str,
        pos: Pos,
    ) {
        if self.modules[midx].poisoned.contains(member) {
            return;
        }
        let fns: Vec<String> = self.modules[midx]
            .fn_map
            .keys()
            .map(|f| format!("{module}::{f}"))
            .collect();
        let candidates: Vec<&str> = fns
            .iter()
            .map(String::as_str)
            .chain(self.registry.command_names())
            .collect();
        let written = format!("{module}::{member}");
        let found = suggest_call(&written, &candidates);
        self.error(pos, DiagCode::UnknownFunction, name_args(&written, found));
    }

    /// A label call (`call`). Checks the arguments and makes an IR expression. `want_value` tells whether it is written where
    /// the return value is received (the right-hand side of `let` or `=`). Returns the return type (`None` if no value) and
    /// the IR expression.
    pub(in crate::compile) fn label_call(
        &mut self,
        call: &LabelCall,
        want_value: bool,
    ) -> (Option<Ty>, ExprId) {
        let what = if call.spawn { "spawn" } else { "call" };
        if self.restricted() {
            self.not_allowed_in_fn(what, call.pos);
            return (None, self.error_node());
        }
        if call.spawn && self.in_repl_module() {
            self.error(call.pos, DiagCode::ReplNotAllowed, vec![("what", s(what))]);
            return (None, self.error_node());
        }
        if call.is_inline_spawn() {
            return self.spawn_block(call);
        }
        if let Some(held) = self.held_label(call) {
            return self.held_label_call(call, held, want_value);
        }
        let errors = self.error_count();
        let resolved = self.resolve_label(&call.target, call.pos);
        let arranged = match &resolved {
            Some((_, sig)) => {
                let written = call.target.written();
                self.arrange_args(&written, &call.args, &sig.specs(), call.pos)
            }
            None => call.args.clone(),
        };
        let (types, ids): (Vec<Option<Ty>>, Vec<ExprId>) = arranged
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let hint = resolved
                    .as_ref()
                    .and_then(|(_, sig)| sig.params.get(i))
                    .and_then(Option::as_ref);
                self.expr_ir(a, hint)
            })
            .unzip();
        let Some((flat, sig)) = resolved else {
            return (None, self.error_node());
        };
        let (_, fn_seq) = if call.spawn {
            (false, 0)
        } else {
            self.fn_stop(call.pos)
        };
        let written = call.target.written();
        if sig.params.len() != arranged.len() {
            self.arg_count_error(&written, sig.params.len(), arranged.len(), call.pos);
        } else {
            for (i, ((want, got), a)) in sig.params.iter().zip(&types).zip(&arranged).enumerate() {
                let param = sig.names.get(i).map(String::as_str);
                self.check_arg_type((&written, i, param), a, want.as_ref(), got.as_ref());
            }
        }
        if self.error_count() == errors
            && let Some(m) = self
                .modules
                .iter()
                .position(|m| m.label_map.get(&call.target.name) == Some(&flat))
        {
            self.record_unit_call(
                (
                    m,
                    &call.target.name,
                    crate::tooling::source_map::UnitKind::Label,
                ),
                (&sig.names, &sig.params),
                &call.args,
                &call.spans,
                call.pos,
            );
            let kind = if call.spawn {
                crate::tooling::source_map::TransitionKind::Spawn
            } else {
                crate::tooling::source_map::TransitionKind::Call
            };
            self.record_label_transition(m, &call.target.name, kind, call.pos);
        }
        self.ctx().refs.targets.push(flat);
        if call.spawn {
            return self.spawn_node(call, &written, (flat, &sig), ids);
        }
        let written_args = crate::syntax::canon::args(&call.args);
        let hash = fnv1a(&[b"call", written.as_bytes(), written_args.as_bytes()]);
        let site_id = self.call_id(call);
        let block = self.label_block(call, &written, sig.yields.as_deref());
        let id = self.node(
            ExprKind::CallLabel {
                label: LabelCallee::Label(flat),
                args: ids,
                hash,
                id: site_id,
                block,
                fn_seq,
            },
            call.pos.line,
        );
        match sig.ret {
            RetTy::None => {
                if want_value {
                    return self.unit_of_call(call.pos, &written, id);
                }
                (None, id)
            }
            RetTy::Ty(t) => (Some(t), id),
            RetTy::Never => (Some(self.call_hint(call.pos).unwrap_or(Ty::Unit)), id),
            RetTy::Bad => (None, id),
        }
    }

    /// The type of a declared label as a value. `None` if it takes a block or its declaration is wrong.
    pub(in crate::compile) fn label_type(&self, flat: u32) -> Option<Ty> {
        let sig = self.sigs.get(flat as usize)?;
        if sig.yields.is_some() {
            return None;
        }
        let ret = match &sig.ret {
            RetTy::Ty(t) => t.clone(),
            RetTy::None | RetTy::Never => Ty::Unit,
            RetTy::Bad => return None,
        };
        let params: Option<Vec<Ty>> = sig.params.iter().cloned().collect();
        Some(Ty::Label(params?.into(), Shared::new(ret)))
    }

    /// The type of the label named as a value, reporting a label that cannot be one.
    pub(in crate::compile) fn label_value_type(
        &mut self,
        flat: u32,
        written: &str,
        pos: Pos,
    ) -> Option<Ty> {
        self.deprecated_use(&crate::compile::attrs::DepKey::Label(flat), pos);
        if self.private_fn_use(written, pos) {
            return None;
        }
        if self.sigs[flat as usize].yields.is_some() {
            self.name_error(pos, DiagCode::LabelNotValue, written);
            return None;
        }
        self.value_labels.insert(flat);
        self.label_type(flat)
    }

    /// Turns the name of a label into a label value.
    #[inline(never)]
    pub(in crate::compile) fn label_value(&mut self, flat: u32, written: &str, pos: Pos) -> Typed {
        if self.impure_use(pos, "fn") || self.const_violation(pos, "fn_value", written) {
            return self.failed();
        }
        let ty = self.label_value_type(flat, written, pos);
        let value = Value::Label(crate::value::LabelId(flat));
        (ty, self.node(ExprKind::Const(value), pos.line))
    }

    /// The label value a label call names, when it does not name a declared label.
    /// The stable ID of a `call`: checked like the IDs of the stop points of the label, and recorded for `assign-ids`.
    fn call_id(&mut self, call: &LabelCall) -> Option<Box<str>> {
        if let Some(sid) = &call.id {
            self.reject_script_syntax("id", sid.pos);
            if !self.ctx().ids.insert(sid.id.clone()) {
                self.error(
                    sid.pos,
                    DiagCode::DuplicateStableId,
                    vec![("id", s(&sid.id))],
                );
            }
        }
        if self.script_allowed(call.pos) {
            self.note_id_site(crate::program::IdLine::Call, call.id.as_ref(), call.id_at);
        }
        call.id.as_ref().map(|i| i.id.as_str().into())
    }

    fn held_label(&mut self, call: &LabelCall) -> Option<Typed> {
        if let Some(place) = &call.place {
            return Some(self.expr_ir(place, None));
        }
        let name = &call.target.name;
        // A variable or a constant of another type is a place too: the call reports the type (`type_mismatch`)
        let (holds, e) = match &call.target.module {
            None => {
                if self.md().label_map.contains_key(name) {
                    return None;
                }
                let holds =
                    self.lookup(name).is_some() || self.const_get(self.cur_mod, name)?.is_some();
                (holds, Expr::Name(name.clone(), call.pos))
            }
            Some((m, at)) => {
                let midx = self.peek_module(m).or_else(|| self.pkg_source(m))?;
                if self.modules[midx].label_map.contains_key(name) {
                    return None;
                }
                let holds = self.modules[midx].global_map.contains_key(name)
                    || self.const_get(midx, name)?.is_some();
                (holds, Expr::Qualified(m.clone(), name.clone(), *at))
            }
        };
        holds.then(|| self.expr_ir(&e, None))
    }

    /// `call place(args)` and `spawn place(args)` of a label value.
    #[inline(never)]
    fn held_label_call(&mut self, call: &LabelCall, (ty, value): Typed, want_value: bool) -> Typed {
        let written = call.target.written();
        let unnamed = self.reject_named(&written, &call.args);
        let args = unnamed.as_slice();
        let ty = match ty {
            Some(t @ Ty::Label(..)) => t,
            other => {
                if let Some(t) = other {
                    self.type_mismatch(call.pos, "label(_)", &t.name());
                }
                self.discard_exprs(args);
                return (None, self.error_node());
            }
        };
        let Ty::Label(params, ret) = &ty else {
            unreachable!("上で確かめた");
        };
        if params.len() != args.len() {
            self.discard_exprs(args);
            self.arg_count_error(&written, params.len(), args.len(), call.pos);
            return (None, self.error_node());
        }
        let mut ids = Vec::with_capacity(args.len());
        for (i, (a, want)) in args.iter().zip(params.iter()).enumerate() {
            let (got, id) = self.expr_ir(a, Some(want));
            self.check_arg_type((&written, i, None), a, Some(want), got.as_ref());
            ids.push(id);
        }
        if let Some(b) = &call.block {
            self.name_error(b.pos, DiagCode::UnexpectedLabelBlock, &written);
            return (None, self.error_node());
        }
        let ret = (**ret).clone();
        let kind = if call.spawn {
            crate::tooling::source_map::TransitionKind::Spawn
        } else {
            crate::tooling::source_map::TransitionKind::Call
        };
        self.record_value_call(&ty, kind, call.pos);
        let label = LabelCallee::Value {
            value,
            ty: Box::new(ty),
        };
        if call.spawn {
            let id = self.node(ExprKind::Spawn { label, args: ids }, call.pos.line);
            return (Some(crate::compile::expr::fiber::fiber_ty(ret)), id);
        }
        let (_, fn_seq) = self.fn_stop(call.pos);
        let written_args = crate::syntax::canon::args(&call.args);
        let hash = fnv1a(&[b"call", written.as_bytes(), written_args.as_bytes()]);
        let site_id = self.call_id(call);
        let id = self.node(
            ExprKind::CallLabel {
                label,
                args: ids,
                hash,
                id: site_id,
                block: None,
                fn_seq,
            },
            call.pos.line,
        );
        match ret {
            Ty::Unit if want_value => self.unit_of_call(call.pos, &written, id),
            Ty::Unit => (None, id),
            t => (Some(t), id),
        }
    }

    /// The block of a label call: checks that the label takes one when the call has one, and compiles it as code of this
    /// label (its values are local variables of a scope of their own).
    fn label_block(
        &mut self,
        call: &LabelCall,
        written: &str,
        yields: Option<&[Option<Ty>]>,
    ) -> Option<Box<crate::ir::LabelBlockIr>> {
        let (b, yields) = match (&call.block, yields) {
            (Some(b), Some(y)) => (b, y),
            (None, Some(_)) => {
                self.name_error(call.pos, DiagCode::MissingLabelBlock, written);
                return None;
            }
            (Some(b), None) => {
                self.name_error(b.pos, DiagCode::UnexpectedLabelBlock, written);
                return None;
            }
            (None, None) => return None,
        };
        if !b.params.is_empty() && b.params.len() != yields.len() {
            self.arg_count_error(written, yields.len(), b.params.len(), b.pos);
        }
        self.ctx().scopes.push(HashMap::default());
        let params = b
            .params
            .iter()
            .enumerate()
            .map(|(i, (name, pos))| {
                let ty = yields.get(i).cloned().flatten();
                if name == "_" {
                    let c = self.ctx();
                    c.locals.push(LocalInfo {
                        name: "$_".to_string(),
                        ty: ty.unwrap_or(Ty::Int),
                    });
                    c.locals.len() as u32 - 1
                } else {
                    self.declare_local(name, *pos, ty)
                }
            })
            .collect();
        let depth = self.ctx().loop_depth;
        self.ctx().label_blocks.push(depth);
        let body = self.block(&b.body);
        self.ctx().label_blocks.pop();
        self.ctx().scopes.pop();
        Some(Box::new(crate::ir::LabelBlockIr { params, body }))
    }

    /// A call written `name(…)`: a `fn` of this module, a variable of a function type or a built-in function. `spans` is
    /// `None` for the infix form.
    pub(in crate::compile) fn call(
        &mut self,
        name: &str,
        args: &[Expr],
        p: Pos,
        spans: Option<&CallSpans>,
    ) -> Typed {
        // Inside a receiver block, a method of the receiver comes before the names of the module
        if let Some(recv) = self.receiver_for(name) {
            return self.method_expr(&Expr::Name(recv, p), name, args, p, true);
        }
        // A `fn` of this module takes priority over a built-in function with the same name
        if let Some(&flat) = self.md().fn_map.get(name) {
            let (t, id) = self.fn_call(flat, name, args, (p, true), spans);
            return (t, id);
        }
        // A variable of a function type takes priority over a built-in function with the same name (a `fn` of the same module
        // takes priority over the variable)
        if let Some((local, slot, ty @ Some(Ty::Fn(..)))) = self.lookup(name) {
            return self.fn_var_call(name, args, p, (local, slot, ty));
        }
        self.call_rest(name, args, p, spans)
    }

    /// A call of a variable of a function type (`f(…)` where `f` holds a function value).
    #[inline(never)]
    fn fn_var_call(
        &mut self,
        name: &str,
        args: &[Expr],
        p: Pos,
        (local, slot, ty): (bool, u32, Option<Ty>),
    ) -> Typed {
        let place = if local {
            self.mark_read(slot);
            PlaceRef::Local(slot)
        } else {
            PlaceRef::Global(slot)
        };
        if !local && (self.impure_use(p, "variable") || self.const_violation(p, "variable", name)) {
            self.discard_exprs(args);
            return self.failed();
        }
        let callee = (ty, self.node(ExprKind::Var(place), p.line));
        self.call_value(callee, name, args, p)
    }

    /// A call of the `const` or module variable `name` of module `m`, written as `e`, when it holds a function value.
    pub(in crate::compile) fn held_fn_call(
        &mut self,
        (m, e): (usize, Expr),
        name: &str,
        args: &[Expr],
        p: Pos,
    ) -> Option<Typed> {
        let holds = match self.modules[m].global_map.get(name) {
            Some((_, t)) => matches!(t, Ty::Fn(..)),
            None => {
                let c = self.const_get(m, name)?;
                matches!(c, Some((_, Ty::Fn(..))))
            }
        };
        if !holds {
            return None;
        }
        let callee = self.expr_ir(&e, None);
        Some(self.call_value(callee, &crate::syntax::canon::expr(&e), args, p))
    }

    /// A call by name that is not of a `fn` of this module or a function value: a command reached by a glob import, a `fn`
    /// of the element type's module in a collecting block, or a built-in function.
    #[inline(never)]
    fn call_rest(&mut self, name: &str, args: &[Expr], p: Pos, spans: Option<&CallSpans>) -> Typed {
        if self.lookup(name).is_none()
            && let Some(r) = self.held_fn_call(
                (self.cur_mod, Expr::Name(name.to_string(), p)),
                name,
                args,
                p,
            )
        {
            return r;
        }
        if let Some(r) = self.glob_query_call(name, args, p, spans) {
            return r;
        }
        // Inside a collecting block, a `fn` or query command of the module of the element type
        if Builtin::from_name(name).is_none()
            && self.lookup(name).is_none()
            && self.registry.command_id(name).is_none()
            && let Some(m) = self.omitted_fn(name)
        {
            if self.omitted_clash(&m, name, p) {
                self.discard_exprs(args);
                return self.failed();
            }
            return self.query_call(&m, name, args, p, (spans, true));
        }
        self.builtin_call(name, args, p)
    }

    /// A call of a built-in function (`name(…)` when no `fn`, variable or command of that name is reached). Kept out of
    /// [`Compiler::call`], which is on the stack once per nesting level of calls.
    #[inline(never)]
    fn builtin_call(&mut self, name: &str, args: &[Expr], p: Pos) -> Typed {
        // Built-in functions do not accept named arguments (their parameters have no names)
        let unnamed = self.reject_named(name, args);
        let args = unnamed.as_slice();
        // `visited(label)`: the name of a label is not read as a value (a label that cannot be a value can be named too)
        let named_label = match args {
            [a] if name == "visited" => match self.visited_label(a) {
                Ok(l) => l,
                Err(()) => return self.failed(),
            },
            _ => None,
        };
        let by_name = named_label.is_some();
        let (types, ids): (Vec<Option<Ty>>, Vec<ExprId>) = match named_label {
            Some(path) => {
                let id = self.node(ExprKind::Const(Value::Str(path.into())), p.line);
                (vec![Some(Ty::Str)], vec![id])
            }
            None => args.iter().map(|a| self.expr_ir(a, None)).unzip(),
        };
        // A variable or command with the same name takes priority over the built-in function. However, variables that are not of
        // function types and commands cannot be called in the form `name(…)`, so it becomes `NameNotCallable`.
        if self.lookup(name).is_some() || self.registry.command_id(name).is_some() {
            self.error(p, DiagCode::NameNotCallable, vec![("name", s(name))]);
            return self.failed();
        }
        let Some(b) = Builtin::from_name(name) else {
            if self.md().label_map.contains_key(name) {
                self.error(p, DiagCode::NameNotCallable, vec![("name", s(name))]);
            } else if name == "old" && !self.md().poisoned.contains(name) {
                self.error(p, DiagCode::OldOutsideEnsures, vec![]);
            } else if !self.md().poisoned.contains(name) && !self.ambiguous_glob(name, p) {
                let candidates: Vec<&str> = BUILTIN_NAMES
                    .iter()
                    .copied()
                    .chain(self.md().fn_map.keys().map(String::as_str))
                    .chain(self.registry.command_names())
                    .collect();
                let found = suggest_call(name, &candidates);
                self.error(p, DiagCode::UnknownFunction, name_args(name, found));
            }
            return self.failed();
        };
        if b == Builtin::Range {
            self.warn(
                p,
                DiagCode::DeprecatedBuiltin,
                vec![("name", s("range")), ("new", s("a..b"))],
            );
        }
        let state = match b {
            Builtin::Random | Builtin::RandomFloat => Some("random"),
            Builtin::Seen => Some("seen"),
            Builtin::Visited => Some("visited"),
            _ => None,
        };
        if let Some(what) = state
            && (self.impure_use(p, what)
                || self.const_violation(p, "builtin", name)
                || (what == "random" && self.contract_impure(p, "random", name)))
        {
            return self.failed();
        }
        if b == Builtin::ToInt
            && let [Some(t @ Ty::Enum(..))] = types.as_slice()
        {
            return self.enum_to_int(t.clone(), (&args[0], ids[0]), p);
        }
        let params = b.params();
        if args.len() != params.len() {
            self.arg_count_error(name, params.len(), args.len(), p);
            return (Some(b.ret()), self.error_node());
        }
        for (i, ((want, got), a)) in params.iter().zip(&types).zip(args).enumerate() {
            if got.is_some() && *got == b.also_accepts() {
                continue;
            }
            // `to_int(c)` of a `char` is its code point
            if b == Builtin::ToInt && *got == Some(Ty::Char) {
                continue;
            }
            // `visited` of a label value
            if b == Builtin::Visited && matches!(got, Some(Ty::Label(..))) {
                continue;
            }
            self.check_arg_type((name, i, None), a, Some(want), got.as_ref());
        }
        if b == Builtin::Visited && !by_name && types.first() == Some(&Some(Ty::Str)) {
            self.warn(
                p,
                DiagCode::DeprecatedBuiltin,
                vec![("name", s("visited(\"…\")")), ("new", s("visited(label)"))],
            );
        }
        // The existence of the string literals of `seen` and `visited` is checked after all labels are compiled
        if matches!(b, Builtin::Seen | Builtin::Visited)
            && let Expr::Str(parts, _) = &args[0]
            && let [StrPart::Text(text, ..)] = parts.as_slice()
        {
            self.literals.push(LiteralArg {
                module: self.cur_mod,
                pos: args[0].pos(),
                seen: matches!(b, Builtin::Seen),
                text: text.clone(),
            });
        }
        let id = self.node(
            ExprKind::Builtin {
                builtin: b,
                args: ids,
            },
            p.line,
        );
        (Some(b.ret()), id)
    }
}

impl Compiler<'_> {
    /// The label an argument of `visited` names (`shop`, `town::shop`), as `module::label`. `None` when it is not the
    /// name of a label (a variable or a constant of that name comes first), `Err` when its module was reported as unknown.
    fn visited_label(&mut self, arg: &Expr) -> Result<Option<String>, ()> {
        let (midx, label) = match arg {
            Expr::Name(n, _) if self.cur.is_some() && self.lookup(n).is_some() => return Ok(None),
            Expr::Name(n, _) if self.md().consts.contains_key(n) => return Ok(None),
            Expr::Name(n, _) => (self.cur_mod, n),
            Expr::Qualified(module, n, p) => match self.resolve_target(module, *p) {
                None => return Err(()),
                Some(Target::Module(midx)) if self.modules[midx].label_map.contains_key(n) => {
                    if self.private_use(midx, n, *p) {
                        return Err(());
                    }
                    (midx, n)
                }
                Some(_) => return Ok(None),
            },
            _ => return Ok(None),
        };
        let m = &self.modules[midx];
        let found = m.label_map.contains_key(label);
        Ok(found.then(|| crate::base::ident::join(&m.name, label)))
    }

    /// `todo()` / `todo(message)`: a runtime error where the code is not written yet. It takes the type of the position
    /// (`()` where the position decides none), so that it can stand in for a value of any type.
    #[inline(never)]
    pub(in crate::compile) fn todo_call(
        &mut self,
        args: &[Expr],
        hint: Option<&Ty>,
        p: Pos,
    ) -> Typed {
        let unnamed = self.reject_named("todo", args);
        let args = unnamed.as_slice();
        if args.len() > 1 {
            self.discard_exprs(args);
            self.arg_count_error("todo", 1, args.len(), p);
            return self.failed();
        }
        let message = args.first().map(|a| {
            let (t, id) = self.expr_ir(a, Some(&Ty::Str));
            self.check_arg_type(("todo", 0, None), a, Some(&Ty::Str), t.as_ref());
            id
        });
        let id = self.node(ExprKind::Todo { message }, p.line);
        (Some(hint.cloned().unwrap_or(Ty::Unit)), id)
    }

    /// `variant_name(e)`: the name of the variant of an `enum` value as declared (`"Walk"` for `Mode::Walk`, `"Gold"` for
    /// `Mood::Gold(3)`), compiled as a `match` over the variants.
    #[inline(never)]
    pub(in crate::compile) fn variant_name_call(&mut self, args: &[Expr], p: Pos) -> Typed {
        let unnamed = self.reject_named("variant_name", args);
        let args = unnamed.as_slice();
        let [arg] = args else {
            self.discard_exprs(args);
            self.arg_count_error("variant_name", 1, args.len(), p);
            return (Some(Ty::Str), self.error_node());
        };
        let (t, id) = self.expr_ir(arg, None);
        let variants: Option<Vec<(String, usize)>> = match &t {
            Some(Ty::Enum(n, _)) => {
                self.types
                    .iter()
                    .find(|d| *d.name == n[..])
                    .and_then(|d| match &d.kind {
                        TypeKind::Enum { variants } => Some(
                            variants
                                .iter()
                                .map(|v| (v.name.to_string(), v.args.len()))
                                .collect(),
                        ),
                        TypeKind::Struct { .. } => None,
                    })
            }
            _ => None,
        };
        let Some(variants) = variants else {
            if let Some(t) = &t {
                self.error(
                    arg.pos(),
                    DiagCode::ArgTypeMismatch,
                    vec![
                        ("name", s("variant_name")),
                        ("arg", s("1")),
                        ("expected", s("enum")),
                        ("found", s(&t.name())),
                    ],
                );
            }
            return (Some(Ty::Str), self.error_node());
        };
        let arms = variants
            .into_iter()
            .map(|(name, n)| crate::ir::ValueArm {
                pat: crate::ir::Pat::Variant(
                    name.clone(),
                    (0..n).map(|_| crate::ir::Pat::Wild).collect(),
                    p.line,
                ),
                guard: None,
                value: self.node(ExprKind::Const(Value::Str(name.into())), p.line),
                line: p.line,
            })
            .collect();
        let m = self.node(
            ExprKind::Match {
                scrutinee: id,
                arms,
            },
            p.line,
        );
        (Some(Ty::Str), m)
    }

    /// `to_int(e)` of an `enum` whose variants have no fields: its discriminant (written as `Name = value`, otherwise the
    /// previous one plus 1, the first 0).
    #[inline(never)]
    fn enum_to_int(&mut self, t: Ty, (arg, id): (&Expr, ExprId), p: Pos) -> Typed {
        let Ty::Enum(n, _) = &t else {
            return self.failed();
        };
        let Some(idx) = crate::value::type_index(&self.types, &n[..]) else {
            return self.failed();
        };
        let variants: Vec<(String, bool)> = match &self.types[idx].kind {
            TypeKind::Enum { variants } => variants
                .iter()
                .map(|v| (v.name.to_string(), v.args.is_empty() && v.fields.is_none()))
                .collect(),
            TypeKind::Struct { .. } => Vec::new(),
        };
        if variants.iter().any(|(_, plain)| !plain) {
            self.check_arg_type(("to_int", 0, None), arg, Some(&Ty::Float), Some(&t));
            return (Some(Ty::Int), self.error_node());
        }
        let discs = self.discriminants.get(&(idx as u32)).cloned();
        let arms = variants
            .into_iter()
            .enumerate()
            .map(|(i, (name, _))| {
                let n = discs.as_ref().map_or(i as i64, |d| d[i]);
                crate::ir::ValueArm {
                    pat: crate::ir::Pat::Variant(name, Vec::new(), p.line),
                    guard: None,
                    value: self.node(ExprKind::Const(Value::Int(n)), p.line),
                    line: p.line,
                }
            })
            .collect();
        let m = self.node(
            ExprKind::Match {
                scrutinee: id,
                arms,
            },
            p.line,
        );
        (Some(Ty::Int), m)
    }

    /// A query command of a package brought in by `use package::*`, called by its name alone.
    #[inline(never)]
    fn glob_query_call(
        &mut self,
        name: &str,
        args: &[Expr],
        p: Pos,
        spans: Option<&CallSpans>,
    ) -> Option<Typed> {
        if (self.md().globs.packages.is_empty() && self.md().command_uses.is_empty())
            || self.lookup(name).is_some()
        {
            return None;
        }
        let (pkg, cmd) = self.glob_command(name, p)?;
        if pkg.is_empty() {
            self.discard_exprs(args);
            return Some(self.failed());
        }
        let outer = self.package_through.replace(pkg.clone());
        let r = self.query_call(&pkg, &cmd, args, p, (spans, true));
        self.package_through = outer;
        Some(r)
    }
}
