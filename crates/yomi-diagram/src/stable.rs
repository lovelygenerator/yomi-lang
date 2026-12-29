//! A layered layout that starts from a previous layout, so that a small edit moves few nodes.
//!
//! The first layout of a chart is made by `first`; this module lays the chart out again from the previous result,
//! after the idea of DynaDAG (North 1996): nodes keep their previous rank and cross position, new nodes go next to
//! their neighbours (a new node between two ranks gets a rank of its own), nodes are pushed down only as far as edges
//! need, and the positions in each rank are the ones closest to
//! the previous positions that keep the order and the spacing (a weighted isotonic regression).
//!
//! The module works on plain numbers and does not depend on Yomi, so that it can become a crate of its own.

mod ranks;
mod rows;

use std::collections::BTreeMap;

use crate::drawing::Graph;
use ranks::{Old, Ranked};
use rows::Rows;

/// The direction of the ranks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// Top to bottom.
    TB,
    /// Bottom to top.
    BT,
    /// Left to right.
    LR,
    /// Right to left.
    RL,
}

/// A node: its id (to find it in the previous layout), its size as drawn, and the innermost group it is in.
#[derive(Debug, Clone)]
pub struct Node {
    /// The id.
    pub id: String,
    /// Width as drawn.
    pub w: f64,
    /// Height as drawn.
    pub h: f64,
    /// The index of the innermost group it is in.
    pub group: Option<usize>,
    /// The parts at both ends of its horizontal and its vertical sides that are not straight. No edge is put there.
    pub corner: (f64, f64),
}

/// An edge between two nodes (indices into the nodes), with the size of its label as drawn (`None`: no label) and a
/// key that finds it in the previous layout.
#[derive(Debug, Clone)]
pub struct Edge {
    /// From which node.
    pub from: usize,
    /// To which node.
    pub to: usize,
    /// Width and height of the label as drawn.
    pub label: Option<(f64, f64)>,
    /// The lengths of the marks drawn at `from` and at `to` (zero: none). The line is straight beside them.
    pub marks: (f64, f64),
    /// How strongly the edge holds its ends together (1: a flow; more: keep the relation more strongly).
    pub weight: f64,
    /// The key of the edge in [`Previous::edges`].
    pub key: String,
}

impl Edge {
    /// The marks at the upper and at the lower end of the edge, which is `turned` where it leads back.
    pub(crate) fn marks_down(&self, turned: bool) -> [f64; 2] {
        let (from, to) = self.marks;
        if turned { [to, from] } else { [from, to] }
    }

    /// The upper and the lower end.
    pub(crate) fn down(&self, turned: bool) -> (usize, usize) {
        if turned {
            (self.to, self.from)
        } else {
            (self.from, self.to)
        }
    }
}

/// A group: the group it is in, and the size of its label as drawn (zero: none).
#[derive(Debug, Clone)]
pub struct Group {
    /// The index of the group it is in.
    pub parent: Option<usize>,
    /// Width and height of the label as drawn.
    pub label: (f64, f64),
}

/// The spaces of the layout.
#[derive(Debug, Clone, Copy)]
pub struct Spacing {
    /// Between two nodes of a rank.
    pub node_sep: f64,
    /// Between an edge and its neighbours in a rank.
    pub edge_sep: f64,
    /// Between two ranks.
    pub rank_sep: f64,
    /// Inside the frame of a group.
    pub group_pad: f64,
}

/// A node of the previous layout: the relations to keep (its rank and its place in the rank) and where it was drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrevNode {
    /// The rank, counted in the direction of the ranks (only the order of the ranks matters).
    pub rank: i64,
    /// The place among the nodes of its rank, counted across the ranks (only the order matters).
    pub order: usize,
    /// The center as drawn.
    pub center: (f64, f64),
    /// Whether it had no edge. Such a node only waits for its edges: when it gets one, it is placed as a new node.
    pub alone: bool,
    /// Which connected part of the previous layout it was in (the same number for the nodes of one part). When an
    /// edge joins two parts, the smaller one moves next to the larger one as a whole.
    pub part: usize,
}

/// The previous layout: the rank, the place in the rank and the center of each node by id, and the points of each
/// edge by key, as drawn.
#[derive(Debug, Clone, Default)]
pub struct Previous {
    /// The nodes.
    pub nodes: BTreeMap<String, PrevNode>,
    /// Points of the edges.
    pub edges: BTreeMap<String, Vec<(f64, f64)>>,
}

/// The points of an edge (from `from` to `to`, starting and ending in the nodes) and the center of its label.
pub type EdgePoints = (Vec<(f64, f64)>, Option<(f64, f64)>);

/// The result, as drawn (not moved to the origin).
#[derive(Debug, Clone, Default)]
pub struct Placed {
    /// Centers of the nodes, in the order given.
    pub nodes: Vec<(f64, f64)>,
    /// Points (from `from` to `to`, starting and ending in the nodes) and the label's center, of each edge.
    pub edges: Vec<EdgePoints>,
    /// Frames of the groups: top left corner, width and height.
    pub groups: Vec<(f64, f64, f64, f64)>,
    /// The rank of each node, from 0.
    pub ranks: Vec<i64>,
    /// The place of each node among the nodes of its rank, from 0.
    pub orders: Vec<usize>,
}

/// From drawn coordinates to the layout's own (ranks top to bottom).
pub(crate) fn to_tb(dir: Dir, (x, y): (f64, f64)) -> (f64, f64) {
    match dir {
        Dir::TB => (x, y),
        Dir::BT => (x, -y),
        Dir::LR => (y, x),
        Dir::RL => (y, -x),
    }
}

/// From the layout's own coordinates to drawn ones.
pub(crate) fn from_tb(dir: Dir, (x, y): (f64, f64)) -> (f64, f64) {
    match dir {
        Dir::TB => (x, y),
        Dir::BT => (x, -y),
        Dir::LR => (y, x),
        Dir::RL => (-y, x),
    }
}

/// A size as drawn, in the layout's own coordinates.
pub(crate) fn size_tb(dir: Dir, (w, h): (f64, f64)) -> (f64, f64) {
    match dir {
        Dir::TB | Dir::BT => (w, h),
        Dir::LR | Dir::RL => (h, w),
    }
}

/// Lays a graph out again, starting from `prev`. Nodes that `prev` does not have are new.
pub fn relayout(
    dir: Dir,
    nodes: &[Node],
    edges: &[Edge],
    groups: &[Group],
    sp: Spacing,
    prev: &Previous,
) -> Placed {
    let graph = Graph {
        dir,
        nodes,
        edges,
        groups,
        sp,
    };
    let old = Old::new(graph, prev);
    let ranked = Ranked::new(graph, &old);
    let mut rows = Rows::new(graph, &old, &ranked);
    let (y, half) = rows.along(&old, &ranked);
    rows.follow(&old, prev, &y);
    rows.arrange(&old);
    rows.uncross();
    rows.draw(&y, &half, ranked)
}

/// The groups a group is in and itself, from the outermost.
pub(crate) fn chain_of(groups: &[Group], g: Option<usize>) -> Vec<usize> {
    let mut chain: Vec<usize> = std::iter::successors(g, |&g| groups[g].parent).collect();
    chain.reverse();
    chain
}

/// Which connected part each of `n` nodes is in, as the first node of the part.
pub(crate) fn parts(n: usize, edges: impl Iterator<Item = (usize, usize)>) -> Vec<usize> {
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    let mut root: Vec<usize> = (0..n).collect();
    for (a, b) in edges {
        let (a, b) = (find(&mut root, a), find(&mut root, b));
        root[a.max(b)] = a.min(b);
    }
    (0..n).map(|v| find(&mut root, v)).collect()
}
