//! The ranks of the nodes when a graph is laid out again: as they were, but for what the edges need now.

use std::collections::BTreeMap;

use super::{PrevNode, Previous, parts, size_tb, to_tb};
use crate::drawing::Graph;

/// Where the nodes were, ranks top to bottom, with the parts that an edge joins now next to each other.
pub(super) struct Old {
    /// The center and the rank of each node that was there. One that was alone and has an edge now is new.
    pub(super) at: Vec<Option<(f64, f64)>>,
    pub(super) rank: Vec<Option<i64>>,
    /// The place in the rank, the last for a new node.
    pub(super) order: Vec<usize>,
    /// Whether the node is in a part that moved.
    pub(super) moved: Vec<bool>,
}

impl Old {
    pub(super) fn new(graph: Graph<'_>, prev: &Previous) -> Self {
        let has_edge = |i: usize| graph.edges.iter().any(|e| e.from == i || e.to == i);
        let was = graph.nodes.iter().enumerate().map(|(i, nd)| {
            let was = prev.nodes.get(&nd.id);
            was.filter(|p| !(p.alone && has_edge(i)))
        });
        let was: Vec<Option<&PrevNode>> = was.collect();
        let at = |p: &PrevNode| to_tb(graph.dir, p.center);
        let mut old = Old {
            at: was.iter().map(|p| p.map(at)).collect(),
            rank: was.iter().map(|p| p.map(|p| p.rank)).collect(),
            order: was
                .iter()
                .map(|p| p.map_or(usize::MAX, |p| p.order))
                .collect(),
            moved: Vec::new(),
        };
        old.moved = gather(graph, &was, &mut old.at, &mut old.rank);
        old
    }
}

/// The ranks now.
pub(super) struct Ranked {
    /// The rank of each node, from 0.
    pub(super) rank: Vec<i64>,
    /// Whether a node stayed on its previous rank, so that its line is known.
    pub(super) kept: Vec<bool>,
    /// Whether an edge leads back.
    pub(super) turned: Vec<bool>,
}

impl Ranked {
    pub(super) fn new(graph: Graph<'_>, old: &Old) -> Self {
        let n = graph.nodes.len();
        let (order, turned) = order_down(graph, old);
        // The edges as they lead down.
        let down = graph.edges.iter().zip(&turned);
        let down = down.filter(|(e, _)| e.from != e.to);
        let down: Vec<(usize, usize)> = down.map(|(e, &t)| e.down(t)).collect();
        let key = rank_keys(old, &order, &down);
        let mut levels = key.clone();
        levels.sort_by(f64::total_cmp);
        levels.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        let level = |k: &f64| levels.iter().position(|l| (l - k).abs() < 1e-9);
        let kept = |v: usize| old.rank[v].map(|r| r as f64) == Some(key[v]) && !old.moved[v];
        Ranked {
            rank: key.iter().map(|k| level(k).unwrap_or(0) as i64).collect(),
            kept: (0..n).map(kept).collect(),
            turned,
        }
    }
}

/// The nodes, each after those that lead to it, in the previous order of the ranks as far as that goes, and which edges
/// are turned for it because they close a cycle.
fn order_down(graph: Graph<'_>, old: &Old) -> (Vec<usize>, Vec<bool>) {
    let (n, edges) = (graph.nodes.len(), graph.edges);
    let key = |&v: &usize| (old.rank[v].unwrap_or(i64::MAX), old.order[v], v);
    let mut turned = vec![false; edges.len()];
    let mut done = vec![false; n];
    let mut order: Vec<usize> = Vec::with_capacity(n);
    while order.len() < n {
        let waits = |v: usize| {
            let mut edges = edges.iter().zip(&turned);
            edges.any(|(e, &t)| e.to == v && e.from != v && !done[e.from] && !t)
        };
        let left = || (0..n).filter(|&v| !done[v]);
        let next = left().filter(|&v| !waits(v)).min_by_key(key);
        // In a cycle, the first one left: the edges into it are turned.
        let v = next.or_else(|| left().min_by_key(key));
        let v = v.expect("a node that is left");
        for (e, turned) in edges.iter().zip(&mut turned) {
            *turned |= e.to == v && e.from != v && !done[e.from];
        }
        done[v] = true;
        order.push(v);
    }
    (order, turned)
}

/// The ranks as numbers that only need to be in order. A node that was there keeps its previous rank, pushed under its
/// sources when an edge needs it (only that node and those under it move down). A new node goes under its sources; when
/// it goes between a source and a node that was there one rank lower (an edge `a -> c` that becomes `a -> b -> c`), it
/// gets a rank of its own between them, so that every rank from that of `c` down moves down together and the nodes there
/// keep their relations.
fn rank_keys(old: &Old, order: &[usize], down: &[(usize, usize)]) -> Vec<f64> {
    let before = |v: usize| old.rank[v].map(|r| r as f64);
    let after = |v: usize| down.iter().filter(move |e| e.0 == v).map(|e| e.1);
    // For a new node: the nearest node that was there under it through new nodes, as (its rank, new nodes on the way).
    let mut under: Vec<Option<(f64, usize)>> = vec![None; order.len()];
    for &v in order.iter().rev().filter(|&&v| before(v).is_none()) {
        let below = after(v).filter_map(|w| match before(w) {
            Some(r) => Some((r, 1)),
            None => under[w].map(|(r, d)| (r, d + 1)),
        });
        under[v] = below.min_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    }
    let mut key: Vec<Option<f64>> = vec![None; order.len()];
    for &v in order {
        let sources = down.iter().filter(|e| e.1 == v);
        let above = sources.filter_map(|e| key[e.0]).max_by(f64::total_cmp);
        key[v] = match (before(v), above, under[v]) {
            (Some(r), Some(a), _) if a >= r => Some(a + 1.0),
            (Some(r), ..) => Some(r),
            (None, Some(a), Some((r, d))) if r > a && r - a < (d + 1) as f64 => {
                Some(a + (r - a) / (d + 1) as f64)
            }
            (None, Some(a), _) => Some(a + 1.0),
            (None, None, Some((r, d))) => Some(r - d as f64),
            (None, None, None) => None,
        };
    }
    for &v in order.iter().rev() {
        if key[v].is_none() {
            let below = after(v).filter_map(|w| key[w]).min_by(f64::total_cmp);
            key[v] = Some(below.map_or(0.0, |r| r - 1.0));
        }
    }
    key.into_iter().map(Option::unwrap_or_default).collect()
}

/// Moves the parts of the previous layout that an edge joins now: in each connected part, the part with the most nodes
/// that were there stays, and every other one moves as a whole next to the nodes it is joined to, keeping its own
/// relations. Its ranks move so that the joining edges point one rank down per step, and it moves across towards the
/// nodes it is joined to, but stays on its own side of the nodes that stay in the ranks they share. Returns which nodes
/// moved.
fn gather(
    graph: Graph<'_>,
    was: &[Option<&PrevNode>],
    old: &mut [Option<(f64, f64)>],
    old_rank: &mut [Option<i64>],
) -> Vec<bool> {
    let Graph {
        dir,
        nodes,
        edges,
        sp,
        ..
    } = graph;
    let n = nodes.len();
    let mut moved = vec![false; n];
    let comp = parts(n, edges.iter().map(|e| (e.from, e.to)));
    let mut comps: BTreeMap<usize, BTreeMap<usize, Vec<usize>>> = BTreeMap::new();
    for v in 0..n {
        if let Some(p) = was[v] {
            comps
                .entry(comp[v])
                .or_default()
                .entry(p.part)
                .or_default()
                .push(v);
        }
    }
    let width = |v: usize| size_tb(dir, (nodes[v].w, nodes[v].h)).0;
    for parts in comps.values() {
        if parts.len() < 2 {
            continue;
        }
        let main = parts
            .iter()
            .max_by(|a, b| a.1.len().cmp(&b.1.len()).then(b.0.cmp(a.0)))
            .map(|(k, _)| *k)
            .expect("a part");
        let mut fixed = vec![false; n];
        for &v in &parts[&main] {
            fixed[v] = true;
        }
        let mut rest: Vec<usize> = parts.keys().copied().filter(|&k| k != main).collect();
        loop {
            let mut progress = false;
            rest.retain(|q| {
                let qs = &parts[q];
                // The ways to the nodes that stay, through new nodes: (rank shift, distance across).
                let mut links: Vec<(i64, f64)> = Vec::new();
                for &v in qs {
                    let (Some(rv), Some(pv)) = (old_rank[v], old[v]) else {
                        continue;
                    };
                    let mut seen = vec![false; n];
                    seen[v] = true;
                    let mut queue = std::collections::VecDeque::from([(v, 0i64)]);
                    while let Some((w, d)) = queue.pop_front() {
                        for e in edges.iter().filter(|e| e.from != e.to) {
                            let (other, d) = if e.from == w {
                                (e.to, d + 1)
                            } else if e.to == w {
                                (e.from, d - 1)
                            } else {
                                continue;
                            };
                            if seen[other] {
                                continue;
                            }
                            seen[other] = true;
                            if fixed[other] {
                                if let (Some(ro), Some(po)) = (old_rank[other], old[other]) {
                                    links.push((ro - d - rv, po.0 - pv.0));
                                }
                            } else if was[other].is_none() {
                                queue.push_back((other, d));
                            }
                        }
                    }
                }
                if links.is_empty() {
                    return true;
                }
                let mut shifts: Vec<i64> = links.iter().map(|l| l.0).collect();
                shifts.sort();
                let ds = shifts[(shifts.len() - 1) / 2];
                let mut dx = links.iter().map(|l| l.1).sum::<f64>() / links.len() as f64;
                // As near to that as it goes without any of its nodes on a node that stays in the same rank.
                let mut banned: Vec<(f64, f64)> = Vec::new();
                for &v in qs {
                    let (Some(rv), Some(pv)) = (old_rank[v], old[v]) else {
                        continue;
                    };
                    for u in (0..n).filter(|&u| fixed[u] && old_rank[u] == Some(rv + ds)) {
                        let Some(pu) = old[u] else { continue };
                        let gap = (width(u) + width(v)) / 2.0 + sp.node_sep;
                        banned.push((pu.0 - gap - pv.0, pu.0 + gap - pv.0));
                    }
                }
                let free = |x: f64| banned.iter().all(|&(a, b)| x <= a + 1e-6 || x >= b - 1e-6);
                if !free(dx) {
                    dx = banned
                        .iter()
                        .flat_map(|&(a, b)| [a, b])
                        .filter(|&x| free(x))
                        .min_by(|a, b| (a - dx).abs().total_cmp(&(b - dx).abs()))
                        .unwrap_or(dx);
                }
                for &v in qs {
                    if let (Some(r), Some(p)) = (old_rank[v], old[v]) {
                        old_rank[v] = Some(r + ds);
                        old[v] = Some((p.0 + dx, p.1));
                        moved[v] = true;
                        fixed[v] = true;
                    }
                }
                progress = true;
                false
            });
            if !progress || rest.is_empty() {
                break;
            }
        }
    }
    moved
}
