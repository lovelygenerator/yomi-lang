//! Finds where a `fn` may draw from the random generators of the VM (`spec/host/01-execution/04-run-resume.md` 1.4b).

use crate::prelude::*;

use alloc::collections::BTreeSet;

use crate::base::ops::Action;
use crate::host::registry::Registry;
use crate::program::reach::{Met, Place, Walk};
use crate::program::{Program, RegOp};
use crate::vm::FnEntry;

/// One place where a `fn` may draw from the random generators of the VM ([`Program::random_draws`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RandomDraw {
    /// What draws: `random`, `random_float`, `shuffle` or `choose`, or the official name of a random query
    /// (`rand::between_int`).
    pub name: String,
    /// The module of the script.
    pub module: String,
    /// The `fn` it is written in (for a lambda, the `fn` or label around it).
    pub unit: String,
    /// The line (from 1). For a draw inside the source of a package, the line that calls the package.
    pub line: u32,
}

impl Program {
    /// The places where calling `f` may draw from the random generators of the VM (the main stream and the named
    /// streams), in module order, then line order. Empty when it never does.
    ///
    /// [`Vm::call_fn`](crate::Vm::call_fn) puts the generators back after the call, so a `fn` that draws from them gives
    /// the same values at every call. A host that expects its `fn`s to draw from a generator in their state
    /// (`rand::Rng`) can refuse such a `fn` when it reads the script.
    ///
    /// Follows the `fn`s, methods, operators and lambdas that `f` calls. For a function value or a `dyn` value, follows
    /// everything it can be, so a place that no call reaches may be listed, but none is missed. Give the registry that
    /// the program was compiled with: it tells which commands are random queries.
    pub fn random_draws(&self, f: &FnEntry, registry: &Registry) -> Vec<RandomDraw> {
        let Some(index) = f.index_in(self) else {
            return Vec::new();
        };
        let mut found: BTreeSet<(Place, String)> = BTreeSet::new();
        let mut walk = Walk::new(self, |met, at| {
            let name = match met {
                Met::Op(RegOp::Random { .. }, _) => "random",
                Met::Op(RegOp::RandomFloat { .. }, _) => "random_float",
                Met::Op(RegOp::ListChoose { .. }, _) => "choose",
                Met::Op(RegOp::Mutate { plan, .. }, code)
                    if code.plans[*plan].1 == Action::Shuffle =>
                {
                    "shuffle"
                }
                Met::Native(name) if registry.is_random(name) => name,
                _ => return,
            };
            if let Some(at) = at {
                found.insert((at.clone(), name.to_string()));
            }
        });
        walk.reach(index, None);
        for ty in f.params() {
            walk.values_of(ty, None);
        }
        walk.run();
        let order = |m: u32| (self.is_package_module(m), m);
        let mut found: Vec<(Place, String)> = found.into_iter().collect();
        found.sort_by(|(a, x), (b, y)| {
            (order(a.module), a.line, x, &a.unit).cmp(&(order(b.module), b.line, y, &b.unit))
        });
        found
            .into_iter()
            .map(|(at, name)| RandomDraw {
                name,
                module: self.modules[at.module as usize].clone(),
                unit: at.unit,
                line: at.line,
            })
            .collect()
    }
}
