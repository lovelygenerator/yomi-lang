//! The contents of a `list` (`ListData`). Sharing, copy on write, and incremental tracking of the total size.

use crate::prelude::*;

use super::*;

mod rows;

use rows::Rows;

/// The contents of a `list`. Holds the elements in an `Arc`, so cloning only shares them (the same approach as
/// [`MapData`]).
///
/// - Cloning is O(1). The first update after cloning copies the contents if shared (copy on write). A clone is
///   independent of the original (value semantics; updating one does not change the other).
/// - If not shared, `push`, `insert`, `remove` and replacing elements are done in place (`push` is amortized O(1)).
/// - Keeps the total size of the elements (the estimate of [`Value::approx_bytes`]) incrementally, so checking value
///   sizes is not proportional to the length of the `list`. When a value inside nesting is updated, the outer side
///   reports it with `adjust_bytes` (within the crate).
/// - Elements are read by value ([`ListData::get`], [`ListData::iter`]): no reference to an element or slice is lent,
///   because how the elements are held can depend on their type. Converts from `Vec<Value>` with `From`, and to
///   `Vec<Value>` with [`ListData::into_vec`]. `Debug` and serialization are the same as `Vec<Value>` (the save format does not change).
#[derive(Clone, Default)]
pub struct ListData(Arc<ListInner>);

/// The contents of a `list` (elements and the total size).
#[derive(Default)]
pub(super) struct ListInner {
    /// The elements. Empty while `rows` holds them.
    items: Vec<Value>,
    /// The elements held as rows (at least one row). Looked at only when `items` does not have the position, so that it does
    /// not slow down reading other `list`s.
    rows: Option<Box<Rows>>,
    /// The total size of the elements (not including the 24 of the `list` itself).
    bytes: usize,
}

impl Clone for ListInner {
    fn clone(&self) -> Self {
        let (items, rows) = match &self.rows {
            None => (self.items.clone(), None),
            Some(rows) => match rows.made() {
                Some(values) => (values.to_vec(), None),
                None => (Vec::new(), Some(rows.copy())),
            },
        };
        let bytes = self.bytes;
        Self { items, rows, bytes }
    }
}

/// Shows only the sequence of elements (`[…]`), the same as `Vec<Value>` (the output does not change).
impl core::fmt::Debug for ListData {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.as_slice().fmt(f)
    }
}

/// Only when the length is at most this, recount on every update to check that the total size is correct (with
/// `debug_assertions`; so that debug tests do not take quadratic time with large `list`s).
pub(super) const CONSISTENCY_CHECK_MAX_LEN: usize = 256;

impl ListData {
    /// The contents to change, copied first if shared (the copy is recorded for the cost).
    fn inner_mut(&mut self) -> &mut ListInner {
        if Arc::strong_count(&self.0) > 1 {
            note_copy(self.len());
        }
        Arc::make_mut(&mut self.0)
    }

    /// Whether the next update copies the contents.
    pub(crate) fn is_shared(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }

    /// An empty `list`.
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of elements.
    #[inline]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there are no elements.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The element at position `i` (`None` if out of range).
    pub fn get(&self, i: usize) -> Option<Value> {
        self.at(i).cloned()
    }

    /// The elements in order, by value.
    pub fn iter(&self) -> ListIter<'_> {
        ListIter(self.as_slice().iter())
    }

    /// The elements without cloning them (within the crate).
    #[inline]
    pub(crate) fn as_slice(&self) -> &[Value] {
        match &self.0.rows {
            None => &self.0.items,
            Some(rows) => rows.values(),
        }
    }

    /// The element at position `i` without cloning it.
    #[inline(always)]
    pub(crate) fn at(&self, i: usize) -> Option<&Value> {
        match self.held(i) {
            None => self.made(i),
            v => v,
        }
    }

    #[inline(never)]
    fn made(&self, i: usize) -> Option<&Value> {
        self.0.rows.as_ref()?.values().get(i)
    }

    /// The element at position `i`, if it is held as a value.
    #[inline(always)]
    pub(crate) fn held(&self, i: usize) -> Option<&Value> {
        self.0.items.get(i)
    }

    /// Whether the elements are held as rows.
    pub(crate) fn has_rows(&self) -> bool {
        self.0.rows.is_some()
    }

    /// The fields of the `struct` at position `i`.
    #[inline(always)]
    pub(crate) fn row(&self, i: usize) -> Option<&[Value]> {
        match (self.0.items.get(i), &self.0.rows) {
            (Some(Value::Struct(st)), _) => Some(st.values()),
            (None, Some(rows)) => rows.row(i),
            _ => None,
        }
    }

    /// The field `f` of the element at position `i`, if a row holds it.
    #[inline(always)]
    pub(crate) fn row_field(&self, i: usize, f: usize) -> Option<&Value> {
        self.0.rows.as_ref()?.field(i, f)
    }

    /// Appends a `struct` of the shape, given as its fields. They must be a few numbers of the declared types. An empty
    /// `list` starts to hold rows.
    #[inline(always)]
    pub(crate) fn push_row(
        &mut self,
        shape: &Shared<StructShape>,
        row: impl ExactSizeIterator<Item = Value>,
    ) {
        let n = row.len();
        let inner = self.inner_mut();
        if inner.len() == 0 {
            inner.rows = Rows::new(shape, n);
        }
        match &mut inner.rows {
            Some(rows) if rows.takes(shape) => {
                inner.bytes += 24 + 8 * n;
                rows.push(row);
                inner.debug_check();
            }
            _ => {
                let st = StructValue::new_typed(shape.clone(), row.collect());
                self.push(Value::Struct(Shared::new(st)));
            }
        }
    }

    /// Takes the elements out. Does not copy if not shared.
    pub fn into_vec(self) -> Vec<Value> {
        match Arc::try_unwrap(self.0) {
            Ok(mut inner) => core::mem::take(inner.items_mut()),
            Err(shared) => Self(shared).as_slice().to_vec(),
        }
    }

    /// Appends to the end (copies the contents first if shared).
    pub fn push(&mut self, value: Value) {
        let inner = self.inner_mut();
        inner.bytes += value.approx_bytes();
        inner.items_mut().push(value);
        inner.debug_check();
    }

    /// Inserts at position `at` (`at <= len()`; shifts the rest; proportional to the number of elements).
    pub fn insert(&mut self, at: usize, value: Value) {
        let inner = self.inner_mut();
        inner.bytes += value.approx_bytes();
        inner.items_mut().insert(at, value);
        inner.debug_check();
    }

    /// Removes and returns the element at position `at` (`at < len()`; shifts the rest; proportional to the number of
    /// elements).
    pub fn remove(&mut self, at: usize) -> Value {
        let inner = self.inner_mut();
        let v = inner.items_mut().remove(at);
        inner.bytes = inner.bytes.saturating_sub(v.approx_bytes());
        inner.debug_check();
        v
    }

    /// Swaps the elements at positions `a` and `b` (copies the contents first if shared; the total size is unchanged).
    pub fn swap(&mut self, a: usize, b: usize) {
        if a != b {
            self.inner_mut().items_mut().swap(a, b);
        }
    }

    /// Removes and returns the last element (`None` if empty).
    pub(crate) fn pop(&mut self) -> Option<Value> {
        if self.is_empty() {
            return None;
        }
        let inner = self.inner_mut();
        let v = inner.items_mut().pop()?;
        inner.bytes = inner.bytes.saturating_sub(v.approx_bytes());
        inner.debug_check();
        Some(v)
    }

    /// Removes and returns the element at position `at` (`at < len()`), putting the last element in its place.
    pub(crate) fn swap_remove(&mut self, at: usize) -> Value {
        let inner = self.inner_mut();
        let v = inner.items_mut().swap_remove(at);
        inner.bytes = inner.bytes.saturating_sub(v.approx_bytes());
        inner.debug_check();
        v
    }

    /// Removes and returns the elements in `lo..hi` (`lo <= hi <= len()`).
    pub(crate) fn drain(&mut self, lo: usize, hi: usize) -> ListData {
        if lo == hi {
            return ListData::new();
        }
        let inner = self.inner_mut();
        let out: ListData = inner.items_mut().drain(lo..hi).collect();
        inner.bytes = inner.bytes.saturating_sub(out.content_bytes());
        inner.debug_check();
        out
    }

    /// Keeps the first `n` elements. Returns the size of the removed elements.
    pub(crate) fn truncate(&mut self, n: usize) -> usize {
        if n >= self.len() {
            return 0;
        }
        let inner = self.inner_mut();
        let items = inner.items_mut();
        let removed: usize = items[n..].iter().map(Value::approx_bytes).sum();
        items.truncate(n);
        inner.bytes = inner.bytes.saturating_sub(removed);
        inner.debug_check();
        removed
    }

    /// Empties it.
    pub fn clear(&mut self) {
        self.0 = Arc::new(ListInner::default());
    }

    /// The total size of the elements (not including the 24 of the `list` itself).
    pub(crate) fn content_bytes(&self) -> usize {
        self.0.bytes
    }

    /// Returns the element at position `i` in a mutable form (copies the contents first if shared). After modifying the
    /// element, report the change in size with [`ListData::adjust_bytes`].
    pub(crate) fn item_mut(&mut self, i: usize) -> Option<&mut Value> {
        if i >= self.0.items.len() && i >= self.len() {
            return None;
        }
        self.inner_mut().items_mut().get_mut(i)
    }

    /// The element at position `i` to change in place. `None` if the contents are shared or held as rows, or `i` is out of
    /// range.
    #[inline(always)]
    pub(crate) fn own_item_mut(&mut self, i: usize) -> Option<&mut Value> {
        Arc::get_mut(&mut self.0)?.items.get_mut(i)
    }

    /// After modifying elements (including inside nesting), corrects the total size as having decreased by `shrink` and
    /// increased by `grow`.
    pub(crate) fn adjust_bytes(&mut self, shrink: usize, grow: usize) {
        let inner = self.inner_mut();
        inner.bytes = (inner.bytes + grow).saturating_sub(shrink);
        inner.debug_check();
    }

    /// Whether the total size matches the value recounted from the elements (for tests).
    #[doc(hidden)]
    pub fn is_consistent(&self) -> bool {
        self.0.bytes == self.0.recount()
    }

    /// Whether it shares the same `Arc` (to confirm that a clone did not copy the contents; for tests).
    #[doc(hidden)]
    pub fn shares_storage_with(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl ListInner {
    #[inline(always)]
    fn len(&self) -> usize {
        match (self.items.len(), &self.rows) {
            (0, Some(rows)) => rows.len(),
            (n, _) => n,
        }
    }

    /// The elements to change. Rows are first turned into values, and stay so.
    #[inline(always)]
    fn items_mut(&mut self) -> &mut Vec<Value> {
        if self.rows.is_some() {
            self.drop_rows();
        }
        &mut self.items
    }

    #[inline(never)]
    fn drop_rows(&mut self) {
        if let Some(rows) = self.rows.take() {
            self.items = rows.into_values();
        }
    }

    /// Recounts the sizes of the elements.
    fn recount(&self) -> usize {
        match &self.rows {
            None => self.items.iter().map(Value::approx_bytes).sum(),
            Some(rows) => rows.bytes(),
        }
    }

    /// Checks the consistency of the total size (in debug, only for short `list`s).
    fn debug_check(&self) {
        debug_assert!(
            self.len() > CONSISTENCY_CHECK_MAX_LEN || self.bytes == self.recount(),
            "list の大きさの合計が合っていない（実装の不具合）"
        );
    }
}

/// The elements of a `list` in order, by value ([`ListData::iter`]).
#[derive(Clone)]
pub struct ListIter<'a>(core::slice::Iter<'a, Value>);

impl core::fmt::Debug for ListIter<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(self.0.clone()).finish()
    }
}

impl Iterator for ListIter<'_> {
    type Item = Value;

    fn next(&mut self) -> Option<Value> {
        self.0.next().cloned()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }

    fn nth(&mut self, n: usize) -> Option<Value> {
        self.0.nth(n).cloned()
    }
}

impl DoubleEndedIterator for ListIter<'_> {
    fn next_back(&mut self) -> Option<Value> {
        self.0.next_back().cloned()
    }
}

impl ExactSizeIterator for ListIter<'_> {}

impl core::iter::FusedIterator for ListIter<'_> {}

impl<'a> IntoIterator for &'a ListData {
    type Item = Value;
    type IntoIter = ListIter<'a>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl IntoIterator for ListData {
    type Item = Value;
    type IntoIter = alloc::vec::IntoIter<Value>;
    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}

impl ListData {
    /// The sequence of integers `lo..hi` (`range`). The total size counts 8 for each (values are not recounted).
    pub(crate) fn range(lo: i64, hi: i64) -> Self {
        let items: Vec<Value> = (lo..hi).map(Value::Int).collect();
        let bytes = items.len() * 8;
        Self(Arc::new(ListInner {
            items,
            rows: None,
            bytes,
        }))
    }
}

impl From<Vec<Value>> for ListData {
    fn from(items: Vec<Value>) -> Self {
        let bytes = items.iter().map(Value::approx_bytes).sum();
        Self(Arc::new(ListInner {
            items,
            rows: None,
            bytes,
        }))
    }
}

impl From<ListData> for Vec<Value> {
    fn from(list: ListData) -> Self {
        list.into_vec()
    }
}

impl FromIterator<Value> for ListData {
    fn from_iter<I: IntoIterator<Item = Value>>(iter: I) -> Self {
        iter.into_iter().collect::<Vec<_>>().into()
    }
}

impl PartialEq for ListData {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.as_slice() == other.as_slice()
    }
}

impl PartialEq<Vec<Value>> for ListData {
    fn eq(&self, other: &Vec<Value>) -> bool {
        self.as_slice() == other
    }
}

impl Serialize for ListData {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        self.as_slice().serialize(ser)
    }
}

impl<'de> Deserialize<'de> for ListData {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        Ok(Vec::<Value>::deserialize(de)?.into())
    }
}
