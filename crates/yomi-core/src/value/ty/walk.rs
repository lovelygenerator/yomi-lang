//! Walks through types and the declarations they name (cycles and growing types end): depth, and what a type holds.

use super::*;

/// The depth of a type that leads to one with too many parts ([`Ty::is_too_large`]).
pub(crate) const TOO_LARGE: u32 = u32::MAX;

/// Counts nesting depths ([`Ty::depth_in`]), remembering the depth of each `struct` and `enum` already followed, so that a
/// type reached from many places is followed once.
pub(super) struct DepthWalk<'a> {
    pub(super) types: &'a [TypeDecl],
    /// The `struct`s and `enum`s being followed; one met again counts as 1.
    pub(super) path: Vec<Ty>,
    /// Depths that do not depend on where the type was reached from: following it met neither itself nor a type of the
    /// path above it, and did not reach the depth limit.
    pub(super) done: &'a mut crate::base::hash::HashMap<Ty, u32>,
}

impl DepthWalk<'_> {
    /// The depth of `t` reached at depth `from`, and the lowest index of `path` that following it met again (or that the
    /// depth limit cut it; `usize::MAX` if neither).
    pub(super) fn depth(&mut self, t: &Ty, from: u32) -> (u32, usize) {
        if from > MAX_TYPE_DEPTH {
            return (from, 0);
        }
        match t {
            Ty::Struct(..) | Ty::Enum(..) => {
                if let Some(at) = self.path.iter().position(|p| p == t) {
                    return (1, at);
                }
                // The deepest part is `depth - 1` below `from`; deeper than the limit, the walk would be cut
                if let Some(&d) = self.done.get(t)
                    && from + d - 1 <= MAX_TYPE_DEPTH
                {
                    return (d, usize::MAX);
                }
                let me = self.path.len();
                self.path.push(t.clone());
                let mut inner = 0;
                let mut met = usize::MAX;
                for part in t.parts_in(self.types) {
                    // Type arguments that double at every step
                    let (d, m) = if part.is_too_large() {
                        (TOO_LARGE, 0)
                    } else {
                        self.depth(&part, from + 1)
                    };
                    inner = inner.max(d);
                    met = met.min(m);
                }
                self.path.pop();
                // Met only types below it: it does not reach itself, so no type that leads to it is below it, and the
                // walk below it is the same wherever it is reached from
                if met > me {
                    self.done.insert(t.clone(), 1 + inner);
                }
                (inner.saturating_add(1), met)
            }
            Ty::List(_)
            | Ty::Option(_)
            | Ty::Map(..)
            | Ty::Result(..)
            | Ty::Tuple(_)
            | Ty::Fn(..)
            | Ty::Label(..) => {
                let mut inner = 0;
                let mut met = usize::MAX;
                for part in t.inner() {
                    let (d, m) = self.depth(part, from + 1);
                    inner = inner.max(d);
                    met = met.min(m);
                }
                (inner.saturating_add(1), met)
            }
            _ => (1, usize::MAX),
        }
    }
}

/// A declaration's name and which of its type parameters hold what is looked for.
pub(super) type HoldsKey = (Shared<str>, Vec<bool>);

/// The walk behind [`Ty::holds_in`].
///
/// Instead of the fields of each `struct`/`enum` type with its type arguments put in (types that grow without end, such as
/// `struct A<T> { next: Option<A<list<T>>> }`, have endlessly many), it walks the fields of each declaration as written,
/// together with which of its type parameters hold what `here` looks for. There are only so many such pairs, so each is
/// walked once a round and nothing is cut off. A field holds it exactly when what is written holds it or a type argument put
/// in a parameter's place does, so the answer is the same as walking the types with their arguments put in.
///
/// Which parameters hold it depends on other pairs, and a pair can depend on itself through a cycle of types. A pair
/// still being walked counts as not holding it (or as what the previous round found); if a pair that was read that way
/// turns out to hold it, the walk is done again with what was found, until nothing changes (each round only turns more
/// pairs to true, so this ends).
pub(crate) struct HoldsWalk<'a> {
    types: &'a [TypeDecl],
    here: &'a dyn Fn(&Ty) -> bool,
    /// Whether a type parameter the walk does not bind, or a type without a declaration, holds it.
    unknown: bool,
    /// What the previous rounds found.
    found: crate::base::hash::HashMap<HoldsKey, bool>,
    /// What this round found.
    done: crate::base::hash::HashMap<HoldsKey, bool>,
    /// The pairs being walked now.
    active: Vec<HoldsKey>,
    /// Pairs read while still being walked, with the value read.
    early: Vec<(HoldsKey, bool)>,
}

impl HoldsWalk<'_> {
    pub(super) fn run(types: &[TypeDecl], here: fn(&Ty) -> bool, t: &Ty) -> bool {
        Self::run_with(types, &here, false, t)
    }

    /// Whether `t` holds it, where `unknown` says whether a type parameter the walk does not bind, or a type without a
    /// declaration, holds it. Its negation, with `unknown` true, tells whether all parts of `t` are of a kind (keys,
    /// serializable types).
    pub(crate) fn run_with(
        types: &[TypeDecl],
        here: &dyn Fn(&Ty) -> bool,
        unknown: bool,
        t: &Ty,
    ) -> bool {
        let mut w = HoldsWalk {
            types,
            here,
            unknown,
            found: Default::default(),
            done: Default::default(),
            active: Vec::new(),
            early: Vec::new(),
        };
        loop {
            let r = w.ty(t, &[]);
            let stale = w.early.iter().any(|(k, v)| w.done.get(k) != Some(v));
            if !stale {
                return r;
            }
            w.found = core::mem::take(&mut w.done);
            w.early.clear();
        }
    }

    /// Whether `t` holds it, where `Param(name)` holds it when `params` says so.
    fn ty(&mut self, t: &Ty, params: &[(Shared<str>, bool)]) -> bool {
        if (self.here)(t) {
            return true;
        }
        match t {
            Ty::Fn(..) | Ty::Label(..) => false,
            Ty::Param(p) => params
                .iter()
                .find(|(n, _)| n == p)
                .map_or(self.unknown, |(_, holds)| *holds),
            Ty::Struct(n, args) | Ty::Enum(n, args) => {
                let mask: Vec<bool> = args.iter().map(|a| self.ty(a, params)).collect();
                self.decl(n, mask)
            }
            _ => t.inner().any(|x| self.ty(x, params)),
        }
    }

    /// Whether the fields of declaration `n` hold it, where its `i`th type parameter holds it when `mask[i]` is true.
    fn decl(&mut self, n: &Shared<str>, mask: Vec<bool>) -> bool {
        let key = (n.clone(), mask);
        if let Some(&v) = self.done.get(&key) {
            return v;
        }
        if self.active.contains(&key) {
            let v = self.found.get(&key).copied().unwrap_or(false);
            self.early.push((key, v));
            return v;
        }
        let types = self.types;
        let Some(d) = find_type(types, n) else {
            self.done.insert(key, self.unknown);
            return self.unknown;
        };
        let params: Vec<(Shared<str>, bool)> = d
            .params
            .iter()
            .zip(key.1.iter())
            .map(|(p, &holds)| (p.name.clone(), holds))
            .collect();
        self.active.push(key.clone());
        let r = d.kind.field_types().any(|f| self.ty(f, &params));
        self.active.pop();
        self.done.insert(key, r);
        r
    }
}
