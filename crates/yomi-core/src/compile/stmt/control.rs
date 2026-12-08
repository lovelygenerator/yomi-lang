//! Compilation: `if`, `while`, `loop` and `for` statements.

use super::*;

impl Compiler<'_> {
    /// `if`, `else if`, `else`.
    pub(in crate::compile) fn if_stmt(
        &mut self,
        arms: &[(Expr, Vec<Stmt>)],
        else_body: &[Stmt],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let mut ir_arms = Vec::new();
        for (i, (cond, body)) in arms.iter().enumerate() {
            let line = if i == 0 { pos.line } else { cond.pos().line };
            let cond = self.condition(cond);
            let body = self.block(body);
            ir_arms.push(IfArm { cond, body, line });
        }
        let else_body = self.block(else_body);
        self.push_stmt(
            out,
            StmtKind::If {
                arms: ir_arms,
                else_body,
            },
            pos.line,
        );
    }

    /// `while`.
    pub(in crate::compile) fn while_stmt(
        &mut self,
        cond: &Expr,
        body: &[Stmt],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        self.fn_loop_enter();
        let cond = self.condition(cond);
        let body = self.loop_block(body);
        self.fn_loop_exit();
        self.push_stmt(out, StmtKind::While { cond, body }, pos.line);
    }

    /// The terms of a condition joined with `&&`, in the current scope (the names a `let` binds are seen by the terms after
    /// it and by the body that the caller compiles before popping the scope).
    pub(in crate::compile) fn cond_terms(
        &mut self,
        terms: &[crate::syntax::ast::CondTerm],
    ) -> Vec<crate::ir::CondTerm> {
        let mut b = crate::compile::expr::pattern::Binder::new();
        terms
            .iter()
            .map(|t| match t {
                crate::syntax::ast::CondTerm::Bool(e) => {
                    crate::ir::CondTerm::Bool(self.condition(e))
                }
                crate::syntax::ast::CondTerm::Let(p, e) => {
                    let (sty, sid) = self.expr(e);
                    let low = self.lower_pattern(p, sty.as_ref(), true, &mut b);
                    crate::ir::CondTerm::Let {
                        scrutinee: sid,
                        pat: low.pat,
                    }
                }
            })
            .collect()
    }

    /// An `if` whose condition joins `let` and other terms with `&&`.
    pub(super) fn if_chain_stmt(
        &mut self,
        terms: &[crate::syntax::ast::CondTerm],
        body: &[Stmt],
        else_body: &[Stmt],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        self.ctx().scopes.push(HashMap::new());
        let terms = self.cond_terms(terms);
        let body = self.block(body);
        self.ctx().scopes.pop();
        let else_body = self.block(else_body);
        self.push_stmt(
            out,
            StmtKind::IfChain {
                terms,
                body,
                else_body,
            },
            pos.line,
        );
    }

    /// A `while` whose condition has a `let`.
    pub(super) fn while_let_stmt(
        &mut self,
        terms: &[crate::syntax::ast::CondTerm],
        body: &[Stmt],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        self.fn_loop_enter();
        self.ctx().scopes.push(HashMap::new());
        let terms = self.cond_terms(terms);
        let body = self.loop_block(body);
        self.ctx().scopes.pop();
        self.fn_loop_exit();
        self.push_stmt(out, StmtKind::WhileChain { terms, body }, pos.line);
    }

    /// The body of a loop (`break` and `continue` can be written).
    pub(super) fn loop_block(&mut self, body: &[Stmt]) -> Vec<StmtId> {
        self.ctx().loop_depth += 1;
        let ids = self.block(body);
        self.ctx().loop_depth -= 1;
        ids
    }

    /// `for name in expr { ... }`. Evaluates the expression (a `list`), puts it in hidden local variables (the copied `list`
    /// and the next position), and takes elements one by one. It iterates the copy, so changes in the body do not affect the
    /// iteration. The hidden local variables are named `$for<number>.list` and `$for<number>.idx` (they do not collide with
    /// script names).
    pub(in crate::compile) fn for_stmt(
        &mut self,
        key: Option<&(String, Pos)>,
        var: (&str, Pos),
        iter: &Expr,
        body: &[Stmt],
        pos: Pos,
        out: &mut Vec<StmtId>,
    ) {
        let (iter, kind, list, idx, key, var) = self.for_prepare(key, var, iter);
        // When iterating a `list` that contains function types, the hidden `list` stays in use during the iteration
        let list_ty = self.ctx().locals[list as usize].ty.clone();
        let hidden = list_ty.contains_fn();
        if hidden {
            self.ctx().live.hidden.push((list, list_ty.name()));
        }
        self.fn_loop_enter();
        let body = self.loop_block(body);
        if hidden {
            self.fn_use(list);
            self.ctx().live.hidden.pop();
        }
        self.fn_loop_exit();
        self.ctx().scopes.pop();
        self.push_stmt(
            out,
            StmtKind::For {
                iter,
                list,
                idx,
                var,
                key,
                kind,
                body,
            },
            pos.line,
        );
    }

    /// The part of a `for` before the body (the expression, hidden local variables, variable declarations). Returns with the
    /// body's scope still open (closed by [`Compiler::for_stmt`]). Returns the expression and the slots of the hidden local
    /// variables and of the variable that receives elements.
    /// The frame is large, so it is kept off the recursive path (`for_stmt`).
    #[inline(never)]
    pub(in crate::compile) fn for_prepare(
        &mut self,
        key: Option<&(String, Pos)>,
        var: (&str, Pos),
        iter: &Expr,
    ) -> ForParts {
        let (found, mut iter_id) = self.expr(iter);
        let mut kind = ForKind::List;
        // (index type, element type, type of the hidden `list`)
        let (key_ty, elem, hidden_ty): (Option<Ty>, Option<Ty>, Option<Ty>) = match found {
            Some(Ty::List(t)) => {
                // `range(a, b)` with one variable is iterated without building a list
                if key.is_none()
                    && let ExprKind::Builtin {
                        builtin: Builtin::Range,
                        args,
                    } = &self.ctx().ir.exprs[iter_id].kind
                    && let [a, b] = args[..]
                {
                    iter_id = a;
                    kind = ForKind::Range { end: b };
                    (None, Some(Ty::Int), Some(Ty::Int))
                } else {
                    (Some(Ty::Int), Some((*t).clone()), Some(Ty::List(t)))
                }
            }
            Some(Ty::Map(k, v)) if key.is_some() => {
                kind = ForKind::Map;
                (Some((*k).clone()), Some((*v).clone()), Some(Ty::Map(k, v)))
            }
            Some(other) => {
                let expected = if key.is_some() {
                    "list<_> | map<_, _>"
                } else {
                    "list<_>"
                };
                self.type_mismatch(iter.pos(), expected, &other.name());
                (None, None, None)
            }
            None => (None, None, None),
        };
        let (list_slot, idx_slot) = {
            let c = self.ctx();
            let n = c
                .locals
                .iter()
                .filter(|l| l.name.starts_with("$for"))
                .count()
                / 2;
            let list_slot = c.locals.len() as u32;
            c.locals.push(LocalInfo {
                name: format!("$for{n}.list"),
                ty: hidden_ty.unwrap_or_else(|| Ty::List(Box::new(Ty::Int))),
            });
            c.locals.push(LocalInfo {
                name: format!("$for{n}.idx"),
                ty: Ty::Int,
            });
            (list_slot, list_slot + 1)
        };
        // Variables are local variables of the body (not visible outside the body)
        self.ctx().scopes.push(HashMap::new());
        let key_slot = key.map(|(name, pos)| self.declare_loop_var(name, *pos, key_ty));
        let var_slot = self.declare_loop_var(var.0, var.1, elem);
        (iter_id, kind, list_slot, idx_slot, key_slot, var_slot)
    }

    /// Declares a variable to bind (such as `Some(x)` of `match`) as a local variable. Returns the slot.
    /// Declares a loop variable. `_` is a name that discards: it only takes a place for the value and is not put in scope (it
    /// can be written any number of times and cannot be referred to from the body).
    pub(super) fn declare_loop_var(&mut self, name: &str, pos: Pos, ty: Option<Ty>) -> u32 {
        if name != "_" {
            return self.declare_local(name, pos, ty);
        }
        let c = self.ctx();
        c.locals.push(LocalInfo {
            name: "$_".to_string(),
            ty: ty.unwrap_or(Ty::Int),
        });
        c.locals.len() as u32 - 1
    }
}
