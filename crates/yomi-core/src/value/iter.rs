//! Iterator values (`Iter<T>`): how the elements are made.

use super::*;

/// The contents of an iterator value (`Iter<T>`): the steps that make its elements. It holds no position, so each use
/// starts from the first element. It does not go into saves.
#[derive(Debug, Clone)]
pub struct IterValue(pub(crate) IterNode);

/// One step of an iterator. The ones that take what another step makes hold it behind an `Arc`, so a step that has made
/// some elements is a new node sharing the rest.
#[derive(Debug, Clone)]
pub(crate) enum IterNode {
    /// The elements of a `list` from a position, and their total size (kept, so that a step does not recount them).
    List(ListData, usize, usize),
    /// The integers from `start` below `end` (`rev`: from `end - 1` down to `start`).
    Range {
        start: i64,
        end: i64,
        rev: bool,
    },
    Map(Arc<IterNode>, Shared<FnValue>),
    Filter(Arc<IterNode>, Shared<FnValue>),
    FilterMap(Arc<IterNode>, Shared<FnValue>),
    /// The elements of `f(x)` for each `x`; the last part is what is left of the current `f(x)`.
    FlatMap(Arc<IterNode>, Shared<FnValue>, Option<Arc<IterNode>>),
    Take(Arc<IterNode>, usize),
    Skip(Arc<IterNode>, usize),
    TakeWhile(Arc<IterNode>, Shared<FnValue>),
    SkipWhile(Arc<IterNode>, Shared<FnValue>),
    /// The elements paired with their positions, counted from the number held.
    Enumerate(Arc<IterNode>, i64),
    Zip(Arc<IterNode>, Arc<IterNode>),
    Chain(Arc<IterNode>, Arc<IterNode>),
    /// Every `n`-th element; `true` while the next element is taken without skipping any.
    StepBy(Arc<IterNode>, usize, bool),
    /// The values of `f(acc, x)` for each `x`; the value held is the last one (the start, before the first element).
    Scan(Arc<IterNode>, Shared<FnValue>, Value),
    /// A value of a script's type that implements `Iterator`, and its `next` (`&mut self`).
    User(Value, Shared<FnValue>),
}

impl IterNode {
    /// All the elements of `items`.
    pub(crate) fn list(items: ListData) -> Self {
        let bytes = items.content_bytes();
        IterNode::List(items, 0, bytes)
    }

    /// Whether every value held (the elements left in the source `list`s and what the functions captured) is nested at
    /// most `limit` deep. It reads the values in place.
    pub(crate) fn depth_within(&self, limit: u32) -> bool {
        let caps = |fv: &FnValue| fv.captures.iter().all(|v| v.depth_within(limit));
        match self {
            IterNode::List(items, at, _) => items
                .as_slice()
                .iter()
                .skip(*at)
                .all(|v| v.depth_within(limit)),
            IterNode::Range { .. } => true,
            IterNode::Map(n, fv)
            | IterNode::Filter(n, fv)
            | IterNode::FilterMap(n, fv)
            | IterNode::TakeWhile(n, fv)
            | IterNode::SkipWhile(n, fv) => n.depth_within(limit) && caps(fv),
            IterNode::FlatMap(n, fv, cur) => {
                n.depth_within(limit)
                    && caps(fv)
                    && cur.as_ref().is_none_or(|c| c.depth_within(limit))
            }
            IterNode::Take(n, _)
            | IterNode::Skip(n, _)
            | IterNode::Enumerate(n, _)
            | IterNode::StepBy(n, ..) => n.depth_within(limit),
            IterNode::Zip(a, b) | IterNode::Chain(a, b) => {
                a.depth_within(limit) && b.depth_within(limit)
            }
            IterNode::Scan(n, fv, acc) => {
                n.depth_within(limit) && caps(fv) && acc.depth_within(limit)
            }
            IterNode::User(v, fv) => v.depth_within(limit) && caps(fv),
        }
    }

    /// The size of one step that takes what other steps make. It is counted so that an iterator that holds others
    /// twice over (`it.chain(it)`) reaches the size limit instead of growing without end.
    const STEP_BYTES: usize = 24;

    /// The iterators that this step takes its elements from.
    fn sources(&self) -> [Option<&IterNode>; 2] {
        match self {
            IterNode::List(..) | IterNode::Range { .. } | IterNode::User(..) => [None, None],
            IterNode::Map(n, _)
            | IterNode::Filter(n, _)
            | IterNode::FilterMap(n, _)
            | IterNode::TakeWhile(n, _)
            | IterNode::SkipWhile(n, _)
            | IterNode::Take(n, _)
            | IterNode::Skip(n, _)
            | IterNode::Enumerate(n, _)
            | IterNode::StepBy(n, ..)
            | IterNode::Scan(n, ..) => [Some(n), None],
            IterNode::FlatMap(n, _, cur) => [Some(n), cur.as_deref()],
            IterNode::Zip(a, b) | IterNode::Chain(a, b) => [Some(a), Some(b)],
        }
    }

    /// Whether the steps are nested at most `limit` deep. It does not look inside the values held, so its work does not
    /// grow with the elements.
    pub(crate) fn steps_within(&self, limit: u32) -> bool {
        let Some(inner) = limit.checked_sub(1) else {
            return false;
        };
        self.sources()
            .into_iter()
            .flatten()
            .all(|n| n.steps_within(inner))
    }

    /// The total size of the values held (the sum of their [`Value::approx_bytes`]) and of the steps.
    pub(crate) fn approx_bytes(&self) -> usize {
        let caps = |fv: &FnValue| fv.captures.iter().map(Value::approx_bytes).sum::<usize>();
        let held = match self {
            IterNode::List(_, _, bytes) => return *bytes,
            IterNode::Range { .. } => return 0,
            IterNode::User(v, _) => return v.approx_bytes(),
            IterNode::Map(_, fv)
            | IterNode::Filter(_, fv)
            | IterNode::FilterMap(_, fv)
            | IterNode::TakeWhile(_, fv)
            | IterNode::SkipWhile(_, fv)
            | IterNode::FlatMap(_, fv, _) => caps(fv),
            IterNode::Scan(_, fv, acc) => caps(fv) + acc.approx_bytes(),
            IterNode::Take(..)
            | IterNode::Skip(..)
            | IterNode::Enumerate(..)
            | IterNode::StepBy(..)
            | IterNode::Zip(..)
            | IterNode::Chain(..) => 0,
        };
        let sources = self.sources().into_iter().flatten();
        Self::STEP_BYTES + held + sources.map(IterNode::approx_bytes).sum::<usize>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_iterator_counts_the_size_and_depth_of_the_elements_left() {
        let items: ListData = ["a", "bcd", "", "efghij", "k"]
            .iter()
            .map(|s| Value::Str((*s).into()))
            .chain([Value::List(ListData::from(vec![Value::Int(1)]))])
            .collect();
        let mut bytes = items.content_bytes();
        for at in 0..=items.len() {
            let node = IterNode::List(items.clone(), at, bytes);
            bytes -= items.at(at).map_or(0, Value::approx_bytes);
            let rest = items.iter().skip(at);
            assert_eq!(
                node.approx_bytes(),
                rest.clone().map(|v| v.approx_bytes()).sum::<usize>(),
                "at {at}"
            );
            for limit in 0..3 {
                assert_eq!(
                    node.depth_within(limit),
                    rest.clone().all(|v| v.depth_within(limit)),
                    "at {at}"
                );
            }
        }
    }
}
