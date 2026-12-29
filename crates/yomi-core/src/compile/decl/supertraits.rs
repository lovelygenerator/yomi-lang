//! Supertraits (`trait Shape: Display + Named`): a type that implements a trait also implements its supertraits, and a
//! type parameter or `dyn` value of the trait can use their methods (`spec/language/03-items/06-traits.md`).

use super::traits::DISPLAY;
use crate::compile::*;

/// The name the supertraits of a trait are read under (not `Self`, whose trait arguments are those of the trait itself).
const SUPER_SELF: &str = "$Self";

impl Compiler<'_> {
    /// Reads the supertraits of the traits of a module (after the type names are declared).
    pub(in crate::compile) fn resolve_supertraits(&mut self, ast: &Module) {
        for d in &ast.traits {
            let Some(&t) = self.md().trait_map.get(&d.name) else {
                continue;
            };
            if self.traits[t].module != self.cur_mod
                || d.bounds.iter().all(|b| b.constraints.is_empty())
            {
                continue;
            }
            let outer = self.enter_type_params(&d.bounds, false);
            self.traits[t].param_bounds = core::mem::replace(&mut self.type_params, outer);
        }
        for d in &ast.traits {
            let Some(tp) = &d.supers else {
                continue;
            };
            let Some(&t) = self.md().trait_map.get(&d.name) else {
                continue;
            };
            if self.traits[t].module != self.cur_mod || !self.traits[t].supers.is_empty() {
                continue;
            }
            // The trait's own type parameters can be the arguments of a supertrait (`trait Loud<T>: Named<T>`)
            let own: Vec<TypeParam> = self.traits[t]
                .params
                .iter()
                .map(|p| {
                    self.traits[t]
                        .param_bounds
                        .iter()
                        .find(|b| *b.name == **p)
                        .cloned()
                        .unwrap_or_else(|| TypeParam::new(p.as_str(), Vec::new()))
                })
                .collect();
            let before = core::mem::replace(&mut self.type_params, own);
            // Read as an ordinary type parameter, so that the supertraits keep their type arguments
            let mut tp = tp.clone();
            tp.name = SUPER_SELF.to_string();
            let outer = self.enter_type_params(core::slice::from_ref(&tp), true);
            let supers = core::mem::replace(&mut self.type_params, outer)
                .into_iter()
                .next()
                .map(|p| p.constraints)
                .unwrap_or_default();
            self.type_params = before;
            self.traits[t].supers = supers;
        }
        // Instances made before the supertraits were read get theirs now
        for i in 0..self.traits.len() {
            self.fill_instance_supers(i);
        }
    }

    /// The supertraits of an instance of a trait with type parameters: the trait's, with the instance's type arguments put
    /// in (`Loud<int>` has `Named<int>` when `trait Loud<T>: Named<T>`).
    pub(in crate::compile) fn fill_instance_supers(&mut self, idx: usize) {
        let Some((base, args)) = self.traits[idx].base.clone() else {
            return;
        };
        if self.traits[base].supers.is_empty() || !self.traits[idx].supers.is_empty() {
            return;
        }
        let params = self.traits[base].params.clone();
        let map: Vec<(&str, &Ty)> = params.iter().map(String::as_str).zip(args.iter()).collect();
        let mut out = Vec::new();
        for c in self.traits[base].supers.clone() {
            let c = match &c {
                Constraint::Trait(n) => match self
                    .trait_index(n)
                    .and_then(|i| self.traits[i].base.clone())
                {
                    Some((sb, sargs)) => {
                        let put: Vec<Ty> = sargs.iter().map(|a| a.put_params(&map)).collect();
                        let i = self.trait_instance(sb, put);
                        Constraint::Trait(self.traits[i].name.clone())
                    }
                    None => c.clone(),
                },
                _ => c.clone(),
            };
            if !out.contains(&c) {
                out.push(c);
            }
        }
        self.traits[idx].supers = out;
    }

    /// Reports the traits that are their own supertraits (through others too), and drops their supertraits.
    pub(in crate::compile) fn check_supertrait_cycles(&mut self, ast: &Module) {
        for d in &ast.traits {
            let Some(&t) = self.md().trait_map.get(&d.name) else {
                continue;
            };
            if self.traits[t].module != self.cur_mod || self.traits[t].supers.is_empty() {
                continue;
            }
            let full = self.traits[t].name.clone();
            if self
                .super_constraints(&full)
                .contains(&Constraint::Trait(full.clone()))
            {
                self.name_error(d.pos, DiagCode::CyclicSupertrait, &d.name);
                self.traits[t].supers.clear();
            }
        }
    }

    /// The constraints that a type implementing the trait `full` meets through its supertraits, at every level (without
    /// `full` itself, unless it is its own supertrait).
    pub(in crate::compile) fn super_constraints(&self, full: &str) -> Vec<Constraint> {
        let mut out: Vec<Constraint> = Vec::new();
        let mut todo: Vec<String> = vec![full.to_string()];
        while let Some(n) = todo.pop() {
            let Some(t) = self.trait_index(&n) else {
                continue;
            };
            for c in &self.traits[t].supers {
                if out.contains(c) {
                    continue;
                }
                if let Constraint::Trait(x) = c {
                    todo.push(x.clone());
                }
                out.push(c.clone());
            }
        }
        out
    }

    /// Adds to the constraints of a type parameter those its traits' supertraits give (after the ones written).
    pub(in crate::compile) fn add_super_constraints(&self, constraints: &mut Vec<Constraint>) {
        let written: Vec<String> = constraints
            .iter()
            .filter_map(|c| match c {
                Constraint::Trait(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        for t in written {
            for c in self.super_constraints(&t) {
                if !constraints.contains(&c) {
                    constraints.push(c);
                }
            }
        }
    }

    /// Whether the constraint `c` of a type parameter with `constraints` only comes from the supertraits of another of its
    /// constraints (checking that one is enough).
    pub(in crate::compile) fn implied_by_super(
        &self,
        constraints: &[Constraint],
        c: &Constraint,
    ) -> bool {
        constraints.iter().any(|own| match own {
            Constraint::Trait(t) if own != c => self.super_constraints(t).contains(c),
            _ => false,
        })
    }

    /// Whether a `dyn` value of the trait `full` is one of the trait `want` (`want` is `full` or one of its supertraits).
    pub(in crate::compile) fn dyn_implements(&self, full: &str, want: &str) -> bool {
        full == want
            || self
                .super_constraints(full)
                .contains(&Constraint::Trait(want.to_string()))
    }

    /// Why a trait cannot be `dyn` because of its supertraits (the `reason` of `invalid_dyn`), if it cannot.
    pub(in crate::compile) fn supers_block_dyn(&self, full: &str) -> Option<&'static str> {
        for c in self.super_constraints(full) {
            match c {
                Constraint::Trait(t) if t == DISPLAY => {}
                Constraint::Trait(t) => match self.trait_index(&t) {
                    Some(i) if !self.traits[i].dyn_ok => {
                        return Some(if self.traits[i].assoc {
                            "associated_fn"
                        } else if self.traits[i].generic {
                            "generic_method"
                        } else {
                            "self_type"
                        });
                    }
                    _ => {}
                },
                _ => return Some("self_type"),
            }
        }
        None
    }

    /// Reports the supertraits that the target of an `impl` of the trait `t` does not implement (the type parameters of
    /// the `impl` are in scope).
    pub(in crate::compile) fn check_impl_supers(
        &mut self,
        t: usize,
        target: &Ty,
        pos: Pos,
        target_text: &str,
    ) {
        let supers = self.traits[t].supers.clone();
        for c in supers {
            if self.meets(target, &c) {
                continue;
            }
            let shown = match &c {
                Constraint::Trait(x) => self.trait_shown(x),
                other => other.name().to_string(),
            };
            let trait_shown = self.trait_shown(&self.traits[t].name.clone());
            self.error(
                pos,
                DiagCode::MissingSupertraitImpl,
                vec![
                    ("trait", s(&trait_shown)),
                    ("supertrait", s(&shown)),
                    ("type", s(target_text)),
                ],
            );
        }
    }
}
