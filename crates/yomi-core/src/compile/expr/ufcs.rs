//! Compilation: the method syntax for functions (`x.f(a)` is `f(x, a)`).

use crate::base::ops::PreparedExpr;
use crate::compile::*;

/// A function that `x.f()` can call.
enum Candidate {
    /// A `fn` (index into `Program::fns`), written as `written`, of the `use`d module `module` (`None` for this module).
    Fn {
        flat: u32,
        written: String,
        module: Option<String>,
    },
    /// A query command of the `use`d package.
    Query { package: String },
    /// A method of a trait (of this module, or of the `use`d module `module`).
    Trait {
        t: usize,
        method: usize,
        written: String,
        module: Option<String>,
    },
}

impl Compiler<'_> {
    /// `recv.name(args)` as a call of a visible function whose first parameter has the receiver's type. `None` if there is no such
    /// function (nothing was compiled or reported).
    pub(in crate::compile) fn method_by_function(
        &mut self,
        (ty, id): (&Ty, ExprId),
        name: &str,
        args: &[Expr],
        pos: Pos,
        (recv, want_value): (Option<&Expr>, bool),
    ) -> Option<Typed> {
        let first_is = |this: &Self, flat: u32| {
            let sig = &this.fn_sigs[flat as usize];
            let names: Vec<&str> = sig.type_params.iter().map(|p| p.name.as_ref()).collect();
            sig.params
                .first()
                .and_then(Option::as_ref)
                .is_some_and(|p| {
                    crate::compile::decl::generic::unify(
                        &crate::compile::decl::generic::fresh(p, &names),
                        ty,
                        &mut HashMap::default(),
                    )
                })
        };
        self.instantiate_templates(ty);
        let mut found: Vec<(String, Candidate)> = Vec::new();
        // The arguments with the ratio of `lerp` already compiled (to choose between `Lerp` and `Lerp<fixed>`)
        let mut replaced: Option<Vec<Expr>> = None;
        if let Some(&flat) = self.md().fn_map.get(name)
            && first_is(self, flat)
        {
            found.push((
                format!("{}::{name}", self.own_name()),
                Candidate::Fn {
                    flat,
                    written: name.to_string(),
                    module: None,
                },
            ));
        }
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
            if let Some(&flat) = self.modules[idx].fn_map.get(name)
                && !self.item_hidden(idx, name)
                && first_is(self, flat)
                // One `fn` reached by several `use`s is one candidate
                && !found
                    .iter()
                    .any(|(_, c)| matches!(c, Candidate::Fn { flat: f, .. } if *f == flat))
            {
                let written = format!("{m}::{name}");
                found.push((
                    written.clone(),
                    Candidate::Fn {
                        flat,
                        written,
                        module: Some(m),
                    },
                ));
            }
        }
        for (m, t) in self.visible_traits() {
            let Some(method) = self.traits[t]
                .methods
                .iter()
                .position(|x| x.name == name && x.has_self)
            else {
                continue;
            };
            if !self.implements(ty, &self.traits[t].name) {
                continue;
            }
            self.mark_trait_import(t);
            let short = self.traits[t]
                .name
                .rsplit("::")
                .next()
                .unwrap_or_default()
                .to_string();
            let written = match &m {
                Some(m) => format!("{m}::{short}::{name}"),
                None => format!("{short}::{name}"),
            };
            found.push((
                written.clone(),
                Candidate::Trait {
                    t,
                    method,
                    written,
                    module: m,
                },
            ));
        }
        // The built-in `Display` (`3.fmt()` is no method: built-in types only meet the constraint)
        if name == "fmt"
            && !crate::compile::decl::traits::always_displayed(ty)
            && self.implements(ty, crate::compile::decl::traits::DISPLAY)
        {
            let t = self
                .trait_index(crate::compile::decl::traits::DISPLAY)
                .expect("組み込みのトレイト Display は宣言してある");
            let written = "Display::fmt".to_string();
            found.push((
                written.clone(),
                Candidate::Trait {
                    t,
                    method: 0,
                    written,
                    module: None,
                },
            ));
        }
        // The built-in `Lerp` and `Lerp<fixed>` (numbers have their own method, found before)
        if name == "lerp" && !matches!(ty, Ty::Int | Ty::Float | Ty::Fixed) {
            let float = self.implements(ty, crate::compile::decl::traits::LERP);
            let fixed = self.implements(ty, crate::compile::decl::traits::LERP_FIXED);
            let t = match (float, fixed) {
                (true, true) => {
                    let (by_fixed, compiled) = self.lerp_ratio(args);
                    replaced = compiled;
                    Some(if by_fixed {
                        self.lerp_fixed_trait()
                    } else {
                        self.lerp_trait()
                    })
                }
                (true, false) => Some(self.lerp_trait()),
                (false, true) => Some(self.lerp_fixed_trait()),
                (false, false) => None,
            };
            if let Some(t) = t {
                let written = "Lerp::lerp".to_string();
                found.push((
                    written.clone(),
                    Candidate::Trait {
                        t,
                        method: 0,
                        written,
                        module: None,
                    },
                ));
            }
        }
        let mut packages: Vec<String> = self.md().pkg_imports.iter().cloned().collect();
        packages.sort();
        for p in packages {
            let full = format!("{p}::{name}");
            if let Some(info) = self.registry.find_command(&full)
                && info.kind == CommandKind::Query
                && info.args.first() == Some(ty)
            {
                found.push((full, Candidate::Query { package: p }));
            }
        }
        let args = match &replaced {
            Some(a) => &a[..],
            None => args,
        };
        let call_pos = pos;
        if found.len() > 1 && !self.narrow_instances(&mut found, pos) {
            self.discard_exprs(args);
            self.error(pos, DiagCode::CannotInferType, vec![]);
            return Some(self.failed());
        }
        match found.len() {
            0 => None,
            1 => {
                let (_, cand) = found.pop().expect("1 件");
                let compiled = Expr::Compiled(Some(ty.clone()), PreparedExpr(id.raw()), call_pos);
                let rewrites = match &cand {
                    Candidate::Fn { flat, .. } => self.fn_sigs[*flat as usize].is_mut(0),
                    Candidate::Trait { t, method, .. } => {
                        self.traits[*t].methods[*method].sig.is_mut(0)
                    }
                    Candidate::Query { package } => self
                        .registry
                        .find_command(&format!("{package}::{name}"))
                        .is_some_and(|info| info.muts.first() == Some(&true)),
                };
                // A receiver that the function rewrites is passed as its place
                let first = if rewrites {
                    Expr::MutRef(Box::new(recv.cloned().unwrap_or(compiled)), call_pos)
                } else {
                    compiled
                };
                let mut full = vec![first];
                full.extend(args.iter().cloned());
                Some(match cand {
                    Candidate::Fn {
                        flat,
                        written,
                        module,
                    } => {
                        // Otherwise the name may be one that `use module::name` brought in
                        self.mark_import(module.as_deref().unwrap_or(name));
                        self.fn_call(flat, &written, &full, (call_pos, want_value), None)
                    }
                    Candidate::Trait {
                        t,
                        method,
                        written,
                        module,
                    } => {
                        if let Some(m) = module {
                            self.mark_import(&m);
                        }
                        if let Ty::Param(p) = ty
                            && self.passes_methods(t)
                            && let Some(r) = self.open_method_call(p, (t, method), &full, call_pos)
                        {
                            return Some(r);
                        }
                        // A method whose `impl` takes tables is called as the type's own, with the tables
                        if !matches!(ty, Ty::Param(_) | Ty::Dyn(_)) && self.passes_methods(t) {
                            return Some(self.assoc_call_of(
                                ty,
                                (t, method),
                                &written,
                                &full,
                                (call_pos, want_value),
                            ));
                        }
                        self.trait_call(t, method, &written, &full, call_pos, want_value)
                    }
                    Candidate::Query { package } => {
                        self.mark_import(&package);
                        self.query_call(&package, name, &full, call_pos, (None, want_value))
                    }
                })
            }
            _ => {
                self.discard_exprs(args);
                let names = found.into_iter().map(|(n, _)| n).collect();
                self.error(
                    pos,
                    DiagCode::AmbiguousMethod,
                    vec![("name", s(name)), ("candidates", DiagArg::List(names))],
                );
                Some(self.failed())
            }
        }
    }
}

impl Compiler<'_> {
    /// For `a.lerp(b, x)` on a type with both `Lerp` and `Lerp<fixed>`: whether the ratio `x` is a `fixed` (a number
    /// literal without `fx` is a `float`), with the arguments where `x` is already compiled. Arguments of another count
    /// are left as they are (the call reports them).
    pub(in crate::compile) fn lerp_ratio(&mut self, args: &[Expr]) -> (bool, Option<Vec<Expr>>) {
        let [other, x] = args else {
            return (false, None);
        };
        // Other expressions get no expected type, so that a generic call takes its type from its own arguments
        let hint = crate::compile::expr::is_number_literal(x).then_some(Ty::Float);
        let (got, id) = self.expr_ir(x, hint.as_ref());
        let compiled = Expr::Compiled(got.clone(), PreparedExpr(id.raw()), x.pos());
        (got == Some(Ty::Fixed), Some(vec![other.clone(), compiled]))
    }

    /// Among methods of the instances of one trait (`Convert<int>`, `Convert<str>`), keeps the one whose return type
    /// is the type the position wants. `false` if they are all such methods and none or several fit.
    #[inline(never)]
    fn narrow_instances(&self, found: &mut Vec<(String, Candidate)>, pos: Pos) -> bool {
        let base_of = |c: &Candidate| match c {
            Candidate::Trait { t, .. } => self.traits[*t].base.as_ref().map(|(b, _)| *b),
            _ => None,
        };
        let Some(base) = found.first().and_then(|(_, c)| base_of(c)) else {
            return true;
        };
        if !found.iter().all(|(_, c)| base_of(c) == Some(base)) {
            return true;
        }
        let Some((_, want)) = self.call_hints.iter().rev().find(|(q, _)| *q == pos) else {
            return false;
        };
        let fits: Vec<usize> = found
            .iter()
            .enumerate()
            .filter(|(_, (_, c))| match c {
                Candidate::Trait { t, method, .. } => {
                    matches!(&self.traits[*t].methods[*method].sig.ret, RetTy::Ty(r) if r == want)
                }
                _ => false,
            })
            .map(|(i, _)| i)
            .collect();
        let [i] = fits[..] else {
            return false;
        };
        let keep = found.swap_remove(i);
        found.clear();
        found.push(keep);
        true
    }
}
