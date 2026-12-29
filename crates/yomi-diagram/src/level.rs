//! The frames of groups side by side get one breadth.

use super::*;

/// Left, top, right and bottom.
type Area = [f64; 4];

/// The space kept to what is beside a frame.
const GAP: f64 = 8.0;

/// Makes the frames of groups side by side in the direction of the chart equally high (in a chart that leads down,
/// equally wide): each side goes as far as the farthest one, unless something that is not in the group is there. `here`
/// are the groups to do.
pub(super) fn level_frames(
    l: &mut Layout,
    here: &[&str],
    nesting: &Nesting<'_>,
    measure: Measure<'_>,
) {
    // Which of the sides of an area are across the ranks.
    let (low, high) = match l.dir {
        Dir::TB | Dir::BT => (0, 2),
        Dir::LR | Dir::RL => (1, 3),
    };
    let areas = l.groups.iter();
    let mut areas: Vec<Area> = areas
        .map(|g| [g.at.x, g.at.y, g.at.x + g.w, g.at.y + g.h])
        .collect();
    let size = l.style.font_size * 0.9;
    let label = |e: &EdgePath| {
        Some(around(
            e.label_at?,
            text_size(measure, &e.label, size, None),
        ))
    };
    let labels: Vec<Area> = l.edges.iter().filter_map(label).collect();
    // An empty group has only the size of its label.
    let full = |g: &GroupBox| l.nodes.iter().any(|n| nesting.holds(&g.id, &n.id));
    let mut left: Vec<usize> = (0..l.groups.len())
        .filter(|&i| here.contains(&l.groups[i].id.as_str()) && full(&l.groups[i]))
        .collect();
    while let Some(first) = left.pop() {
        // The groups in the same group that share a part of the breadth, one with the next.
        let mut row = vec![first];
        let mut to = (areas[first][low], areas[first][high]);
        while let Some(k) = left.iter().position(|&i| {
            l.groups[i].parent == l.groups[first].parent
                && areas[i][low] < to.1
                && areas[i][high] > to.0
        }) {
            let i = left.remove(k);
            to = (to.0.min(areas[i][low]), to.1.max(areas[i][high]));
            row.push(i);
        }
        for i in row {
            for (side, other, to) in [(low, high, to.0), (high, low, to.1)] {
                if (areas[i][side] - to).abs() < 0.5 {
                    continue;
                }
                // What the frame would cover.
                let mut more = areas[i];
                more[side] = to;
                more[other] = areas[i][side];
                if !taken(l, nesting, &areas, &labels, i, &more) {
                    areas[i][side] = to;
                }
            }
        }
    }
    for (g, a) in l.groups.iter_mut().zip(areas) {
        (g.at, g.w, g.h) = (Pt { x: a[0], y: a[1] }, a[2] - a[0], a[3] - a[1]);
    }
}

/// Whether something that is not in the group `i` is in `area` or next to it. `frames` are those of the groups.
fn taken(
    l: &Layout,
    nesting: &Nesting<'_>,
    frames: &[Area],
    labels: &[Area],
    i: usize,
    area: &Area,
) -> bool {
    let id = &l.groups[i].id;
    let near = [area[0] - GAP, area[1] - GAP, area[2] + GAP, area[3] + GAP];
    let meets = |a: &Area| a[0] < near[2] && a[2] > near[0] && a[1] < near[3] && a[3] > near[1];
    let node = |n: &NodeBox| {
        !n.group_frame && !nesting.holds(id, &n.id) && meets(&around(n.center, (n.w, n.h)))
    };
    let frame = |(k, g): (usize, &GroupBox)| {
        let apart = k != i && !nesting.holds(id, &g.id) && !nesting.holds(&g.id, id);
        apart && meets(&frames[k])
    };
    let line = |e: &EdgePath| {
        let apart = !nesting.holds(id, &e.from) && !nesting.holds(id, &e.to);
        apart && e.points.windows(2).any(|p| passes(p[0], p[1], &near))
    };
    l.nodes.iter().any(node)
        || l.groups.iter().enumerate().any(frame)
        || l.edges.iter().any(line)
        || labels.iter().any(meets)
}

/// The area of a size around a center.
fn around(c: Pt, (w, h): (f64, f64)) -> Area {
    let (w, h) = (w / 2.0, h / 2.0);
    [c.x - w, c.y - h, c.x + w, c.y + h]
}

/// Whether the straight line from `p` to `q` goes through `area`.
fn passes(p: Pt, q: Pt, area: &Area) -> bool {
    // The part of the line, from 0 to 1, that is between the sides.
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for (a, b, low, high) in [(p.x, q.x, area[0], area[2]), (p.y, q.y, area[1], area[3])] {
        if a == b {
            if a <= low || a >= high {
                return false;
            }
            continue;
        }
        let (s, t) = ((low - a) / (b - a), (high - a) / (b - a));
        (from, to) = (from.max(s.min(t)), to.min(s.max(t)));
    }
    from < to
}
