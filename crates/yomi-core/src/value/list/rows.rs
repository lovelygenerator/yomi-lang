//! `struct`s of a few numbers in a `list`, held as rows of fields instead of one value for each.

#[cfg(feature = "std")]
pub(super) use flat::Rows;
#[cfg(not(feature = "std"))]
pub(super) use none::Rows;

#[cfg(feature = "std")]
mod flat {
    use std::sync::OnceLock;

    use crate::prelude::*;
    use crate::value::*;

    /// `struct`s of one shape, made by the VM from a typed script, held as the values of their fields one after another. It
    /// takes no allocation for each element.
    pub(in crate::value::list) struct Rows {
        shape: Shared<StructShape>,
        /// The number of fields (at least 1).
        n: usize,
        /// The number of elements.
        len: usize,
        fields: Vec<Value>,
        /// The elements as values, made when one is first read as a whole and kept until the next change.
        made: OnceLock<Vec<Value>>,
    }

    impl Rows {
        pub fn new(shape: &Shared<StructShape>, n: usize) -> Option<Box<Self>> {
            Some(Box::new(Self {
                shape: shape.clone(),
                n,
                len: 0,
                fields: Vec::new(),
                made: OnceLock::new(),
            }))
        }

        /// Whether a `struct` of the shape can be added as a row. Not if the elements have been made as values, which then
        /// are the ones to go on with.
        #[inline(always)]
        pub fn takes(&self, shape: &Shared<StructShape>) -> bool {
            Shared::ptr_eq(shape, &self.shape) && self.made.get().is_none()
        }

        #[inline(always)]
        pub fn push(&mut self, row: impl Iterator<Item = Value>) {
            self.len += 1;
            self.fields.extend(row);
        }

        #[inline(always)]
        pub fn len(&self) -> usize {
            self.len
        }

        #[inline(always)]
        pub fn row(&self, i: usize) -> Option<&[Value]> {
            // `i < len` also keeps the multiplication in range
            if i >= self.len {
                return None;
            }
            self.fields.get(i * self.n..(i + 1) * self.n)
        }

        /// The field `f` (which the shape has) of the element at position `i`.
        #[inline(always)]
        pub fn field(&self, i: usize, f: usize) -> Option<&Value> {
            if i >= self.len {
                return None;
            }
            self.fields.get(i * self.n + f)
        }

        /// The elements as values, if they have been made.
        pub fn made(&self) -> Option<&[Value]> {
            self.made.get().map(Vec::as_slice)
        }

        #[inline(never)]
        pub fn values(&self) -> &[Value] {
            self.made.get_or_init(|| self.make())
        }

        pub fn into_values(mut self) -> Vec<Value> {
            self.made.take().unwrap_or_else(|| self.make())
        }

        fn make(&self) -> Vec<Value> {
            let make = |row: &[Value]| {
                let st = StructValue::new_typed(self.shape.clone(), row.to_vec());
                Value::Struct(Shared::new(st))
            };
            self.fields.chunks(self.n).map(make).collect()
        }

        /// A copy, without the values.
        pub fn copy(&self) -> Box<Self> {
            Box::new(Self {
                shape: self.shape.clone(),
                n: self.n,
                len: self.len,
                fields: self.fields.clone(),
                made: OnceLock::new(),
            })
        }

        /// The sizes of the elements, recounted.
        pub fn bytes(&self) -> usize {
            self.len * 24 + self.fields.iter().map(Value::approx_bytes).sum::<usize>()
        }
    }
}

/// Without `std` there is no cell to share the values made from rows without waiting for a lock, so there are no rows.
#[cfg(not(feature = "std"))]
mod none {
    use crate::prelude::*;
    use crate::value::*;

    pub(in crate::value::list) enum Rows {}

    impl Rows {
        pub fn new(_: &Shared<StructShape>, _: usize) -> Option<Box<Self>> {
            None
        }

        pub fn takes(&self, _: &Shared<StructShape>) -> bool {
            match *self {}
        }

        pub fn push(&mut self, _: impl Iterator<Item = Value>) {
            match *self {}
        }

        pub fn len(&self) -> usize {
            match *self {}
        }

        pub fn row(&self, _: usize) -> Option<&[Value]> {
            match *self {}
        }

        pub fn field(&self, _: usize, _: usize) -> Option<&Value> {
            match *self {}
        }

        pub fn made(&self) -> Option<&[Value]> {
            match *self {}
        }

        pub fn values(&self) -> &[Value] {
            match *self {}
        }

        pub fn into_values(self) -> Vec<Value> {
            match self {}
        }

        pub fn copy(&self) -> Box<Self> {
            match *self {}
        }

        pub fn bytes(&self) -> usize {
            match *self {}
        }
    }
}
