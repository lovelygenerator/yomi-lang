//! The contract attributes (`spec/language/03-items/10-contracts.md`): the checks of `#[requires]` and the values of
//! `old(…)` at the start of a body, the checks of `#[ensures]` where it returns, and the checks of `#![invariant]` before
//! the stop points of the module.

use crate::compile::*;
use crate::ir::{CondTerm, IfArm, Pat};
use crate::program::{ContractInfo, ContractKind};
use crate::syntax::ast::{AttrTarget, CondAttr};
use crate::syntax::visit::{Child, ChildMut, each_child, each_child_mut};

/// The contract of a body.
#[derive(Debug, Clone)]
pub(in crate::compile) struct UnitContract {
    /// The path shown in runtime errors.
    pub(in crate::compile) name: String,
    /// The names the conditions give to the parameters, in order (`self` first for a method).
    pub(in crate::compile) params: Vec<String>,
    pub(in crate::compile) requires: Vec<CondAttr>,
    pub(in crate::compile) ensures: Vec<CondAttr>,
}

/// The `#[ensures]` of the body being compiled, checked where it returns.
#[derive(Debug)]
pub(in crate::compile) struct ExitContract {
    name: String,
    params: Vec<(String, u32)>,
    /// Each condition with its `old(…)` replaced by hidden names, the name of its lambda's parameter, and which of
    /// `olds` it reads.
    ensures: Vec<(CondAttr, Expr, String, core::ops::Range<usize>)>,
    /// For each `old(…)`: the hidden local holding `Some(value)` (`None` when contracts were not checked at the start),
    /// the local the check binds the value to, and its type.
    olds: Vec<(u32, u32, Ty)>,
    ret: u32,
    ret_ty: Ty,
    /// Whether the conditions were compiled once (their diagnostics are reported only then).
    compiled: bool,
}

/// The hidden name of the `k`-th `old(…)` of a body, as the rewritten conditions read it.
fn old_name(k: usize) -> String {
    format!("$old:{k}")
}

/// Replaces each `old(e)` of `e` by the hidden name of its value, adding `e` to `found`.
fn take_olds(e: &mut Expr, found: &mut Vec<Expr>) {
    if let Expr::Call(name, args, p, _) = e
        && name == "old"
        && args.len() == 1
    {
        let inner = args.pop().expect("1 つ");
        let pos = *p;
        found.push(inner);
        *e = Expr::Name(old_name(found.len() - 1), pos);
        return;
    }
    each_inner_mut(e, &mut |c| take_olds(c, found));
}

/// The names read in `e` (not inside strings).
fn names_in(e: &Expr, out: &mut Vec<(String, Pos)>) {
    if let Expr::Name(n, p) = e {
        if !out.iter().any(|(x, _)| x == n) {
            out.push((n.clone(), *p));
        }
        return;
    }
    each_inner(e, &mut |c| names_in(c, out));
}

/// Whether the conditions look inside `e`: not in strings, commands, blocks and lambdas.
fn looks_inside(e: &Expr) -> bool {
    !matches!(
        e,
        Expr::Str(..)
            | Expr::LabelCall(_)
            | Expr::Command(_)
            | Expr::MisplacedCommand(_)
            | Expr::DefaultLiteral(..)
            | Expr::If(_)
            | Expr::Match(_)
    )
}

/// Calls `f` with the expressions written directly in `e` that the conditions look at.
fn each_inner(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    if looks_inside(e) {
        each_child(e, &mut |c| {
            if let Child::Expr(x) = c {
                f(x);
            }
        });
    }
}

/// [`each_inner`], to rewrite.
fn each_inner_mut(e: &mut Expr, f: &mut dyn FnMut(&mut Expr)) {
    if looks_inside(e) {
        each_child_mut(e, &mut |c| {
            if let ChildMut::Expr(x) = c {
                f(x);
            }
        });
    }
}

/// Whether an expression may run the code of a `fn`, apart from its operands: a call, a method that calls a function value
/// or goes through an iterator, and what uses an `impl` of `Display`, `Eq` or `Ord`. The code of a `fn` may use random
/// numbers.
pub(in crate::compile) fn may_run_fn(kind: &ExprKind) -> bool {
    use crate::ir::{Method, Operand};
    match kind {
        ExprKind::CallFn { .. }
        | ExprKind::CallTrait { .. }
        | ExprKind::CallOp { .. }
        | ExprKind::CallValue { .. }
        | ExprKind::Text { .. } => true,
        ExprKind::Binary { op, ty, .. } => {
            *ty == Operand::Other && !matches!(op, BinOp::And | BinOp::Or)
        }
        ExprKind::Method { method, .. } => !matches!(
            method,
            Method::Len
                | Method::IsEmpty
                | Method::MapHas
                | Method::MapGet
                | Method::Num(_)
                | Method::Str(_)
        ),
        _ => false,
    }
}

impl Compiler<'_> {
    /// The contract of the body of `l` (the `fn` `flat` when `is_fn`), if it has one.
    pub(in crate::compile) fn contract_of(
        &self,
        l: &LabelDecl,
        flat: u32,
        is_fn: bool,
    ) -> Option<UnitContract> {
        let m = self.cur_mod;
        if is_fn && let Some(key) = self.trait_impl_methods.get(&flat) {
            return self.trait_contracts.get(key).cloned();
        }
        let (am, target) = match self.contract_targets.get(&flat).filter(|_| is_fn) {
            Some(t) => t.clone(),
            None => (m, AttrTarget::Item(l.name.clone())),
        };
        let a = self.item_attrs.get(&(am, target.clone()))?;
        if a.requires.is_empty() && a.ensures.is_empty() {
            return None;
        }
        let shown = match &target {
            AttrTarget::Item(n) => n.clone(),
            AttrTarget::Member(t, n) => format!("{t}::{n}"),
        };
        Some(UnitContract {
            name: crate::base::ident::join(&self.modules[m].name, &shown),
            params: l.params.iter().map(|p| p.name.clone()).collect(),
            requires: a.requires.clone(),
            ensures: a.ensures.clone(),
        })
    }

    /// Reports a use in the condition of a contract that could change the run (`contract_side_effect`). Returns whether
    /// it reported.
    pub(in crate::compile) fn contract_impure(&mut self, pos: Pos, what: &str, name: &str) -> bool {
        if !self.in_contract {
            return false;
        }
        self.error(
            pos,
            DiagCode::ContractSideEffect,
            vec![("what", s(what)), ("name", s(name))],
        );
        true
    }

    /// A local variable the script cannot name.
    pub(in crate::compile) fn contract_local(&mut self, name: String, ty: Ty) -> u32 {
        let c = self.ctx();
        let slot = c.locals.len() as u32;
        c.locals.push(LocalInfo { name, ty });
        slot
    }

    fn var(&mut self, slot: u32, line: u32) -> ExprId {
        self.node(ExprKind::Var(PlaceRef::Local(slot)), line)
    }

    /// `if !cond { <the runtime error> }`.
    fn fail_unless(
        &mut self,
        cond: ExprId,
        kind: ContractKind,
        info: ContractInfo,
        values: Vec<ExprId>,
        line: u32,
    ) -> StmtId {
        let not = self.node(
            ExprKind::Unary {
                op: UnOp::Not,
                operand: cond,
            },
            line,
        );
        let values = (!values.is_empty()).then(|| self.node(ExprKind::Tuple(values), line));
        let fail = self.node(
            ExprKind::ContractFail {
                kind,
                info: Box::new(info),
                values,
            },
            line,
        );
        let mut body = Vec::new();
        self.push_stmt(&mut body, StmtKind::Eval(fail), line);
        let mut out = Vec::new();
        self.push_stmt(
            &mut out,
            StmtKind::If {
                arms: vec![IfArm {
                    cond: not,
                    body,
                    line,
                }],
                else_body: Vec::new(),
            },
            line,
        );
        out[0]
    }

    /// Puts the statements that keep the random generators and put them back around `body` (conditions), when they may run
    /// the code of a `fn`. The random numbers after a check are then those of a run without the check.
    fn keep_generators(&mut self, body: &mut Vec<StmtId>, line: u32) {
        if !core::mem::take(&mut self.contract_calls) {
            return;
        }
        let mut around = [false, true].map(|back| {
            let id = self.node(ExprKind::ContractRng { back }, line);
            let mut st = Vec::new();
            self.push_stmt(&mut st, StmtKind::Eval(id), line);
            st
        });
        body.splice(0..0, around[0].drain(..));
        body.append(&mut around[1]);
    }

    /// `if <contracts are checked> { body }`.
    fn when_checked(&mut self, mut body: Vec<StmtId>, line: u32, out: &mut Vec<StmtId>) {
        if body.is_empty() {
            return;
        }
        self.keep_generators(&mut body, line);
        let on = self.node(ExprKind::ContractsOn, line);
        self.push_stmt(
            out,
            StmtKind::If {
                arms: vec![IfArm {
                    cond: on,
                    body,
                    line,
                }],
                else_body: Vec::new(),
            },
            line,
        );
    }

    /// The statements at the start of a body with a contract: the checks of `#[requires]` and the values of `old(…)`.
    /// Keeps what the returns check (`#[ensures]`) in the body's state. The parameters are the first local variables.
    pub(in crate::compile) fn contract_entry(
        &mut self,
        c: &UnitContract,
        line: u32,
    ) -> Vec<StmtId> {
        let params: Vec<(String, u32)> = c.params.iter().cloned().zip(0u32..).collect();
        let mut out = Vec::new();
        let mut checked = Vec::new();
        self.push_param_scope(&params);
        let outer = core::mem::replace(&mut self.in_contract, true);
        for r in &c.requires {
            let cond = self.condition(&r.expr);
            let values: Vec<ExprId> = params
                .iter()
                .map(|(_, sl)| self.var(*sl, r.pos.line))
                .collect();
            let info = ContractInfo {
                name: c.name.clone(),
                condition: r.text.clone(),
                line: r.pos.line,
                col: r.pos.col,
                names: params.iter().map(|(n, _)| n.clone()).collect(),
            };
            let st = self.fail_unless(cond, ContractKind::Requires, info, values, r.pos.line);
            checked.push(st);
        }
        let mut ensures = Vec::new();
        let mut olds = Vec::new();
        for e in &c.ensures {
            let Expr::Lambda(lam) = &e.expr else {
                continue;
            };
            let mut body = lam.body.clone();
            let mut found = Vec::new();
            take_olds(&mut body, &mut found);
            // Numbered across the conditions, so that each `old(…)` has its own hidden name
            let base = olds.len();
            if base > 0 {
                renumber(&mut body, base, found.len());
            }
            for x in &found {
                let (t, id) = self.expr(x);
                let t = t.unwrap_or(Ty::Unit);
                let k = olds.len();
                let held = self.contract_local(
                    format!("$old:{k}:{:x}", fnv1a(&[e.text.as_bytes()])),
                    Ty::Option(Shared::new(t.clone())),
                );
                let bound = self.contract_local(format!("$oldv:{k}"), t.clone());
                let none = self.node(ExprKind::Const(Value::none()), e.pos.line);
                self.push_stmt(
                    &mut out,
                    StmtKind::Store {
                        place: PlaceRef::Local(held),
                        value: none,
                    },
                    e.pos.line,
                );
                let some = self.node(ExprKind::Some(id), e.pos.line);
                self.push_stmt(
                    &mut checked,
                    StmtKind::Store {
                        place: PlaceRef::Local(held),
                        value: some,
                    },
                    e.pos.line,
                );
                olds.push((held, bound, t));
            }
            ensures.push((
                e.clone(),
                body,
                lam.params[0].name.clone(),
                base..olds.len(),
            ));
        }
        self.in_contract = outer;
        self.ctx().scopes.pop();
        self.when_checked(checked, line, &mut out);
        if !ensures.is_empty() {
            let ret_ty = match &self.ctx().ret {
                RetTy::Ty(t) => t.clone(),
                _ => Ty::Unit,
            };
            let ret = self.contract_local("$ret".to_string(), ret_ty.clone());
            self.ctx().contract = Some(Box::new(ExitContract {
                name: c.name.clone(),
                params,
                ensures,
                olds,
                ret,
                ret_ty,
                compiled: false,
            }));
        }
        out
    }

    fn push_param_scope(&mut self, params: &[(String, u32)]) {
        let c = self.ctx();
        let scope: Scope = params
            .iter()
            .map(|(n, sl)| (n.clone(), (*sl, Some(c.locals[*sl as usize].ty.clone()))))
            .collect();
        c.scopes.push(scope);
    }

    /// The checks of `#[ensures]` where the body returns `value` (`None` for `()`), adding them to `out`. Returns the
    /// value to return.
    pub(in crate::compile) fn contract_exit(
        &mut self,
        value: Option<ExprId>,
        line: u32,
        out: &mut Vec<StmtId>,
    ) -> Option<ExprId> {
        let Some(mut ec) = self.ctx().contract.take() else {
            return value;
        };
        let diags = self.diags.len();
        let stored = match value {
            Some(v) => v,
            None => self.node(ExprKind::Const(Value::Unit), line),
        };
        self.push_stmt(
            out,
            StmtKind::Store {
                place: PlaceRef::Local(ec.ret),
                value: stored,
            },
            line,
        );
        self.push_param_scope(&ec.params);
        for (k, (_, bound, t)) in ec.olds.iter().enumerate() {
            self.ctx()
                .scopes
                .last_mut()
                .expect("スコープ")
                .insert(old_name(k), (*bound, Some(t.clone())));
        }
        let outer = core::mem::replace(&mut self.in_contract, true);
        for (attr, cond, r, own) in &ec.ensures {
            // A condition is checked when each of its own `old(…)` is held (one is not after a load into scripts whose
            // conditions changed); the other conditions do not depend on it
            let mut terms = vec![CondTerm::Bool(self.node(ExprKind::ContractsOn, line))];
            for (held, bound, _) in &ec.olds[own.clone()] {
                let scrutinee = self.var(*held, line);
                terms.push(CondTerm::Let {
                    scrutinee,
                    pat: Pat::Some(Box::new(Pat::Bind(*bound, line)), line),
                });
            }
            let mut scope = Scope::default();
            scope.insert(r.clone(), (ec.ret, Some(ec.ret_ty.clone())));
            self.ctx().scopes.push(scope);
            let id = self.condition(cond);
            self.ctx().scopes.pop();
            let mut values = vec![self.var(ec.ret, line)];
            let mut names = vec!["return".to_string()];
            for k in own.clone() {
                values.push(self.var(ec.olds[k].1, line));
                names.push(format!("old#{}", k + 1));
            }
            let info = ContractInfo {
                name: ec.name.clone(),
                condition: attr.text.clone(),
                line: attr.pos.line,
                col: attr.pos.col,
                names,
            };
            let mut body = vec![self.fail_unless(id, ContractKind::Ensures, info, values, line)];
            self.keep_generators(&mut body, line);
            self.push_stmt(
                out,
                StmtKind::IfChain {
                    terms,
                    body,
                    else_body: Vec::new(),
                },
                line,
            );
        }
        self.in_contract = outer;
        self.ctx().scopes.pop();
        if ec.compiled {
            self.diags.truncate(diags);
        }
        ec.compiled = true;
        let ret = ec.ret;
        self.ctx().contract = Some(ec);
        value.map(|_| self.var(ret, line))
    }

    /// The checks of the current module's `#![invariant]` before a stop point or the end at `pos` (none in a `fn`). The
    /// conditions see the module, not the local variables.
    pub(in crate::compile) fn invariant_checks(&mut self, pos: Pos) -> Vec<StmtId> {
        let m = self.cur_mod;
        let Some(invs) = self.module_invariants.get(&m).cloned() else {
            return Vec::new();
        };
        if self.cur.as_ref().is_none_or(|c| c.in_fn) {
            return Vec::new();
        }
        let diags = self.diags.len();
        let scopes = core::mem::replace(&mut self.ctx().scopes, vec![Scope::default()]);
        let outer = core::mem::replace(&mut self.in_contract, true);
        let module = self.modules[m].name.clone();
        let mut checked = Vec::new();
        for inv in &invs {
            let cond = self.condition(&inv.expr);
            let mut read = Vec::new();
            names_in(&inv.expr, &mut read);
            let mut names = Vec::new();
            let mut values = Vec::new();
            for (n, p) in read {
                if matches!(self.lookup(&n), Some((false, ..))) {
                    let (_, id) = self.expr(&Expr::Name(n.clone(), p));
                    names.push(n);
                    values.push(id);
                }
            }
            let info = ContractInfo {
                name: module.clone(),
                condition: inv.text.clone(),
                line: inv.pos.line,
                col: inv.pos.col,
                names,
            };
            let st = self.fail_unless(cond, ContractKind::Invariant, info, values, pos.line);
            checked.push(st);
        }
        self.in_contract = outer;
        self.ctx().scopes = scopes;
        if !self.invariants_compiled.insert(m) {
            self.diags.truncate(diags);
        }
        let mut out = Vec::new();
        self.when_checked(checked, pos.line, &mut out);
        out
    }

    /// Compiles the `#![invariant]` of the current module once, when no stop point did (for their diagnostics).
    pub(in crate::compile) fn check_unused_invariants(&mut self) {
        let m = self.cur_mod;
        if self.invariants_compiled.contains(&m) {
            return;
        }
        let Some(pos) = self
            .module_invariants
            .get(&m)
            .and_then(|v| v.first())
            .map(|c| c.pos)
        else {
            return;
        };
        let outer = self
            .cur
            .replace(LabelCtx::new("$invariant".to_string(), RetTy::None, false));
        self.invariant_checks(pos);
        self.cur = outer;
    }
}

/// Adds `base` to the numbers of the hidden names of the first `n` `old(…)` of `e` (numbered from 0 when taken).
fn renumber(e: &mut Expr, base: usize, n: usize) {
    if let Expr::Name(name, _) = e {
        for k in (0..n).rev() {
            if *name == old_name(k) {
                *name = old_name(base + k);
                return;
            }
        }
        return;
    }
    each_inner_mut(e, &mut |c| renumber(c, base, n));
}
