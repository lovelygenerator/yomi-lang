//! From the places of the items in their ranks to what is drawn: the centers of the nodes, the lines of the edges with
//! their labels, and the frames of the groups. Both layouts ([`first`](crate::first) and [`stable`](crate::stable))
//! end with it.

use crate::lines::{NEAR, Stop, lines, rooms};
use crate::stable::{
    Dir, Edge, EdgePoints, Group, Node, Placed, Spacing, chain_of, from_tb, size_tb,
};

/// The space on the right of a node with an edge to itself.
pub(crate) const LOOP: f64 = 20.0;

/// What stands in a rank.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Node,
    /// The label of an edge.
    Label,
    /// Only an edge passing, or the room of a group.
    Bend,
}

/// An item of a rank at its place, ranks top to bottom.
pub(crate) struct Spot {
    pub(crate) kind: Kind,
    pub(crate) at: (f64, f64),
    pub(crate) size: (f64, f64),
    /// Half the height of its rank.
    pub(crate) rank: f64,
    /// The innermost group it is in.
    pub(crate) group: Option<usize>,
}

/// A graph as both layouts take it.
#[derive(Clone, Copy)]
pub(crate) struct Graph<'a> {
    pub(crate) dir: Dir,
    pub(crate) nodes: &'a [Node],
    pub(crate) edges: &'a [Edge],
    pub(crate) groups: &'a [Group],
    pub(crate) sp: Spacing,
}

impl Graph<'_> {
    /// The room the label of a group takes across the ranks and along them, on the side it is drawn on.
    pub(crate) fn label_room(&self, g: usize) -> (f64, f64) {
        let label = size_tb(self.dir, self.groups[g].label);
        match self.dir {
            Dir::TB | Dir::BT => (0.0, label.1),
            Dir::LR | Dir::RL => (label.0, 0.0),
        }
    }

    /// The first and the last row of each group. `row` gives those of the nodes.
    pub(crate) fn spans(&self, row: impl Fn(usize) -> usize) -> Vec<Option<(usize, usize)>> {
        let mut out: Vec<Option<(usize, usize)>> = vec![None; self.groups.len()];
        for (i, nd) in self.nodes.iter().enumerate() {
            for g in chain_of(self.groups, nd.group) {
                let k = row(i);
                out[g] = Some(out[g].map_or((k, k), |(a, b)| (a.min(k), b.max(k))));
            }
        }
        out
    }

    /// The space that the frames of the groups take above and below each of `count` rows.
    pub(crate) fn frame_space(&self, count: usize, row: impl Fn(usize) -> usize) -> [Vec<f64>; 2] {
        let mut out = [vec![0.0; count], vec![0.0; count]];
        for (g, span) in self.spans(row).into_iter().enumerate() {
            if let Some((first, last)) = span {
                out[0][first] += self.sp.group_pad;
                out[1][last] += self.sp.group_pad;
                let (side, row) = match self.dir {
                    Dir::BT => (1, last),
                    _ => (0, first),
                };
                out[side][row] += self.label_room(g).1;
            }
        }
        out
    }

    /// What to draw. The first of the `spots` are the nodes, `rows` are the spots of each rank from left to right, and
    /// `paths` the spots each edge passes from its upper end to its lower one, which is `from` for a `turned` edge.
    pub(crate) fn draw(
        &self,
        spots: &[Spot],
        rows: &[Vec<usize>],
        paths: &[Vec<usize>],
        turned: &[bool],
        ranks: Vec<i64>,
    ) -> Placed {
        let centers = spots[..self.nodes.len()].iter().map(|s| s.at);
        let nodes: Vec<(f64, f64)> = centers.map(|at| from_tb(self.dir, at)).collect();
        let mut orders = vec![0; nodes.len()];
        for row in rows {
            let nodes = row.iter().filter(|&&i| spots[i].kind == Kind::Node);
            nodes.enumerate().for_each(|(k, &i)| orders[i] = k);
        }
        Placed {
            edges: self.edge_points(spots, rows, paths, turned),
            groups: self.frames(&nodes, spots),
            nodes,
            ranks,
            orders,
        }
    }

    fn edge_points(
        &self,
        spots: &[Spot],
        rows: &[Vec<usize>],
        paths: &[Vec<usize>],
        turned: &[bool],
    ) -> Vec<EdgePoints> {
        let mut room = vec![(0.0, 0.0); spots.len()];
        for row in rows {
            let of = |&i: &usize| {
                let Spot { kind, at, size, .. } = spots[i];
                let beside = if kind == Kind::Node { NEAR } else { 0.0 };
                (at.0, size.0 / 2.0 + beside, kind != Kind::Bend)
            };
            let rooms = rooms(&row.iter().map(of).collect::<Vec<_>>());
            row.iter().zip(rooms).for_each(|(&i, r)| room[i] = r);
        }
        let stop = |&i: &usize| {
            let (spot, node) = (&spots[i], self.nodes.get(i));
            Stop {
                item: i,
                x: spot.at.0,
                y: spot.at.1,
                half: spot.size.0 / 2.0 - node.map_or(0.0, |nd| size_tb(self.dir, nd.corner).0),
                rank: spot.rank,
                label: spot.kind == Kind::Label,
                room: room[i],
                mark: 0.0,
            }
        };
        let way = |((path, edge), &turned): ((&Vec<usize>, &Edge), &bool)| {
            let mut way: Vec<Stop> = path.iter().map(stop).collect();
            if let [u, .., v] = &mut way[..] {
                [u.mark, v.mark] = edge.marks_down(turned);
            }
            way
        };
        let ways: Vec<_> = paths.iter().zip(self.edges).zip(turned).map(way).collect();
        let lines = self.edges.iter().zip(lines(&ways)).zip(turned);
        let drawn = |((edge, line), &turned): ((&Edge, EdgePoints), &bool)| {
            let (mut points, label) = if edge.from == edge.to {
                self.loop_line(&spots[edge.from], edge.label)
            } else {
                line
            };
            if turned {
                points.reverse();
            }
            let points = points.into_iter().map(|p| from_tb(self.dir, p)).collect();
            (points, label.map(|p| from_tb(self.dir, p)))
        };
        lines.map(drawn).collect()
    }

    /// The line of an edge from a node to itself, on its right, and the center of its label.
    fn loop_line(&self, node: &Spot, label: Option<(f64, f64)>) -> EdgePoints {
        let ((x, y), (w, h)) = (node.at, node.size);
        let r = x + w / 2.0;
        let points = vec![
            (r - 1.0, y - h / 4.0),
            (r + LOOP, y - h / 4.0),
            (r + LOOP, y + h / 4.0),
            (r - 1.0, y + h / 4.0),
        ];
        let label = label.map(|l| (r + LOOP + size_tb(self.dir, l).0 / 2.0 + 4.0, y));
        (points, label)
    }

    /// The frames of the groups around their nodes at `centers`, the labels of the edges in them and inner frames, with
    /// the label on top, as drawn.
    fn frames(&self, centers: &[(f64, f64)], spots: &[Spot]) -> Vec<(f64, f64, f64, f64)> {
        let (groups, pad) = (self.groups, self.sp.group_pad);
        let mut frames: Vec<Option<(f64, f64, f64, f64)>> = vec![None; groups.len()];
        let mut inner_first: Vec<usize> = (0..groups.len()).collect();
        inner_first.sort_by_key(|&g| std::cmp::Reverse(chain_of(groups, Some(g)).len()));
        for g in inner_first {
            let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            let nodes = self.nodes.iter().zip(centers);
            let nodes = nodes.filter(|(nd, _)| nd.group == Some(g));
            let labels = spots.iter().filter(|s| s.kind == Kind::Label);
            let labels = labels.filter(|s| s.group == Some(g));
            let labels = labels.map(|s| (from_tb(self.dir, s.at), size_tb(self.dir, s.size)));
            for ((cx, cy), (w, h)) in nodes.map(|(nd, &at)| (at, (nd.w, nd.h))).chain(labels) {
                x0 = x0.min(cx - w / 2.0);
                x1 = x1.max(cx + w / 2.0);
                y0 = y0.min(cy - h / 2.0);
                y1 = y1.max(cy + h / 2.0);
            }
            let inner = frames.iter().zip(groups);
            let inner = inner.filter(|(_, group)| group.parent == Some(g));
            for (x, y, w, h) in inner.filter_map(|(f, _)| *f) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + w);
                y1 = y1.max(y + h);
            }
            if x0 > x1 {
                continue;
            }
            let (lw, lh) = groups[g].label;
            let (x, y) = (x0 - pad, y0 - pad - lh);
            let w = (x1 - x0 + 2.0 * pad).max(lw + 16.0);
            frames[g] = Some((x, y, w, y1 + pad - y));
        }
        frames.into_iter().map(|f| f.unwrap_or_default()).collect()
    }
}
