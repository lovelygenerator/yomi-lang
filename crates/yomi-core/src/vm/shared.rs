//! State that snapshots share with the VM instead of copying: the labels entered, the `once` options chosen and the history
//! of stop points. Taking a snapshot only copies `Arc`s; the VM copies a set the first time it changes it while a snapshot
//! still holds it (copy on write).

use crate::prelude::*;

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::sync::Arc;

use crate::vm::StopRecord;

/// The labels entered (indices into `Program::labels`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct LabelSet(Arc<BTreeSet<u32>>);

impl LabelSet {
    /// Adds a label. Copies the set only when it is shared and the label is new.
    pub(crate) fn insert(&mut self, label: u32) {
        if !self.0.contains(&label) {
            Arc::make_mut(&mut self.0).insert(label);
        }
    }
}

impl core::ops::Deref for LabelSet {
    type Target = BTreeSet<u32>;

    fn deref(&self) -> &BTreeSet<u32> {
        &self.0
    }
}

/// The `once` options chosen, as (label, stable ID). Looking one up does not allocate.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct OnceSet(Arc<BTreeMap<u32, BTreeSet<String>>>);

impl OnceSet {
    /// Whether the option `id` of `label` has been chosen.
    pub(crate) fn contains(&self, label: u32, id: &str) -> bool {
        self.0.get(&label).is_some_and(|ids| ids.contains(id))
    }

    /// Records the option `id` of `label` as chosen. Copies only when shared and new.
    pub(crate) fn insert(&mut self, label: u32, id: &str) {
        if !self.contains(label, id) {
            Arc::make_mut(&mut self.0)
                .entry(label)
                .or_default()
                .insert(id.to_string());
        }
    }

    /// The pairs (label, stable ID), in the order of the pairs.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (u32, &str)> {
        self.0
            .iter()
            .flat_map(|(&l, ids)| ids.iter().map(move |id| (l, id.as_str())))
    }
}

/// How many records the history keeps unshared after the shared chunks before it moves them into a new chunk.
const CHUNK: usize = 16;

/// Records of the history (oldest first) and the chunk of older records before them. Chunks never change once shared:
/// the VM copies a chunk (and the chunks after it) only to change a record that a snapshot also holds.
#[derive(Clone)]
pub(crate) struct Chunk {
    recs: Vec<Arc<StopRecord>>,
    prev: Option<Arc<Chunk>>,
}

impl Drop for Chunk {
    // Drops a long chain of chunks one by one instead of recursively (so a long history cannot overflow the stack).
    fn drop(&mut self) {
        let mut next = self.prev.take();
        while let Some(c) = next {
            match Arc::into_inner(c) {
                Some(mut chunk) => next = chunk.prev.take(),
                None => break,
            }
        }
    }
}

/// The history of stop points: the newest records (`tail`, at most [`CHUNK`] after the last move, never shared) and a
/// chain of chunks of older records that snapshots share.
///
/// A snapshot copies only `tail`; moving `tail` into a chunk moves the records without copying them. Only the newest
/// `len` records count: the chain may go on past them (after going back to a snapshot that showed fewer). When the
/// history reaches twice the limit, the newest `limit` records are put in a new chain (each record is copied once on
/// average).
#[derive(Clone, Default)]
pub(crate) struct History {
    chunks: Option<Arc<Chunk>>,
    tail: Vec<Arc<StopRecord>>,
    len: usize,
    /// Whether some record may belong to a `#[history(local)]` label ([`StopRecord::within`]).
    locals: bool,
}

/// The history held by a snapshot: the newest `len` records of `tail` and the chunks.
#[derive(Clone)]
pub(crate) struct SharedHistory {
    chunks: Option<Arc<Chunk>>,
    tail: Vec<Arc<StopRecord>>,
    len: usize,
    locals: bool,
}

/// Removes the records beyond `limit`: those of `#[history(local)]` labels first, the oldest first. The newest one stays
/// (for a `limit` other than 0).
pub(crate) fn keep_within(items: &mut Vec<Arc<StopRecord>>, limit: usize) {
    let mut over = items.len().saturating_sub(limit);
    let newest = items.len().saturating_sub(1);
    let mut i = 0;
    items.retain(|r| {
        let goes = over > 0 && i < newest && r.within.is_some();
        over -= usize::from(goes);
        i += 1;
        !goes
    });
    items.drain(..over);
}

impl core::fmt::Debug for History {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(self.view().iter()).finish()
    }
}

impl core::fmt::Debug for SharedHistory {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let view = StopHistory {
            chunks: self.chunks.as_deref(),
            tail: &self.tail,
            len: self.len,
        };
        f.debug_list().entries(view.iter()).finish()
    }
}

impl History {
    /// Makes a history from records (oldest first).
    pub(crate) fn from_vec(mut items: Vec<Arc<StopRecord>>) -> Self {
        let len = items.len();
        let locals = items.iter().any(|r| r.within.is_some());
        let mut chunks = None;
        // All but the newest few go in chunks, oldest first
        let keep = match len % CHUNK {
            0 => CHUNK.min(len),
            n => n,
        };
        let tail = items.split_off(len - keep);
        let mut rest = items.into_iter();
        loop {
            let recs: Vec<Arc<StopRecord>> = rest.by_ref().take(CHUNK).collect();
            if recs.is_empty() {
                break;
            }
            chunks = Some(Arc::new(Chunk { recs, prev: chunks }));
        }
        Self {
            chunks,
            tail,
            len,
            locals,
        }
    }

    /// All records held (may be more than are shown).
    pub(crate) fn view(&self) -> StopHistory<'_> {
        StopHistory {
            chunks: self.chunks.as_deref(),
            tail: &self.tail,
            len: self.len,
        }
    }

    /// Adds a record. When the history reaches twice `limit`, keeps only the newest `limit`. While it holds records of
    /// `#[history(local)]` labels, it never goes past `limit`, and those go first ([`keep_within`]).
    pub(crate) fn push(&mut self, record: Arc<StopRecord>, limit: usize) {
        if limit == 0 {
            *self = Self::default();
            return;
        }
        self.locals |= record.within.is_some();
        if self.locals && self.len >= limit {
            let mut view = self.view();
            view.truncate_to_newest(limit);
            let mut items = view.to_vec();
            items.push(record);
            keep_within(&mut items, limit);
            *self = Self::from_vec(items);
            return;
        }
        self.tail.push(record);
        self.len += 1;
        // Cutting the chain would change chunks that snapshots share, so start a new chain in bulk instead
        if self.len >= limit.saturating_mul(2) {
            let mut keep = Vec::with_capacity(limit);
            keep.extend(self.view().newest_first().take(limit).cloned());
            keep.reverse();
            *self = Self::from_vec(keep);
        } else if self.tail.len() > CHUNK {
            // Move all but the newest record (the only one that is changed or removed) into a chunk
            let mut tail = Vec::with_capacity(CHUNK + 1);
            tail.extend(self.tail.pop());
            let recs = core::mem::replace(&mut self.tail, tail);
            self.chunks = Some(Arc::new(Chunk {
                recs,
                prev: self.chunks.take(),
            }));
        }
    }

    /// The newest record that `pred` accepts (to change it, copy it with `Arc::make_mut` if shared). Copies the chunks
    /// from the newest to it if a snapshot shares them.
    pub(crate) fn rfind_mut(
        &mut self,
        pred: impl Fn(&StopRecord) -> bool,
    ) -> Option<&mut Arc<StopRecord>> {
        let mut depth = self.view().newest_first().position(|r| pred(r))?;
        if depth < self.tail.len() {
            let i = self.tail.len() - 1 - depth;
            return Some(&mut self.tail[i]);
        }
        depth -= self.tail.len();
        let mut cur = self.chunks.as_mut()?;
        while depth >= cur.recs.len() {
            depth -= cur.recs.len();
            cur = Arc::make_mut(cur).prev.as_mut()?;
        }
        let recs = &mut Arc::make_mut(cur).recs;
        let i = recs.len() - 1 - depth;
        Some(&mut recs[i])
    }

    /// Removes the newest record that `pred` accepts.
    pub(crate) fn remove_newest(&mut self, pred: impl Fn(&StopRecord) -> bool) {
        let Some(depth) = self.view().newest_first().position(|r| pred(r)) else {
            return;
        };
        if depth < self.tail.len() {
            self.tail.remove(self.tail.len() - 1 - depth);
            self.len -= 1;
        } else {
            let mut items = self.view().to_vec();
            items.remove(items.len() - 1 - depth);
            *self = Self::from_vec(items);
        }
        if self.len == 0 {
            *self = Self::default();
        }
    }

    /// Removes the records of `#[history(local)]` labels that `gone` accepts (given the flow and the depth of the label).
    #[inline(never)]
    pub(crate) fn leave(&mut self, gone: impl Fn(crate::FiberId, u32) -> bool) {
        if !self.locals {
            return;
        }
        let mut items = self.view().to_vec();
        items.retain(|r| r.within.is_none_or(|(f, depth)| !gone(f, depth)));
        *self = Self::from_vec(items);
    }

    /// The newest `limit` records, for a snapshot (copies only `tail`).
    pub(crate) fn share(&self, limit: usize) -> SharedHistory {
        let len = self.len.min(limit);
        let from = self.tail.len().saturating_sub(len);
        SharedHistory {
            chunks: match len > self.tail.len() {
                true => self.chunks.clone(),
                false => None,
            },
            tail: self.tail[from..].to_vec(),
            len,
            locals: self.locals,
        }
    }

    /// Goes back to the history held by a snapshot.
    pub(crate) fn restore(&mut self, snap: &SharedHistory) {
        *self = match snap.len {
            0 => Self::default(),
            _ => {
                let mut tail = Vec::with_capacity(CHUNK + 1);
                tail.extend_from_slice(&snap.tail);
                Self {
                    chunks: snap.chunks.clone(),
                    tail,
                    len: snap.len,
                    locals: snap.locals,
                }
            }
        };
    }
}

/// The history of stop points as the host reads it ([`Vm::history`](crate::Vm::history)), oldest first. It refers to
/// the records the VM and its snapshots share, so reading it copies nothing. Indexing skips whole blocks of records from
/// the newest, and [`iter`](Self::iter) keeps one reference per block of 16 records.
#[derive(Clone, Copy)]
pub struct StopHistory<'a> {
    chunks: Option<&'a Chunk>,
    tail: &'a [Arc<StopRecord>],
    len: usize,
}

impl<'a> StopHistory<'a> {
    /// The number of records.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether there are no records.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The records from the newest to the oldest.
    pub fn newest_first(&self) -> impl Iterator<Item = &'a Arc<StopRecord>> + 'a {
        let mut chunk = self.chunks;
        let mut cur = self.tail.iter().rev();
        let mut left = self.len;
        core::iter::from_fn(move || {
            if left == 0 {
                return None;
            }
            loop {
                if let Some(r) = cur.next() {
                    left -= 1;
                    return Some(r);
                }
                let c = chunk?;
                cur = c.recs.iter().rev();
                chunk = c.prev.as_deref();
            }
        })
    }

    /// The records from the oldest to the newest.
    pub fn iter(&self) -> StopHistoryIter<'a> {
        let in_tail = self.len.min(self.tail.len());
        let newest = &self.tail[self.tail.len() - in_tail..];
        let mut left = self.len - in_tail;
        // The visible parts of the chunks, newest first
        let mut parts = Vec::new();
        let mut chunk = self.chunks;
        while left > 0 {
            let Some(c) = chunk else { break };
            let part = &c.recs[c.recs.len().saturating_sub(left)..];
            left -= part.len();
            parts.push(part);
            chunk = c.prev.as_deref();
        }
        let len = self.len - left;
        let (front, back) = match parts.pop() {
            Some(oldest) => (oldest.iter(), newest.iter()),
            None => (newest.iter(), [].iter()),
        };
        parts.reverse();
        StopHistoryIter {
            middle: parts.into_iter(),
            front,
            back,
            left: len,
        }
    }

    /// The newest record.
    pub fn last(&self) -> Option<&'a Arc<StopRecord>> {
        self.newest_first().next()
    }

    /// The record at `index` (0 is the oldest).
    pub fn get(&self, index: usize) -> Option<&'a Arc<StopRecord>> {
        let mut back = self.len.checked_sub(index.checked_add(1)?)?;
        if let Some(i) = self.tail.len().checked_sub(back + 1) {
            return self.tail.get(i);
        }
        back -= self.tail.len();
        let mut chunk = self.chunks?;
        while back >= chunk.recs.len() {
            back -= chunk.recs.len();
            chunk = chunk.prev.as_deref()?;
        }
        chunk.recs.get(chunk.recs.len() - 1 - back)
    }

    /// Keeps only the newest `n` records.
    pub(crate) fn truncate_to_newest(&mut self, n: usize) {
        self.len = self.len.min(n);
    }

    /// The records, oldest first.
    pub fn to_vec(&self) -> Vec<Arc<StopRecord>> {
        self.iter().cloned().collect()
    }
}

impl core::ops::Index<usize> for StopHistory<'_> {
    type Output = Arc<StopRecord>;

    fn index(&self, index: usize) -> &Arc<StopRecord> {
        match self.get(index) {
            Some(r) => r,
            None => panic!("history index {index} out of range for length {}", self.len),
        }
    }
}

impl PartialEq for StopHistory<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && self.newest_first().eq(other.newest_first())
    }
}

impl PartialEq<[Arc<StopRecord>]> for StopHistory<'_> {
    fn eq(&self, other: &[Arc<StopRecord>]) -> bool {
        self.len == other.len() && self.newest_first().eq(other.iter().rev())
    }
}

impl PartialEq<&[Arc<StopRecord>]> for StopHistory<'_> {
    fn eq(&self, other: &&[Arc<StopRecord>]) -> bool {
        *self == **other
    }
}

impl PartialEq<Vec<Arc<StopRecord>>> for StopHistory<'_> {
    fn eq(&self, other: &Vec<Arc<StopRecord>>) -> bool {
        *self == **other
    }
}

impl core::fmt::Debug for StopHistory<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<'a> IntoIterator for StopHistory<'a> {
    type Item = &'a Arc<StopRecord>;
    type IntoIter = StopHistoryIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// The records of a [`StopHistory`], oldest first ([`StopHistory::iter`]).
#[derive(Clone, Debug)]
pub struct StopHistoryIter<'a> {
    /// The parts between `front` and `back`, oldest first.
    middle: alloc::vec::IntoIter<&'a [Arc<StopRecord>]>,
    front: core::slice::Iter<'a, Arc<StopRecord>>,
    back: core::slice::Iter<'a, Arc<StopRecord>>,
    left: usize,
}

impl<'a> Iterator for StopHistoryIter<'a> {
    type Item = &'a Arc<StopRecord>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(r) = self.front.next() {
                self.left -= 1;
                return Some(r);
            }
            match self.middle.next() {
                Some(part) => self.front = part.iter(),
                None => {
                    let r = self.back.next()?;
                    self.left -= 1;
                    return Some(r);
                }
            }
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left, Some(self.left))
    }
}

impl DoubleEndedIterator for StopHistoryIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        loop {
            if let Some(r) = self.back.next_back() {
                self.left -= 1;
                return Some(r);
            }
            match self.middle.next_back() {
                Some(part) => self.back = part.iter(),
                None => {
                    let r = self.front.next_back()?;
                    self.left -= 1;
                    return Some(r);
                }
            }
        }
    }
}

impl ExactSizeIterator for StopHistoryIter<'_> {}

impl core::iter::FusedIterator for StopHistoryIter<'_> {}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(n: u32) -> Arc<StopRecord> {
        Arc::new(StopRecord {
            label: "".into(),
            kind: Default::default(),
            key: None,
            hash: 0,
            ordinal: n,
            command: "".into(),
            args: Arc::default(),
            values: Arc::default(),
            ret: None,
            fiber: crate::FiberId::MAIN,
            within: None,
        })
    }

    fn ordinals(h: &History) -> Vec<u32> {
        h.view().iter().map(|r| r.ordinal).collect()
    }

    #[test]
    fn snapshot_of_history_restores_the_shown_records() {
        let limit = 50;
        let mut h = History::default();
        let mut snaps = Vec::new();
        for n in 0..300 {
            h.push(rec(n), limit);
            let all = ordinals(&h);
            assert!(all.len() < 2 * limit);
            assert_eq!(all.last(), Some(&n));
            let shown = all[all.len().saturating_sub(limit)..].to_vec();
            snaps.push((h.share(limit), shown));
        }
        // Going back to any snapshot, also after the history moved on, gives the records it showed
        for (snap, shown) in &snaps {
            let mut back = History::default();
            back.restore(snap);
            assert_eq!(&ordinals(&back), shown);
        }
    }

    #[test]
    fn changed_records_do_not_change_snapshots() {
        let mut h = History::default();
        for n in 0..40 {
            h.push(rec(n), 100);
        }
        let before = h.share(100);
        let r = h.rfind_mut(|r| r.ordinal == 3).unwrap();
        Arc::make_mut(r).ret = Some(crate::Value::Int(1));
        assert_eq!(h.view()[3].ret, Some(crate::Value::Int(1)));
        let mut back = History::default();
        back.restore(&before);
        assert_eq!(back.view()[3].ret, None);
        Arc::make_mut(h.rfind_mut(|_| true).unwrap()).ret = Some(crate::Value::Int(2));
        assert_eq!(back.view().last().unwrap().ret, None);
        h.remove_newest(|_| true);
        assert_eq!(ordinals(&h), (0..39).collect::<Vec<_>>());
        back.restore(&h.share(100));
        assert_eq!(back.view(), h.view());
        assert_eq!(back.view()[3].ret, Some(crate::Value::Int(1)));
    }

    #[test]
    fn a_long_history_drops_without_recursion() {
        let mut h = History::default();
        for n in 0..300_000 {
            h.push(rec(n), usize::MAX / 2);
        }
        assert_eq!(h.view().len(), 300_000);
        assert_eq!(h.view().get(299_999).unwrap().ordinal, 299_999);
        drop(h);
    }

    #[test]
    fn a_limit_of_zero_keeps_nothing() {
        let mut h = History::default();
        h.push(rec(1), 0);
        assert!(h.view().is_empty());
        assert!(h.rfind_mut(|_| true).is_none());
    }

    #[test]
    fn the_newest_accepted_record_is_removed_wherever_it_is() {
        let mut h = History::default();
        for n in 0..100 {
            h.push(rec(n), 1000);
        }
        let before = h.share(1000);
        for gone in [99, 98, 3, 0] {
            h.remove_newest(|r| r.ordinal == gone);
        }
        h.remove_newest(|r| r.ordinal == 3);
        let want: Vec<u32> = (0..100).filter(|n| ![0, 3, 98, 99].contains(n)).collect();
        assert_eq!(ordinals(&h), want);
        h.restore(&before);
        assert_eq!(ordinals(&h), (0..100).collect::<Vec<_>>());
    }

    #[test]
    fn records_of_local_labels_go_first_over_the_limit() {
        let mut h = History::default();
        for n in 0..4 {
            h.push(rec(n), 5);
        }
        for n in 4..50 {
            let mut r = rec(n);
            Arc::make_mut(&mut r).within = Some((crate::FiberId::MAIN, 1));
            h.push(r, 5);
            assert_eq!(ordinals(&h), [0, 1, 2, 3, n]);
        }
        h.leave(|_, depth| depth == 2);
        assert_eq!(ordinals(&h).len(), 5);
        h.leave(|_, depth| depth == 1);
        assert_eq!(ordinals(&h), [0, 1, 2, 3]);
    }

    /// Every way of reading `view` gives the records of `want`.
    fn assert_reads_like(view: StopHistory<'_>, want: &[Arc<StopRecord>]) {
        let n = want.len();
        let ids = |rs: Vec<&Arc<StopRecord>>| rs.iter().map(|r| r.ordinal).collect::<Vec<_>>();
        let want_ids = ids(want.iter().collect());
        assert_eq!(ids(view.iter().collect()), want_ids);
        assert_eq!(ids(view.into_iter().collect()), want_ids);
        assert_eq!(
            ids(view.iter().rev().collect()),
            ids(want.iter().rev().collect())
        );
        for (i, w) in want.iter().enumerate() {
            assert_eq!(view.get(i).map(|r| r.ordinal), Some(w.ordinal), "index {i}");
        }
        assert!(view.get(n).is_none());
        assert!(view.get(usize::MAX).is_none());
        // Taking from both ends meets in the middle with the right count
        let mut it = view.iter();
        let (mut front, mut back) = (0, n);
        while it.len() > 0 {
            if (front + back) % 3 == 0 {
                assert_eq!(it.next().map(|r| r.ordinal), Some(want[front].ordinal));
                front += 1;
            } else {
                back -= 1;
                assert_eq!(it.next_back().map(|r| r.ordinal), Some(want[back].ordinal));
            }
            assert_eq!(it.len(), back - front);
        }
        assert_eq!(front, back);
        assert!(it.next().is_none() && it.next_back().is_none());
    }

    #[test]
    fn shown_part_of_a_history_reads_the_same_every_way() {
        let mut h = History::default();
        let mut all = Vec::new();
        for n in 0..100 {
            let r = rec(n);
            h.push(r.clone(), 1000);
            all.push(r);
            for shown in [0, 1, 2, 15, 16, 17, 33, 50, 99, 100, 200] {
                let mut view = h.view();
                view.truncate_to_newest(shown);
                let from = all.len().saturating_sub(shown);
                assert_reads_like(view, &all[from..]);
            }
        }
    }

    /// Random pushes, removals, changes, snapshots and restores give the same records as a plain list.
    #[test]
    fn history_matches_a_plain_list() {
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n
        };
        for limit in [1usize, 3, 31, 32, 33, 70] {
            let mut h = History::default();
            let mut model: Vec<Arc<StopRecord>> = Vec::new();
            let mut snaps: Vec<(SharedHistory, Vec<Arc<StopRecord>>)> = Vec::new();
            for step in 0..4000u32 {
                match next(10) {
                    0..=4 => {
                        let r = rec(step);
                        h.push(r.clone(), limit);
                        model.push(r);
                        if model.len() >= 2 * limit {
                            model.drain(..model.len() - limit);
                        }
                    }
                    5 => {
                        let want = next(3) as u32;
                        h.remove_newest(|r| r.ordinal % 3 == want);
                        if let Some(i) = model.iter().rposition(|r| r.ordinal % 3 == want) {
                            model.remove(i);
                        }
                    }
                    6 => {
                        let want = next(5) as u32;
                        let got = h.rfind_mut(|r| r.ordinal % 5 == want);
                        let m = model.iter_mut().rev().find(|r| r.ordinal % 5 == want);
                        assert_eq!(got.is_some(), m.is_some());
                        if let (Some(g), Some(m)) = (got, m) {
                            Arc::make_mut(g).ret = Some(crate::Value::Int(step.into()));
                            Arc::make_mut(m).ret = Some(crate::Value::Int(step.into()));
                        }
                    }
                    7 => {
                        let shown = model[model.len().saturating_sub(limit)..].to_vec();
                        snaps.push((h.share(limit), shown));
                    }
                    8 if !snaps.is_empty() => {
                        let (snap, shown) = &snaps[next(snaps.len() as u64) as usize];
                        h.restore(snap);
                        model = shown.clone();
                    }
                    _ => {
                        if let Some(l) = h.rfind_mut(|_| true) {
                            Arc::make_mut(l).ret = None;
                            Arc::make_mut(model.last_mut().unwrap()).ret = None;
                        }
                    }
                }
                assert_eq!(h.view(), model, "limit {limit}, step {step}");
                if step % 97 == 0 {
                    assert_reads_like(h.view(), &model);
                }
                assert!(h.tail.len() <= CHUNK + 1);
            }
            // The snapshots were not changed by later changes
            for (snap, shown) in &snaps {
                let mut back = History::default();
                back.restore(snap);
                assert_eq!(back.view(), *shown);
            }
        }
    }
}
