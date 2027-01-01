//! Compilation: generating code for the bodies of labels and functions.

use crate::base::ops::SiteLocals;
use crate::compile::*;

impl Compiler<'_> {
    /// Compiles a label. `flat` is the sequential number across the whole program. Returns the code and whether it may reach
    /// the end.
    pub(in crate::compile) fn label(
        &mut self,
        l: &LabelDecl,
        flat: u32,
    ) -> (LabelCode, bool, LabelRefs) {
        let sig = self.sigs[flat as usize].clone();
        let (local_history, explore_skip) = self.label_attrs(l, &sig.ret);
        self.next_contract = self.contract_of(l, flat, false);
        let (mut ctx, code, falls) = self.body(l, &sig, false);
        let refs = core::mem::take(&mut ctx.refs);
        let code = LabelCode {
            module: self.cur_mod as u32,
            name: l.name.clone(),
            reg: code.reg,
            lines: code.lines,
            locals: ctx.locals,
            params: l.params.len() as u32,
            ret: match sig.ret {
                RetTy::Ty(t) => Some(t),
                _ => None,
            },
            stops: code.stops,
            calls: code.calls,
            local_history,
            explore_skip,
        };
        (code, falls, refs)
    }

    /// Compiles a `fn`. `flat` is an index into `Program::fns`.
    pub(in crate::compile) fn fn_code(&mut self, f: &LabelDecl, flat: u32) -> FnCode {
        let sig = self.fn_sig(flat);
        let outer = self.enter_type_params(&f.type_params, false);
        let self_ty = self
            .inherent_self
            .get(&flat)
            .or_else(|| self.trait_impl_self.get(&flat))
            .and_then(|n| crate::value::type_index(&self.types, n));
        if let Some(i) = self_ty {
            self.modules[self.cur_mod]
                .type_map
                .insert("Self".to_string(), i as u32);
        }
        let target = self.impl_targets.get(&flat).cloned();
        let outer_self = core::mem::replace(&mut self.body_self, target);
        let const_body = self.const_fns.contains_key(&flat).then_some(flat);
        let outer_const = core::mem::replace(&mut self.const_fn_body, const_body);
        self.body_dicts = self.dict_locals(flat);
        let hidden = self.body_dicts.len() as u32;
        self.next_contract = self.contract_of(f, flat, true);
        let by_value = self.impls.iter().find(|im| {
            self.chosen_by_value(im.trait_idx) && im.methods.values().any(|&f| f == flat)
        });
        let by_value = by_value.map(|im| self.traits[im.trait_idx].name.clone());
        let outer_by_value = core::mem::replace(&mut self.body_by_value, by_value);
        self.table_used = false;
        let (ctx, code, _) = self.body(f, &sig, true);
        if self.table_used {
            self.uses_tables.insert(flat);
        }
        self.body_by_value = outer_by_value;
        self.const_fn_body = outer_const;
        self.body_self = outer_self;
        if self_ty.is_some() {
            self.modules[self.cur_mod].type_map.remove("Self");
        }
        self.type_params = outer;
        let fixed = fixed_params(&ctx, f.params.len());
        let mut code = FnCode {
            site: Some(crate::base::ident::join(
                &self.modules[self.cur_mod].name,
                &f.name,
            )),
            module: self.cur_mod as u32,
            name: f.name.clone(),
            reg: code.reg,
            lines: code.lines,
            locals: ctx.locals,
            params: f.params.len() as u32 + hidden,
            captures: 0,
            refs: (0..f.params.len() as u32)
                .filter(|&i| sig.is_mut(i as usize))
                .collect(),
            fixed,
            ret: match sig.ret {
                RetTy::Ty(t) => Some(t),
                _ => None,
            },
        };
        code.uncount_fixed_takes();
        code
    }

    /// Warns about the variables of the body being compiled that are declared with `mut` but never rewritten.
    pub(in crate::compile) fn warn_unused_mut(&mut self) {
        let c = self.ctx();
        let mut unused_mut: Vec<(Pos, String)> = c
            .muts
            .iter()
            .filter_map(|(slot, at)| {
                let at = (*at)?;
                (!c.written.contains(slot)).then(|| (at, c.locals[*slot as usize].name.clone()))
            })
            .collect();
        unused_mut.sort_by_key(|(p, _)| (p.line, p.col));
        for (at, name) in unused_mut {
            self.warn(at, DiagCode::UnusedMut, vec![("name", s(&name))]);
        }
    }

    /// Records the `let` variables of the body that are never read.
    fn record_unused_variables(&mut self) {
        let m = self.cur_mod;
        self.warn_unused_mut();
        let c = self.ctx();
        let unused: Vec<(usize, Pos, String)> = c
            .lets
            .decls
            .iter()
            .filter(|(slot, _, _)| !c.lets.read.contains(slot))
            .map(|(_, name, pos)| (m, *pos, name.clone()))
            .collect();
        self.unused_vars.extend(unused);
    }

    /// Compiles the body of a label or `fn`. Returns the compiler state, the code, and whether it may reach the end.
    pub(in crate::compile) fn body(
        &mut self,
        l: &LabelDecl,
        sig: &Sig,
        in_fn: bool,
    ) -> (LabelCtx, Lowered, bool) {
        let kind = if in_fn {
            crate::tooling::source_map::UnitKind::Fn
        } else {
            crate::tooling::source_map::UnitKind::Label
        };
        let unit = crate::program::written_label(&l.name).to_string();
        self.unit = Some((unit, kind));
        let open_eqs = self.open_eqs.len();
        let mut ctx = LabelCtx::new(l.name.clone(), sig.ret.clone(), in_fn);
        if self.infer_spawn_ret {
            ctx.lambda_returns = Some(Vec::new());
        }
        ctx.yields = sig.yields.clone();
        ctx.lets.params = l.params.len() as u32;
        self.cur = Some(ctx);
        // Parameters are the first local variables
        for (p, ty) in l.params.iter().zip(&sig.params) {
            if self.lookup(&p.name).is_some() || self.is_import(&p.name) || self.is_const(&p.name) {
                self.name_error(p.pos, DiagCode::DuplicateName, &p.name);
            }
            self.warn_if_builtin(&p.name, p.pos);
            let c = self.ctx();
            let slot = c.locals.len() as u32;
            c.locals.push(LocalInfo {
                name: p.name.clone(),
                ty: ty.clone().unwrap_or(Ty::Int),
            });
            c.scopes[0].insert(p.name.clone(), (slot, ty.clone()));
            c.decl_at.insert(slot, p.pos);
            if p.mutable.is_some() {
                c.muts.insert(slot, p.mutable);
            } else if p.mut_ref.is_some() {
                c.muts.insert(slot, None);
            }
        }
        for (name, ty) in core::mem::take(&mut self.body_dicts) {
            let c = self.ctx();
            let slot = c.locals.len() as u32;
            c.locals.push(LocalInfo {
                name: name.clone(),
                ty: ty.clone(),
            });
            c.lets.params += 1;
            c.scopes[0].insert(name, (slot, Some(ty)));
        }
        let turned = match &sig.ret {
            RetTy::Ty(t) if in_fn && *t != Ty::Unit => super::shape::tail_returns(&l.body),
            _ => None,
        };
        let body = turned.as_deref().unwrap_or(&l.body);
        let mut stmts = match self.next_contract.take() {
            Some(c) => self.contract_entry(&c, l.pos.line),
            None => Vec::new(),
        };
        stmts.extend(self.block(body));
        let held = core::mem::take(&mut self.ctx().live.held);
        let fn_live = self.fn_live_check();
        if !self.repl_is_input_label(&l.name) {
            self.record_unused_variables();
        }
        let falls = completes(body, &|n| self.diverging_call(n));
        if falls && let RetTy::Ty(_) = sig.ret {
            self.name_error(l.pos, DiagCode::MissingReturn, &l.name);
        }
        if falls && let RetTy::Never = sig.ret {
            self.name_error(l.pos, DiagCode::NeverReturns, &l.name);
        }
        // End: return to the caller (for a label with no caller, same as `end`). Labels with a return type and `fn`s do not reach
        // the end (if they might, a diagnostic was emitted). REPL input, if it is an expression, finishes keeping the value.
        let tail = if !in_fn && self.repl_is_input_label(&l.name) {
            Tail::Repl(self.repl_input_tail())
        } else if in_fn || matches!(sig.ret, RetTy::None) || self.infer_spawn_ret {
            Tail::Return
        } else {
            Tail::End
        };
        if falls {
            match tail {
                Tail::Return => {
                    self.contract_exit(None, l.pos.line, &mut stmts);
                }
                Tail::End => {
                    let checks = self.invariant_checks(l.pos);
                    stmts.extend(checks);
                }
                _ => {}
            }
        }
        let last = match &tail {
            Tail::Repl(e) => *e,
            _ => None,
        };
        self.settle_places(&stmts, last);
        let mut ctx = self.cur.take().expect("ラベルの途中");
        Self::unpin_moves(&mut ctx);
        self.unit = None;
        for p in core::mem::take(&mut ctx.lets.pending) {
            if !p.slots.iter().any(|s| ctx.lets.assigned.contains(s)) {
                continue;
            }
            let arg = if p.unit_call {
                &mut self.unit_calls[p.call].args[p.arg]
            } else {
                &mut self.calls[p.call].args[p.arg]
            };
            if p.unit_param {
                arg.unit_param = None;
            } else {
                arg.value = None;
                arg.origins.clear();
            }
        }
        self.settle_locals(&mut ctx.locals);
        self.check_open_eqs(open_eqs);
        let mut ir = core::mem::take(&mut ctx.ir);
        if in_fn && sig.has_mut() {
            let slots: Vec<u32> = (0..l.params.len() as u32)
                .filter(|&i| sig.is_mut(i as usize))
                .collect();
            bind_refs(&mut ir, &slots);
        }
        let body = Body {
            ir,
            stmts,
            tail,
            in_fn,
            locals: ctx.locals.len() as u32,
            kinds: crate::ir::local_kinds(&ctx.locals),
            line: l.pos.line,
        };
        let mut code = self.lower_body(&body, l.pos);
        let live = match code.stops.is_empty() && code.calls.is_empty() {
            true => Default::default(),
            false => crate::backend::live_at_stops(&body),
        };
        let site_locals = |seq: u32| {
            let mut needed = live.get(&seq).cloned().unwrap_or_default();
            // A frame without what `#[ensures]` compares goes on without checking it
            needed.retain(|&x| !crate::program::for_contract(&ctx.locals[x as usize].name));
            SiteLocals::new(held.get(&seq).map_or(&[][..], |v| v), &needed)
        };
        for st in &mut code.stops {
            st.locals = site_locals(st.fn_seq);
            st.fn_live = st.fn_live || fn_live.contains(&st.fn_seq);
        }
        for c in &mut code.calls {
            c.locals = site_locals(c.fn_seq);
            c.fn_live = fn_live.contains(&c.fn_seq);
        }
        (ctx, code, falls)
    }

    /// A hidden label that evaluates `expr` and leaves its value on the stack (like the end of REPL input). The first `params`
    /// locals of `ctx` are its parameters.
    pub(in crate::compile) fn expr_label(
        &mut self,
        mut ctx: LabelCtx,
        expr: ExprId,
        name: String,
        pos: Pos,
        params: u32,
    ) -> LabelCode {
        let body = Body {
            ir: core::mem::take(&mut ctx.ir),
            stmts: Vec::new(),
            tail: Tail::Repl(Some(expr)),
            in_fn: false,
            locals: ctx.locals.len() as u32,
            kinds: crate::ir::local_kinds(&ctx.locals),
            line: pos.line,
        };
        let code = self.lower_body(&body, pos);
        LabelCode {
            module: self.cur_mod as u32,
            name,
            reg: code.reg,
            lines: code.lines,
            locals: ctx.locals,
            params,
            ret: None,
            stops: code.stops,
            calls: code.calls,
            local_history: false,
            explore_skip: false,
        }
    }

    /// The code of a lambda body (a `fn` that only returns the expression `body`). `params` is the number of parameters,
    /// `captures` the number of captured values.
    pub(in crate::compile) fn lambda_code(
        &mut self,
        mut ctx: LabelCtx,
        body: ExprId,
        pos: Pos,
        (params, captures, refs): (u32, u32, Vec<u32>),
        ret: Option<Ty>,
    ) -> FnCode {
        let stmt = ctx.ir.stmt(StmtKind::Return(Some(body)), pos.line);
        let mut ir = core::mem::take(&mut ctx.ir);
        if !refs.is_empty() {
            bind_refs(&mut ir, &refs);
        }
        let body = Body {
            ir,
            stmts: vec![stmt],
            tail: Tail::Return,
            in_fn: true,
            locals: ctx.locals.len() as u32,
            kinds: crate::ir::local_kinds(&ctx.locals),
            line: pos.line,
        };
        let code = self.lower_body(&body, pos);
        FnCode {
            site: None,
            module: self.cur_mod as u32,
            name: ctx.name,
            reg: code.reg,
            lines: code.lines,
            locals: ctx.locals,
            params,
            captures,
            refs,
            fixed: 0,
            ret,
        }
    }

    /// Turns a body into register-based code.
    pub(in crate::compile) fn lower_body(&mut self, body: &Body, pos: Pos) -> Lowered {
        match (RegBackend {
            keep_variables: self.keep_variables,
        })
        .lower(body)
        {
            Ok(c) => Lowered {
                reg: Box::new(c.code),
                lines: c.lines,
                stops: c.stops,
                calls: c.calls,
            },
            Err(TooManyRegisters) => {
                // If there are no front-end diagnostics, make it an error later
                let m = self.cur_mod;
                self.reg_overflow.push((m, pos));
                Lowered::default()
            }
        }
    }
}

/// The code of one body made by the backend.
#[derive(Default)]
pub(in crate::compile) struct Lowered {
    pub(in crate::compile) reg: Box<RegCode>,
    pub(in crate::compile) lines: Vec<u32>,
    pub(in crate::compile) stops: Vec<StopInfo>,
    pub(in crate::compile) calls: Vec<CallSite>,
}

/// [`FnCode::fixed`] for the first `params` local variables of a body: those not declared `mut` or `&mut`.
/// Makes the `&mut` parameters (`slots`, in order) refer to the caller's places in the IR of a body. Their reads are not
/// moves (the value stays in the caller's place).
fn bind_refs(ir: &mut crate::ir::Ir, slots: &[u32]) {
    crate::compile::expr::mutref::remap_refs(ir, slots);
    let refs: HashSet<ExprId> = ir
        .exprs
        .iter_enumerated()
        .filter(|(_, e)| matches!(e.kind, ExprKind::Var(PlaceRef::Ref(_))))
        .map(|(i, _)| i)
        .collect();
    ir.movable.retain(|e| !refs.contains(e));
}

pub(in crate::compile) fn fixed_params(ctx: &LabelCtx, params: usize) -> u64 {
    (0..params.min(64))
        .filter(|&i| !ctx.muts.contains_key(&(i as u32)))
        .fold(0, |bits, i| bits | (1 << i))
}

/// [`FnCode::fixed`] with all of the first `params` parameters (for a body the compiler makes that only reads them).
pub(in crate::compile) fn all_params(params: u32) -> u64 {
    if params >= 64 {
        u64::MAX
    } else {
        (1u64 << params) - 1
    }
}
