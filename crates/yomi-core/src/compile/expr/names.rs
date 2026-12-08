//! Compilation: names in expressions (variables, enum variants written with or without their type, and misused separators).

use super::*;

impl Compiler<'_> {
    /// A variant written by its name alone (`Left`, `Gold(10)`) where the expected type is an `enum` that has it, when the
    /// name means nothing else here (names declared or visible take priority).
    /// [`Compiler::unknown_name`], with the variants of the expected `enum` as close names when one is near.
    pub(super) fn unknown_name_hinted(&mut self, name: &str, pos: Pos, hint: Option<&Ty>) {
        if let Some(Ty::Enum(type_name, _)) = hint
            && let Some(decl) = self.types.iter().find(|t| t.name == *type_name)
            && let TypeKind::Enum { variants } = &decl.kind
        {
            let found = suggest(name, variants.iter().map(|v| v.name.as_str()));
            if !found.is_empty() {
                self.error(pos, DiagCode::UnknownName, name_args(name, found));
                return;
            }
        }
        self.unknown_name(name, pos);
    }

    /// Whether the expression is a name (or a call of a name) that means nothing here.
    pub(super) fn unresolved_name(&self, e: &Expr) -> bool {
        let (Expr::Name(name, _) | Expr::Call(name, _, _)) = e else {
            return false;
        };
        !(self.var_exists(name)
            || self.declared_here(name)
            || Builtin::from_name(name).is_some()
            || self.registry.command_id(name).is_some())
    }

    /// Records a bare name written where the type is an `enum`, even one that is not (yet) a variant.
    pub(in crate::compile) fn note_variant_hint(&mut self, e: &Expr, hint: Option<&Ty>) {
        if let Some(t @ Ty::Enum(..)) = hint
            && let Expr::Name(_, p) | Expr::Call(_, _, p) = e
            && self.unresolved_name(e)
        {
            let m = self.cur_mod;
            self.variant_hints.push((m, *p, t.name()));
        }
    }

    pub(in crate::compile) fn hinted_variant<'e>(
        &self,
        e: &'e Expr,
        hint: Option<&Ty>,
    ) -> Option<VariantRef<'e>> {
        let Some(Ty::Enum(type_name, _)) = hint else {
            return None;
        };
        let (name, args, pos) = match e {
            Expr::Name(n, p) => (n, &[][..], *p),
            Expr::Call(n, a, p) => (n, a.as_slice(), *p),
            _ => return None,
        };
        if !self.unresolved_name(e) {
            return None;
        }
        let ty = self.types.iter().position(|t| t.name == *type_name)?;
        let TypeKind::Enum { variants } = &self.types[ty].kind else {
            return None;
        };
        variants
            .iter()
            .any(|v| v.name == *name)
            .then_some(VariantRef {
                ty: ty as u32,
                variant: name,
                args,
                pos,
            })
    }

    pub(in crate::compile) fn var_exists(&self, name: &str) -> bool {
        if let Some(c) = &self.cur
            && c.scopes.iter().any(|sc| sc.contains_key(name))
        {
            return true;
        }
        self.md().global_map.contains_key(name) || self.repl_lookup(name).is_some()
    }

    /// If the expression is written as an `enum` variant (`TypeName.Variant`, `TypeName.Variant(expr, ...)`; the type name
    /// can also be `module.TypeName`), its contents. No diagnostics.
    pub(in crate::compile) fn as_variant_ref<'e>(&self, e: &'e Expr) -> Option<VariantRef<'e>> {
        match e {
            Expr::Qualified(a, b, p) if !self.var_exists(a) => {
                let ty = *self.md().type_map.get(a)?;
                Some(VariantRef {
                    ty,
                    variant: b,
                    args: &[],
                    pos: *p,
                })
            }
            Expr::QueryCall(a, v, args, p, ..) if !self.var_exists(a) => {
                let ty = *self.md().type_map.get(a)?;
                Some(VariantRef {
                    ty,
                    variant: v,
                    args,
                    pos: *p,
                })
            }
            Expr::Field(base, v, p, Sep::Path) => Some(VariantRef {
                ty: self.type_index_of(base)?,
                variant: v,
                args: &[],
                pos: *p,
            }),
            Expr::Method(base, v, args, p, Sep::Path) => Some(VariantRef {
                ty: self.type_index_of(base)?,
                variant: v,
                args,
                pos: *p,
            }),
            _ => None,
        }
    }

    /// Reports a member reached with the wrong separator: `.` after a module, package, type or trait (the old form of
    /// `::`), or `::` after a value. Returns whether it reported.
    pub(in crate::compile) fn misused_sep(
        &mut self,
        base: &Expr,
        name: &str,
        sep: Sep,
        pos: Pos,
    ) -> bool {
        match (sep, base) {
            (Sep::Dot, Expr::Name(head, hp)) if self.is_path_head(head) => {
                self.legacy_dot(head, name, *hp);
                true
            }
            (Sep::Dot, Expr::Qualified(m, t, _))
                if !self.var_exists(m)
                    && (self.type_index_of(base).is_some() || self.is_trait_path(m, t)) =>
            {
                self.legacy_dot(&format!("{m}::{t}"), name, base.pos());
                true
            }
            (Sep::Path, _) if self.type_index_of(base).is_none() && !self.is_trait_head(base) => {
                self.error(
                    pos,
                    DiagCode::UnknownVariant,
                    vec![("name", s(name)), ("type", s(&canon_head(base)))],
                );
                true
            }
            _ => false,
        }
    }

    /// Whether `m::t` names a trait of the module `m`.
    pub(super) fn is_trait_path(&self, m: &str, t: &str) -> bool {
        self.peek_module(m)
            .is_some_and(|midx| self.modules[midx].trait_map.contains_key(t))
    }

    /// Whether the head of a `::` member is a trait (`Trait::method` or `module::Trait::method`).
    pub(super) fn is_trait_head(&self, base: &Expr) -> bool {
        match base {
            Expr::Name(t, _) => !self.var_exists(t) && self.md().trait_map.contains_key(t),
            Expr::Qualified(m, t, _) => !self.var_exists(m) && self.is_trait_path(m, t),
            _ => false,
        }
    }

    /// Turns a reference to a variant into `(type index, variant index)`. If it is not an `enum` or the variant does not exist,
    /// emits a diagnostic and returns `None`.
    pub(in crate::compile) fn variant_lookup(
        &mut self,
        vr: &VariantRef<'_>,
    ) -> Option<(u32, usize)> {
        if self.private_type_use(vr.ty, vr.pos) {
            return None;
        }
        let decl = self.types[vr.ty as usize].clone();
        let TypeKind::Enum { variants } = &decl.kind else {
            self.error(
                vr.pos,
                DiagCode::UnknownVariant,
                vec![("name", s(vr.variant)), ("type", s(&decl.name))],
            );
            return None;
        };
        match variants.iter().position(|v| v.name == vr.variant) {
            Some(i) => Some((vr.ty, i)),
            None => {
                let found = suggest(vr.variant, variants.iter().map(|v| v.name.as_str()));
                let mut args = vec![("name", s(vr.variant)), ("type", s(&decl.name))];
                if !found.is_empty() {
                    args.push(("suggestions", DiagArg::List(found)));
                }
                self.error(vr.pos, DiagCode::UnknownVariant, args);
                None
            }
        }
    }

    /// An expression of an `enum` value (`TypeName.Variant(expr, ...)`). The type arguments are decided from the expected
    /// type `hint` and the arguments.
    pub(in crate::compile) fn variant_expr(
        &mut self,
        vr: &VariantRef<'_>,
        hint: Option<&Ty>,
    ) -> Typed {
        let looked = self.variant_lookup(vr);
        let Some((ty_idx, vi)) = looked else {
            self.discard_exprs(vr.args);
            return self.failed();
        };
        let decl = self.types[ty_idx as usize].clone();
        let TypeKind::Enum { variants } = crate::compile::decl::generic::fresh_kind(&decl) else {
            return self.failed();
        };
        let want = &variants[vi].args;
        let written = format!("{}::{}", decl.name, vr.variant);
        if want.len() != vr.args.len() {
            self.discard_exprs(vr.args);
            self.arg_count_error(&written, want.len(), vr.args.len(), vr.pos);
            return self.failed();
        }
        let mut s = Self::type_args_from_hint(&decl, hint);
        let mut args = Vec::new();
        for (a, w) in vr.args.iter().zip(want) {
            args.push(self.type_arg_value(a, w, &mut s));
        }
        let kind = if want.is_empty() {
            ExprKind::Const(Value::Enum(Arc::new(EnumValue::new_typed(
                self.names.name(&decl.name),
                self.names.name(vr.variant),
                Vec::new(),
            ))))
        } else {
            ExprKind::Enum {
                ty: ty_idx,
                variant: vi as u32,
                args,
            }
        };
        let id = self.node(kind, vr.pos.line);
        (self.made_type(&decl, &s, vr.pos), id)
    }
}
