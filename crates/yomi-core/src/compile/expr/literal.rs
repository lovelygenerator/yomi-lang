//! Compilation: literals of structs, lists, tuples, maps and numbers.

use super::*;

impl Compiler<'_> {
    /// Checks a struct literal: the type and field names (unknown, duplicate, missing). If there are no problems, returns the
    /// type index and, for each field in the order written, its position in the declaration.
    pub(in crate::compile) fn struct_lit_plan(
        &mut self,
        tr: &TypeRef,
        fields: &[FieldInit],
        has_base: bool,
        pos: Pos,
    ) -> Option<(u32, Vec<(usize, usize)>)> {
        let written = tr.written();
        let idx = self.find_type_named(&written, tr.pos)?;
        let decl = self.types[idx as usize].clone();
        let TypeKind::Struct { fields: decls } = &decl.kind else {
            self.name_error(tr.pos, DiagCode::UnknownType, &written);
            return None;
        };
        let mut ok = true;
        let mut plan: Vec<(usize, usize)> = Vec::new();
        let mut given = vec![false; decls.len()];
        for (src, f) in fields.iter().enumerate() {
            match decls.iter().position(|(n, _)| *n == f.name) {
                None => {
                    let found = suggest(&f.name, decls.iter().map(|(n, _)| n.as_str()));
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
        for (di, g) in given.iter().enumerate() {
            if !g && !has_base {
                self.error(
                    pos,
                    DiagCode::MissingField,
                    vec![("name", s(&decls[di].0)), ("type", s(&decl.name))],
                );
                ok = false;
            }
        }
        ok.then_some((idx, plan))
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
        let Some((idx, plan)) = self.struct_lit_plan(tr, fields, base.is_some(), pos) else {
            for f in fields {
                self.expr_ir(&f.value, None);
            }
            if let Some(b) = base {
                self.expr_ir(b, None);
            }
            return self.failed();
        };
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
                    Some(t @ Ty::Struct(n, _)) if *n == decl.name => Some((Some(t.clone()), id)),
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
        let mut order = Vec::new();
        let mut values = Vec::new();
        for (src, di) in plan {
            let id = self.type_arg_value(&fields[src].value, &decls[di].1, &mut s);
            order.push(di as u32);
            values.push(id);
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
        let mut ids = Vec::new();
        for it in items {
            let (got, id) = self.expr_ir(it, elem.as_ref());
            ids.push(id);
            match (&elem, got) {
                (Some(want), Some(g)) if *want != g => {
                    self.type_mismatch(it.pos(), &want.name(), &g.name());
                }
                (None, Some(g)) => elem = Some(g),
                (None, None) => failed = true,
                _ => {}
            }
        }
        if items.is_empty() && elem.is_none() {
            self.error(pos, DiagCode::CannotInferType, vec![]);
            return self.failed();
        }
        let id = self.node(ExprKind::List(ids), pos.line);
        if failed {
            (None, id)
        } else {
            (elem.map(|t| Ty::List(Box::new(t))), id)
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
        if !(crate::value::MIN_TUPLE..=crate::value::MAX_TUPLE).contains(&items.len()) {
            self.error(
                pos,
                DiagCode::InvalidTuple,
                vec![("len", DiagArg::Int(items.len() as i64))],
            );
            self.discard_exprs(items);
            return self.failed();
        }
        let hints: Option<&Vec<Ty>> = match hint {
            Some(Ty::Tuple(ts)) if ts.len() == items.len() => Some(ts),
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
        let ty = tys.into_iter().collect::<Option<Vec<Ty>>>().map(Ty::Tuple);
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
        let mut ids = Vec::new();
        for (k, v) in entries {
            let (got_k, kid) = self.expr_ir(k, kt.as_ref());
            match (&kt, got_k) {
                (Some(want), Some(g)) if *want != g => {
                    self.type_mismatch(k.pos(), &want.name(), &g.name());
                }
                (None, Some(g)) => {
                    // The key type is decided by the first one (check that it can be a key)
                    if self.check_map_key(&g, k.pos()).is_none() {
                        failed = true;
                    }
                    kt = Some(g);
                }
                (None, None) => failed = true,
                _ => {}
            }
            let (got_v, vid) = self.expr_ir(v, vt.as_ref());
            ids.push((kid, vid));
            match (&vt, got_v) {
                (Some(want), Some(g)) if *want != g => {
                    self.type_mismatch(v.pos(), &want.name(), &g.name());
                }
                (None, Some(g)) => vt = Some(g),
                (None, None) => failed = true,
                _ => {}
            }
        }
        if entries.is_empty() && (kt.is_none() || vt.is_none()) {
            self.error(pos, DiagCode::CannotInferType, vec![]);
            return self.failed();
        }
        let id = self.node(ExprKind::Map(ids), pos.line);
        if failed {
            return (None, id);
        }
        match (kt, vt) {
            (Some(k), Some(v)) => (Some(Ty::Map(Box::new(k), Box::new(v))), id),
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
            Expr::Float(_, b, p) => (float(b), false, *p),
            Expr::Unary(UnOp::Neg, inner, p) => match &**inner {
                Expr::Int(n, _, _) => ((Some(i128::from(*n) << 16), true), true, *p),
                Expr::Float(_, b, _) => (float(b), true, *p),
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
