//! What the types and traits written in a delegating `impl` and the declarations it copies from name. Delegation is
//! written out before the declarations are made, so the names are followed in the syntax trees here. A type copied from
//! another module keeps where it was written ([`seen`]), and the declarations read it there.

use crate::compile::expr::std_names::std_type_alias;
use crate::compile::*;
use crate::syntax::ast::{Import, Module, TyName, TypeDeclAst, TypeDeclKind, TypeParamAst};
use crate::syntax::parser::reexport_entry;

/// The start of the name of a type or trait written in another module: `SEEN`, the module's index, `SEEN`, then a trait's
/// name (a type is the only argument instead). No name in a script has the character.
const SEEN: char = '\u{1}';

/// How many type aliases are followed for one type.
const MAX_ALIASES: usize = 32;

/// What was found while following the `use`s for one name (`None` too while it is being looked for, so that modules that
/// `use` each other end).
#[derive(Default)]
struct Walk {
    modules: HashMap<(usize, String), Option<usize>>,
    items: HashMap<(usize, String), Option<(usize, String)>>,
}

/// The module a name was written in and the rest of it, for a name made by [`seen`] or [`Names::seen_bounds`].
pub(in crate::compile) fn seen_from(name: &str) -> Option<(usize, &str)> {
    let (m, rest) = name.strip_prefix(SEEN)?.split_once(SEEN)?;
    Some((m.parse().ok()?, rest))
}

/// The type `t` written in module `from`, for a place in module `to`.
pub(super) fn seen(t: TyName, from: usize, to: usize) -> TyName {
    if from == to || super::is_self(&t) {
        return t;
    }
    if let Some((m, _)) = seen_from(&t.name) {
        // Written somewhere else already
        return if m == to {
            t.args.into_iter().next().unwrap_or_default()
        } else {
            t
        };
    }
    TyName {
        name: format!("{SEEN}{from}{SEEN}"),
        pos: t.pos,
        args: vec![t],
    }
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Type,
    Trait,
}

/// What a name leads to: the module that declares it with its name there, or the name itself when no module does (a type
/// of the language or of a package).
#[derive(PartialEq, Eq)]
pub(super) struct Key(Option<usize>, String);

pub(in crate::compile) struct Names<'a> {
    pub modules: &'a [(&'a str, &'a str)],
    pub asts: &'a [&'a Module],
    /// The root of the crate of each module.
    pub roots: Vec<String>,
}

impl<'a> Names<'a> {
    fn declares(&self, m: usize, kind: Kind, name: &str) -> bool {
        let ast = self.asts[m];
        match kind {
            Kind::Type => {
                ast.types.iter().any(|t| t.name == name)
                    || ast.aliases.iter().any(|a| a.name == name)
            }
            Kind::Trait => ast.traits.iter().any(|t| t.name == name),
        }
    }

    /// The path of a `use` of module `m`, read from the root of the program.
    fn full(&self, m: usize, i: &Import) -> String {
        reexport_entry(self.modules[m].0, &self.roots[m], &i.path).0
    }

    /// The module at a path from the root of the program, through the modules that others pass on (`facade::inner`).
    fn at(&self, path: &str, walk: &mut Walk) -> Option<usize> {
        if let Some(i) = self.modules.iter().position(|(n, _)| *n == path) {
            return (i < self.asts.len()).then_some(i);
        }
        let (head, leaf) = path.rsplit_once("::")?;
        let of = self.at(head, walk)?;
        self.passed(of, leaf, true, walk)
    }

    /// The module that a `use` of module `of` brings in as `name` (only a `pub use` when `public`).
    fn passed(&self, of: usize, name: &str, public: bool, walk: &mut Walk) -> Option<usize> {
        let key = (of, name.to_string());
        if let Some(&known) = walk.modules.get(&key) {
            return known;
        }
        walk.modules.insert(key.clone(), None);
        let reached = |i: &&Import| !public || i.reexport.is_some();
        let ast = self.asts[of];
        let mut named = ast.imports.iter().filter(reached);
        let mut globs = ast.globs.iter().filter(reached);
        let found = named
            .find_map(|i| (i.local == name).then(|| self.at(&self.full(of, i), walk))?)
            .or_else(|| {
                globs.find_map(|g| {
                    let m = self.at(&self.full(of, g), walk)?;
                    self.passed(m, name, true, walk)
                })
            });
        walk.modules.insert(key, found);
        found
    }

    /// The module that the path `written` names in module `m`.
    fn module(&self, m: usize, written: &str, walk: &mut Walk) -> Option<usize> {
        let mut segs = written.split("::");
        let head = segs.next()?;
        if matches!(head, "self" | "super" | "crate") {
            let full = reexport_entry(self.modules[m].0, &self.roots[m], written).0;
            // `self` alone
            return if full.is_empty() {
                Some(m)
            } else {
                self.at(&full, walk)
            };
        }
        let Some(first) = self.passed(m, head, false, walk) else {
            return self.at(written, walk);
        };
        segs.try_fold(first, |of, seg| {
            self.at(&format!("{}::{seg}", self.modules[of].0), walk)
        })
    }

    /// Where the item `name` of module `m` is declared: in it, or brought in by a `use` (only a `pub use` when `public`).
    fn item(
        &self,
        m: usize,
        (kind, name): (Kind, &str),
        public: bool,
        walk: &mut Walk,
    ) -> Option<(usize, String)> {
        if self.declares(m, kind, name) {
            return Some((m, name.to_string()));
        }
        let key = (m, name.to_string());
        if let Some(known) = walk.items.get(&key) {
            return known.clone();
        }
        walk.items.insert(key.clone(), None);
        let reached = |i: &&Import| !public || i.reexport.is_some();
        let ast = self.asts[m];
        let mut named = ast.imports.iter().filter(reached);
        let mut globs = ast.globs.iter().filter(reached);
        let found = named
            .find_map(|i| {
                let full = (i.local == name).then(|| self.full(m, i))?;
                let (head, leaf) = full.rsplit_once("::")?;
                let of = self.at(head, walk)?;
                self.item(of, (kind, leaf), true, walk)
            })
            .or_else(|| {
                globs.find_map(|g| {
                    let of = self.at(&self.full(m, g), walk)?;
                    self.item(of, (kind, name), true, walk)
                })
            });
        walk.items.insert(key, found.clone());
        found
    }

    /// Where the type or trait `written` in module `m` is declared.
    pub(super) fn find(&self, m: usize, kind: Kind, written: &str) -> Option<(usize, String)> {
        let walk = &mut Walk::default();
        match written.rsplit_once("::") {
            Some((path, name)) => {
                let of = self.module(m, path, walk)?;
                self.item(of, (kind, name), true, walk)
            }
            None => self.item(m, (kind, written), false, walk),
        }
    }

    pub(super) fn trait_key(&self, m: usize, written: &str) -> Key {
        match self.find(m, Kind::Trait, written) {
            Some((of, name)) => Key(Some(of), name),
            None => Key(
                None,
                Constraint::std_alias(written)
                    .unwrap_or(written)
                    .to_string(),
            ),
        }
    }

    /// The type `t` of module `m` without the type aliases around it, with the module it is then written in.
    pub(super) fn settle(&self, m: usize, t: &TyName) -> (usize, TyName) {
        let (mut m, mut t) = (m, t.clone());
        for _ in 0..MAX_ALIASES {
            if let Some((of, _)) = seen_from(&t.name) {
                m = of;
                t = t.args.into_iter().next().unwrap_or_default();
                continue;
            }
            let Some((of, name)) = self.find(m, Kind::Type, &t.name) else {
                break;
            };
            let Some(a) = self.asts[of].aliases.iter().find(|a| a.name == name) else {
                break;
            };
            t = put(a.ty.clone(), &args_of(&a.params, &t.args, m, of));
            m = of;
        }
        (m, t)
    }

    /// What the type `t` of module `m` is, without its type arguments.
    pub(super) fn type_key(&self, m: usize, t: &TyName) -> Key {
        let (m, t) = self.settle(m, t);
        match self.find(m, Kind::Type, &t.name) {
            Some((of, name)) => Key(Some(of), name),
            None => Key(None, std_type_alias(&t.name).unwrap_or(&t.name).to_string()),
        }
    }

    /// Whether the type `a` of module `m` and the type `b` of module `n` are the same.
    pub(super) fn same(&self, (m, a): (usize, &TyName), (n, b): (usize, &TyName)) -> bool {
        let ((m, a), (n, b)) = (self.settle(m, a), self.settle(n, b));
        self.type_key(m, &a) == self.type_key(n, &b)
            && a.args.len() == b.args.len()
            && a.args
                .iter()
                .zip(&b.args)
                .all(|(x, y)| self.same((m, x), (n, y)))
    }

    /// The `struct` or `enum` that the type `t` of module `m` is, with the module that declares it.
    fn declaration(&self, m: usize, t: &TyName) -> Option<(usize, &'a TypeDeclAst)> {
        let (of, name) = self.find(m, Kind::Type, &t.name)?;
        let found = self.asts[of].types.iter().find(|d| d.name == name)?;
        Some((of, found))
    }

    /// The type of `field` in the `struct` that the type `t` of module `m` is, for module `m`, with how many fields the
    /// `struct` has.
    pub(super) fn field(&self, m: usize, t: &TyName, field: &str) -> Option<(TyName, usize)> {
        let (from, t) = self.settle(m, t);
        let (of, d) = self.declaration(from, &t)?;
        let TypeDeclKind::Struct(fields) = &d.kind else {
            return None;
        };
        let (_, _, ty) = fields.iter().find(|(n, _, _)| n == field)?;
        let ty = put(ty.clone(), &args_of(&d.type_params, &t.args, from, of));
        Some((seen(seen(ty, of, from), from, m), fields.len()))
    }

    /// The type parameter `tp` of a method of a trait of module `from`, for a place in module `to`.
    pub(super) fn seen_bounds(&self, tp: &mut TypeParamAst, map: &Args, from: usize, to: usize) {
        let there = |t: &mut TyName| *t = seen(put(core::mem::take(t), map), from, to);
        for (c, _) in &mut tp.constraints {
            if let Constraint::Trait(written) = c
                && from != to
                && self.find(from, Kind::Trait, written).is_some()
            {
                *written = format!("{SEEN}{from}{SEEN}{written}");
            }
        }
        for a in &mut tp.op_args {
            a.rhs.iter_mut().chain(&mut a.output).for_each(there);
        }
        for (_, args) in &mut tp.trait_args {
            args.iter_mut().for_each(there);
        }
        tp.default.iter_mut().for_each(there);
    }
}

/// The types that type parameters stand for.
pub(super) type Args = HashMap<String, TyName>;

/// The type arguments `args` of module `from` for the type parameters `params` of a declaration of module `of`.
pub(super) fn args_of(params: &[TypeParamAst], args: &[TyName], from: usize, of: usize) -> Args {
    let args = args.iter().map(|a| seen(a.clone(), from, of));
    params.iter().map(|p| p.name.clone()).zip(args).collect()
}

/// The type `t` with the types of `map` for its type parameters.
pub(super) fn put(mut t: TyName, map: &Args) -> TyName {
    if t.args.is_empty()
        && let Some(to) = map.get(&t.name)
    {
        return TyName {
            pos: t.pos,
            ..to.clone()
        };
    }
    // An argument is written where the whole type is, unless it says otherwise
    if seen_from(&t.name).is_none() {
        t.args = t.args.into_iter().map(|a| put(a, map)).collect();
    }
    t
}
