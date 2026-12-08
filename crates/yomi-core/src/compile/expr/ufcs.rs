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
            let names: Vec<&str> = sig.type_params.iter().map(|p| p.name.as_str()).collect();
            sig.params
                .first()
                .and_then(Option::as_ref)
                .is_some_and(|p| {
                    crate::compile::decl::generic::unify(
                        &crate::compile::decl::generic::fresh(p, &names),
                        ty,
                        &mut HashMap::new(),
                    )
                })
        };
        let mut found: Vec<(String, Candidate)> = Vec::new();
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
            .collect();
        modules.sort();
        for (m, idx) in modules {
            if let Some(&flat) = self.modules[idx].fn_map.get(name)
                && (self.repl.is_some() || !self.modules[idx].private.contains(name))
                && first_is(self, flat)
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
            let Some(method) = self.traits[t].methods.iter().position(|x| x.name == name) else {
                continue;
            };
            if !self.implements(ty, &self.traits[t].name) {
                continue;
            }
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
        let call_pos = pos;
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
                        if let Some(m) = module {
                            self.mark_import(&m);
                        }
                        self.fn_call(flat, &written, &full, call_pos, want_value)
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
