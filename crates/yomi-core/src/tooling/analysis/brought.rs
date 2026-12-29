//! The names that `use` brings into a module without its module name (for completion).

use crate::prelude::*;

use crate::base::hash::{HashMap, HashSet};

use super::{Brought, Symbol, SymbolKind};
use crate::syntax::ast::{Import, Module};

/// The kinds of top-level declarations that `use module::name` and `use module::*` bring in.
fn is_item(s: &Symbol) -> bool {
    s.container.is_none()
        && matches!(
            s.kind,
            SymbolKind::Fn
                | SymbolKind::Var
                | SymbolKind::Identity
                | SymbolKind::Struct
                | SymbolKind::Enum
                | SymbolKind::Trait
        )
}

/// `self::`, `super::` and `crate::` read from the module (`self::x` in `a::b` is `a::b::x`).
fn resolve(module: &str, path: &str) -> String {
    let path = path.strip_suffix("::*").unwrap_or(path);
    if let Some(rest) = path.strip_prefix("crate::") {
        return rest.to_string();
    }
    let mut cur = module.to_string();
    let mut rest = path;
    let mut relative = false;
    loop {
        if let Some(r) = rest.strip_prefix("self::") {
            rest = r;
            relative = true;
        } else if let Some(r) = rest.strip_prefix("super::") {
            cur = cur
                .rsplit_once("::")
                .map_or(String::new(), |(a, _)| a.to_string());
            rest = r;
            relative = true;
        } else {
            break;
        }
    }
    if !relative {
        return rest.to_string();
    }
    if cur.is_empty() {
        rest.to_string()
    } else {
        format!("{cur}::{rest}")
    }
}

/// What a module offers to `use`: its own items, then what its `pub use` passed on (name and symbol).
struct Offer<'a> {
    symbols: &'a [Symbol],
    passed: &'a HashMap<String, Vec<(String, usize)>>,
}

impl Offer<'_> {
    /// The item `name` of the module `m` that `from` can use.
    fn item(&self, m: &str, name: &str, from: &str) -> Option<usize> {
        self.symbols
            .iter()
            .position(|s| s.module == m && s.name == name && is_item(s) && s.visible_from(from))
            .or_else(|| {
                self.passed
                    .get(m)?
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|&(_, i)| i)
            })
    }

    /// All the items of the module `m` that `from` can use.
    fn all(&self, m: &str, from: &str) -> Vec<(String, usize)> {
        let mut out: Vec<(String, usize)> = self
            .symbols
            .iter()
            .enumerate()
            .filter(|(_, s)| s.module == m && is_item(s) && s.visible_from(from))
            .map(|(i, s)| (s.name.clone(), i))
            .collect();
        if let Some(p) = self.passed.get(m) {
            for (n, i) in p {
                if !out.iter().any(|(o, _)| o == n) {
                    out.push((n.clone(), *i));
                }
            }
        }
        out
    }

    /// The variants of the `enum` `ty` declared in the module `m` (name and symbol).
    fn variants(&self, m: &str, ty: &str) -> Vec<(String, usize)> {
        self.symbols
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                s.module == m && s.kind == SymbolKind::Variant && s.container.as_deref() == Some(ty)
            })
            .map(|(i, s)| (s.name.clone(), i))
            .collect()
    }

    /// The `enum` that a path names (`colors::Color`, or `Color` of the module itself): its module and name.
    fn enum_at<'p>(&self, module: &'p str, path: &'p str) -> Option<(&'p str, &'p str)> {
        let (m, ty) = path.rsplit_once("::").unwrap_or((module, path));
        self.symbols
            .iter()
            .any(|s| {
                s.module == m && s.name == ty && s.kind == SymbolKind::Enum && s.container.is_none()
            })
            .then_some((m, ty))
    }
}

/// The names brought in by the `use`s of the modules (`(name, syntax tree)`). What `pub use` passes on is followed through
/// other modules (`use hub::*` where `hub` has `pub use facade::*`).
pub(super) fn brought(symbols: &[Symbol], asts: &[(&str, &Module)]) -> Vec<Brought> {
    let modules: HashSet<&str> = asts.iter().map(|(n, _)| *n).collect();
    let mut passed: HashMap<String, Vec<(String, usize)>> = HashMap::default();
    let mut out = Vec::new();
    // A chain of `pub use` gets one step longer in each round
    for _ in 0..=asts.len() {
        out.clear();
        let offer = Offer {
            symbols,
            passed: &passed,
        };
        let mut next: HashMap<String, Vec<(String, usize)>> = HashMap::default();
        for (m, ast) in asts {
            let mut add = |imp: &Import, name: String, symbol: usize, origin: String| {
                if imp.reexport.is_some() {
                    let e = next.entry((*m).to_string()).or_default();
                    if !e.iter().any(|(n, _)| *n == name) {
                        e.push((name.clone(), symbol));
                    }
                }
                out.push(Brought {
                    module: (*m).to_string(),
                    name,
                    symbol,
                    origin,
                    reexport: imp.reexport.is_some(),
                });
            };
            for imp in &ast.imports {
                let path = resolve(m, &imp.path);
                if modules.contains(path.as_str()) {
                    continue;
                }
                let Some((head, leaf)) = path.rsplit_once("::") else {
                    continue;
                };
                let found = if modules.contains(head) {
                    offer.item(head, leaf, m)
                } else {
                    offer.enum_at(m, head).and_then(|(em, ty)| {
                        offer
                            .variants(em, ty)
                            .into_iter()
                            .find(|(n, _)| n == leaf)
                            .map(|(_, i)| i)
                    })
                };
                if let Some(i) = found {
                    add(imp, imp.local.clone(), i, imp.path.clone());
                }
            }
            for g in &ast.globs {
                let path = resolve(m, &g.path);
                let names = if modules.contains(path.as_str()) {
                    offer.all(&path, m)
                } else if let Some((em, ty)) = offer.enum_at(m, &path) {
                    offer.variants(em, ty)
                } else {
                    continue;
                };
                let origin = format!("{}::*", g.path.strip_suffix("::*").unwrap_or(&g.path));
                for (n, i) in names {
                    add(g, n, i, origin.clone());
                }
            }
        }
        if next == passed {
            break;
        }
        passed = next;
    }
    // A name brought in twice (`use inner::f` and `use inner::*`) is listed once: the first one
    let mut seen: HashSet<(String, String)> = HashSet::default();
    out.retain(|b| seen.insert((b.module.clone(), b.name.clone())));
    out
}
