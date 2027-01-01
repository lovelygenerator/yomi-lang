//! Compilation: names in expressions (variables, enum variants written with or without their type, and misused separators).

use super::*;

impl Compiler<'_> {
    /// A variant written by its name alone (`Left`, `Gold(10)`) where the expected type is an `enum` that has it, when the
    /// name means nothing else here (names declared or visible take priority).
    /// [`Compiler::unknown_name`], with the variants of the expected `enum` as close names when one is near.
    pub(super) fn unknown_name_hinted(&mut self, name: &str, pos: Pos, hint: Option<&Ty>) {
        if self.ambiguous_glob(name, pos) {
            return;
        }
        if let Some(Ty::Enum(type_name, _)) = hint
            && let Some(decl) = crate::value::find_type(&self.types, &type_name[..])
            && let TypeKind::Enum { variants } = &decl.kind
        {
            let found = suggest(name, variants.iter().map(|v| v.name.as_ref()));
            if !found.is_empty() {
                self.error(pos, DiagCode::UnknownName, name_args(name, found));
                return;
            }
        }
        self.unknown_name(name, pos);
    }

    /// Whether the expression is a name (or a call of a name) that means nothing here.
    pub(super) fn unresolved_name(&self, e: &Expr) -> bool {
        let (Expr::Name(name, _) | Expr::Call(name, ..)) = e else {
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
            && let Expr::Name(_, p) | Expr::Call(_, _, p, ..) = e
            && self.unresolved_name(e)
        {
            let m = self.cur_mod;
            self.variant_hints.push((m, *p, t.name(), None));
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
        let (name, args, called, pos) = match e {
            Expr::Name(n, p) => (n, &[][..], false, *p),
            Expr::Call(n, a, p, ..) => (n, a.as_slice(), true, *p),
            _ => return None,
        };
        if !self.unresolved_name(e) {
            return None;
        }
        let ty = crate::value::type_index(&self.types, &type_name[..])?;
        let TypeKind::Enum { variants } = &self.types[ty].kind else {
            return None;
        };
        variants
            .iter()
            .any(|v| *v.name == *(*name))
            .then_some(VariantRef {
                ty: ty as u32,
                variant: Cow::Borrowed(name),
                args,
                called,
                pos,
            })
    }

    /// A variant that module `m` brought in with `use` and passes on (`facade::Red` for `pub use Color::Red` in `facade`),
    /// when the current module can use it.
    fn module_variant<'e>(
        &self,
        m: &str,
        name: &'e str,
        args: &'e [Expr],
        called: bool,
        pos: Pos,
    ) -> Option<VariantRef<'e>> {
        let midx = self.peek_module(m)?;
        if midx == self.cur_mod {
            return None;
        }
        let d = &self.modules[midx];
        let ty = *d.globs.variants.get(name)?;
        if self.item_hidden(midx, name) {
            return None;
        }
        let variant = match d.globs.renamed.get(name) {
            Some(v) => Cow::Owned(v.clone()),
            None => Cow::Borrowed(name),
        };
        Some(VariantRef {
            ty,
            variant,
            args,
            called,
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
    #[inline(never)]
    pub(in crate::compile) fn as_variant_ref<'e>(&self, e: &'e Expr) -> Option<VariantRef<'e>> {
        match e {
            Expr::Qualified(a, b, p) if !self.var_exists(a) => {
                let Some(&ty) = self.md().type_map.get(a) else {
                    return self.module_variant(a, b, &[], false, *p);
                };
                if self.inherent_fn(&self.types[ty as usize].name, b).is_some()
                    || self.assoc_fn_of(ty, b)
                {
                    return None;
                }
                Some(VariantRef {
                    ty,
                    variant: Cow::Borrowed(b),
                    args: &[],
                    called: false,
                    pos: *p,
                })
            }
            Expr::QueryCall(a, v, args, p, ..) if !self.var_exists(a) => {
                let Some(&ty) = self.md().type_map.get(a) else {
                    return self.module_variant(a, v, args, true, *p);
                };
                if self.inherent_fn(&self.types[ty as usize].name, v).is_some()
                    || self.calls_assoc_fn(ty, v, args)
                    || self.is_fiber_self(a, v)
                {
                    return None;
                }
                Some(VariantRef {
                    ty,
                    variant: Cow::Borrowed(v),
                    args,
                    called: true,
                    pos: *p,
                })
            }
            Expr::Field(base, v, p, Sep::Path) => Some(VariantRef {
                ty: self
                    .type_index_of(base)
                    .filter(|&t| !self.assoc_fn_of(t, v))?,
                variant: Cow::Borrowed(v),
                args: &[],
                called: false,
                pos: *p,
            }),
            Expr::Method(base, v, args, p, Sep::Path) => Some(VariantRef {
                ty: self
                    .type_index_of(base)
                    .filter(|&t| !self.calls_assoc_fn(t, v, args))?,
                variant: Cow::Borrowed(v),
                args,
                called: true,
                pos: *p,
            }),
            Expr::Name(a, p) => self.glob_variant(a).map(|(ty, variant)| VariantRef {
                ty,
                variant,
                args: &[],
                called: false,
                pos: *p,
            }),
            Expr::Call(a, args, p, _) => self.glob_variant(a).map(|(ty, variant)| VariantRef {
                ty,
                variant,
                args,
                called: true,
                pos: *p,
            }),
            _ => None,
        }
    }

    /// The `enum` and the variant's own name of a variant that an `use Type::*` or `use Type::Variant` brought in as
    /// `name` (unless a variable has the name).
    #[inline(never)]
    fn glob_variant<'e>(&self, name: &'e str) -> Option<(u32, Cow<'e, str>)> {
        let globs = &self.md().globs;
        let ty = *globs.variants.get(name)?;
        if self.var_exists(name) {
            return None;
        }
        if globs.named.contains(name) {
            self.mark_import(name);
        }
        let variant = match globs.renamed.get(name) {
            Some(v) => Cow::Owned(v.clone()),
            None => Cow::Borrowed(name),
        };
        Some((ty, variant))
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
            // A struct with no fields named alone is a value (`Flat.name()`)
            (Sep::Dot, Expr::Name(head, hp))
                if self
                    .fieldless_struct(self.cur_mod, None, head, *hp)
                    .is_some() =>
            {
                false
            }
            (Sep::Dot, Expr::Qualified(m, t, p))
                if !self.var_exists(m)
                    && self
                        .peek_module(m)
                        .and_then(|midx| self.fieldless_struct(midx, None, t, *p))
                        .is_some() =>
            {
                false
            }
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
                if let Some(missing) = self.missing_import_head(base) {
                    self.module_not_imported(base.pos(), &missing);
                    return true;
                }
                self.error(
                    pos,
                    DiagCode::PathAfterValue,
                    vec![("name", s(name)), ("type", s(&canon_head(base)))],
                );
                true
            }
            _ => false,
        }
    }

    /// The module or package that `m` in `m::t::name` names but that is not `use`d (`review::Verdict::Pass` without
    /// `use review`, `std::color::hex` without `use std::color`), so that the `use` is suggested instead of
    /// `path_after_value`.
    fn missing_import_head(&self, base: &Expr) -> Option<String> {
        let Expr::Qualified(m, t, _) = base else {
            return None;
        };
        if self.var_exists(m) {
            return None;
        }
        if self.registry.package_namespace(t) == Some(m.as_str())
            && !self.md().pkg_imports.contains(t.as_str())
        {
            return Some(t.clone());
        }
        let imported = self.md().imports.contains_key(m.as_str())
            || self.md().pkg_imports.contains(m.as_str());
        let known = self.module_last.contains_key(m.as_str()) || self.registry.has_namespace(m);
        (known && !imported).then(|| m.clone())
    }

    /// Whether `m::t` names a trait of the module `m`.
    pub(super) fn is_trait_path(&self, m: &str, t: &str) -> bool {
        self.peek_module(m)
            .or_else(|| self.pkg_source(m))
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
                vec![("name", s(&vr.variant)), ("type", s(&decl.name))],
            );
            return None;
        };
        match variants.iter().position(|v| *v.name == *vr.variant) {
            Some(i) => Some((vr.ty, i)),
            None => {
                let found = suggest(&vr.variant, variants.iter().map(|v| v.name.as_ref()));
                let mut args = vec![("name", s(&vr.variant)), ("type", s(&decl.name))];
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
        if variants[vi].fields.is_some() {
            let written = format!(
                "{}::{}",
                crate::value::short_type_name(&decl.name),
                vr.variant
            );
            self.variant_kind_error(&written, true, vr.pos);
            self.discard_exprs(vr.args);
            return self.failed();
        }
        let want = &variants[vi].args;
        let written = format!("{}::{}", decl.name, vr.variant);
        if want.is_empty() && vr.args.is_empty() && vr.called {
            let written = format!(
                "{}::{}",
                crate::value::short_type_name(&decl.name),
                vr.variant
            );
            self.name_error(vr.pos, DiagCode::NameNotCallable, &written);
            return self.failed();
        }
        if want.len() != vr.args.len() {
            self.discard_exprs(vr.args);
            self.arg_count_error(&written, want.len(), vr.args.len(), vr.pos);
            return self.failed();
        }
        let mut s = Self::type_args_from_hint(&decl, hint);
        self.explicit_literal_args(&decl, &mut s);
        let mut args = vec![None; want.len()];
        for i in self.typing_order(vr.args.iter()) {
            let _ = Self::project_bindings(&decl, &mut s);
            args[i] = Some(self.type_arg_value(&vr.args[i], &want[i], &mut s));
        }
        let args: Vec<ExprId> = args
            .into_iter()
            .map(|a| a.expect("どの引数も読んだ"))
            .collect();
        let kind = if want.is_empty() {
            ExprKind::Const(Value::Enum(Shared::new(EnumValue::new_typed(
                self.names.name(&decl.name),
                self.names.name(&vr.variant),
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

    /// A struct with no fields named alone (`Flat`, `skin::Flat`): its value, as the literal `Flat {}`. `None` when the name
    /// is not such a type of module `midx`.
    /// The number of fields of the tuple struct `name` of module `midx` (`None` if it is not one).
    pub(in crate::compile) fn tuple_struct_arity(&self, midx: usize, name: &str) -> Option<usize> {
        let &ty = self.modules[midx].type_map.get(name)?;
        tuple_arity(&self.types[ty as usize].kind)
    }

    /// `Name(args)` (or `module::Name(args)`) of a tuple struct, as a struct literal with the fields `0`, `1`, ...
    pub(in crate::compile) fn tuple_struct_lit(
        &mut self,
        midx: usize,
        module: Option<&(String, Pos)>,
        name: &str,
        args: &[Expr],
        pos: Pos,
    ) -> Option<Option<Expr>> {
        let n = self.tuple_struct_arity(midx, name)?;
        if args.len() != n {
            self.arg_count_error(name, n, args.len(), pos);
            return Some(None);
        }
        let fields = args
            .iter()
            .enumerate()
            .map(|(i, a)| crate::syntax::ast::FieldInit {
                name: i.to_string(),
                pos: a.pos(),
                value: a.clone(),
                short: false,
            })
            .collect();
        let tr = crate::syntax::ast::TypeRef {
            module: module.cloned(),
            name: name.to_string(),
            pos,
        };
        Some(Some(Expr::StructLit(tr, fields, None, pos)))
    }

    pub(in crate::compile) fn fieldless_struct(
        &self,
        midx: usize,
        module: Option<&(String, Pos)>,
        name: &str,
        pos: Pos,
    ) -> Option<Expr> {
        let &ty = self.modules[midx].type_map.get(name)?;
        let TypeKind::Struct { fields } = &self.types[ty as usize].kind else {
            return None;
        };
        fields.is_empty().then(|| {
            let tr = crate::syntax::ast::TypeRef {
                module: module.cloned(),
                name: name.to_string(),
                pos,
            };
            Expr::StructLit(tr, Vec::new(), None, pos)
        })
    }
}

/// The number of fields of a tuple struct (fields named `0`, `1`, ...), `None` for other types.
pub(in crate::compile) fn tuple_arity(kind: &TypeKind) -> Option<usize> {
    let TypeKind::Struct { fields } = kind else {
        return None;
    };
    (!fields.is_empty()
        && fields
            .iter()
            .enumerate()
            .all(|(i, (n, _))| **n == *i.to_string()))
    .then_some(fields.len())
}
