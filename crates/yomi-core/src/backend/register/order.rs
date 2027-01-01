//! Operands kept as they were when they were evaluated: a variable read where it is, while a later operand of the same
//! expression writes it (`c + bump(&mut c)`).

use super::*;

impl RegGen<'_> {
    /// Evaluates an operand that is used only after `later` have been evaluated. A variable is read where it is, unless one
    /// of `later` writes it: then its value is copied first.
    #[inline(always)]
    pub(super) fn operand(&mut self, e: ExprId, later: &[ExprId]) -> u32 {
        let got = self.expr(e, None);
        self.keep(got, later, self.ir.exprs[e].line)
    }

    /// `got`, or a copy of it if it is a variable that one of `later` writes.
    pub(super) fn keep(&mut self, got: u32, later: &[ExprId], line: u32) -> u32 {
        if got >= self.locals || !later.iter().any(|&e| self.writes(e, got)) {
            return got;
        }
        let t = self.temp();
        self.emit(
            RegOp::Move {
                dst: r(t),
                src: r(got),
            },
            line,
        );
        t
    }

    /// The operands of a call of a built-in, each used only after all of them.
    pub(super) fn operands(&mut self, args: &[ExprId]) -> Vec<Reg> {
        (0..args.len())
            .map(|i| r(self.operand(args[i], &args[i + 1..])))
            .collect()
    }

    /// Whether evaluating the expression can write the local variable `x`.
    fn writes(&self, id: ExprId, x: u32) -> bool {
        let any = |es: &[ExprId]| es.iter().any(|&e| self.writes(e, x));
        match &self.ir.exprs[id].kind {
            ExprKind::RefArg { place, indices, .. } => *place == PlaceRef::Local(x) || any(indices),
            ExprKind::Block { stmts, value } => {
                self.stmts_write(stmts, x) || self.writes(*value, x)
            }
            ExprKind::If {
                cond,
                then,
                otherwise,
            } => any(&[*cond, *then, *otherwise]),
            ExprKind::IfChain {
                terms,
                then,
                otherwise,
            } => self.terms_write(terms, x) || any(&[*then, *otherwise]),
            ExprKind::Match { scrutinee, arms } => {
                self.writes(*scrutinee, x)
                    || arms.iter().any(|a| {
                        a.guard.is_some_and(|g| self.writes(g, x)) || self.writes(a.value, x)
                    })
            }
            // The block runs while the label does
            ExprKind::CallLabel { block: Some(_), .. } => true,
            kind => any(&crate::backend::last_use::children(kind)),
        }
    }

    fn terms_write(&self, terms: &[crate::ir::CondTerm], x: u32) -> bool {
        terms.iter().any(|t| match t {
            crate::ir::CondTerm::Bool(e) | crate::ir::CondTerm::Let { scrutinee: e, .. } => {
                self.writes(*e, x)
            }
        })
    }

    fn stmts_write(&self, stmts: &[StmtId], x: u32) -> bool {
        let any = |es: &[ExprId]| es.iter().any(|&e| self.writes(e, x));
        let here = PlaceRef::Local(x);
        stmts.iter().any(|&s| match &self.ir.stmts[s].kind {
            StmtKind::Eval(e) => self.writes(*e, x),
            StmtKind::Store { place, value } | StmtKind::Compound { place, value, .. } => {
                *place == here || self.writes(*value, x)
            }
            StmtKind::Mutate {
                place,
                indices,
                operands,
                ..
            } => *place == here || any(indices) || any(operands),
            StmtKind::If { arms, else_body } => {
                arms.iter()
                    .any(|a| self.writes(a.cond, x) || self.stmts_write(&a.body, x))
                    || self.stmts_write(else_body, x)
            }
            StmtKind::IfChain {
                terms,
                body,
                else_body,
            } => {
                self.terms_write(terms, x)
                    || self.stmts_write(body, x)
                    || self.stmts_write(else_body, x)
            }
            StmtKind::While { cond, body } => self.writes(*cond, x) || self.stmts_write(body, x),
            StmtKind::WhileChain { terms, body } => {
                self.terms_write(terms, x) || self.stmts_write(body, x)
            }
            StmtKind::For { iter, body, .. } => self.writes(*iter, x) || self.stmts_write(body, x),
            StmtKind::Match { scrutinee, arms } => {
                self.writes(*scrutinee, x)
                    || arms.iter().any(|a| {
                        a.guard.is_some_and(|g| self.writes(g, x)) || self.stmts_write(&a.body, x)
                    })
            }
            StmtKind::ScopeEnter
            | StmtKind::ScopeExit
            | StmtKind::Break(_)
            | StmtKind::Continue(_)
            | StmtKind::JumpLabel(_)
            | StmtKind::End => false,
            StmtKind::Return(e) => e.is_some_and(|e| self.writes(e, x)),
            // Not inside expressions, except those of a label
            StmtKind::Select(_)
            | StmtKind::Choice(_)
            | StmtKind::Defer(_)
            | StmtKind::Yield { .. } => true,
        })
    }
}
