//! Compilation: `if` and `match` expressions and value blocks.

use crate::compile::expr::pattern::Binder;
use crate::compile::*;
use crate::ir::ValueArm;
use crate::syntax::ast::{IfCond, IfExpr, MatchExpr, ValueBlock};

/// Whether the type of an expression is decided only by the type expected where it is written.
fn needs_hint(e: &Expr) -> bool {
    match e {
        Expr::None(_) | Expr::Int(..) | Expr::Lambda(_) => true,
        Expr::Call(n, _, _) if n == "Ok" || n == "Err" => true,
        Expr::Call(n, a, _) if n == "collect" => a.iter().all(needs_hint),
        Expr::List(xs, _) => xs.iter().all(needs_hint),
        Expr::Map(kv, _) => kv.is_empty(),
        Expr::Some(x, _) | Expr::Unary(_, x, _) => needs_hint(x),
        Expr::If(i) => needs_hint(&i.then.value) && needs_hint(&i.otherwise.value),
        Expr::Match(m) => m.arms.iter().all(|a| needs_hint(&a.body.value)),
        _ => false,
    }
}

impl Compiler<'_> {
    /// An `if` expression.
    pub(in crate::compile) fn if_expr(&mut self, ie: &IfExpr, hint: Option<&Ty>) -> Typed {
        let line = ie.pos.line;
        match &ie.cond {
            IfCond::Expr(c) => {
                let cond = self.condition(c);
                let (t, ids) = self.branch_values(
                    vec![(Scope::new(), &ie.then), (Scope::new(), &ie.otherwise)],
                    hint,
                );
                let id = self.node(
                    ExprKind::If {
                        cond,
                        then: ids[0],
                        otherwise: ids[1],
                    },
                    line,
                );
                (t, id)
            }
            IfCond::Let(p, e) => {
                let (sty, sid) = self.expr(e);
                self.ctx().scopes.push(Scope::new());
                let mut b = Binder::new();
                let low = self.lower_pattern(p, sty.as_ref(), true, &mut b);
                let scope = self.ctx().scopes.pop().unwrap_or_default();
                let (t, ids) = self
                    .branch_values(vec![(scope, &ie.then), (Scope::new(), &ie.otherwise)], hint);
                let arms = vec![
                    ValueArm {
                        pat: low.pat,
                        guard: None,
                        value: ids[0],
                        line,
                    },
                    ValueArm {
                        pat: Pat::Wild,
                        guard: None,
                        value: ids[1],
                        line,
                    },
                ];
                let id = self.node(
                    ExprKind::Match {
                        scrutinee: sid,
                        arms,
                    },
                    line,
                );
                (t, id)
            }
            IfCond::Chain(terms) => {
                self.ctx().scopes.push(Scope::new());
                let terms = self.cond_terms(terms);
                let scope = self.ctx().scopes.pop().unwrap_or_default();
                let (t, ids) = self
                    .branch_values(vec![(scope, &ie.then), (Scope::new(), &ie.otherwise)], hint);
                let id = self.node(
                    ExprKind::IfChain {
                        terms,
                        then: ids[0],
                        otherwise: ids[1],
                    },
                    line,
                );
                (t, id)
            }
        }
    }

    /// A `match` expression: the patterns and conditions are checked in the order written, then the values.
    pub(in crate::compile) fn match_expr(&mut self, me: &MatchExpr, hint: Option<&Ty>) -> Typed {
        let (sty, sid) = self.expr(&me.scrutinee);
        let mut rows = Vec::new();
        let mut heads = Vec::new();
        for arm in &me.arms {
            self.ctx().scopes.push(Scope::new());
            let mut b = Binder::new();
            let low = self.lower_pattern(&arm.pattern, sty.as_ref(), true, &mut b);
            self.check_reachable(&arm.pattern, &low.sp, &rows, sty.as_ref());
            let guard = arm.guard.as_ref().map(|g| self.guard(g));
            if arm.guard.is_none() {
                rows.push(vec![low.sp]);
            }
            let scope = self.ctx().scopes.pop().unwrap_or_default();
            heads.push((low.pat, guard, scope));
        }
        let branches = heads
            .iter_mut()
            .zip(&me.arms)
            .map(|((_, _, scope), arm)| (std::mem::take(scope), &arm.body))
            .collect();
        let (t, ids) = self.branch_values(branches, hint);
        let arms = heads
            .into_iter()
            .zip(ids)
            .zip(&me.arms)
            .map(|(((pat, guard, _), value), arm)| ValueArm {
                pat,
                guard,
                value,
                line: arm.pos.line,
            })
            .collect();
        self.check_exhaustive(&rows, sty.as_ref(), me.pos);
        let id = self.node(
            ExprKind::Match {
                scrutinee: sid,
                arms,
            },
            me.pos.line,
        );
        (t, id)
    }

    /// Compiles the value blocks of the branches (those whose type does not depend on the position first) and checks that
    /// their types agree. The type is `None` if a branch failed.
    fn branch_values(
        &mut self,
        branches: Vec<(Scope, &ValueBlock)>,
        hint: Option<&Ty>,
    ) -> (Option<Ty>, Vec<ExprId>) {
        let n = branches.len();
        let mut order: Vec<usize> = (0..n)
            .filter(|&i| !needs_hint(&branches[i].1.value))
            .collect();
        order.extend((0..n).filter(|&i| needs_hint(&branches[i].1.value)));
        let mut ids = vec![None; n];
        let mut ty: Option<Ty> = None;
        let mut failed = false;
        for i in order {
            let (scope, vb) = &branches[i];
            let h = hint.cloned().or_else(|| ty.clone());
            self.ctx().scopes.push(scope.clone());
            let (t, id) = self.value_block(vb, h.as_ref());
            self.ctx().scopes.pop();
            ids[i] = Some(id);
            match (t, &ty) {
                (None, _) => failed = true,
                (Some(t), None) => ty = Some(t),
                (Some(t), Some(want)) if t != *want => {
                    self.type_mismatch(vb.value.pos(), &want.name(), &t.name());
                    failed = true;
                }
                _ => {}
            }
        }
        let ids = ids
            .into_iter()
            .map(|i| i.expect("どの分岐も読んだ"))
            .collect();
        (if failed { None } else { ty }, ids)
    }

    /// A value block: its statements in a scope of their own (where stop points cannot be written), then its value.
    pub(in crate::compile) fn value_block(&mut self, vb: &ValueBlock, hint: Option<&Ty>) -> Typed {
        self.ctx().scopes.push(Scope::new());
        let outer = self.fn_block_enter();
        self.value_depth += 1;
        self.value_kinds.push(false);
        self.ctx().collect.push(None);
        let mut stmts = Vec::new();
        for st in &vb.stmts {
            self.stmt(st, &mut stmts);
        }
        let (t, value) = self.expr_ir(&vb.value, hint);
        self.ctx().collect.pop();
        self.value_kinds.pop();
        self.value_depth -= 1;
        self.fn_block_exit(outer);
        self.ctx().scopes.pop();
        if stmts.is_empty() {
            (t, value)
        } else {
            (t, self.node(ExprKind::Block { stmts, value }, vb.pos.line))
        }
    }

    /// Whether statements that are stop points cannot be written here (a `fn` or lambda body, or a value block).
    pub(in crate::compile) fn restricted(&self) -> bool {
        self.in_fn() || self.value_depth > 0
    }
}
