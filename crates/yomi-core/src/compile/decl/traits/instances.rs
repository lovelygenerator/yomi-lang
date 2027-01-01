//! Traits with type arguments (`From<int>`), one instance for each set of arguments.

use super::*;

/// The type parameters of the methods of a trait declaration: `Self` (constrained by the trait) and the trait's own.
pub(super) fn trait_type_params(d: &crate::syntax::ast::TraitDecl) -> Vec<TypeParamAst> {
    let mut out = vec![TypeParamAst {
        op_args: Vec::new(),
        trait_args: Vec::new(),
        name: "Self".to_string(),
        pos: d.pos,
        constraints: vec![(Constraint::Trait(d.name.clone()), d.pos)],
        default: None,
    }];
    out.extend(d.type_params.iter().map(|(n, p)| TypeParamAst {
        op_args: Vec::new(),
        trait_args: Vec::new(),
        name: n.clone(),
        pos: *p,
        constraints: Vec::new(),
        default: None,
    }));
    out
}

impl Compiler<'_> {
    /// Looks up a trait written with its type arguments (`Describe`, `Convert<int>`). A trait with type parameters gives
    /// the instance for the arguments. `report` is false when the same constraint is read again (only the first reading reports).
    pub(in crate::compile) fn resolve_trait_args(
        &mut self,
        written: &str,
        args: &[TyName],
        (pos, report): (Pos, bool),
    ) -> Option<usize> {
        let base = self.resolve_trait(written, pos)?;
        let params = self.traits[base].params.clone();
        if params.len() != args.len() {
            if report {
                let written =
                    crate::compile::delegate::seen_from(written).map_or(written, |(_, name)| name);
                self.arg_count_error(written, params.len(), args.len(), pos);
            }
            return None;
        }
        if params.is_empty() {
            return Some(base);
        }
        let tys: Vec<Ty> = args
            .iter()
            .map(|a| self.ty_from_name(a))
            .collect::<Option<Vec<_>>>()?;
        // A trait argument holding a type parameter (`C: Convert<T>`) names an instance whose calls go through hidden
        // function values
        if report && !tys.iter().any(Ty::contains_param) {
            let bounds = self.traits[base].param_bounds.clone();
            let map: Vec<(String, Ty)> = bounds
                .iter()
                .map(|b| b.name.to_string())
                .zip(tys.iter().cloned())
                .collect();
            for (b, ty) in bounds.iter().zip(&tys) {
                self.check_bounds(b, ty, pos, &map);
            }
        }
        Some(self.trait_instance(base, tys))
    }

    fn instance_name(&self, base: usize, args: &[Ty]) -> String {
        let names: Vec<String> = args.iter().map(Ty::name).collect();
        format!("{}<{}>", self.traits[base].name, names.join(", "))
    }

    /// The instance of the trait `base` for the type arguments `args`, if it has been made.
    pub(in crate::compile) fn instance_of(&self, base: usize, args: &[Ty]) -> Option<usize> {
        self.trait_index(&self.instance_name(base, args))
    }

    /// The instance of the trait `base` for the type arguments `args` (made on first use).
    pub(in crate::compile) fn trait_instance(&mut self, base: usize, args: Vec<Ty>) -> usize {
        if let Some(i) = self.instance_of(base, &args) {
            return i;
        }
        let name = self.instance_name(base, &args);
        let idx = self.traits.len();
        let b = &self.traits[base];
        let info = TraitInfo {
            name,
            module: b.module,
            methods: Vec::new(),
            dyn_ok: b.dyn_ok,
            assoc: b.assoc,
            params: Vec::new(),
            base: Some((base, args)),
            supers: Vec::new(),
            param_bounds: Vec::new(),
            bound: None,
            generic: b.generic,
            assoc_types: b.assoc_types.clone(),
        };
        self.traits.push(info);
        self.fill_instance_supers(idx);
        self.fill_instance(idx);
        idx
    }

    /// The methods of an instance: the trait's, with the type arguments put in (once the trait's methods are read).
    pub(super) fn fill_instance(&mut self, idx: usize) {
        let Some((base, args)) = self.traits[idx].base.clone() else {
            return;
        };
        if self.traits[base].methods.is_empty() || !self.traits[idx].methods.is_empty() {
            return;
        }
        let params = self.traits[base].params.clone();
        let (base_name, name) = (
            self.traits[base].name.clone(),
            self.traits[idx].name.clone(),
        );
        let map: Vec<(&str, &Ty)> = params.iter().map(String::as_str).zip(args.iter()).collect();
        let put = |t: &Ty| t.put_params(&map);
        // Each instance has its own copy of a default body, where the trait's methods are the instance's
        // An instance whose arguments hold type parameters is called only through hidden function values
        let open = args.iter().any(Ty::contains_param);
        let written: Vec<Option<u32>> = self.traits[base]
            .methods
            .iter()
            .map(|m| m.default.filter(|_| !open))
            .collect();
        let defaults: Vec<Option<u32>> = written
            .into_iter()
            .map(|w| {
                w.map(|written| {
                    let flat = self.fn_total + self.lambdas.len() as u32;
                    self.lambdas.push(None);
                    self.instance_defaults.push(InstanceDefault {
                        written,
                        flat,
                        instance: idx,
                        done: false,
                    });
                    flat
                })
            })
            .collect();
        let mut methods: Vec<TraitMethod> = self.traits[base]
            .methods
            .iter()
            .zip(defaults)
            .map(|(m, default)| {
                let mut sig = m.sig.clone();
                sig.params = sig.params.iter().map(|p| p.as_ref().map(put)).collect();
                if let RetTy::Ty(t) = &sig.ret {
                    sig.ret = RetTy::Ty(put(t));
                }
                sig.type_params
                    .retain(|tp| !params.iter().any(|p| **p == *tp.name));
                for tp in &mut sig.type_params {
                    for c in &mut tp.constraints {
                        if *c == Constraint::Trait(base_name.clone()) {
                            *c = Constraint::Trait(name.clone());
                        }
                    }
                    self.instance_supers_in(&base_name, &name, &mut tp.constraints);
                }
                TraitMethod {
                    name: m.name.clone(),
                    sig,
                    has_self: m.has_self,
                    default,
                    slot: 0,
                    is_const: m.is_const,
                }
            })
            .collect();
        for m in &mut methods {
            m.slot = self.trait_slots;
            self.trait_slots += 1;
        }
        self.traits[idx].methods = methods;
        self.decide_instance_dicts(idx);
    }
}

impl Compiler<'_> {
    /// The signature of the `fn` `f`: a script's `fn`, or a copy of a default body for an instance.
    pub(in crate::compile) fn fn_sig(&self, f: u32) -> Sig {
        if let Some(sig) = self.fn_sigs.get(f as usize) {
            return sig.clone();
        }
        let Some(d) = self.instance_defaults.iter().find(|d| d.flat == f) else {
            return Sig::default();
        };
        let Some((base, args)) = self.traits[d.instance].base.clone() else {
            return Sig::default();
        };
        let params = self.traits[base].params.clone();
        let map: Vec<(&str, &Ty)> = params.iter().map(String::as_str).zip(args.iter()).collect();
        let mut sig = self.fn_sigs[d.written as usize].clone();
        sig.params = sig
            .params
            .iter()
            .map(|p| p.as_ref().map(|t| t.put_params(&map)))
            .collect();
        if let RetTy::Ty(t) = &sig.ret {
            sig.ret = RetTy::Ty(t.put_params(&map));
        }
        sig.type_params
            .retain(|tp| !params.iter().any(|p| **p == *tp.name));
        let (from, to) = (
            Constraint::Trait(self.traits[base].name.clone()),
            Constraint::Trait(self.traits[d.instance].name.clone()),
        );
        let (base_name, name) = (
            self.traits[base].name.clone(),
            self.traits[d.instance].name.clone(),
        );
        for tp in &mut sig.type_params {
            for c in &mut tp.constraints {
                if *c == from {
                    *c = to.clone();
                }
            }
            self.instance_supers_in(&base_name, &name, &mut tp.constraints);
        }
        sig
    }

    /// In the constraints of a type parameter that has the instance `name` of the trait `base_name`, replaces the
    /// supertraits of the trait as written (`Named<T>`) with the instance's (`Named<int>`).
    fn instance_supers_in(&self, base_name: &str, name: &str, constraints: &mut Vec<Constraint>) {
        if !constraints.contains(&Constraint::Trait(name.to_string())) {
            return;
        }
        let written = self.super_constraints(base_name);
        let own = self.super_constraints(name);
        if written == own {
            return;
        }
        constraints.retain(|c| !written.contains(c) || own.contains(c));
        for c in own {
            if !constraints.contains(&c) {
                constraints.push(c);
            }
        }
    }

    /// Compiles the copies of default bodies made for the instances of traits with type parameters (more can be made while
    /// compiling them). Their diagnostics are those of the body as written, reported once.
    pub(in crate::compile) fn compile_instance_defaults(
        &mut self,
        asts: &[&Module],
        fn_base: &[usize],
    ) {
        while let Some(k) = self.instance_defaults.iter().position(|d| !d.done) {
            self.instance_defaults[k].done = true;
            let (written, flat, instance) = {
                let d = &self.instance_defaults[k];
                (d.written as usize, d.flat, d.instance)
            };
            let Some(m) = (0..asts.len())
                .rev()
                .find(|&m| fn_base[m] <= written && written - fn_base[m] < asts[m].fns.len())
            else {
                continue;
            };
            let Some((base, args)) = self.traits[instance].base.clone() else {
                continue;
            };
            let subst: Vec<(String, Ty)> =
                self.traits[base].params.iter().cloned().zip(args).collect();
            let outer_mod = core::mem::replace(&mut self.cur_mod, m);
            let outer_subst = core::mem::replace(&mut self.param_subst, subst);
            let (diags, unused) = (self.diags.len(), self.unused_vars.len());
            let code = self.local_fn_code(&asts[m].fns[written - fn_base[m]], flat);
            self.diags.truncate(diags);
            self.unused_vars.truncate(unused);
            self.param_subst = outer_subst;
            self.cur_mod = outer_mod;
            let slot = (flat - self.fn_total) as usize;
            self.lambdas[slot] = Some(code);
        }
    }

    /// The type put in for the type parameter `name` while compiling a copy of a default body for an instance.
    pub(in crate::compile) fn subst_of(&self, name: &str) -> Option<&Ty> {
        self.param_subst
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, t)| t)
    }
}
