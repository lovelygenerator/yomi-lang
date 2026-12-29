//! Calls of trait methods, and the traits a module sees.

use super::*;

impl Compiler<'_> {
    /// The traits whose calls the `impl` `i` serves: its trait, or for a template, the instances it fits.
    pub(in crate::compile) fn served_traits(&self, i: usize) -> Vec<usize> {
        let im = &self.impls[i];
        if im.trait_args.is_none() {
            return vec![im.trait_idx];
        }
        (0..self.traits.len())
            .filter(|&t| {
                self.traits[t]
                    .base
                    .as_ref()
                    .is_some_and(|(b, args)| *b == im.trait_idx && self.template_fits(i, args))
            })
            .collect()
    }

    /// The traits whose methods `x.name()` can call: this module's and those of `use`d modules (the name used in the
    /// script, and the index).
    pub(in crate::compile) fn visible_traits(&self) -> Vec<(Option<String>, usize)> {
        let mut out = self.visible_base_traits();
        let instances: Vec<(Option<String>, usize)> = out
            .iter()
            .flat_map(|(m, t)| {
                let t = *t;
                (0..self.traits.len())
                    .filter(move |&i| self.traits[i].base.as_ref().is_some_and(|(b, _)| *b == t))
                    .map(|i| (m.clone(), i))
            })
            .collect();
        out.extend(instances);
        out
    }

    /// Marks the item `use` (`use module::Trait`) that brought trait `t` into this module as used, when a method of the
    /// trait is called without its name being written (`x.name()`, `Type::name()`).
    pub(in crate::compile) fn mark_trait_import(&self, t: usize) {
        let names: Vec<&String> = self
            .md()
            .trait_map
            .iter()
            .filter(|&(_, &i)| i == t)
            .map(|(n, _)| n)
            .collect();
        for n in names {
            self.mark_import(n);
        }
    }

    /// The traits declared in this module and in the `use`d modules.
    fn visible_base_traits(&self) -> Vec<(Option<String>, usize)> {
        let mut out: Vec<(Option<String>, usize)> = Vec::new();
        let mut own: Vec<(&String, &usize)> = self.md().trait_map.iter().collect();
        own.sort();
        out.extend(own.into_iter().map(|(_, &t)| (None, t)));
        let mut modules: Vec<(String, usize)> = self
            .md()
            .imports
            .iter()
            .map(|(n, &i)| (n.clone(), i))
            .chain(self.source_imports())
            .filter(|(_, i)| *i != self.cur_mod)
            .collect();
        modules.sort();
        for (m, idx) in modules {
            let mut ts: Vec<(&String, &usize)> = self.modules[idx]
                .trait_map
                .iter()
                .filter(|(n, _)| !self.item_hidden(idx, n))
                .collect();
            ts.sort();
            out.extend(ts.into_iter().map(|(_, &t)| (Some(m.clone()), t)));
        }
        // `it.next()` of the built-in `Iterator`, `x.into()` and `T::from(x)`
        for name in [ITERATOR, FROM, INTO] {
            if !self.hides_builtin_trait(name)
                && let Some(t) = self.trait_index(name)
            {
                out.push((None, t));
            }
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
        if self.impure_use(pos, "fn") || self.const_violation(pos, "trait", written) {
            self.discard_exprs(args);
            return self.failed();
        }
        // A trait with type parameters is called through an instance. Its own default bodies as written are only checked
        // (each instance runs its own copy, where the call reaches the instance)
        let tm = &self.traits[t].methods[method];
        let (sig, slot, name) = (tm.sig.clone(), tm.slot, tm.name.clone());
        self.trait_method_deprecated_use(t, &name, pos);
        let mut arranged = self.arrange_args(written, args, &sig.specs(), pos);
        // The table of a `dyn` receiver and its value are read from the same place: its indices are evaluated once
        let mut fixed = Vec::new();
        if sig.is_mut(0)
            && self.table_dyn(&self.traits[t].name).is_some()
            && let Some(Expr::MutRef(inner, at)) = arranged.first().cloned()
            && let Some((module, var, path)) = stmt::place_of(&inner)
        {
            let path = self.fixed_path(&path, &mut fixed);
            let place = stmt::place_expr(module.as_ref(), &var, &path, inner.pos());
            arranged[0] = Expr::MutRef(Box::new(place), at);
        }
        // The hidden values of the method's own type parameters (`fn make<T: Default>(&self)`)
        let dicts_of = Some(crate::compile::expr::assoc::TRAIT_DICTS + slot);
        let seed = (HashMap::default(), dicts_of);
        let table = core::cell::RefCell::new(None);
        let (ty, id) = self.call_with_sig_seeded(
            sig,
            written,
            &arranged,
            (pos, want_value),
            seed,
            &|this, s, ids| {
                if let Some(Ty::Dyn(d)) = s.get(&fresh_name("Self"))
                    && this.table_dyn(d).is_some()
                {
                    *table.borrow_mut() = Some(Ty::Dyn(d.clone()));
                }
                let direct = s
                    .get(&fresh_name("Self"))
                    .and_then(type_key)
                    .and_then(|key| this.impl_for(t, &key))
                    .and_then(|i| this.impls[i].methods.get(&name).copied());
                match direct {
                    Some(f) => ExprKind::CallFn { f, args: ids },
                    None => ExprKind::CallTrait { slot, args: ids },
                }
            },
        );
        if let Some(dyn_ty) = table.into_inner()
            && let ExprKind::CallTrait { args, .. } = &self.ctx().ir.exprs[id].kind
        {
            let args = args.clone();
            self.ctx().ir.exprs[id].kind = self.dyn_table_call(method, args, dyn_ty);
        }
        if !fixed.is_empty() {
            let kind = ExprKind::Block {
                stmts: fixed,
                value: id,
            };
            return (ty, self.node(kind, pos.line));
        }
        (ty, id)
    }

    /// Whether some trait has an associated constant `name` (`Type::name` may read it).
    pub(in crate::compile) fn is_trait_const(&self, name: &str) -> bool {
        self.traits
            .iter()
            .any(|t| t.methods.iter().any(|m| m.is_const && m.name == name))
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
            (None, DEFAULT) if !self.hides_builtin_trait(DEFAULT) => self.trait_index(DEFAULT)?,
            (None, tr @ (FROM | INTO)) if !self.hides_builtin_trait(tr) => self.trait_index(tr)?,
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
        if !self.traits[t].methods[method].has_self {
            // `Trait::name()`: the type is the one expected where the call is
            let full = self.traits[t].name.clone();
            return Some(match self.call_hint(pos) {
                Some(ty) if self.implements(&ty, &full) => {
                    self.assoc_call_of(&ty, (t, method), &written, args, (pos, true))
                }
                Some(ty) => {
                    self.discard_exprs(args);
                    self.constraint_error(pos, None, &ty, &Constraint::Trait(full));
                    self.failed()
                }
                None => {
                    self.discard_exprs(args);
                    self.error(pos, DiagCode::CannotInferType, vec![]);
                    self.failed()
                }
            });
        }
        Some(self.trait_call(t, method, &written, args, pos, true))
    }
}
