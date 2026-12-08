//! Compilation: generating code for the bodies of labels and functions.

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
        let (mut ctx, code, falls) = self.body(l, &sig, false);
        let refs = std::mem::take(&mut ctx.refs);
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
        };
        (code, falls, refs)
    }

    /// Compiles a `fn`. `flat` is an index into `Program::fns`.
    pub(in crate::compile) fn fn_code(&mut self, f: &LabelDecl, flat: u32) -> FnCode {
        let sig = self.fn_sigs[flat as usize].clone();
        let outer = self.enter_type_params(&f.type_params, false);
        let (ctx, code, _) = self.body(f, &sig, true);
        self.type_params = outer;
        FnCode {
            module: self.cur_mod as u32,
            name: f.name.clone(),
            reg: code.reg,
            lines: code.lines,
            locals: ctx.locals,
            params: f.params.len() as u32,
            captures: 0,
            refs: (0..f.params.len() as u32)
                .filter(|&i| sig.is_mut(i as usize))
                .collect(),
            ret: match sig.ret {
                RetTy::Ty(t) => Some(t),
                _ => None,
            },
        }
    }

    /// Records the `let` variables of the body that are never read.
    fn record_unused_variables(&mut self) {
        let m = self.cur_mod;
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
            crate::tools::source_map::UnitKind::Fn
        } else {
            crate::tools::source_map::UnitKind::Label
        };
        self.unit = Some((l.name.clone(), kind));
        let mut ctx = LabelCtx::new(l.name.clone(), sig.ret.clone(), in_fn);
        ctx.yields = sig.yields.clone();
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
        }
        let stmts = self.block(&l.body);
        self.fn_live_check();
        if !self.repl_is_input_label(&l.name) {
            self.record_unused_variables();
        }
        let falls = completes(&l.body);
        if falls && let RetTy::Ty(_) = sig.ret {
            self.name_error(l.pos, DiagCode::MissingReturn, &l.name);
        }
        // End: return to the caller (for a label with no caller, same as `end`). Labels with a return type and `fn`s do not reach
        // the end (if they might, a diagnostic was emitted). REPL input, if it is an expression, finishes keeping the value.
        let tail = if !in_fn && self.repl_is_input_label(&l.name) {
            Tail::Repl(self.repl_input_tail())
        } else if in_fn || matches!(sig.ret, RetTy::None) {
            Tail::Return
        } else {
            Tail::End
        };
        let mut ctx = self.cur.take().expect("ラベルの途中");
        self.unit = None;
        for (call, arg, slots) in std::mem::take(&mut ctx.lets.pending) {
            if slots.iter().any(|s| ctx.lets.assigned.contains(s)) {
                self.calls[call].args[arg].value = None;
            }
        }
        let mut ir = std::mem::take(&mut ctx.ir);
        if in_fn && sig.has_mut() {
            let slots: Vec<u32> = (0..l.params.len() as u32)
                .filter(|&i| sig.is_mut(i as usize))
                .collect();
            crate::compile::expr::mutref::remap_refs(&mut ir, &slots);
            let refs: HashSet<ExprId> = ir
                .exprs
                .iter_enumerated()
                .filter(|(_, e)| matches!(e.kind, ExprKind::Var(PlaceRef::Ref(_))))
                .map(|(i, _)| i)
                .collect();
            ir.movable.retain(|e| !refs.contains(e));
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
        let code = self.lower_body(&body, l.pos);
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
            ir: std::mem::take(&mut ctx.ir),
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
        }
    }

    /// The code of a lambda body (a `fn` that only returns the expression `body`). `params` is the number of parameters,
    /// `captures` the number of captured values.
    pub(in crate::compile) fn lambda_code(
        &mut self,
        mut ctx: LabelCtx,
        body: ExprId,
        pos: Pos,
        params: u32,
        captures: u32,
        ret: Option<Ty>,
    ) -> FnCode {
        let stmt = ctx.ir.stmt(StmtKind::Return(Some(body)), pos.line);
        let body = Body {
            ir: std::mem::take(&mut ctx.ir),
            stmts: vec![stmt],
            tail: Tail::Return,
            in_fn: true,
            locals: ctx.locals.len() as u32,
            kinds: crate::ir::local_kinds(&ctx.locals),
            line: pos.line,
        };
        let code = self.lower_body(&body, pos);
        FnCode {
            module: self.cur_mod as u32,
            name: ctx.name,
            reg: code.reg,
            lines: code.lines,
            locals: ctx.locals,
            params,
            captures,
            refs: Vec::new(),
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
    stops: Vec<StopInfo>,
    calls: Vec<CallSite>,
}
