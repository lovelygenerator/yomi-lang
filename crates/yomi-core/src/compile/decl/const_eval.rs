//! Compilation: evaluating constant expressions (`const` values and the arguments that must be known at compile time).

use crate::value::OptionValue;
use crate::value::saved::Code;

use crate::compile::*;
use crate::value::{EnumValue, StructValue};

/// The most bytes (by the estimate of [`Value::approx_bytes`]) that constants and initial values make together. The same as
/// what the variables of a run may hold by default (`VmConfig::max_total_bytes`).
pub(in crate::compile) const MAX_CONST_BYTES: usize = 64 * 1024 * 1024;

impl Compiler<'_> {
    /// A constant initial value (literals, and expressions of only literals; values of `list`, `Some`, `None`, `struct` and
    /// `enum` built only from constants can be written). `hint` is the declared type (decides the type of `[]` and `None`).
    /// If it is not a constant, emits a diagnostic and returns `None`.
    pub(in crate::compile) fn const_value(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Value> {
        let before = self.diags.len();
        let quiet = core::mem::replace(&mut self.const_quiet, false);
        let outer_stand_in = core::mem::replace(&mut self.const_stand_in, false);
        let outer_unknown = core::mem::replace(&mut self.const_unknown, false);
        let v = self.const_rec(e, hint);
        self.const_unknown |= outer_unknown;
        let used_failed = core::mem::replace(&mut self.const_quiet, quiet);
        if core::mem::replace(&mut self.const_stand_in, outer_stand_in) {
            // A `const fn` call has no value yet: this pass is not the last, and what it reports here may be wrong
            self.const_stand_in = true;
            self.diags.truncate(before);
            return match (v, hint) {
                (None, Some(t)) => Some(self.default_const(t, e.pos())),
                (v, _) => v,
            };
        }
        // If no diagnostic was emitted inside, the whole expression is not a constant
        if v.is_none() && self.diags.len() == before && !used_failed {
            self.error(e.pos(), DiagCode::NotConstant, vec![]);
        }
        v
    }

    /// [`Self::const_rec`] for a part of a larger value. What is written there is as large as the source; a name or a call
    /// can stand for much more, and is counted.
    pub(in crate::compile) fn const_part(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Value> {
        let v = self.const_rec(e, hint)?;
        let written = matches!(
            e,
            Expr::Int(..)
                | Expr::Float(..)
                | Expr::Str(..)
                | Expr::Tuple(..)
                | Expr::List(..)
                | Expr::Map(..)
                | Expr::StructLit(..)
                | Expr::Some(..)
        );
        (written || self.count_const(v.approx_bytes(), e.pos())).then_some(v)
    }

    /// Counts `bytes` toward the values that constants and initial values make together. `false`: over the limit (reported).
    pub(in crate::compile) fn count_const(&mut self, bytes: usize, pos: Pos) -> bool {
        if let Some(left) = self.const_bytes_left.checked_sub(bytes) {
            self.const_bytes_left = left;
            return true;
        }
        self.error(
            pos,
            DiagCode::ConstTooLarge,
            vec![("limit", DiagArg::Int(MAX_CONST_BYTES as i64))],
        );
        false
    }

    /// The default value of a type, counted with the constants.
    pub(in crate::compile) fn default_const(&mut self, ty: &Ty, pos: Pos) -> Value {
        let values = ty.default_values(&self.types, &mut HashMap::default());
        // A number takes 8 bytes, and what holds others 24
        if self.count_const(values as usize * 24, pos) {
            ty.default_in(&self.types)
        } else {
            Value::Unit
        }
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
        let (Some(taken), Some(other)) = (&taken.value, &other.value) else {
            self.error(c.pos(), DiagCode::NotConstant, vec![]);
            return None;
        };
        // The type of a value that its place decides (`None`, `1` next to `2.5`) comes from the other branch
        let from_other = if hint.is_none() {
            self.const_type_beside(taken, other)
        } else {
            None
        };
        let hint = hint.or(from_other.as_ref());
        let v = self.const_rec(taken, hint)?;
        let vt = self.const_expr_ty(taken, &v);
        let o = self.const_not_run(other, hint.or(vt.as_ref()));
        let vt = v.ty();
        if let Some(o) = o
            && !o.matches_in(&vt, &self.types)
            && !v.matches_in(&o.ty(), &self.types)
        {
            self.type_mismatch(other.pos(), &vt.name(), &o.ty().name());
            return None;
        }
        Some(v)
    }

    /// The type that the value `taken` of a branch takes from the values of the other branch, if it takes one.
    #[inline(never)]
    fn const_type_beside(&mut self, taken: &Expr, other: &Expr) -> Option<Ty> {
        let int = super::consts::is_int_lit(taken);
        if !int && !self.position_only(taken) {
            return None;
        }
        let mut values = Vec::new();
        branch_values(other, &mut values);
        values.into_iter().find_map(|e| {
            if super::consts::is_int_lit(e) || self.position_only(e) {
                return None;
            }
            let v = self.const_quietly(e)?;
            self.const_expr_ty(e, &v)
                .filter(|t| !int || matches!(t, Ty::Float | Ty::Fixed))
        })
    }

    /// The value of a part of a constant expression that is not computed when running (`b` of `false && b`), for its type:
    /// what would fail when running is not reported.
    #[inline(never)]
    pub(super) fn const_not_run(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Value> {
        let before = self.diags.len();
        let quiet = core::mem::replace(&mut self.const_quiet, false);
        let v = self.const_rec(e, hint);
        if v.is_none() && self.diags.len() == before && !self.const_quiet {
            self.error(e.pos(), DiagCode::NotConstant, vec![]);
        }
        let mut i = 0;
        self.diags.retain(|d| {
            i += 1;
            i <= before || d.code != DiagCode::ConstEvalFailed
        });
        self.const_quiet = quiet;
        v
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
    pub(in crate::compile) fn const_kind(
        &mut self,
        decl: &TypeDecl,
        hint: Option<&Ty>,
        pos: Pos,
    ) -> Option<TypeKind> {
        if decl.params.is_empty() {
            return Some(decl.kind.clone());
        }
        match hint {
            Some(Ty::Struct(n, args) | Ty::Enum(n, args)) if **n == *decl.name => {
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
        if variants[vi].fields.is_some() {
            let written = format!(
                "{}::{}",
                crate::value::short_type_name(&decl.name),
                vr.variant
            );
            self.variant_kind_error(&written, true, vr.pos);
            return None;
        }
        let want = &variants[vi].args;
        if want.is_empty() && vr.args.is_empty() && vr.called {
            self.name_error(
                vr.pos,
                DiagCode::NameNotCallable,
                &format!(
                    "{}::{}",
                    crate::value::short_type_name(&decl.name),
                    vr.variant
                ),
            );
            return None;
        }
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
            let v = self.const_part(a, Some(w))?;
            if !v.matches_in(w, &self.types) {
                self.type_mismatch(a.pos(), &w.name(), &v.ty().name());
                return None;
            }
            args.push(v);
        }
        Some(Value::Enum(Shared::new(EnumValue::new_typed(
            self.names.name(&decl.name),
            self.names.name(&vr.variant),
            args,
        ))))
    }

    pub(in crate::compile) fn const_rec(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Value> {
        let v = self.const_any(e, hint);
        match (&v, hint) {
            (Some(v), Some(Ty::Dyn(t))) if !self.const_dyn(v, t, e.pos()) => None,
            _ => v,
        }
    }

    fn const_any(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Value> {
        match self.module_path_reading(e) {
            Some(Ok(alt)) => return self.const_rec(&alt, hint),
            Some(Err(())) => {
                self.const_quiet = true;
                return None;
            }
            None => {}
        }
        if let Expr::Field(base, name, p, sep) | Expr::Method(base, name, _, p, sep) = e
            && self.misused_sep(base, name, *sep, *p)
        {
            return None;
        }
        self.note_variant_hint(e, hint);
        if let Some(vr) = self.hinted_variant(e, hint) {
            return self.const_variant(&vr, hint);
        }
        if (hint == Some(&Ty::Fixed) || crate::compile::expr::is_fx_literal(e))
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
            Expr::Unary(op, inner, p) => {
                let h = if *op == UnOp::Neg { hint } else { None };
                self.const_unary(*op, inner, *p, h)
            }
            Expr::Binary(op, a, b, p) => self.const_binary(*op, a, b, *p, hint),
            Expr::If(i) => self.const_if(i, hint),
            Expr::Turbofish(t) => self.const_turbofish(t, hint),
            Expr::Field(_, _, _, Sep::Dot) | Expr::Method(_, _, _, _, Sep::Dot) => {
                self.const_access(e, hint)
            }
            Expr::Field(..)
            | Expr::Method(..)
            | Expr::Qualified(..)
            | Expr::QueryCall(..)
            | Expr::Index(..) => self.const_member(e, hint),
            _ => self.const_literal(e, hint),
        }
    }

    // `const_rec` is on the stack once per nesting level and per method of a chain, so the larger kinds are apart.

    /// The kinds that hold their parts, and names.
    #[inline(never)]
    fn const_literal(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Value> {
        match e {
            Expr::Int(n, p, _) if hint == Some(&Ty::Float) => {
                self.const_int_as_float(*n, false, *p)
            }
            Expr::Int(n, _, _) => Some(Value::Int(*n)),
            Expr::Float(x, ..) => Some(Value::Float(*x)),
            Expr::Bool(b, _) => Some(Value::Bool(*b)),
            Expr::Char(c, _) => Some(Value::Char(*c)),
            Expr::Str(parts, p) => {
                if self.unit.is_none() {
                    self.note_string(parts, *p);
                }
                let mut out = String::new();
                for p in parts {
                    match p {
                        StrPart::Text(t, ..) => out.push_str(t),
                        StrPart::Interp(x, ..) => {
                            let v = self.const_part(x, None)?;
                            // The script's `fmt` is not called here
                            if self.has_custom_display(&v.ty()) {
                                self.error(x.pos(), DiagCode::NotConstant, vec![]);
                                return None;
                            }
                            out.push_str(&v.to_text());
                        }
                    }
                }
                Some(Value::Str(out.into()))
            }
            Expr::Call(n, args, p, ..) if (n == "Ok" || n == "Err") && args.len() == 1 => {
                let ok = n == "Ok";
                let Some(Ty::Result(t, e)) = hint else {
                    self.error(*p, DiagCode::CannotInferType, vec![]);
                    return None;
                };
                let inner = if ok { t } else { e };
                let v = self.const_part(&args[0], Some(inner))?;
                if !v.matches_in(inner, &self.types) {
                    self.type_mismatch(args[0].pos(), &inner.name(), &v.ty().name());
                    return None;
                }
                Some(Value::result(if ok { Ok(v) } else { Err(v) }))
            }
            Expr::None(p) => match hint {
                Some(Ty::Option(_)) => Some(Value::Option(OptionValue(None))),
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
                let v = self.const_part(inner, inner_hint.as_ref())?;
                Some(Value::some(v))
            }
            Expr::Tuple(items, p) => {
                if items.is_empty() {
                    return Some(Value::Unit);
                }
                if items.len() > crate::value::MAX_TUPLE {
                    self.error(
                        *p,
                        DiagCode::InvalidTuple,
                        vec![("len", DiagArg::Int(items.len() as i64))],
                    );
                    return None;
                }
                let elems = match hint {
                    Some(Ty::Tuple(ts)) if ts.len() == items.len() => Some(&ts[..]),
                    _ => None,
                };
                let mut out = Vec::new();
                for (i, it) in items.iter().enumerate() {
                    let h = elems.map(|ts| &ts[i]);
                    let v = self.const_part(it, h)?;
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
                    let v = self.const_part(it, elem.as_ref())?;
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
                    let kv = self.const_part(k, kt.as_ref())?;
                    let vv = self.const_part(v, vt.as_ref())?;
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
            Expr::StructLit(tr, fields, base, p) if self.variant_lit_target(tr, hint).is_some() => {
                let ty = self.variant_lit_target(tr, hint)?;
                self.const_variant_lit(ty, tr, fields, base.as_deref(), *p, hint)
            }
            Expr::StructLit(tr, fields, base, p) => {
                let (idx, plan, filled) = self.struct_lit_plan(tr, fields, base.as_deref(), *p)?;
                let base = base.as_deref().filter(|b| !matches!(b, Expr::Default(..)));
                let decl = self.types[idx as usize].clone();
                let TypeKind::Struct { fields: decls } = &self.const_kind(&decl, hint, *p)? else {
                    return None;
                };
                let mut values: Vec<Option<Value>> = vec![None; decls.len()];
                for (src, di) in plan {
                    let want = &decls[di].1;
                    let v = self.const_part(&fields[src].value, Some(want))?;
                    if let Value::Int(x) = &v
                        && let Some(r) = self.registry.field_range_of(&decl.name, &decls[di].0)
                    {
                        self.check_in_range(
                            (&decl.name, &decls[di].0),
                            r,
                            *x,
                            fields[src].value.pos(),
                        );
                    }
                    if let Value::Str(text) = &v {
                        self.check_field_str(
                            &decl.name,
                            &decls[di].0,
                            text,
                            fields[src].value.pos(),
                        );
                    }
                    if !v.matches_in(want, &self.types) {
                        self.type_mismatch(fields[src].value.pos(), &want.name(), &v.ty().name());
                        return None;
                    }
                    values[di] = Some(v);
                }
                for (di, v) in filled {
                    values[di] = Some(v);
                }
                if let Some(b) = base {
                    let bv = self.const_rec(b, hint)?;
                    let Value::Struct(st) = &bv else {
                        self.type_mismatch(b.pos(), &decl.name, &bv.ty().name());
                        return None;
                    };
                    if st.ty() != &*decl.name {
                        self.type_mismatch(b.pos(), &decl.name, &bv.ty().name());
                        return None;
                    }
                    for (slot, v) in values.iter_mut().zip(st.values()) {
                        if slot.is_none() {
                            *slot = Some(v.clone());
                        }
                    }
                }
                Some(Value::Struct(Shared::new(StructValue::new_typed(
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
                    trace.add_origin(crate::tooling::source_map::ValueOrigin {
                        kind: crate::tooling::source_map::OriginKind::Let,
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
                    return self.const_named(r, hint, *p);
                }
                if let Some(v) = self.const_fn_name(e, hint) {
                    return v;
                }
                if let Some(lit) = self.fieldless_struct(self.cur_mod, None, name, *p) {
                    return self.const_rec(&lit, hint);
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
            Expr::Default(v, _) => Some(v.clone()),
            Expr::DefaultLiteral(lit, p) => {
                self.const_rec(&super::super::expr::literal_at(lit, *p), hint)
            }
            _ => self.const_member(e, hint),
        }
    }

    /// A call, a path, a field or a method.
    #[inline(never)]
    fn const_member(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Value> {
        if let Some(v) = self.const_tuple_struct(e, hint) {
            return v;
        }
        if let Some(v) = self.const_command(e, hint) {
            return v;
        }
        if let Some(call) = self.const_fn_target(e) {
            return self.const_fn_call(call, hint);
        }
        if let Some(r) = self.const_ref(e) {
            return self.const_named(r, hint, e.pos());
        }
        if let Some(r) = self.trait_const_ref(e) {
            return self.const_named(r, hint, e.pos());
        }
        if let Some(v) = self.const_fn_name(e, hint) {
            return v;
        }
        if let Some(vr) = self.as_variant_ref(e) {
            return self.const_variant(&vr, hint);
        }
        if let Expr::Qualified(module, name, p) = e
            && let Some(midx) = self.peek_module(module)
            && let Some(lit) = self.fieldless_struct(midx, Some(&(module.clone(), *p)), name, *p)
        {
            return self.const_rec(&lit, hint);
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

    /// `value.name` and `value.name(…)`.
    fn const_access(&mut self, e: &Expr, hint: Option<&Ty>) -> Option<Value> {
        let v = match e {
            Expr::Field(..) => self.const_field(e),
            _ => self.const_method(e),
        }??;
        if let Some(want @ (Ty::Fn(..) | Ty::Label(..))) = hint {
            self.keep_const_fn_part(e, &v, want);
        }
        Some(v)
    }

    /// A function value taken out of a constant.
    #[inline(never)]
    fn keep_const_fn_part(&mut self, e: &Expr, v: &Value, want: &Ty) {
        let code = match v {
            Value::Fn(fv) => Code::Fn(fv.f),
            Value::Label(l) => Code::Label(l.0),
            _ => return,
        };
        let written = crate::syntax::canon::expr(e);
        self.keep_const_fn_value(code, written, want, e.pos());
    }
}

/// The values of the branches of `e`, through the `if`s in them (`e` itself if it is not an `if`).
pub(super) fn branch_values<'e>(e: &'e Expr, out: &mut Vec<&'e Expr>) {
    match e {
        Expr::If(i) => {
            for v in i.then.value.iter().chain(&i.otherwise.value) {
                branch_values(v, out);
            }
        }
        _ => out.push(e),
    }
}
