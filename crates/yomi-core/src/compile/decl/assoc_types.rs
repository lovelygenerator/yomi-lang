//! Associated types of traits (`type Item;` in a trait, `type Item = int;` in its `impl`, `Self::Item` and `T::Item`).
//! They exist only while compiling: `T::Item` is a hidden type parameter of a `fn` whose `T` has the trait, decided
//! where the call is from the `impl` for the type given to `T`.

use crate::compile::decl::generic::{Bindings, bound, fresh, fresh_name, unify};
use crate::compile::*;

impl Compiler<'_> {
    /// Reads the bounds of the associated types of the traits of a module (`type Item: Display;`).
    pub(in crate::compile) fn resolve_assoc_types(&mut self, ast: &Module) {
        for d in &ast.traits {
            let Some(&t) = self.md().trait_map.get(&d.name) else {
                continue;
            };
            if self.traits[t].module != self.cur_mod || !self.traits[t].assoc_types.is_empty() {
                continue;
            }
            let mut out: Vec<(String, Vec<Constraint>)> = Vec::new();
            for a in &d.assoc_types {
                if out.iter().any(|(n, _)| *n == a.name) {
                    self.name_error(a.pos, DiagCode::DuplicateName, &a.name);
                    continue;
                }
                let outer = self.enter_type_params(core::slice::from_ref(&a.bounds), true);
                let bounds = core::mem::replace(&mut self.type_params, outer)
                    .into_iter()
                    .next()
                    .map(|p| p.constraints)
                    .unwrap_or_default();
                out.push((a.name.clone(), bounds));
            }
            self.traits[t].assoc_types = out;
        }
    }

    /// The trait among `t` and its supertraits that declares the associated type `name`.
    pub(in crate::compile) fn trait_with_assoc(&self, t: usize, name: &str) -> Option<usize> {
        if self.traits[t].assoc_types.iter().any(|(n, _)| n == name) {
            return Some(t);
        }
        let full = self.traits[t].name.clone();
        self.super_constraints(&full)
            .into_iter()
            .find_map(|c| match c {
                Constraint::Trait(s) => self
                    .trait_index(&s)
                    .filter(|&i| self.traits[i].assoc_types.iter().any(|(n, _)| n == name)),
                _ => None,
            })
    }

    /// The associated type `name` of the trait `t` for the type `ty`: the `impl`'s, with the type's arguments put in. For
    /// a type parameter `U`, the type parameter `U::name` (or the type that a constraint `U: Trait<name = T>` gives).
    pub(in crate::compile) fn assoc_of(&self, ty: &Ty, t: usize, name: &str) -> Option<Ty> {
        if let Ty::Dyn(d) = ty {
            return self.dyn_assoc(d, name);
        }
        if let Ty::Param(u) = ty {
            let hidden = format!("{u}::{name}");
            return Some(
                self.assoc_alias
                    .get(&hidden)
                    .cloned()
                    .unwrap_or_else(|| Ty::Param(hidden.into())),
            );
        }
        let t = self.trait_with_assoc(t, name)?;
        let key = crate::compile::decl::traits::type_key(ty)?;
        let ii = self.impl_for(t, &key)?;
        let im = &self.impls[ii];
        let found = im.assoc_types.get(name)?;
        let names: Vec<&str> = im.type_params.iter().map(|p| p.name.as_ref()).collect();
        let mut s = Bindings::default();
        if !unify(&fresh(&im.target, &names), ty, &mut s) {
            return None;
        }
        // (`type Out = B::Item`)
        let _ = self.bind_assoc(&im.type_params, &mut s);
        bound(&fresh(found, &names), &s).or_else(|| Some(found.clone()))
    }

    /// The associated type `name` of a type, from any trait it implements that has one (`Self::Item` in an `impl`).
    pub(in crate::compile) fn project_assoc(&self, ty: &Ty, name: &str) -> Option<Ty> {
        if let Ty::Dyn(d) = ty {
            return self.dyn_assoc(d, name);
        }
        let key = crate::compile::decl::traits::type_key(ty)?;
        let t = self
            .impls
            .iter()
            .find(|im| im.key == key && im.assoc_types.contains_key(name))?
            .trait_idx;
        self.assoc_of(ty, t, name)
    }

    /// The associated type `name` of a `dyn` type (`int` for `Item` of `dyn Bag<Item = int>`).
    fn dyn_assoc(&self, full: &str, name: &str) -> Option<Ty> {
        let t = self.trait_index(full)?;
        let (_, binds) = self.traits[t].bound.as_ref()?;
        binds
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, ty)| ty.clone())
    }

    /// Decides the hidden type parameters `X::Item` of a signature whose `X` is decided (by the name renamed with
    /// [`fresh`]). The types that disagree (the `impl`'s and the one decided otherwise already, by an argument of another
    /// type) if one was decided otherwise.
    pub(in crate::compile) fn bind_assoc(
        &self,
        tps: &[TypeParam],
        s: &mut Bindings,
    ) -> Result<(), (Ty, Ty)> {
        let mut out = Ok(());
        for tp in tps {
            let Some((owner, name)) = tp.name.rsplit_once("::") else {
                continue;
            };
            let Some(owner_ty) = s.get(&fresh_name(owner)).cloned() else {
                continue;
            };
            let Some(owner_ty) = bound(&owner_ty, s) else {
                continue;
            };
            let Some(op) = tps.iter().find(|p| *p.name == *owner) else {
                continue;
            };
            let t = op.constraints.iter().find_map(|c| match c {
                Constraint::Trait(full) => self
                    .trait_index(full)
                    .and_then(|i| self.trait_with_assoc(i, name)),
                _ => None,
            });
            let Some(t) = t else {
                continue;
            };
            let Some(v) = self.assoc_of(&owner_ty, t, name) else {
                continue;
            };
            let key = fresh_name(&tp.name);
            match s.get(&key).cloned() {
                Some(old) if !(unify(&Ty::Param(key.clone().into()), &v, s) || old == v) => {
                    if out.is_ok() {
                        out = Err((v, old));
                    }
                }
                Some(_) => {}
                None => {
                    s.insert(key, v);
                }
            }
        }
        out
    }

    /// The hidden type parameters `T::Item` for the type parameters `params` (those whose traits have associated types),
    /// and the types that constraints `T: Trait<Item = U>` give them. `bindings` are those constraints: (type parameter,
    /// trait, associated type, type as written).
    pub(in crate::compile) fn assoc_params(
        &mut self,
        params: &mut Vec<TypeParam>,
        bindings: Vec<(String, usize, String, TyName, Pos)>,
    ) {
        let n = params.len();
        // The bindings first: they are not type parameters
        let mut fixed: Vec<(String, Ty)> = Vec::new();
        if !bindings.is_empty() {
            let outer = core::mem::replace(&mut self.type_params, params.clone());
            for (p, t, name, ty, pos) in bindings {
                let Some(owner) = self.trait_with_assoc(t, &name) else {
                    self.error(
                        pos,
                        DiagCode::UnknownImplMethod,
                        vec![
                            ("trait", s(&self.trait_shown(&self.traits[t].name.clone()))),
                            ("name", s(&name)),
                        ],
                    );
                    continue;
                };
                let Some(ty) = self.ty_from_name(&ty) else {
                    continue;
                };
                let bounds = self.traits[owner]
                    .assoc_types
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, b)| b.clone())
                    .unwrap_or_default();
                let hidden = TypeParam {
                    name: format!("{p}::{name}").into(),
                    constraints: bounds,
                };
                self.check_bounds(&hidden, &ty, pos, &[]);
                let c = Constraint::Assoc {
                    trait_name: self.traits[owner].name.clone(),
                    name: name.clone(),
                    ty: ty.clone(),
                };
                if let Some(tp) = params.iter_mut().find(|q| *q.name == *p)
                    && !tp.constraints.contains(&c)
                {
                    tp.constraints.push(c);
                }
                fixed.push((format!("{p}::{name}"), ty));
            }
            self.type_params = outer;
        }
        // The hidden parameters' own associated types too (`T::Item::X` when `Item: Inner`), a few levels deep (a trait
        // whose associated type has the trait itself would go on forever)
        let mut i = 0;
        while i < params.len() {
            let owner = params[i].name.clone();
            i += 1;
            if i > n && owner.matches("::").count() >= MAX_PROJECTION_DEPTH {
                continue;
            }
            let traits: Vec<usize> = params[i - 1]
                .constraints
                .iter()
                .filter_map(|c| match c {
                    Constraint::Trait(full) => self.trait_index(full),
                    _ => None,
                })
                .collect();
            for t in traits {
                for (name, bounds) in self.traits[t].assoc_types.clone() {
                    let hidden = format!("{owner}::{name}");
                    self.assoc_alias.remove(&hidden);
                    if fixed.iter().any(|(h, _)| *h == hidden)
                        || params.iter().any(|q| *q.name == *hidden)
                    {
                        continue;
                    }
                    params.push(TypeParam {
                        name: hidden.into(),
                        constraints: bounds,
                    });
                }
            }
        }
        for (h, ty) in fixed {
            self.assoc_alias.insert(h, ty);
        }
    }
}

/// How many `::` a hidden type parameter of an associated type can have (`T::Item::X` has 2).
const MAX_PROJECTION_DEPTH: usize = 4;

/// The type parameters as written: without the hidden ones of associated types (`T::Item`), which come last.
pub(in crate::compile) fn written_params(tps: &[TypeParam]) -> &[TypeParam] {
    let n = tps
        .iter()
        .position(|p| p.name.contains("::"))
        .unwrap_or(tps.len());
    &tps[..n]
}
