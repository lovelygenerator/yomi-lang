//! Compilation: indexing, fields and tuple elements.

use super::*;

impl Compiler<'_> {
    /// An index `expr[expr]`. `int` for a `list`, the key type for a `map`.
    pub(in crate::compile) fn index_expr(&mut self, base: &Expr, idx: &Expr, pos: Pos) -> Typed {
        let (bt, b) = self.expr_ir(base, None);
        let key_ty = match &bt {
            Some(Ty::Map(k, _)) => (**k).clone(),
            _ => Ty::Int,
        };
        let (it, i) = self.expr_ir(idx, Some(&key_ty));
        self.expect_ty(idx, it, key_ty);
        let Some(bt) = bt else {
            return self.failed();
        };
        let node = ExprKind::Index { base: b, index: i };
        match bt {
            Ty::List(t) => (Some(*t), self.node(node, pos.line)),
            Ty::Map(_, v) => (Some(*v), self.node(node, pos.line)),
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

    /// A struct field `expr.name`.
    /// Counts a `.N` written directly on the variable `name` and warns at the third one in the same body.
    pub(in crate::compile) fn note_tuple_index(&mut self, name: &str, pos: Pos) {
        let Some((local, slot, _)) = self.lookup(name) else {
            return;
        };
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
        let ty = Ty::Tuple(ts.to_vec());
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
        let (bt, b) = self.expr_ir(base, None);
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
                if let Some(idx) = self.types.iter().position(|t| t.name == *n)
                    && self.private_type_use(idx as u32, pos)
                {
                    return self.failed();
                }
                let Some(TypeKind::Struct { fields }) = self.kind_of(&bt) else {
                    return self.failed();
                };
                match fields.iter().position(|(f, _)| f == name) {
                    Some(i) => {
                        let field = i as u32;
                        let id = self.node(ExprKind::Field { base: b, field }, pos.line);
                        (Some(fields[i].1.clone()), id)
                    }
                    None => {
                        let found = suggest(name, fields.iter().map(|(f, _)| f.as_str()));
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
