//! The lines of the edges, from where a layout put their bends: they leave and enter the nodes along the ranks, cross
//! the ranks straight, and go sideways only between them, in one even bow.

use std::collections::BTreeMap;

use crate::stable::EdgePoints;

/// How far a line goes straight at a node, so that no part of a bow is beside an arrow.
pub(crate) const HEAD: f64 = 12.0;
/// How far a line goes straight before and after a bow, as a part of the space that is left between the ranks.
const STRAIGHT: f64 = 0.35;
/// The same for a line that goes sideways as evenly as it can, at an end with a mark and at another.
const EVEN: [f64; 2] = [0.15, 0.25];

/// A line that would lean less than this is made straight.
const LEAN: f64 = 6.0;
/// The space between edges at a node with one in the middle, about the width of an arrow.
const APART: f64 = 8.0;
/// How far beside a node an edge goes that takes a turn of its own.
const FAR: f64 = 40.0;
/// The space between the ranks for each turn.
pub(crate) const TURN: f64 = 12.0;

/// Something an edge passes: its ends, its bends and its label.
#[derive(Clone, Copy)]
pub(crate) struct Stop {
    pub(crate) item: usize,
    pub(crate) x: f64,
    pub(crate) y: f64,
    /// Half the width that edges use.
    pub(crate) half: f64,
    /// Half the height of its rank.
    pub(crate) rank: f64,
    pub(crate) label: bool,
    /// Where else in its rank the edge may cross without touching or passing its neighbours.
    pub(crate) room: (f64, f64),
    /// The length of the mark at an end, beside which the edge is straight.
    pub(crate) mark: f64,
}

/// How near an edge comes to a node beside it. The size of a label has some space in it.
pub(crate) const NEAR: f64 = 8.0;

/// The room of each item of a rank, given from left to right: the middle, half the width with the space beside it, and
/// whether something is drawn there (not only an edge passing).
pub(crate) fn rooms(rank: &[(f64, f64, bool)]) -> Vec<(f64, f64)> {
    let limit = |x: f64, other: Option<&(f64, f64, bool)>, side: f64| match other {
        None => side * f64::MAX,
        // Two edges side by side each have half of the space between them.
        Some(&(at, _, false)) => (x + at) / 2.0,
        Some(&(at, half, true)) => {
            let edge = at - side * half;
            if side > 0.0 { edge.max(x) } else { edge.min(x) }
        }
    };
    let of = |k: usize| {
        let left = k.checked_sub(1).and_then(|k| rank.get(k));
        let x = rank[k].0;
        (limit(x, left, -1.0), limit(x, rank.get(k + 1), 1.0))
    };
    (0..rank.len()).map(of).collect()
}

/// The line of each edge down its stops and the place of its label. An edge without stops gets none.
pub(crate) fn lines(ways: &[Vec<Stop>]) -> Vec<EdgePoints> {
    let turns = turns(ways, |s| (s.item, s.x));
    let ways = at_ports(ways);
    // All lines go sideways at the same places, so that they do not cross on the way. Calmer ones are not worth another
    // crossing.
    let of = |way: &[Stop], far, slant, turns| line(&calm(way, far), slant, far, turns);
    let first = |way: &Vec<Stop>| {
        let mut way = way.clone();
        way.iter_mut().for_each(|s| s.mark = HEAD);
        of(&way, false, false, [None; 2])
    };
    let mut out: Vec<EdgePoints> = ways.iter().map(first).collect();
    let mut bare: Vec<_> = out.iter().map(|l| bends(&l.0)).collect();
    for (e, way) in ways.iter().enumerate() {
        let cost = |line: &EdgePoints| {
            let line = bends(&line.0);
            let others = bare.iter().enumerate().filter(|o| o.0 != e);
            others.map(|o| crossings(&line, o.1)).sum::<usize>()
        };
        let most = cost(&out[e]);
        let kinds = [(true, true), (false, true), (true, false), (false, false)];
        let mut calmer = [turns[e], [None; 2]]
            .into_iter()
            .flat_map(|turns| kinds.map(|(far, slant)| of(way, far, slant, turns)));
        if let Some(line) = calmer.find(|l| clear(&l.0, way) && cost(l) <= most) {
            bare[e] = bends(&line.0);
            out[e] = line;
        }
    }
    out
}

/// The ways from port to port, with bends that are almost in line with one moved there.
fn at_ports(ways: &[Vec<Stop>]) -> Vec<Vec<Stop>> {
    let mut out = ways.to_vec();
    for (way, [a, b]) in out.iter_mut().zip(ports(ways)) {
        let even = a == b && fits(way, a);
        let [u, bends @ .., v] = &mut way[..] else {
            continue;
        };
        (u.x, v.x) = (a, b);
        if even {
            bends.iter_mut().for_each(|s| s.x = a);
            continue;
        }
        // A little, so that it does not lean.
        for (end, to) in [(0, a), (bends.len().max(1) - 1, b)] {
            let from = bends.get(end).map_or(to, |s| s.x);
            if (from - to).abs() < LEAN {
                let lane = bends.iter_mut().filter(|s| s.x == from);
                lane.for_each(|s| s.x = to.clamp(s.room.0, s.room.1));
            }
        }
    }
    out
}

/// The stops between the ends (none for an edge to itself, which has no way).
fn inner(way: &[Stop]) -> &[Stop] {
    way.get(1..way.len().max(1) - 1).unwrap_or_default()
}

fn straight(way: &[Stop]) -> bool {
    way.iter().all(|s| (s.x - way[0].x).abs() < 0.5)
}

/// Whether an edge can go straight down at `x`. A label only moves along with an edge that was straight.
fn fits(way: &[Stop], x: f64) -> bool {
    let moves = straight(way);
    inner(way).iter().all(|s| {
        let room = (s.room.0..=s.room.1).contains(&x);
        (s.x - x).abs() < LEAN || room && (moves || !s.label)
    })
}

/// A place in a row of turns, from the node, and how many there are.
type Turn = Option<(usize, usize)>;

/// Where edges that go far sideways to the same side leave or enter a node side by side, their order of turning: the
/// outermost turns next to the node, so that they do not run on top of each other. `at` gives an item and its place
/// across the ranks.
pub(crate) fn turns<T>(ways: &[Vec<T>], at: impl Fn(&T) -> (usize, f64)) -> Vec<[Turn; 2]> {
    let mut out = vec![[None; 2]; ways.len()];
    // By node, its side, and whether it goes left.
    let mut rows: BTreeMap<(usize, usize, bool), Vec<(f64, usize)>> = BTreeMap::new();
    for (e, way) in ways.iter().enumerate() {
        if let ([u, next, ..], [.., before, v]) = (&way[..], &way[..]) {
            for (side, node, to) in [(0, at(u), at(next).1), (1, at(v), at(before).1)] {
                let by = to - node.1;
                if by.abs() > FAR {
                    let row = rows.entry((node.0, side, by < 0.0)).or_default();
                    row.push((-by.abs(), e));
                }
            }
        }
    }
    for ((_, side, _), mut row) in rows.into_iter().filter(|r| r.1.len() > 1) {
        row.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (k, &(_, e)) in row.iter().enumerate() {
            out[e][side] = Some((k, row.len()));
        }
    }
    out
}

/// Whether a line keeps to its room in every rank.
fn clear(line: &[(f64, f64)], way: &[Stop]) -> bool {
    inner(way).iter().all(|s| {
        let (top, bottom) = (s.y - s.rank, s.y + s.rank);
        s.label
            || line.windows(2).all(|p| {
                let x = |y: f64| match p[1].1 - p[0].1 {
                    0.0 => p[0].0,
                    h => p[0].0 + (p[1].0 - p[0].0) * (y - p[0].1) / h,
                };
                let (from, to) = (p[0].1.max(top), p[1].1.min(bottom));
                from >= to
                    || [x(from), x(to)]
                        .iter()
                        .all(|x| s.room.0 <= *x && *x <= s.room.1)
            })
    })
}

/// The points of a line without those on the way straight down.
fn bends(line: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let ends = [0, line.len().max(1) - 1];
    let bend =
        |k: &usize| ends.contains(k) || line[*k].0 != line[k - 1].0 || line[*k].0 != line[k + 1].0;
    (0..line.len()).filter(bend).map(|k| line[k]).collect()
}

/// How often two lines cross. Both only lead down.
fn crossings(a: &[(f64, f64)], b: &[(f64, f64)]) -> usize {
    let side = |p: (f64, f64), q: (f64, f64), r: (f64, f64)| {
        (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0)
    };
    let (mut i, mut k, mut count) = (1, 1, 0);
    while i < a.len() && k < b.len() {
        let (p, q, r, s) = (a[i - 1], a[i], b[k - 1], b[k]);
        let apart = p.0.max(q.0) < r.0.min(s.0)
            || r.0.max(s.0) < p.0.min(q.0)
            || side(p, q, r) * side(p, q, s) >= 0.0
            || side(r, s, p) * side(r, s, q) >= 0.0;
        count += usize::from(!apart);
        if q.1 < s.1 {
            i += 1;
        } else {
            k += 1;
        }
    }
    count
}

/// The end of an edge: at which node, where the edge goes, and which one it is.
type End = (Stop, f64, usize);

/// Where across the ranks each edge leaves its upper node and enters its lower one. A straight edge has the middle of the
/// side, and the others are spread evenly to its left and to its right. Without one, or where they would come too close,
/// the whole side is divided evenly.
fn ports(ways: &[Vec<Stop>]) -> Vec<[f64; 2]> {
    let mut out = vec![[0.0; 2]; ways.len()];
    // By node and side.
    let mut ends: BTreeMap<(usize, usize), Vec<End>> = BTreeMap::new();
    for (e, way) in ways.iter().enumerate() {
        if let ([u, next, ..], [.., before, v]) = (&way[..], &way[..]) {
            for (side, node, to) in [(0, u, next), (1, v, before)] {
                let end = (*node, to.x, e);
                ends.entry((node.item, side)).or_default().push(end);
            }
        }
    }
    for edges in ends.values_mut() {
        edges.sort_by(|a, b| a.1.total_cmp(&b.1));
    }
    let middle = middles(ways, ends.values());
    // Where each edge is, from -1 to 1, and how many are there.
    let mut parts = vec![[(0.0, 0); 2]; ways.len()];
    for ((_, side), edges) in ends {
        let count = edges.len();
        let m = edges.iter().position(|end| middle[end.2]);
        for (k, (node, _, e)) in edges.into_iter().enumerate() {
            let part = match m {
                Some(m) => {
                    let beside = if k < m { m } else { count - m - 1 };
                    (k as f64 - m as f64) / (beside as f64 + 0.5)
                }
                None => (2 * k + 1) as f64 / count as f64 - 1.0,
            };
            out[e][side] = node.x + node.half * part;
            parts[e][side] = (part, count);
        }
    }
    // Between nodes in one line an edge that can goes straight: at the same part of both sides as on the narrower one,
    // and where it would lean a little as on the side with more edges, where there is less room.
    for ((at, [a, b]), way) in out.iter_mut().zip(parts).zip(ways) {
        let [u, .., v] = &way[..] else { continue };
        // The parts are equal but for rounding: ±2/3 may come from three edges or from two.
        let same = (a.0 - b.0).abs() < 1e-9;
        let lined = (u.x - v.x).abs() < 0.5;
        if lined && (same || (at[0] - at[1]).abs() < LEAN) {
            let second = if same { v.half < u.half } else { a.1 < b.1 };
            let to = at[usize::from(second)];
            if fits(way, to) {
                *at = [to; 2];
            }
        }
    }
    out
}

/// Which edges have the middle of a side at both ends: the straight ones, each alone on its sides, that leave enough
/// room for the others there.
fn middles<'a>(ways: &[Vec<Stop>], sides: impl Iterator<Item = &'a Vec<End>>) -> Vec<bool> {
    let mut middle: Vec<bool> = ways.iter().map(|w| straight(w)).collect();
    for edges in sides {
        let straight = |end: &End| straight(&ways[end.2]);
        let Some(m) = edges.iter().position(straight) else {
            continue;
        };
        let most = m.max(edges.len() - m - 1);
        let alone = !edges[m + 1..].iter().any(straight);
        if !alone || most > 0 && edges[m].0.half / (most as f64 + 0.5) < APART {
            let all = edges.iter().filter(|end| straight(end));
            all.for_each(|end| middle[end.2] = false);
        }
    }
    middle
}

/// The room for the marks at the ends of a space of `gap` between two stops.
fn heads(gap: f64, marks: [f64; 2]) -> [f64; 2] {
    let both = marks.iter().all(|m| *m > 0.0);
    marks.map(|m| m.min(gap * if both { 0.4 } else { 0.6 }))
}

/// Between which parts of the space between two stops a line goes sideways.
fn even(marks: [f64; 2]) -> (f64, f64) {
    let [a, b] = marks.map(|m| EVEN[usize::from(m == 0.0)]);
    (a, 1.0 - b)
}

/// The line down its stops. `slant`: at its label it may leave the way along the ranks. `far`: it goes sideways evenly.
fn line(way: &[Stop], slant: bool, far: bool, turns: [Turn; 2]) -> EdgePoints {
    let mut points: Vec<(f64, f64)> = Vec::new();
    let mut slanted = false;
    for (k, s) in way.iter().enumerate() {
        // The line goes through a label at a slant only if it comes from one side and leaves on the other.
        let by = |to: usize| way[to].x - s.x;
        let passes = s.label && by(k - 1) * by(k + 1) < 0.0;
        let slants = slant && passes && by(k - 1).abs().min(by(k + 1).abs()) > 4.0;
        let run = match (s.label && slant, slants) {
            (true, true) => 0.0,
            (true, false) => s.rank / 4.0,
            _ => s.rank,
        };
        if let Some(&(x0, y0)) = points.last() {
            // The bow is between the arrows.
            let marks = [way[k - 1].mark, s.mark];
            let heads = heads(s.y - run - y0, marks);
            let (from, end) = (y0 + heads[0], s.y - run - heads[1]);
            let gap = end - from;
            // Where it starts and ends to go sideways.
            let turn = |(k, n): (usize, usize)| {
                let part = 1.0 / (n + 1) as f64;
                ((k as f64 + 0.5) * part, (k as f64 + 1.5) * part)
            };
            let (a, b) = match turns {
                [Some(t), _] if k == 1 => turn(t),
                [_, Some(t)] if k + 1 == way.len() => {
                    let (a, b) = turn(t);
                    (1.0 - b, 1.0 - a)
                }
                _ if far => even(marks),
                _ => (STRAIGHT, 1.0 - STRAIGHT),
            };
            if !slanted {
                points.extend((heads[0] > 0.0).then_some((x0, from)));
                points.push((x0, from + gap * a));
            }
            if !slants {
                points.push((s.x, from + gap * b));
                points.extend((heads[1] > 0.0).then_some((s.x, end)));
                points.push((s.x, s.y - run));
            }
        }
        if k == 0 || k + 1 == way.len() || s.label {
            points.push((s.x, s.y));
        }
        if k + 1 < way.len() && !slants {
            points.push((s.x, s.y + run));
        }
        slanted = slants;
    }
    let label = way.iter().find(|s| s.label).map(|s| (s.x, s.y));
    (points, label)
}

/// The stops an edge needs: it goes on to the next rank with a height, or, `far`, as far as one bow goes without touching
/// anything.
fn calm(way: &[Stop], far: bool) -> Vec<Stop> {
    let last = way.len().max(1) - 1;
    let mut out: Vec<Stop> = way.first().copied().into_iter().collect();
    let mut k = 0;
    while k < last {
        let solid = |to: &usize| *to == last || way[*to].label || way[*to].rank > 0.0;
        let clear = |to: &usize| {
            let (from, end) = (way[k], way[*to]);
            let (top, bottom) = (from.y + from.rank, end.y - end.rank);
            let marks = [from.mark, end.mark];
            let heads = heads(bottom - top, marks);
            let (top, bottom) = (top + heads[0], bottom - heads[1]);
            let (a, b) = even(marks);
            let x = |y: f64| {
                let part = ((y - top) / (bottom - top) - a) / (b - a);
                from.x + (end.x - from.x) * part.clamp(0.0, 1.0)
            };
            way[k + 1..*to].iter().all(|t| {
                let ends = [x(t.y - t.rank), x(t.y + t.rank)];
                !t.label && ends.iter().all(|x| (t.room.0..=t.room.1).contains(x))
            })
        };
        let next = (k + 1..=last).find(solid).unwrap_or(last);
        let bow = (next..=last).rev().find(|to| far && solid(to) && clear(to));
        k = bow.unwrap_or(next);
        out.push(way[k]);
    }
    out
}
