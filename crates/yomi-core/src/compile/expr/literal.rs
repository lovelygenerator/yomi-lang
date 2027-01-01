//! Compilation: literals of structs, lists, tuples, maps and numbers.

use super::*;
use crate::compile::decl::generic::fill_late;

/// What [`Compiler::struct_lit_plan`] found: the type index, (written field, declared field) pairs, and the defaults that
/// fill the fields not written (declared field, value).
pub(in crate::compile) type StructLitPlan = (u32, Vec<(usize, usize)>, Vec<(usize, Value)>);

impl Compiler<'_> {
    /// Checks a struct literal: the type and field names (unknown, duplicate, missing). If there are no problems, returns the
    /// type index, for each field in the order written its position in the declaration, and with a bare `..` (`base` is
    /// [`Expr::Default`]) the declared defaults of the fields not written (position in the declaration, value).
    pub(in crate::compile) fn struct_lit_plan(
        &mut self,
        tr: &TypeRef,
        fields: &[FieldInit],
        base: Option<&Expr>,
        pos: Pos,
    ) -> Option<StructLitPlan> {
        self.struct_lit_plan_known(tr, fields, base, pos, &mut None)
    }

    /// `brace_kind_mismatch` for `Name { … }` where `Name` is a type but not a struct whose values a literal makes.
    fn not_struct_error(&mut self, pos: Pos, written: &str) {
        self.error(
            pos,
            DiagCode::BraceKindMismatch,
            vec![("name", s(written)), ("expected", s("not_struct"))],
        );
    }

    /// [`Compiler::struct_lit_plan`], also setting `known` to the type index once the type is found (so that a literal with
    /// problems can still check its values against the fields' types).
    #[inline(never)]
    fn struct_lit_plan_known(
        &mut self,
        tr: &TypeRef,
        fields: &[FieldInit],
        base: Option<&Expr>,
        pos: Pos,
        known: &mut Option<u32>,
    ) -> Option<StructLitPlan> {
        let fill = matches!(base, Some(Expr::Default(..)));
        let has_base = base.is_some() && !fill;
        let written = tr.written();
        let by_full = written.strip_prefix(crate::compile::expr::assoc::TYPE_BY_FULL_NAME);
        let idx = if written == crate::compile::decl::traits::BUILTIN_RANGE_REF {
            self.types
                .iter()
                .position(|t| *t.name == *crate::compile::decl::traits::RANGE)? as u32
        } else if let Some(full) = by_full {
            crate::value::type_index(&self.types, full)? as u32
        } else if crate::syntax::keywords::is_builtin_type_name(&written)
            && !self
                .types
                .iter()
                .any(|t| t.name.rsplit(crate::base::ident::PATH_SEP).next() == Some(&written[..]))
        {
            // A built-in type with no declaration (`int`, `list`, …)
            self.not_struct_error(tr.pos, &written);
            return None;
        } else {
            self.find_type_ref(tr, &written)?
        };
        let decl = self.types[idx as usize].clone();
        let TypeKind::Struct { fields: decls } = &decl.kind else {
            self.not_struct_error(tr.pos, &written);
            return None;
        };
        // `Iter` is a struct only to the type checker (its values are made by methods)
        if *decl.name == *crate::value::ITER_TYPE || crate::value::is_handle_type(&decl.name) {
            self.not_struct_error(tr.pos, &written);
            return None;
        }
        *known = Some(idx);
        if by_full.is_none() && self.foreign_non_exhaustive(idx) {
            // Reported, but the literal is still checked against the fields' types (no follow-on errors)
            self.error(
                tr.pos,
                DiagCode::NonExhaustiveStruct,
                vec![("name", s(&decl.name))],
            );
        }
        // `Type::default()` of a type whose fields all have default values may come from any module
        if by_full.is_none() && self.has_hidden_fields(&decl.name) {
            // Only the declaring module makes values of a type with private fields
            let hidden = decls
                .iter()
                .map(|(n, _)| n)
                .find(|n| self.hidden_field(&decl.name, n))
                .cloned()
                .unwrap_or_default();
            let at = fields
                .iter()
                .find(|f| *f.name == *hidden)
                .map_or(pos, |f| f.pos);
            // Reported, but the literal is still checked against the fields' types (no follow-on errors)
            self.private_field_error(at, &decl.name, &hidden);
        }
        let mut ok = true;
        let mut plan: Vec<(usize, usize)> = Vec::new();
        let mut given = vec![false; decls.len()];
        for (src, f) in fields.iter().enumerate() {
            match decls.iter().position(|(n, _)| **n == *f.name) {
                None => {
                    let found = suggest(&f.name, decls.iter().map(|(n, _)| n.as_ref()));
                    let mut args = vec![("name", s(&f.name)), ("type", s(&decl.name))];
                    if !found.is_empty() {
                        args.push(("suggestions", DiagArg::List(found)));
                    }
                    self.error(f.pos, DiagCode::UnknownField, args);
                    ok = false;
                }
                Some(di) if given[di] => {
                    self.name_error(f.pos, DiagCode::DuplicateField, &f.name);
                    ok = false;
                }
                Some(di) => {
                    given[di] = true;
                    plan.push((src, di));
                }
            }
        }
        let mut filled = Vec::new();
        for (di, g) in given.iter().enumerate() {
            if *g || has_base {
                continue;
            }
            if fill {
                match self.field_default(&decl.name, &decls[di].0) {
                    Some(Some(v)) => {
                        filled.push((di, v));
                        continue;
                    }
                    // Already reported at the declaration
                    Some(None) => {
                        ok = false;
                        continue;
                    }
                    None => {}
                }
            }
            self.error(
                pos,
                DiagCode::MissingField,
                vec![("name", s(&decls[di].0)), ("type", s(&decl.name))],
            );
            ok = false;
        }
        ok.then_some((idx, plan, filled))
    }

    /// An expression of a struct literal. Evaluated in the order written.
    pub(in crate::compile) fn struct_literal(
        &mut self,
        tr: &TypeRef,
        fields: &[FieldInit],
        base: Option<&Expr>,
        pos: Pos,
        hint: Option<&Ty>,
    ) -> Typed {
        let mut known = None;
        let Some((idx, plan, filled)) =
            self.struct_lit_plan_known(tr, fields, base, pos, &mut known)
        else {
            // The values are still checked, against the declared fields' types where the type was found (no follow-on
            // errors such as `cannot_infer_type` for `[]`)
            let decls = known.and_then(|i| match &self.types[i as usize].kind {
                TypeKind::Struct { fields } if self.types[i as usize].params.is_empty() => {
                    Some(fields.clone())
                }
                _ => None,
            });
            for f in fields {
                let hint = decls
                    .as_ref()
                    .and_then(|d| d.iter().find(|(n, _)| **n == *f.name))
                    .map(|(_, t)| t.clone());
                self.expr_ir(&f.value, hint.as_ref());
            }
            if let Some(b) = base.filter(|b| !matches!(b, Expr::Default(..))) {
                self.expr_ir(b, None);
            }
            return self.failed();
        };
        let base = base.filter(|b| !matches!(b, Expr::Default(..)));
        let decl = self.types[idx as usize].clone();
        let TypeKind::Struct { fields: decls } = crate::compile::decl::generic::fresh_kind(&decl)
        else {
            return self.failed();
        };
        // `..base`: its type is the literal's type (its type arguments decide the literal's)
        let base_ir = match base {
            Some(b) => {
                let (bt, id) = self.expr_ir(b, hint);
                match &bt {
                    Some(t @ Ty::Struct(n, _)) if **n == *decl.name => Some((Some(t.clone()), id)),
                    Some(t) => {
                        self.type_mismatch(b.pos(), &decl.name, &t.name());
                        return self.failed();
                    }
                    None => return self.failed(),
                }
            }
            None => None,
        };
        let seed = base_ir.as_ref().and_then(|(t, _)| t.clone());
        let mut s = Self::type_args_from_hint(&decl, seed.as_ref().or(hint));
        // What nothing else decides in `Self { … }` has the type arguments of the `impl`
        let me = self.body_self.clone().filter(|_| tr.name == "Self");
        let late: Vec<(String, Ty)> = Self::type_args_from_hint(&decl, me.as_ref())
            .into_iter()
            .collect();
        self.explicit_literal_args(&decl, &mut s);
        let mut order: Vec<u32> = plan.iter().map(|&(_, di)| di as u32).collect();
        let mut values = vec![None; plan.len()];
        for i in self.typing_order(plan.iter().map(|&(src, _)| &fields[src].value)) {
            let (src, di) = plan[i];
            let f = &fields[src];
            self.check_field_value(&decl.name, &decls[di].0, Some(&f.value), f.pos);
            let _ = Self::project_bindings(&decl, &mut s);
            if !late.is_empty() && self.position_only(&f.value) {
                fill_late(&late, Some(&decls[di].1), &mut s);
            }
            values[i] = Some(self.type_arg_value(&f.value, &decls[di].1, &mut s));
        }
        let mut values: Vec<ExprId> = values
            .into_iter()
            .map(|v| v.expect("どのフィールドも読んだ"))
            .collect();
        for (di, v) in filled {
            order.push(di as u32);
            values.push(self.node(ExprKind::Const(v), pos.line));
        }
        for (k, t) in late {
            s.entry(k).or_insert(t);
        }
        let id = self.node(
            ExprKind::Struct {
                ty: idx,
                order,
                fields: values,
                base: base_ir.map(|(_, id)| id),
            },
            pos.line,
        );
        (self.made_type(&decl, &s, pos), id)
    }

    /// A list literal `[a, b]`. The type of an empty list is decided from the expected type (`hint`).
    pub(in crate::compile) fn list_literal(
        &mut self,
        items: &[Expr],
        pos: Pos,
        hint: Option<&Ty>,
    ) -> Typed {
        let mut elem: Option<Ty> = match hint {
            Some(Ty::List(t)) => Some((**t).clone()),
            _ => None,
        };
        if let Some(h) = hint
            && !matches!(h, Ty::List(_))
        {
            self.type_mismatch(pos, &h.name(), "list<_>");
            self.discard_exprs(items);
            return self.failed();
        }
        let mut failed = false;
        let mut ids: Vec<Option<ExprId>> = vec![None; items.len()];
        for i in self.typing_order(items.iter()) {
            let it = &items[i];
            let (got, id) = self.expr_ir(it, elem.as_ref());
            ids[i] = Some(id);
            match (&elem, got) {
                (Some(want), Some(g)) if *want != g => {
                    self.type_mismatch(it.pos(), &want.name(), &g.name());
                }
                (None, Some(g)) => elem = Some(g),
                (None, None) => failed = true,
                _ => {}
            }
        }
        let ids: Vec<ExprId> = ids
            .into_iter()
            .map(|i| i.expect("どの要素も読んだ"))
            .collect();
        if items.is_empty() && elem.is_none() {
            self.error(pos, DiagCode::CannotInferType, vec![]);
            return self.failed();
        }
        let id = self.node(ExprKind::List(ids), pos.line);
        if failed {
            (None, id)
        } else {
            (elem.map(Ty::list), id)
        }
    }

    /// A tuple `(a, b, ...)`. The element types come from the elements; an expected tuple type of the same size gives each
    /// element its expected type (so that `(1, 2)` can be `(float, int)`).
    pub(in crate::compile) fn tuple_literal(
        &mut self,
        items: &[Expr],
        pos: Pos,
        hint: Option<&Ty>,
    ) -> Typed {
        if items.is_empty() {
            return (
                Some(Ty::Unit),
                self.node(ExprKind::Const(Value::Unit), pos.line),
            );
        }
        if items.len() > crate::value::MAX_TUPLE {
            self.error(
                pos,
                DiagCode::InvalidTuple,
                vec![("len", DiagArg::Int(items.len() as i64))],
            );
            self.discard_exprs(items);
            return self.failed();
        }
        let hints: Option<&[Ty]> = match hint {
            Some(Ty::Tuple(ts)) if ts.len() == items.len() => Some(&ts[..]),
            _ => None,
        };
        let mut tys = Vec::new();
        let mut ids = Vec::new();
        for (i, it) in items.iter().enumerate() {
            let (got, id) = self.expr_ir(it, hints.map(|h| &h[i]));
            ids.push(id);
            tys.push(got);
        }
        let id = self.node(ExprKind::Tuple(ids), pos.line);
        let ty = tys
            .into_iter()
            .collect::<Option<Shared<[Ty]>>>()
            .map(Ty::Tuple);
        (ty, id)
    }

    /// A `map` literal `map { key: value, ... }`. The type of an empty `map {}` is decided from the expected type (`hint`).
    pub(in crate::compile) fn map_literal(
        &mut self,
        entries: &[(Expr, Expr)],
        pos: Pos,
        hint: Option<&Ty>,
    ) -> Typed {
        let (mut kt, mut vt): (Option<Ty>, Option<Ty>) = match hint {
            Some(Ty::Map(k, v)) => (Some((**k).clone()), Some((**v).clone())),
            _ => (None, None),
        };
        if let Some(h) = hint
            && !matches!(h, Ty::Map(..))
        {
            self.type_mismatch(pos, &h.name(), "map<_, _>");
            for (k, v) in entries {
                self.expr_ir(k, None);
                self.expr_ir(v, None);
            }
            return self.failed();
        }
        let mut failed = false;
        let parts: Vec<&Expr> = entries.iter().flat_map(|(k, v)| [k, v]).collect();
        let mut ids: Vec<Option<ExprId>> = vec![None; parts.len()];
        for i in self.typing_order(parts.iter().copied()) {
            let (e, is_key) = (parts[i], i % 2 == 0);
            let ty = if is_key { &mut kt } else { &mut vt };
            let (got, id) = self.expr_ir(e, ty.as_ref());
            ids[i] = Some(id);
            match (&ty, got) {
                (Some(want), Some(g)) if *want != g => {
                    self.type_mismatch(e.pos(), &want.name(), &g.name());
                }
                (None, Some(g)) => {
                    // The key type is decided by the first one (check that it can be a key)
                    if is_key && self.check_map_key(&g, e.pos()).is_none() {
                        failed = true;
                    }
                    *ty = Some(g);
                }
                (None, None) => failed = true,
                _ => {}
            }
        }
        let ids: Vec<ExprId> = ids
            .into_iter()
            .map(|i| i.expect("どのキーと値も読んだ"))
            .collect();
        let ids = ids.chunks(2).map(|kv| (kv[0], kv[1])).collect();
        if entries.is_empty() && (kt.is_none() || vt.is_none()) {
            self.error(pos, DiagCode::CannotInferType, vec![]);
            return self.failed();
        }
        let id = self.node(ExprKind::Map(ids), pos.line);
        if failed {
            return (None, id);
        }
        match (kt, vt) {
            (Some(k), Some(v)) => (Some(Ty::map(k, v)), id),
            _ => (None, id),
        }
    }

    /// A numeric literal (`3`, `1.5`, `-2`) read as a `fixed`: its value, or `None` out of range (a diagnostic was
    /// emitted). `None` overall if the expression is not such a literal.
    pub(in crate::compile) fn fixed_literal(
        &mut self,
        e: &Expr,
    ) -> Option<(Option<crate::value::Fixed>, Pos)> {
        // The magnitude's internal integer (`None` if too large), and whether it is negated
        let float =
            |b: &Option<(u64, bool)>| (b.map(|(b, _)| i128::from(b)), b.is_none_or(|(_, x)| x));
        let ((bits, exact), neg, p): ((Option<i128>, bool), bool, Pos) = match e {
            Expr::Int(n, p, _) => ((Some(i128::from(*n) << 16), true), false, *p),
            Expr::Float(_, b, p, _) | Expr::Fixed(b, p, _) => (float(b), false, *p),
            Expr::Unary(UnOp::Neg, inner, p) => match &**inner {
                Expr::Int(n, _, _) => ((Some(i128::from(*n) << 16), true), true, *p),
                Expr::Float(_, b, ..) | Expr::Fixed(b, ..) => (float(b), true, *p),
                _ => return None,
            },
            _ => return None,
        };
        let v = bits
            .map(|b| if neg { -b } else { b })
            .and_then(|b| i64::try_from(b).ok())
            .map(crate::value::Fixed::from_bits);
        if v.is_none() {
            let written = crate::syntax::canon::expr(e);
            self.error(
                p,
                DiagCode::FixedLiteralOutOfRange,
                vec![("value", s(&written))],
            );
        }
        if let Some(v) = v {
            let m = self.cur_mod;
            self.fixed_literals.push((m, p, v, exact));
        }
        Some((v, p))
    }

    /// An integer literal where a `float` is expected, as a `float` constant (`negate` for `-n`). A literal that a `float`
    /// cannot hold exactly is `int_literal_not_exact`.
    pub(super) fn int_as_float(&mut self, n: i64, negate: bool, p: Pos) -> Typed {
        const EXACT: u64 = 1 << 53;
        if n.unsigned_abs() > EXACT {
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
            return self.failed();
        }
        let x = if negate { -(n as f64) } else { n as f64 };
        // `-0` is `0.0` (a `float` does not hold `-0.0`)
        let x = if x == 0.0 { 0.0 } else { x };
        (
            Some(Ty::Float),
            self.node(ExprKind::Const(Value::Float(x)), p.line),
        )
    }
}
