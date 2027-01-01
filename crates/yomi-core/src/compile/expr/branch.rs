//! Compilation: `if` and `match` expressions and value blocks.

use crate::compile::expr::pattern::Binder;
use crate::compile::*;
use crate::ir::ValueArm;
use crate::syntax::ast::{IfCond, IfExpr, MatchExpr, ValueBlock};

/// Whether the type expected where an expression is written can change its type (an integer literal), or decides it.
fn needs_hint(e: &Expr) -> bool {
    match e {
        Expr::Tuple(xs, _) => xs.iter().any(needs_hint),
        Expr::None(_) | Expr::Int(..) | Expr::Lambda(_) => true,
        Expr::Call(n, ..) if n == "Ok" || n == "Err" || n == "todo" => true,
        Expr::Call(n, a, ..) if n == "collect" => a.iter().all(needs_hint),
        Expr::List(xs, _) => xs.iter().all(needs_hint),
        Expr::Map(kv, _) => kv.is_empty(),
        Expr::Some(x, _) | Expr::Unary(_, x, _) => needs_hint(x),
        Expr::If(i) => i
            .then
            .value
            .iter()
            .chain(&i.otherwise.value)
            .all(needs_hint),
        Expr::Match(m) => m
            .arms
            .iter()
            .filter_map(|a| a.body.value.as_ref())
            .all(needs_hint),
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
                    ie.pos,
                    vec![
                        (Scope::default(), &ie.then),
                        (Scope::default(), &ie.otherwise),
                    ],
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
                self.ctx().scopes.push(Scope::default());
                let mut b = Binder::new();
                let low = self.lower_pattern(p, sty.as_ref(), true, &mut b);
                let scope = self.ctx().scopes.pop().unwrap_or_default();
                let (t, ids) = self.branch_values(
                    ie.pos,
                    vec![(scope, &ie.then), (Scope::default(), &ie.otherwise)],
                    hint,
                );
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
                self.ctx().scopes.push(Scope::default());
                let (terms, _) = self.cond_terms(terms, "");
                let scope = self.ctx().scopes.pop().unwrap_or_default();
                let (t, ids) = self.branch_values(
                    ie.pos,
                    vec![(scope, &ie.then), (Scope::default(), &ie.otherwise)],
                    hint,
                );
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
        let mut broken = false;
        let written: Vec<&crate::syntax::ast::ExprArm> = me
            .arms
            .iter()
            .filter(|a| !matches!(a.pattern, Pattern::Error(_)))
            .collect();
        broken |= written.len() != me.arms.len();
        for arm in &written {
            self.ctx().scopes.push(Scope::default());
            let mut b = Binder::new();
            let low = self.lower_pattern(&arm.pattern, sty.as_ref(), true, &mut b);
            let failed = crate::compile::expr::pattern::has_error(&low.sp);
            broken |= failed;
            if !failed {
                self.check_reachable(&arm.pattern, &low.sp, &rows, sty.as_ref());
            }
            let guard = arm.guard.as_ref().map(|g| self.guard(g));
            if arm.guard.is_none() && !failed {
                rows.push(vec![low.sp]);
            }
            let scope = self.ctx().scopes.pop().unwrap_or_default();
            heads.push((low.pat, guard, scope));
        }
        let branches = heads
            .iter_mut()
            .zip(&written)
            .map(|((_, _, scope), arm)| (core::mem::take(scope), &arm.body))
            .collect();
        let (t, ids) = self.branch_values(me.pos, branches, hint);
        let arms = heads
            .into_iter()
            .zip(ids)
            .zip(&written)
            .map(|(((pat, guard, _), value), arm)| ValueArm {
                pat,
                guard,
                value,
                line: arm.pos.line,
            })
            .collect();
        if !broken {
            self.check_exhaustive(&rows, sty.as_ref(), me.pos);
        }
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
    /// their types agree. The type is `None` if a branch failed. A branch that leaves has no type; one of the others must
    /// give a value (`pos` is the `if` or `match`).
    fn branch_values(
        &mut self,
        pos: Pos,
        branches: Vec<(Scope, &ValueBlock)>,
        hint: Option<&Ty>,
    ) -> (Option<Ty>, Vec<ExprId>) {
        let n = branches.len();
        // 0: decides the type; 1: `Ok(x)`, which decides the type of a lambda passed to `Result::and_then`; 2: has a type
        // that another can change (`1`); 3: takes the type of the others (`None`)
        let round = |v: &Expr| match (needs_hint(v), self.position_only(v)) {
            (false, false) => 0,
            _ if self.decides_open_result(v) => 1,
            (true, false) => 2,
            _ => 3,
        };
        let rounds: Vec<u8> = branches
            .iter()
            .map(|(_, vb)| vb.value.as_ref().map_or(0, round))
            .collect();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| rounds[i]);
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
            let Some(value) = &vb.value else {
                continue;
            };
            match (t, &ty) {
                (None, _) => failed = true,
                (Some(t), None) => ty = Some(t),
                (Some(t), Some(want)) if t != *want => {
                    self.type_mismatch(value.pos(), &want.name(), &t.name());
                    failed = true;
                }
                _ => {}
            }
        }
        if n > 0 && branches.iter().all(|(_, vb)| vb.value.is_none()) {
            self.error(pos, DiagCode::ValueBlockWithoutValue, vec![]);
        }
        let ids = ids
            .into_iter()
            .map(|i| i.expect("どの分岐も読んだ"))
            .collect();
        (if failed { None } else { ty }, ids)
    }

    /// A value block: its statements in a scope of their own (where stop points cannot be written), then its value.
    pub(in crate::compile) fn value_block(&mut self, vb: &ValueBlock, hint: Option<&Ty>) -> Typed {
        self.ctx().scopes.push(Scope::default());
        let outer = self.fn_block_enter();
        self.value_depth += 1;
        self.value_kinds.push(false);
        self.ctx().collect.push(None);
        let local = self.local_names_enter(&vb.stmts);
        let mut stmts = Vec::new();
        for st in &vb.stmts {
            self.stmt(st, &mut stmts);
        }
        let (t, value) = match &vb.value {
            Some(v) => self.expr_ir(v, hint),
            // Never computed: the last statement leaves
            None => (None, self.node(ExprKind::Const(Value::Unit), vb.pos.line)),
        };
        self.local_names_exit(local);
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

    /// A `loop` expression: a `loop` whose `break value`s store into a hidden local variable, read after the loop. Its body
    /// follows the rules of a value block (no stop points).
    pub(in crate::compile) fn loop_expr(
        &mut self,
        l: &crate::syntax::ast::LoopExpr,
        hint: Option<&Ty>,
    ) -> Typed {
        let slot = self.hidden_local("loop", Ty::Int);
        let index = self.ctx().value_loops.len();
        self.ctx()
            .value_loops
            .push(crate::compile::model::ValueLoop {
                slot,
                ty: None,
                hint: hint.cloned(),
                any: false,
                literals: Vec::new(),
                decided: hint.is_some(),
            });
        let outer = self.fn_block_enter();
        self.value_depth += 1;
        self.value_kinds.push(false);
        self.ctx().collect.push(None);
        self.ctx().next_loop = Some(crate::compile::model::LoopKind::Value(index));
        let body = match &l.label {
            Some(label) if l.block => {
                let (body, bad) =
                    crate::compile::stmt::shape::labeled_block_body(&l.body, label, l.pos);
                for (pos, what) in bad {
                    self.error(
                        pos,
                        DiagCode::UnlabeledBreakInBlock,
                        vec![("what", s(what))],
                    );
                }
                body
            }
            _ => l.body.clone(),
        };
        let st = Stmt::While {
            cond: Expr::Bool(true, l.pos),
            body,
            label: l.label.clone(),
            is_loop: true,
            pos: l.pos,
        };
        let mut stmts = Vec::new();
        self.stmt(&st, &mut stmts);
        self.ctx().next_loop = None;
        self.ctx().collect.pop();
        self.value_kinds.pop();
        self.value_depth -= 1;
        self.fn_block_exit(outer);
        let vl = self.ctx().value_loops.pop().expect("loop の式");
        if let (None, false, [(v, _), ..]) = (&vl.ty, vl.decided, &vl.literals[..]) {
            // No value decided the type
            self.expr_ir(v, None);
        }
        if !vl.any {
            self.error(
                l.pos,
                DiagCode::InvalidBreakValue,
                vec![("reason", s("none"))],
            );
            return self.failed();
        }
        if let Some(t) = &vl.ty {
            self.ctx().locals[slot as usize].ty = t.clone();
        }
        let value = self.node(ExprKind::Var(PlaceRef::Local(slot)), l.pos.line);
        (
            vl.ty,
            self.node(ExprKind::Block { stmts, value }, l.pos.line),
        )
    }

    /// Whether statements that are stop points cannot be written here (a `fn` or lambda body, or a value block).
    pub(in crate::compile) fn restricted(&self) -> bool {
        self.in_fn() || self.value_depth > 0
    }
}
