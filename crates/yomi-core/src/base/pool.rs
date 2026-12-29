//! Tables indexed by position (arenas) and typed indices.

use crate::prelude::*;

use crate::base::hash::HashMap;
use core::fmt;
use core::hash::{BuildHasher, Hash};
use core::marker::PhantomData;
use rustc_hash::FxBuildHasher as RandomState;

/// An index pointing to an element of a [`Pool<T>`]. Mixing it up with an index of a table of another type is a compile
/// error.
pub(crate) struct Idx<T> {
    raw: u32,
    _ty: PhantomData<fn() -> T>,
}

impl<T> Idx<T> {
    fn new(raw: u32) -> Self {
        Self {
            raw,
            _ty: PhantomData,
        }
    }

    /// The value of the index.
    pub(crate) fn index(self) -> usize {
        self.raw as usize
    }

    /// The number held by the index, to carry it through a layer that cannot name `T`.
    pub(crate) fn raw(self) -> u32 {
        self.raw
    }

    /// The index made from a number got from [`Idx::raw`] of an index of the same `T`.
    pub(crate) fn from_raw(raw: u32) -> Self {
        Self::new(raw)
    }
}

// Implemented by hand so that `T` does not need `Clone` and so on
impl<T> Clone for Idx<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Idx<T> {}

impl<T> PartialEq for Idx<T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<T> Eq for Idx<T> {}

impl<T> core::hash::Hash for Idx<T> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}

impl<T> fmt::Debug for Idx<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.raw)
    }
}

/// A table that returns an [`Idx<T>`] when an element is added. Elements are never removed.
#[derive(Clone)]
pub(crate) struct Pool<T> {
    items: Vec<T>,
    /// An index from the hash of a value to its position, for elements added with `intern` (only tables that use `intern`
    /// have it).
    index: HashMap<u64, Vec<u32>>,
    hasher: RandomState,
}

// The index is an auxiliary that can be rebuilt from the elements, so it is not compared
impl<T: PartialEq> PartialEq for Pool<T> {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}

impl<T> Pool<T> {
    pub(crate) fn new() -> Self {
        Self {
            items: Vec::new(),
            index: HashMap::default(),
            hasher: RandomState,
        }
    }

    /// If an equal value exists, returns its index. Otherwise, appends it (merges equal values into one). Searches among the
    /// elements added with `intern` (does not merge with elements added with `push`).
    pub(crate) fn intern(&mut self, item: T) -> Idx<T>
    where
        T: PartialEq + Hash,
    {
        let h = self.hasher.hash_one(&item);
        if let Some(found) = self
            .index
            .get(&h)
            .and_then(|is| is.iter().copied().find(|&i| self.items[i as usize] == item))
        {
            return Idx::new(found);
        }
        let idx = self.push(item);
        self.index.entry(h).or_default().push(idx.raw);
        idx
    }

    /// Appends and returns its index.
    pub(crate) fn push(&mut self, item: T) -> Idx<T> {
        let raw = u32::try_from(self.items.len()).expect("表の要素は u32 に収まる");
        self.items.push(item);
        Idx::new(raw)
    }

    pub(crate) fn len(&self) -> usize {
        self.items.len()
    }

    /// The elements, to change them in place (pools made with `push` only; interned ones must keep their hashes).
    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.items.iter_mut()
    }

    /// The elements with their indices.
    pub(crate) fn iter_enumerated(&self) -> impl Iterator<Item = (Idx<T>, &T)> {
        self.items
            .iter()
            .enumerate()
            .map(|(i, item)| (Idx::new(i as u32), item))
    }
}

impl<T> Default for Pool<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> core::ops::Index<Idx<T>> for Pool<T> {
    type Output = T;

    fn index(&self, i: Idx<T>) -> &T {
        &self.items[i.index()]
    }
}

impl<T> core::ops::IndexMut<Idx<T>> for Pool<T> {
    fn index_mut(&mut self, i: Idx<T>) -> &mut T {
        &mut self.items[i.index()]
    }
}

impl<T: fmt::Debug> fmt::Debug for Pool<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(&self.items).finish()
    }
}

// Compiled programs keep indices as numbers and tables as their elements (the index for `intern` is left empty: programs read
// back are not added to)
impl<T> serde::Serialize for Idx<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u32(self.raw)
    }
}

impl<'de, T> serde::Deserialize<'de> for Idx<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        u32::deserialize(d).map(Self::new)
    }
}

impl<T: serde::Serialize> serde::Serialize for Pool<T> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.items.serialize(s)
    }
}

impl<'de, T: serde::Deserialize<'de>> serde::Deserialize<'de> for Pool<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Self {
            items: Vec::deserialize(d)?,
            ..Self::new()
        })
    }
}

impl<T> Pool<T> {
    /// The elements in order.
    pub(crate) fn items(&self) -> &[T] {
        &self.items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indices_follow_insertion_order_and_lookup_by_index() {
        let mut p: Pool<&str> = Pool::new();
        let a = p.push("a");
        let b = p.push("b");
        assert_eq!((a.index(), b.index()), (0, 1));
        assert_eq!((p[a], p[b]), ("a", "b"));
        assert_ne!(a, b);
    }

    #[test]
    fn intern_merges_equal_values_into_same_index() {
        let mut p: Pool<String> = Pool::new();
        let a = p.intern("x".to_string());
        let b = p.intern("y".to_string());
        let c = p.intern("x".to_string());
        assert_eq!(a, c);
        assert_ne!(a, b);
        assert_eq!(p[b], "y");
    }
}
