//! Compilation: resolving type names and checking type declarations.

use crate::compile::*;

impl Compiler<'_> {
    /// Turns a type name into a type. Diagnostics are emitted here.
    pub(in crate::compile) fn ty_from_name(&mut self, t: &TyName) -> Option<Ty> {
        let ty = self.ty_rec(t)?;
        if self.types_ready && ty.depth_in(&self.types) > MAX_TYPE_DEPTH {
            self.error(
                t.pos,
                DiagCode::TooDeep,
                vec![("limit", DiagArg::Int(i64::from(MAX_TYPE_DEPTH)))],
            );
            return None;
        }
        Some(ty)
    }

    /// Turns a type name (`TyName`) into a type. If the number of type arguments or an undeclared name is wrong, emits a
    /// diagnostic and returns `None`.
    pub(in crate::compile) fn ty_rec(&mut self, t: &TyName) -> Option<Ty> {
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
        match t.name.as_str() {
            "int" | "float" | "fixed" | "bool" | "str" => {
                if !arity(self, 0) {
                    return None;
                }
                Some(match t.name.as_str() {
                    "int" => Ty::Int,
                    "float" => Ty::Float,
                    "fixed" => Ty::Fixed,
                    "bool" => Ty::Bool,
                    _ => Ty::Str,
                })
            }
            "list" | "Option" => {
                if !arity(self, 1) {
                    return None;
                }
                let inner = self.ty_rec(&t.args[0])?;
                Some(if t.name == "list" {
                    Ty::List(Box::new(inner))
                } else {
                    Ty::Option(Box::new(inner))
                })
            }
            "Result" => {
                if !arity(self, 2) {
                    return None;
                }
                let ok = self.ty_rec(&t.args[0]);
                let err = self.ty_rec(&t.args[1]);
                Some(Ty::Result(Box::new(ok?), Box::new(err?)))
            }
            "map" => {
                if !arity(self, 2) {
                    return None;
                }
                let key = self.ty_rec(&t.args[0]);
                let value = self.ty_rec(&t.args[1]);
                let (key, value) = (key?, value?);
                self.check_map_key(&key, t.args[0].pos)?;
                Some(Ty::Map(Box::new(key), Box::new(value)))
            }
            "Identity" => {
                if !arity(self, 0) {
                    return None;
                }
                Some(Ty::Identity)
            }
            // `fn(parameter types, ...) -> return type` (the parser made the return type the last argument)
            "fn" => {
                let (ret, params) = t.args.split_last()?;
                let params: Vec<Option<Ty>> = params.iter().map(|p| self.ty_rec(p)).collect();
                let ret = self.ty_rec(ret)?;
                Some(Ty::Fn(
                    params.into_iter().collect::<Option<Vec<_>>>()?,
                    Box::new(ret),
                ))
            }
            "dyn" => self.dyn_type(t.args.first()?),
            "" => {
                if !(crate::value::MIN_TUPLE..=crate::value::MAX_TUPLE).contains(&t.args.len()) {
                    self.error(
                        t.pos,
                        DiagCode::InvalidTuple,
                        vec![("len", DiagArg::Int(t.args.len() as i64))],
                    );
                    return None;
                }
                let elems: Vec<Option<Ty>> = t.args.iter().map(|a| self.ty_rec(a)).collect();
                Some(Ty::Tuple(elems.into_iter().collect::<Option<Vec<_>>>()?))
            }
            n if t.args.is_empty() && self.type_params.iter().any(|p| p.name == n) => {
                Some(Ty::Param(n.to_string()))
            }
            _ => {
                let idx = self.find_type_named(&t.name, t.pos)?;
                let params = self.types[idx as usize].params.clone();
                if !arity(self, params.len()) {
                    return None;
                }
                let args: Vec<Option<Ty>> = t.args.iter().map(|a| self.ty_rec(a)).collect();
                let mut ok = true;
                for (a, at) in args.iter().zip(&t.args) {
                    if let Some(a) = a
                        && a.contains_fn()
                    {
                        self.error(
                            at.pos,
                            DiagCode::FnNotSaveable,
                            vec![("type", s(&a.name())), ("what", s("field"))],
                        );
                        ok = false;
                    }
                }
                let args: Vec<Ty> = args.into_iter().collect::<Option<_>>()?;
                for (p, (a, at)) in params.iter().zip(args.iter().zip(&t.args)) {
                    ok &= self.check_bounds(p, a, at.pos);
                }
                if !ok {
                    return None;
                }
                let decl = &self.types[idx as usize];
                Some(match decl.kind {
                    TypeKind::Struct { .. } => Ty::Struct(decl.name.clone(), args),
                    TypeKind::Enum { .. } => Ty::Enum(decl.name.clone(), args),
                })
            }
        }
    }

    /// Checks that a type containing function types is not placed where it goes into saves (`what`). If it cannot be, emits a
    /// diagnostic and returns `None`.
    pub(in crate::compile) fn saveable(
        &mut self,
        ty: Option<Ty>,
        pos: Pos,
        what: &str,
    ) -> Option<Ty> {
        let ty = ty?;
        if ty.contains_fn() {
            self.error(
                pos,
                DiagCode::FnNotSaveable,
                vec![("type", s(&ty.name())), ("what", s(what))],
            );
            return None;
        }
        Some(ty)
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

    /// Finds the index into `types` from a type name (`TypeName` or `module.TypeName`). If not found, emits a diagnostic and
    /// returns `None`.
    pub(in crate::compile) fn find_type_named(&mut self, written: &str, pos: Pos) -> Option<u32> {
        let found = match written.rsplit_once("::") {
            None => self.md().type_map.get(written).copied(),
            Some((m, name)) => match self.resolve_target(m, pos)? {
                Target::Module(midx) if self.private_use(midx, name, pos) => return None,
                Target::Module(midx) => self.modules[midx].type_map.get(name).copied(),
                Target::Package => self.registry_type_index(m, name),
            },
        };
        if found.is_none() && !self.md().poisoned.contains(written) {
            self.name_error(pos, DiagCode::UnknownType, written);
        }
        found
    }

    /// The index into `types` of the registry type `namespace.TypeName`.
    pub(in crate::compile) fn registry_type_index(&self, ns: &str, name: &str) -> Option<u32> {
        let full = format!("{ns}::{name}");
        self.types[..self.registry_types]
            .iter()
            .position(|t| t.name == full)
            .map(|i| i as u32)
    }

    /// Registers the names of `struct`s and `enum`s (their contents are decided later). Returns the index into `types` for
    /// each declaration (`None` for declarations whose names collided).
    pub(in crate::compile) fn declare_type_names(&mut self, ast: &Module) -> Vec<Option<u32>> {
        let mut slots = Vec::new();
        for d in &ast.types {
            if self.declared_here(&d.name)
                || crate::syntax::keywords::is_builtin_type_name(&d.name)
                || crate::compile::expr::operators::is_operator_trait(&d.name)
            {
                self.name_error(d.pos, DiagCode::DuplicateName, &d.name);
                slots.push(None);
                continue;
            }
            let idx = self.types.len() as u32;
            let module = self.md().name.clone();
            let outer = self.enter_type_params(&d.type_params, true);
            let params = std::mem::replace(&mut self.type_params, outer);
            self.types.push(TypeDecl {
                name: format!("{module}::{}", d.name),
                params,
                kind: match d.kind {
                    TypeDeclKind::Struct(_) => TypeKind::Struct { fields: Vec::new() },
                    TypeDeclKind::Enum(_) => TypeKind::Enum {
                        variants: Vec::new(),
                    },
                },
            });
            self.md_mut().type_map.insert(d.name.clone(), idx);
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
            let outer = std::mem::replace(
                &mut self.type_params,
                self.types[idx as usize].params.clone(),
            );
            let mut decided = true;
            let kind = match &d.kind {
                TypeDeclKind::Struct(fields) => {
                    let mut out: Vec<(String, Ty)> = Vec::new();
                    for (name, pos, ty) in fields {
                        let resolved = self.ty_from_name(ty);
                        let resolved = self.saveable(resolved, ty.pos, "field");
                        decided &= resolved.is_some();
                        if out.iter().any(|(n, _)| n == name) {
                            self.name_error(*pos, DiagCode::DuplicateField, name);
                            continue;
                        }
                        // Fields whose type could not be decided are not used (a diagnostic was emitted)
                        out.push((name.clone(), resolved.unwrap_or(Ty::Int)));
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
                                let t = self.saveable(t, a.pos, "field");
                                decided &= t.is_some();
                                t.unwrap_or(Ty::Int)
                            })
                            .collect();
                        if out.iter().any(|o| o.name == v.name) {
                            self.name_error(v.pos, DiagCode::DuplicateName, &v.name);
                            continue;
                        }
                        out.push(VariantDecl {
                            name: v.name.clone(),
                            args,
                        });
                    }
                    TypeKind::Enum { variants: out }
                }
            };
            self.type_params = outer;
            let tys: Vec<&Ty> = match &kind {
                TypeKind::Struct { fields } => fields.iter().map(|(_, t)| t).collect(),
                TypeKind::Enum { variants } => variants.iter().flat_map(|v| &v.args).collect(),
            };
            // Only when every field type was decided (a wrong one might have used the parameter)
            if decided {
                for tp in &d.type_params {
                    if !tys.iter().any(|t| t.mentions_param(&tp.name)) {
                        self.name_error(tp.pos, DiagCode::UnusedTypeParam, &tp.name);
                    }
                }
            }
            self.types[idx as usize].kind = kind;
        }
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
        let index = |types: &[TypeDecl], name: &str| types.iter().position(|t| t.name == name);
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
                if !std::mem::replace(&mut seen[k], true) {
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
            match &decl.kind {
                TypeKind::Struct { fields } => {
                    fields.iter().for_each(|(_, t)| t.collect_uses(&mut tys))
                }
                TypeKind::Enum { variants } => variants
                    .iter()
                    .flat_map(|v| &v.args)
                    .for_each(|t| t.collect_uses(&mut tys)),
            }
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
                    if matches!(&dep, Ty::Struct(dn, _) | Ty::Enum(dn, _) if *dn == decl.name) {
                        *flag = true;
                    } else if !seen.contains(&dep) && seen.len() < 4096 {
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
        for (m, (ast, sl)) in asts.iter().zip(slots).enumerate() {
            self.cur_mod = m;
            for (d, slot) in ast.types.iter().zip(sl) {
                let Some(idx) = *slot else {
                    continue;
                };
                let ty = self.types[idx as usize].own_ty();
                if !recursive[idx as usize] && ty.depth_in(&self.types) > MAX_TYPE_DEPTH {
                    self.error(
                        d.pos,
                        DiagCode::TooDeep,
                        vec![("limit", DiagArg::Int(i64::from(MAX_TYPE_DEPTH)))],
                    );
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
                    self.registry_type_index(m, t)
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
        let never = Ty::Fn(Vec::new(), Box::new(Ty::Unit));
        let tys: Vec<(String, Ty)> = self
            .type_params
            .iter()
            .map(|p| {
                let t = if p.meets(c) { Ty::Int } else { never.clone() };
                (p.name.clone(), t)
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
            Constraint::Eq => !ty.contains_fn() && !self.reaches_dyn(ty),
            Constraint::Ord => match ty {
                // Tuples compare element by element from the front
                Ty::Tuple(ts) => ts.iter().all(|t| self.plain_meets(t, c)),
                _ => crate::compile::expr::lambda::is_orderable(ty) || self.implements(ty, "Ord"),
            },
            Constraint::Key => ty.is_key_in(&self.types) && !self.has_custom_eq(ty),
            Constraint::Trait(t) => self.implements(ty, t),
        }
    }

    /// Whether `ty` (which may contain the type parameters in scope) meets `c`.
    pub(in crate::compile) fn meets(&self, ty: &Ty, c: &Constraint) -> bool {
        match c {
            Constraint::Trait(t) => self.implements(ty, t),
            _ => self.plain_meets(&self.params_put(ty, c), c),
        }
    }

    pub(in crate::compile) fn constraint_error(
        &mut self,
        pos: Pos,
        name: &str,
        ty: &Ty,
        c: &Constraint,
    ) {
        let shown = match c {
            Constraint::Trait(t) => self.trait_shown(t),
            other => other.name().to_string(),
        };
        self.error(
            pos,
            DiagCode::ConstraintNotMet,
            vec![
                ("name", s(name)),
                ("type", s(&ty.name())),
                ("constraint", s(&shown)),
            ],
        );
    }

    /// Checks that `ty`, given to the type parameter `p`, meets its constraints (reports those it does not). While type
    /// declarations are being read, a check that needs them is left for later (and counts as met).
    pub(in crate::compile) fn check_bounds(&mut self, p: &TypeParam, ty: &Ty, pos: Pos) -> bool {
        let mut ok = true;
        for c in &p.constraints {
            let mut used = Vec::new();
            ty.collect_user(&mut used);
            if !self.types_ready && (!used.is_empty() || matches!(c, Constraint::Trait(_))) {
                self.pending_bounds.push((
                    self.cur_mod,
                    pos,
                    p.name.clone(),
                    ty.clone(),
                    c.clone(),
                    self.type_params.clone(),
                ));
                continue;
            }
            if !self.meets(ty, c) {
                self.constraint_error(pos, &p.name, ty, c);
                ok = false;
            }
        }
        ok
    }

    /// The contents of a `struct` or `enum` type with its type arguments put in.
    pub(in crate::compile) fn kind_of(&self, ty: &Ty) -> Option<TypeKind> {
        let (Ty::Struct(n, args) | Ty::Enum(n, args)) = ty else {
            return None;
        };
        find_type(&self.types, n).map(|d| d.kind_with(args).into_owned())
    }
}
