//! `const` declarations: registering their names, and computing their values at compile time.

use super::*;
use crate::syntax::ast::ConstDecl;

/// A `const` of a module: its declaration, and its value once computed.
pub(super) struct ConstEntry {
    pub(super) decl: ConstDecl,
    pub(super) state: ConstState,
}

pub(super) enum ConstState {
    Pending,
    /// Being computed (meeting it again is a cycle).
    Evaluating,
    /// `None` when computing failed (a diagnostic was emitted; uses do not report again).
    Done(Option<(Value, Ty)>),
}

impl Compiler<'_> {
    /// Registers the `const` names of the current module (before other declarations, so that every module can refer to them).
    pub(super) fn declare_consts(&mut self, ast: &Module) {
        for d in &ast.consts {
            if self.declared_here(&d.name) {
                self.name_error(d.pos, DiagCode::DuplicateName, &d.name);
                continue;
            }
            self.warn_if_builtin(&d.name, d.pos);
            self.md_mut().consts.insert(
                d.name.clone(),
                ConstEntry {
                    decl: d.clone(),
                    state: ConstState::Pending,
                },
            );
        }
    }

    /// Computes every `const` (in the order written), so that each one reports its diagnostics even if unused.
    pub(super) fn compute_consts(&mut self) {
        for m in 0..self.modules.len() {
            let mut names: Vec<(Pos, String)> = self.modules[m]
                .consts
                .iter()
                .map(|(n, e)| (e.decl.pos, n.clone()))
                .collect();
            names.sort_by_key(|(p, _)| (p.line, p.col));
            for (_, n) in names {
                self.const_get(m, &n);
            }
        }
    }

    /// The value and type of `const name` of module `midx`. The outer `None` means it is not a `const`; `Some(None)` means
    /// computing it failed.
    pub(super) fn const_get(&mut self, midx: usize, name: &str) -> Option<Option<(Value, Ty)>> {
        let entry = self.modules[midx].consts.get(name)?;
        match &entry.state {
            ConstState::Done(r) => return Some(r.clone()),
            ConstState::Evaluating => {
                self.const_cycle(midx, name);
                return Some(None);
            }
            ConstState::Pending => {}
        }
        let decl = entry.decl.clone();
        // A `const` computed on first use is not part of what a traced computation used
        let trace = self.const_trace.take();
        self.set_const(midx, name, ConstState::Evaluating);
        self.const_stack.push((midx, name.to_string()));
        let saved = std::mem::replace(&mut self.cur_mod, midx);
        let result = self.const_compute(&decl);
        self.cur_mod = saved;
        self.const_stack.pop();
        if matches!(
            self.modules[midx].consts.get(name).map(|e| &e.state),
            Some(ConstState::Evaluating)
        ) {
            self.set_const(midx, name, ConstState::Done(result.clone()));
        }
        self.const_trace = trace;
        Some(result)
    }

    fn set_const(&mut self, midx: usize, name: &str, state: ConstState) {
        if let Some(e) = self.modules[midx].consts.get_mut(name) {
            e.state = state;
        }
    }

    /// Reports the cycle that ends at `name` (once, at the first `const` of the cycle) and marks its members as failed.
    fn const_cycle(&mut self, midx: usize, name: &str) {
        let Some(start) = self
            .const_stack
            .iter()
            .position(|(m, n)| *m == midx && n == name)
        else {
            return;
        };
        let members: Vec<(usize, String)> = self.const_stack[start..].to_vec();
        let names: Vec<String> = members
            .iter()
            .map(|(m, n)| {
                if *m == self.cur_mod {
                    n.clone()
                } else {
                    format!("{}.{n}", self.modules[*m].name)
                }
            })
            .collect();
        let pos = self.modules[midx].consts[name].decl.pos;
        let saved = std::mem::replace(&mut self.cur_mod, midx);
        self.error(
            pos,
            DiagCode::ConstCycle,
            vec![("names", DiagArg::List(names))],
        );
        self.cur_mod = saved;
        for (m, n) in members {
            self.set_const(m, &n, ConstState::Done(None));
        }
    }

    fn const_compute(&mut self, d: &ConstDecl) -> Option<(Value, Ty)> {
        let declared = match &d.ty {
            Some(t) => Some(self.ty_from_name(t)?),
            None => None,
        };
        if let Some(t) = &declared
            && t.contains_fn()
        {
            self.type_mismatch(d.value.pos(), "const", &t.name());
            return None;
        }
        let before = self.diags.len();
        let v = self.const_value(&d.value, declared.as_ref())?;
        let ty = match declared {
            Some(t) => t,
            None => {
                let t = v.ty();
                if has_unknown(&t) {
                    if self.diags.len() == before {
                        self.error(d.value.pos(), DiagCode::CannotInferType, vec![]);
                    }
                    return None;
                }
                t
            }
        };
        if !v.matches_in(&ty, &self.types) {
            self.type_mismatch(d.value.pos(), &ty.name(), &v.ty().name());
            return None;
        }
        Some((v, ty))
    }

    /// A `const` referred to by name in a constant expression (`NAME`, or `module.NAME`). `None` if the name is not a `const`.
    pub(super) fn const_ref(&mut self, e: &Expr) -> Option<Option<(Value, Ty)>> {
        match e {
            Expr::Name(name, _) => {
                if self.modules[self.cur_mod].consts.contains_key(name) {
                    let r = self.const_get(self.cur_mod, name);
                    self.trace_const(self.cur_mod, name);
                    return r;
                }
                if let Some(r) = self.repl_const(name) {
                    return Some(Some(r));
                }
                None
            }
            Expr::Qualified(module, name, p) => {
                let midx = self.const_module(module, *p)?;
                if !self.modules[midx].consts.contains_key(name) {
                    return None;
                }
                let r = self.const_get(midx, name);
                self.trace_const(midx, name);
                r
            }
            _ => None,
        }
    }

    /// Records a `const` used by a traced computation (`Program::command_calls`).
    fn trace_const(&mut self, midx: usize, name: &str) {
        let Some(trace) = self.const_trace.as_mut() else {
            return;
        };
        let decl = &self.modules[midx].consts[name].decl;
        trace.add_origin(crate::source_map::ValueOrigin {
            kind: crate::source_map::OriginKind::Const,
            module: self.modules[midx].name.clone(),
            name: name.to_string(),
            at: text::src_pos(decl.pos),
        });
    }

    /// The value of a `const` used in a constant expression (a failed one gives `None` without another diagnostic).
    pub(super) fn const_use(&mut self, r: Option<(Value, Ty)>) -> Option<Value> {
        if r.is_none() {
            self.const_quiet = true;
        }
        r.map(|(v, _)| v)
    }

    /// Whether a name is a `const` of the current module (or of the REPL).
    pub(super) fn is_const(&self, name: &str) -> bool {
        self.md().consts.contains_key(name) || self.repl_const(name).is_some()
    }

    /// A `const` used in an expression: its value as a constant node.
    pub(super) fn const_expr(&mut self, r: Option<(Value, Ty)>, p: Pos) -> Typed {
        match r {
            Some((v, ty)) => {
                let id = self.node(ExprKind::Const(v), p.line);
                (Some(ty), id)
            }
            None => self.failed(),
        }
    }

    /// In REPL input, a `const` of the script's current module (the REPL cannot declare its own).
    fn repl_const(&self, name: &str) -> Option<(Value, Ty)> {
        let r = self.repl.as_ref()?;
        if self.cur_mod != r.idx {
            return None;
        }
        match &self.modules[r.cur?].consts.get(name)?.state {
            ConstState::Done(Some(x)) => Some(x.clone()),
            _ => None,
        }
    }

    /// The module that `module` names, if it is an imported module with `const`s (no diagnostics).
    fn const_module(&self, module: &str, _p: Pos) -> Option<usize> {
        let midx = *self.md().imports.get(module)?;
        (!self.modules[midx].consts.is_empty()).then_some(midx)
    }

    /// A unary operator in a constant expression.
    pub(super) fn const_unary(
        &mut self,
        op: UnOp,
        inner: &Expr,
        hint: Option<&Ty>,
    ) -> Option<Value> {
        let v = self.const_rec(inner, hint)?;
        match (op, v) {
            (UnOp::Neg, Value::Int(n)) => match n.checked_neg() {
                Some(n) => Some(Value::Int(n)),
                None => self.const_failed(inner.pos(), "integer_overflow"),
            },
            (UnOp::Neg, Value::Float(x)) => Some(Value::Float(if x == 0.0 { 0.0 } else { -x })),
            (UnOp::Not, Value::Bool(b)) => Some(Value::Bool(!b)),
            (op, v) => {
                let want = if op == UnOp::Not { "bool" } else { "int" };
                self.type_mismatch(inner.pos(), want, &v.ty().name());
                None
            }
        }
    }

    /// A binary operator in a constant expression (the same rules as at run time: `int` with `int`, `float` with `float`, an
    /// integer literal next to a `float` is a `float`).
    pub(super) fn const_binary(
        &mut self,
        op: BinOp,
        a: &Expr,
        b: &Expr,
        p: Pos,
        hint: Option<&Ty>,
    ) -> Option<Value> {
        let arith = matches!(
            op,
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem
        );
        let side_hint = if arith && hint == Some(&Ty::Float) && !(is_int_lit(a) && is_int_lit(b)) {
            Some(Ty::Float)
        } else {
            None
        };
        let mut l = self.const_rec(a, side_hint.as_ref())?;
        let mut r = self.const_rec(b, side_hint.as_ref())?;
        let numeric = arith || matches!(op, BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge);
        if numeric || matches!(op, BinOp::Eq | BinOp::Ne) {
            if matches!(r, Value::Float(_)) && is_int_lit(a) {
                l = self.const_rec(a, Some(&Ty::Float))?;
            }
            if matches!(l, Value::Float(_)) && is_int_lit(b) {
                r = self.const_rec(b, Some(&Ty::Float))?;
            }
        }
        match op {
            BinOp::And | BinOp::Or => match (l, r) {
                (Value::Bool(x), Value::Bool(y)) => {
                    Some(Value::Bool(if op == BinOp::And { x && y } else { x || y }))
                }
                (Value::Bool(_), v) => {
                    self.type_mismatch(b.pos(), "bool", &v.ty().name());
                    None
                }
                (v, _) => {
                    self.type_mismatch(a.pos(), "bool", &v.ty().name());
                    None
                }
            },
            BinOp::Eq | BinOp::Ne => {
                let lt = l.ty();
                if !r.matches_in(&lt, &self.types) && !l.matches_in(&r.ty(), &self.types) {
                    self.type_mismatch(b.pos(), &lt.name(), &r.ty().name());
                    return None;
                }
                if matches!(l, Value::Fn(_)) {
                    self.invalid_op(p, op, &lt);
                    return None;
                }
                Some(Value::Bool((l == r) == (op == BinOp::Eq)))
            }
            _ => match (l, r) {
                (Value::Int(x), Value::Int(y)) => self.const_int_op(op, x, y, p),
                (Value::Float(x), Value::Float(y)) => self.const_float_op(op, x, y, p),
                (l @ (Value::Int(_) | Value::Float(_)), r) => {
                    self.type_mismatch(b.pos(), &l.ty().name(), &r.ty().name());
                    None
                }
                (l, _) => {
                    self.invalid_op(p, op, &l.ty());
                    None
                }
            },
        }
    }

    fn invalid_op(&mut self, p: Pos, op: BinOp, t: &Ty) {
        self.error(
            p,
            DiagCode::InvalidOperation,
            vec![("op", s(bin_op_name(op))), ("type", s(&t.name()))],
        );
    }

    fn const_int_op(&mut self, op: BinOp, x: i64, y: i64, p: Pos) -> Option<Value> {
        let r = match op {
            BinOp::Add => x.checked_add(y),
            BinOp::Sub => x.checked_sub(y),
            BinOp::Mul => x.checked_mul(y),
            BinOp::Div | BinOp::Rem if y == 0 => return self.const_failed(p, "division_by_zero"),
            BinOp::Div => x.checked_div(y),
            BinOp::Rem => x.checked_rem(y),
            BinOp::Lt => return Some(Value::Bool(x < y)),
            BinOp::Le => return Some(Value::Bool(x <= y)),
            BinOp::Gt => return Some(Value::Bool(x > y)),
            BinOp::Ge => return Some(Value::Bool(x >= y)),
            _ => unreachable!("handled by the caller"),
        };
        match r {
            Some(n) => Some(Value::Int(n)),
            None => self.const_failed(p, "integer_overflow"),
        }
    }

    fn const_float_op(&mut self, op: BinOp, x: f64, y: f64, p: Pos) -> Option<Value> {
        let r = match op {
            BinOp::Add => x + y,
            BinOp::Sub => x - y,
            BinOp::Mul => x * y,
            BinOp::Div if y == 0.0 => return self.const_failed(p, "division_by_zero"),
            BinOp::Div => x / y,
            BinOp::Rem => {
                self.invalid_op(p, op, &Ty::Float);
                return None;
            }
            BinOp::Lt => return Some(Value::Bool(x < y)),
            BinOp::Le => return Some(Value::Bool(x <= y)),
            BinOp::Gt => return Some(Value::Bool(x > y)),
            BinOp::Ge => return Some(Value::Bool(x >= y)),
            _ => unreachable!("handled by the caller"),
        };
        match finite_float(r) {
            Some(x) => Some(Value::Float(x)),
            None => self.const_failed(p, "non_finite_float"),
        }
    }

    fn const_failed(&mut self, p: Pos, code: &str) -> Option<Value> {
        self.error(p, DiagCode::ConstEvalFailed, vec![("error", s(code))]);
        None
    }
}

/// Whether the expression is an integer literal (or a negated one).
fn is_int_lit(e: &Expr) -> bool {
    match e {
        Expr::Int(..) => true,
        Expr::Unary(UnOp::Neg, inner, _) => matches!(**inner, Expr::Int(..)),
        _ => false,
    }
}

/// Whether a type made from a value has parts it could not decide (an empty `list` or `map`, or `None`).
fn has_unknown(t: &Ty) -> bool {
    match t {
        Ty::Unit => true,
        Ty::List(e) | Ty::Option(e) => has_unknown(e),
        Ty::Map(k, v) | Ty::Result(k, v) => has_unknown(k) || has_unknown(v),
        _ => false,
    }
}
