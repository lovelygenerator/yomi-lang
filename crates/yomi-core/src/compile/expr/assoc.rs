//! Compilation: calls of the associated `fn`s of traits (`Type::name(…)`, `T::name(…)`), and the built-in `Default`.

use super::*;
use crate::compile::decl::assoc_types::written_params;
use crate::compile::decl::generic::{Bindings, fresh, fresh_name, unify};
use crate::compile::decl::traits::{DEFAULT, type_key};
use crate::syntax::ast::{Lambda, LambdaParam};

/// The prefix of a [`TypeRef`] name that names a type by its full name (made by the compiler, never written).
pub(in crate::compile) const TYPE_BY_FULL_NAME: &str = "$type:";

/// The prefix of the local names of hidden function values (never written).
pub(in crate::compile) const DICT_PREFIX: &str = "$dict:";

/// The prefix of the call names in the bodies of hidden function values (an index into `pending_assoc`).
pub(in crate::compile) const ASSOC_CALL: &str = "$assoc:";

/// Where the hidden parameters of a trait method's own type parameters are kept in `dicts`: this plus the method's slot
/// (a call through the trait does not know which `fn` it reaches).
pub(in crate::compile) const TRAIT_DICTS: u32 = u32::MAX / 2;

/// A hidden parameter of a `fn`: the function value of the associated `fn` `method` of the trait `trait_idx` for the type
/// parameter `param`.
#[derive(Clone, Debug)]
pub(in crate::compile) struct DictSlot {
    param: String,
    trait_idx: usize,
    method: usize,
}

impl Compiler<'_> {
    /// The type that the head of `Type::name(…)` names, if it names one. A type without its type arguments takes them from
    /// the type expected where the call is (`hint`).
    fn assoc_head_ty(&mut self, head: &Expr, hint: Option<&Ty>) -> Option<Ty> {
        let same_kind = |t: Option<&Ty>, name: &str| match t {
            Some(t @ (Ty::Struct(n, _) | Ty::Enum(n, _))) if &n[..] == name => Some(t.clone()),
            _ => None,
        };
        if let Some(idx) = self.type_index_of(head) {
            let decl = &self.types[idx as usize];
            if let Some(t) = same_kind(hint, &decl.name) {
                return Some(t);
            }
            return Some(decl.ty_with(Shared::default()));
        }
        let Expr::Name(n, _) = head else {
            return None;
        };
        if self.var_exists(n) {
            return None;
        }
        if let Some(t) = self.subst_of(n) {
            return Some(t.clone());
        }
        if self.type_params.iter().any(|p| *p.name == *(*n)) {
            return Some(Ty::Param(n.clone().into()));
        }
        Some(match n.as_str() {
            "int" | "i64" => Ty::Int,
            "float" | "f64" => Ty::Float,
            "fixed" => Ty::Fixed,
            "bool" => Ty::Bool,
            "char" => Ty::Char,
            "str" => Ty::Str,
            "list" => match hint {
                Some(t @ Ty::List(_)) => t.clone(),
                _ => Ty::list(Ty::Unit),
            },
            "map" => match hint {
                Some(t @ Ty::Map(..)) => t.clone(),
                _ => Ty::map(Ty::Unit, Ty::Unit),
            },
            "Option" => match hint {
                Some(t @ Ty::Option(_)) => t.clone(),
                _ => Ty::option(Ty::Unit),
            },
            _ => return None,
        })
    }

    /// Whether `Type::name` is an associated `fn` of a trait of the type `idx` (a variant of that name comes first).
    pub(in crate::compile) fn assoc_fn_of(&self, idx: u32, name: &str) -> bool {
        let decl = &self.types[idx as usize];
        if let TypeKind::Enum { variants } = &decl.kind
            && variants.iter().any(|v| *v.name == *name)
        {
            return false;
        }
        let ty = decl.ty_with(Shared::default());
        !self.assoc_candidates(&ty, name).is_empty()
    }

    /// The traits with an associated `fn` `name` that `ty` implements (trait index, method index).
    fn assoc_candidates(&self, ty: &Ty, name: &str) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        if name == "default"
            && !self.hides_builtin_trait(DEFAULT)
            && let Some(t) = self.trait_index(DEFAULT)
        {
            found.push((t, 0));
        }
        for (_, t) in self.visible_traits() {
            if let Some(m) = self.traits[t]
                .methods
                .iter()
                .position(|x| x.name == name && !x.has_self)
            {
                found.push((t, m));
            }
        }
        found.retain(|(t, _)| self.implements(ty, &self.traits[*t].name));
        for &(t, _) in &found {
            self.mark_trait_import(t);
        }
        found
    }

    /// `Type::name(args)` as a call of an associated `fn` of a trait that the type implements. `None` if `head` is not a
    /// type or no such trait is visible.
    pub(in crate::compile) fn assoc_fn_call(
        &mut self,
        head: &Expr,
        name: &str,
        args: &[Expr],
        pos: Pos,
        want_value: bool,
    ) -> Option<Typed> {
        let hint = self.call_hint(pos);
        let ty = self.assoc_head_ty(head, hint.as_ref())?;
        self.instantiate_templates(&ty);
        let found = self.assoc_candidates(&ty, name);
        let &(t, method) = found.first()?;
        let written = format!("{}::{name}", crate::syntax::canon::expr(head));
        if let Some(from) = self.trait_from_candidates(&found, name, args) {
            return Some(self.trait_from_call(
                &ty,
                &found,
                from,
                &written,
                &args[0],
                (pos, want_value),
            ));
        }
        if found.len() > 1 {
            let candidates = found
                .iter()
                .map(|(t, _)| format!("{}::{name}", self.trait_shown(&self.traits[*t].name)))
                .collect();
            self.discard_exprs(args);
            self.error(
                pos,
                DiagCode::AmbiguousMethod,
                vec![
                    ("name", s(&written)),
                    ("candidates", DiagArg::List(candidates)),
                ],
            );
            return Some(self.failed());
        }
        Some(self.assoc_call_of(&ty, (t, method), &written, args, (pos, want_value)))
    }

    /// The type expected where the call at `pos` is.
    pub(in crate::compile) fn call_hint(&self, pos: Pos) -> Option<Ty> {
        self.call_hints
            .iter()
            .rev()
            .find(|(q, _)| *q == pos)
            .map(|(_, h)| h.clone())
    }

    /// A call of the associated `fn` `method` of the trait `t` for `ty`, which implements it.
    pub(in crate::compile) fn assoc_call_of(
        &mut self,
        ty: &Ty,
        (t, method): (usize, usize),
        written: &str,
        args: &[Expr],
        (pos, want_value): (Pos, bool),
    ) -> Typed {
        if let Ty::Param(p) = ty {
            return self.param_assoc_call(p, (t, method), written, args, (pos, want_value));
        }
        let tm = &self.traits[t].methods[method];
        let (name, default, sig) = (tm.name.clone(), tm.default, tm.sig.clone());
        let imp = type_key(ty).and_then(|key| self.impl_for(t, &key));
        let own = imp.and_then(|i| {
            let im = &self.impls[i];
            im.methods
                .get(&name)
                .copied()
                .or_else(|| im.trait_args.as_ref().and(default))
        });
        match own {
            // The trait's default body: `Self` is `ty`
            Some(f) if Some(f) == default => {
                let arranged = self.arrange_args(written, args, &sig.specs(), pos);
                let mut seed = HashMap::default();
                seed.insert(fresh_name("Self"), ty.clone());
                let sig = self.fn_sig(f);
                let seed = (seed, Some(f));
                self.call_with_sig_seeded(
                    sig,
                    written,
                    &arranged,
                    (pos, want_value),
                    seed,
                    &|_, _, ids| ExprKind::CallFn { f, args: ids },
                )
            }
            Some(f) => {
                // The `impl`'s type parameters are decided by the type it is called on, also when no argument has them
                // (`impl<T: Size> Size for Pair<T>`'s `fn size() -> int`)
                let mut seed = Bindings::default();
                if let Some(i) = imp {
                    let names: Vec<&str> = self.impls[i]
                        .type_params
                        .iter()
                        .map(|p| p.name.as_ref())
                        .collect();
                    let target = fresh(&self.impls[i].target, &names);
                    if !unify(&target, ty, &mut seed) {
                        seed.clear();
                    }
                }
                self.fn_call_checked(f, written, args, (pos, want_value), seed)
            }
            None => {
                if !args.is_empty() {
                    self.discard_exprs(args);
                    self.arg_count_error(written, 0, args.len(), pos);
                    return self.failed();
                }
                self.default_value(ty, pos)
            }
        }
    }

    /// The value of `ty::default()` (`ty` implements `Default`).
    pub(in crate::compile) fn default_value(&mut self, ty: &Ty, pos: Pos) -> Typed {
        let compiled =
            |(t, id): Typed| Expr::Compiled(t, crate::base::ops::PreparedExpr(id.raw()), pos);
        match ty {
            Ty::Param(p) => {
                let p = p.clone();
                let t = self
                    .trait_index(DEFAULT)
                    .expect("組み込みのトレイト Default は宣言してある");
                self.param_assoc_call(&p, (t, 0), &format!("{p}::default"), &[], (pos, true))
            }
            Ty::List(_) => self.expr_ir(&Expr::List(Vec::new(), pos), Some(ty)),
            Ty::Map(..) => self.expr_ir(&Expr::Map(Vec::new(), pos), Some(ty)),
            Ty::Option(_) => self.expr_ir(&Expr::None(pos), Some(ty)),
            Ty::Tuple(ts) => {
                let items: Vec<Expr> = ts
                    .iter()
                    .map(|t| {
                        let v = self.default_value(t, pos);
                        compiled(v)
                    })
                    .collect();
                self.expr_ir(&Expr::Tuple(items, pos), Some(ty))
            }
            Ty::Struct(n, _) | Ty::Enum(n, _) => {
                let t = self
                    .trait_index(DEFAULT)
                    .expect("組み込みのトレイト Default は宣言してある");
                let own = self
                    .impl_index
                    .get(&(t, n.to_string()))
                    .and_then(|&i| self.impls[i].methods.get("default").copied());
                if let Some(f) = own {
                    let written = format!("{}::default", ty.name());
                    return self.fn_call(f, &written, &[], (pos, true), None);
                }
                let lit = Expr::StructLit(
                    TypeRef {
                        module: None,
                        name: format!("{TYPE_BY_FULL_NAME}{n}"),
                        pos,
                    },
                    Vec::new(),
                    Some(Box::new(Expr::Default(Value::Unit, pos))),
                    pos,
                );
                let hint = matches!(ty, Ty::Struct(_, a) if !a.is_empty()).then_some(ty);
                self.expr_ir(&lit, hint)
            }
            _ => self.expr_ir(&Expr::Default(ty.default_in(&[]), pos), Some(ty)),
        }
    }

    /// `T::name(args)` for a type parameter `T` whose constraints include the trait `t`: a call of the hidden function value.
    fn param_assoc_call(
        &mut self,
        param: &str,
        (t, method): (usize, usize),
        written: &str,
        args: &[Expr],
        (pos, _want_value): (Pos, bool),
    ) -> Typed {
        let name = self.dict_local_name(param, t, method);
        if self.lookup(&name).is_none() && param == "Self" && self.lookup("self").is_some() {
            return self.assoc_call_by_self((t, method), written, args, pos);
        }
        if self.lookup(&name).is_none() {
            // Every body that can name `T` gets the hidden values of its constraints, so the type was not decided
            self.discard_exprs(args);
            self.error(pos, DiagCode::CannotInferType, Vec::new());
            return self.failed();
        }
        self.expr_ir(&Expr::Call(name, args.to_vec(), pos, Box::default()), None)
    }

    /// `Self::name(args)` in a method that takes `self`: the `fn` of the type of `self`, chosen at run time.
    fn assoc_call_by_self(
        &mut self,
        (t, method): (usize, usize),
        written: &str,
        args: &[Expr],
        pos: Pos,
    ) -> Typed {
        let recv = self.expr_ir(&Expr::Name("self".to_string(), pos), None).1;
        let tm = &self.traits[t].methods[method];
        let mut sig = tm.sig.clone();
        // `Self` and its associated types (`Self::Item`) are type parameters of the body
        let me = Ty::Param("Self".into());
        let map = [("Self", &me)];
        for p in sig.params.iter_mut().flatten() {
            *p = p.put_params(&map);
        }
        if let RetTy::Ty(r) = &mut sig.ret {
            *r = r.put_params(&map);
        }
        sig.type_params
            .retain(|p| &*p.name != "Self" && !p.name.starts_with("Self::"));
        let slot = self.self_dispatch_slot(t, method, pos);
        let arranged = self.arrange_args(written, args, &sig.specs(), pos);
        let seed = (HashMap::default(), None);
        self.call_with_sig_seeded(sig, written, &arranged, (pos, true), seed, &|_, _, ids| {
            let mut all = vec![recv];
            all.extend(ids);
            ExprKind::CallTrait {
                slot: slot | crate::program::BY_SELF,
                args: all,
            }
        })
    }

    /// The slot that chooses the `fn` of the associated `fn` `method` of `t` by the kind of `self`: for each `impl`, its
    /// own `fn` when it takes no hidden values, otherwise the hidden function value for its type.
    fn self_dispatch_slot(&mut self, t: usize, method: usize, pos: Pos) -> u32 {
        if let Some(&s) = self.self_slots.get(&(t, method)) {
            return s;
        }
        let slot = self.trait_slots;
        self.trait_slots += 1;
        self.self_slots.insert((t, method), slot);
        let name = self.traits[t].methods[method].name.clone();
        let mut table = HashMap::default();
        for ii in 0..self.impls.len() {
            if self.impls[ii].trait_idx != t {
                continue;
            }
            let (key, mut target) = (self.impls[ii].key.clone(), self.impls[ii].target.clone());
            // Type parameters that take no hidden values do not change the code: any type stands for them
            if self.own_param_slots(&self.impls[ii].type_params).is_empty() {
                let unit = Ty::Unit;
                let names: Vec<String> = self.impls[ii]
                    .type_params
                    .iter()
                    .map(|p| p.name.to_string())
                    .collect();
                let map: Vec<(&str, &Ty)> = names.iter().map(|n| (n.as_str(), &unit)).collect();
                target = target.put_params(&map);
            }
            let own = self.impls[ii].methods.get(&name).copied();
            // An `impl` without the `fn` uses the default body
            let own = own.or(self.traits[t].methods[method].default);
            let f = match own {
                Some(f) if !self.dicts.contains_key(&f) => Some(f),
                _ if !target.contains_param() => {
                    let d = DictSlot {
                        param: String::new(),
                        trait_idx: t,
                        method,
                    };
                    self.dict_arg(&target, &d, pos);
                    self.dict_fns
                        .get(&format!("{target:?}/{t}/{method}"))
                        .copied()
                }
                _ => None,
            };
            match f {
                Some(f) => {
                    table.insert(key, f);
                }
                // An `impl` whose `fn` takes tables is one of a trait whose default bodies get `Self`'s
                None => {
                    self.error(pos, DiagCode::CannotInferType, Vec::new());
                }
            }
        }
        self.self_dispatch.push((slot, table));
        slot
    }

    fn dict_local_name(&self, param: &str, t: usize, method: usize) -> String {
        let tr = &self.traits[t];
        format!(
            "{DICT_PREFIX}{param}:{}:{}",
            tr.name, tr.methods[method].name
        )
    }

    /// The type of the hidden function value of the associated `fn` `method` of `t` for `ty`.
    fn dict_ty(&self, ty: &Ty, t: usize, method: usize) -> (Vec<Ty>, Ty) {
        let sig = &self.traits[t].methods[method].sig;
        // `Self` and its associated types (`Self::Item`, `Self::Item::X`)
        let assoc: Vec<(&str, Ty)> = sig
            .type_params
            .iter()
            .filter_map(|p| {
                let mut names = p.name.strip_prefix("Self::")?.split("::");
                let first = self.assoc_of(ty, t, names.next()?)?;
                let found = names.try_fold(first, |ty, name| self.project_assoc(&ty, name))?;
                Some((&*p.name, found))
            })
            .collect();
        let map: Vec<(&str, &Ty)> = core::iter::once(("Self", ty))
            .chain(assoc.iter().map(|(name, ty)| (*name, ty)))
            .collect();
        let ps = sig
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let p = p.as_ref().map_or(Ty::Unit, |p| p.put_params(&map));
                if sig.is_mut(i) {
                    Ty::MutRef(Shared::new(p))
                } else {
                    p
                }
            })
            .collect();
        let ret = match &sig.ret {
            RetTy::Ty(r) => r.put_params(&map),
            _ => Ty::Unit,
        };
        (ps, ret)
    }

    /// Decides the hidden parameters of the `fn`s (after the traits and `impl`s are read). The methods that take `self` get
    /// none: they are chosen by the value at run time.
    pub(in crate::compile) fn decide_dicts(&mut self, asts: &[&Module], fn_base: &[usize]) {
        self.dicts.clear();
        self.table_traits = (0..self.impls.len())
            .filter(|&i| !self.own_param_slots(&self.impls[i].type_params).is_empty())
            .map(|i| self.impls[i].trait_idx)
            .collect();
        for (m, ast) in asts.iter().enumerate() {
            let assoc: HashSet<usize> = ast
                .traits
                .iter()
                .flat_map(|d| &d.methods)
                .chain(ast.impls.iter().flat_map(|d| &d.methods))
                .filter(|x| !x.has_self)
                .filter_map(|x| x.body)
                .collect();
            for (i, f) in ast.fns.iter().enumerate() {
                let flat = (fn_base[m] + i) as u32;
                let plain = !f.name.contains('.')
                    || self.inherent_self.contains_key(&flat)
                    || assoc.contains(&i);
                if !plain {
                    continue;
                }
                let Some(sig) = self.fn_sigs.get(flat as usize) else {
                    continue;
                };
                let mut slots = Vec::new();
                for tp in &sig.type_params {
                    for c in &tp.constraints {
                        let Constraint::Trait(full) = c else {
                            continue;
                        };
                        let Some(t) = self.trait_index(full) else {
                            continue;
                        };
                        let open = self.passes_methods(t);
                        for (mi, x) in self.traits[t].methods.iter().enumerate() {
                            if !x.has_self || open {
                                slots.push(DictSlot {
                                    param: tp.name.to_string(),
                                    trait_idx: t,
                                    method: mi,
                                });
                            }
                        }
                    }
                }
                if !slots.is_empty() {
                    self.dicts.insert(flat, slots);
                }
            }
        }
        self.decide_method_dicts();
    }

    /// The hidden parameters of the trait methods that take `self` and have type parameters of their own: the same for
    /// every `fn` of the method (each `impl`'s and the default body), as the call through the trait does not know which
    /// it reaches. They follow the trait's declaration; each `fn` names them with its own type parameters, by position.
    fn decide_method_dicts(&mut self) {
        let mut fns: Vec<(usize, usize, u32)> = Vec::new();
        for (t, tr) in self.traits.iter().enumerate() {
            for (mi, m) in tr.methods.iter().enumerate() {
                if let Some(f) = m.default.filter(|_| m.has_self) {
                    fns.push((t, mi, f));
                }
            }
        }
        for ii in &self.impls {
            for (mi, m) in self.traits[ii.trait_idx].methods.iter().enumerate() {
                if let Some(&f) = ii.methods.get(&m.name).filter(|_| m.has_self) {
                    fns.push((ii.trait_idx, mi, f));
                }
            }
        }
        for t in 0..self.traits.len() {
            for mi in 0..self.traits[t].methods.len() {
                let m = &self.traits[t].methods[mi];
                if !m.has_self {
                    continue;
                }
                let own = self.method_own_params(t, mi);
                let slots = self.own_param_slots(&written_params(&m.sig.type_params)[own..]);
                if !slots.is_empty() {
                    self.dicts.insert(TRAIT_DICTS + m.slot, slots);
                }
            }
        }
        fns.sort_unstable();
        fns.dedup();
        // The hidden values that come before the method's own: an `impl`'s for its type parameters, and in a default body
        // of a trait whose methods take tables, those of `Self`
        let mut before: HashMap<u32, Vec<DictSlot>> = HashMap::default();
        for ii in 0..self.impls.len() {
            let slots = self.own_param_slots(&self.impls[ii].type_params);
            if slots.is_empty() {
                continue;
            }
            for &(t, mi, f) in &fns {
                let im = &self.impls[ii];
                if t == im.trait_idx && im.methods.get(&self.traits[t].methods[mi].name) == Some(&f)
                {
                    before.insert(f, slots.clone());
                }
            }
        }
        for &(t, mi, f) in &fns {
            if self.traits[t].methods[mi].default != Some(f) {
                continue;
            }
            let mut slots = Vec::new();
            if self.passes_methods(t) {
                slots.extend((0..self.traits[t].methods.len()).map(|m| DictSlot {
                    param: "Self".to_string(),
                    trait_idx: t,
                    method: m,
                }));
            }
            // The body as written, with the trait's own type parameters, is only checked (each instance runs its copy)
            if self.traits[t].base.is_none() {
                let own = self.method_own_params(t, mi);
                let tps = written_params(&self.traits[t].methods[mi].sig.type_params);
                slots.extend(self.own_param_slots(&tps[1.min(own)..own]));
            }
            if !slots.is_empty() {
                before.insert(f, slots);
            }
        }
        for (t, mi, f) in fns {
            let own = self.method_own_params(t, mi);
            let want = written_params(&self.traits[t].methods[mi].sig.type_params).len() - own;
            let Some(sig) = self.fn_sigs.get(f as usize) else {
                continue;
            };
            let sig_params = written_params(&sig.type_params);
            let Some(start) = sig_params.len().checked_sub(want) else {
                continue;
            };
            let names: Vec<String> = sig_params[start..]
                .iter()
                .map(|p| p.name.to_string())
                .collect();
            let mut slots = self.own_param_slots(
                &written_params(&self.traits[t].methods[mi].sig.type_params)[own..],
            );
            let trait_names: Vec<String> =
                written_params(&self.traits[t].methods[mi].sig.type_params)[own..]
                    .iter()
                    .map(|p| p.name.to_string())
                    .collect();
            for d in &mut slots {
                if let Some(k) = trait_names.iter().position(|n| *n == d.param) {
                    d.param = names[k].clone();
                }
            }
            if let Some(mut first) = before.remove(&f) {
                first.append(&mut slots);
                slots = first;
            }
            if !slots.is_empty() {
                self.dicts.insert(f, slots);
            }
        }
    }

    /// Where the method's own type parameters start in its signature (after `Self` and the trait's own).
    pub(in crate::compile) fn method_own_params(&self, t: usize, method: usize) -> usize {
        let tr = &self.traits[t];
        (1 + tr.params.len()).min(written_params(&tr.methods[method].sig.type_params).len())
    }

    /// The hidden parameters for the associated `fn`s of the traits that constrain `params`.
    fn own_param_slots(&self, params: &[crate::value::TypeParam]) -> Vec<DictSlot> {
        let mut slots = Vec::new();
        for tp in params {
            for c in &tp.constraints {
                let Constraint::Trait(full) = c else {
                    continue;
                };
                let Some(t) = self.trait_index(full) else {
                    continue;
                };
                let open = self.passes_methods(t);
                for (mi, x) in self.traits[t].methods.iter().enumerate() {
                    if !x.has_self || open {
                        slots.push(DictSlot {
                            param: tp.name.to_string(),
                            trait_idx: t,
                            method: mi,
                        });
                    }
                }
            }
        }
        slots
    }

    /// The hidden parameters of the `fn` `flat` as local variables (name, type).
    pub(in crate::compile) fn dict_locals(&self, flat: u32) -> Vec<(String, Ty)> {
        self.dicts.get(&flat).map_or_else(Vec::new, |slots| {
            slots
                .iter()
                .map(|d| {
                    let (ps, r) =
                        self.dict_ty(&Ty::Param(d.param.clone().into()), d.trait_idx, d.method);
                    (
                        self.dict_local_name(&d.param, d.trait_idx, d.method),
                        Ty::Fn(ps.into(), Shared::new(r)),
                    )
                })
                .collect()
        })
    }

    /// The hidden arguments of a call of the `fn` `flat`, for the decided type parameters `s`.
    pub(in crate::compile) fn dict_args(
        &mut self,
        flat: u32,
        s: &crate::compile::decl::generic::Bindings,
        pos: Pos,
    ) -> Vec<ExprId> {
        let slots = self.dicts.get(&flat).cloned().unwrap_or_default();
        let sig = self.fn_sig(flat);
        let names: Vec<&str> = sig.type_params.iter().map(|p| p.name.as_ref()).collect();
        slots
            .iter()
            .map(|d| {
                let ty = crate::compile::decl::generic::bound(
                    &Ty::Param(fresh_name(&d.param).into()),
                    s,
                );
                let mut d = d.clone();
                if self.is_open_instance(d.trait_idx) {
                    match self.instance_with(d.trait_idx, &names, s) {
                        Some(t) => d.trait_idx = t,
                        // Reported as a type that cannot be inferred
                        None => return self.node(ExprKind::Const(Value::Unit), pos.line),
                    }
                }
                let d = &d;
                match ty {
                    Some(ty) => self.dict_arg(&ty, d, pos),
                    // Reported as a type that cannot be inferred
                    None => self.node(ExprKind::Const(Value::Unit), pos.line),
                }
            })
            .collect()
    }

    fn dict_arg(&mut self, ty: &Ty, d: &DictSlot, pos: Pos) -> ExprId {
        let full = self.traits[d.trait_idx].name.clone();
        if !self.implements(ty, &full) {
            // Reported as a constraint not met
            return self.node(ExprKind::Const(Value::Unit), pos.line);
        }
        if let Ty::Param(u) = ty {
            let name = self.dict_local_name(u, d.trait_idx, d.method);
            if self.lookup(&name).is_some() {
                return self.expr_ir(&Expr::Name(name, pos), None).1;
            }
            self.error(pos, DiagCode::CannotInferType, Vec::new());
            return self.node(ExprKind::Const(Value::Unit), pos.line);
        }
        let key = format!("{ty:?}/{}/{}", d.trait_idx, d.method);
        if let Some(&f) = self.dict_fns.get(&key) {
            let v = Value::Fn(Shared::new(crate::value::FnValue {
                f,
                captures: Box::new([]),
            }));
            return self.node(ExprKind::Const(v), pos.line);
        }
        // A table that needs itself (not made by the calls that type parameters allow)
        if self.dicts_making.contains(&key) {
            self.error(pos, DiagCode::CannotInferType, Vec::new());
            return self.node(ExprKind::Const(Value::Unit), pos.line);
        }
        let plain = !ty.contains_param();
        if plain {
            self.dict_fns
                .insert(key.clone(), self.fn_total + self.lambdas.len() as u32);
            self.lambda_no_dicts = true;
        } else {
            self.dicts_making.push(key);
        }
        let (ps, ret) = self.dict_ty(ty, d.trait_idx, d.method);
        let k = self.pending_assoc.len();
        self.pending_assoc
            .push((ty.clone(), (d.trait_idx, d.method)));
        let params: Vec<LambdaParam> = (0..ps.len())
            .map(|i| LambdaParam {
                name: format!("$a{i}"),
                pos,
                mutable: None,
                ty: None,
                pat: None,
            })
            .collect();
        let args = ps
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let a = Expr::Name(format!("$a{i}"), pos);
                match p {
                    Ty::MutRef(_) => Expr::MutRef(Box::new(a), pos),
                    _ => a,
                }
            })
            .collect();
        let lam = Lambda {
            params,
            ret: None,
            body: Expr::Call(format!("{ASSOC_CALL}{k}"), args, pos, Box::default()),
            pos,
        };
        let f = self.lambdas.len();
        let id = self.lambda_expr(&lam, Some(&ps), Some(&ret)).1;
        // Named in saves by what it calls, not by the order the compiler made it in
        let what = format!(
            "{}#{}:{}/{}",
            crate::program::HIDDEN_ASSOC_NAME,
            ty.name(),
            self.traits[d.trait_idx].name,
            self.traits[d.trait_idx].methods[d.method].name
        );
        let site = if plain {
            what
        } else {
            let unit = self.unit.as_ref().map_or("", |(n, _)| n.as_str());
            let base = format!(
                "{}{what}",
                crate::base::ident::join(&self.modules[self.cur_mod].name, unit)
            );
            let n = self.lambda_sites.entry(base.clone()).or_insert(0);
            let site = format!("{base}:{n}");
            *n += 1;
            site
        };
        if let Some(Some(code)) = self.lambdas.get_mut(f) {
            code.name = crate::program::HIDDEN_ASSOC_NAME.to_string();
            if code.site.is_some() {
                code.site = Some(site);
            }
        }
        self.lambda_no_dicts = false;
        if !plain {
            self.dicts_making.pop();
        }
        id
    }

    /// Whether a constraint of the trait `t` passes all its methods as hidden function values: an open instance
    /// (`C: Convert<T>`), or a trait with an `impl` that needs them (see `table_traits`).
    pub(in crate::compile) fn passes_methods(&self, t: usize) -> bool {
        self.is_open_instance(t)
            || self.table_traits.contains(&t)
            || self.traits[t]
                .base
                .as_ref()
                .is_some_and(|(b, _)| self.table_traits.contains(b))
    }

    /// The trait `full` when its `dyn` values carry a table of the methods (see `table_traits`).
    pub(in crate::compile) fn table_dyn(&self, full: &str) -> Option<usize> {
        let mut t = self.trait_index(full)?;
        // `dyn Bag<Item = int>` has the table of `Bag`
        if let Some((of, _)) = &self.traits[t].bound {
            t = *of;
        }
        let base = self.traits[t].base.as_ref().map_or(t, |(b, _)| *b);
        self.table_traits.contains(&base).then_some(t)
    }

    /// A `dyn` value of a trait whose methods take tables: the value and one function value per method, each calling
    /// the method of `ty` with its tables (a vtable).
    pub(in crate::compile) fn dyn_with_table(
        &mut self,
        ty: &Ty,
        t: usize,
        value: ExprId,
        pos: Pos,
    ) -> ExprId {
        let mut items = Vec::new();
        for method in 0..self.traits[t].methods.len() {
            let d = DictSlot {
                param: String::new(),
                trait_idx: t,
                method,
            };
            items.push(self.dict_arg(ty, &d, pos));
        }
        let table = self.node(ExprKind::List(items), pos.line);
        let ty = self
            .types
            .iter()
            .position(|d| &*d.name == crate::value::DYN_TABLE_TYPE)
            .expect("the built-in type of dyn values with a table") as u32;
        self.node(
            ExprKind::Struct {
                ty,
                order: vec![0, 1],
                fields: vec![value, table],
                base: None,
            },
            pos.line,
        )
    }

    /// `recv.name(args)` for a receiver of the type parameter `param` constrained by the open instance `t`
    /// (`C: Convert<T>`): a call of the hidden function value. `args` include the receiver first.
    pub(in crate::compile) fn open_method_call(
        &mut self,
        param: &str,
        (t, method): (usize, usize),
        args: &[Expr],
        pos: Pos,
    ) -> Option<Typed> {
        let name = self.dict_local_name(param, t, method);
        self.lookup(&name)?;
        Some(self.expr_ir(&Expr::Call(name, args.to_vec(), pos, Box::default()), None))
    }

    /// `$assoc:index(args)`: the body of a hidden function value.
    pub(in crate::compile) fn hidden_assoc_call(
        &mut self,
        name: &str,
        args: &[Expr],
        pos: Pos,
    ) -> Typed {
        let k: usize = name[ASSOC_CALL.len()..]
            .parse()
            .expect("隠れた関数の値の番号");
        let (ty, tm) = self.pending_assoc[k].clone();
        let written = format!("{}::{}", ty.name(), self.traits[tm.0].methods[tm.1].name);
        self.assoc_call_of(&ty, tm, &written, args, (pos, true))
    }

    /// The built-in `From` when every candidate of `Type::from(x)` is one of its instances (chosen by the type of `x`).
    fn trait_from_candidates(
        &self,
        found: &[(usize, usize)],
        name: &str,
        args: &[Expr],
    ) -> Option<usize> {
        let from = crate::compile::decl::traits::FROM;
        if name != "from" || args.len() != 1 || self.hides_builtin_trait(from) {
            return None;
        }
        let idx = self.trait_index(from)?;
        found
            .iter()
            .all(|(t, _)| {
                self.traits[*t]
                    .base
                    .as_ref()
                    .is_some_and(|(b, _)| *b == idx)
            })
            .then_some(idx)
    }

    /// `Type::from(x)`: the `impl From<X> for Type` of the type of `x`, or `x` itself when it is `Type` (every type is
    /// `From` itself).
    fn trait_from_call(
        &mut self,
        ty: &Ty,
        found: &[(usize, usize)],
        from: usize,
        written: &str,
        arg: &Expr,
        (pos, want_value): (Pos, bool),
    ) -> Typed {
        let (got, id) = self.expr_ir(arg, None);
        let Some(got) = got else {
            return self.failed();
        };
        if got == *ty {
            return (Some(got), id);
        }
        let pick = found.iter().copied().find(|(t, _)| {
            self.traits[*t]
                .base
                .as_ref()
                .is_some_and(|(b, a)| *b == from && a.first() == Some(&got))
        });
        let Some(pick) = pick else {
            let c = Constraint::Trait(format!(
                "{}<{}>",
                crate::compile::decl::traits::FROM,
                got.name()
            ));
            self.constraint_error(pos, None, ty, &c);
            return self.failed();
        };
        let compiled = Expr::Compiled(
            Some(got),
            crate::base::ops::PreparedExpr(id.raw()),
            arg.pos(),
        );
        self.assoc_call_of(
            ty,
            pick,
            written,
            core::slice::from_ref(&compiled),
            (pos, want_value),
        )
    }
}
