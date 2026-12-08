//! Compilation: type checking and code generation of expressions.

mod access;
mod literal;
mod method;
mod names;

pub(super) mod block;
pub(super) mod branch;
pub(super) mod call;
pub(super) mod exhaust;
pub(super) mod lambda;
pub(super) mod mutref;
pub(super) mod operators;
pub(super) mod option;
pub(super) mod pattern;
pub(super) mod result;
pub(super) mod ufcs;

use super::*;
use crate::base::ops::{ListOp, NumKind};
use crate::value::EnumValue;
use std::sync::Arc;

impl Compiler<'_> {
    /// Type-checks an expression and makes an IR expression. `None` if the type could not be decided (a diagnostic was
    /// emitted).
    pub(super) fn expr(&mut self, e: &Expr) -> Typed {
        self.expr_ir(e, None)
    }

    /// Type-checks an expression and makes an IR expression. `hint` is the expected type (decides the type of `[]` and
    /// `None`).
    pub(super) fn expr_ir(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        let (mut ty, id) = self.expr_unchecked(e, hint);
        // A value of a type that implements the trait is a `dyn` value where one is expected (the value stays as it is)
        if let (Some(Ty::Dyn(t)), Some(got)) = (hint, &ty)
            && !matches!(got, Ty::Dyn(_))
            && self.implements(got, t)
        {
            ty = hint.cloned();
        }
        let makes = matches!(
            self.ctx().ir.exprs[id].kind,
            ExprKind::List(_)
                | ExprKind::Tuple(_)
                | ExprKind::Map(_)
                | ExprKind::Some(_)
                | ExprKind::Struct { .. }
                | ExprKind::Enum { .. }
        );
        if makes {
            self.depth_checked((ty, id), 0)
        } else {
            (ty, id)
        }
    }

    fn expr_unchecked(&mut self, e: &Expr, hint: Option<&Ty>) -> Typed {
        self.note_variant_hint(e, hint);
        if let Some(vr) = self
            .as_variant_ref(e)
            .or_else(|| self.hinted_variant(e, hint))
        {
            return self.variant_expr(&vr, hint);
        }
        if hint == Some(&Ty::Float)
            && let Expr::Unary(UnOp::Neg, inner, p) = e
            && let Expr::Int(n, _, _) = &**inner
        {
            return self.int_as_float(*n, true, *p);
        }
        if hint == Some(&Ty::Fixed)
            && let Some((v, p)) = self.fixed_literal(e)
        {
            return match v {
                Some(x) => (
                    Some(Ty::Fixed),
                    self.node(ExprKind::Const(Value::Fixed(x)), p.line),
                ),
                None => self.failed(),
            };
        }
        match e {
            // A default value filled in when arranging arguments (its type is the parameter's type)
            Expr::Compiled(t, id, _) => (t.clone(), ExprId::from_raw(id.0)),
            Expr::Default(v, p) => (hint.cloned(), self.node(ExprKind::Const(v.clone()), p.line)),
            // Written in a call that does not accept named arguments (such as a method)
            Expr::Named(arg, inner, p) => {
                self.error(
                    *p,
                    DiagCode::UnknownArgument,
                    vec![("name", s("")), ("arg", s(arg))],
                );
                self.expr_ir(inner, hint)
            }
            // Written where no parameter rewrites a place (arguments of `&mut` parameters are handled by the call)
            Expr::MutRef(inner, p) => {
                self.error(
                    *p,
                    DiagCode::UnexpectedMutRef,
                    vec![("name", s("")), ("arg", s(""))],
                );
                self.expr_ir(inner, hint)
            }
            Expr::List(items, p) => self.list_literal(items, *p, hint),
            Expr::Tuple(items, p) => self.tuple_literal(items, *p, hint),
            Expr::Map(entries, p) => self.map_literal(entries, *p, hint),
            Expr::Some(inner, _) => {
                let inner_hint = match hint {
                    Some(Ty::Option(t)) => Some((**t).clone()),
                    _ => None,
                };
                let (t, i) = self.expr_ir(inner, inner_hint.as_ref());
                let id = self.node(ExprKind::Some(i), e.pos().line);
                (t.map(|t| Ty::Option(Box::new(t))), id)
            }
            Expr::Try(inner, p) => self.try_expr(inner, *p),
            Expr::None(p) => match hint {
                Some(t @ Ty::Option(_)) => (
                    Some(t.clone()),
                    self.node(ExprKind::Const(Value::Option(None)), p.line),
                ),
                Some(t) => {
                    self.type_mismatch(*p, &t.name(), "Option<_>");
                    self.failed()
                }
                None => {
                    self.error(*p, DiagCode::CannotInferType, vec![]);
                    self.failed()
                }
            },
            Expr::Index(base, idx, p) => self.index_expr(base, idx, *p),
            Expr::Field(base, name, p, sep) => {
                if self.misused_sep(base, name, *sep, *p) {
                    return self.failed();
                }
                self.field_expr(base, name, *p)
            }
            Expr::Method(base, name, args, p, sep) => {
                if self.misused_sep(base, name, *sep, *p) {
                    self.discard_exprs(args);
                    return self.failed();
                }
                self.method_expr(base, name, args, *p, true)
            }
            Expr::StructLit(tr, fields, base, p) => {
                self.struct_literal(tr, fields, base.as_deref(), *p, hint)
            }
            Expr::Int(n, p, _) if hint == Some(&Ty::Float) => self.int_as_float(*n, false, *p),
            Expr::Int(n, p, _) => (
                Some(Ty::Int),
                self.node(ExprKind::Const(Value::Int(*n)), p.line),
            ),
            Expr::Float(x, _, p) => (
                Some(Ty::Float),
                self.node(ExprKind::Const(Value::Float(*x)), p.line),
            ),
            Expr::Bool(b, p) => (
                Some(Ty::Bool),
                self.node(ExprKind::Const(Value::Bool(*b)), p.line),
            ),
            Expr::Str(parts, p) => (Some(Ty::Str), self.text_parts(parts, p.line, false)),
            Expr::CallValue(f, args, p) => {
                let callee = self.expr(f);
                match &callee.0 {
                    Some(Ty::Fn(..)) => self.call_value(callee, "", args, *p),
                    Some(t) => {
                        let t = t.name();
                        self.discard_exprs(args);
                        self.error(*p, DiagCode::NotCallable, vec![("type", s(&t))]);
                        self.failed()
                    }
                    None => {
                        self.discard_exprs(args);
                        self.failed()
                    }
                }
            }
            Expr::If(i) => self.if_expr(i, hint),
            Expr::Block(b) if b.value => self.block_value(b, hint),
            Expr::Block(b) => self.block_arg(b, hint),
            Expr::Match(m) => self.match_expr(m, hint),
            Expr::Lambda(l) => match hint {
                Some(Ty::Fn(ps, r)) => self.lambda_expr(l, Some(ps), Some(r)),
                _ => self.lambda_expr(l, None, None),
            },
            Expr::Name(name, p) => {
                let Some((local, slot, ty)) = self.lookup(name) else {
                    if let Some(r) = self.const_ref(e) {
                        return self.const_expr(r, *p);
                    }
                    // The name of a `fn` is a function value
                    if let Some(&flat) = self.md().fn_map.get(name) {
                        return self.fn_ref(flat, name, *p);
                    }
                    // If not a variable, the name of an identity declaration (a constant of type `Identity`)
                    let before = self.diags.len();
                    let r = IdentRef {
                        module: None,
                        name: name.clone(),
                        pos: *p,
                    };
                    if let Some(i) = self.resolve_identity_const(&r) {
                        let id = self.node(ExprKind::Const(Value::Identity(i.into())), p.line);
                        return (Some(Ty::Identity), id);
                    }
                    if self.diags.len() == before
                        && let Some(m) = self.omitted_const(name)
                    {
                        return self.expr_ir(&Expr::Qualified(m, name.clone(), *p), hint);
                    }
                    // A diagnostic was emitted for the ambiguous identity
                    if self.diags.len() == before {
                        self.unknown_name_hinted(name, *p, hint);
                    }
                    return self.failed();
                };
                let place = if local {
                    self.mark_read(slot);
                    if ty.as_ref().is_some_and(Ty::contains_fn) {
                        self.fn_use(slot);
                    }
                    PlaceRef::Local(slot)
                } else {
                    if self.impure_use(*p, "variable") {
                        return self.failed();
                    }
                    PlaceRef::Global(slot)
                };
                let id = self.node(ExprKind::Var(place), p.line);
                if local
                    && ty.as_ref().is_some_and(|t| {
                        !matches!(t, Ty::Unit | Ty::Int | Ty::Float | Ty::Fixed | Ty::Bool)
                    })
                {
                    self.ctx().ir.movable.insert(id);
                }
                (ty, id)
            }
            Expr::Qualified(module, name, p) => {
                let midx = match self.resolve_target(module, *p) {
                    None => return self.failed(),
                    Some(Target::Module(midx)) => midx,
                    Some(Target::Package) => {
                        if self.impure_use(*p, "host variable") {
                            return self.failed();
                        }
                        let Some((idx, ty, _)) = self.host_var(module, name, *p) else {
                            return self.failed();
                        };
                        let id = self.node(ExprKind::Var(PlaceRef::Host(idx)), p.line);
                        return (Some(ty), id);
                    }
                };
                let private = self.modules[midx].private.contains(name);
                if private && self.private_use(midx, name, *p) {
                    return self.failed();
                }
                if let Some(r) = self.const_get(midx, name) {
                    return self.const_expr(r, *p);
                }
                let Some((slot, ty)) = self.modules[midx].global_map.get(name).cloned() else {
                    // An identity constant of another module (`module.案内人`)
                    if let Some(display) = self.modules[midx].early_identities.get(name) {
                        let v = Identity {
                            id: name.clone(),
                            name: display.clone(),
                        };
                        let id = self.node(ExprKind::Const(Value::Identity(v.into())), p.line);
                        return (Some(Ty::Identity), id);
                    }
                    if let Some(&flat) = self.modules[midx].fn_map.get(name) {
                        return self.fn_ref(flat, &format!("{module}::{name}"), *p);
                    }
                    self.unknown_qualified(midx, module, name, *p);
                    return self.failed();
                };
                if self.impure_use(*p, "variable") {
                    return self.failed();
                }
                (
                    Some(ty),
                    self.node(ExprKind::Var(PlaceRef::Global(slot)), p.line),
                )
            }
            Expr::QueryCall(package, member, args, p, ..) if self.var_exists(package) => {
                // A method of a variable, `variable.method(...)`
                let base = Expr::Name(package.clone(), *p);
                self.method_expr(&base, member, args, *p, true)
            }
            Expr::QueryCall(package, member, args, p, spans) => {
                self.query_call(package, member, args, *p, (Some(spans), true))
            }
            Expr::LabelCall(call) => {
                let (t, id) = self.label_call(call, true);
                (t, id)
            }
            Expr::Command(call) | Expr::MisplacedCommand(call) => {
                self.misplaced_command(call);
                self.failed()
            }
            // `+x` is `x` itself for numbers (a numeric literal keeps the type wanted here), and `Pos` for other types
            Expr::Unary(UnOp::Pos, inner, p) => {
                let (t, operand) = self.expr_ir(inner, hint);
                match t {
                    Some(t) if numeric_ok(&t, false) => (Some(t), operand),
                    Some(t) => {
                        match self.find_op(crate::compile::expr::operators::OpTrait::Pos, &t, None)
                        {
                            Some((out, target)) => {
                                let id = self.op_call(target, vec![operand], p.line);
                                (Some(out), id)
                            }
                            None => {
                                self.error(
                                    *p,
                                    DiagCode::InvalidOperation,
                                    vec![("op", s("+")), ("type", s(&t.name()))],
                                );
                                self.failed()
                            }
                        }
                    }
                    None => self.failed(),
                }
            }
            Expr::Unary(op, inner, p) => {
                let (t, operand) = self.expr_ir(inner, None);
                let trait_of = if *op == UnOp::Neg {
                    crate::compile::expr::operators::OpTrait::Neg
                } else {
                    crate::compile::expr::operators::OpTrait::Not
                };
                if let Some(t) = &t
                    && !numeric_ok(t, false)
                    && *t != Ty::Bool
                    && let Some((out, target)) = self.find_op(trait_of, t, None)
                {
                    if matches!(target, crate::compile::expr::operators::OpTarget::Fn(_))
                        && self.impure_use(*p, "fn")
                    {
                        return self.failed();
                    }
                    let id = self.op_call(target, vec![operand], p.line);
                    return (Some(out), id);
                }
                let op = match (op, &t) {
                    (UnOp::Not, Some(Ty::Int)) => UnOp::BitNot,
                    (op, _) => *op,
                };
                let id = self.node(ExprKind::Unary { op, operand }, p.line);
                let t = match op {
                    UnOp::BitNot => Some(Ty::Int),
                    UnOp::Neg => match t {
                        Some(t) if numeric_ok(&t, false) => Some(t),
                        Some(t) => {
                            self.error(
                                *p,
                                DiagCode::InvalidOperation,
                                vec![("op", s("-")), ("type", s(&t.name()))],
                            );
                            None
                        }
                        None => None,
                    },
                    UnOp::Pos => unreachable!("上で扱った"),
                    UnOp::Not => {
                        if let Some(t) = t
                            && t != Ty::Bool
                        {
                            self.type_mismatch(inner.pos(), "bool", &t.name());
                        }
                        Some(Ty::Bool)
                    }
                };
                (t, id)
            }
            Expr::Binary(op, l, r, p) => self.binary(*op, l, r, *p),
            Expr::Call(name, args, p) if self.is_result_ctor(name) => {
                self.result_ctor(name == "Ok", args, hint, *p)
            }
            Expr::Call(name, args, p) if name == "collect" && self.is_builtin_generic(name) => {
                self.collect_call(args, hint, *p)
            }
            Expr::Call(name, args, p) => self.call(name, args, *p),
            Expr::Infix(name, l, r, p) => self.infix_call(name, l, r, *p),
        }
    }

    /// Compiles a binary operation (including the short circuits of `&&` and `||`) and returns the result type. `None` if the
    /// type cannot be decided.
    pub(super) fn binary(&mut self, op: BinOp, l: &Expr, r: &Expr, p: Pos) -> Typed {
        if matches!(op, BinOp::And | BinOp::Or) {
            let (lt, lhs) = self.expr_ir(l, None);
            self.expect_ty(l, lt, Ty::Bool);
            let (rt, rhs) = self.expr_ir(r, None);
            self.expect_ty(r, rt, Ty::Bool);
            let ty = Operand::Other;
            return (
                Some(Ty::Bool),
                self.node(ExprKind::Binary { op, ty, lhs, rhs }, p.line),
            );
        }
        // `Left == b`: a bare name that means nothing here takes its type from the right-hand side
        let eq = matches!(op, BinOp::Eq | BinOp::Ne);
        let (mut lt, mut lhs, rt, rhs) = if eq && self.unresolved_name(l) {
            let (rt, rhs) = self.expr_ir(r, None);
            let (lt, lhs) = self.expr_ir(l, rt.as_ref());
            (lt, lhs, rt, rhs)
        } else {
            let (lt, lhs) = self.expr_ir(l, None);
            // The right-hand side of `==` / `!=` has the same type as the left (decides the type of `xs == []` and
            // `x == None`). An integer literal on the right of a `float` is a `float`
            let (rt, rhs) = if eq || matches!(lt, Some(Ty::Float | Ty::Fixed)) {
                self.expr_ir(r, lt.as_ref())
            } else {
                self.expr_ir(r, None)
            };
            (lt, lhs, rt, rhs)
        };
        // An integer literal on the left of a `float` is a `float` (typed again with the right side's type); a numeric
        // literal on the left of a `fixed` is a `fixed`
        if lt == Some(Ty::Int) && rt == Some(Ty::Float) && is_int_literal(l) {
            (lt, lhs) = self.expr_ir(l, Some(&Ty::Float));
        } else if rt == Some(Ty::Fixed)
            && matches!(lt, Some(Ty::Int | Ty::Float))
            && is_number_literal(l)
        {
            (lt, lhs) = self.expr_ir(l, Some(&Ty::Fixed));
        }
        if let Some(ot) = crate::compile::expr::operators::OpTrait::of_binary(op)
            && let (Some(a), Some(b)) = (&lt, &rt)
            && !(numeric_ok(a, false) && numeric_ok(b, false))
            && self.has_op_for(ot, a, b)
        {
            let (mut a, mut b) = (a.clone(), b.clone());
            let (mut lhs, mut rhs) = (lhs, rhs);
            if self.find_op(ot, &a, Some(&b)).is_none() {
                // A numeric literal on one side takes the type the implementation wants (`v * 2`, `2 * v`)
                if is_number_literal(r)
                    && let Some(want) = self.op_literal_side(ot, &a, true)
                {
                    let (t, id) = self.expr_ir(r, Some(&want));
                    (b, rhs) = (t.unwrap_or(b), id);
                } else if is_number_literal(l)
                    && let Some(want) = self.op_literal_side(ot, &b, false)
                {
                    let (t, id) = self.expr_ir(l, Some(&want));
                    (a, lhs) = (t.unwrap_or(a), id);
                }
            }
            match self.find_op(ot, &a, Some(&b)) {
                Some((out, target)) => {
                    if matches!(target, crate::compile::expr::operators::OpTarget::Fn(_))
                        && self.impure_use(p, "fn")
                    {
                        return self.failed();
                    }
                    let id = self.op_call(target, vec![lhs, rhs], p.line);
                    return (Some(out), id);
                }
                None => {
                    let shown = if numeric_ok(&a, false) { &b } else { &a };
                    self.error(
                        p,
                        DiagCode::InvalidOperation,
                        vec![("op", s(bin_op_name(op))), ("type", s(&shown.name()))],
                    );
                    return self.failed();
                }
            }
        }
        let ty = Operand::of(lt.as_ref());
        let id = self.node(ExprKind::Binary { op, ty, lhs, rhs }, p.line);
        if op.is_bit() {
            let shift = matches!(op, BinOp::Shl | BinOp::Shr);
            return match (lt, rt) {
                (Some(a), Some(b)) if a == b && (a == Ty::Int || (a == Ty::Bool && !shift)) => {
                    (Some(a), id)
                }
                (Some(a), Some(b))
                    if a == b || !matches!(a, Ty::Int | Ty::Bool) || (shift && a == Ty::Bool) =>
                {
                    self.error(
                        p,
                        DiagCode::InvalidOperation,
                        vec![("op", s(bin_op_name(op))), ("type", s(&a.name()))],
                    );
                    self.failed()
                }
                (Some(a), Some(b)) => {
                    self.type_mismatch(r.pos(), &a.name(), &b.name());
                    self.failed()
                }
                _ => self.failed(),
            };
        }
        let comparison = matches!(
            op,
            BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne
        );
        if matches!(op, BinOp::Eq | BinOp::Ne) {
            if let Some(a) = &lt
                && !self.meets(a, &Constraint::Eq)
            {
                self.error(
                    p,
                    DiagCode::InvalidOperation,
                    vec![("op", s(bin_op_name(op))), ("type", s(&a.name()))],
                );
            } else if let (Some(a), Some(b)) = (lt, rt)
                && a != b
            {
                self.type_mismatch(r.pos(), &a.name(), &b.name());
            }
            return (Some(Ty::Bool), id);
        }
        // `<` and the like on the other types that have an order (`str`, `bool`, `impl Ord`, a parameter `T: Ord`)
        if comparison
            && let Some(a) = &lt
            && !numeric_ok(a, false)
        {
            if !self.meets(a, &Constraint::Ord) {
                self.error(
                    p,
                    DiagCode::InvalidOperation,
                    vec![("op", s(bin_op_name(op))), ("type", s(&a.name()))],
                );
            } else if let Some(b) = &rt
                && a != b
            {
                self.type_mismatch(r.pos(), &a.name(), &b.name());
            }
            return (Some(Ty::Bool), id);
        }
        let operand = self.numeric_operands(bin_op_name(op), (lt, rt), r, p, op == BinOp::Rem);
        (if comparison { Some(Ty::Bool) } else { operand }, id)
    }

    /// An expression whose type could not be decided (a diagnostic was emitted).
    pub(super) fn failed(&mut self) -> Typed {
        (None, self.error_node())
    }

    /// Checks an expression only for diagnostics (not turned into code).
    pub(super) fn discard_exprs(&mut self, es: &[Expr]) {
        for e in es {
            self.expr_ir(e, None);
        }
    }

    /// Checks the operand types of arithmetic and ordering comparisons. Returns the result type (`None` if it cannot be
    /// decided).
    ///
    /// `invalid_operation` if the left side has a type that cannot be used with this operation, `type_mismatch` if the left
    /// and right types differ. `int_only` is for operations like `%` that can only be used on `int`.
    pub(super) fn numeric_operands(
        &mut self,
        op: &str,
        (lt, rt): (Option<Ty>, Option<Ty>),
        r: &Expr,
        p: Pos,
        int_only: bool,
    ) -> Option<Ty> {
        let invalid = |this: &mut Self, t: Ty| {
            this.error(
                p,
                DiagCode::InvalidOperation,
                vec![("op", s(op)), ("type", s(&t.name()))],
            );
        };
        match (lt, rt) {
            (Some(a), _) if !numeric_ok(&a, int_only) => {
                invalid(self, a);
                None
            }
            (Some(a), Some(b)) if a != b => {
                self.type_mismatch(r.pos(), &a.name(), &b.name());
                Some(a)
            }
            (Some(a), _) => Some(a),
            (None, Some(b)) if !numeric_ok(&b, int_only) => {
                invalid(self, b);
                None
            }
            (None, _) => None,
        }
    }

    /// If the type `found` of expression `e` differs from `want`, emits a type mismatch error (if `found` is `None`, a
    /// diagnostic was already emitted, so it does nothing).
    pub(super) fn expect_ty(&mut self, e: &Expr, found: Option<Ty>, want: Ty) {
        if let Some(f) = found
            && f != want
        {
            self.type_mismatch(e.pos(), &want.name(), &f.name());
        }
    }
}

/// Whether `name` is a method that the type has by itself (it wins over a function called with the method syntax).
/// The `list` methods that take no function and make a new value.
pub(super) const LIST_PLAIN_METHODS: &[&str] = &[
    "sort",
    "reverse",
    "sum",
    "product",
    "min",
    "max",
    "choose",
    "first",
    "last",
    "get",
    "enumerate",
    "zip",
    "unzip",
    "take",
    "skip",
    "chunks",
    "windows",
    "flatten",
    "unique",
    "dedup",
];

/// The `list` methods that change the list in place (statements; `pop` and `remove` also give a value).
pub(super) const LIST_STATEMENT_METHODS: &[&str] = &[
    "push", "insert", "remove", "clear", "shuffle", "extend", "retain", "truncate", "swap", "pop",
];

fn builtin_method(ty: &Ty, name: &str) -> bool {
    match ty {
        Ty::List(_) => {
            matches!(name, "len" | "is_empty" | "contains")
                || LIST_PLAIN_METHODS.contains(&name)
                || LIST_STATEMENT_METHODS.contains(&name)
                || crate::compile::expr::lambda::Hof::from_name(name).is_some()
        }
        Ty::Map(..) => matches!(
            name,
            "len" | "is_empty" | "has" | "get" | "keys" | "values" | "entries" | "remove" | "clear"
        ),
        Ty::Option(_) => crate::compile::expr::option::OptMethod::from_name(name).is_some(),
        Ty::Result(..) => crate::compile::expr::result::ResMethod::from_name(name).is_some(),
        Ty::Int | Ty::Float | Ty::Fixed => {
            crate::value::numeric::NumMethod::lookup(ty, name).is_some()
        }
        _ => false,
    }
}

/// An integer literal, optionally with a unary `-` (`5`, `-5`).
fn is_int_literal(e: &Expr) -> bool {
    match e {
        Expr::Int(..) => true,
        Expr::Unary(UnOp::Neg, inner, _) => matches!(&**inner, Expr::Int(..)),
        _ => false,
    }
}

/// Whether the expression is a numeric literal (with a `-` in front, too).
fn is_number_literal(e: &Expr) -> bool {
    match e {
        Expr::Int(..) | Expr::Float(..) => true,
        Expr::Unary(UnOp::Neg, inner, _) => matches!(**inner, Expr::Int(..) | Expr::Float(..)),
        _ => false,
    }
}

/// The written form of the head of a member (for diagnostics).
fn canon_head(base: &Expr) -> String {
    crate::syntax::canon::expr(base)
}

/// Whether a field name is a tuple element number (`0`, or digits not starting with `0`).
pub(super) fn is_tuple_index(name: &str) -> bool {
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_digit())
        && (name == "0" || !name.starts_with('0'))
}
