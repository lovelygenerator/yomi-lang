//! Compilation: resolving type names and checking type declarations.

use crate::compile::*;
use crate::value::{Projection, ProjectionEntry};

impl Compiler<'_> {
    /// The nesting depth of a type ([`Ty::depth_in`]), once the type declarations have been read.
    fn depth_of(&mut self, ty: &Ty) -> u32 {
        let (len, seen) = &mut self.depth_seen;
        if *len != self.types.len() {
            *len = self.types.len();
            seen.clear();
        }
        ty.depth_in_with(&self.types, seen)
    }

    /// Turns a type name into a type. Diagnostics are emitted here.
    pub(in crate::compile) fn ty_from_name(&mut self, t: &TyName) -> Option<Ty> {
        let ty = self.ty_rec(t)?;
        if self.too_large(&ty, t.pos) {
            return None;
        }
        if self.types_ready {
            let depth = self.depth_of(&ty);
            if depth > MAX_TYPE_DEPTH {
                self.too_deep_error(depth, t.pos);
                return None;
            }
        }
        Some(ty)
    }

    /// Reports a type of the depth `depth`, which is over the limit.
    fn too_deep_error(&mut self, depth: u32, pos: Pos) {
        let (code, limit) = if depth == TOO_LARGE {
            (DiagCode::TypeTooLarge, MAX_TYPE_PARTS as i64)
        } else {
            (DiagCode::TypeTooDeep, i64::from(MAX_TYPE_DEPTH))
        };
        self.error(pos, code, vec![("limit", DiagArg::Int(limit))]);
    }

    /// Reports a type with too many parts.
    pub(in crate::compile) fn too_large(&mut self, ty: &Ty, pos: Pos) -> bool {
        let too_large = ty.is_too_large();
        if too_large {
            self.error(
                pos,
                DiagCode::TypeTooLarge,
                vec![("limit", DiagArg::Int(MAX_TYPE_PARTS as i64))],
            );
        }
        too_large
    }

    /// [`Ty::holds_iter`], remembered by type once the type declarations have been read.
    pub(in crate::compile) fn holds_iter(&self, t: &Ty) -> bool {
        if !self.types_ready {
            return t.holds_iter(&self.types);
        }
        if let Some(&b) = self.holds_iter_seen.borrow().get(t) {
            return b;
        }
        let b = t.holds_iter(&self.types);
        self.holds_iter_seen.borrow_mut().insert(t.clone(), b);
        b
    }

    /// Turns a type name (`TyName`) into a type. If the number of type arguments or an undeclared name is wrong, emits a
    /// diagnostic and returns `None`.
    pub(in crate::compile) fn ty_rec(&mut self, t: &TyName) -> Option<Ty> {
        if let Some(me) = &self.body_self
            && t.name == "Self"
            && t.args.is_empty()
        {
            return Some(me.clone());
        }
        // Check the number of type arguments
        let arity = |this: &mut Self, want: usize| -> bool {
            if t.args.len() == want {
                return true;
            }
            this.error(
                t.pos,
                DiagCode::ArgCount,
                vec![
                    ("name", s(&t.name)),
                    ("expected", DiagArg::Int(want as i64)),
                    ("found", DiagArg::Int(t.args.len() as i64)),
                ],
            );
            false
        };
        if let Some((m, _)) = crate::compile::delegate::seen_from(&t.name) {
            let written = t.args.first()?;
            let here = core::mem::replace(&mut self.cur_mod, m);
            let n = self.diags.len();
            let ty = self.ty_rec(written);
            self.diags.truncate(n);
            self.cur_mod = here;
            if ty.is_none() {
                let shown = crate::syntax::canon::ty(written);
                self.name_error(t.pos, DiagCode::UnknownType, &shown);
            }
            return ty;
        }
        match t.name.as_str() {
            "!" => {
                self.error(t.pos, DiagCode::MisplacedNeverType, vec![]);
                None
            }
            n if t.args.is_empty()
                && let Some(ty) = self.subst_of(n) =>
            {
                Some(ty.clone())
            }
            n if self.alias_of(n).is_some() => self.alias_ty(t),
            n if self.hides_builtin_type(n) => self.named_ty(t),
            n if let Some(real) = crate::compile::expr::std_names::std_type_alias(n) => {
                let mut t = t.clone();
                t.name = real.to_string();
                self.ty_rec(&t)
            }
            // `&mut T` only goes directly as a parameter of a function type (read above) or of a lambda
            crate::syntax::expr::MUT_REF_TYPE => {
                self.error(t.pos, DiagCode::UnexpectedToken, vec![("found", s("&mut"))]);
                None
            }
            "int" | "i64" | "float" | "f64" | "fixed" | "bool" | "char" | "str" => {
                if !arity(self, 0) {
                    return None;
                }
                Some(match t.name.as_str() {
                    "int" | "i64" => Ty::Int,
                    "float" | "f64" => Ty::Float,
                    "fixed" => Ty::Fixed,
                    "bool" => Ty::Bool,
                    "char" => Ty::Char,
                    _ => Ty::Str,
                })
            }
            "list" | "Option" => {
                if !arity(self, 1) {
                    return None;
                }
                let inner = self.ty_rec(&t.args[0])?;
                Some(if t.name == "list" {
                    Ty::list(inner)
                } else {
                    Ty::option(inner)
                })
            }
            "Result" => {
                if !arity(self, 2) {
                    return None;
                }
                let ok = self.ty_rec(&t.args[0]);
                let err = self.ty_rec(&t.args[1]);
                Some(Ty::result(ok?, err?))
            }
            "map" => {
                if !arity(self, 2) {
                    return None;
                }
                let key = self.ty_rec(&t.args[0]);
                let value = self.ty_rec(&t.args[1]);
                let (key, value) = (key?, value?);
                self.check_map_key(&key, t.args[0].pos)?;
                Some(Ty::map(key, value))
            }
            "Identity" => {
                if !arity(self, 0) {
                    return None;
                }
                Some(Ty::Identity)
            }
            // `fn(parameter types, ...) -> return type`, and `label(…)` (the parser made the return type the last argument)
            word @ ("fn" | "label") => {
                let (ret, params) = t.args.split_last()?;
                let params: Vec<Option<Ty>> = params
                    .iter()
                    .map(|p| match (p.name.as_str(), p.args.as_slice()) {
                        (crate::syntax::expr::MUT_REF_TYPE, [inner]) => {
                            Some(Ty::MutRef(Shared::new(self.ty_rec(inner)?)))
                        }
                        _ => self.ty_rec(p),
                    })
                    .collect();
                let ret = self.ty_rec(ret)?;
                let params = params.into_iter().collect::<Option<Vec<_>>>()?.into();
                Some(if word == "fn" {
                    Ty::Fn(params, Shared::new(ret))
                } else {
                    Ty::Label(params, Shared::new(ret))
                })
            }
            "dyn" => self.dyn_type(t.args.first()?),
            // `impl Trait` is only the type of a parameter (made a type parameter when read)
            "impl" => {
                self.error(t.pos, DiagCode::UnexpectedToken, vec![("found", s("impl"))]);
                None
            }
            n if n.starts_with("impl ") && self.type_params.iter().any(|p| *p.name == *n) => {
                Some(Ty::Param(n.into()))
            }
            "" if t.args.is_empty() => Some(Ty::Unit),
            "" => {
                if t.args.len() > crate::value::MAX_TUPLE {
                    self.error(
                        t.pos,
                        DiagCode::InvalidTuple,
                        vec![("len", DiagArg::Int(t.args.len() as i64))],
                    );
                    return None;
                }
                let elems: Vec<Option<Ty>> = t.args.iter().map(|a| self.ty_rec(a)).collect();
                Some(Ty::Tuple(
                    (elems.into_iter().collect::<Option<Vec<_>>>()?).into(),
                ))
            }
            n if t.args.is_empty() && self.type_params.iter().any(|p| *p.name == *n) => {
                Some(Ty::Param(n.into()))
            }
            // `Self::Item` in an `impl` (the parser wrote the type the `impl` is for as the argument)
            // `<T as Trait>::Item` (the trait is the second argument)
            n if n.starts_with("::") && (t.args.len() == 1 || t.args.len() == 2) => {
                if let Some(tr) = t.args.get(1)
                    && self.resolve_trait(&tr.name, tr.pos).is_none()
                {
                    return None;
                }
                let target = self.ty_rec(&t.args[0])?;
                let name = &n[2..];
                let found = match &target {
                    Ty::Param(u) => {
                        let hidden = format!("{u}::{name}");
                        self.assoc_alias.get(&hidden).cloned().or_else(|| {
                            self.type_params
                                .iter()
                                .any(|p| *p.name == *hidden)
                                .then(|| Ty::Param(hidden.into()))
                        })
                    }
                    _ => self.project_assoc(&target, name),
                };
                if found.is_none() {
                    let shown = crate::syntax::canon::ty(t);
                    self.name_error(t.pos, DiagCode::UnknownType, &shown);
                }
                found
            }
            // `T::Item`: the associated type of a type parameter
            n if t.args.is_empty()
                && let Some((owner, _)) = n.rsplit_once("::")
                && self.type_params.iter().any(|p| *p.name == *owner) =>
            {
                if let Some(ty) = self.assoc_alias.get(n) {
                    return Some(ty.clone());
                }
                if self.type_params.iter().any(|p| *p.name == *n) {
                    return Some(Ty::Param(n.into()));
                }
                self.name_error(t.pos, DiagCode::UnknownType, n);
                None
            }
            _ => self.named_ty(t),
        }
    }

    /// Whether `name` is a built-in type name that a type declared in (or brought into) this module hides.
    fn hides_builtin_type(&self, name: &str) -> bool {
        crate::syntax::keywords::is_builtin_type_name(name)
            && self
                .md()
                .type_map
                .get(name)
                .is_some_and(|&i| self.types[i as usize].name.contains("::"))
    }

    /// A type declared in a script, a package or the host (with its type arguments).
    fn named_ty(&mut self, t: &TyName) -> Option<Ty> {
        let arity = |this: &mut Self, want: usize| -> bool {
            if t.args.len() == want {
                return true;
            }
            this.error(
                t.pos,
                DiagCode::ArgCount,
                vec![
                    ("name", s(&t.name)),
                    ("expected", DiagArg::Int(want as i64)),
                    ("found", DiagArg::Int(t.args.len() as i64)),
                ],
            );
            false
        };
        let idx = self.find_type_named(&t.name, t.pos)?;
        let params = self.types[idx as usize].params.clone();
        if !arity(self, params.len()) {
            return None;
        }
        let args: Vec<Option<Ty>> = t.args.iter().map(|a| self.ty_rec(a)).collect();
        let mut ok = true;
        let args: Vec<Ty> = args.into_iter().collect::<Option<_>>()?;
        let map: Vec<(String, Ty)> = params
            .iter()
            .zip(&args)
            .map(|(p, a)| (p.name.to_string(), a.clone()))
            .collect();
        for (p, (a, at)) in params.iter().zip(args.iter().zip(&t.args)) {
            ok &= self.check_bounds(p, a, at.pos, &map);
        }
        if !ok {
            return None;
        }
        let decl = &self.types[idx as usize];
        let ty = decl.ty_with(args.into());
        if self.types_ready && !self.type_args_fit(&ty, t.pos) {
            return None;
        }
        Some(ty)
    }

    /// Checks the type arguments of the registered types in `ty` with the checks their packages gave
    /// ([`crate::PackageReg::check_type_args`]); a problem is `invalid_type_arg`. Type arguments that hold type parameters
    /// are not checked (they are decided later).
    pub(in crate::compile) fn type_args_fit(&mut self, ty: &Ty, pos: Pos) -> bool {
        let mut ok = true;
        if let Ty::Struct(name, args) | Ty::Enum(name, args) = ty
            && !args.is_empty()
            && !args.iter().any(Ty::contains_param)
            && let Some(check) = self.registry.type_arg_check(name)
            && let Some(problem) = check(&self.types, args)
        {
            let shown: Vec<String> = args.iter().map(Ty::name).collect();
            let field = match &problem {
                crate::TypeArgProblem::MissingField(f) => f.clone(),
                _ => String::new(),
            };
            self.error(
                pos,
                DiagCode::InvalidTypeArg,
                vec![
                    (
                        "name",
                        s(&Ty::Struct(name.clone(), Shared::default()).name()),
                    ),
                    ("type", s(&shown.join(", "))),
                    ("reason", s(problem.reason())),
                    ("field", s(&field)),
                ],
            );
            ok = false;
        }
        for inner in ty.inner() {
            ok &= self.type_args_fit(inner, pos);
        }
        ok
    }

    /// Checks that the values of a type can be kept where `what` says: a module variable (`var`: no iterators), a persistent
    /// variable (`persistent`: no handles of flows and channels either) or a REPL variable (`repl`: no function values either).
    /// If not, emits a diagnostic and returns `None`.
    pub(in crate::compile) fn saveable(
        &mut self,
        ty: Option<Ty>,
        pos: Pos,
        what: &str,
    ) -> Option<Ty> {
        let ty = ty?;
        let refused = if what == "repl" {
            ty.holds_handle(&self.types).then_some(what)
        } else if ty.holds_iter(&self.types) {
            Some("var")
        } else if what == "persistent" {
            ty.holds_fiber(&self.types).then_some(what)
        } else {
            None
        };
        if let Some(what) = refused {
            self.fn_not_saveable(&ty, what, pos);
            return None;
        }
        Some(ty)
    }

    /// The diagnostic for a value that cannot be kept in a module (or REPL) variable.
    pub(in crate::compile) fn fn_not_saveable(&mut self, ty: &Ty, what: &str, pos: Pos) {
        let args = vec![("type", s(&ty.name())), ("what", s(what))];
        self.error(pos, DiagCode::FnNotSaveable, args);
    }

    /// Checks whether the type can be a `map` key. If not, emits a diagnostic and returns `None`. While type declarations are
    /// being read, user-defined types are not decided yet, so it is checked later (returning `Some` then).
    pub(in crate::compile) fn check_map_key(&mut self, key: &Ty, pos: Pos) -> Option<()> {
        let plain = self.params_put(key, &Constraint::Key);
        let mut used = Vec::new();
        plain.collect_user(&mut used);
        if !self.types_ready && !used.is_empty() {
            self.pending_keys.push((self.cur_mod, pos, plain));
            return Some(());
        }
        if plain.is_key_in(&self.types) && !self.has_custom_eq(&plain) {
            Some(())
        } else {
            self.error(pos, DiagCode::InvalidMapKey, vec![("type", s(&key.name()))]);
            None
        }
    }

    /// [`Compiler::find_type_named`] for a type written with its module name apart (`main::Item { … }`, whose position is
    /// the type name's): the module's own name is reported at the module name.
    pub(in crate::compile) fn find_type_ref(&mut self, r: &TypeRef, written: &str) -> Option<u32> {
        if let Some((m, mp)) = &r.module {
            self.check_own_head(m, *mp);
        }
        let quiet = core::mem::replace(&mut self.own_head_quiet, true);
        let found = self.find_type_named(written, r.pos);
        self.own_head_quiet = quiet;
        found
    }

    /// Finds the index into `types` from a type name (`TypeName` or `module.TypeName`). If not found, emits a diagnostic and
    /// returns `None`.
    pub(in crate::compile) fn find_type_named(&mut self, written: &str, pos: Pos) -> Option<u32> {
        let found = match written.rsplit_once("::") {
            None => self.md().type_map.get(written).copied(),
            Some((m, name)) => match self.resolve_target(m, pos)? {
                Target::Module(midx) if self.private_use(midx, name, pos) => return None,
                Target::Module(midx) => self.modules[midx].type_map.get(name).copied(),
                Target::Package => match self.registry_type_index(m, name) {
                    Some(i) => Some(i),
                    None => match self.pkg_source(m) {
                        Some(midx) if self.private_use(midx, name, pos) => return None,
                        Some(midx) => self.modules[midx].type_map.get(name).copied(),
                        None => None,
                    },
                },
            },
        };
        if found.is_none()
            && !self.md().poisoned.contains(written)
            && !self.ambiguous_glob(written, pos)
        {
            self.name_error(pos, DiagCode::UnknownType, written);
        }
        if let Some(idx) = found {
            self.deprecated_use(&crate::compile::attrs::DepKey::Type(idx), pos);
        }
        found
    }

    /// The index into `types` of the registry type `namespace.TypeName`.
    pub(in crate::compile) fn registry_type_index(&self, ns: &str, name: &str) -> Option<u32> {
        let full = format!("{ns}::{name}");
        self.types[..self.registry_types]
            .iter()
            .position(|t| *t.name == *full)
            .map(|i| i as u32)
    }

    /// Registers the names of `struct`s and `enum`s (their contents are decided later). Returns the index into `types` for
    /// each declaration (`None` for declarations whose names collided).
    pub(in crate::compile) fn declare_type_names(&mut self, ast: &Module) -> Vec<Option<u32>> {
        let mut slots = Vec::new();
        for d in &ast.types {
            // A built-in name is hidden in this module (written as a type, it means this declaration)
            if self.declared_here(&d.name) {
                self.name_error(d.pos, DiagCode::DuplicateName, &d.name);
                slots.push(None);
                continue;
            }
            let idx = self.types.len() as u32;
            let full = self.decl_name(&d.name);
            self.type_modules.insert(full.clone(), self.cur_mod);
            // Checked when the contents are read (the associated types of the traits are known then)
            let outer = self.enter_type_params(&d.type_params, false);
            let mut params = core::mem::replace(&mut self.type_params, outer);
            params.retain(|p| !p.name.contains("::"));
            self.types.push(TypeDecl {
                name: full.as_str().into(),
                params,
                kind: match d.kind {
                    TypeDeclKind::Struct(_) => TypeKind::Struct { fields: Vec::new() },
                    TypeDeclKind::Enum(_) => TypeKind::Enum {
                        variants: Vec::new(),
                    },
                },
                evolution: Default::default(),
                projections: Vec::new(),
            });
            if !d.private_fields.is_empty() {
                for (f, at) in &d.private_fields {
                    self.field_pub_at
                        .insert((full.clone(), f.clone()), (self.cur_mod, *at));
                }
                for (f, scope, at) in &d.field_scopes {
                    let scope = self.resolve_scope(scope, *at);
                    self.field_scopes.insert((full.clone(), f.clone()), scope);
                }
                self.private_fields.insert(
                    full,
                    d.private_fields.iter().map(|(f, _)| f.clone()).collect(),
                );
            }
            self.md_mut().type_map.insert(d.name.clone(), idx);
            self.note_attrs(
                crate::syntax::ast::AttrTarget::Item(d.name.clone()),
                crate::compile::attrs::DepKey::Type(idx),
            );
            slots.push(Some(idx));
        }
        slots
    }

    /// Decides the contents of `struct`s and `enum`s (the types of fields and variants).
    pub(in crate::compile) fn resolve_type_decls(&mut self, ast: &Module, slots: &[Option<u32>]) {
        for (d, slot) in ast.types.iter().zip(slots) {
            let Some(idx) = *slot else {
                continue;
            };
            // The associated types of the parameters (`B::Item`) are known now: they are type parameters of the fields too
            let outer = self.enter_type_params(&d.type_params, true);
            let written = self.types[idx as usize].params.len();
            let full = self.type_params.clone();
            // The constraints read now also have the types given to associated types (`B: Bag<Item = int>`)
            if full.len() >= written {
                self.types[idx as usize].params = full[..written].to_vec();
            }
            self.types[idx as usize].projections = self.projections_of(&full, written);
            let mut decided = true;
            let kind = match &d.kind {
                TypeDeclKind::Struct(fields) => {
                    let mut out: Vec<(Shared<str>, Ty)> = Vec::new();
                    for (name, pos, ty) in fields {
                        let resolved = self.ty_from_name(ty);
                        decided &= resolved.is_some();
                        if out.iter().any(|(n, _)| **n == **name) {
                            self.name_error(*pos, DiagCode::DuplicateField, name);
                            continue;
                        }
                        // Fields whose type could not be decided are not used (a diagnostic was emitted)
                        out.push((name.as_str().into(), resolved.unwrap_or(Ty::Int)));
                    }
                    TypeKind::Struct { fields: out }
                }
                TypeDeclKind::Enum(variants) => {
                    let mut out: Vec<VariantDecl> = Vec::new();
                    for v in variants {
                        let args: Vec<Ty> = v
                            .args
                            .iter()
                            .map(|a| {
                                let t = self.ty_from_name(a);
                                decided &= t.is_some();
                                t.unwrap_or(Ty::Int)
                            })
                            .collect();
                        if let Some(fs) = &v.fields {
                            for (i, (n, p)) in fs.iter().enumerate() {
                                if fs[..i].iter().any(|(m, _)| m == n) {
                                    self.name_error(*p, DiagCode::DuplicateField, n);
                                }
                            }
                        }
                        if out.iter().any(|o| *o.name == *v.name) {
                            self.name_error(v.pos, DiagCode::DuplicateName, &v.name);
                            continue;
                        }
                        out.push(VariantDecl {
                            name: v.name.as_str().into(),
                            args,
                            fields: v
                                .fields
                                .as_ref()
                                .map(|fs| fs.iter().map(|(n, _)| n.as_str().into()).collect()),
                        });
                    }
                    TypeKind::Enum { variants: out }
                }
            };
            self.type_params = outer;
            let tys: Vec<&Ty> = kind.field_types().collect();
            // Only when every field type was decided (a wrong one might have used the parameter)
            if decided {
                for tp in &d.type_params {
                    let through = format!("{}::", tp.name);
                    let used = tys
                        .iter()
                        .any(|t| t.mentions_param(&tp.name) || t.mentions_param_prefix(&through));
                    if !used {
                        self.name_error(tp.pos, DiagCode::UnusedTypeParam, &tp.name);
                    }
                }
            }
            self.types[idx as usize].kind = kind;
        }
    }

    /// The associated types (`B::Item`) among the type parameters `params` of a declaration with `written` parameters
    /// written, each with what it is the associated type of (its `entries` are filled once the `impl`s are read).
    fn projections_of(&self, params: &[TypeParam], written: usize) -> Vec<Projection> {
        let mut names: Vec<&str> = params[..written].iter().map(|p| p.name.as_ref()).collect();
        let mut out = Vec::new();
        for p in &params[written..] {
            let Some((owner, _)) = p.name.rsplit_once("::") else {
                continue;
            };
            let Some(o) = names.iter().position(|n| *n == owner) else {
                continue;
            };
            names.push(&p.name);
            out.push(Projection {
                param: p.clone(),
                owner: o as u32,
                entries: Vec::new(),
            });
        }
        out
    }

    /// Fills the `entries` of the associated types of the declarations (see [`Projection`]): one per `impl` of the trait
    /// that declares the associated type, and one per `dyn` type that gives it (`dyn Bag<Item = int>`).
    pub(in crate::compile) fn fill_projections(&mut self) {
        for d in 0..self.types.len() {
            for p in 0..self.types[d].projections.len() {
                let entries = self.projection_entries(d, p);
                self.types[d].projections[p].entries = entries;
            }
        }
    }

    fn projection_entries(&self, d: usize, p: usize) -> Vec<ProjectionEntry> {
        let decl = &self.types[d];
        let proj = &decl.projections[p];
        let o = proj.owner as usize;
        let (owner, constraints) = match decl.params.get(o) {
            Some(tp) => (tp.name.clone(), &tp.constraints),
            None => {
                let q = &decl.projections[o - decl.params.len()].param;
                (q.name.clone(), &q.constraints)
            }
        };
        let Some(name) = proj
            .param
            .name
            .strip_prefix(&*owner)
            .and_then(|n| n.strip_prefix("::"))
        else {
            return Vec::new();
        };
        let Some(t) = constraints.iter().find_map(|c| match c {
            Constraint::Trait(full) => self
                .trait_index(full)
                .and_then(|i| self.trait_with_assoc(i, name)),
            _ => None,
        }) else {
            return Vec::new();
        };
        let mut out: Vec<ProjectionEntry> = self
            .impls
            .iter()
            .filter(|im| im.trait_idx == t)
            .filter_map(|im| {
                Some(ProjectionEntry {
                    vars: im.type_params.iter().map(|p| p.name.clone()).collect(),
                    target: im.target.clone(),
                    ty: im.assoc_types.get(name)?.clone(),
                })
            })
            .collect();
        for tr in &self.traits {
            if let Some((_, binds)) = &tr.bound
                && self.dyn_implements(&tr.name, &self.traits[t].name)
                && let Some((_, ty)) = binds.iter().find(|(n, _)| n == name)
            {
                out.push(ProjectionEntry {
                    vars: Vec::new(),
                    target: Ty::Dyn(tr.name.clone().into()),
                    ty: ty.clone(),
                });
            }
        }
        out
    }

    /// Decides the discriminants of the `enum`s of the current module (`slots` as for [`Self::resolve_type_decls`]). They can
    /// use `const`s, so these are declared before.
    pub(in crate::compile) fn decide_discriminants(&mut self, ast: &Module, slots: &[Option<u32>]) {
        for (d, idx) in ast.types.iter().zip(slots) {
            if let (TypeDeclKind::Enum(variants), Some(idx)) = (&d.kind, idx) {
                self.discriminants_of(*idx, variants);
            }
        }
    }

    /// Decides the discriminants written as `Name = value` (the others are the previous one plus 1, the first 0).
    #[inline(never)]
    fn discriminants_of(&mut self, idx: u32, variants: &[crate::syntax::ast::VariantAst]) {
        if variants.iter().all(|v| v.disc.is_none()) {
            return;
        }
        let stand_in = core::mem::replace(&mut self.const_stand_in, false);
        let unknown = core::mem::replace(&mut self.const_unknown, false);
        let mut out: Vec<i64> = Vec::new();
        // `None` after the greatest `int`
        let mut next = Some(0i64);
        for v in variants {
            let n = match &v.disc {
                Some(e) => match self.const_value(e, Some(&Ty::Int)) {
                    Some(Value::Int(n)) => Some(n),
                    Some(other) => {
                        self.type_mismatch(e.pos(), "int", &other.ty().name());
                        next
                    }
                    None => next,
                },
                None => next,
            };
            // What is reported from a value that is not known yet may be wrong
            let known = !self.const_stand_in && !self.const_unknown;
            match n {
                None if known && v.disc.is_none() => {
                    let failure = crate::vm::VmErrorKind::IntegerOverflow;
                    self.const_failed(v.pos, failure, Value::Int(0));
                }
                Some(n) if known && out.contains(&n) => self.error(
                    v.pos,
                    DiagCode::DuplicateDiscriminant,
                    vec![("name", s(&v.name)), ("value", DiagArg::Int(n))],
                ),
                _ => {}
            }
            let n = n.unwrap_or(0);
            out.push(n);
            next = n.checked_add(1);
        }
        self.const_stand_in |= stand_in;
        self.const_unknown |= unknown;
        self.discriminants.insert(idx, out);
    }

    /// Checks type declarations: types that cannot have a default value because they need themselves for it (a recursion
    /// outside `list`, `map` and `Option`, or in the first variant of an `enum`), and nesting depth. Such types are replaced
    /// with empty declarations (so later processing does not run forever). Other recursive types are allowed.
    pub(in crate::compile) fn check_type_graph(
        &mut self,
        asts: &[&Module],
        slots: &[Vec<Option<u32>>],
    ) {
        let n = self.types.len();
        let index = |types: &[TypeDecl], name: &str| crate::value::type_index(types, name);
        // From type i to the types it uses anywhere (to find the types that contain each other)
        let uses: Vec<Vec<usize>> = (0..n)
            .map(|i| {
                self.types[i]
                    .used_types()
                    .iter()
                    .filter_map(|u| index(&self.types, u))
                    .collect()
            })
            .collect();
        let reach = |from: usize, to: usize| {
            let mut seen = vec![false; n];
            let mut todo = uses[from].clone();
            while let Some(k) = todo.pop() {
                if k == to {
                    return true;
                }
                if !core::mem::replace(&mut seen[k], true) {
                    todo.extend(uses[k].iter().copied());
                }
            }
            false
        };
        let mut recursive = vec![false; n];
        for (i, flag) in recursive.iter_mut().enumerate() {
            let decl = &self.types[i];
            // Inside the types that contain each other, the type arguments are only the type parameters as they are (so
            // following the declarations ends)
            let mut tys: Vec<&Ty> = Vec::new();
            decl.kind
                .field_types()
                .for_each(|t| t.collect_uses(&mut tys));
            let own = decl.own_ty();
            for u in tys {
                let (Ty::Struct(un, args) | Ty::Enum(un, args)) = u else {
                    continue;
                };
                let Some(j) = index(&self.types, un) else {
                    continue;
                };
                let bad = if j == i {
                    *u != own
                } else {
                    !args.is_empty()
                        && !args.iter().all(|a| matches!(a, Ty::Param(_)))
                        && reach(j, i)
                };
                if bad {
                    *flag = true;
                }
            }
            if *flag {
                continue;
            }
            // Whether the default value needs itself
            let mut seen: Vec<Ty> = Vec::new();
            let mut todo = vec![own];
            while let Some(t) = todo.pop() {
                let (Ty::Struct(tn, args) | Ty::Enum(tn, args)) = &t else {
                    continue;
                };
                let Some(d) = find_type(&self.types, tn) else {
                    continue;
                };
                for dep in d.default_deps(args) {
                    if matches!(&dep, Ty::Struct(dn, _) | Ty::Enum(dn, _) if **dn == *decl.name) {
                        *flag = true;
                    } else if !dep.is_too_large() && !seen.contains(&dep) && seen.len() < 4096 {
                        seen.push(dep.clone());
                        todo.push(dep);
                    }
                }
                if *flag {
                    break;
                }
            }
        }
        for (m, (ast, sl)) in asts.iter().zip(slots).enumerate() {
            self.cur_mod = m;
            for (d, slot) in ast.types.iter().zip(sl) {
                let Some(idx) = *slot else {
                    continue;
                };
                let idx = idx as usize;
                if recursive[idx] {
                    let name = d.name.clone();
                    self.name_error(d.pos, DiagCode::RecursiveType, &name);
                }
            }
        }
        for (i, &r) in recursive.iter().enumerate() {
            if r {
                self.types[i].kind = TypeKind::Struct { fields: Vec::new() };
            }
        }
        let mut seen = HashMap::default();
        for (m, (ast, sl)) in asts.iter().zip(slots).enumerate() {
            self.cur_mod = m;
            for (d, slot) in ast.types.iter().zip(sl) {
                let Some(idx) = *slot else {
                    continue;
                };
                let own = self.types[idx as usize].own_ty();
                if own.default_values(&self.types, &mut seen) > MAX_DEFAULT_VALUES {
                    self.error(
                        d.pos,
                        DiagCode::TypeTooLarge,
                        vec![("limit", DiagArg::Int(i64::from(MAX_DEFAULT_VALUES)))],
                    );
                    self.types[idx as usize].kind = TypeKind::Struct { fields: Vec::new() };
                    // The types that hold it are not reported too
                    seen.clear();
                }
            }
        }
        for (m, (ast, sl)) in asts.iter().zip(slots).enumerate() {
            self.cur_mod = m;
            for (d, slot) in ast.types.iter().zip(sl) {
                let Some(idx) = *slot else {
                    continue;
                };
                let ty = self.types[idx as usize].own_ty();
                let depth = ty.depth_in(&self.types);
                if !recursive[idx as usize] && depth > MAX_TYPE_DEPTH {
                    self.too_deep_error(depth, d.pos);
                    self.types[idx as usize].kind = TypeKind::Struct { fields: Vec::new() };
                }
            }
        }
    }

    /// If the expression refers to a type name (`TypeName`, `module.TypeName`), the index into `types`. Variable names are
    /// not type names.
    pub(in crate::compile) fn type_index_of(&self, head: &Expr) -> Option<u32> {
        match head {
            Expr::Name(a, _) if !self.var_exists(a) => self.md().type_map.get(a).copied(),
            Expr::Qualified(m, t, _) if !self.var_exists(m) => match self.peek_module(m) {
                Some(midx) => self.modules[midx].type_map.get(t).copied(),
                None if self.md().pkg_imports.contains(m) => {
                    self.mark_import(m);
                    self.registry_type_index(m, t).or_else(|| {
                        self.pkg_source(m)
                            .and_then(|midx| self.modules[midx].type_map.get(t).copied())
                    })
                }
                None => None,
            },
            _ => None,
        }
    }

    /// `ty` with each type parameter in scope replaced by `int` if it meets `c`, and by a function type otherwise (which
    /// meets no constraint), so that whether `ty` meets a built-in constraint can be decided without the type parameters.
    pub(in crate::compile) fn params_put(&self, ty: &Ty, c: &Constraint) -> Ty {
        if !ty.contains_param() {
            return ty.clone();
        }
        let never = Ty::Fn(Shared::default(), Shared::new(Ty::Unit));
        let tys: Vec<(String, Ty)> = self
            .type_params
            .iter()
            .map(|p| {
                let t = if p.meets(c) { Ty::Int } else { never.clone() };
                (p.name.to_string(), t)
            })
            .collect();
        let map: Vec<(&str, &Ty)> = tys.iter().map(|(n, t)| (n.as_str(), t)).collect();
        let put = ty.put_params(&map);
        // Type parameters that are not in scope (only after another error)
        if put.contains_param() { never } else { put }
    }

    /// Whether a type without type parameters meets the built-in constraint `c`.
    pub(in crate::compile) fn plain_meets(&self, ty: &Ty, c: &Constraint) -> bool {
        match c {
            Constraint::Eq => !ty.holds_handle(&self.types) && !self.reaches_dyn(ty),
            Constraint::Ord => match ty {
                // Tuples compare element by element from the front
                Ty::Tuple(ts) => ts.iter().all(|t| self.plain_meets(t, c)),
                _ => crate::compile::expr::lambda::is_orderable(ty) || self.implements(ty, "Ord"),
            },
            Constraint::Key => ty.is_key_in(&self.types) && !self.has_custom_eq(ty),
            Constraint::Serializable => self.serializable(ty),
            Constraint::Trait(t) => self.implements(ty, t),
            Constraint::Op { name, rhs, output } => self.op_meets(ty, name, rhs.as_ref(), output),
            Constraint::Assoc { .. } => self.meets(ty, c),
        }
    }

    /// Whether a type without type parameters can be written as JSON and read back. A type met again while it is being
    /// checked (a recursive type) counts as serializable; the other parts decide.
    fn serializable(&self, ty: &Ty) -> bool {
        let not_here = |t: &Ty| match t {
            Ty::Unit
            | Ty::Int
            | Ty::Float
            | Ty::Fixed
            | Ty::Bool
            | Ty::Char
            | Ty::Str
            | Ty::List(_)
            | Ty::Option(_)
            | Ty::Result(..)
            | Ty::Tuple(_) => false,
            Ty::Map(k, _) => !matches!(**k, Ty::Int | Ty::Str),
            Ty::Struct(n, _) | Ty::Enum(n, _) => {
                &n[..] == crate::value::ITER_TYPE
                    || crate::value::is_handle_type(n)
                    // The host's hidden fields are not written out; scripts' private fields are (as with serde)
                    || self.registry.private_fields.contains_key(&n[..])
            }
            Ty::Identity | Ty::Fn(..) | Ty::Label(..) | Ty::Dyn(_) | Ty::MutRef(_) => true,
            // Bound by the declaration being walked; one left free counts as not serializable
            Ty::Param(_) => false,
        };
        !crate::value::HoldsWalk::run_with(&self.types, &not_here, true, ty)
    }

    /// Whether `ty` (which may contain the type parameters in scope) meets `c`.
    pub(in crate::compile) fn meets(&self, ty: &Ty, c: &Constraint) -> bool {
        if !self.open.is_empty() {
            return self.type_meets(&self.settled(ty), c);
        }
        self.type_meets(ty, c)
    }

    fn type_meets(&self, ty: &Ty, c: &Constraint) -> bool {
        match c {
            Constraint::Trait(t) => self.implements(ty, t),
            Constraint::Op { name, rhs, output } => self.op_meets(ty, name, rhs.as_ref(), output),
            Constraint::Assoc {
                trait_name,
                name,
                ty: want,
            } => self
                .trait_index(trait_name)
                .and_then(|t| self.assoc_of(ty, t, name))
                .is_some_and(|got| got == *want),
            // The type's own `eq` decides, whatever its fields hold
            Constraint::Eq
                if matches!(ty, Ty::Struct(..) | Ty::Enum(..)) && self.implements(ty, "Eq") =>
            {
                true
            }
            _ => self.plain_meets(&self.params_put(ty, c), c),
        }
    }

    /// `constraint_not_met`: the type `ty` given to the type parameter `name` does not meet `c`. `name` is `None`
    /// when no type parameter was written for it (such as the key of `sort_by_key`).
    pub(in crate::compile) fn constraint_error(
        &mut self,
        pos: Pos,
        name: Option<&str>,
        ty: &Ty,
        c: &Constraint,
    ) {
        let shown = match c {
            Constraint::Trait(t) => self.trait_shown(t),
            Constraint::Assoc {
                trait_name,
                name,
                ty,
            } => format!("{}<{name} = {}>", self.trait_shown(trait_name), ty.name()),
            other => other.name().to_string(),
        };
        self.error(
            pos,
            DiagCode::ConstraintNotMet,
            vec![
                ("name", s(name.unwrap_or(""))),
                ("type", s(&ty.name())),
                ("constraint", s(&shown)),
                ("form", s(if name.is_some() { "param" } else { "type" })),
            ],
        );
    }

    /// Checks that `ty`, given to the type parameter `p`, meets its constraints (reports those it does not). While type
    /// declarations are being read, a check that needs them is left for later (and counts as met).
    /// `map` gives the types of the other type parameters, which the right-hand side and result of an operator trait can
    /// name.
    pub(in crate::compile) fn check_bounds(
        &mut self,
        p: &TypeParam,
        ty: &Ty,
        pos: Pos,
        map: &[(String, Ty)],
    ) -> bool {
        let mut ok = true;
        let pairs: Vec<(&str, &Ty)> = map.iter().map(|(n, t)| (n.as_str(), t)).collect();
        for c in &p.constraints {
            if self.implied_by_super(&p.constraints, c) {
                continue;
            }
            let c = &self.put_in_constraint(c, &pairs);
            let mut used = Vec::new();
            ty.collect_user(&mut used);
            if !self.types_ready && (!used.is_empty() || matches!(c, Constraint::Trait(_))) {
                self.pending_bounds.push((
                    self.cur_mod,
                    pos,
                    p.name.to_string(),
                    ty.clone(),
                    c.clone(),
                    self.type_params.clone(),
                ));
                continue;
            }
            if !self.meets(ty, c) {
                self.constraint_error(pos, Some(&p.name), ty, c);
                ok = false;
            } else if matches!(c, Constraint::Op { .. }) {
                self.note_op_tables(&p.name, ty, c, pos);
            }
        }
        ok
    }

    /// The constraint `c` with the types of `pairs` put in for the type parameters it names.
    pub(in crate::compile) fn put_in_constraint(
        &mut self,
        c: &Constraint,
        pairs: &[(&str, &Ty)],
    ) -> Constraint {
        match c {
            Constraint::Op { name, rhs, output } => Constraint::Op {
                name: name.clone(),
                rhs: rhs.as_ref().map(|t| t.put_params(pairs)),
                output: output.put_params(pairs),
            },
            Constraint::Assoc {
                trait_name,
                name,
                ty,
            } => Constraint::Assoc {
                trait_name: trait_name.clone(),
                name: name.clone(),
                ty: ty.put_params(pairs),
            },
            // `C: Convert<T>` with `T` decided
            Constraint::Trait(full) => match self.trait_index(full) {
                Some(t) if self.is_open_instance(t) => {
                    let (base, args) = self.traits[t].base.clone().expect("インスタンス");
                    let args: Vec<Ty> = args.iter().map(|a| a.put_params(pairs)).collect();
                    let i = self.trait_instance(base, args);
                    Constraint::Trait(self.traits[i].name.clone())
                }
                _ => c.clone(),
            },
            other => other.clone(),
        }
    }

    /// The type parameter `p` with only the constraints whose types are all decided by `map` (`A` has no default in
    /// `fn f<A, T: Mul<A, Output = T> = float>`: each call checks it).
    pub(in crate::compile) fn decided_bounds(
        &self,
        p: &TypeParam,
        map: &[(String, Ty)],
    ) -> TypeParam {
        let pairs: Vec<(&str, &Ty)> = map.iter().map(|(n, t)| (n.as_str(), t)).collect();
        let decided = |t: &Ty| !t.put_params(&pairs).contains_param();
        let mut p = p.clone();
        p.constraints.retain(|c| match c {
            Constraint::Op { rhs, output, .. } => {
                rhs.as_ref().is_none_or(&decided) && decided(output)
            }
            Constraint::Assoc { ty, .. } => decided(ty),
            Constraint::Trait(full) => self.trait_index(full).is_none_or(|t| {
                let base = self.traits[t].base.as_ref();
                base.is_none_or(|(_, args)| args.iter().all(&decided))
            }),
            _ => true,
        });
        p
    }

    /// The contents of a `struct` or `enum` type with its type arguments put in.
    pub(in crate::compile) fn kind_of(&self, ty: &Ty) -> Option<TypeKind> {
        let (Ty::Struct(n, args) | Ty::Enum(n, args)) = ty else {
            return None;
        };
        find_type(&self.types, n).map(|d| d.kind_with(args).into_owned())
    }
}
