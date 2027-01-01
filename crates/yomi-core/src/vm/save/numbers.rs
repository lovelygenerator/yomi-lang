//! Comparing states without the numbers their fibers and channels happen to have (for the exploration).

use super::body::*;
use crate::prelude::*;
use crate::value::saved::{SavedNode, SavedValue};

/// The numbers of the fibers of a state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FiberNumbers {
    /// Those the state refers to, in order.
    ids: Vec<u32>,
    /// The number of the fiber spawned last. The next ones follow it.
    last: u32,
}

impl FiberNumbers {
    /// The number, in the state numbered as `self`, of the fiber that has `id` in the same state numbered as `other`.
    pub(crate) fn translate(&self, other: &FiberNumbers, id: u32) -> u32 {
        match other.ids.binary_search(&id) {
            // The handle of no fiber
            _ if id == crate::FiberId::UNSET.get() => id,
            Ok(i) => self.ids.get(i).copied().unwrap_or(id),
            Err(_) => self.spawned(other, id),
        }
    }

    /// [`FiberNumbers::translate`] for one spawned after the state.
    fn spawned(&self, other: &FiberNumbers, id: u32) -> u32 {
        self.last + id.saturating_sub(other.last)
    }

    /// `next`, numbered as a run that goes on from a state numbered as `other`, for one that goes on from `self`.
    pub(crate) fn follow(&self, other: &FiberNumbers, next: &FiberNumbers) -> FiberNumbers {
        FiberNumbers {
            ids: next
                .ids
                .iter()
                .map(|&id| self.translate(other, id))
                .collect(),
            last: self.spawned(other, next.last),
        }
    }
}

/// Replaces each number by its place among those in use, which keeps their order: the lower number runs first.
struct Places(Vec<u32>);

impl Places {
    fn new(mut ids: Vec<u32>) -> Self {
        ids.sort_unstable();
        ids.dedup();
        Places(ids)
    }

    fn put(&self, id: &mut u32) {
        *id = self.0.partition_point(|&x| x < *id) as u32;
    }

    /// For a number only compared with others (`a > *id`), which need not be in use itself.
    fn put_bound(&self, id: &mut u32) {
        *id = (self.0.partition_point(|&x| x <= *id) as u32).saturating_sub(1);
    }
}

impl SaveBody {
    /// Renumbers the fibers and channels by their places among those the body refers to, and gives the numbers the fibers
    /// had. A script cannot read, print or compare the numbers. A body with the inputs of a replay keeps its numbers (the
    /// inputs name fibers that ended).
    pub(in crate::vm) fn compact_numbers(&mut self) -> FiberNumbers {
        let last = self.fibers.last;
        if self.replay.is_some() || (last == 0 && self.fibers.last_channel == 0) {
            return FiberNumbers {
                ids: (0..=last).collect(),
                last,
            };
        }
        let (mut fibers, mut channels) = (vec![0], Vec::new());
        self.each_number(&mut |n| match n {
            Number::Fiber(id) => fibers.push(*id),
            Number::Channel(id) => channels.push(*id),
        });
        let (fibers, channels) = (Places::new(fibers), Places::new(channels));
        self.each_number(&mut |n| match n {
            Number::Fiber(id) => fibers.put(id),
            Number::Channel(id) => channels.put(id),
        });
        let f = &mut self.fibers;
        fibers.put_bound(&mut f.cur_from);
        for x in &mut f.flows {
            fibers.put_bound(&mut x.from);
        }
        f.last = 0;
        f.last_channel = 0;
        FiberNumbers {
            ids: fibers.0,
            last,
        }
    }

    fn each_number(&mut self, f: &mut dyn FnMut(Number<'_>)) {
        self.each_value(&mut |v| {
            in_value(v, f);
            true
        });
        let b = &mut self.fibers;
        f(Number::Fiber(&mut b.cur));
        in_origin(&mut b.cur_origin, f);
        in_scopes(&mut b.cur_scopes, f);
        for x in &mut b.flows {
            f(Number::Fiber(&mut x.id));
            if let Some(id) = &mut x.joining {
                f(Number::Fiber(id));
            }
            if let Some(id) = &mut x.receiving {
                f(Number::Channel(id));
            }
            if let Some((id, _)) = &mut x.sending {
                f(Number::Channel(id));
            }
            for w in &mut x.selecting {
                match w {
                    SavedSelectWait::Join(id) | SavedSelectWait::Command(id) => {
                        f(Number::Fiber(id));
                    }
                    SavedSelectWait::Recv(id) | SavedSelectWait::Send(id, _) => {
                        f(Number::Channel(id));
                    }
                    SavedSelectWait::JoinNext(ids) => {
                        ids.iter_mut().for_each(|id| f(Number::Fiber(id)));
                    }
                    SavedSelectWait::Disabled => {}
                }
            }
            in_scopes(&mut x.scopes, f);
            in_origin(&mut x.origin, f);
        }
        for e in &mut b.ends {
            f(Number::Fiber(&mut e.fiber));
        }
        for w in &mut b.waited {
            f(Number::Fiber(&mut w.fiber));
        }
        for c in &mut b.channels {
            f(Number::Channel(&mut c.id));
            c.subscribers
                .iter_mut()
                .for_each(|id| f(Number::Channel(id)));
        }
    }
}

enum Number<'a> {
    Fiber(&'a mut u32),
    Channel(&'a mut u32),
}

fn in_value(v: &mut SavedValue, f: &mut dyn FnMut(Number<'_>)) {
    for node in &mut v.0 {
        match node {
            SavedNode::Fiber(id) => f(Number::Fiber(id)),
            SavedNode::Channel { id, .. } => f(Number::Channel(id)),
            _ => {}
        }
    }
}

fn in_origin(o: &mut Option<SavedOrigin>, f: &mut dyn FnMut(Number<'_>)) {
    if let Some(o) = o {
        f(Number::Fiber(&mut o.parent));
        f(Number::Fiber(&mut o.via));
        f(Number::Fiber(&mut o.spawner));
    }
}

fn in_scopes(scopes: &mut [Vec<u32>], f: &mut dyn FnMut(Number<'_>)) {
    for id in scopes.iter_mut().flatten() {
        f(Number::Fiber(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(ids: &[u32], last: u32) -> FiberNumbers {
        FiberNumbers {
            ids: ids.to_vec(),
            last,
        }
    }

    #[test]
    fn different_numbers_get_different_places_in_their_order() {
        let places = Places::new(vec![9, 0, 3, 9, 5]);
        let put = |mut id: u32| {
            places.put(&mut id);
            id
        };
        assert_eq!([0, 3, 5, 9].map(put), [0, 1, 2, 3]);
        let bound = |mut id: u32| {
            places.put_bound(&mut id);
            id
        };
        assert_eq!([0, 2, 3, 8, 9, 20].map(bound), [0, 0, 1, 2, 3, 3]);
    }

    #[test]
    fn a_fiber_takes_the_number_at_the_same_place_and_a_later_one_follows_the_last() {
        let (here, there) = (numbers(&[0, 1, 2], 2), numbers(&[0, 3, 7], 9));
        assert_eq!(here.translate(&there, 0), 0);
        assert_eq!(here.translate(&there, 3), 1);
        assert_eq!(here.translate(&there, 7), 2);
        assert_eq!(here.translate(&there, 11), 4);
        assert_eq!(here.translate(&there, 8), 2);
        assert_eq!(here.translate(&there, u32::MAX), u32::MAX);
    }

    #[test]
    fn the_numbers_of_a_run_that_goes_on_are_translated_one_by_one() {
        let (here, there) = (numbers(&[0, 1, 2], 2), numbers(&[0, 3, 7], 9));
        let next = numbers(&[0, 3, 11], 12);
        assert_eq!(here.follow(&there, &next), numbers(&[0, 1, 4], 5));
    }
}
