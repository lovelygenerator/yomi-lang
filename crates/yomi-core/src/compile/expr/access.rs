//! Compilation: indexing, fields and tuple elements.

use super::*;

impl Compiler<'_> {
    /// An index `expr[expr]`. `int` for a `list`, the key type for a `map`.
    pub(in crate::compile) fn index_expr(&mut self, base: &Expr, idx: &Expr, pos: Pos) -> Typed {
        if let Expr::OpenRange(start, end, inclusive, p) = idx {
            return self.open_slice(
                base,
                (start.as_deref(), end.as_deref(), *inclusive),
                *p,
                pos,
            );
        }
        let (bt, b) = self.expr_ir(base, None);
        let key_ty = match &bt {
            Some(Ty::Map(k, _)) => (**k).clone(),
            _ => Ty::Int,
        };
        let (it, i) = self.expr_ir(idx, Some(&key_ty));
        if let (Some(t @ (Ty::List(_) | Ty::Str)), Some(Ty::Struct(n, _))) = (&bt, &it)
            && &n[..] == crate::compile::decl::traits::RANGE
        {
            // `xs[a..b]` of a `list`, and `s[a..b]` of a `str` (in bytes)
            let node = ExprKind::Method {
                method: Method::List(ListOp::Slice),
                base: b,
                args: vec![i],
            };
            return (Some(t.clone()), self.node(node, pos.line));
        }
        self.expect_ty(idx, it, key_ty);
        let Some(bt) = bt else {
            return self.failed();
        };
        let node = ExprKind::Index { base: b, index: i };
        match bt {
            Ty::List(t) => (Some(Shared::unwrap_or_clone(t)), self.node(node, pos.line)),
            Ty::Map(_, v) => (Some(Shared::unwrap_or_clone(v)), self.node(node, pos.line)),
            other => {
                self.error(
                    pos,
                    DiagCode::InvalidOperation,
                    vec![("op", s("[]")), ("type", s(&other.name()))],
                );
                self.failed()
            }
        }
    }

    /// `xs[a..]`, `xs[..b]`, `xs[..=b]`, `xs[..]`: a part of a `list` (or of a `str`, in bytes) with an end not written
    /// (the start is 0, the end the length).
    #[inline(never)]
    fn open_slice(
        &mut self,
        base: &Expr,
        (start, end, inclusive): (Option<&Expr>, Option<&Expr>, bool),
        at: Pos,
        pos: Pos,
    ) -> Typed {
        let zero = || Box::new(Expr::Int(0, at, crate::syntax::ast::IntText(None)));
        if let Some(end) = end {
            let start = start.map_or_else(zero, |s| Box::new(s.clone()));
            let range = Expr::Range(start, Box::new(end.clone()), inclusive, at);
            return self.index_expr(base, &range, pos);
        }
        let (bt, b) = self.expr_ir(base, None);
        let (st, s) = match start {
            Some(e) => self.expr_ir(e, Some(&Ty::Int)),
            None => self.expr_ir(&zero(), Some(&Ty::Int)),
        };
        if let Some(e) = start {
            self.expect_ty(e, st, Ty::Int);
        }
        match bt {
            Some(t @ (Ty::List(_) | Ty::Str)) => {
                let node = ExprKind::Method {
                    method: Method::List(ListOp::SliceFrom),
                    base: b,
                    args: vec![s],
                };
                (Some(t), self.node(node, pos.line))
            }
            None => self.failed(),
            Some(_) => {
                self.error(at, DiagCode::OpenRangeNotAllowed, vec![]);
                self.failed()
            }
        }
    }

    /// A struct field `expr.name`.
    /// Counts a `.N` written directly on the variable `name` and warns at the third one in the same body.
    pub(in crate::compile) fn note_tuple_index(&mut self, name: &str, pos: Pos) {
        let Some((local, slot, ty)) = self.lookup(name) else {
            return;
        };
        // The fields of a tuple struct
        if matches!(ty, Some(Ty::Struct(..))) {
            return;
        }
        let Some(c) = self.cur.as_mut() else {
            return;
        };
        let n = c.tuple_uses.entry((local, slot)).or_insert(0);
        *n += 1;
        if *n == 3 {
            self.warn(pos, DiagCode::RepeatedTupleIndex, vec![("name", s(name))]);
        }
    }

    /// The element `.name` of a tuple with the element types `ts`. If it is not an element number in range, emits a
    /// diagnostic and returns `None`.
    pub(in crate::compile) fn tuple_elem(
        &mut self,
        ts: &[Ty],
        name: &str,
        pos: Pos,
    ) -> Option<usize> {
        let ty = Ty::Tuple(ts.into());
        let Some(i) = name.parse::<usize>().ok().filter(|_| is_tuple_index(name)) else {
            self.error(
                pos,
                DiagCode::InvalidOperation,
                vec![("op", s(".")), ("type", s(&ty.name()))],
            );
            return None;
        };
        if i >= ts.len() {
            self.error(
                pos,
                DiagCode::TupleIndexOutOfRange,
                vec![
                    ("index", DiagArg::Int(i as i64)),
                    ("len", DiagArg::Int(ts.len() as i64)),
                ],
            );
            return None;
        }
        Some(i)
    }

    pub(in crate::compile) fn field_expr(&mut self, base: &Expr, name: &str, pos: Pos) -> Typed {
        if let Expr::Name(v, _) = base
            && is_tuple_index(name)
        {
            self.note_tuple_index(v, pos);
        }
        let base = self.expr_ir(base, None);
        self.field_of(base, name, pos)
    }

    /// The field `name` of a compiled value. Apart from `field_expr`, which is on the stack once per field of a chain.
    #[inline(never)]
    fn field_of(&mut self, (bt, b): Typed, name: &str, pos: Pos) -> Typed {
        let Some(bt) = bt else {
            return self.failed();
        };
        match &bt {
            Ty::Tuple(ts) => {
                let Some(i) = self.tuple_elem(ts, name, pos) else {
                    return self.failed();
                };
                let id = self.node(
                    ExprKind::Field {
                        base: b,
                        field: i as u32,
                    },
                    pos.line,
                );
                (Some(ts[i].clone()), id)
            }
            Ty::Struct(n, _) => {
                if let Some(idx) = crate::value::type_index(&self.types, &n[..])
                    && self.private_type_use(idx as u32, pos)
                {
                    return self.failed();
                }
                let Some(TypeKind::Struct { fields }) = self.kind_of(&bt) else {
                    return self.failed();
                };
                match fields.iter().position(|(f, _)| **f == *name) {
                    Some(i) => {
                        // Reported, but the field's type is kept so what follows gets no follow-on errors
                        if self.hidden_field(n, name) {
                            self.private_field_error(pos, n, name);
                        }
                        let field = i as u32;
                        let id = self.node(ExprKind::Field { base: b, field }, pos.line);
                        (Some(fields[i].1.clone()), id)
                    }
                    None if name == "await" => self.awaited_value(Some(&bt), pos),
                    None => {
                        let found = suggest(name, fields.iter().map(|(f, _)| f.as_ref()));
                        let mut args = vec![("name", s(name)), ("type", s(n))];
                        if !found.is_empty() {
                            args.push(("suggestions", DiagArg::List(found)));
                        }
                        self.error(pos, DiagCode::UnknownField, args);
                        self.failed()
                    }
                }
            }
            Ty::Identity => match name {
                "id" | "name" => {
                    let kind = ExprKind::IdField {
                        base: b,
                        name: name == "name",
                    };
                    (Some(Ty::Str), self.node(kind, pos.line))
                }
                _ => {
                    let found = suggest(name, ["id", "name"]);
                    let mut args = vec![("name", s(name)), ("type", s("Identity"))];
                    if !found.is_empty() {
                        args.push(("suggestions", DiagArg::List(found)));
                    }
                    self.error(pos, DiagCode::UnknownField, args);
                    self.failed()
                }
            },
            other if name == "await" => self.awaited_value(Some(other), pos),
            other => {
                self.error(
                    pos,
                    DiagCode::InvalidOperation,
                    vec![("op", s(".")), ("type", s(&other.name()))],
                );
                self.failed()
            }
        }
    }
}
