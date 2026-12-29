//! Drawing a laid-out chart as text: boxes and lines of box-drawing characters (or plain ASCII) on a grid of
//! characters, from the ranks and orders of the layout.

use std::collections::BTreeMap;

use yomi_std::text::{cluster_width, display_width};

use crate::model::{Dir, End, Layout, Line, NodeBox, Pt, Shape};

/// How [`ascii`] draws.
#[derive(Debug, Clone, Copy, Default)]
pub struct AsciiStyle {
    /// Only ASCII (`+ - | v >`) in place of box-drawing characters and arrows.
    pub plain: bool,
}

impl AsciiStyle {
    /// Only ASCII characters.
    pub fn plain() -> Self {
        AsciiStyle { plain: true }
    }
}

/// The directions a line goes out of a cell.
const UP: u8 = 1;
const DOWN: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;

/// A cell of the grid: a character written over everything, or the lines through it (and their kind).
#[derive(Debug, Clone, Copy, Default)]
struct Cell {
    ch: Option<char>,
    lines: u8,
    line: Option<Line>,
    /// The second column of a wide character.
    cont: bool,
}

/// A grid of characters, in rows and columns.
struct Grid {
    cells: Vec<Vec<Cell>>,
    w: usize,
}

impl Grid {
    fn new(w: usize, h: usize) -> Self {
        Grid {
            cells: vec![vec![Cell::default(); w]; h],
            w,
        }
    }

    fn busy(&self, x: usize, y: usize) -> bool {
        self.cells
            .get(y)
            .and_then(|r| r.get(x))
            .is_some_and(|c| c.ch.is_some() || c.cont)
    }

    /// Whether nothing (no letter and no line) is at (`x`, `y`).
    fn free(&self, x: usize, y: usize) -> bool {
        !self.busy(x, y)
            && self
                .cells
                .get(y)
                .and_then(|r| r.get(x))
                .is_some_and(|c| c.lines == 0)
    }

    fn put(&mut self, x: usize, y: usize, ch: char) {
        if let Some(c) = self.cells.get_mut(y).and_then(|r| r.get_mut(x)) {
            c.ch = Some(ch);
        }
    }

    /// Writes `s` from column `x` (a wide letter takes two columns).
    fn text(&mut self, x: usize, y: usize, s: &str) {
        let mut x = x;
        for g in yomi_core::text::graphemes(s) {
            let w = cluster_width(g).max(1);
            if x + w > self.w {
                break;
            }
            if let Some(c) = g.chars().next() {
                self.put(x, y, c);
            }
            if w == 2
                && let Some(c) = self.cells.get_mut(y).and_then(|r| r.get_mut(x + 1))
            {
                c.cont = true;
            }
            x += w;
        }
    }

    /// Writes `s` from column `x` only where nothing is written yet.
    /// Writes `s` from column `x` if nothing is there, lines included, and nothing touches it on the row.
    fn text_if_clear(&mut self, x: usize, y: usize, s: &str) -> bool {
        let w = display_width(s);
        let clear = |i: usize| {
            self.cells
                .get(y)
                .and_then(|r| r.get(i))
                .is_none_or(|c| c.ch.is_none() && !c.cont && c.lines == 0)
        };
        if x + w > self.w || y >= self.cells.len() || !(x.saturating_sub(1)..x + w + 1).all(clear) {
            return false;
        }
        self.text(x, y, s);
        true
    }

    fn mark(&mut self, x: usize, y: usize, dirs: u8, line: Line) {
        if let Some(c) = self.cells.get_mut(y).and_then(|r| r.get_mut(x)) {
            c.lines |= dirs;
            if c.line.is_none() || line == Line::Thick {
                c.line = Some(line);
            }
        }
    }

    /// A line from (x0, y0) to (x1, y1), across or down.
    fn line(&mut self, (x0, y0): (usize, usize), (x1, y1): (usize, usize), line: Line) {
        if y0 == y1 {
            let (a, b) = (x0.min(x1), x0.max(x1));
            for x in a..=b {
                let mut d = 0;
                if x > a {
                    d |= LEFT;
                }
                if x < b {
                    d |= RIGHT;
                }
                self.mark(x, y0, d, line);
            }
        } else {
            let (a, b) = (y0.min(y1), y0.max(y1));
            for y in a..=b {
                let mut d = 0;
                if y > a {
                    d |= UP;
                }
                if y < b {
                    d |= DOWN;
                }
                self.mark(x0, y, d, line);
            }
        }
    }

    fn render(&self, st: &AsciiStyle) -> String {
        let mut out = String::new();
        for row in &self.cells {
            let mut s = String::new();
            for c in row {
                if c.cont {
                    continue;
                }
                s.push(match c.ch {
                    Some(ch) => ch,
                    None if c.lines == 0 => ' ',
                    None => line_char(c.lines, c.line.unwrap_or(Line::Solid), st.plain),
                });
            }
            out.push_str(s.trim_end());
            out.push('\n');
        }
        while out.ends_with("\n\n") {
            out.pop();
        }
        out
    }
}

/// The character for lines going out of a cell in `dirs`.
fn line_char(dirs: u8, line: Line, plain: bool) -> char {
    let v = dirs & (UP | DOWN) != 0;
    let h = dirs & (LEFT | RIGHT) != 0;
    if plain {
        return match (v, h, line) {
            (true, true, _) => '+',
            (true, false, Line::Dashed) => ':',
            (true, false, Line::Thick) => 'H',
            (true, false, _) => '|',
            (false, _, Line::Dashed) => '.',
            (false, _, Line::Thick) => '=',
            (false, _, _) => '-',
        };
    }
    let heavy = line == Line::Thick;
    match dirs {
        d if d == UP | DOWN || d == UP || d == DOWN => match line {
            Line::Dashed => '┆',
            Line::Thick => '┃',
            Line::Solid => '│',
        },
        d if d == LEFT | RIGHT || d == LEFT || d == RIGHT => match line {
            Line::Dashed => '┄',
            Line::Thick => '━',
            Line::Solid => '─',
        },
        d if d == DOWN | RIGHT => {
            if heavy {
                '┏'
            } else {
                '┌'
            }
        }
        d if d == DOWN | LEFT => {
            if heavy {
                '┓'
            } else {
                '┐'
            }
        }
        d if d == UP | RIGHT => {
            if heavy {
                '┗'
            } else {
                '└'
            }
        }
        d if d == UP | LEFT => {
            if heavy {
                '┛'
            } else {
                '┘'
            }
        }
        d if d == UP | DOWN | RIGHT => {
            if heavy {
                '┣'
            } else {
                '├'
            }
        }
        d if d == UP | DOWN | LEFT => {
            if heavy {
                '┫'
            } else {
                '┤'
            }
        }
        d if d == LEFT | RIGHT | DOWN => {
            if heavy {
                '┳'
            } else {
                '┬'
            }
        }
        d if d == LEFT | RIGHT | UP => {
            if heavy {
                '┻'
            } else {
                '┴'
            }
        }
        _ => {
            if heavy {
                '╋'
            } else {
                '┼'
            }
        }
    }
}

/// The lines of a node's text in the box (a record's title and sections, separated by `None`).
fn node_lines(n: &NodeBox) -> Vec<Option<String>> {
    let mut out: Vec<Option<String>> = crate::label_lines(&n.label).into_iter().map(Some).collect();
    if n.shape == Shape::Record {
        for sec in &n.sections {
            out.push(None);
            for l in sec {
                out.extend(crate::label_lines(l).into_iter().map(Some));
            }
        }
    }
    out
}

/// The size of a node's box in the grid (columns, rows).
fn box_size(n: &NodeBox) -> (usize, usize) {
    if matches!(n.shape, Shape::Initial | Shape::Final) {
        return (1, 1);
    }
    if n.shape == Shape::Fork {
        return if n.w >= n.h { (7, 1) } else { (1, 3) };
    }
    let lines = node_lines(n);
    let w = lines
        .iter()
        .flatten()
        .map(|l| display_width(l))
        .max()
        .unwrap_or(0);
    (w + 4, lines.len() + 2)
}

/// Something placed on a rank: a node, or an edge going past the rank (an edge's index and its bend there).
#[derive(Debug, Clone, Copy)]
enum Slot {
    Node(usize),
    Pass(usize),
}

/// Draws a laid-out chart as text. The nodes keep their ranks and their order in the ranks; edges go down the gaps
/// between ranks with a lane each, so their lines cross but do not run together. Groups are drawn as dotted frames.
pub fn ascii(l: &Layout, st: &AsciiStyle) -> String {
    if let Some(q) = &l.seq {
        return seq_ascii(l, q, st);
    }
    let across = matches!(l.dir, Dir::LR | Dir::RL);
    let reversed = matches!(l.dir, Dir::BT | Dir::RL);
    let nodes: Vec<&NodeBox> = l.nodes.iter().filter(|n| !n.group_frame).collect();
    let index: BTreeMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.as_str(), i))
        .collect();
    // Group frames stand for nodes of the layout: edges to them go to the frame's place.
    let frames: BTreeMap<&str, &NodeBox> = l
        .nodes
        .iter()
        .filter(|n| n.group_frame)
        .map(|n| (n.id.as_str(), n))
        .collect();
    let rank_of = |n: &NodeBox| n.rank;
    // The groups each node is in (by place), and how many groups each group holds inside it.
    let inside = |n: &NodeBox, g: &crate::model::GroupBox| {
        n.center.x > g.at.x
            && n.center.x < g.at.x + g.w
            && n.center.y > g.at.y
            && n.center.y < g.at.y + g.h
    };
    let groups_of: Vec<Vec<usize>> = nodes
        .iter()
        .map(|n| {
            l.groups
                .iter()
                .enumerate()
                .filter(|(_, g)| inside(n, g))
                .map(|(k, _)| k)
                .collect()
        })
        .collect();
    // How deep the groups inside a group go (0: none).
    let mut below = vec![0usize; l.groups.len()];
    for (k, _) in l.groups.iter().enumerate() {
        let mut d = 0;
        let mut at = l.groups[k].parent.clone();
        while let Some(p) = at {
            let Some(pk) = l.groups.iter().position(|g| g.id == p) else {
                break;
            };
            d += 1;
            below[pk] = below[pk].max(d);
            at = l.groups[pk].parent.clone();
        }
    }
    // The groups one node is in and the other is not: each needs room for its frame between them.
    let apart = |a: usize, b: usize| {
        groups_of[a]
            .iter()
            .filter(|g| !groups_of[b].contains(g))
            .count()
            + groups_of[b]
                .iter()
                .filter(|g| !groups_of[a].contains(g))
                .count()
    };
    let mut ranks: Vec<i64> = nodes.iter().map(|n| rank_of(n)).collect();
    ranks.sort_unstable();
    ranks.dedup();
    let rank_index: BTreeMap<i64, usize> = ranks.iter().enumerate().map(|(i, r)| (*r, i)).collect();
    // The main axis (along the ranks) and the cross axis of a point of the layout.
    let axes = |x: f64, y: f64| if across { (x, y) } else { (y, x) };
    // The rank a point of the layout is on: the rank whose nodes' centers are nearest on the main axis.
    let rank_lines: Vec<f64> = ranks
        .iter()
        .map(|r| {
            let on: Vec<f64> = nodes
                .iter()
                .filter(|n| n.rank == *r)
                .map(|n| axes(n.center.x, n.center.y).0)
                .collect();
            on.iter().sum::<f64>() / on.len().max(1) as f64
        })
        .collect();
    let nearest_rank = |m: f64| {
        rank_lines
            .iter()
            .enumerate()
            .min_by(|a, b| (a.1 - m).abs().total_cmp(&(b.1 - m).abs()))
            .map_or(0, |(i, _)| i)
    };
    // The ends of each edge (a node index), and the ranks it passes.
    struct Route {
        from: usize,
        to: usize,
        passes: Vec<(usize, f64)>,
    }
    let end_of = |id: &str, at: Option<&Pt>| -> Option<usize> {
        if let Some(&i) = index.get(id) {
            return Some(i);
        }
        // An edge to a group: the group's node nearest to where the edge ends.
        let (x0, y0, x1, y1) = if let Some(f) = frames.get(id) {
            (
                f.center.x - f.w / 2.0,
                f.center.y - f.h / 2.0,
                f.center.x + f.w / 2.0,
                f.center.y + f.h / 2.0,
            )
        } else {
            let g = l.groups.iter().find(|g| g.id == id)?;
            (g.at.x, g.at.y, g.at.x + g.w, g.at.y + g.h)
        };
        let d = |n: &NodeBox| at.map_or(0.0, |p| (n.center.x - p.x).hypot(n.center.y - p.y));
        nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| {
                n.center.x > x0 && n.center.x < x1 && n.center.y > y0 && n.center.y < y1
            })
            .min_by(|a, b| d(a.1).total_cmp(&d(b.1)))
            .map(|(i, _)| i)
    };
    let mut routes: Vec<Option<Route>> = Vec::new();
    for e in &l.edges {
        let (Some(a), Some(b)) = (
            end_of(&e.from, e.points.first()),
            end_of(&e.to, e.points.last()),
        ) else {
            routes.push(None);
            continue;
        };
        let (ra, rb) = (rank_index[&nodes[a].rank], rank_index[&nodes[b].rank]);
        let mut passes = Vec::new();
        let (lo, hi) = (ra.min(rb), ra.max(rb));
        for r in lo + 1..hi {
            // Where the edge crosses rank r on the cross axis: the bend nearest to the rank, else the middle.
            let near = e
                .points
                .iter()
                .filter(|p| nearest_rank(axes(p.x, p.y).0) == r)
                .map(|p| axes(p.x, p.y).1)
                .next();
            let c = near.unwrap_or_else(|| {
                let (pa, pb) = (
                    axes(nodes[a].center.x, nodes[a].center.y).1,
                    axes(nodes[b].center.x, nodes[b].center.y).1,
                );
                pa + (pb - pa) * (r - lo) as f64 / (hi - lo) as f64
            });
            passes.push((r, c));
        }
        routes.push(Some(Route {
            from: a,
            to: b,
            passes,
        }));
    }
    // The slots of each rank, in order across.
    let mut slots: Vec<Vec<(f64, Slot)>> = vec![Vec::new(); ranks.len()];
    for (i, n) in nodes.iter().enumerate() {
        slots[rank_index[&n.rank]].push((axes(n.center.x, n.center.y).1, Slot::Node(i)));
    }
    for (k, r) in routes.iter().enumerate() {
        if let Some(r) = r {
            for &(rank, c) in &r.passes {
                slots[rank].push((c, Slot::Pass(k)));
            }
        }
    }
    for s in &mut slots {
        s.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    // Sizes on the cross axis and the main axis of a slot.
    let size = |s: &Slot| -> (usize, usize) {
        match s {
            Slot::Node(i) => {
                let (w, h) = box_size(nodes[*i]);
                if across { (h, w) } else { (w, h) }
            }
            Slot::Pass(_) => (1, 1),
        }
    };
    let gap = 3;
    // Cross positions follow the layout: a node's left side at its place scaled down to columns (scaled so that boxes
    // apart in the layout stay apart), pushed right when it would touch the slot before it.
    let px = |i: usize| {
        let n = nodes[i];
        if across { n.h } else { n.w }
    };
    let unit = (0..nodes.len())
        .map(|i| px(i) / size(&Slot::Node(i)).0.max(1) as f64)
        .filter(|u| *u > 0.0)
        .fold(f64::INFINITY, f64::min);
    let unit = if unit.is_finite() { unit } else { 8.0 };
    let left_of = |c: f64, sl: &Slot| match sl {
        Slot::Node(i) => c - px(*i) / 2.0,
        Slot::Pass(_) => c,
    };
    let origin = slots
        .iter()
        .flatten()
        .map(|(c, sl)| left_of(*c, sl))
        .fold(f64::INFINITY, f64::min);
    let mut cross: Vec<Vec<usize>> = Vec::new();
    let mut extents = Vec::new();
    for s in &slots {
        let mut at = Vec::new();
        let mut x = 0;
        let mut last: Option<usize> = None;
        for (c, sl) in s {
            let want = ((left_of(*c, sl) - origin) / unit).round().max(0.0) as usize;
            let mut here = want.max(x);
            if let (Slot::Node(i), Some(j)) = (sl, last) {
                here = here.max(x + 2 * apart(*i, j));
            }
            if let Slot::Node(i) = sl {
                last = Some(*i);
            }
            at.push(here);
            x = here + size(sl).0 + gap;
        }
        extents.push(x.saturating_sub(gap));
        cross.push(at);
    }
    let widest = extents.iter().copied().max().unwrap_or(0);
    // The lanes between ranks: one for each edge that turns there.
    let mut lanes = vec![0usize; ranks.len().saturating_sub(1)];
    let mut lane_of: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (k, r) in routes.iter().enumerate() {
        let Some(r) = r else { continue };
        let (ra, rb) = (
            rank_index[&nodes[r.from].rank],
            rank_index[&nodes[r.to].rank],
        );
        for (g, n) in lanes
            .iter_mut()
            .enumerate()
            .take(ra.max(rb))
            .skip(ra.min(rb))
        {
            lane_of.insert((k, g), *n);
            *n += 1;
        }
        // Both ends on one rank: a lane in the gap after the rank (before it, on the last rank).
        if ra == rb && !lanes.is_empty() {
            let g = ra.min(lanes.len() - 1);
            lane_of.insert((k, g), lanes[g]);
            lanes[g] += 1;
        }
    }
    // Main positions of the ranks.
    let depth: Vec<usize> = slots
        .iter()
        .map(|s| s.iter().map(|(_, sl)| size(sl).1).max().unwrap_or(1))
        .collect();
    let mut main = Vec::new();
    // Room around the drawing for the frames of groups.
    let room = if l.groups.is_empty() {
        0
    } else {
        below.iter().copied().max().unwrap_or(0) + 1
    };
    let mut m = 1 + room;
    // After each rank: the line out of the boxes, a line for each frame that ends there, the lanes, a line for each
    // frame that begins before the next rank, and the line of the heads. So no frame runs along a lane or a head.
    let mut ends = vec![0usize; depth.len()];
    for (r, d) in depth.iter().enumerate() {
        main.push(m);
        m += d;
        if r + 1 < depth.len() {
            // Frames that end after this rank or begin before the next one.
            let of = |rr: usize| -> Vec<usize> {
                let mut v: Vec<usize> = (0..nodes.len())
                    .filter(|&i| rank_index[&nodes[i].rank] == rr)
                    .flat_map(|i| groups_of[i].clone())
                    .collect();
                v.sort_unstable();
                v.dedup();
                v
            };
            let (here, next) = (of(r), of(r + 1));
            ends[r] = here.iter().filter(|g| !next.contains(g)).count();
            let begins = next.iter().filter(|g| !here.contains(g)).count();
            m += lanes[r].max(1) + 2 + ends[r] + begins;
        }
    }
    let total_main = m + 1 + room;
    let total_cross = widest + 2 + 4 * room;
    let (gw, gh) = if across {
        (total_main, total_cross)
    } else {
        (total_cross, total_main)
    };
    // Labels of edges may stick out to the side.
    let mut grid = Grid::new(gw + 24, gh + 2);
    let place = |main: usize, cross: usize| {
        if across {
            (main, cross + 1 + 2 * room)
        } else {
            (cross + 1 + 2 * room, main)
        }
    };
    // The box of each node: its top left corner and size in the grid.
    let mut boxes: Vec<(usize, usize, usize, usize)> = vec![(0, 0, 0, 0); nodes.len()];
    let mut pass_at: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
    for (r, s) in slots.iter().enumerate() {
        for (k, (_, sl)) in s.iter().enumerate() {
            let (cs, ms) = size(sl);
            let mm = main[r] + (depth[r] - ms) / 2;
            match sl {
                Slot::Node(i) => {
                    let (x, y) = place(mm, cross[r][k]);
                    let (w, h) = if across { (ms, cs) } else { (cs, ms) };
                    boxes[*i] = (x, y, w, h);
                }
                Slot::Pass(e) => {
                    pass_at.insert((*e, r), place(main[r], cross[r][k]));
                }
            }
        }
    }
    // Edges: out of the side of the box facing the next rank, along the lanes, into the box.
    let mut labels: Vec<(usize, usize, String)> = Vec::new();
    for (k, (e, r)) in l.edges.iter().zip(&routes).enumerate() {
        let Some(r) = r else { continue };
        let (a, b) = (boxes[r.from], boxes[r.to]);
        let (ra, rb) = (
            rank_index[&nodes[r.from].rank],
            rank_index[&nodes[r.to].rank],
        );
        let down = rb >= ra;
        let mid = |bx: (usize, usize, usize, usize)| {
            if across {
                bx.1 + bx.3 / 2
            } else {
                bx.0 + bx.2 / 2
            }
        };
        // The point on the box's side facing forward (or back), in main and cross.
        let exit = |bx: (usize, usize, usize, usize), fwd: bool| -> (usize, usize) {
            if across {
                (
                    if fwd {
                        bx.0 + bx.2
                    } else {
                        bx.0.saturating_sub(1)
                    },
                    mid(bx),
                )
            } else {
                (
                    mid(bx),
                    if fwd {
                        bx.1 + bx.3
                    } else {
                        bx.1.saturating_sub(1)
                    },
                )
            }
        };
        let (mut cur_main, mut cur_cross) = {
            let p = exit(a, down);
            if across { (p.0, p.1) } else { (p.1, p.0) }
        };
        let to_point = |mn: usize, cr: usize| if across { (mn, cr) } else { (cr, mn) };
        let target = {
            let p = exit(b, !down);
            if across { (p.0, p.1) } else { (p.1, p.0) }
        };
        let seq: Vec<usize> = if down {
            (ra..rb).collect()
        } else {
            (rb..ra).rev().collect()
        };
        let mut first_lane = true;
        for (step, g) in seq.iter().enumerate() {
            let lane = lane_of.get(&(k, *g)).copied().unwrap_or(0);
            // The lane's main position in the gap after rank g.
            let lane_main = main[*g] + depth[*g] + 1 + ends[*g] + lane;
            // The cross position to go to: the next pass, or the target.
            let next_cross = if step + 1 < seq.len() {
                let pr = if down { g + 1 } else { *g };
                pass_at
                    .get(&(k, pr))
                    .map(|p| if across { p.1 } else { p.0 })
                    .unwrap_or(target.1)
            } else {
                target.1
            };
            grid.line(
                to_point(cur_main, cur_cross),
                to_point(lane_main, cur_cross),
                e.line,
            );
            grid.line(
                to_point(lane_main, cur_cross),
                to_point(lane_main, next_cross),
                e.line,
            );
            if first_lane && !e.label.is_empty() {
                let text = crate::label_lines(&e.label).join(" ");
                let (lx, ly) = to_point(lane_main, cur_cross.max(next_cross) + 2);
                labels.push((lx, ly, text));
                first_lane = false;
            }
            // Through the next rank (a pass), or on to the target.
            if step + 1 < seq.len() {
                let pr = if down { g + 1 } else { *g };
                let through = if down {
                    main[pr] + depth[pr] + 1
                } else {
                    main[pr].saturating_sub(1)
                };
                grid.line(
                    to_point(lane_main, next_cross),
                    to_point(through.min(total_main - 1), next_cross),
                    e.line,
                );
                cur_main = through;
                cur_cross = next_cross;
            } else {
                grid.line(
                    to_point(lane_main, next_cross),
                    to_point(target.0, next_cross),
                    e.line,
                );
                cur_main = target.0;
                cur_cross = next_cross;
            }
        }
        if seq.is_empty() {
            // Both ends on one rank: out of one box into its lane, across, and back into the other box.
            let Some(&lane) = lane_of.get(&(k, ra.min(lanes.len().saturating_sub(1)))) else {
                continue;
            };
            let g = ra.min(lanes.len() - 1);
            let after = g == ra;
            let lane_main = main[g] + depth[g] + 1 + ends[g] + lane;
            let side = |bx| {
                let p = exit(bx, after);
                if across { (p.0, p.1) } else { (p.1, p.0) }
            };
            let (sa, sb) = (side(a), side(b));
            grid.line(to_point(sa.0, sa.1), to_point(lane_main, sa.1), e.line);
            grid.line(to_point(lane_main, sa.1), to_point(lane_main, sb.1), e.line);
            grid.line(to_point(lane_main, sb.1), to_point(sb.0, sb.1), e.line);
            let (tx, ty) = to_point(sb.0, sb.1);
            if let Some(c) = head_char(e.to_mark, l.dir, !after, st.plain) {
                grid.put(tx, ty, c);
            }
            if !e.label.is_empty() {
                let text = crate::label_lines(&e.label).join(" ");
                let (lx, ly) = to_point(lane_main, sa.1.max(sb.1) + 2);
                labels.push((lx, ly, text));
            }
            continue;
        }
        // The heads: at `to` and at `from`.
        let (tx, ty) = to_point(cur_main, cur_cross);
        let head_to = head_char(e.to_mark, l.dir, down, st.plain);
        if let Some(c) = head_to {
            grid.put(tx, ty, c);
        }
        let start = exit(a, down);
        if let Some(c) = head_char(e.from_mark, l.dir, !down, st.plain) {
            grid.put(start.0, start.1, c);
        }
    }
    // Groups: dotted frames around their nodes, wider for each group inside them.
    for (k, gb) in l.groups.iter().enumerate() {
        let members: Vec<usize> = (0..nodes.len())
            .filter(|&i| groups_of[i].contains(&k))
            .collect();
        if members.is_empty() {
            continue;
        }
        // Along the ranks a frame keeps off the line out of the boxes and the line of the heads; across them it
        // keeps a column (or a row) from its nodes.
        let (mx, my) = if across {
            (2 + below[k], 1 + below[k])
        } else {
            (2 + 2 * below[k], 2 + below[k])
        };
        let x0 = members
            .iter()
            .map(|&i| boxes[i].0)
            .min()
            .unwrap_or(0)
            .saturating_sub(mx);
        let y0 = members
            .iter()
            .map(|&i| boxes[i].1)
            .min()
            .unwrap_or(0)
            .saturating_sub(my);
        let x1 = members
            .iter()
            .map(|&i| boxes[i].0 + boxes[i].2)
            .max()
            .unwrap_or(0)
            + mx
            - 1;
        let y1 = members
            .iter()
            .map(|&i| boxes[i].1 + boxes[i].3)
            .max()
            .unwrap_or(0)
            + my
            - 1;
        let (h, v, c) = if st.plain {
            ('.', ':', '.')
        } else {
            ('┄', '┆', '┄')
        };
        let free = |grid: &Grid, x: usize, y: usize| {
            !grid.busy(x, y)
                && grid
                    .cells
                    .get(y)
                    .and_then(|r| r.get(x))
                    .is_some_and(|c| c.lines == 0)
        };
        // The label sits on the top line.
        let text = if gb.label.is_empty() {
            String::new()
        } else {
            format!(" {} ", crate::label_lines(&gb.label).join(" "))
        };
        // The first place on the top line from the left where no line crosses it, without the spaces if they do not fit.
        let label_at = [text.as_str(), text.trim()].into_iter().find_map(|t| {
            let tw = display_width(t);
            let mut at = x0 + 2..x1.saturating_sub(tw);
            let at = at.find(|&lx| (lx..lx + tw).all(|x| free(&grid, x, y0)))?;
            (tw > 0).then_some((at, tw, t))
        });
        for x in x0..=x1 {
            for y in [y0, y1] {
                if y == y0 && label_at.is_some_and(|(lx, tw, _)| (lx..lx + tw).contains(&x)) {
                    continue;
                }
                if free(&grid, x, y) {
                    grid.put(x, y, if x == x0 || x == x1 { c } else { h });
                }
            }
        }
        for y in y0 + 1..y1 {
            for x in [x0, x1] {
                if free(&grid, x, y) {
                    grid.put(x, y, v);
                }
            }
        }
        if let Some((lx, _, t)) = label_at {
            grid.text(lx, y0, t);
        }
    }
    // Boxes over the lines.
    for (i, n) in nodes.iter().enumerate() {
        draw_box(&mut grid, n, boxes[i], st);
    }
    // Each label at the first free place near its line: where it was put, then around it.
    for (x, y, t) in labels {
        let w = display_width(&t) as i64;
        let reach = w + 10;
        let mut tries: Vec<(i64, i64)> = (-3..=3i64)
            .flat_map(|dy| (-reach..=reach).map(move |dx| (dx, dy)))
            .collect();
        tries.sort_by_key(|(dx, dy)| dx.abs() + 4 * dy.abs());
        for (dx, dy) in tries {
            let (tx, ty) = (x as i64 + dx, y as i64 + dy);
            if tx >= 0 && ty >= 0 && grid.text_if_clear(tx as usize, ty as usize, &t) {
                break;
            }
        }
    }
    let mut out = String::new();
    if !l.title.is_empty() {
        out.push_str(&l.title);
        out.push_str("\n\n");
    }
    let body = grid.render(st);
    let body = if reversed {
        reverse(&body, across)
    } else {
        body
    };
    out.push_str(&body);
    out
}

/// The drawing turned around the main axis (for `BT` and `RL`), with the arrows turned too.
fn reverse(s: &str, across: bool) -> String {
    let swap = |c: char| match c {
        '▼' => '▲',
        '▲' => '▼',
        '▶' => '◀',
        '◀' => '▶',
        'v' => '^',
        '^' => 'v',
        '>' => '<',
        '<' => '>',
        '┌' => {
            if across {
                '┐'
            } else {
                '└'
            }
        }
        '┐' => {
            if across {
                '┌'
            } else {
                '┘'
            }
        }
        '└' => {
            if across {
                '┘'
            } else {
                '┌'
            }
        }
        '┘' => {
            if across {
                '└'
            } else {
                '┐'
            }
        }
        '╭' => {
            if across {
                '╮'
            } else {
                '╰'
            }
        }
        '╮' => {
            if across {
                '╭'
            } else {
                '╯'
            }
        }
        '╰' => {
            if across {
                '╯'
            } else {
                '╭'
            }
        }
        '╯' => {
            if across {
                '╰'
            } else {
                '╮'
            }
        }
        '┬' if !across => '┴',
        '┴' if !across => '┬',
        '├' if across => '┤',
        '┤' if across => '├',
        other => other,
    };
    let lines: Vec<&str> = s.lines().collect();
    if !across {
        let mut out: Vec<String> = lines
            .iter()
            .rev()
            .map(|l| l.chars().map(swap).collect())
            .collect();
        while out.first().is_some_and(|l| l.trim().is_empty()) {
            out.remove(0);
        }
        return out.join("\n") + "\n";
    }
    // Across: each line read from the right, keeping text (runs of letters) readable.
    let width = lines.iter().map(|l| display_width(l)).max().unwrap_or(0);
    let mut out = Vec::new();
    for l in lines {
        let padded = format!("{l}{}", " ".repeat(width - display_width(l)));
        let gs: Vec<&str> = yomi_core::text::graphemes(&padded).collect();
        // Runs of text stay in order; everything else is mirrored.
        let mut runs: Vec<(bool, Vec<&str>)> = Vec::new();
        for g in gs {
            let is_text = g
                .chars()
                .next()
                .is_some_and(|c| !"─│┄┆━┃┌┐└┘╭╮╰╯├┤┬┴┼▼▲▶◀ ".contains(c));
            match runs.last_mut() {
                Some((t, v)) if *t == is_text => v.push(g),
                _ => runs.push((is_text, vec![g])),
            }
        }
        let mut line = String::new();
        for (t, v) in runs.iter().rev() {
            if *t {
                line.extend(v.iter().copied());
            } else {
                line.extend(
                    v.iter()
                        .rev()
                        .map(|g| g.chars().map(swap).collect::<String>()),
                );
            }
        }
        out.push(line.trim_end().to_string());
    }
    out.join("\n") + "\n"
}

/// The character of the mark `m` at an end that a line enters going forward (`fwd`) along the ranks of `dir`.
fn head_char(m: End, dir: Dir, fwd: bool, plain: bool) -> Option<char> {
    let across = matches!(dir, Dir::LR | Dir::RL);
    let arrow = match (across, fwd, plain) {
        (false, true, false) => '▼',
        (false, false, false) => '▲',
        (true, true, false) => '▶',
        (true, false, false) => '◀',
        (false, true, true) => 'v',
        (false, false, true) => '^',
        (true, true, true) => '>',
        (true, false, true) => '<',
    };
    Some(match m {
        End::Auto | End::Bare => return None,
        End::Arrow | End::Open => arrow,
        End::Cross => {
            if plain {
                'x'
            } else {
                '✕'
            }
        }
        End::Hollow => {
            if plain {
                'A'
            } else {
                '△'
            }
        }
        End::Diamond => {
            if plain {
                '#'
            } else {
                '◆'
            }
        }
        End::HollowDiamond => {
            if plain {
                'o'
            } else {
                '◇'
            }
        }
        End::One => {
            if plain {
                '|'
            } else {
                '╫'
            }
        }
        End::ZeroOrOne => 'o',
        End::ZeroOrMany | End::OneOrMany => {
            if plain {
                '<'
            } else {
                '⋲'
            }
        }
    })
}

/// Draws a node's box with its text.
fn draw_box(
    grid: &mut Grid,
    n: &NodeBox,
    (x, y, w, h): (usize, usize, usize, usize),
    st: &AsciiStyle,
) {
    if matches!(n.shape, Shape::Initial | Shape::Final) {
        let c = match (n.shape, st.plain) {
            (Shape::Initial, false) => '●',
            (_, false) => '◉',
            (Shape::Initial, true) => '*',
            (_, true) => '@',
        };
        grid.put(x, y, c);
        return;
    }
    if n.shape == Shape::Fork {
        let c = match (w >= h, st.plain) {
            (true, false) => '━',
            (false, false) => '┃',
            (true, true) => '=',
            (false, true) => '#',
        };
        for dx in 0..w {
            for dy in 0..h {
                grid.put(x + dx, y + dy, c);
            }
        }
        return;
    }
    let rounded = matches!(n.shape, Shape::Round | Shape::Stadium | Shape::Circle);
    let [tl, tr, bl, br, hz, vt] = if st.plain {
        let c = if rounded { '.' } else { '+' };
        [
            c,
            c,
            if rounded { '\'' } else { '+' },
            if rounded { '\'' } else { '+' },
            '-',
            '|',
        ]
    } else {
        match n.shape {
            Shape::Round | Shape::Stadium | Shape::Circle => ['╭', '╮', '╰', '╯', '─', '│'],
            Shape::Diamond => ['◇', '◇', '◇', '◇', '─', '│'],
            Shape::Hexagon | Shape::Parallelogram => ['╱', '╲', '╲', '╱', '─', '│'],
            Shape::Cylinder => ['╭', '╮', '╰', '╯', '─', '│'],
            _ => ['┌', '┐', '└', '┘', '─', '│'],
        }
    };
    for i in x..x + w {
        for j in y..y + h {
            if let Some(c) = grid.cells.get_mut(j).and_then(|r| r.get_mut(i)) {
                *c = Cell::default();
            }
        }
    }
    grid.put(x, y, tl);
    grid.put(x + w - 1, y, tr);
    grid.put(x, y + h - 1, bl);
    grid.put(x + w - 1, y + h - 1, br);
    for i in x + 1..x + w - 1 {
        grid.put(i, y, hz);
        grid.put(i, y + h - 1, hz);
    }
    for j in y + 1..y + h - 1 {
        grid.put(x, j, vt);
        grid.put(x + w - 1, j, vt);
    }
    let lines = node_lines(n);
    for (k, line) in lines.iter().enumerate() {
        let row = y + 1 + k;
        match line {
            Some(t) => {
                let tw = display_width(t);
                let at = if n.shape == Shape::Record && k >= crate::label_lines(&n.label).len() {
                    x + 2
                } else {
                    x + (w - tw) / 2
                };
                grid.text(at, row, t);
            }
            None => {
                let (l, m, r) = if st.plain {
                    ('+', '-', '+')
                } else {
                    ('├', '─', '┤')
                };
                grid.put(x, row, l);
                for i in x + 1..x + w - 1 {
                    grid.put(i, row, m);
                }
                grid.put(x + w - 1, row, r);
            }
        }
    }
}

/// A sequence chart as text: the participants' boxes, their lifelines, and the messages, notes and frames row by row.
fn seq_ascii(l: &Layout, q: &crate::seq::SeqLayout, st: &AsciiStyle) -> String {
    let ps = &q.participants;
    let n = ps.len();
    let cols = |s: &str| {
        crate::label_lines(s)
            .iter()
            .map(|t| display_width(t))
            .max()
            .unwrap_or(0)
    };
    let box_w = |i: usize| cols(&ps[i].label) + 4;
    let index: BTreeMap<&str, usize> = ps
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.as_str(), i))
        .collect();
    // Columns of the lifelines: each gap wide enough for the boxes and the texts of the messages and notes over it.
    // The box (`box`) each participant is in, if any: neighbours in different boxes need room for the sides.
    let in_box = |id: &str| q.boxes.iter().position(|b| b.ids.iter().any(|i| i == id));
    let mut need: Vec<usize> = (1..n)
        .map(|i| {
            let (a, b) = (in_box(&ps[i - 1].id), in_box(&ps[i].id));
            let sides = if a == b {
                0
            } else {
                2 * (a.is_some() as usize + b.is_some() as usize)
            };
            box_w(i - 1) / 2 + box_w(i) - box_w(i) / 2 + 3 + sides
        })
        .collect();
    let mut wants: Vec<(usize, usize, usize)> = Vec::new();
    for m in &q.messages {
        let (a, b) = (index[m.from.as_str()], index[m.to.as_str()]);
        let w = display_width(&crate::label_lines(&m.text).join(" "));
        if a == b {
            wants.push((a, a + 1, w + 8));
        } else {
            wants.push((a.min(b), a.max(b), w + 4));
        }
    }
    // Notes beside a participant (found by where they are drawn).
    let near = |x: f64| {
        ps.iter()
            .enumerate()
            .min_by(|a, b| (a.1.x - x).abs().total_cmp(&(b.1.x - x).abs()))
            .map_or(0, |(i, _)| i)
    };
    for nt in &q.notes {
        let w = cols(&nt.text) + 4;
        let i = near(nt.x + nt.w / 2.0);
        if nt.x > ps[i].x {
            wants.push((i, i + 1, w + 2));
        } else if nt.x + nt.w < ps[i].x && i > 0 {
            wants.push((i - 1, i, w + 2));
        }
    }
    let mut x = vec![0usize; n];
    let left = q
        .notes
        .iter()
        .filter(|nt| n > 0 && nt.x + nt.w < ps[0].x)
        .map(|nt| cols(&nt.text) + 6)
        .max()
        .unwrap_or(0);
    let frame_room = if q.frames.is_empty() && q.boxes.is_empty() {
        0
    } else {
        3
    };
    for _ in 0..3 {
        if n > 0 {
            x[0] = 1 + left.max(frame_room) + box_w(0) / 2;
        }
        for i in 1..n {
            x[i] = x[i - 1] + need[i - 1];
        }
        let mut changed = false;
        for &(a, b, w) in &wants {
            if b < n && a < b && x[b] - x[a] < w {
                need[b - 1] += w - (x[b] - x[a]);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // A place of the drawing across, as a column: between the lifelines, in proportion.
    let col_of = |px: f64| -> usize {
        if n == 0 {
            return 0;
        }
        if n == 1 || px <= ps[0].x {
            let scale = 8.0;
            return (x[0] as f64 + (px - ps[0].x) / scale).round().max(0.0) as usize;
        }
        for i in 1..n {
            if px <= ps[i].x || i == n - 1 {
                let t = (px - ps[i - 1].x) / (ps[i].x - ps[i - 1].x).max(1.0);
                return (x[i - 1] as f64 + t * (x[i] - x[i - 1]) as f64)
                    .round()
                    .max(0.0) as usize;
            }
        }
        0
    };
    // Rows: the events from top to bottom.
    enum Ev<'a> {
        Msg(&'a crate::seq::SeqMessage),
        Note(&'a crate::seq::SeqNote),
        Top(&'a crate::seq::SeqFrame),
        Part(&'a crate::seq::SeqFrame, &'a str),
        Bottom(&'a crate::seq::SeqFrame),
    }
    let mut evs: Vec<(f64, usize, Ev<'_>)> = Vec::new();
    for m in &q.messages {
        evs.push((m.y, 1, Ev::Msg(m)));
    }
    for nt in &q.notes {
        evs.push((nt.y, 1, Ev::Note(nt)));
    }
    for f in &q.frames {
        evs.push((f.y0, 0, Ev::Top(f)));
        for (y, label) in &f.parts {
            evs.push((*y, 0, Ev::Part(f, label)));
        }
        evs.push((f.y1, 2, Ev::Bottom(f)));
    }
    evs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let box_h = ps
        .iter()
        .map(|p| crate::label_lines(&p.label).len())
        .max()
        .unwrap_or(1)
        + 2;
    let rows_needed: usize = box_h
        + 2
        + evs
            .iter()
            .map(|(_, _, e)| match e {
                Ev::Msg(m) => 2 + if m.to_self { 2 } else { 0 },
                Ev::Note(nt) => crate::label_lines(&nt.text).len() + 2,
                _ => 1,
            })
            .sum::<usize>();
    let width = x.last().copied().unwrap_or(0)
        + 40
        + q.notes.iter().map(|nt| cols(&nt.text)).sum::<usize>();
    let top = usize::from(!q.boxes.is_empty());
    let created_rows: usize = ps.iter().filter(|p| p.created).count() * (box_h + 1)
        + ps.iter().filter(|p| p.destroyed.is_some()).count();
    let mut grid = Grid::new(width + 8, rows_needed + created_rows + top + box_h + 3);
    let mut r = top + box_h + 1;
    // Where each lifeline starts and ends (a created participant's starts under its box, a destroyed one's at
    // the cross), and which participants each message destroys.
    let mut life_start: Vec<usize> = vec![top + box_h; n];
    let mut life_end: Vec<Option<usize>> = vec![None; n];
    let mut made = vec![false; n];
    // The row of each message's line, for the bars of active participants.
    let mut msg_rows: Vec<(f64, usize)> = Vec::new();
    let destroyed_by = |m: &crate::seq::SeqMessage| -> Vec<usize> {
        ps.iter()
            .enumerate()
            .filter(|(_, p)| {
                p.destroyed.is_some_and(|y| {
                    (p.id == m.from || p.id == m.to)
                        && y > m.y
                        && !q
                            .messages
                            .iter()
                            .any(|o| o.y > m.y && o.y < y && (o.from == p.id || o.to == p.id))
                })
            })
            .map(|(i, _)| i)
            .collect()
    };
    let mut tops: BTreeMap<*const crate::seq::SeqFrame, usize> = BTreeMap::new();
    for (_, _, e) in &evs {
        match e {
            Ev::Msg(m) => {
                let (a, b) = (x[index[m.from.as_str()]], x[index[m.to.as_str()]]);
                let text = crate::label_lines(&m.text).join(" ");
                let line = if m.line == Line::Dashed {
                    Line::Dashed
                } else {
                    Line::Solid
                };
                if m.to_self {
                    grid.text_if_clear(a + 2, r, &text);
                    msg_rows.push((m.y, r + 1));
                    grid.line((a + 1, r + 1), (a + 4, r + 1), line);
                    grid.line((a + 4, r + 1), (a + 4, r + 3), line);
                    grid.line((a + 4, r + 3), (a + 1, r + 3), line);
                    if let Some(c) = seq_head(m.end, false, st.plain) {
                        grid.put(a + 1, r + 3, c);
                    }
                    r += 4;
                } else {
                    let bi = index[m.to.as_str()];
                    // A message that creates its receiver: the receiver's box is drawn here.
                    let creates = ps[bi].created && !made[bi];
                    let (mut b, mut lr) = (b, r + 1);
                    if creates {
                        made[bi] = true;
                        let lines = crate::label_lines(&ps[bi].label);
                        let w = box_w(bi);
                        let x0 = x[bi] - w / 2;
                        draw_rect(&mut grid, x0, r, w, box_h, st.plain, false);
                        for (k, t) in lines.iter().enumerate() {
                            let tw = display_width(t);
                            grid.text(x0 + (w - tw) / 2, r + 1 + k, t);
                        }
                        life_start[bi] = r + box_h;
                        lr = r + box_h / 2;
                        b = if a < b { x0 } else { x0 + w - 1 };
                    }
                    let w = display_width(&text);
                    let mid = (a + b) / 2;
                    if !text.is_empty() {
                        grid.text(mid.saturating_sub(w / 2).max(a.min(b) + 1), lr - 1, &text);
                    }
                    let (from, to) = if a < b {
                        (a + 1, b - 1)
                    } else {
                        (a - 1, b + 1)
                    };
                    msg_rows.push((m.y, lr));
                    grid.line((from, lr), (to, lr), line);
                    if let Some(c) = seq_head(m.end, a < b, st.plain) {
                        grid.put(to, lr, c);
                    }
                    r = if creates { r + box_h + 1 } else { r + 2 };
                }
                // A message that destroys a participant ends its lifeline with a cross.
                let gone = destroyed_by(m);
                for &i in &gone {
                    grid.put(x[i], r, if st.plain { 'x' } else { '✕' });
                    life_end[i] = Some(r);
                }
                if !gone.is_empty() {
                    r += 1;
                }
            }
            Ev::Note(nt) => {
                let lines = crate::label_lines(&nt.text);
                let w = lines.iter().map(|t| display_width(t)).max().unwrap_or(0) + 4;
                let i = near(nt.x + nt.w / 2.0);
                let x0 = if nt.x > ps[i].x {
                    x[i] + 2
                } else if nt.x + nt.w < ps[i].x {
                    x[i].saturating_sub(w + 1)
                } else {
                    let (c0, c1) = (col_of(nt.x), col_of(nt.x + nt.w));
                    ((c0 + c1) / 2).saturating_sub(w / 2)
                };
                let h = lines.len() + 2;
                draw_rect(&mut grid, x0, r, w, h, st.plain, false);
                for (k, t) in lines.iter().enumerate() {
                    grid.text(x0 + 2, r + 1 + k, t);
                }
                r += h;
            }
            Ev::Top(f) => {
                tops.insert(*f as *const _, r);
                r += 1;
            }
            Ev::Part(f, label) => {
                let (c0, c1) = (col_of(f.x0).saturating_sub(1), col_of(f.x1) + 1);
                let dash = if st.plain { '.' } else { '┄' };
                for c in c0 + 1..c1 {
                    if !grid.busy(c, r) {
                        grid.put(c, r, dash);
                    }
                }
                if !label.is_empty() {
                    grid.text(
                        c0 + 2,
                        r,
                        &format!(" [{}] ", crate::label_lines(label).join(" ")),
                    );
                }
                r += 1;
            }
            Ev::Bottom(f) => {
                let top = tops.get(&(*f as *const _)).copied().unwrap_or(r);
                let (c0, c1) = (col_of(f.x0).saturating_sub(1), col_of(f.x1) + 1);
                draw_rect(&mut grid, c0, top, c1 - c0 + 1, r - top + 1, st.plain, true);
                let label = if f.kind == "rect" {
                    String::new()
                } else if f.label.is_empty() {
                    format!(" {} ", f.kind)
                } else {
                    format!(" {} [{}] ", f.kind, crate::label_lines(&f.label).join(" "))
                };
                if !label.is_empty() {
                    grid.text(c0 + 2, top, &label);
                }
                r += 1;
            }
        }
    }
    let bottom = r;
    // The boxes around participants: from the top row to the bottom, with their labels.
    for b in &q.boxes {
        let cols: Vec<usize> = b
            .ids
            .iter()
            .filter_map(|id| index.get(id.as_str()).copied())
            .collect();
        let (Some(&lo), Some(&hi)) = (cols.iter().min(), cols.iter().max()) else {
            continue;
        };
        let c0 = (x[lo] - box_w(lo) / 2).saturating_sub(2);
        let c1 = x[hi] + box_w(hi) - box_w(hi) / 2 + 1;
        draw_rect(
            &mut grid,
            c0,
            0,
            c1 - c0 + 1,
            bottom + box_h + 2,
            st.plain,
            true,
        );
        if !b.label.is_empty() {
            grid.text(
                c0 + 2,
                0,
                &format!(" {} ", crate::label_lines(&b.label).join(" ")),
            );
        }
    }
    // The boxes on top, and the lifelines where nothing else is.
    // The boxes at the top (but for those a message creates) and again at the bottom (but for those destroyed).
    for (i, p) in ps.iter().enumerate() {
        let lines = crate::label_lines(&p.label);
        let w = box_w(i);
        let x0 = x[i] - w / 2;
        let rows = [
            (!p.created).then_some(top),
            p.destroyed.is_none().then_some(bottom + 1),
        ];
        for row in rows.into_iter().flatten() {
            draw_rect(&mut grid, x0, row, w, box_h, st.plain, false);
            for (k, t) in lines.iter().enumerate() {
                let tw = display_width(t);
                grid.text(x0 + (w - tw) / 2, row + 1 + k, t);
            }
        }
    }
    // The rows where each participant is active: from the row of the message that starts its bar to the row of the
    // one that ends it.
    let row_at = |y: f64| -> usize {
        msg_rows
            .iter()
            .find(|(my, _)| *my >= y - 0.5)
            .map_or(bottom, |(_, row)| *row)
    };
    let mut active: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for b in &q.bars {
        if let Some(&i) = index.get(b.id.as_str()) {
            let r1 = if b.y1 >= q.life_bottom - 0.5 {
                bottom
            } else {
                row_at(b.y1)
            };
            active[i].push((row_at(b.y0), r1));
        }
    }
    for (i, p) in ps.iter().enumerate() {
        let life = if st.plain { ':' } else { '┆' };
        let bar = if st.plain { '|' } else { '┃' };
        let end = life_end[i].unwrap_or(bottom);
        if p.destroyed.is_some() && life_end[i].is_none() {
            grid.put(x[i], end, if st.plain { 'x' } else { '✕' });
        }
        for y in life_start[i]..end + usize::from(p.destroyed.is_none()) {
            if !grid.busy(x[i], y)
                && grid
                    .cells
                    .get(y)
                    .and_then(|row| row.get(x[i]))
                    .is_some_and(|c| c.lines == 0)
            {
                let on = active[i].iter().any(|&(a, b)| y >= a && y <= b);
                grid.put(x[i], y, if on { bar } else { life });
            }
        }
    }
    let mut out = String::new();
    if !l.title.is_empty() {
        out.push_str(&l.title);
        out.push_str("\n\n");
    }
    out.push_str(&grid.render(st));
    out
}

/// A box of `w` columns and `h` rows from (`x`, `y`): solid, or with dotted sides for a frame.
fn draw_rect(grid: &mut Grid, x: usize, y: usize, w: usize, h: usize, plain: bool, frame: bool) {
    if w < 2 || h < 2 {
        return;
    }
    let (x1, y1) = (x + w - 1, y + h - 1);
    let [tl, tr, bl, br, hz, vt] = if plain {
        ['+', '+', '+', '+', '-', '|']
    } else {
        ['┌', '┐', '└', '┘', '─', '│']
    };
    for c in x + 1..x1 {
        grid.put(c, y, hz);
        grid.put(c, y1, hz);
    }
    for r in y + 1..y1 {
        if !frame || grid.free(x, r) {
            grid.put(x, r, vt);
        }
        if !frame || grid.free(x1, r) {
            grid.put(x1, r, vt);
        }
        if !frame {
            for c in x + 1..x1 {
                grid.put(c, r, ' ');
            }
        }
    }
    grid.put(x, y, tl);
    grid.put(x1, y, tr);
    grid.put(x, y1, bl);
    grid.put(x1, y1, br);
}

/// The head of a message: toward the right or the left.
fn seq_head(m: End, right: bool, plain: bool) -> Option<char> {
    Some(match (m, right, plain) {
        (End::Bare, ..) => return None,
        (End::Cross, _, false) => '✕',
        (End::Cross, _, true) => 'x',
        (_, true, false) => '▶',
        (_, false, false) => '◀',
        (_, true, true) => '>',
        (_, false, true) => '<',
    })
}
