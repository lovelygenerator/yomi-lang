//! Compilation: evaluating constant expressions (`const` values and the arguments that must be known at compile time).

use crate::compile::*;
use crate::value::{EnumValue, StructValue};
use std::sync::Arc;

impl Compiler<'_> {
    /// A constant initial value (literals, and expressions of only literals; values of `list`, `Some`, `None`, `struct` and
    /// `enum` built only from constants can be written). `hint` is the declared type (decides the type of `[]` and `None`).
    /// If it is not a constant, emits a diagnostic and returns `None`.
    pub(in crate::compile) fn const_value(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Value> {
        let before = self.diags.len();
        let quiet = std::mem::replace(&mut self.const_quiet, false);
        let v = self.const_rec(e, hint);
        let used_failed = std::mem::replace(&mut self.const_quiet, quiet);
        // If no diagnostic was emitted inside, the whole expression is not a constant
        if v.is_none() && self.diags.len() == before && !used_failed {
            self.error(e.pos(), DiagCode::NotConstant, vec![]);
        }
        v
    }

    /// An `if` expression as a constant: the condition and the values must be constants, and the blocks hold no statements.
    /// The branch not taken is evaluated only to check its type.
    pub(super) fn const_if(
        &mut self,
        i: &crate::syntax::ast::IfExpr,
        hint: Option<&Ty>,
    ) -> Option<Value> {
        let crate::syntax::ast::IfCond::Expr(c) = &i.cond else {
            self.error(i.pos, DiagCode::NotConstant, vec![]);
            return None;
        };
        for b in [&i.then, &i.otherwise] {
            if !b.stmts.is_empty() {
                self.error(b.pos, DiagCode::NotConstant, vec![]);
                return None;
            }
        }
        let cv = self.const_rec(c, None)?;
        let Value::Bool(cond) = cv else {
            self.error(
                c.pos(),
                DiagCode::ConditionNotBool,
                vec![("found", s(&cv.ty().name()))],
            );
            return None;
        };
        let (taken, other) = if cond {
            (&i.then, &i.otherwise)
        } else {
            (&i.otherwise, &i.then)
        };
        let v = self.const_rec(&taken.value, hint)?;
        let before = self.diags.len();
        let quiet = self.const_quiet;
        let vt = v.ty();
        let o = self.const_rec(&other.value, Some(hint.unwrap_or(&vt)));
        self.diags.truncate(before);
        self.const_quiet = quiet;
        if let Some(o) = o
            && !o.matches_in(&vt, &self.types)
            && !v.matches_in(&o.ty(), &self.types)
        {
            self.type_mismatch(other.value.pos(), &vt.name(), &o.ty().name());
            return None;
        }
        Some(v)
    }

    /// An integer literal where a `float` is expected, as a constant (`negate` for `-n`). A literal that a `float` cannot hold
    /// exactly is `int_literal_not_exact`.
    pub(super) fn const_int_as_float(&mut self, n: i64, negate: bool, p: Pos) -> Option<Value> {
        if n.unsigned_abs() > 1 << 53 {
            let written = if negate {
                format!("-{n}")
            } else {
                n.to_string()
            };
            self.error(
                p,
                DiagCode::IntLiteralNotExact,
                vec![("value", s(&written))],
            );
            return None;
        }
        let x = if negate { -(n as f64) } else { n as f64 };
        Some(Value::Float(if x == 0.0 { 0.0 } else { x }))
    }

    /// Turns an expression that can be evaluated as a constant into a value. If it is not a constant, emits a diagnostic and
    /// returns `None`. `hint` is the expected type (for deciding the type of `[]` and `map {}`).
    /// The contents of `decl` for a value made in a constant expression. The type arguments of a declaration with type
    /// parameters come only from the expected type.
    pub(super) fn const_kind(
        &mut self,
        decl: &TypeDecl,
        hint: Option<&Ty>,
        pos: Pos,
    ) -> Option<TypeKind> {
        if decl.params.is_empty() {
            return Some(decl.kind.clone());
        }
        match hint {
            Some(Ty::Struct(n, args) | Ty::Enum(n, args)) if *n == decl.name => {
                Some(decl.kind_with(args).into_owned())
            }
            _ => {
                self.error(pos, DiagCode::CannotInferType, vec![]);
                None
            }
        }
    }

    /// An `enum` variant as a constant.
    pub(super) fn const_variant(
        &mut self,
        vr: &VariantRef<'_>,
        hint: Option<&Ty>,
    ) -> Option<Value> {
        let (ty_idx, vi) = self.variant_lookup(vr)?;
        let decl = self.types[ty_idx as usize].clone();
        let TypeKind::Enum { variants } = &self.const_kind(&decl, hint, vr.pos)? else {
            return None;
        };
        let want = &variants[vi].args;
        if want.len() != vr.args.len() {
            self.arg_count_error(
                &format!("{}::{}", decl.name, vr.variant),
                want.len(),
                vr.args.len(),
                vr.pos,
            );
            return None;
        }
        let mut args = Vec::new();
        for (a, w) in vr.args.iter().zip(want) {
            let v = self.const_rec(a, Some(w))?;
            if !v.matches_in(w, &self.types) {
                self.type_mismatch(a.pos(), &w.name(), &v.ty().name());
                return None;
            }
            args.push(v);
        }
        Some(Value::Enum(Arc::new(EnumValue::new_typed(
            self.names.name(&decl.name),
            self.names.name(vr.variant),
            args,
        ))))
    }

    pub(in crate::compile) fn const_rec(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Value> {
        if let Expr::Field(base, name, p, sep) | Expr::Method(base, name, _, p, sep) = e
            && self.misused_sep(base, name, *sep, *p)
        {
            return None;
        }
        self.note_variant_hint(e, hint);
        if let Some(vr) = self.hinted_variant(e, hint) {
            return self.const_variant(&vr, hint);
        }
        if hint == Some(&Ty::Fixed)
            && let Some((v, _)) = self.fixed_literal(e)
        {
            return v.map(Value::Fixed);
        }
        if hint == Some(&Ty::Float)
            && let Expr::Unary(UnOp::Neg, inner, p) = e
            && let Expr::Int(n, _, _) = &**inner
        {
            return self.const_int_as_float(*n, true, *p);
        }
        match e {
            Expr::Int(n, p, _) if hint == Some(&Ty::Float) => {
                self.const_int_as_float(*n, false, *p)
            }
            Expr::Int(n, _, _) => Some(Value::Int(*n)),
            Expr::Float(x, ..) => Some(Value::Float(*x)),
            Expr::Bool(b, _) => Some(Value::Bool(*b)),
            Expr::Str(parts, _) => {
                let mut out = String::new();
                for p in parts {
                    match p {
                        StrPart::Text(t, ..) => out.push_str(t),
                        StrPart::Interp(x, ..) => {
                            let v = self.const_rec(x, None)?;
                            out.push_str(&v.to_text());
                        }
                    }
                }
                Some(Value::Str(out.into()))
            }
            Expr::Unary(op, inner, _) => {
                let h = if *op == UnOp::Neg { hint } else { None };
                self.const_unary(*op, inner, h)
            }
            Expr::Binary(op, a, b, p) => self.const_binary(*op, a, b, *p, hint),
            Expr::If(i) => self.const_if(i, hint),
            Expr::Call(n, args, p) if (n == "Ok" || n == "Err") && args.len() == 1 => {
                let ok = n == "Ok";
                let Some(Ty::Result(t, e)) = hint else {
                    self.error(*p, DiagCode::CannotInferType, vec![]);
                    return None;
                };
                let inner = if ok { t } else { e };
                let v = self.const_rec(&args[0], Some(inner))?;
                if !v.matches_in(inner, &self.types) {
                    self.type_mismatch(args[0].pos(), &inner.name(), &v.ty().name());
                    return None;
                }
                Some(Value::Result(Box::new(if ok { Ok(v) } else { Err(v) })))
            }
            Expr::None(p) => match hint {
                Some(Ty::Option(_)) => Some(Value::Option(None)),
                Some(_) => None,
                None => {
                    self.error(*p, DiagCode::CannotInferType, vec![]);
                    None
                }
            },
            Expr::Some(inner, _) => {
                let inner_hint = match hint {
                    Some(Ty::Option(t)) => Some((**t).clone()),
                    _ => None,
                };
                let v = self.const_rec(inner, inner_hint.as_ref())?;
                Some(Value::Option(Some(Box::new(v))))
            }
            Expr::Tuple(items, p) => {
                if !(crate::value::MIN_TUPLE..=crate::value::MAX_TUPLE).contains(&items.len()) {
                    self.error(
                        *p,
                        DiagCode::InvalidTuple,
                        vec![("len", DiagArg::Int(items.len() as i64))],
                    );
                    return None;
                }
                let elems = match hint {
                    Some(Ty::Tuple(ts)) if ts.len() == items.len() => Some(ts.as_slice()),
                    _ => None,
                };
                let mut out = Vec::new();
                for (i, it) in items.iter().enumerate() {
                    let h = elems.map(|ts| &ts[i]);
                    let v = self.const_rec(it, h)?;
                    if let Some(t) = h
                        && !v.matches_in(t, &self.types)
                    {
                        self.type_mismatch(it.pos(), &t.name(), &v.ty().name());
                        return None;
                    }
                    out.push(v);
                }
                Some(Value::tuple(out))
            }
            Expr::List(items, p) => {
                let elem = match hint {
                    Some(Ty::List(t)) => Some((**t).clone()),
                    _ => None,
                };
                if items.is_empty() && elem.is_none() && hint.is_none() {
                    self.error(*p, DiagCode::CannotInferType, vec![]);
                    return None;
                }
                let mut out = Vec::new();
                for it in items {
                    let v = self.const_rec(it, elem.as_ref())?;
                    if let Some(t) = &elem
                        && !v.matches_in(t, &self.types)
                    {
                        self.type_mismatch(it.pos(), &t.name(), &v.ty().name());
                        return None;
                    }
                    out.push(v);
                }
                Some(Value::List(out.into()))
            }
            Expr::Map(entries, p) => {
                let (kt, vt) = match hint {
                    Some(Ty::Map(k, v)) => (Some((**k).clone()), Some((**v).clone())),
                    _ => (None, None),
                };
                if entries.is_empty() && kt.is_none() && hint.is_none() {
                    self.error(*p, DiagCode::CannotInferType, vec![]);
                    return None;
                }
                let mut out: Vec<(Value, Value)> = Vec::new();
                for (k, v) in entries {
                    let kv = self.const_rec(k, kt.as_ref())?;
                    let vv = self.const_rec(v, vt.as_ref())?;
                    for (item, want, at) in [(&kv, &kt, k), (&vv, &vt, v)] {
                        if let Some(t) = want
                            && !item.matches_in(t, &self.types)
                        {
                            self.type_mismatch(at.pos(), &t.name(), &item.ty().name());
                            return None;
                        }
                    }
                    out.push((kv, vv));
                }
                // If a key repeats, the later value updates it (the position stays the first one)
                Some(Value::Map(crate::value::MapData::from_pairs(out)))
            }
            Expr::StructLit(tr, fields, base, p) => {
                let (idx, plan) = self.struct_lit_plan(tr, fields, base.is_some(), *p)?;
                let decl = self.types[idx as usize].clone();
                let TypeKind::Struct { fields: decls } = &self.const_kind(&decl, hint, *p)? else {
                    return None;
                };
                let mut values: Vec<Option<Value>> = vec![None; decls.len()];
                for (src, di) in plan {
                    let want = &decls[di].1;
                    let v = self.const_rec(&fields[src].value, Some(want))?;
                    if !v.matches_in(want, &self.types) {
                        self.type_mismatch(fields[src].value.pos(), &want.name(), &v.ty().name());
                        return None;
                    }
                    values[di] = Some(v);
                }
                if let Some(b) = base {
                    let bv = self.const_rec(b, hint)?;
                    let Value::Struct(st) = &bv else {
                        self.type_mismatch(b.pos(), &decl.name, &bv.ty().name());
                        return None;
                    };
                    if st.ty() != decl.name {
                        self.type_mismatch(b.pos(), &decl.name, &bv.ty().name());
                        return None;
                    }
                    for (slot, v) in values.iter_mut().zip(st.values()) {
                        if slot.is_none() {
                            *slot = Some(v.clone());
                        }
                    }
                }
                Some(Value::Struct(Arc::new(StructValue::new_typed(
                    self.names.shape(&decl),
                    values
                        .into_iter()
                        .map(|v| v.unwrap_or(Value::Unit))
                        .collect(),
                ))))
            }
            Expr::Name(name, p) => {
                if self.const_trace.is_some()
                    && let Some((local, slot, _)) = self.lookup(name)
                {
                    // Module variables (`save var`, `persistent var`) are never followed; their slots are not local slots
                    if !local || !self.const_trace.as_ref().is_some_and(|t| t.follow_lets) {
                        return None;
                    }
                    let lv = self.ctx().lets.values.get(&slot).cloned()?;
                    let module = self.md().name.clone();
                    let trace = self.const_trace.as_mut().expect("checked");
                    trace.slots.push(slot);
                    trace.slots.extend(lv.slots);
                    trace.add_origin(crate::tools::source_map::ValueOrigin {
                        kind: crate::tools::source_map::OriginKind::Let,
                        module,
                        name: name.clone(),
                        at: crate::compile::stmt::text::src_pos(lv.at),
                    });
                    for o in lv.origins {
                        trace.add_origin(o);
                    }
                    return Some(lv.value);
                }
                if let Some(r) = self.const_ref(e) {
                    return self.const_use(r);
                }
                // The name of an identity declaration (an `Identity` constant)
                let r = IdentRef {
                    module: None,
                    name: name.clone(),
                    pos: *p,
                };
                self.resolve_identity_const(&r)
                    .map(|i| Value::Identity(i.into()))
            }
            _ => {
                if let Some(vr) = self.as_variant_ref(e) {
                    return self.const_variant(&vr, hint);
                }
                if let Some(r) = self.const_ref(e) {
                    return self.const_use(r);
                }
                // An identity constant of another module (`module.案内人`)
                if let Expr::Qualified(module, name, p) = e
                    && self.peek_module(module).is_some()
                {
                    let r = IdentRef {
                        module: Some((module.clone(), *p)),
                        name: name.clone(),
                        pos: *p,
                    };
                    return self
                        .resolve_identity_const(&r)
                        .map(|i| Value::Identity(i.into()));
                }
                None
            }
        }
    }
}
