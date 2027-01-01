//! Compilation: values of `enum` variants with named fields (`Msg::Move { x: 1, y: 2 }`).

use super::*;
use crate::syntax::ast::{FieldInit, TypeRef};

/// What [`Compiler::variant_lit_plan`] found: the variant index, (written field, declared field) pairs, and the defaults
/// that fill the fields not written (declared field, value).
pub(in crate::compile) type VariantLitPlan = (usize, Vec<(usize, usize)>, Vec<(usize, Value)>);

impl Compiler<'_> {
    /// The `enum` (an index into `types`) whose variant a `Name { … }` is: `Type::Variant { … }` (the head is an `enum`),
    /// or `Variant { … }` where the expected type is an `enum` that has it, or a `use` brought it in, and the name is not a
    /// type. No diagnostics.
    pub(in crate::compile) fn variant_lit_target(
        &self,
        tr: &TypeRef,
        hint: Option<&Ty>,
    ) -> Option<u32> {
        let is_enum = |i: u32| matches!(self.types[i as usize].kind, TypeKind::Enum { .. });
        match &tr.module {
            Some((m, mp)) => {
                let head = match m.rsplit_once(crate::base::ident::PATH_SEP) {
                    Some((a, t)) => Expr::Qualified(a.to_string(), t.to_string(), *mp),
                    None => Expr::Name(m.clone(), *mp),
                };
                self.type_index_of(&head).filter(|&i| is_enum(i))
            }
            None => {
                if self
                    .type_index_of(&Expr::Name(tr.name.clone(), tr.pos))
                    .is_some()
                {
                    return None;
                }
                // The type of the position first, then the variant that a `use` brought in
                let hinted = match hint {
                    Some(Ty::Enum(n, _)) => {
                        crate::value::type_index(&self.types, &n[..]).map(|i| i as u32)
                    }
                    _ => None,
                };
                let used = self.md().globs.variants.get(&tr.name).copied();
                hinted.into_iter().chain(used).find(|&i| {
                    let own = self.own_variant_name(tr, i);
                    matches!(&self.types[i as usize].kind,
                        TypeKind::Enum { variants } if variants.iter().any(|v| *v.name == *own))
                })
            }
        }
    }

    /// The variant's own name for a variant literal of the `enum` `ty`: a name alone that `use Type::Variant as name` gave
    /// stands for that variant. Marks the `use` that brought the name in as used.
    fn own_variant_name<'t>(&self, tr: &'t TypeRef, ty: u32) -> Cow<'t, str> {
        let globs = &self.md().globs;
        if tr.module.is_none() && globs.variants.get(&tr.name) == Some(&ty) {
            if globs.named.contains(&tr.name) {
                self.mark_import(&tr.name);
            }
            if let Some(own) = globs.renamed.get(&tr.name) {
                return Cow::Owned(own.clone());
            }
        }
        Cow::Borrowed(&tr.name)
    }

    /// Reports a variant written in the form of the other kind: one with named fields written with `( )` or alone
    /// (`named`), or one without them written with `{ }`.
    pub(in crate::compile) fn variant_kind_error(&mut self, written: &str, named: bool, pos: Pos) {
        let expected = if named {
            "variant_fields"
        } else {
            "variant_args"
        };
        self.error(
            pos,
            DiagCode::BraceKindMismatch,
            vec![
                ("name", DiagArg::Str(written.to_string())),
                ("expected", DiagArg::Str(expected.into())),
            ],
        );
    }

    /// Checks `Variant { … }` of the `enum` `ty` as [`Compiler::struct_lit_plan`] does for structs. `..base` cannot be
    /// written (only a bare `..`, which fills the declared defaults).
    #[inline(never)]
    pub(in crate::compile) fn variant_lit_plan(
        &mut self,
        ty: u32,
        tr: &TypeRef,
        fields: &[FieldInit],
        base: Option<&Expr>,
        pos: Pos,
    ) -> Option<VariantLitPlan> {
        let vr = VariantRef {
            ty,
            variant: self.own_variant_name(tr, ty),
            args: &[],
            called: false,
            pos: tr.pos,
        };
        let (_, vi) = self.variant_lookup(&vr)?;
        let decl = self.types[ty as usize].clone();
        let TypeKind::Enum { variants } = &decl.kind else {
            return None;
        };
        let v = &variants[vi];
        let owner = format!("{}::{}", crate::value::short_type_name(&decl.name), v.name);
        let Some(names) = &v.fields else {
            self.variant_kind_error(&owner, false, tr.pos);
            return None;
        };
        if let Some(b) = base.filter(|b| !matches!(b, Expr::Default(..))) {
            self.error(
                b.pos(),
                DiagCode::InvalidOperation,
                vec![("op", s("..")), ("type", s(&owner))],
            );
            return None;
        }
        let fill = base.is_some();
        let mut ok = true;
        let mut plan = Vec::new();
        let mut given = vec![false; names.len()];
        for (src, f) in fields.iter().enumerate() {
            match names.iter().position(|n| **n == *f.name) {
                None => {
                    let found = suggest(&f.name, names.iter().map(|n| &**n));
                    let mut args = vec![("name", s(&f.name)), ("type", s(&owner))];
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
            if *g {
                continue;
            }
            if fill {
                match self.variant_field_default(&decl.name, &v.name, &names[di]) {
                    Some(Some(val)) => {
                        filled.push((di, val));
                        continue;
                    }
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
                vec![("name", s(&names[di])), ("type", s(&owner))],
            );
            ok = false;
        }
        ok.then_some((vi, plan, filled))
    }

    /// An expression `Variant { … }`. The fields are evaluated in the order written.
    pub(in crate::compile) fn variant_literal(
        &mut self,
        ty: u32,
        tr: &TypeRef,
        fields: &[FieldInit],
        base: Option<&Expr>,
        pos: Pos,
        hint: Option<&Ty>,
    ) -> Typed {
        let Some((vi, plan, filled)) = self.variant_lit_plan(ty, tr, fields, base, pos) else {
            for f in fields {
                self.expr_ir(&f.value, None);
            }
            return self.failed();
        };
        let decl = self.types[ty as usize].clone();
        let TypeKind::Enum { variants } = crate::compile::decl::generic::fresh_kind(&decl) else {
            return self.failed();
        };
        let want = &variants[vi].args;
        let line = pos.line;
        let mut s = Self::type_args_from_hint(&decl, hint);
        self.explicit_literal_args(&decl, &mut s);
        // Written out of the declared order, values that may have effects go to temporaries first
        let reorder = plan.windows(2).any(|w| w[0].1 > w[1].1)
            && plan.iter().any(|&(src, _)| !plain(&fields[src].value));
        let mut slots: Vec<Option<ExprId>> = vec![None; want.len()];
        let mut stmts = Vec::new();
        let mut typed: Vec<Option<Typed>> = vec![None; plan.len()];
        for i in self.typing_order(plan.iter().map(|&(src, _)| &fields[src].value)) {
            let (src, di) = plan[i];
            let _ = Self::project_bindings(&decl, &mut s);
            typed[i] = Some(self.type_arg_typed(&fields[src].value, &want[di], &mut s));
        }
        for (&(_, di), typed) in plan.iter().zip(typed) {
            let (got, id) = typed.expect("どのフィールドも読んだ");
            if reorder {
                let t = got.unwrap_or(Ty::Unit);
                let slot = self.hidden_local("field", t);
                self.push_stmt(
                    &mut stmts,
                    StmtKind::Store {
                        place: PlaceRef::Local(slot),
                        value: id,
                    },
                    line,
                );
                slots[di] = Some(self.node(ExprKind::Var(PlaceRef::Local(slot)), line));
            } else {
                slots[di] = Some(id);
            }
        }
        for (di, v) in filled {
            slots[di] = Some(self.node(ExprKind::Const(v), line));
        }
        let args: Vec<ExprId> = slots.into_iter().flatten().collect();
        let kind = if args.is_empty() {
            ExprKind::Const(Value::Enum(Shared::new(
                EnumValue::new_typed(
                    self.names.name(&decl.name),
                    self.names.name(&variants[vi].name),
                    Vec::new(),
                )
                .with_names(Some(Shared::from([]))),
            )))
        } else {
            ExprKind::Enum {
                ty,
                variant: vi as u32,
                args,
            }
        };
        let mut id = self.node(kind, line);
        if reorder {
            id = self.node(ExprKind::Block { stmts, value: id }, line);
        }
        (self.made_type(&decl, &s, pos), id)
    }

    /// `Variant { … }` in a constant expression.
    pub(in crate::compile) fn const_variant_lit(
        &mut self,
        ty: u32,
        tr: &TypeRef,
        fields: &[FieldInit],
        base: Option<&Expr>,
        pos: Pos,
        hint: Option<&Ty>,
    ) -> Option<Value> {
        let (vi, plan, filled) = self.variant_lit_plan(ty, tr, fields, base, pos)?;
        let decl = self.types[ty as usize].clone();
        let TypeKind::Enum { variants } = &self.const_kind(&decl, hint, pos)? else {
            return None;
        };
        let v = &variants[vi];
        let mut values: Vec<Option<Value>> = vec![None; v.args.len()];
        for (src, di) in plan {
            let want = &v.args[di];
            let val = self.const_part(&fields[src].value, Some(want))?;
            if !val.matches_in(want, &self.types) {
                self.type_mismatch(fields[src].value.pos(), &want.name(), &val.ty().name());
                return None;
            }
            values[di] = Some(val);
        }
        for (di, val) in filled {
            values[di] = Some(val);
        }
        let names = v
            .fields
            .as_ref()
            .map(|fs| fs.iter().map(|f| self.names.name(f)).collect());
        Some(Value::Enum(Shared::new(
            EnumValue::new_typed(
                self.names.name(&decl.name),
                self.names.name(&v.name),
                values
                    .into_iter()
                    .map(|x| x.unwrap_or(Value::Unit))
                    .collect(),
            )
            .with_names(names),
        )))
    }
}

/// A value whose evaluation has no effects and does not depend on the order (a variable or a literal).
fn plain(e: &Expr) -> bool {
    matches!(
        e,
        Expr::Name(..)
            | Expr::Int(..)
            | Expr::Float(..)
            | Expr::Fixed(..)
            | Expr::Bool(..)
            | Expr::Char(..)
    )
}
