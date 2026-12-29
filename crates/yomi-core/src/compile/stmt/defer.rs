//! Compilation: `defer`. A body is compiled once, where it is written; the bodies in effect are put again before each way
//! out of their statement lists (the end, `break`, `continue`, `return`, `jump` and `?`), innermost first.

use super::*;
use crate::compile::model::DeferBlock;

impl Compiler<'_> {
    /// `defer stmt` / `defer { ... }`.
    pub(in crate::compile) fn defer_stmt(
        &mut self,
        body: &[Stmt],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let refused = if self.ctx().defer_at.is_some() {
            Some(DiagCode::NotAllowedInDefer)
        } else if !self.ctx().label_blocks.is_empty() {
            Some(DiagCode::NotAllowedInLabelBlock)
        } else if self.value_depth as usize > self.head_depths.len() || self.ctx().defers.is_empty()
        {
            Some(DiagCode::NotAllowedInValueBlock)
        } else if self.in_repl_module() {
            Some(DiagCode::ReplNotAllowed)
        } else {
            None
        };
        if let Some(code) = refused {
            self.error(pos, code, vec![("what", s("defer"))]);
            return;
        }
        let saved = self.ctx().defer_at;
        let at = (self.ctx().loop_depth, self.value_depth + 1);
        self.ctx().defer_at = Some(at);
        self.value_depth += 1;
        self.value_kinds.push(false);
        let ids = self.block(body);
        self.value_kinds.pop();
        self.value_depth -= 1;
        self.ctx().defer_at = saved;
        self.push_stmt(out, StmtKind::Defer(ids.clone()), pos.line);
        if let Some(b) = self.ctx().defers.last_mut() {
            b.bodies.push(ids);
        }
    }

    pub(in crate::compile) fn defer_block_enter(&mut self) {
        let Some(c) = &mut self.cur else {
            return;
        };
        c.defers.push(DeferBlock {
            loop_depth: c.loop_depth,
            bodies: Vec::new(),
        });
    }

    /// The end of a statement list: its `defer` bodies run when the end is reached.
    pub(in crate::compile) fn defer_block_exit(&mut self, out: &mut Vec<StmtId>) {
        let Some(c) = &mut self.cur else {
            return;
        };
        let Some(b) = c.defers.pop() else {
            return;
        };
        let leaves = out.last().is_some_and(|&id| {
            matches!(
                c.ir.stmts[id].kind,
                StmtKind::Break(_)
                    | StmtKind::Continue(_)
                    | StmtKind::JumpLabel(_)
                    | StmtKind::End
                    | StmtKind::Return(_)
            )
        });
        if !leaves {
            for body in b.bodies.iter().rev() {
                out.extend(body);
            }
        }
    }

    /// The `defer` bodies to run when leaving the statement lists that start at loop depth `depth` or deeper, innermost
    /// first (`0`: all of them, for `return`, `jump` and `?`).
    pub(in crate::compile) fn deferred(&self, depth: u32) -> Vec<StmtId> {
        let Some(c) = &self.cur else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for b in c.defers.iter().rev() {
            if b.loop_depth < depth {
                break;
            }
            for body in b.bodies.iter().rev() {
                out.extend(body);
            }
        }
        out
    }

    /// Before `return`: the value is kept in a hidden local while the `defer` bodies in effect run (they see the
    /// variables as they are, and cannot change the value returned).
    pub(in crate::compile) fn before_return(
        &mut self,
        value: Option<ExprId>,
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) -> Option<ExprId> {
        let bodies = self.deferred(0);
        if bodies.is_empty() {
            return value;
        }
        let value = value.map(|v| {
            let ty = match &self.ctx().ret {
                RetTy::Ty(t) => t.clone(),
                _ => Ty::Unit,
            };
            let slot = self.hidden_local("ret", ty);
            self.push_stmt(
                out,
                StmtKind::Store {
                    place: PlaceRef::Local(slot),
                    value: v,
                },
                pos.line,
            );
            self.node(ExprKind::Var(PlaceRef::Local(slot)), pos.line)
        });
        out.extend(bodies);
        value
    }

    /// The `?` at `id`: the `defer` bodies it runs before returning, if any. `false` (after a diagnostic) inside a `defer`
    /// body, which `?` cannot leave.
    pub(in crate::compile) fn defer_try(&mut self, id: ExprId, pos: Pos) -> bool {
        if self.ctx().defer_at.is_some() {
            self.error(pos, DiagCode::NotAllowedInDefer, vec![("what", s("?"))]);
            return false;
        }
        let bodies = self.deferred(0);
        if !bodies.is_empty() {
            self.ctx().ir.try_defers.insert(id, bodies);
        }
        true
    }

    /// Reads of the variables that `defer` bodies read never move the value out.
    pub(in crate::compile) fn unpin_moves(ctx: &mut LabelCtx) {
        if ctx.pinned.is_empty() {
            return;
        }
        let ir = &mut ctx.ir;
        let exprs = &ir.exprs;
        let pinned = &ctx.pinned;
        ir.movable.retain(
            |e| !matches!(exprs[*e].kind, ExprKind::Var(PlaceRef::Local(x)) if pinned.contains(&x)),
        );
    }
}
