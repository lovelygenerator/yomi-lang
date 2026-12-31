//! The contents of a `map` (`MapData`). Insertion order and an index, sharing and copy on write, and incremental tracking
//! of the total size.

use crate::prelude::*;
use alloc::collections::BTreeMap;

use super::*;
use hashbrown::HashTable;

/// The contents of a `map`. Holds pairs of keys and values in insertion order, with an index for looking up keys (key →
/// where the pair is stored).
///
/// - Lookup, update, insertion and removal take time proportional to the size of the key (not a linear search). Keys are
///   compared and hashed as values, without converting them to strings.
/// - Removal only empties the slot of the pair, without shifting the pairs after it. When the holes exceed the number of
///   pairs, they are compacted at once (amortized constant time per removal). [`MapData::entries`] goes through the pairs
///   in insertion order, skipping holes.
/// - Cloning only shares the `Arc` (the first update after cloning copies the contents). Reading a huge `map` does not
///   mean copying the whole thing every time. A clone is independent of the original (value semantics).
/// - The index is not saved. It is rebuilt on restore (`From<Vec<_>>`, `Deserialize`).
/// - Keeps the total size of the pairs (the estimate of [`Value::approx_bytes`]) incrementally, so checking value sizes is
///   not proportional to the size of the `map`. When a value inside nesting is updated, the outer side reports it with
///   `adjust_bytes` (within the crate).
/// - `==` does not compare insertion order (equal if they have the same values for the same keys).
#[derive(Clone, Default)]
pub struct MapData(Arc<MapInner>);

/// Shows only the sequence of pairs (`[(key, value), …]`), without the index or holes (so the output is stable).
impl core::fmt::Debug for MapData {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(self.entries()).finish()
    }
}

/// The contents of a `map` (pairs, index, total size).
#[derive(Clone, Default)]
pub(super) struct MapInner {
    /// The slots of pairs (in insertion order). Removed slots stay as `None`, and are compacted when holes exceed `live`.
    /// The last slot is never a hole (it shrinks when a removal empties the end).
    slots: Vec<Option<Slot>>,
    /// Key hash → index into `slots`. The key itself lives only in `slots`.
    index: HashTable<usize>,
    /// The number of pairs (the number of `Some` in `slots`).
    live: usize,
    /// The total size of the pairs (the sum of [`Value::approx_bytes`] of keys and values, not including the 24 of the `map`
    /// itself). On each update, only the change is added or subtracted (no recounting).
    bytes: usize,
    /// Whether `index` and the hashes of the slots are made. Until then, every key is the `int` that is the number of its
    /// slot (keys given in the order 0, 1, 2, …), and a key is found without a hash.
    hashed: bool,
    /// The keys in order, in place of `index` once a lookup met too many keys of another value in its way
    /// ([`MAX_COLLISIONS`]). The hash is fixed, so keys can be chosen that all collide.
    sorted: Option<BTreeMap<String, usize>>,
}

/// Other keys that a lookup may meet (those with the same 7 bits of the hash) before the `map` changes to `sorted`. With
/// keys that nobody chose, meeting even 4 is rare.
const MAX_COLLISIONS: usize = 16;

#[derive(Clone)]
struct Slot {
    pair: (Value, Value),
    /// The hash of the key. Kept so keys need not be rehashed when compacting.
    hash: u64,
}

/// The iterator returned by [`MapData::entries`] that goes through the pairs in insertion order (skipping holes left by
/// removals).
#[derive(Clone)]
pub struct MapEntries<'a> {
    slots: core::slice::Iter<'a, Option<Slot>>,
    remaining: usize,
}

impl<'a> Iterator for MapEntries<'a> {
    type Item = &'a (Value, Value);
    fn next(&mut self) -> Option<Self::Item> {
        let e = self.slots.by_ref().flatten().next()?;
        self.remaining -= 1;
        Some(&e.pair)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.remaining, Some(self.remaining))
    }
}

impl DoubleEndedIterator for MapEntries<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let e = self.slots.by_ref().rev().flatten().next()?;
        self.remaining -= 1;
        Some(&e.pair)
    }
}

impl ExactSizeIterator for MapEntries<'_> {}

impl core::iter::FusedIterator for MapEntries<'_> {}

/// Shows the sequence of remaining pairs.
impl core::fmt::Debug for MapEntries<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(self.clone()).finish()
    }
}

impl MapData {
    /// The contents to change, copied first if shared (the copy is recorded for the cost).
    fn inner_mut(&mut self) -> &mut MapInner {
        if Arc::strong_count(&self.0) > 1 {
            note_copy(self.0.live);
        }
        Arc::make_mut(&mut self.0)
    }

    /// An empty `map`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes one from a sequence of pairs. If a key repeats, the later value updates it (the position stays the first one).
    pub fn from_pairs(pairs: Vec<(Value, Value)>) -> Self {
        let mut inner = MapInner {
            slots: Vec::with_capacity(pairs.len()),
            index: HashTable::with_capacity(pairs.len()),
            live: 0,
            bytes: 0,
            hashed: false,
            sorted: None,
        };
        for (k, v) in pairs {
            inner.upsert(k, v);
        }
        Self(Arc::new(inner))
    }

    /// Goes through the pairs in insertion order.
    pub fn entries(&self) -> MapEntries<'_> {
        MapEntries {
            slots: self.0.slots.iter(),
            remaining: self.0.live,
        }
    }

    /// Goes through the pairs in insertion order (same as [`MapData::entries`]).
    pub fn iter(&self) -> MapEntries<'_> {
        self.entries()
    }

    /// The number of pairs.
    pub fn len(&self) -> usize {
        self.0.live
    }

    /// Whether there are no pairs.
    pub fn is_empty(&self) -> bool {
        self.0.live == 0
    }

    /// Takes the pairs out (in insertion order). Does not copy the pairs if not shared.
    pub fn into_entries(self) -> Vec<(Value, Value)> {
        match Arc::try_unwrap(self.0) {
            Ok(inner) => inner.slots.into_iter().flatten().map(|s| s.pair).collect(),
            Err(shared) => shared
                .slots
                .iter()
                .flatten()
                .map(|s| s.pair.clone())
                .collect(),
        }
    }

    /// Whether the key exists.
    pub fn contains_key(&self, key: &Value) -> bool {
        self.slot(key).is_some()
    }

    /// The value of the key.
    pub fn get(&self, key: &Value) -> Option<&Value> {
        self.slot(key).map(|i| &self.0.entry(i).1)
    }

    /// The slot of the key's pair (passed to `value_mut` and `remove_at`; it may change on insertion and removal).
    pub(crate) fn slot(&self, key: &Value) -> Option<usize> {
        if !self.0.hashed {
            return self.0.find_in_order(key);
        }
        self.0.find(hash_of(key), key)
    }

    /// The slot of the key's pair. If missing, returns the hash of the key (passed to [`MapData::push_hashed`], so the hash is
    /// not computed twice).
    pub(crate) fn slot_or_hash(&self, key: &Value) -> Result<usize, u64> {
        if !self.0.hashed {
            // The hash is made when the pair is added, if it is needed then
            return self.0.find_in_order(key).ok_or(0);
        }
        let hash = hash_of(key);
        self.0.find(hash, key).ok_or(hash)
    }

    /// Compacts the holes left by removals, if any (copies the contents first if shared). Used for the copy that a `for`
    /// iterates. After compacting, slots match positions in insertion order, so positions do not change across save and load.
    pub(crate) fn compact_for_iteration(&mut self) {
        if self.0.live != self.0.slots.len() {
            self.inner_mut().compact();
        }
    }

    /// The pair in slot `i` (`None` if out of range or a hole left by a removal).
    pub(crate) fn entry_at(&self, i: usize) -> Option<&(Value, Value)> {
        self.0.slots.get(i)?.as_ref().map(|s| &s.pair)
    }

    /// Appends a pair to the end when `slot_or_hash` returned a hash (the key is missing).
    pub(crate) fn push_hashed(&mut self, hash: u64, key: Value, value: Value) {
        self.inner_mut().push_entry(hash, key, value);
    }

    /// Returns the value in slot `i` in a mutable form (copies the contents first if shared).
    pub(crate) fn value_mut(&mut self, i: usize) -> &mut Value {
        &mut self.inner_mut().slots[i].as_mut().expect("組がある").pair.1
    }

    /// If the key is missing, appends it and returns `true`; otherwise does nothing and returns `false`.
    pub(crate) fn push_new(&mut self, key: Value, value: Value) -> bool {
        match self.slot_or_hash(&key) {
            Ok(_) => false,
            Err(hash) => {
                self.inner_mut().push_entry(hash, key, value);
                true
            }
        }
    }

    /// Whether a change would copy the contents first.
    pub(crate) fn is_shared(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }

    /// The total size of the pairs (not including the 24 of the `map` itself).
    pub(crate) fn content_bytes(&self) -> usize {
        self.0.bytes
    }

    /// After updating a value inside (modified via `value_mut`), corrects the total size of the pairs as having decreased by
    /// `shrink` and increased by `grow`.
    pub(crate) fn adjust_bytes(&mut self, shrink: usize, grow: usize) {
        let inner = self.inner_mut();
        inner.bytes = (inner.bytes + grow).saturating_sub(shrink);
    }

    /// Removes the pair in slot `i` (makes it a hole; compacts when there are too many holes).
    pub(crate) fn remove_at(&mut self, i: usize) -> (Value, Value) {
        let inner = self.inner_mut();
        let Slot { pair: (k, v), hash } = inner.slots[i].take().expect("組がある");
        inner.live -= 1;
        inner.bytes = inner
            .bytes
            .saturating_sub(k.approx_bytes() + v.approx_bytes());
        if let Some(sorted) = &mut inner.sorted {
            sorted.remove(&k.key_repr());
        } else if inner.hashed {
            inner
                .index
                .find_entry(hash, |&j| j == i)
                .expect("索引にある")
                .remove();
        }
        while matches!(inner.slots.last(), Some(None)) {
            inner.slots.pop();
        }
        if inner.slots.len() - inner.live > inner.live.max(COMPACT_MIN) {
            inner.compact();
        }
        (k, v)
    }

    /// Whether it shares the same `Arc` (to confirm that a clone did not copy the contents; for tests).
    #[doc(hidden)]
    pub fn shares_storage_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Empties it.
    pub(crate) fn clear(&mut self) {
        self.0 = Arc::new(MapInner::default());
    }

    /// Whether the index, the order and the total size are consistent (for tests).
    #[doc(hidden)]
    pub fn is_consistent(&self) -> bool {
        let inner = &*self.0;
        let holes = inner.slots.len() - inner.live;
        inner.bytes
            == self
                .entries()
                .map(|(k, v)| k.approx_bytes() + v.approx_bytes())
                .sum::<usize>()
            && inner.slots.iter().flatten().count() == inner.live
            && match &inner.sorted {
                Some(sorted) => sorted.len() == inner.live && inner.index.is_empty(),
                None => inner.index.len() == if inner.hashed { inner.live } else { 0 },
            }
            && !matches!(inner.slots.last(), Some(None))
            && holes <= inner.live.max(COMPACT_MIN)
            && inner.slots.iter().enumerate().all(|(i, e)| {
                e.as_ref().is_none_or(|s| {
                    (!inner.hashed || s.hash == hash_of(&s.pair.0))
                        && self.slot(&s.pair.0) == Some(i)
                })
            })
    }
}

/// With fewer holes than this, do not compact even if there are few pairs (so small `map`s do not compact repeatedly).
const COMPACT_MIN: usize = 8;

impl MapInner {
    fn entry(&self, i: usize) -> &(Value, Value) {
        &self.slots[i].as_ref().expect("組がある").pair
    }

    /// The slot of the key while the keys are the numbers of their slots.
    #[inline]
    fn find_in_order(&self, key: &Value) -> Option<usize> {
        let Value::Int(n) = key else {
            return None;
        };
        let i = usize::try_from(*n).ok()?;
        matches!(self.slots.get(i), Some(Some(_))).then_some(i)
    }

    /// Makes the hashes and the index, from when a key is not the number of its slot.
    #[cold]
    fn make_index(&mut self) {
        self.hashed = true;
        for s in self.slots.iter_mut().flatten() {
            s.hash = hash_of(&s.pair.0);
        }
        self.index.clear();
        self.index.reserve(self.live, |_| 0);
        let slots = &self.slots;
        for (i, s) in slots.iter().enumerate() {
            if let Some(s) = s {
                self.index
                    .insert_unique(s.hash, i, |&j| slots[j].as_ref().expect("組がある").hash);
            }
        }
    }

    fn find(&self, hash: u64, key: &Value) -> Option<usize> {
        if let Some(sorted) = &self.sorted {
            return sorted.get(&key.key_repr()).copied();
        }
        self.find_counting(hash, key).0
    }

    /// The slot of the key, and how many other keys were met.
    #[inline]
    fn find_counting(&self, hash: u64, key: &Value) -> (Option<usize>, usize) {
        let slots = &self.slots;
        let mut met = 0;
        let found = self.index.find(hash, |&i| {
            let same = slots[i]
                .as_ref()
                .is_some_and(|s| s.hash == hash && key_eq(&s.pair.0, key));
            met += usize::from(!same);
            same
        });
        (found.copied(), met)
    }

    #[cold]
    fn sort_keys(&mut self) {
        self.index = HashTable::new();
        let keys = self.slots.iter().enumerate();
        self.sorted = Some(
            keys.filter_map(|(i, s)| Some((s.as_ref()?.pair.0.key_repr(), i)))
                .collect(),
        );
    }

    /// If the key exists, replaces the value; otherwise appends it (also updates the total size).
    fn upsert(&mut self, key: Value, value: Value) {
        let (hash, found) = if self.hashed {
            let hash = hash_of(&key);
            (hash, self.find(hash, &key))
        } else {
            (0, self.find_in_order(&key))
        };
        match found {
            Some(i) => {
                let slot = &mut self.slots[i].as_mut().expect("組がある").pair.1;
                self.bytes =
                    (self.bytes + value.approx_bytes()).saturating_sub(slot.approx_bytes());
                *slot = value;
            }
            None => self.push_entry(hash, key, value),
        }
    }

    /// Appends the pair of a new key to the end (the caller makes sure the key is missing).
    fn push_entry(&mut self, hash: u64, key: Value, value: Value) {
        self.bytes += key.approx_bytes() + value.approx_bytes();
        let mut hash = hash;
        if !self.hashed {
            if matches!(key, Value::Int(n) if usize::try_from(n) == Ok(self.slots.len())) {
                self.slots.push(Some(Slot {
                    pair: (key, value),
                    hash: 0,
                }));
                self.live += 1;
                return;
            }
            self.make_index();
            hash = hash_of(&key);
        }
        // Every key of a chain went in behind the others, so chains are found here before they grow
        if self.sorted.is_none() && self.find_counting(hash, &key).1 > MAX_COLLISIONS {
            self.sort_keys();
        }
        if let Some(sorted) = &mut self.sorted {
            sorted.insert(key.key_repr(), self.slots.len());
            self.slots.push(Some(Slot {
                pair: (key, value),
                hash,
            }));
            self.live += 1;
            return;
        }
        let slots = &self.slots;
        self.index.insert_unique(hash, slots.len(), |&i| {
            slots[i].as_ref().expect("組がある").hash
        });
        self.slots.push(Some(Slot {
            pair: (key, value),
            hash,
        }));
        self.live += 1;
    }

    /// Compacts the holes and rebuilds the index (keeps the order; uses the stored hashes without rehashing keys).
    fn compact(&mut self) {
        if !self.hashed {
            // The slots move, so the keys are no longer their numbers
            self.slots.retain(Option::is_some);
            self.make_index();
            return;
        }
        self.slots.retain(Option::is_some);
        if self.sorted.is_some() {
            self.sort_keys();
            return;
        }
        self.index.clear();
        let slots = &self.slots;
        for (i, s) in slots.iter().flatten().enumerate() {
            self.index
                .insert_unique(s.hash, i, |&j| slots[j].as_ref().expect("組がある").hash);
        }
    }
}

fn hash_of(key: &Value) -> u64 {
    use core::hash::{BuildHasher, Hasher};
    let mut h = rustc_hash::FxBuildHasher.build_hasher();
    hash_key(key, &mut h);
    h.finish()
}

/// The hash of a key. Keys that are equal by [`key_eq`] have the same hash.
fn hash_key<H: core::hash::Hasher>(v: &Value, h: &mut H) {
    use core::hash::Hash;
    match v {
        Value::Int(n) => (0u8, n).hash(h),
        Value::Bool(b) => (1u8, b).hash(h),
        Value::Char(c) => (7u8, c).hash(h),
        Value::Str(t) => (2u8, &**t).hash(h),
        Value::Identity(i) => (3u8, &i.id, &i.name).hash(h),
        Value::Struct(st) | Value::Tuple(st) => {
            (4u8, st.ty(), st.values().len()).hash(h);
            for f in st.values() {
                hash_key(f, h);
            }
        }
        Value::Enum(e) => {
            (5u8, e.ty(), e.variant(), e.args().len()).hash(h);
            for a in e.args() {
                hash_key(a, h);
            }
        }
        // Types that cannot be keys (rejected by type checking). Uses the same equivalence as `key_repr`
        other => (6u8, other.key_repr()).hash(h),
    }
}

/// Whether two keys are equal (the same as equal `key_repr`; for `struct`s, field names are not compared).
fn key_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Int(x), Value::Int(y)) => x == y,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Char(x), Value::Char(y)) => x == y,
        (Value::Str(x), Value::Str(y)) => x == y,
        (Value::Identity(x), Value::Identity(y)) => x.id == y.id && x.name == y.name,
        (Value::Struct(s1), Value::Struct(s2)) | (Value::Tuple(s1), Value::Tuple(s2)) => {
            s1.ty() == s2.ty()
                && s1.values().len() == s2.values().len()
                && s1
                    .values()
                    .iter()
                    .zip(s2.values())
                    .all(|(x, y)| key_eq(x, y))
        }
        (Value::Enum(e1), Value::Enum(e2)) => {
            e1.ty() == e2.ty()
                && e1.variant() == e2.variant()
                && e1.args().len() == e2.args().len()
                && e1.args().iter().zip(e2.args()).all(|(x, y)| key_eq(x, y))
        }
        (
            Value::Int(_)
            | Value::Bool(_)
            | Value::Str(_)
            | Value::Identity(_)
            | Value::Struct(_)
            | Value::Tuple(_)
            | Value::Enum(_),
            _,
        )
        | (
            _,
            Value::Int(_)
            | Value::Bool(_)
            | Value::Str(_)
            | Value::Identity(_)
            | Value::Struct(_)
            | Value::Tuple(_)
            | Value::Enum(_),
        ) => false,
        _ => a.key_repr() == b.key_repr(),
    }
}

impl<'a> IntoIterator for &'a MapData {
    type Item = &'a (Value, Value);
    type IntoIter = MapEntries<'a>;
    fn into_iter(self) -> Self::IntoIter {
        self.entries()
    }
}

impl From<Vec<(Value, Value)>> for MapData {
    fn from(pairs: Vec<(Value, Value)>) -> Self {
        Self::from_pairs(pairs)
    }
}

impl PartialEq for MapData {
    fn eq(&self, other: &Self) -> bool {
        if Arc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        // Insertion order is not compared (keys do not repeat, so they are equal if every pair of one is in the other)
        self.len() == other.len()
            && self
                .iter()
                .all(|(k, v)| other.get(k).is_some_and(|v2| v == v2))
    }
}

impl Serialize for MapData {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        ser.collect_seq(self.entries())
    }
}

impl<'de> Deserialize<'de> for MapData {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        Ok(Self::from_pairs(Vec::<(Value, Value)>::deserialize(de)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(m: &MapData) -> Vec<Value> {
        m.entries().map(|(k, _)| k.clone()).collect()
    }

    #[test]
    fn iteration_and_lookup_work_in_insertion_order_after_removal() {
        let mut m = MapData::new();
        for i in 0..10 {
            assert!(m.push_new(Value::Int(i), Value::Int(i * 10)));
        }
        for i in [0, 5, 9, 3] {
            let p = m.slot(&Value::Int(i)).unwrap();
            m.remove_at(p);
            assert!(m.is_consistent());
        }
        assert_eq!(keys(&m), [1, 2, 4, 6, 7, 8].map(Value::Int).to_vec());
        assert_eq!(m.len(), 6);
        assert_eq!(m.entries().len(), 6);
        assert_eq!(m.entries().next_back().map(|e| &e.0), Some(&Value::Int(8)));
        assert_eq!(m.get(&Value::Int(7)), Some(&Value::Int(70)));
        assert!(!m.contains_key(&Value::Int(5)));
        m.push_new(Value::Int(5), Value::Int(0));
        assert_eq!(keys(&m).last(), Some(&Value::Int(5)));
        assert!(m.is_consistent());
    }

    #[test]
    fn compacts_when_holes_grow() {
        let mut m = MapData::new();
        for i in 0..100 {
            m.push_new(Value::Int(i), Value::Int(i));
        }
        for i in 0..90 {
            let p = m.slot(&Value::Int(i)).unwrap();
            m.remove_at(p);
            assert!(m.is_consistent(), "{i}");
        }
        assert!(m.0.slots.len() <= 10 + COMPACT_MIN);
        assert_eq!(keys(&m), (90..100).map(Value::Int).collect::<Vec<_>>());
        for i in 90..100 {
            let p = m.slot(&Value::Int(i)).unwrap();
            m.remove_at(p);
        }
        assert!(m.is_empty() && m.0.slots.is_empty() && m.is_consistent());
    }

    #[test]
    fn removing_from_shared_clone_does_not_affect_original() {
        let mut a = MapData::from_pairs((0..20).map(|i| (Value::Int(i), Value::Int(i))).collect());
        let b = a.clone();
        let p = a.slot(&Value::Int(3)).unwrap();
        a.remove_at(p);
        assert_eq!(b.len(), 20);
        assert!(b.contains_key(&Value::Int(3)) && !a.contains_key(&Value::Int(3)));
        assert!(a.is_consistent() && b.is_consistent());
    }

    #[test]
    fn key_equality_matches_string_representation() {
        let s = |t: &str| Value::Str(t.into());
        let st = |name: &str, v: i64| {
            Value::Struct(Shared::new(StructValue::from_pairs(
                "点",
                [(name, Value::Int(v))],
            )))
        };
        let vals = [
            Value::Int(1),
            Value::Bool(true),
            s("1"),
            s("i1;"),
            st("x", 1),
            st("y", 1),
            st("x", 2),
            Value::Float(1.0),
        ];
        for a in &vals {
            for b in &vals {
                let same = a.key_repr() == b.key_repr();
                assert_eq!(key_eq(a, b), same, "{a:?} と {b:?}");
                if same {
                    assert_eq!(hash_of(a), hash_of(b), "{a:?} と {b:?}");
                }
            }
        }
    }

    /// A sequence of pairs in insertion order, which a `map` has to behave as.
    fn apply(model: &mut Vec<(i64, i64)>, m: &mut MapData, op: u64, key: i64, value: i64) {
        let at = model.iter().position(|p| p.0 == key);
        let k = Value::Int(key);
        assert_eq!(m.slot(&k).is_some(), at.is_some());
        match op {
            // Sets
            0..=5 => match m.slot_or_hash(&k) {
                Ok(i) => {
                    *m.value_mut(i) = Value::Int(value);
                    model[at.unwrap()].1 = value;
                }
                Err(hash) => {
                    m.push_hashed(hash, k, Value::Int(value));
                    model.push((key, value));
                }
            },
            6 => {
                assert_eq!(m.push_new(k, Value::Int(value)), at.is_none());
                if at.is_none() {
                    model.push((key, value));
                }
            }
            7 | 8 => {
                if let Some(i) = m.slot(&k) {
                    assert_eq!(m.remove_at(i), (k, Value::Int(model.remove(at.unwrap()).1)));
                }
            }
            9 => m.compact_for_iteration(),
            10 => {
                // A copy that shares the content is not changed by what follows
                let (kept, before) = (m.clone(), model.clone());
                apply(model, m, value as u64 % 9, key, value);
                assert!(kept.is_consistent());
                let pairs: Vec<_> = kept.entries().cloned().collect();
                let expected: Vec<_> = before
                    .iter()
                    .map(|&(k, v)| (Value::Int(k), Value::Int(v)))
                    .collect();
                assert_eq!(pairs, expected);
            }
            _ => {
                let pairs = model.iter().map(|&(k, v)| (Value::Int(k), Value::Int(v)));
                *m = MapData::from_pairs(pairs.collect());
            }
        }
    }

    #[test]
    fn random_changes_keep_the_pairs_of_a_sequence_in_insertion_order() {
        let (mut in_order, mut hashed) = (0, 0);
        for seed in 0..300u64 {
            let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
            let mut next = move |n: u64| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state % n
            };
            let (mut model, mut m) = (Vec::new(), MapData::new());
            // How often a key is the next number, so that some stay in order for long
            let ordered = next(4) * 30 + 9;
            for _ in 0..next(120) + 5 {
                let key = if next(100) < ordered {
                    model.len() as i64 + m.0.slots.len() as i64 - m.len() as i64
                } else {
                    next(40) as i64 - 3
                };
                let op = if next(100) < ordered { 0 } else { next(12) };
                apply(&mut model, &mut m, op, key, next(1000) as i64);
                assert!(m.is_consistent(), "seed {seed}");
                let pairs: Vec<_> = m.entries().cloned().collect();
                let expected: Vec<_> = model
                    .iter()
                    .map(|&(k, v)| (Value::Int(k), Value::Int(v)))
                    .collect();
                assert_eq!(pairs, expected, "seed {seed}");
                assert_eq!(m.len(), model.len());
                for &(k, v) in &model {
                    assert_eq!(m.get(&Value::Int(k)), Some(&Value::Int(v)), "seed {seed}");
                }
                for other in [
                    Value::Int(-1),
                    Value::Int(1 << 40),
                    Value::Bool(true),
                    Value::Str("0".into()),
                ] {
                    let known = matches!(other, Value::Int(k) if model.iter().any(|p| p.0 == k));
                    assert_eq!(m.contains_key(&other), known, "seed {seed}");
                }
            }
            in_order += usize::from(!m.0.hashed && m.len() > 3);
            hashed += usize::from(m.0.hashed);
        }
        assert!(
            in_order > 20 && hashed > 20,
            "{in_order} in order, {hashed} with an index"
        );
    }

    #[test]
    fn keys_of_other_types_and_orders_make_the_index() {
        let mut m = MapData::new();
        for i in 0..5 {
            m.push_new(Value::Int(i), Value::Int(i));
        }
        assert!(!m.0.hashed);
        let mut other = m.clone();
        other.push_new(Value::Int(7), Value::Int(7));
        assert!(other.0.hashed && !m.0.hashed);
        assert_eq!(other.get(&Value::Int(7)), Some(&Value::Int(7)));
        assert_eq!(other.get(&Value::Int(3)), Some(&Value::Int(3)));
        assert!(other.is_consistent() && m.is_consistent());
        // The same pairs are equal, however they are kept
        let mut same = MapData::from_pairs(alloc::vec![(Value::Int(4), Value::Int(4))]);
        for i in 0..4 {
            same.push_new(Value::Int(i), Value::Int(i));
        }
        assert!(same.0.hashed);
        assert_eq!(same, m);
        let mut texts = MapData::new();
        texts.push_new(Value::Str("0".into()), Value::Int(1));
        assert!(texts.0.hashed && !texts.contains_key(&Value::Int(0)));
    }

    /// The `i`-th of the `int`s whose hashes agree in every bit that the index looks at.
    #[cfg(target_pointer_width = "32")]
    fn colliding(i: u64) -> i64 {
        // The hash is `(low * K + high) * K`, of the two halves
        const K: u32 = 0x93d7_65dd;
        let low = i as u32;
        let high = 0u32.wrapping_sub(low.wrapping_mul(K));
        let n = (u64::from(high) << 32 | u64::from(low)).cast_signed();
        assert_eq!(hash_of(&Value::Int(n)), 0);
        n
    }

    /// The `i`-th of the `int`s whose hashes agree in every bit that the index looks at.
    #[cfg(not(target_pointer_width = "32"))]
    fn colliding(i: u64) -> i64 {
        // The inverse of the odd number that the hash multiplies by
        const K: u64 = 0xf135_7aea_2e62_a9c5;
        let inverse = (0..6).fold(K, |x, _| {
            x.wrapping_mul(2u64.wrapping_sub(K.wrapping_mul(x)))
        });
        let n = i.wrapping_mul(inverse).cast_signed();
        assert_eq!(hash_of(&Value::Int(n)), i.rotate_left(26));
        n
    }

    #[test]
    fn keys_chosen_to_collide_are_kept_in_order_instead() {
        let mut m = MapData::new();
        let n: u64 = 50_000;
        for i in 0..n {
            assert!(m.push_new(Value::Int(colliding(i + 1)), Value::Int(i.cast_signed())));
        }
        assert!(m.0.sorted.is_some());
        assert!(m.is_consistent());
        assert!(!m.contains_key(&Value::Int(3)));
        for i in (0..n).filter(|i| i % 3 != 0) {
            let at = m.slot(&Value::Int(colliding(i + 1))).unwrap();
            m.remove_at(at);
        }
        assert!(m.is_consistent());
        let left: Vec<Value> = (0..n)
            .filter(|i| i % 3 == 0)
            .map(|i| Value::Int(colliding(i + 1)))
            .collect();
        assert_eq!(keys(&m), left);
        assert_eq!(m.clone(), MapData::from_pairs(m.clone().into_entries()));
    }

    #[test]
    fn keys_that_nobody_chose_stay_in_the_hash_index() {
        let n = 100_000;
        let pair = |a: i64, b: i64| Value::tuple(vec![Value::Int(a), Value::Int(b)]);
        let kinds: [&dyn Fn(i64) -> Value; 7] = [
            &|i| Value::Int(i + 1),
            &|i| Value::Int(-i),
            &|i| Value::Int(i << 20),
            &|i| Value::Int(i * 1000),
            &|i| pair(i % 300, i / 300),
            &|i| Value::Str(format!("item_{i}").into()),
            &|i| Value::Str(format!("{i:08}_{}", i * 7).into()),
        ];
        for (at, key) in kinds.iter().enumerate() {
            // The hash of 32 bits is too poor for these: they are kept in order, which is only slower
            if cfg!(target_pointer_width = "32") && at == 3 {
                continue;
            }
            let m = MapData::from_pairs((0..n).map(|i| (key(i), Value::Unit)).collect());
            assert!(m.0.sorted.is_none(), "{at}");
            assert_eq!(m.len(), n as usize);
        }
    }
}
