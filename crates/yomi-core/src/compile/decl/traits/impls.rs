//! `impl` declarations: reading them, templates, and checking them against their traits.

use super::*;

/// Whether types put in for the type parameters can make `a` and `b` the same type (those of `a` are not those of `b`; that
/// one stands in several places is not looked at).
fn can_be_same(a: &Ty, b: &Ty) -> bool {
    match (a, b) {
        _ if a == b => true,
        (Ty::Param(_), _) | (_, Ty::Param(_)) => true,
        (Ty::List(a), Ty::List(b)) | (Ty::Option(a), Ty::Option(b)) => can_be_same(a, b),
        (Ty::Map(a, b), Ty::Map(c, d)) | (Ty::Result(a, b), Ty::Result(c, d)) => {
            can_be_same(a, c) && can_be_same(b, d)
        }
        (Ty::Tuple(a), Ty::Tuple(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| can_be_same(a, b))
        }
        (Ty::Struct(m, a), Ty::Struct(n, b)) | (Ty::Enum(m, a), Ty::Enum(n, b)) => {
            m == n && a.iter().zip(b.iter()).all(|(a, b)| can_be_same(a, b))
        }
        // (not looked into: said to be the same rather than missed)
        (Ty::Fn(..), Ty::Fn(..)) | (Ty::Label(..), Ty::Label(..)) => true,
        _ => false,
    }
}

impl Compiler<'_> {
    /// Registers the `impl`s of a module (which trait, for which type). Their methods are checked after the trait methods
    /// are read. Returns the index into `impls` for each `impl` (`None` if it was rejected).
    pub(in crate::compile) fn declare_impls(&mut self, ast: &Module) -> Vec<Option<usize>> {
        let mut out = Vec::new();
        for (i, d) in ast.impls.iter().enumerate() {
            if let Some(op) = crate::compile::expr::operators::OpTrait::from_name(&d.trait_name)
                && !self.hides_builtin_trait(&d.trait_name)
            {
                self.declare_op_impl(d, i, op);
                out.push(None);
                continue;
            }
            out.push(self.declare_impl(d));
        }
        out
    }

    fn declare_impl(&mut self, d: &ImplDecl) -> Option<usize> {
        let target_text = crate::syntax::canon::ty(&d.target);
        let trait_name = self.std_trait_alias(&d.trait_name);
        if matches!(trait_name, "Key" | "Serializable") && !self.hides_builtin_trait(trait_name) {
            self.error(
                d.target.pos,
                DiagCode::StructuralTraitImpl,
                vec![("type", s(&target_text))],
            );
            return None;
        }
        let mut template = None;
        let t = match trait_name {
            LERP if !self.hides_builtin_trait(LERP) => {
                let full = self.builtin_lerp(&d.trait_args, d.trait_pos, true)?;
                self.trait_index(full)?
            }
            "Eq" | "Ord" | DISPLAY | DEFAULT | ITERATOR
                if !self.hides_builtin_trait(trait_name) =>
            {
                self.trait_index(trait_name)?
            }
            _ => {
                let outer = self.enter_type_params(&d.type_params, false);
                let t = match self.template_args(d) {
                    Some(args) => {
                        template = Some(args);
                        self.resolve_trait(&d.trait_name, d.trait_pos)
                    }
                    None => {
                        self.resolve_trait_args(&d.trait_name, &d.trait_args, (d.trait_pos, true))
                    }
                };
                self.type_params = outer;
                t?
            }
        };
        let outer = self.enter_type_params(&d.type_params, true);
        let target = self.ty_from_name(&d.target);
        let type_params = core::mem::replace(&mut self.type_params, outer);
        let target = target?;
        let key = match &target {
            Ty::Struct(name, args) | Ty::Enum(name, args) => {
                let own: Vec<Ty> = written_params(&type_params)
                    .iter()
                    .map(|p| Ty::Param(p.name.clone()))
                    .collect();
                if args.is_empty() && !type_params.is_empty() {
                    for p in &d.type_params {
                        self.name_error(p.pos, DiagCode::UnusedTypeParam, &p.name);
                    }
                    return None;
                }
                if **args != *own {
                    let reason = if **name == *crate::value::ITER_TYPE {
                        "type"
                    } else {
                        "type_args"
                    };
                    self.error(
                        d.target.pos,
                        DiagCode::InvalidImplTarget,
                        vec![("type", s(&target_text)), ("reason", s(reason))],
                    );
                    return None;
                }
                type_key(&target)
            }
            // `impl<T> Trait for list<T>`: the `impl`'s type parameters, in order
            _ if let Some(args) = builtin_args(&target) => {
                let own: Vec<Ty> = written_params(&type_params)
                    .iter()
                    .map(|p| Ty::Param(p.name.clone()))
                    .collect();
                if args != own {
                    self.error(
                        d.target.pos,
                        DiagCode::InvalidImplTarget,
                        vec![("type", s(&target_text)), ("reason", s("type_args"))],
                    );
                    return None;
                }
                type_key(&target)
            }
            // A type that cannot have an `impl` is reported as that (below), not as unused type parameters
            _ if !type_params.is_empty() && type_key(&target).is_some() => {
                for p in &d.type_params {
                    self.name_error(p.pos, DiagCode::UnusedTypeParam, &p.name);
                }
                return None;
            }
            _ => type_key(&target),
        };
        let Some(key) = key else {
            self.error(
                d.target.pos,
                DiagCode::InvalidImplTarget,
                vec![("type", s(&target_text)), ("reason", s("type"))],
            );
            return None;
        };
        let own_type = matches!(&target, Ty::Struct(n, _) | Ty::Enum(n, _)
            if self.own_type(n) || self.own_package_type(n));
        // The REPL can implement any trait for any type (`spec/host/07-repl/`)
        if self.traits[t].module != self.cur_mod && !own_type && self.repl.is_none() {
            let shown = self.trait_shown(&self.traits[t].name.clone());
            self.error(
                d.pos,
                DiagCode::OrphanImpl,
                vec![("trait", s(&shown)), ("type", s(&target_text))],
            );
            return None;
        }
        if self.conflicts_with_from(t, &target) {
            let shown = self.trait_shown(&self.traits[t].name.clone());
            self.error(
                d.pos,
                DiagCode::ConflictingImpl,
                vec![("trait", s(&shown)), ("type", s(&target_text))],
            );
            return None;
        }
        let taken = match &template {
            Some(args) => self.overlaps_templates(t, &key, args),
            None => self.impl_index.contains_key(&(t, key.clone())),
        };
        if taken || self.overlaps_template(t, &key) {
            let shown = self.trait_shown(&self.traits[t].name.clone());
            self.error(
                d.pos,
                DiagCode::DuplicateImpl,
                vec![("trait", s(&shown)), ("type", s(&target_text))],
            );
            return None;
        }
        let assoc_types = self.impl_assoc_types(d, t, &type_params);
        let idx = self.impls.len();
        self.impl_index.entry((t, key.clone())).or_insert(idx);
        self.impls.push(ImplInfo {
            trait_idx: t,
            key,
            type_params,
            methods: HashMap::default(),
            target: target.clone(),
            assoc_types,
            trait_args: template,
        });
        let key = self.impls[idx].key.clone();
        let served = (0..self.traits.len()).any(|i| {
            self.traits[i].base.as_ref().is_some_and(|(b, args)| {
                *b == t
                    && self.impl_index.contains_key(&(i, key.clone()))
                    && self.template_fits(idx, args)
            })
        });
        if served {
            let shown = self.trait_shown(&self.traits[t].name.clone());
            self.error(
                d.pos,
                DiagCode::DuplicateImpl,
                vec![("trait", s(&shown)), ("type", s(&target_text))],
            );
        }
        Some(idx)
    }

    /// The trait arguments of an `impl` that hold its own type parameters (`impl<T> Convert<T> for Wrap<T>`), with the
    /// parameters entered. `None` for other `impl`s.
    fn template_args(&mut self, d: &ImplDecl) -> Option<Vec<Ty>> {
        if d.trait_args.is_empty() || d.type_params.is_empty() {
            return None;
        }
        let before = self.diags.len();
        let args: Option<Vec<Ty>> = d.trait_args.iter().map(|a| self.ty_from_name(a)).collect();
        self.diags.truncate(before);
        args.filter(|a| a.iter().any(Ty::contains_param))
    }

    /// Whether an `impl` of the instance or template `t` for `key` would serve the same values as one already declared
    /// (an instance's `impl` and a template of its trait that fits it).
    fn overlaps_template(&self, t: usize, key: &str) -> bool {
        match &self.traits[t].base {
            Some((b, args)) => self.template_for(*b, key, args).is_some(),
            // A template is checked against the instances' `impl`s once it is in the table (see `declare_impl`)
            None => false,
        }
    }

    /// The `impl` of the trait `t` for values of the kind `key`: its own, or a template of its base trait that fits the
    /// instance's arguments.
    pub(in crate::compile) fn impl_for(&self, t: usize, key: &str) -> Option<usize> {
        if let Some(&i) = self.impl_index.get(&(t, key.to_string())) {
            return Some(i);
        }
        let (b, args) = self.traits[t].base.as_ref()?;
        self.template_for(*b, key, args)
    }

    /// The template of the trait `base` for values of the kind `key` that serves the type arguments `args`.
    pub(in crate::compile) fn template_for(
        &self,
        base: usize,
        key: &str,
        args: &[Ty],
    ) -> Option<usize> {
        // (the first one is in the table; there are others only where one is)
        let &first = self.impl_index.get(&(base, key.to_string()))?;
        (first..self.impls.len()).find(|&i| {
            let im = &self.impls[i];
            im.trait_idx == base && im.key == key && self.template_fits(i, args)
        })
    }

    /// Whether a template of the trait `base` for the kind `key` already declared can serve an instance that one with the
    /// arguments `args` serves. (The `fn` is chosen by the instance and the kind of the value, so also when the types of
    /// the values differ: `C<list<int>>` is `C<T>` for `W<list<int>>` and `C<list<T>>` for `W<int>`.)
    fn overlaps_templates(&self, base: usize, key: &str, args: &[Ty]) -> bool {
        self.impls
            .iter()
            .filter(|im| im.trait_idx == base && im.key == key)
            .filter_map(|im| im.trait_args.as_ref())
            .any(|other| other.iter().zip(args).all(|(a, b)| can_be_same(a, b)))
    }

    /// Makes the instances that the templates for the kind of `ty` serve for it (`Convert<str>` for `Wrap<str>`), so that
    /// their methods can be found on its values.
    pub(in crate::compile) fn instantiate_templates(&mut self, ty: &Ty) {
        let Some(key) = type_key(ty) else {
            return;
        };
        let found: Vec<(usize, Vec<Ty>)> = self
            .impls
            .iter()
            .filter(|im| im.key == key)
            .filter_map(|im| {
                let targs = im.trait_args.as_ref()?;
                let names: Vec<&str> = im.type_params.iter().map(|p| p.name.as_ref()).collect();
                let mut s = HashMap::default();
                let fits = crate::compile::decl::generic::unify(
                    &crate::compile::decl::generic::fresh(&im.target, &names),
                    ty,
                    &mut s,
                );
                let args: Option<Vec<Ty>> = targs
                    .iter()
                    .map(|a| {
                        crate::compile::decl::generic::bound(
                            &crate::compile::decl::generic::fresh(a, &names),
                            &s,
                        )
                    })
                    .collect();
                fits.then_some(()).and(args).map(|a| (im.trait_idx, a))
            })
            .collect();
        for (base, args) in found {
            self.trait_instance(base, args);
        }
    }

    /// Whether `t` is an instance whose type arguments hold type parameters (`Convert<T>` in `C: Convert<T>`).
    pub(in crate::compile) fn is_open_instance(&self, t: usize) -> bool {
        self.traits[t]
            .base
            .as_ref()
            .is_some_and(|(_, args)| args.iter().any(Ty::contains_param))
    }

    /// The instance `t` (an open one) with the type parameters of `names` put in from `s` (by their fresh names).
    pub(in crate::compile) fn instance_with(
        &mut self,
        t: usize,
        names: &[&str],
        s: &crate::compile::decl::generic::Bindings,
    ) -> Option<usize> {
        let (base, args) = self.traits[t].base.clone()?;
        let args: Option<Vec<Ty>> = args
            .iter()
            .map(|a| {
                crate::compile::decl::generic::bound(
                    &crate::compile::decl::generic::fresh(a, names),
                    s,
                )
            })
            .collect();
        Some(self.trait_instance(base, args?))
    }

    /// Whether the template `impl` `i` serves the instance with the type arguments `args`.
    pub(in crate::compile) fn template_fits(&self, i: usize, args: &[Ty]) -> bool {
        let im = &self.impls[i];
        let Some(targs) = &im.trait_args else {
            return false;
        };
        let names: Vec<&str> = im.type_params.iter().map(|p| p.name.as_ref()).collect();
        let mut s = HashMap::default();
        targs.len() == args.len()
            && targs.iter().zip(args).all(|(p, a)| {
                crate::compile::decl::generic::unify(
                    &crate::compile::decl::generic::fresh(p, &names),
                    a,
                    &mut s,
                )
            })
    }

    /// The associated types an `impl` gives (`type Item = int;`). Those the trait does not declare are reported.
    fn impl_assoc_types(
        &mut self,
        d: &ImplDecl,
        t: usize,
        type_params: &[TypeParam],
    ) -> HashMap<String, Ty> {
        let mut out = HashMap::default();
        let outer = core::mem::replace(&mut self.type_params, type_params.to_vec());
        for (name, ty, pos) in &d.outputs {
            if !self.traits[t].assoc_types.iter().any(|(n, _)| n == name) {
                let shown = self.trait_shown(&self.traits[t].name.clone());
                self.error(
                    *pos,
                    DiagCode::UnknownImplMethod,
                    vec![("trait", s(&shown)), ("name", s(name))],
                );
                continue;
            }
            if out.contains_key(name) {
                self.name_error(*pos, DiagCode::DuplicateName, name);
                continue;
            }
            if let Some(ty) = self.ty_from_name(ty) {
                out.insert(name.clone(), ty);
            }
        }
        self.type_params = outer;
        out
    }

    /// Reads the methods of the traits of a module (after the `fn` signatures are decided). `fn_base` is the index of the
    /// module's first `fn`.
    pub(in crate::compile) fn resolve_trait_methods(&mut self, ast: &Module, fn_base: usize) {
        for d in &ast.traits {
            let Some(&t) = self.md().trait_map.get(&d.name) else {
                continue;
            };
            if !self.traits[t].methods.is_empty() || self.traits[t].module != self.cur_mod {
                continue;
            }
            let mut methods: Vec<TraitMethod> = Vec::new();
            for m in &d.methods {
                if methods.iter().any(|x| x.name == m.name) {
                    self.name_error(m.pos, DiagCode::DuplicateName, &m.name);
                    continue;
                }
                // A trait's `fn` cannot return `!` (`spec/language/03-items/01-functions.md` 3.1)
                if let Some(r) = m.ret.as_ref().filter(|r| r.name == "!") {
                    self.error(r.pos, DiagCode::MisplacedNeverType, vec![]);
                }
                let target = crate::syntax::ast::AttrTarget::Member(d.name.clone(), m.name.clone());
                if let Some(a) = self.item_attrs.get(&(self.cur_mod, target.clone()))
                    && !(a.requires.is_empty() && a.ensures.is_empty())
                {
                    let mut params: Vec<String> = Vec::new();
                    if m.has_self {
                        params.push("self".to_string());
                    }
                    params.extend(m.params.iter().map(|p| p.name.clone()));
                    let contract = crate::compile::contracts::UnitContract {
                        name: crate::base::ident::join(
                            &self.modules[self.cur_mod].name,
                            &format!("{}::{}", d.name, m.name),
                        ),
                        params,
                        requires: a.requires.clone(),
                        ensures: a.ensures.clone(),
                    };
                    self.trait_contracts.insert((t, m.name.clone()), contract);
                }
                let (sig, default) = match m.body {
                    Some(i) => {
                        let flat = (fn_base + i) as u32;
                        self.contract_targets
                            .insert(flat, (self.cur_mod, target.clone()));
                        (self.fn_sigs[flat as usize].clone(), Some(flat))
                    }
                    None => {
                        let mut params: Vec<Param> = m
                            .has_self
                            .then(|| Param {
                                name: "self".to_string(),
                                pos: m.pos,
                                mut_ref: m.self_mut,
                                mutable: m.self_mutable,
                                amp: None,
                                ty: TyName {
                                    name: "Self".to_string(),
                                    args: Vec::new(),
                                    pos: m.pos,
                                },
                                default: None,
                            })
                            .into_iter()
                            .collect();
                        params.extend(m.params.iter().cloned());
                        let decl = LabelDecl {
                            // A method's name, so that `Self` need not appear in the parameters
                            name: format!("{}.{}", d.name, m.name),
                            type_params: trait_type_params(d)
                                .into_iter()
                                .chain(m.type_params.iter().cloned())
                                .collect(),
                            params,
                            ret: m.ret.clone(),
                            yields: None,
                            body: Vec::new(),
                            pos: m.pos,
                            infix: None,
                            const_fn: None,
                        };
                        (self.signature(&decl), None)
                    }
                };
                methods.push(TraitMethod {
                    name: m.name.clone(),
                    sig,
                    has_self: m.has_self,
                    default,
                    slot: self.trait_slots,
                    is_const: m.is_const,
                });
                self.trait_slots += 1;
            }
            self.traits[t].methods = methods;
            let instances: Vec<usize> = (0..self.traits.len())
                .filter(|&i| self.traits[i].base.as_ref().is_some_and(|(b, _)| *b == t))
                .collect();
            for i in instances {
                self.fill_instance(i);
            }
        }
    }

    /// Checks the methods of the `impl`s of a module against their traits, and records which `fn` each method calls.
    pub(in crate::compile) fn check_impls(
        &mut self,
        ast: &Module,
        fn_base: usize,
        slots: &[Option<usize>],
    ) {
        for (d, slot) in ast.impls.iter().zip(slots) {
            if let Some((_, at)) = d.by {
                self.by_sites.insert((self.cur_mod, at));
            }
            let Some(ii) = *slot else {
                continue;
            };
            let t = self.impls[ii].trait_idx;
            let target_text = crate::syntax::canon::ty(&d.target);
            let trait_shown = self.trait_shown(&self.traits[t].name.clone());
            let target = self.impls[ii].target.clone();
            let outer =
                core::mem::replace(&mut self.type_params, self.impls[ii].type_params.clone());
            self.check_impl_supers(t, &target, d.pos, &target_text);
            // (with the type parameters in scope, and once every `impl Eq` is declared)
            if self.traits[t].name == "Ord" && !self.meets(&target, &Constraint::Eq) {
                self.constraint_error(d.pos, None, &target, &Constraint::Eq);
            }
            for (name, bounds) in self.traits[t].assoc_types.clone() {
                match self.impls[ii].assoc_types.get(&name).cloned() {
                    Some(ty) => {
                        let p = TypeParam {
                            name: format!("Self::{name}").into(),
                            constraints: bounds,
                        };
                        let at = d
                            .outputs
                            .iter()
                            .find(|(n, ..)| *n == name)
                            .map_or(d.pos, |(_, t, _)| t.pos);
                        self.check_bounds(&p, &ty, at, &[]);
                    }
                    None => self.error(
                        d.pos,
                        DiagCode::MissingImplMethod,
                        vec![
                            ("trait", s(&trait_shown)),
                            ("name", s(&name)),
                            ("type", s(&target_text)),
                        ],
                    ),
                }
            }
            self.type_params = outer;
            // Known only once the default values of the fields are declared
            if self.traits[t].name == DEFAULT && self.auto_default(&target) {
                self.error(
                    d.pos,
                    DiagCode::DuplicateImpl,
                    vec![("trait", s(&trait_shown)), ("type", s(&target_text))],
                );
            }
            let mut methods: HashMap<String, u32> = HashMap::default();
            for m in &d.methods {
                let Some(flat) = m.body.map(|i| (fn_base + i) as u32) else {
                    continue;
                };
                if methods.contains_key(&m.name) {
                    self.name_error(m.pos, DiagCode::DuplicateName, &m.name);
                    continue;
                }
                self.trait_impl_methods.insert(flat, (t, m.name.clone()));
                self.impl_targets.insert(flat, target.clone());
                if let Ty::Struct(n, _) | Ty::Enum(n, _) = &target {
                    self.trait_impl_self.insert(flat, n.to_string());
                }
                let Some(tm) = self.traits[t].methods.iter().find(|x| x.name == m.name) else {
                    self.error(
                        m.pos,
                        DiagCode::UnknownImplMethod,
                        vec![("trait", s(&trait_shown)), ("name", s(&m.name))],
                    );
                    continue;
                };
                // The method's own type parameters, named as the `impl` names them (by position)
                let tm_params = written_params(&tm.sig.type_params);
                let own_start = (1 + self.traits[t].params.len()).min(tm_params.len());
                let own_want = &tm_params[own_start..];
                let got_sig = &self.fn_sigs[flat as usize];
                let got_params = written_params(&got_sig.type_params);
                let own_got = &got_params[got_params.len().saturating_sub(own_want.len())..];
                // `Self::Item` is the `impl`'s associated type
                let assoc: Vec<(String, Ty)> = self.impls[ii]
                    .assoc_types
                    .iter()
                    .map(|(n, t)| (format!("Self::{n}"), t.clone()))
                    .collect();
                let renamed: Vec<Ty> = own_got.iter().map(|p| Ty::Param(p.name.clone())).collect();
                let mut map: Vec<(&str, &Ty)> = vec![("Self", &target)];
                // A template's trait arguments stand for the trait's type parameters
                let template = self.impls[ii].trait_args.clone().unwrap_or_default();
                map.extend(
                    self.traits[t]
                        .params
                        .iter()
                        .map(String::as_str)
                        .zip(&template),
                );
                map.extend(own_want.iter().map(|p| p.name.as_ref()).zip(&renamed));
                map.extend(assoc.iter().map(|(n, t)| (n.as_str(), t)));
                let own_count = got_params.len()
                    == written_params(&self.impls[ii].type_params).len() + own_want.len();
                let own_bounds = own_count
                    && own_got.iter().zip(own_want).all(|(g, w)| {
                        g.constraints.iter().all(|c| {
                            w.constraints.contains(c) || self.implied_by_super(&w.constraints, c)
                        })
                    });
                let map = &map[..];
                let skip = usize::from(tm.has_self);
                let want_params: Vec<Option<Ty>> = tm.sig.params[skip..]
                    .iter()
                    .map(|p| p.as_ref().map(|t| t.put_params(map)))
                    .collect();
                let want_ret = match &tm.sig.ret {
                    RetTy::Ty(t) => RetTy::Ty(t.put_params(map)),
                    other => other.clone(),
                };
                let (names, defaults) = (tm.sig.names.clone(), tm.sig.defaults.clone());
                let got = self.fn_sigs[flat as usize].clone();
                let same_ret = match (&want_ret, &got.ret) {
                    (RetTy::None, RetTy::None) => true,
                    (RetTy::Ty(a), RetTy::Ty(b)) => a == b,
                    // A type name that was not valid has been reported already
                    _ => matches!(want_ret, RetTy::Bad) || matches!(got.ret, RetTy::Bad),
                };
                let same_params = own_bounds
                    && m.is_const == tm.is_const
                    && m.has_self == tm.has_self
                    && got.params.len() == want_params.len() + skip
                    && (0..got.params.len()).all(|i| got.is_mut(i) == tm.sig.is_mut(i))
                    && got.params[skip..]
                        .iter()
                        .zip(&want_params)
                        .all(|(a, b)| a.is_none() || b.is_none() || a == b);
                // Without an associated type of the trait (reported), `Self::Item` cannot be compared
                let assoc_missing = self.traits[t]
                    .assoc_types
                    .iter()
                    .any(|(n, _)| !self.impls[ii].assoc_types.contains_key(n));
                if (!same_ret || !same_params) && !assoc_missing {
                    self.name_error(m.pos, DiagCode::ImplSignatureMismatch, &m.name);
                }
                // Callers name the arguments and use the defaults of the trait's declaration
                if names.len() == got.params.len() {
                    let sig = &mut self.fn_sigs[flat as usize];
                    sig.names = names;
                    sig.defaults = defaults;
                }
                methods.insert(m.name.clone(), flat);
            }
            let rest: Vec<(String, Option<u32>, bool)> = self.traits[t]
                .methods
                .iter()
                .filter(|tm| !methods.contains_key(&tm.name))
                .map(|tm| (tm.name.clone(), tm.default, tm.is_const))
                .collect();
            let template = self.impls[ii].trait_args.is_some();
            for (name, default, is_const) in rest {
                match default {
                    // A template calls the default bodies of the instance it serves
                    Some(_) if template => {}
                    Some(f) => {
                        methods.insert(name, f);
                    }
                    // With `by self.field`, the methods that can be passed on have been written for the `impl`
                    None => match &d.by {
                        Some((_, at)) => {
                            let reason = if is_const {
                                "const"
                            } else {
                                d.blocked
                                    .iter()
                                    .find(|(n, _)| *n == name)
                                    .map_or("other", |(_, r)| r)
                            };
                            self.error(
                                *at,
                                DiagCode::CannotDelegate,
                                vec![
                                    ("trait", s(&trait_shown)),
                                    ("name", s(&name)),
                                    ("reason", s(reason)),
                                ],
                            )
                        }
                        None => self.error(
                            d.pos,
                            DiagCode::MissingImplMethod,
                            vec![
                                ("trait", s(&trait_shown)),
                                ("name", s(&name)),
                                ("type", s(&target_text)),
                            ],
                        ),
                    },
                }
            }
            self.impls[ii].methods = methods;
        }
    }
}
