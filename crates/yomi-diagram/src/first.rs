//! The first layered layout of a chart, without a previous one (after Sugiyama et al. 1981): turn the edges that close
//! a cycle, rank the nodes, order each rank so that few edges cross, and place the nodes near their neighbours. No node
//! goes into the frame of a group it is not in.
//!
//! It takes and gives the same types as [`relayout`](crate::stable::relayout), which lays the chart out again.

use std::collections::BTreeSet;

use crate::drawing::{Graph, Kind, LOOP, Spot};
use crate::lines::{HEAD, TURN, turns};
use crate::stable::{Dir, Edge, Group, Node, Placed, chain_of, size_tb};

/// How many times the nodes go nearer to their neighbours along the ranks.
const RANKINGS: usize = 6;
/// How many times the ranks are ordered, and how many times without fewer crossings before the best order is taken.
const ORDERINGS: usize = 24;
const PATIENCE: usize = 4;
/// How many times the nodes go nearer to their neighbours across the ranks.
const PLACINGS: usize = 24;
/// How strongly an edge that leads back pulls, against one that leads on.
const BACK: f64 = 0.25;
/// How many times whole lines of nodes are moved after that.
const ALIGNINGS: usize = 16;
/// The room of a group on a side with nothing beside it, more than any chart needs in one step.
const FREE: f64 = 1e4;

/// What stands in a row: nodes on the even ones, bends and labels of edges on all between their ends.
struct Item {
    kind: Kind,
    /// Whether it is on an edge that leads back.
    back: bool,
    /// Width across the ranks and height along them.
    w: f64,
    h: f64,
    /// Extra space on its right (an edge to itself).
    right: f64,
    /// Its groups from the outermost to the innermost.
    chain: Vec<usize>,
    row: usize,
}

/// Lays a graph out from nothing. Every group has a node or a group in it.
pub(crate) fn layout(graph: Graph<'_>) -> Placed {
    let Graph {
        dir,
        nodes,
        edges,
        groups,
        ..
    } = graph;
    let turned = turned(nodes.len(), edges);
    let down: Vec<(usize, usize, f64)> = edges
        .iter()
        .zip(&turned)
        .filter(|(e, _)| e.from != e.to)
        .map(|(e, &t)| (e.down(t).0, e.down(t).1, e.weight))
        .collect();
    let ranks = ranks(nodes, groups, &down);
    let mut g = Grid {
        graph,
        items: Vec::new(),
        near: Default::default(),
    };
    for (i, nd) in nodes.iter().enumerate() {
        let (w, h) = size_tb(dir, (nd.w, nd.h));
        // An edge to itself goes around on the right, with its label.
        let right = edges
            .iter()
            .filter(|e| e.from == i && e.to == i)
            .map(|e| LOOP + e.label.map_or(0.0, |l| size_tb(dir, l).0 + 4.0))
            .fold(0.0, f64::max);
        g.items.push(Item {
            kind: Kind::Node,
            back: false,
            w,
            h,
            right,
            chain: chain_of(groups, nd.group),
            row: 2 * ranks[i],
        });
    }
    let paths: Vec<Vec<usize>> = edges
        .iter()
        .zip(&turned)
        .map(|(e, &t)| g.add_path(e.down(t), e.label, t))
        .collect();
    g.add_rooms();
    g.near = [
        vec![Vec::new(); g.items.len()],
        vec![Vec::new(); g.items.len()],
    ];
    // The edges that lead on come first where nothing else decides.
    let mut on_first: Vec<usize> = (0..edges.len()).collect();
    on_first.sort_by_key(|&k| turned[k]);
    for (e, path) in on_first.iter().map(|&k| (&edges[k], &paths[k])) {
        for w in path.windows(2) {
            // Long edges are kept straight.
            let ends = w.iter().filter(|&&i| g.items[i].kind == Kind::Node).count();
            let on = if g.items[path[1]].back { BACK } else { 1.0 };
            let weight = [8.0, 2.0, 1.0][ends] * on * e.weight;
            g.near[0][w[1]].push((w[0], weight));
            g.near[1][w[0]].push((w[1], weight));
        }
    }

    let rows = g.order();
    let x = g.across(&rows, &paths);
    let mut turning = vec![0.0; rows.len()];
    for (path, turns) in paths.iter().zip(turns(&paths, |&i| (i, x[i]))) {
        let gaps = [g.items[path[0]].row + 1, g.items[path[path.len() - 1]].row];
        for (row, (_, n)) in gaps
            .into_iter()
            .zip(turns)
            .filter_map(|(r, t)| Some((r, t?)))
        {
            turning[row] = f64::max(turning[row], n as f64 * TURN + HEAD);
        }
    }
    let (y, half) = g.along(&rows, &turning);
    let spot = |(it, &x): (&Item, &f64)| Spot {
        kind: it.kind,
        at: (x, y[it.row]),
        size: (it.w, it.h),
        rank: half[it.row],
        group: it.chain.last().copied(),
    };
    let spots: Vec<Spot> = g.items.iter().zip(&x).map(spot).collect();
    let ranks = ranks.iter().map(|&r| r as i64).collect();
    graph.draw(&spots, &rows, &paths, &turned, ranks)
}

/// Which edges to turn so that the rest makes no cycle: those back to a node on the way from the first nodes.
fn turned(n: usize, edges: &[Edge]) -> Vec<bool> {
    let mut out = vec![Vec::new(); n];
    let mut entered = vec![false; n];
    for (i, e) in edges.iter().enumerate().filter(|(_, e)| e.from != e.to) {
        out[e.from].push(i);
        entered[e.to] = true;
    }
    let mut turned = vec![false; edges.len()];
    let (mut seen, mut open) = (vec![false; n], vec![false; n]);
    // From the nodes that no edge enters, then from the first of those in cycles.
    for start in (0..n).filter(|&v| !entered[v]).chain(0..n) {
        if seen[start] {
            continue;
        }
        let mut way = vec![(start, 0)];
        while let Some((v, k)) = way.last_mut() {
            (seen[*v], open[*v]) = (true, true);
            let Some(&e) = out[*v].get(*k) else {
                open[*v] = false;
                way.pop();
                continue;
            };
            *k += 1;
            let to = edges[e].to;
            turned[e] = open[to];
            if !seen[to] {
                way.push((to, 0));
            }
        }
    }
    turned
}

/// Places on a line of which some come at least a distance after others.
struct Line {
    /// For each place, those before it and those after it, with the distances.
    into: Vec<Vec<(usize, f64)>>,
    out: Vec<Vec<(usize, f64)>>,
    /// The places, each after those before it.
    order: Vec<usize>,
}

impl Line {
    fn new(n: usize, after: &[(usize, usize, f64)]) -> Self {
        let (mut into, mut out) = (vec![Vec::new(); n], vec![Vec::new(); n]);
        for &(a, b, min) in after {
            into[b].push((a, min));
            out[a].push((b, min));
        }
        let mut waits: Vec<usize> = into.iter().map(Vec::len).collect();
        let mut order: Vec<usize> = (0..n).filter(|&v| waits[v] == 0).collect();
        let mut k = 0;
        while k < order.len() {
            for &(b, _) in &out[order[k]] {
                waits[b] -= 1;
                if waits[b] == 0 {
                    order.push(b);
                }
            }
            k += 1;
        }
        Line { into, out, order }
    }

    /// The first place `v` can have, not before `least`, and the last one.
    fn room(&self, v: usize, x: &[f64], least: f64) -> (f64, f64) {
        let low = self.into[v].iter().map(|&(u, m)| x[u] + m);
        let high = self.out[v].iter().map(|&(w, m)| x[w] - m);
        (low.fold(least, f64::max), high.fold(f64::MAX, f64::min))
    }

    /// The nearest places that keep the distances: the middle between those that only move forward and those that only
    /// move back.
    fn spread(&self, x: &mut [f64]) {
        let (mut a, mut b) = (x.to_vec(), x.to_vec());
        for &v in &self.order {
            a[v] = self.room(v, &a, a[v]).0;
        }
        for &v in self.order.iter().rev() {
            b[v] = b[v].min(self.room(v, &b, 0.0).1);
        }
        for (x, (a, b)) in x.iter_mut().zip(a.iter().zip(&b)) {
            *x = (a + b) / 2.0;
        }
    }
}

/// The distances between places, some of which are one: `block` has a place that stands for each.
fn joined(block: &[usize], after: &[(usize, usize, f64)]) -> Vec<(usize, usize, f64)> {
    after
        .iter()
        .map(|&(a, b, min)| (block[a], block[b], min))
        .collect()
}

/// Makes one place of each pair, as far as the distances leave an order.
fn join(block: &mut Vec<usize>, pairs: &[(usize, usize)], after: &[(usize, usize, f64)]) {
    let mut next = block.clone();
    for &(a, b) in pairs {
        let (to, from) = (next[a].min(next[b]), next[a].max(next[b]));
        next.iter_mut()
            .filter(|b| **b == from)
            .for_each(|b| *b = to);
    }
    if Line::new(next.len(), &joined(&next, after)).order.len() == next.len() {
        *block = next;
    } else if pairs.len() > 1 {
        let (first, rest) = pairs.split_at(pairs.len() / 2);
        join(block, first, after);
        join(block, rest, after);
    }
}

/// The rank of each node, with short edges and with groups over few ranks. `down` are the edges as they lead down.
fn ranks(nodes: &[Node], groups: &[Group], down: &[(usize, usize, f64)]) -> Vec<usize> {
    let n = nodes.len();
    let count = n + 2 * groups.len();
    // Each group has a first and a last rank around those of what is in it.
    let ends = |g: usize| (n + 2 * g, n + 2 * g + 1);
    let mut after: Vec<(usize, usize, f64)> = down.iter().map(|&(u, v, _)| (u, v, 1.0)).collect();
    let mut pulls = down.to_vec();
    pulls.extend((0..groups.len()).map(|g| (ends(g).0, ends(g).1, 1.0)));
    let inner = nodes.iter().enumerate().map(|(i, nd)| ((i, i), nd.group));
    let inner = inner.chain((0..groups.len()).map(|g| (ends(g), groups[g].parent)));
    for ((a, b), group) in inner {
        if let Some(g) = group {
            after.extend([(ends(g).0, a, 0.0), (b, ends(g).1, 0.0)]);
        }
    }
    let mut near = vec![Vec::new(); count];
    for (a, b, weight) in pulls {
        near[a].push((b, weight));
        near[b].push((a, weight));
    }
    // Each as early as it goes, then as late as it goes where that makes its edges shorter.
    let line = Line::new(count, &after);
    let mut x = vec![0.0; count];
    for &v in &line.order {
        x[v] = line.room(v, &x, 0.0).0;
    }
    for round in 0..RANKINGS {
        for k in 0..count {
            let v = line.order[if round % 2 == 0 { count - 1 - k } else { k }];
            let (low, high) = line.room(v, &x, 0.0);
            let length =
                |r: f64| -> f64 { near[v].iter().map(|&(w, k)| (x[w] - r).abs() * k).sum() };
            x[v] = if high < f64::MAX && length(high) < length(low) {
                high
            } else {
                low
            };
        }
    }
    // No rank without a node.
    let mut used = x[..n].to_vec();
    used.sort_by(f64::total_cmp);
    used.dedup();
    x[..n]
        .iter()
        .map(|r| used.partition_point(|u| u < r))
        .collect()
}

/// An item and where it would like to be in its row.
type Keyed = (usize, Option<f64>);

struct Grid<'a> {
    graph: Graph<'a>,
    items: Vec<Item>,
    /// The neighbours of each item in the row above and in the row below, with the strength of the edges.
    near: [Vec<Vec<(usize, f64)>>; 2],
}

impl Grid<'_> {
    /// Adds the bends of an edge from `u` down to `v`, and its label halfway. Returns the way with its ends.
    fn add_path(
        &mut self,
        (u, v): (usize, usize),
        label: Option<(f64, f64)>,
        back: bool,
    ) -> Vec<usize> {
        let (a, b) = (self.items[u].row, self.items[v].row);
        let both = self.items[u].chain.iter().zip(&self.items[v].chain);
        let chain: Vec<usize> = both.take_while(|(x, y)| x == y).map(|(x, _)| *x).collect();
        let mut path = vec![u];
        for row in a + 1..b {
            let label = label.filter(|_| row == a + 1 + 2 * ((b - a - 2) / 4));
            let (w, h) = label.map_or((0.0, 0.0), |l| size_tb(self.graph.dir, l));
            path.push(self.items.len());
            self.items.push(Item {
                kind: label.map_or(Kind::Bend, |_| Kind::Label),
                back,
                w,
                h,
                right: 0.0,
                chain: chain.clone(),
                row,
            });
        }
        path.push(v);
        path
    }

    /// Keeps a place for each group in the rows between its nodes where nothing of it is.
    fn add_rooms(&mut self) {
        let mut inner_first: Vec<usize> = (0..self.graph.groups.len()).collect();
        inner_first.sort_by_key(|&g| std::cmp::Reverse(chain_of(self.graph.groups, Some(g)).len()));
        let spans = self.graph.spans(|i| self.items[i].row);
        for g in inner_first {
            let Some((a, b)) = spans[g] else { continue };
            let mut empty = vec![true; b + 1];
            for it in self
                .items
                .iter()
                .filter(|it| it.row <= b && it.chain.contains(&g))
            {
                empty[it.row] = false;
            }
            self.items
                .extend((a..=b).filter(|&row| empty[row]).map(|row| Item {
                    kind: Kind::Bend,
                    back: false,
                    w: 0.0,
                    h: 0.0,
                    right: 0.0,
                    chain: chain_of(self.graph.groups, Some(g)),
                    row,
                }));
        }
    }

    /// Where the neighbours on some sides pull an item, by its place in `x`, and how strongly.
    fn pull(&self, i: usize, sides: &[usize], x: &[f64]) -> Option<(f64, f64)> {
        let near = || sides.iter().flat_map(|&s| &self.near[s][i]);
        let total: f64 = near().map(|&(_, w)| w).sum();
        (total > 0.0).then(|| (near().map(|&(j, w)| x[j] * w).sum::<f64>() / total, total))
    }

    /// The middle of the places of the neighbours of some items that stand in one line, each counted as strongly as
    /// its edge.
    fn median(&self, block: &[usize], sides: &[usize], x: &[f64]) -> f64 {
        let near = block
            .iter()
            .flat_map(|&i| sides.iter().flat_map(move |&s| &self.near[s][i]))
            .filter(|(j, _)| !block.contains(j));
        let mut near: Vec<(f64, f64)> = near.map(|&(j, w)| (x[j], w)).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let half = near.iter().map(|p| p.1).sum::<f64>() / 2.0;
        let mut sum = 0.0;
        for (k, &(at, w)) in near.iter().enumerate() {
            sum += w;
            if sum > half {
                return at;
            }
            if sum == half {
                return (at + near[k + 1].0) / 2.0;
            }
        }
        block.iter().map(|&i| x[i]).sum::<f64>() / block.len() as f64
    }

    /// The order of the items in each row, with few crossings.
    fn order(&self) -> Vec<Vec<usize>> {
        let count = self.items.iter().map(|it| it.row + 1).max().unwrap_or(0);
        // First as the edges lead down from the nodes at the top.
        let mut rows: Vec<Vec<usize>> = vec![Vec::new(); count];
        let mut seen = vec![false; self.items.len()];
        let mut starts: Vec<usize> = (0..self.items.len()).collect();
        starts.sort_by_key(|&i| self.items[i].row);
        for start in starts {
            let mut way = vec![start];
            while let Some(i) = way.pop() {
                if !std::mem::replace(&mut seen[i], true) {
                    rows[self.items[i].row].push(i);
                    way.extend(self.near[1][i].iter().rev().map(|&(j, _)| j));
                }
            }
        }
        let mut at = vec![0.0; self.items.len()];
        let mut best = ((usize::MAX, 0, 0), Vec::new());
        let mut idle = 0;
        for sweep in 0..ORDERINGS {
            for row in &rows {
                row.iter().enumerate().for_each(|(k, &i)| at[i] = k as f64);
            }
            // The groups keep one order among themselves in all rows, so that their frames do not cross.
            let mut ranking = vec![(0.0, 0.0); self.graph.groups.len()];
            for (i, it) in self.items.iter().enumerate() {
                let x = self.pull(i, &[0, 1], &at).map_or(at[i], |p| p.0);
                for &g in &it.chain {
                    ranking[g] = (ranking[g].0 + x, ranking[g].1 + 1.0);
                }
            }
            let ranking: Vec<f64> = ranking.iter().map(|(sum, n)| sum / n).collect();
            let down = sweep % 2 == 1;
            for k in 0..count {
                let row = &mut rows[if down { k } else { count - 1 - k }];
                // The first time only the groups are gathered.
                let keys = row.iter().map(|&i| {
                    let pull = self.pull(i, &[usize::from(!down)], &at);
                    (i, pull.filter(|_| sweep > 0).map(|p| p.0))
                });
                let mut next = Vec::with_capacity(row.len());
                self.arrange(keys.collect(), 0, &ranking, sweep % 4 >= 2, &mut next);
                next.iter().enumerate().for_each(|(k, &i)| at[i] = k as f64);
                *row = next;
            }
            idle += 1;
            // The same order from the other side has as many crossings, but other edges first.
            let turned = rows.iter().map(|r| r.iter().rev().copied().collect());
            for rows in [rows.clone(), turned.collect()] {
                let cost = self.cost(&rows);
                if cost < best.0 {
                    best = (cost, rows);
                    idle = 0;
                }
            }
            if best.0 == (0, 0, 0) || idle == PATIENCE {
                break;
            }
        }
        best.1
    }

    /// Orders a part of a row by the keys of its items, each group in one piece and the groups by `ranking`. What has
    /// no key stays at its place. `turn` turns the order of equal keys.
    fn arrange(
        &self,
        row: Vec<Keyed>,
        depth: usize,
        ranking: &[f64],
        turn: bool,
        out: &mut Vec<usize>,
    ) {
        // Single items and whole groups.
        let mut units: Vec<(Option<usize>, Vec<Keyed>)> = Vec::new();
        for it in row {
            let group = self.items[it.0].chain.get(depth).copied();
            match units.iter_mut().find(|u| group.is_some() && u.0 == group) {
                Some(u) => u.1.push(it),
                None => units.push((group, vec![it])),
            }
        }
        let key = |u: &(Option<usize>, Vec<Keyed>)| {
            let keys: Vec<f64> = u.1.iter().filter_map(|i| i.1).collect();
            (!keys.is_empty()).then(|| keys.iter().sum::<f64>() / keys.len() as f64)
        };
        sort_some(&mut units, key, turn);
        sort_some(
            &mut units,
            |u| u.0.map(|g| ranking[g] + g as f64 * 1e-6),
            false,
        );
        for (group, items) in units {
            match group {
                Some(_) => self.arrange(items, depth + 1, ranking, turn, out),
                None => out.extend(items.iter().map(|i| i.0)),
            }
        }
    }

    /// How many edges cross, then how often an edge that leads back comes before one that leads on, and then how often a
    /// node comes before one written earlier.
    fn cost(&self, rows: &[Vec<usize>]) -> (usize, usize, usize) {
        let mut at = vec![0.0; self.items.len()];
        for row in rows {
            row.iter().enumerate().for_each(|(k, &i)| at[i] = k as f64);
        }
        let (mut crossings, mut wrong, mut late) = (0, 0, 0);
        for row in rows {
            crossings += self.crossings(row, &at);
            let mut backs = 0;
            for it in row
                .iter()
                .map(|&i| &self.items[i])
                .filter(|it| it.kind != Kind::Node)
            {
                backs += usize::from(it.back);
                wrong += if it.back { 0 } else { backs };
            }
            let nodes: Vec<usize> = row
                .iter()
                .copied()
                .filter(|&i| self.items[i].kind == Kind::Node)
                .collect();
            for (k, a) in nodes.iter().enumerate() {
                late += nodes[k + 1..].iter().filter(|b| *b < a).count();
            }
        }
        (crossings, wrong, late)
    }

    /// How many edges cross between a row and the one below.
    fn crossings(&self, row: &[usize], at: &[f64]) -> usize {
        // The lower ends of the edges so far, from left to right.
        let mut ends: Vec<f64> = Vec::new();
        let mut count = 0;
        for &i in row {
            let mut below: Vec<f64> = self.near[1][i].iter().map(|&(j, _)| at[j]).collect();
            count += below
                .iter()
                .map(|x| ends.len() - ends.partition_point(|e| e <= x))
                .sum::<usize>();
            ends.append(&mut below);
            ends.sort_by(f64::total_cmp);
        }
        count
    }

    /// The places of the items across the ranks.
    fn across(&self, rows: &[Vec<usize>], paths: &[Vec<usize>]) -> Vec<f64> {
        let n = self.items.len();
        let (left, right) = (|g: usize| n + 2 * g, |g: usize| n + 2 * g + 1);
        // From the left side of a group to what is in it.
        let inset = |g: usize| self.graph.sp.group_pad + self.graph.label_room(g).0;
        let mut after = Vec::new();
        for (g, group) in self.graph.groups.iter().enumerate() {
            let label = match self.graph.dir {
                Dir::TB | Dir::BT => group.label.0 + 16.0,
                Dir::LR | Dir::RL => 0.0,
            };
            after.push((left(g), right(g), label));
            if let Some(p) = group.parent {
                after.push((left(p), left(g), inset(p)));
                after.push((right(g), right(p), self.graph.sp.group_pad));
            }
        }
        for (i, it) in self.items.iter().enumerate() {
            if let Some(&g) = it.chain.last() {
                after.push((left(g), i, inset(g) + it.w / 2.0));
                after.push((i, right(g), it.w / 2.0 + it.right + self.graph.sp.group_pad));
            }
        }
        for w in rows.iter().flat_map(|row| row.windows(2)) {
            let (a, b) = (&self.items[w[0]], &self.items[w[1]]);
            let both = a.chain.iter().zip(&b.chain);
            let same = both.take_while(|(x, y)| x == y).count();
            // The side of an item, or of the outermost group that ends or starts between the two.
            let side = |it: &Item, item: (usize, f64), group: Option<usize>| match group {
                Some(side) => (side, self.graph.sp.node_sep / 2.0),
                None if it.kind == Kind::Node => (item.0, item.1 + self.graph.sp.node_sep / 2.0),
                None => (item.0, item.1 + self.graph.sp.edge_sep / 2.0),
            };
            let from = a.chain.get(same).map(|&g| right(g));
            let to = b.chain.get(same).map(|&g| left(g));
            let from = side(a, (w[0], a.w / 2.0 + a.right), from);
            let to = side(b, (w[1], b.w / 2.0), to);
            after.push((from.0, to.0, from.1 + to.1));
        }
        // All as close together as they go, then each to where most of its edges are straight, as far as there is room.
        let mut x = vec![0.0; n + 2 * self.graph.groups.len()];
        let line = Line::new(x.len(), &after);
        line.spread(&mut x);
        for sweep in 0..PLACINGS {
            // First only the rows above, then only those below, so that whole parts move.
            let sides = [&[0][..], &[1], &[0, 1]][(sweep / 4).min(2)];
            for k in 0..x.len() {
                let v = line.order[if sweep % 2 == 0 { k } else { x.len() - 1 - k }];
                let (low, high) = line.room(v, &x, f64::MIN);
                let to = if v < n {
                    self.median(&[v], sides, &x)
                } else {
                    (low + high) / 2.0
                };
                if low < high && (v < n || low > f64::MIN && high < f64::MAX) {
                    x[v] = to.clamp(low, high);
                }
            }
        }
        // Then what should stand in one line moves as a whole.
        let (blocks, twins) = self.blocks(paths, &x);
        let mut same: Vec<usize> = (0..x.len()).collect();
        let firm = blocks
            .iter()
            .filter(|b| twins.iter().any(|t| b.contains(&t.0)));
        let firm: Vec<(usize, usize)> = firm
            .flat_map(|b| b.windows(2).map(|w| (w[0], w[1])))
            .collect();
        join(&mut same, &firm, &after);
        let line = Line::new(x.len(), &joined(&same, &after));
        line.spread(&mut x);
        for (i, &k) in same.iter().enumerate() {
            x[i] = x[k];
        }
        for round in 0..ALIGNINGS {
            for v in n..x.len() {
                // A side with nothing beside it makes room for what is in the group. The left one only does if the right
                // one does too: a wide label reaches from the first node to the right.
                let (low, high) = line.room(v, &x, f64::MIN);
                let open = (v - n) % 2 == 1 || line.room(v + 1, &x, f64::MIN).1 == f64::MAX;
                x[v] = match (low > f64::MIN, high < f64::MAX) {
                    (true, true) => (low + high) / 2.0,
                    (false, true) if open => high - FREE,
                    (false, true) => high,
                    (true, false) => low + FREE,
                    (false, false) => x[v],
                };
            }
            for k in 0..blocks.len() {
                let block = &blocks[if round % 2 == 0 {
                    k
                } else {
                    blocks.len() - 1 - k
                }];
                let rooms = block.iter().map(|&i| line.room(same[i], &x, f64::MIN));
                let (low, high) = rooms.fold((f64::MIN, f64::MAX), |r, (low, high)| {
                    (r.0.max(low), r.1.min(high))
                });
                if low <= high {
                    let to = self.median(block, &[0, 1], &x).clamp(low, high);
                    block.iter().for_each(|&i| x[i] = to);
                }
            }
        }
        x
    }

    /// The items that should stand in one line: nodes that are each the middle one the other leads to, with the
    /// only edge that leads on between them, and the bends of every other edge. And the pairs of nodes with a way back
    /// between them, which should do so even if others have to make room.
    fn blocks(&self, paths: &[Vec<usize>], x: &[f64]) -> (Vec<Vec<usize>>, Vec<(usize, usize)>) {
        // By side, the nodes each node leads to, and where the edge goes.
        let mut far = [vec![Vec::new(); x.len()], vec![Vec::new(); x.len()]];
        for path in paths {
            if let [u, next, .., before, v] | [u, next @ before, v] = path[..] {
                far[0][v].push((x[before], u));
                far[1][u].push((x[next], v));
            }
        }
        let middle = |mut far: Vec<(f64, usize)>| {
            far.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut nodes: Vec<usize> = Vec::new();
            for (_, v) in far {
                if !nodes.contains(&v) {
                    nodes.push(v);
                }
            }
            (nodes.len() % 2 == 1).then(|| nodes[nodes.len() / 2])
        };
        let ends = |p: &[usize]| (p[0], p[p.len() - 1]);
        let (backs, on): (Vec<&[usize]>, Vec<&[usize]>) = paths
            .iter()
            .map(Vec::as_slice)
            .filter(|p| p.len() > 2)
            .partition(|p| self.items[p[1]].back);
        let count = |of: &[&[usize]], e| of.iter().filter(|p| ends(p) == e).count();
        let [up, down] = far.map(|f| f.into_iter().map(middle).collect::<Vec<_>>());
        let mut links: BTreeSet<(usize, usize)> = BTreeSet::new();
        for (u, v) in down.iter().enumerate() {
            links.extend(v.filter(|&v| up[v] == Some(u)).map(|v| (u, v)));
        }
        // Where there is no middle, a step with a way back.
        let mut twins = Vec::new();
        for (u, v) in on.iter().map(|p| ends(p)) {
            let taken = links.iter().any(|l| l.0 == u || l.1 == v);
            if !taken && count(&backs, (u, v)) > 0 {
                links.insert((u, v));
                twins.push((u, v));
            }
        }
        // Which block an item is in, from the top row down.
        let mut block: Vec<usize> = (0..x.len()).collect();
        let mut order: Vec<&Vec<usize>> = paths.iter().filter(|p| p.len() > 2).collect();
        order.sort_by_key(|p| self.items[p[0]].row);
        for path in order {
            let (u, v) = (path[0], path[path.len() - 1]);
            let inner = &path[1..path.len() - 1];
            let linked = links.contains(&(u, v));
            let ways = (count(&on, (u, v)), count(&backs, (u, v)));
            let alone = match self.items[inner[0]].back {
                true => ways == (0, 1),
                false => ways.0 == 1,
            };
            let own = if linked && alone { block[u] } else { inner[0] };
            inner.iter().for_each(|&i| block[i] = own);
            if linked {
                block[v] = block[u];
            }
        }
        let mut out = vec![Vec::new(); x.len()];
        for i in 0..self.items.len() {
            out[block[i]].push(i);
        }
        out.retain(|b| !b.is_empty());
        (out, twins)
    }

    /// The line of each row along the ranks, and half its height. `turning`: more space before a row.
    fn along(&self, rows: &[Vec<usize>], turning: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let height = |r: &Vec<usize>| r.iter().map(|&i| self.items[i].h).fold(0.0, f64::max);
        let half: Vec<f64> = rows.iter().map(|r| height(r) / 2.0).collect();
        let [before, after] = self.graph.frame_space(rows.len(), |i| self.items[i].row);
        let mut y = vec![0.0; rows.len()];
        for k in 1..rows.len() {
            let gap = after[k - 1] + self.graph.sp.rank_sep / 2.0 + before[k] + turning[k];
            y[k] = y[k - 1] + half[k - 1] + gap + half[k];
        }
        (y, half)
    }
}

/// Sorts the items that have a key among the places those items have.
fn sort_some<T>(items: &mut Vec<T>, key: impl Fn(&T) -> Option<f64>, turn: bool) {
    let mut slots: Vec<Option<T>> = Vec::new();
    let mut keyed: Vec<(f64, T)> = Vec::new();
    for it in items.drain(..) {
        match key(&it) {
            Some(k) => {
                keyed.push((k, it));
                slots.push(None);
            }
            None => slots.push(Some(it)),
        }
    }
    if turn {
        keyed.reverse();
    }
    keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut keyed = keyed.into_iter().map(|k| k.1);
    items.extend(slots.into_iter().filter_map(|s| s.or_else(|| keyed.next())));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stable::Spacing;

    const SPACING: Spacing = Spacing {
        node_sep: 40.0,
        edge_sep: 20.0,
        rank_sep: 50.0,
        group_pad: 10.0,
    };

    fn node(i: usize, group: Option<usize>) -> Node {
        Node {
            id: i.to_string(),
            w: 60.0 + (i % 4) as f64 * 30.0,
            h: 30.0 + (i % 3) as f64 * 15.0,
            group,
            corner: (3.0, 3.0),
        }
    }

    fn edge((from, to): (usize, usize)) -> Edge {
        Edge {
            from,
            to,
            label: (from % 3 == 0).then_some((30.0, 20.0)),
            marks: (0.0, 12.0),
            weight: 1.0,
            key: String::new(),
        }
    }

    fn lay(dir: Dir, nodes: &[Node], edges: &[(usize, usize)], groups: &[Group]) -> Placed {
        let edges: Vec<Edge> = edges.iter().copied().map(edge).collect();
        layout(Graph {
            dir,
            nodes,
            edges: &edges,
            groups,
            sp: SPACING,
        })
    }

    /// Whether the boxes (centers and sizes) are at least `gap` apart.
    fn apart(a: ((f64, f64), (f64, f64)), b: ((f64, f64), (f64, f64)), gap: f64) -> bool {
        (a.0.0 - b.0.0).abs() >= (a.1.0 + b.1.0) / 2.0 + gap - 1e-6
            || (a.0.1 - b.0.1).abs() >= (a.1.1 + b.1.1) / 2.0 + gap - 1e-6
    }

    #[test]
    fn a_late_source_stands_above_its_target() {
        let nodes: Vec<Node> = (0..5).map(|i| node(i, None)).collect();
        let l = lay(Dir::TB, &nodes, &[(0, 1), (1, 2), (2, 3), (4, 3)], &[]);
        assert_eq!(l.ranks, [0, 1, 2, 3, 2]);
    }

    #[test]
    fn a_cycle_is_ranked_from_its_first_node() {
        let nodes: Vec<Node> = (0..3).map(|i| node(i, None)).collect();
        let l = lay(Dir::TB, &nodes, &[(0, 1), (1, 2), (2, 0)], &[]);
        assert_eq!(l.ranks, [0, 1, 2]);
        // The edge back still runs from its own start.
        let ys: Vec<f64> = l.edges[2].0.iter().map(|p| p.1).collect();
        assert_eq!((ys[0], ys[ys.len() - 1]), (l.nodes[2].1, l.nodes[0].1));
    }

    #[test]
    fn a_flow_stands_in_one_line_and_the_way_back_goes_beside_it() {
        // The last two are in a group, with an edge back.
        let nodes: Vec<Node> = (0..5).map(|i| node(i, (i > 2).then_some(0))).collect();
        let group = Group {
            parent: None,
            label: (80.0, 18.0),
        };
        let edges = [(0, 1), (1, 2), (2, 3), (3, 4), (4, 3)];
        let l = lay(Dir::TB, &nodes, &edges, &[group]);
        let x = l.nodes[0].0;
        assert!(l.nodes.iter().all(|n| (n.0 - x).abs() < 1e-6));
        for e in &l.edges[..4] {
            assert!(e.0.iter().all(|p| (p.0 - e.0[0].0).abs() < 1e-6));
        }
        assert!(l.edges[4].0.iter().all(|p| p.0 > x));
    }

    #[test]
    fn edges_divide_the_straight_part_of_a_side_evenly() {
        let nodes: Vec<Node> = (0..5).map(|i| node(i, None)).collect();
        let l = lay(Dir::TB, &nodes, &[(0, 1), (0, 2), (0, 3), (3, 4)], &[]);
        let width = nodes[0].w - 2.0 * nodes[0].corner.0;
        let mut from: Vec<f64> = l.edges[..3].iter().map(|e| e.0[0].0).collect();
        from.sort_by(f64::total_cmp);
        for (k, x) in from.iter().enumerate() {
            let at = l.nodes[0].0 + width * (k as f64 - 1.0) / 3.0;
            assert!((x - at).abs() < 1e-6, "{k}: {x} {at}");
        }
        // A single edge enters in the middle.
        for (k, e) in l.edges.iter().enumerate() {
            assert!((e.0[e.0.len() - 1].0 - l.nodes[k + 1].0).abs() < 1e-6);
        }
    }

    #[test]
    fn a_straight_edge_has_the_middle_of_a_side() {
        let nodes: Vec<Node> = (0..3).map(|i| node(i, None)).collect();
        let l = lay(Dir::TB, &nodes, &[(0, 1), (1, 0), (1, 2)], &[]);
        let half = nodes[0].w.min(nodes[1].w) / 2.0 - nodes[0].corner.0;
        for (k, by) in [(0, 0.0), (1, half * 2.0 / 3.0), (2, 0.0)] {
            for p in &l.edges[k].0 {
                let x = p.0 - l.nodes[0].0;
                assert!((x - by).abs() < 1e-6, "{k}: {x} {by}");
            }
        }
    }

    #[test]
    fn lines_are_straight_beside_their_marks() {
        let nodes: Vec<Node> = (0..6).map(|i| node(i, None)).collect();
        let edges = [(0, 1), (0, 2), (0, 3), (1, 4), (3, 4), (4, 0), (2, 5)];
        for dir in [Dir::TB, Dir::LR] {
            for (k, (points, _)) in lay(dir, &nodes, &edges, &[]).edges.iter().enumerate() {
                let [.., a, _, end] = points[..] else {
                    panic!("{k}: {points:?}");
                };
                let (across, along) = ((a.0 - end.0).abs(), (a.1 - end.1).abs());
                let (across, along, half) = match dir {
                    Dir::TB => (across, along, nodes[edges[k].1].h / 2.0),
                    _ => (along, across, nodes[edges[k].1].w / 2.0),
                };
                assert!(across < 1e-6 && along >= half + 8.0, "{k}: {points:?}");
            }
        }
    }

    #[test]
    fn edges_that_lead_on_come_before_edges_that_lead_back() {
        let nodes: Vec<Node> = (0..4).map(|i| node(i, None)).collect();
        let edges = [(0, 1), (1, 0), (1, 2), (2, 1), (1, 3), (3, 0), (0, 3)];
        let l = lay(Dir::LR, &nodes, &edges, &[]);
        let low = |a: usize, b: usize| {
            let k = edges.iter().position(|e| *e == (a, b)).unwrap();
            l.edges[k].0.iter().map(|p| p.1).fold(f64::MIN, f64::max)
        };
        assert!(low(0, 1) < low(1, 0));
        assert!(low(1, 2) < low(2, 1));
        assert!(low(0, 3) < low(3, 0));
    }

    #[test]
    fn edges_that_need_not_cross_do_not() {
        let nodes: Vec<Node> = (0..6).map(|i| node(i, None)).collect();
        let l = lay(Dir::TB, &nodes, &[(0, 5), (1, 4), (2, 3)], &[]);
        let order = |a: usize, b: usize| l.nodes[a].0 < l.nodes[b].0;
        assert_eq!(order(0, 1), order(5, 4));
        assert_eq!(order(1, 2), order(4, 3));
    }

    #[test]
    fn nodes_stay_apart_and_out_of_other_groups_and_lines_out_of_nodes() {
        let mut s = 11u64;
        let mut r = move |k: usize| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 8) as usize % k
        };
        // 1 is in 0.
        let groups: Vec<Group> = [None, Some(0), None]
            .map(|parent| Group {
                parent,
                label: (80.0, 18.0),
            })
            .into();
        for round in 0..200 {
            let dir = [Dir::TB, Dir::BT, Dir::LR, Dir::RL][round % 4];
            let n = 8 + r(12);
            let nodes: Vec<Node> = (0..n)
                .map(|i| {
                    node(
                        i,
                        if i < 3 {
                            Some(i)
                        } else {
                            [None, Some(0), Some(1), Some(2)][r(4)]
                        },
                    )
                })
                .collect();
            let edges: Vec<(usize, usize)> = (0..n + r(n)).map(|_| (r(n), r(n))).collect();
            let l = lay(dir, &nodes, &edges, &groups);
            let node_box = |i: usize| (l.nodes[i], (nodes[i].w, nodes[i].h));
            let frame = |g: usize| {
                let (x, y, w, h) = l.groups[g];
                ((x + w / 2.0, y + h / 2.0), (w, h))
            };
            for (a, nd) in nodes.iter().enumerate() {
                for b in 0..a {
                    assert!(apart(node_box(a), node_box(b), 25.0), "{round}: {a} {b}");
                }
                for g in 0..groups.len() {
                    let inside = chain_of(&groups, nd.group).contains(&g);
                    assert_eq!(
                        !apart(node_box(a), frame(g), 0.0),
                        inside,
                        "{round}: {a} in {g}"
                    );
                }
            }
            assert!(apart(frame(0), frame(2), 0.0), "{round}");
            for (e, &(from, to)) in l.edges.iter().zip(&edges) {
                for w in e.0.windows(2) {
                    for t in 0..=20 {
                        let t = f64::from(t) / 20.0;
                        let at = (
                            w[0].0 + (w[1].0 - w[0].0) * t,
                            w[0].1 + (w[1].1 - w[0].1) * t,
                        );
                        for i in (0..n).filter(|&i| i != from && i != to) {
                            assert!(
                                apart((at, (0.0, 0.0)), node_box(i), 0.0),
                                "{round}: {from}->{to} on {i}"
                            );
                        }
                    }
                }
            }
        }
    }
}
