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
    /// The elements of a `list` from position `at`.
    List(ListData, usize),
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
    /// A value of a script's type that implements `Iterator`, and the `fn` of its `next` (`&mut self`).
    User(Value, u32),
}

impl IterNode {
    /// Whether every value held (the elements left in the source `list`s and what the functions captured) is nested at
    /// most `limit` deep. It reads the values in place.
    pub(crate) fn depth_within(&self, limit: u32) -> bool {
        let caps = |fv: &FnValue| fv.captures.iter().all(|v| v.depth_within(limit));
        match self {
            IterNode::List(items, at) => items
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
            IterNode::User(v, _) => v.depth_within(limit),
        }
    }

    /// The total size of the values held, the sum of their [`Value::approx_bytes`].
    pub(crate) fn approx_bytes(&self) -> usize {
        let caps = |fv: &FnValue| fv.captures.iter().map(Value::approx_bytes).sum::<usize>();
        match self {
            IterNode::List(items, at) => list_rest_bytes(items, *at),
            IterNode::Range { .. } => 0,
            IterNode::Map(n, fv)
            | IterNode::Filter(n, fv)
            | IterNode::FilterMap(n, fv)
            | IterNode::TakeWhile(n, fv)
            | IterNode::SkipWhile(n, fv) => n.approx_bytes() + caps(fv),
            IterNode::FlatMap(n, fv, cur) => {
                n.approx_bytes() + caps(fv) + cur.as_ref().map_or(0, |c| c.approx_bytes())
            }
            IterNode::Take(n, _)
            | IterNode::Skip(n, _)
            | IterNode::Enumerate(n, _)
            | IterNode::StepBy(n, ..) => n.approx_bytes(),
            IterNode::Zip(a, b) | IterNode::Chain(a, b) => a.approx_bytes() + b.approx_bytes(),
            IterNode::Scan(n, fv, acc) => n.approx_bytes() + caps(fv) + acc.approx_bytes(),
            IterNode::User(v, _) => v.approx_bytes(),
        }
    }
}

/// The size of the elements of `items` from position `at`. The list holds the size of all its elements, so it counts
/// whichever side of `at` is shorter.
fn list_rest_bytes(items: &ListData, at: usize) -> usize {
    let len = items.len();
    if at >= len {
        0
    } else if at <= len - at {
        items
            .content_bytes()
            .saturating_sub(items.as_slice()[..at].iter().map(Value::approx_bytes).sum())
    } else {
        items.as_slice()[at..].iter().map(Value::approx_bytes).sum()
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
        for at in 0..=items.len() + 1 {
            let node = IterNode::List(items.clone(), at);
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
