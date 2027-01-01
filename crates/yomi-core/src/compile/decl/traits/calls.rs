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
        // `use module::Convert` brings in the instances too (`Convert<int>`)
        let base = self.traits[t].base.as_ref().map(|(b, _)| *b);
        let names: Vec<&String> = self
            .md()
            .trait_map
            .iter()
            .filter(|&(_, &i)| i == t || Some(i) == base)
            .map(|(n, _)| n)
            .collect();
        for n in names {
            self.mark_import(n);
        }
    }

    /// The traits declared in this module and in the `use`d modules, each once however many paths reach it (its own name
    /// first, `use` of the module after it).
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
        let mut seen = HashSet::default();
        out.retain(|&(_, t)| seen.insert(t));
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
        let mut own = HashMap::default();
        let of = Constraint::Trait(self.traits[t].name.clone());
        let mut scope = self.type_params.iter();
        if !self.traits[t].params.is_empty() && scope.any(|p| &*p.name == "Self" && p.meets(&of)) {
            // (there, the trait's type parameters are those of the body)
            for p in &self.traits[t].params {
                own.insert(fresh_name(p), Ty::Param(p.as_str().into()));
            }
        }
        let seed = (own, dicts_of);
        let on = core::cell::RefCell::new(None);
        let (ty, id) = self.call_with_sig_seeded(
            sig,
            written,
            &arranged,
            (pos, want_value),
            seed,
            &|this, s, ids| {
                let me = s.get(&fresh_name("Self"));
                let direct = me
                    .and_then(type_key)
                    .and_then(|key| this.impl_for(t, &key))
                    .and_then(|i| this.impls[i].methods.get(&name).copied());
                if !this.table_traits.is_empty() {
                    *on.borrow_mut() = me.cloned();
                }
                match direct {
                    Some(f) => ExprKind::CallFn { f, args: ids },
                    // Also a value of a built-in type, which has no `fn` for it
                    None if this.traits[t].name == DISPLAY => ExprKind::text_of(ids[0]),
                    None => ExprKind::CallTrait { slot, args: ids },
                }
            },
        );
        if let Some(on) = on.into_inner() {
            self.pass_tables((t, method), &on, id, pos);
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

    /// Completes the call `id` of the method `method` of the trait `t` on a value of the type `on` when the method takes
    /// tables: through the table of a `dyn` value, through the hidden function value of a type parameter, or with the
    /// tables of the `impl` after the written arguments.
    #[inline(never)]
    fn pass_tables(&mut self, (t, method): (usize, usize), on: &Ty, id: ExprId, pos: Pos) {
        let args = match &self.ctx().ir.exprs[id].kind {
            ExprKind::CallTrait { args, .. } | ExprKind::CallFn { args, .. } => args.clone(),
            _ => return,
        };
        let kind = match on {
            Ty::Dyn(d) => {
                let Some(at) = self.table_index(d, (t, method)) else {
                    return;
                };
                self.dyn_table_call(at, args, on.clone())
            }
            _ if !self.passes_methods(t) => return,
            Ty::Param(p) => {
                let Some(callee) = self.hidden_method(p, (t, method), pos) else {
                    if self.body_by_value.is_some() {
                        self.undecided_param(p, pos);
                    }
                    return;
                };
                ExprKind::CallValue { callee, args }
            }
            _ => match self.impl_tables((t, method), on, pos) {
                Some((f, tables)) => {
                    let mut args = args;
                    let written = self.traits[t].methods[method].sig.params.len();
                    args.splice(written..written, tables);
                    ExprKind::CallFn { f, args }
                }
                None => return,
            },
        };
        self.ctx().ir.exprs[id].kind = kind;
    }

    /// The place of the method `method` of the trait `t` in the table of the `dyn` values of the trait `full`. `None` when
    /// they have no table.
    pub(in crate::compile) fn table_index(
        &self,
        full: &str,
        method: (usize, usize),
    ) -> Option<usize> {
        let of = self.table_dyn(full)?;
        self.table_methods(of).iter().position(|m| *m == method)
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
