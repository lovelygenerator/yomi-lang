//! Compilation: traits (`trait`, `impl`) and calls of their methods. A method with a body is a `fn` of the module; a call
//! is a direct call when the receiver's type is known and has an implementation, and is chosen by the receiver's kind at
//! run time otherwise.

use crate::compile::decl::generic::fresh_name;
use crate::compile::*;

/// A trait declared by a script.
pub(in crate::compile) struct TraitInfo {
    /// `module.Trait`.
    pub(in crate::compile) name: String,
    pub(in crate::compile) module: usize,
    pub(in crate::compile) methods: Vec<TraitMethod>,
    /// Whether no method uses `Self` outside `self` (it can be `dyn`).
    pub(in crate::compile) dyn_ok: bool,
}

/// A method of a trait. The signature includes `self` (the type parameter `Self`, constrained by the trait).
pub(in crate::compile) struct TraitMethod {
    pub(in crate::compile) name: String,
    pub(in crate::compile) sig: Sig,
    /// The `fn` of the default body.
    pub(in crate::compile) default: Option<u32>,
    /// The index into `Program::trait_dispatch`.
    pub(in crate::compile) slot: u32,
}

/// An `impl Trait for Type`.
pub(in crate::compile) struct ImplInfo {
    pub(in crate::compile) trait_idx: usize,
    /// The kind of the values it applies to (see [`type_key`]).
    pub(in crate::compile) key: String,
    pub(in crate::compile) type_params: Vec<TypeParam>,
    /// The `fn` for each method of the trait (its own, or the trait's default body).
    pub(in crate::compile) methods: HashMap<String, u32>,
}

/// The kind of values of `ty` that implementations are chosen by (the same as [`crate::program::dispatch_key`] of its
/// values). `None` for types that cannot have implementations.
pub(in crate::compile) fn type_key(ty: &Ty) -> Option<String> {
    Some(match ty {
        Ty::Int => "int".to_string(),
        Ty::Float => "float".to_string(),
        Ty::Fixed => "fixed".to_string(),
        Ty::Bool => "bool".to_string(),
        Ty::Str => "str".to_string(),
        Ty::Identity => "Identity".to_string(),
        Ty::Struct(n, _) | Ty::Enum(n, _) => n.clone(),
        _ => return None,
    })
}

fn mentions_self(t: &TyName) -> bool {
    t.name == "Self" || t.args.iter().any(mentions_self)
}

/// The name of the built-in `enum` that `cmp` returns.
pub(in crate::compile) const ORDERING: &str = "Ordering";

impl Compiler<'_> {
    /// Adds the built-in traits `Eq` and `Ord` (their `impl`s are checked like those of other traits) and the `enum`
    /// `Ordering`. Called before the traits of the modules are declared.
    pub(in crate::compile) fn declare_builtin_traits(&mut self) {
        let ordering = Ty::Enum(ORDERING.to_string(), Vec::new());
        self.types.push(TypeDecl {
            name: ORDERING.to_string(),
            params: Vec::new(),
            kind: TypeKind::Enum {
                variants: ["Less", "Equal", "Greater"]
                    .iter()
                    .map(|v| VariantDecl {
                        name: (*v).to_string(),
                        args: Vec::new(),
                    })
                    .collect(),
            },
        });
        for (name, method, ret, base) in [
            ("Eq", "eq", Ty::Bool, Constraint::Eq),
            ("Ord", "cmp", ordering, Constraint::Ord),
        ] {
            let me = Ty::Param("Self".to_string());
            let sig = Sig {
                params: vec![Some(me.clone()), Some(me)],
                names: vec!["self".to_string(), "other".to_string()],
                defaults: vec![None, None],
                ret: RetTy::Ty(ret),
                type_params: vec![TypeParam {
                    name: "Self".to_string(),
                    constraints: vec![base],
                }],
                yields: None,
                muts: Vec::new(),
            };
            self.traits.push(TraitInfo {
                name: name.to_string(),
                module: usize::MAX,
                methods: vec![TraitMethod {
                    name: method.to_string(),
                    sig,
                    default: None,
                    slot: self.trait_slots,
                }],
                dyn_ok: false,
            });
            self.trait_slots += 1;
        }
    }

    /// Makes the built-in `Ordering` visible in the modules that do not declare a type of that name.
    pub(in crate::compile) fn show_ordering(&mut self) {
        let Some(idx) = self.types.iter().position(|t| t.name == ORDERING) else {
            return;
        };
        for m in &mut self.modules {
            m.type_map.entry(ORDERING.to_string()).or_insert(idx as u32);
        }
    }

    /// The `eq` and `cmp` of the kinds of values that implement `Eq` and `Ord`.
    pub(in crate::compile) fn builtin_impls(&self) -> (HashMap<String, u32>, HashMap<String, u32>) {
        let mut eq = HashMap::new();
        let mut ord = HashMap::new();
        for im in &self.impls {
            match self.traits[im.trait_idx].name.as_str() {
                "Eq" => eq.extend(im.methods.get("eq").map(|&f| (im.key.clone(), f))),
                "Ord" => ord.extend(im.methods.get("cmp").map(|&f| (im.key.clone(), f))),
                _ => {}
            }
        }
        (eq, ord)
    }

    /// Whether comparing values of `ty` can call an `eq` of a script (`ty` or a type inside it implements `Eq`).
    pub(in crate::compile) fn has_custom_eq(&self, ty: &Ty) -> bool {
        self.custom_eq_rec(ty, &mut Vec::new())
    }

    /// Whether a `dyn` value can be inside values of `ty` (also through the fields of `struct`s and `enum`s).
    pub(in crate::compile) fn reaches_dyn(&self, ty: &Ty) -> bool {
        self.inner_rec(ty, &mut Vec::new(), &|_, t| matches!(t, Ty::Dyn(_)))
    }

    fn custom_eq_rec(&self, ty: &Ty, seen: &mut Vec<Ty>) -> bool {
        self.inner_rec(ty, seen, &|this, t| match t {
            Ty::Struct(n, _) | Ty::Enum(n, _) => this
                .trait_index("Eq")
                .is_some_and(|eq| this.impl_index.contains_key(&(eq, n.clone()))),
            _ => false,
        })
    }

    /// Whether `hit` holds for `ty` or a type inside its values (through `list`, `map`, `Option`, `Result` and the fields
    /// of `struct`s and `enum`s).
    fn inner_rec(&self, ty: &Ty, seen: &mut Vec<Ty>, hit: &dyn Fn(&Self, &Ty) -> bool) -> bool {
        if hit(self, ty) {
            return true;
        }
        match ty {
            Ty::Struct(..) | Ty::Enum(..) => {
                if seen.contains(ty) {
                    return false;
                }
                seen.push(ty.clone());
                let inner: Vec<Ty> = match self.kind_of(ty) {
                    Some(TypeKind::Struct { fields }) => {
                        fields.into_iter().map(|(_, t)| t).collect()
                    }
                    Some(TypeKind::Enum { variants }) => {
                        variants.into_iter().flat_map(|v| v.args).collect()
                    }
                    None => Vec::new(),
                };
                inner.iter().any(|t| self.inner_rec(t, seen, hit))
            }
            Ty::List(t) | Ty::Option(t) => self.inner_rec(t, seen, hit),
            Ty::Map(k, v) | Ty::Result(k, v) => {
                self.inner_rec(k, seen, hit) || self.inner_rec(v, seen, hit)
            }
            Ty::Tuple(ts) => ts.iter().any(|t| self.inner_rec(t, seen, hit)),
            _ => false,
        }
    }

    /// `dyn Trait` written in a script.
    pub(in crate::compile) fn dyn_type(&mut self, inner: &TyName) -> Option<Ty> {
        if matches!(inner.name.as_str(), "Eq" | "Ord" | "Key")
            || crate::compile::expr::operators::is_operator_trait(&inner.name)
        {
            self.error(
                inner.pos,
                DiagCode::InvalidDyn,
                vec![("trait", s(&inner.name))],
            );
            return None;
        }
        let t = self.resolve_trait(&inner.name, inner.pos)?;
        if !self.traits[t].dyn_ok {
            self.error(
                inner.pos,
                DiagCode::InvalidDyn,
                vec![("trait", s(&inner.name))],
            );
            return None;
        }
        Some(Ty::Dyn(self.traits[t].name.clone()))
    }

    /// Registers the names of the traits of a module (their methods are read after the `fn` signatures).
    pub(in crate::compile) fn declare_trait_names(&mut self, ast: &Module) {
        for d in &ast.traits {
            if self.declared_here(&d.name)
                || self.md().trait_map.contains_key(&d.name)
                || crate::syntax::keywords::is_builtin_type_name(&d.name)
                || crate::compile::expr::operators::is_operator_trait(&d.name)
            {
                self.name_error(d.pos, DiagCode::DuplicateName, &d.name);
                continue;
            }
            let idx = self.traits.len();
            let name = format!("{}::{}", self.md().name, d.name);
            let dyn_ok = !d.methods.iter().any(|m| {
                m.params.iter().any(|p| mentions_self(&p.ty))
                    || m.ret.as_ref().is_some_and(mentions_self)
            });
            self.traits.push(TraitInfo {
                name,
                module: self.cur_mod,
                methods: Vec::new(),
                dyn_ok,
            });
            self.modules[self.cur_mod]
                .trait_map
                .insert(d.name.clone(), idx);
        }
    }

    /// Looks up a trait written in a script (`Trait` or `module.Trait`). Reports an unknown name.
    pub(in crate::compile) fn resolve_trait(&mut self, written: &str, pos: Pos) -> Option<usize> {
        let found = match written.rsplit_once("::") {
            None => self.md().trait_map.get(written).copied(),
            Some((m, name)) => match self.resolve_target(m, pos)? {
                Target::Module(midx) if self.private_use(midx, name, pos) => return None,
                Target::Module(midx) => self.modules[midx].trait_map.get(name).copied(),
                Target::Package => None,
            },
        };
        if found.is_none() && !self.md().poisoned.contains(written) {
            self.name_error(pos, DiagCode::UnknownType, written);
        }
        found
    }

    pub(in crate::compile) fn trait_index(&self, full: &str) -> Option<usize> {
        self.traits.iter().position(|t| t.name == full)
    }

    /// A trait's name for diagnostics (without the module when it is this module's).
    pub(in crate::compile) fn trait_shown(&self, full: &str) -> String {
        match full.rsplit_once("::") {
            Some((m, short)) if m == self.md().name => short.to_string(),
            _ => full.to_string(),
        }
    }

    /// Whether values of `ty` implement the trait `full` (a type parameter through its constraints).
    pub(in crate::compile) fn implements(&self, ty: &Ty, full: &str) -> bool {
        if let Ty::Param(n) = ty {
            let c = Constraint::Trait(full.to_string());
            return self.type_params.iter().any(|p| p.name == *n && p.meets(&c));
        }
        if let Ty::Dyn(t) = ty {
            return t == full;
        }
        let (Some(t), Some(key)) = (self.trait_index(full), type_key(ty)) else {
            return false;
        };
        let Some(&i) = self.impl_index.get(&(t, key)) else {
            return false;
        };
        let args = match ty {
            Ty::Struct(_, a) | Ty::Enum(_, a) => a.as_slice(),
            _ => &[],
        };
        self.impls[i]
            .type_params
            .iter()
            .zip(args)
            .all(|(p, a)| p.constraints.iter().all(|c| self.meets(a, c)))
    }

    /// Registers the `impl`s of a module (which trait, for which type). Their methods are checked after the trait methods
    /// are read. Returns the index into `impls` for each `impl` (`None` if it was rejected).
    pub(in crate::compile) fn declare_impls(&mut self, ast: &Module) -> Vec<Option<usize>> {
        let mut out = Vec::new();
        for (i, d) in ast.impls.iter().enumerate() {
            if let Some(op) = crate::compile::expr::operators::OpTrait::from_name(&d.trait_name) {
                self.declare_op_impl(d, i, op);
                out.push(None);
                continue;
            }
            if let Some((_, p)) = d.outputs.first() {
                self.error(*p, DiagCode::UnexpectedToken, vec![("found", s("type"))]);
            }
            if let Some(t) = &d.trait_arg {
                self.arg_count_error(&d.trait_name, 0, 1, t.pos);
            }
            out.push(self.declare_impl(d));
        }
        out
    }

    fn declare_impl(&mut self, d: &ImplDecl) -> Option<usize> {
        let target_text = crate::syntax::canon::ty(&d.target);
        if d.trait_name == "Key" {
            self.error(
                d.target.pos,
                DiagCode::InvalidImplTarget,
                vec![("type", s(&target_text))],
            );
            return None;
        }
        let t = match d.trait_name.as_str() {
            "Eq" | "Ord" => self.trait_index(&d.trait_name)?,
            _ => self.resolve_trait(&d.trait_name, d.trait_pos)?,
        };
        let outer = self.enter_type_params(&d.type_params, true);
        let target = self.ty_from_name(&d.target);
        let type_params = std::mem::replace(&mut self.type_params, outer);
        let target = target?;
        let key = match &target {
            Ty::Struct(_, args) | Ty::Enum(_, args) => {
                let own: Vec<Ty> = type_params
                    .iter()
                    .map(|p| Ty::Param(p.name.clone()))
                    .collect();
                if args.is_empty() && !type_params.is_empty() {
                    for p in &d.type_params {
                        self.name_error(p.pos, DiagCode::UnusedTypeParam, &p.name);
                    }
                    return None;
                }
                if *args != own {
                    self.error(
                        d.target.pos,
                        DiagCode::InvalidImplTarget,
                        vec![("type", s(&target_text))],
                    );
                    return None;
                }
                type_key(&target)
            }
            _ if !type_params.is_empty() => {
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
                vec![("type", s(&target_text))],
            );
            return None;
        };
        let own_type = matches!(&target, Ty::Struct(n, _) | Ty::Enum(n, _)
            if self.types.iter().skip(self.registry_types).any(|t| t.name == *n)
                && n.rsplit_once("::").is_some_and(|(m, _)| m == self.md().name));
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
        if self.traits[t].name == "Ord" && !self.meets(&target, &Constraint::Eq) {
            self.constraint_error(d.pos, "Self", &target, &Constraint::Eq);
            return None;
        }
        if self.impl_index.contains_key(&(t, key.clone())) {
            let shown = self.trait_shown(&self.traits[t].name.clone());
            self.error(
                d.pos,
                DiagCode::DuplicateImpl,
                vec![("trait", s(&shown)), ("type", s(&target_text))],
            );
            return None;
        }
        let idx = self.impls.len();
        self.impl_index.insert((t, key.clone()), idx);
        self.impls.push(ImplInfo {
            trait_idx: t,
            key,
            type_params,
            methods: HashMap::new(),
        });
        Some(idx)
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
                let (sig, default) = match m.body {
                    Some(i) => {
                        let flat = (fn_base + i) as u32;
                        (self.fn_sigs[flat as usize].clone(), Some(flat))
                    }
                    None => {
                        let mut params = vec![Param {
                            name: "self".to_string(),
                            pos: m.pos,
                            mut_ref: m.self_mut,
                            ty: TyName {
                                name: "Self".to_string(),
                                args: Vec::new(),
                                pos: m.pos,
                            },
                            default: None,
                        }];
                        params.extend(m.params.iter().cloned());
                        let decl = LabelDecl {
                            name: m.name.clone(),
                            type_params: vec![TypeParamAst {
                                name: "Self".to_string(),
                                pos: d.pos,
                                constraints: vec![(Constraint::Trait(d.name.clone()), d.pos)],
                            }],
                            params,
                            ret: m.ret.clone(),
                            yields: None,
                            body: Vec::new(),
                            pos: m.pos,
                            infix: None,
                        };
                        (self.signature(&decl), None)
                    }
                };
                methods.push(TraitMethod {
                    name: m.name.clone(),
                    sig,
                    default,
                    slot: self.trait_slots,
                });
                self.trait_slots += 1;
            }
            self.traits[t].methods = methods;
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
            let Some(ii) = *slot else {
                continue;
            };
            let t = self.impls[ii].trait_idx;
            let target_text = crate::syntax::canon::ty(&d.target);
            let trait_shown = self.trait_shown(&self.traits[t].name.clone());
            let target = {
                let outer =
                    std::mem::replace(&mut self.type_params, self.impls[ii].type_params.clone());
                let ty = self.ty_from_name(&d.target);
                self.type_params = outer;
                ty
            };
            let Some(target) = target else {
                continue;
            };
            let mut methods: HashMap<String, u32> = HashMap::new();
            for m in &d.methods {
                let Some(flat) = m.body.map(|i| (fn_base + i) as u32) else {
                    continue;
                };
                if methods.contains_key(&m.name) {
                    self.name_error(m.pos, DiagCode::DuplicateName, &m.name);
                    continue;
                }
                let Some(tm) = self.traits[t].methods.iter().find(|x| x.name == m.name) else {
                    self.error(
                        m.pos,
                        DiagCode::UnknownImplMethod,
                        vec![("trait", s(&trait_shown)), ("name", s(&m.name))],
                    );
                    continue;
                };
                let map = [("Self", &target)];
                let want_params: Vec<Option<Ty>> = tm.sig.params[1..]
                    .iter()
                    .map(|p| p.as_ref().map(|t| t.put_params(&map)))
                    .collect();
                let want_ret = match &tm.sig.ret {
                    RetTy::Ty(t) => RetTy::Ty(t.put_params(&map)),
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
                let same_params = got.params.len() == want_params.len() + 1
                    && (0..got.params.len()).all(|i| got.is_mut(i) == tm.sig.is_mut(i))
                    && got.params[1..]
                        .iter()
                        .zip(&want_params)
                        .all(|(a, b)| a.is_none() || b.is_none() || a == b);
                if !same_ret || !same_params {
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
            let rest: Vec<(String, Option<u32>)> = self.traits[t]
                .methods
                .iter()
                .filter(|tm| !methods.contains_key(&tm.name))
                .map(|tm| (tm.name.clone(), tm.default))
                .collect();
            for (name, default) in rest {
                match default {
                    Some(f) => {
                        methods.insert(name, f);
                    }
                    None => {
                        self.error(
                            d.pos,
                            DiagCode::MissingImplMethod,
                            vec![
                                ("trait", s(&trait_shown)),
                                ("name", s(&name)),
                                ("type", s(&target_text)),
                            ],
                        );
                    }
                }
            }
            self.impls[ii].methods = methods;
        }
    }

    /// For each `impl`, the type parameters with the traits they must implement (for checking `dyn` values from outside).
    pub(in crate::compile) fn dyn_impls(&self) -> crate::program::DynImpls {
        self.impls
            .iter()
            .map(|im| {
                let params = im
                    .type_params
                    .iter()
                    .map(|p| {
                        let ts = p
                            .constraints
                            .iter()
                            .filter_map(|c| match c {
                                Constraint::Trait(t) => Some(t.clone()),
                                _ => None,
                            })
                            .collect();
                        (p.name.clone(), ts)
                    })
                    .collect();
                (
                    (self.traits[im.trait_idx].name.clone(), im.key.clone()),
                    params,
                )
            })
            .collect()
    }

    /// For each method slot, the `fn` to call for each kind of value.
    pub(in crate::compile) fn trait_dispatch(&self) -> Vec<HashMap<String, u32>> {
        let mut out = vec![HashMap::new(); self.trait_slots as usize];
        for im in &self.impls {
            for tm in &self.traits[im.trait_idx].methods {
                if let Some(&f) = im.methods.get(&tm.name) {
                    out[tm.slot as usize].insert(im.key.clone(), f);
                }
            }
        }
        out
    }

    /// The traits whose methods `x.name()` can call: this module's and those of `use`d modules (the name used in the
    /// script, and the index).
    pub(in crate::compile) fn visible_traits(&self) -> Vec<(Option<String>, usize)> {
        let mut out: Vec<(Option<String>, usize)> = Vec::new();
        let mut own: Vec<(&String, &usize)> = self.md().trait_map.iter().collect();
        own.sort();
        out.extend(own.into_iter().map(|(_, &t)| (None, t)));
        let mut modules: Vec<(String, usize)> = self
            .md()
            .imports
            .iter()
            .map(|(n, &i)| (n.clone(), i))
            .collect();
        modules.sort();
        for (m, idx) in modules {
            let mut ts: Vec<(&String, &usize)> = self.modules[idx]
                .trait_map
                .iter()
                .filter(|(n, _)| self.repl.is_some() || !self.modules[idx].private.contains(*n))
                .collect();
            ts.sort();
            out.extend(ts.into_iter().map(|(_, &t)| (Some(m.clone()), t)));
        }
        out
    }

    /// A call of the method `method` of the trait `t`. `args` include the receiver first (not yet arranged).
    pub(in crate::compile) fn trait_call(
        &mut self,
        t: usize,
        method: usize,
        written: &str,
        args: &[Expr],
        pos: Pos,
        want_value: bool,
    ) -> Typed {
        if self.impure_use(pos, "fn") {
            self.discard_exprs(args);
            return self.failed();
        }
        let tm = &self.traits[t].methods[method];
        let (sig, slot, name) = (tm.sig.clone(), tm.slot, tm.name.clone());
        let arranged = self.arrange_args(written, args, &sig.specs(), pos);
        self.call_with_sig(sig, written, &arranged, pos, want_value, &|this, s, ids| {
            let direct = s
                .get(&fresh_name("Self"))
                .and_then(type_key)
                .and_then(|key| this.impl_index.get(&(t, key)))
                .and_then(|&i| this.impls[i].methods.get(&name).copied());
            match direct {
                Some(f) => ExprKind::CallFn { f, args: ids },
                None => ExprKind::CallTrait { slot, args: ids },
            }
        })
    }

    /// `Trait.method(x, …)` (a trait of this module) or `module.Trait.method(x, …)`. `None` if `scope` is not a trait.
    pub(in crate::compile) fn qualified_trait_call(
        &mut self,
        scope: (Option<&str>, &str),
        member: &str,
        args: &[Expr],
        pos: Pos,
    ) -> Option<Typed> {
        let t = match scope {
            (None, tr) => *self.md().trait_map.get(tr)?,
            (Some(m), tr) => {
                let midx = self.peek_module(m)?;
                let t = *self.modules[midx].trait_map.get(tr)?;
                if self.private_use(midx, tr, pos) {
                    self.discard_exprs(args);
                    return Some(self.failed());
                }
                t
            }
        };
        let written = match scope {
            (None, tr) => format!("{tr}::{member}"),
            (Some(m), tr) => format!("{m}::{tr}::{member}"),
        };
        let Some(method) = self.traits[t].methods.iter().position(|x| x.name == member) else {
            self.discard_exprs(args);
            self.name_error(pos, DiagCode::UnknownFunction, &written);
            return Some(self.failed());
        };
        Some(self.trait_call(t, method, &written, args, pos, true))
    }
}
