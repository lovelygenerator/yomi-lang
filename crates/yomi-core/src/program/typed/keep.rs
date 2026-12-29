//! Keeps the numbers read and written through a place in words, so that reading them again does not follow the place.

use super::*;

/// The most fields that are followed in one `fn`.
const MOST: usize = 32;

/// A number that is kept: a place and the fields to follow from it.
type Key = (PlaceRef, Box<[u32]>);

/// The typed code while it is made.
pub(super) struct Keep<'a> {
    pub ops: &'a mut [TypedOp],
    pub loads: &'a mut [Load],
    pub stores: &'a mut [Store],
    pub nexts: &'a [Next],
    /// The number of `&mut` parameters: the places after them are of expanded bodies.
    pub refs: u32,
}

impl Keep<'_> {
    /// Follows the code from `starts`, and makes a [`TypedOp::Load`] of a number that is known on every way to it a copy of
    /// the word that `word` gives for it. The writes still go to the place, so that leaving needs nothing.
    pub(super) fn run(mut self, starts: &[usize], mut word: impl FnMut() -> Option<u8>) {
        let mut keys: Vec<Key> = Vec::new();
        for load in self.loads.iter() {
            let known = keys
                .iter()
                .any(|(p, f)| *p == load.place && *f == load.path);
            if !known && keys.len() < MOST && !matches!(load.place, PlaceRef::Host(_)) {
                keys.push((load.place, load.path.clone()));
            }
        }
        if keys.is_empty() {
            return;
        }
        let known = self.known(&keys, starts);
        let mut words = alloc::vec![None; keys.len()];
        for (op, known) in self.ops.iter_mut().zip(&known) {
            let TypedOp::Load { dst, i } = *op else {
                continue;
            };
            let load = &self.loads[i as usize];
            let Some(k) = position(&keys, load).filter(|k| known & (1 << k) != 0) else {
                continue;
            };
            if words[k].is_none() {
                words[k] = word();
            }
            if let Some(src) = words[k] {
                *op = TypedOp::Copy { dst, src };
            }
        }
        for load in self.loads.iter_mut() {
            load.keep = position(&keys, load).and_then(|k| words[k]);
        }
        for store in self.stores.iter_mut() {
            store.keep = written(&keys, store).and_then(|k| words[k]);
        }
    }

    /// For each instruction, which of the numbers have their word up to date before it (a bit for each).
    fn known(&mut self, keys: &[Key], starts: &[usize]) -> Vec<u32> {
        let mut known = alloc::vec![u32::MAX; self.ops.len()];
        let mut due = alloc::vec![false; self.ops.len()];
        for &pc in starts {
            known[pc] = 0;
            due[pc] = true;
        }
        let mut pc = starts.iter().copied().min().unwrap_or(0);
        // What was reached with less known than now is looked at again
        let mut seen = due.clone();
        while pc < due.len() {
            if !core::mem::take(&mut due[pc]) {
                pc += 1;
                continue;
            }
            let after = self.after(keys, pc, known[pc]);
            let next = &self.nexts[pc];
            let ways = (next.fall.then_some(pc + 1).into_iter()).chain(next.to.map(|t| t as usize));
            let mut first = pc + 1;
            for to in ways.filter(|to| *to < self.ops.len()) {
                let less = known[to] & after;
                if less != known[to] || !seen[to] {
                    known[to] = less;
                    seen[to] = true;
                    due[to] = true;
                    first = first.min(to);
                }
            }
            pc = first;
        }
        known
    }

    fn after(&self, keys: &[Key], pc: usize, known: u32) -> u32 {
        // Those that `f` does not hold for
        let without = |f: &dyn Fn(&Key) -> bool| {
            let gone = keys.iter().enumerate().filter(|(_, key)| f(key));
            gone.fold(known, |known, (k, _)| known & !(1 << k))
        };
        match &self.ops[pc] {
            TypedOp::Load { i, .. } => {
                let k = position(keys, &self.loads[*i as usize]);
                known | k.map_or(0, |k| 1 << k)
            }
            TypedOp::Store { i } => {
                let store = &self.stores[*i as usize];
                let set = written(keys, store).map_or(0, |k| 1 << k);
                without(&|(place, path)| may_write(store, *place, path)) | set
            }
            // The places of the expanded body are new ones, and the variables they start from may change
            TypedOp::InlineCallReal { .. } | TypedOp::InlineReturnReal { .. } => {
                without(&|(place, _)| matches!(place, PlaceRef::Ref(k) if *k >= self.refs))
            }
            TypedOp::Call { .. } => 0,
            TypedOp::PushRef { .. }
            | TypedOp::Field { .. }
            | TypedOp::FieldArith { .. }
            | TypedOp::CheckItem { .. }
            | TypedOp::Item { .. }
            | TypedOp::ItemField { .. }
            | TypedOp::ItemArith { .. }
            | TypedOp::Len { .. } => known,
            op if on_words(op) => known,
            _ => 0,
        }
    }
}

fn position(keys: &[Key], load: &Load) -> Option<usize> {
    keys.iter()
        .position(|(place, path)| *place == load.place && *path == load.path)
}

/// The number that the instruction writes.
fn written(keys: &[Key], store: &Store) -> Option<usize> {
    let fields = |path: &[u32]| {
        let steps = store.path.iter().map(|(step, _)| *step);
        steps.eq(path.iter().map(|f| PathStep::Field(*f)))
    };
    keys.iter()
        .position(|(place, path)| *place == store.place && fields(path))
}

/// Whether the instruction may write the number at the end of the path, by way of any place.
fn may_write(store: &Store, place: PlaceRef, path: &[u32]) -> bool {
    match (store.place, place) {
        (a, b) if a == b => {
            // Fields of one `struct` that are not the same are apart
            let steps = store.path.iter().zip(path);
            !steps
                .into_iter()
                .any(|((step, _), f)| matches!(step, PathStep::Field(s) if s != f))
        }
        (PlaceRef::Global(_), PlaceRef::Global(_)) | (PlaceRef::Local(_), PlaceRef::Global(_)) => {
            false
        }
        _ => true,
    }
}
