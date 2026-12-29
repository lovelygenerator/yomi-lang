//! The items in the ranks when a graph is laid out again, and their places: near the previous ones, new items next to
//! their neighbours.

use super::ranks::{Old, Ranked};
use super::{Placed, Previous, chain_of, size_tb, to_tb};
use crate::drawing::{Graph, Kind, LOOP, Spot};

/// How many times the items follow their neighbours.
const SWEEPS: usize = 8;

struct Item {
    kind: Kind,
    /// Width across the ranks and height along them.
    w: f64,
    h: f64,
    /// Groups from the outermost to the innermost.
    chain: Vec<usize>,
    row: usize,
    /// Where it would like to be across the ranks, and how strongly.
    target: f64,
    weight: f64,
    /// Whether its target follows its neighbours.
    free: bool,
    /// Extra space on its right (an edge to itself).
    right: f64,
}

/// The items on rows of their own: nodes on even ones, labels and bends of edges between.
pub(super) struct Rows<'a> {
    graph: Graph<'a>,
    items: Vec<Item>,
    rows: Vec<Vec<usize>>,
    /// The items of each edge from its upper end to its lower one (none for an edge to itself).
    paths: Vec<Vec<usize>>,
    /// The neighbours of each item in the row above and in the row below, with the strength of the edges.
    near: [Vec<Vec<(usize, f64)>>; 2],
    /// The place of each item across the ranks.
    x: Vec<f64>,
}

impl<'a> Rows<'a> {
    pub(super) fn new(graph: Graph<'a>, old: &Old, ranked: &Ranked) -> Self {
        let mut items: Vec<Item> = Vec::new();
        for (i, nd) in graph.nodes.iter().enumerate() {
            let (w, h) = size_tb(graph.dir, (nd.w, nd.h));
            let loops = graph.edges.iter().any(|e| e.from == i && e.to == i);
            items.push(Item {
                kind: Kind::Node,
                w,
                h,
                chain: chain_of(graph.groups, nd.group),
                row: 2 * ranked.rank[i] as usize,
                target: old.at[i].map_or(0.0, |p| p.0),
                weight: old.at[i].map_or(1.0, |_| 100.0 * hold(graph, old, i)),
                free: old.at[i].is_none(),
                right: if loops { LOOP } else { 0.0 },
            });
        }
        let mut paths = vec![Vec::new(); graph.edges.len()];
        for (e, edge) in graph.edges.iter().enumerate() {
            if edge.from == edge.to {
                continue;
            }
            let (u, v) = edge.down(ranked.turned[e]);
            let (a, b) = (items[u].row, items[v].row);
            // The innermost group that holds both ends.
            let both = items[u].chain.iter().zip(&items[v].chain);
            let chain: Vec<usize> = both.take_while(|(x, y)| x == y).map(|(x, _)| *x).collect();
            paths[e].push(u);
            for row in a + 1..b {
                let label = edge.label.filter(|_| row == a + 1 + 2 * ((b - a - 2) / 4));
                let (w, h) = label.map_or((0.0, 0.0), |l| size_tb(graph.dir, l));
                paths[e].push(items.len());
                items.push(Item {
                    kind: label.map_or(Kind::Bend, |_| Kind::Label),
                    w,
                    h,
                    chain: chain.clone(),
                    row,
                    target: 0.0,
                    weight: 1.0,
                    free: true,
                    right: 0.0,
                });
            }
            paths[e].push(v);
        }
        let last = items.iter().map(|it| it.row).max().unwrap_or(0);
        let mut rows = vec![Vec::new(); last + 1];
        for (i, it) in items.iter().enumerate() {
            rows[it.row].push(i);
        }
        let mut near = [vec![Vec::new(); items.len()], vec![Vec::new(); items.len()]];
        for (path, edge) in paths.iter().zip(graph.edges) {
            for w in path.windows(2) {
                near[0][w[1]].push((w[0], edge.weight));
                near[1][w[0]].push((w[1], edge.weight));
            }
        }
        Rows {
            graph,
            items,
            rows,
            paths,
            near,
            x: Vec::new(),
        }
    }

    /// The line of each row along the ranks, and half its height: the previous line of its nodes when it had one, moved
    /// only as far as the heights and the frames of the groups need.
    pub(super) fn along(&self, old: &Old, ranked: &Ranked) -> (Vec<f64>, Vec<f64>) {
        let count = self.rows.len();
        let height = |r: &Vec<usize>| r.iter().map(|&i| self.items[i].h).fold(0.0, f64::max);
        let half: Vec<f64> = self.rows.iter().map(|r| height(r) / 2.0).collect();
        let [above, below] = self.graph.frame_space(count, |i| self.items[i].row);
        let need = |k: usize| {
            half[k - 1] + self.graph.sp.rank_sep / 2.0 + half[k] + below[k - 1] + above[k]
        };
        let mut known: Vec<Option<f64>> = vec![None; count];
        for (i, at) in old.at.iter().enumerate() {
            if let Some((_, y)) = at.filter(|_| ranked.kept[i]) {
                let row = &mut known[self.items[i].row];
                *row = Some(row.map_or(y, |q| q.max(y)));
            }
        }
        let first = known.iter().position(Option::is_some).unwrap_or(0);
        let mut y = vec![0.0; count];
        y[first] = known[first].unwrap_or(0.0);
        for k in first + 1..count {
            let min = y[k - 1] + need(k);
            y[k] = known[k].map_or(min, |y| y.max(min));
        }
        for k in (0..first).rev() {
            y[k] = y[k + 1] - need(k + 1);
        }
        // Labels and bends halfway between their neighbours when there is room.
        for k in (1..count.saturating_sub(1)).step_by(2) {
            let (a, b) = (y[k - 1] + need(k), y[k + 1] - need(k + 1));
            if a <= b {
                y[k] = ((y[k - 1] + y[k + 1]) / 2.0).clamp(a, b);
            }
        }
        (y, half)
    }

    /// Gives the bends of the edges that were there the places where those crossed their rows (`y`) before, and every
    /// other free item one on the line between its neighbours.
    pub(super) fn follow(&mut self, old: &Old, prev: &Previous, y: &[f64]) {
        for (path, edge) in self.paths.iter().zip(self.graph.edges) {
            let Some(points) = prev.edges.get(&edge.key) else {
                continue;
            };
            if path.is_empty() || old.moved[edge.from] || old.moved[edge.to] {
                continue;
            }
            let points = points.iter().map(|p| to_tb(self.graph.dir, *p));
            let points: Vec<(f64, f64)> = points.collect();
            for &i in &path[1..path.len() - 1] {
                let it = &mut self.items[i];
                if let Some(x) = x_at(&points, y[it.row]) {
                    (it.target, it.weight, it.free) = (x, 10.0 * edge.weight, false);
                }
            }
        }
        self.x = self.items.iter().map(|it| it.target).collect();
        for _ in 0..3 {
            for i in 0..self.items.len() {
                if self.items[i].free
                    && let Some(x) = self.pull(i, &[0, 1])
                {
                    self.x[i] = x;
                }
            }
        }
    }

    /// Where the neighbours on some sides pull an item: the mean of their places, weighted by their edges.
    fn pull(&self, i: usize, sides: &[usize]) -> Option<f64> {
        let (mut sum, mut total) = (0.0, 0.0);
        for &(j, w) in sides.iter().flat_map(|&s| &self.near[s][i]) {
            sum += self.x[j] * w;
            total += w;
        }
        (total > 0.0).then_some(sum / total)
    }

    /// Orders the rows by where their items would like to be and gives the items their places.
    pub(super) fn arrange(&mut self, old: &Old) {
        for sweep in 0..SWEEPS {
            // Centers of the groups across all rows, so that each group stays in one piece in every row.
            let mut centre = vec![(0.0, 0.0); self.graph.groups.len()];
            for (it, x) in self.items.iter().zip(&self.x) {
                for &g in &it.chain {
                    centre[g] = (centre[g].0 + x, centre[g].1 + 1.0);
                }
            }
            let centre: Vec<f64> = centre.iter().map(|(sum, n)| sum / n).collect();
            let down = sweep % 2 == 0;
            for k in 0..self.rows.len() {
                let k = if down { k } else { self.rows.len() - 1 - k };
                // Free items follow their neighbours on the side already placed in this sweep.
                for &i in &self.rows[k] {
                    if self.items[i].free {
                        let side = self.pull(i, &[usize::from(!down)]);
                        let x = side.or_else(|| self.pull(i, &[0, 1]));
                        self.items[i].target = x.unwrap_or(self.x[i]);
                    }
                }
                let items = &self.items;
                self.rows[k].sort_by(|&a, &b| {
                    let same = shared(&items[a].chain, &items[b].chain);
                    let group = |i: usize| items[i].chain.get(same).map(|&g| centre[g]);
                    let key = |i: usize| group(i).unwrap_or(items[i].target);
                    let order = |i: usize| old.order.get(i).copied().unwrap_or(usize::MAX);
                    let target = items[a].target.total_cmp(&items[b].target);
                    let place = (order(a), a).cmp(&(order(b), b));
                    key(a).total_cmp(&key(b)).then(target).then(place)
                });
                self.place_row(k);
            }
        }
    }

    /// Gives the items of a row the places nearest to where they would like to be.
    fn place_row(&mut self, k: usize) {
        let row = &self.rows[k];
        let targets = row.iter().map(|&i| &self.items[i]);
        let targets: Vec<(f64, f64)> = targets.map(|it| (it.target, it.weight)).collect();
        let gaps: Vec<f64> = row.windows(2).map(|w| self.gap(w[0], w[1])).collect();
        for (&i, x) in row.iter().zip(place(&targets, &gaps)) {
            self.x[i] = x;
        }
    }

    /// The space between the centers of two neighbours in a row: their halves, the frames of the groups between them, and
    /// a loop on the left one.
    fn gap(&self, a: usize, b: usize) -> f64 {
        let (a, b, sp) = (&self.items[a], &self.items[b], self.graph.sp);
        let half = |it: &Item| match it.kind {
            Kind::Node => it.w / 2.0 + sp.node_sep / 2.0,
            Kind::Label | Kind::Bend => it.w / 2.0 + sp.edge_sep / 2.0,
        };
        let same = shared(&a.chain, &b.chain);
        let out = (a.chain.len() - same) as f64 * sp.group_pad;
        let into = b.chain[same..].iter();
        let into: f64 = into
            .map(|&g| sp.group_pad + self.graph.label_room(g).0)
            .sum();
        half(a) + half(b) + a.right + out + into
    }

    /// Moves the items that are free (a new node, or an edge's bend or label that had no place before) along their rows
    /// to where their edges cross fewer edges, as far as the groups stay in one piece. The nodes that were there keep
    /// their order.
    pub(super) fn uncross(&mut self) {
        let number = |row: &[usize], slot: &mut [usize]| {
            row.iter().enumerate().for_each(|(k, &i)| slot[i] = k);
        };
        let mut slot = vec![0; self.items.len()];
        self.rows.iter().for_each(|row| number(row, &mut slot));
        let mut changed = false;
        for k in (0..self.rows.len()).chain(0..self.rows.len()) {
            for i in self.rows[k].clone() {
                if !self.items[i].free {
                    continue;
                }
                let from = slot[i];
                let mut rest = self.rows[k].clone();
                rest.remove(from);
                let mut best = (self.crossings(k, &slot), from);
                for to in (0..=rest.len()).filter(|&to| to != from) {
                    let mut row = rest.clone();
                    row.insert(to, i);
                    if self.whole(&row) {
                        let mut slot = slot.clone();
                        number(&row, &mut slot);
                        let count = self.crossings(k, &slot);
                        if count < best.0 {
                            best = (count, to);
                        }
                    }
                }
                if best.1 != from {
                    rest.insert(best.1, i);
                    number(&rest, &mut slot);
                    self.rows[k] = rest;
                    changed = true;
                }
            }
        }
        if !changed {
            return;
        }
        // Places in the new order, free items between their neighbours.
        for _ in 0..4 {
            for k in 0..self.rows.len() {
                for &i in &self.rows[k] {
                    if self.items[i].free
                        && let Some(x) = self.pull(i, &[0, 1])
                    {
                        self.items[i].target = x;
                    }
                }
                self.place_row(k);
            }
        }
    }

    /// The crossings of the edges on both sides of a row when the items are at the places `slot` in their rows.
    fn crossings(&self, k: usize, slot: &[usize]) -> usize {
        let below = |row: &Vec<usize>| {
            let ends = |&i: &usize| self.near[1][i].iter().map(move |&(j, _)| (i, j));
            let edges = row.iter().flat_map(ends).map(|(i, j)| (slot[i], slot[j]));
            let edges: Vec<(usize, usize)> = edges.collect();
            let cross = |a: &(usize, usize), b: &(usize, usize)| {
                (a.0 < b.0 && a.1 > b.1) || (a.0 > b.0 && a.1 < b.1)
            };
            let after = |(n, a)| edges[n + 1..].iter().filter(|b| cross(a, b)).count();
            edges.iter().enumerate().map(after).sum::<usize>()
        };
        self.rows[k.saturating_sub(1)..=k].iter().map(below).sum()
    }

    /// Whether each group is in one piece in a row.
    fn whole(&self, row: &[usize]) -> bool {
        let mut groups: Vec<usize> = row
            .iter()
            .flat_map(|&i| self.items[i].chain.iter().copied())
            .collect();
        groups.sort();
        groups.dedup();
        groups.iter().all(|g| {
            let within = |i: &usize| self.items[*i].chain.contains(g);
            let count = row.iter().filter(|i| within(i)).count();
            let ends = (row.iter().position(within), row.iter().rposition(within));
            matches!(ends, (Some(a), Some(b)) if b - a + 1 == count)
        })
    }

    pub(super) fn draw(&self, y: &[f64], half: &[f64], ranked: Ranked) -> Placed {
        let spot = |(it, &x): (&Item, &f64)| Spot {
            kind: it.kind,
            at: (x, y[it.row]),
            size: (it.w, it.h),
            rank: half[it.row],
            group: it.chain.last().copied(),
        };
        let spots: Vec<Spot> = self.items.iter().zip(&self.x).map(spot).collect();
        let Ranked { rank, turned, .. } = ranked;
        self.graph
            .draw(&spots, &self.rows, &self.paths, &turned, rank)
    }
}

/// How strongly a node that was there keeps its place: more with a strong edge to another node that was there.
fn hold(graph: Graph<'_>, old: &Old, i: usize) -> f64 {
    let ends = |e: &&super::Edge| match (e.from == i, e.to == i) {
        (true, false) => old.at[e.to].is_some(),
        (false, true) => old.at[e.from].is_some(),
        _ => false,
    };
    let held = graph.edges.iter().filter(ends);
    held.map(|e| e.weight).fold(1.0, f64::max)
}

/// How many of the outermost groups are the same.
fn shared(a: &[usize], b: &[usize]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// Where a line crosses the height `y`.
fn x_at(line: &[(f64, f64)], y: f64) -> Option<f64> {
    line.windows(2).find_map(|w| {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        let (a, b) = (y0.min(y1), y0.max(y1));
        if y < a - 0.5 || y > b + 0.5 {
            return None;
        }
        Some(if (y1 - y0).abs() < 1e-9 {
            (x0 + x1) / 2.0
        } else {
            x0 + (x1 - x0) * (y - y0) / (y1 - y0)
        })
    })
}

/// Positions in one rank, in order: as close to the targets as their weights ask, with at least `gaps[i]` between the
/// `i`-th and the next (weighted isotonic regression by pooling adjacent violators).
fn place(targets: &[(f64, f64)], gaps: &[f64]) -> Vec<f64> {
    let mut offset = Vec::with_capacity(targets.len());
    let mut c = 0.0;
    for i in 0..targets.len() {
        offset.push(c);
        if i < gaps.len() {
            c += gaps[i];
        }
    }
    // Blocks of (weighted sum, weight, count).
    let mut blocks: Vec<(f64, f64, usize)> = Vec::new();
    for (i, &(t, w)) in targets.iter().enumerate() {
        blocks.push((w * (t - offset[i]), w, 1));
        while blocks.len() > 1 {
            let (s1, w1, n1) = blocks[blocks.len() - 1];
            let (s0, w0, n0) = blocks[blocks.len() - 2];
            if s0 / w0 > s1 / w1 {
                blocks.pop();
                let last = blocks.len() - 1;
                blocks[last] = (s0 + s1, w0 + w1, n0 + n1);
            } else {
                break;
            }
        }
    }
    let mut out = Vec::with_capacity(targets.len());
    for (s, w, k) in blocks {
        for _ in 0..k {
            let i = out.len();
            out.push(s / w + offset[i]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn place_keeps_the_gaps_and_stays_near_the_targets() {
        // Two items that want the same place: the heavy one stays.
        let xs = place(&[(0.0, 100.0), (0.0, 1.0)], &[10.0]);
        assert!((xs[0] - 0.0).abs() < 0.2 && (xs[1] - xs[0] - 10.0).abs() < 1e-9);
        // Items already apart do not move.
        assert_eq!(place(&[(0.0, 1.0), (50.0, 1.0)], &[10.0]), vec![0.0, 50.0]);
    }
}
