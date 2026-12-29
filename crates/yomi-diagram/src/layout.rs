//! The layered layout of a chart: sizes, ranks and lines.

use super::*;

/// Lays a chart out. Edges to ids without a node make a node with that id. A node belongs to the group of its first
/// `node`, or, when only edges name it, to the group where it is first named. An edge to a group goes to the first node written in it and is cut at the
/// group's frame. A group with a direction of its own is laid out alone and placed as one box, unless an edge joins a
/// node inside it to one outside it. A node written twice keeps its first position in the order and takes the later
/// label and outline. The chart's settings ([`Chart::config`]) replace those of `style`.
pub fn layout(chart: &Chart, style: &Style, measure: Measure<'_>) -> Layout {
    layout_from(chart, style, measure, None)
}

/// Lays a chart out again, starting from `prev`: nodes that were in `prev` keep their ranks and their order
/// in the ranks, and stay near where they were, unless an edge needs them lower; new nodes go next to their neighbours.
/// The whole drawing may move a little. Without `prev`, with another direction, or with no node in common, this is
/// [`layout`].
pub fn layout_from(
    chart: &Chart,
    style: &Style,
    measure: Measure<'_>,
    prev: Option<&Layout>,
) -> Layout {
    let style = style.with(&chart.config);
    let mut warnings = Vec::new();
    let mut classes: Vec<Class> = Vec::new();
    for c in Flat::new(&chart.items).classes {
        if let Some(c) = theme::checked_class(c, &mut warnings) {
            classes.retain(|x| x.name != c.name);
            classes.push(c);
        }
    }
    let palette = theme::checked_palette(&chart.palette, &mut warnings);
    if chart.form == Form::Sequence {
        let mut l = seq::layout(chart, &style, measure);
        l.palette = palette;
        l.classes = classes;
        warnings.append(&mut l.warnings);
        l.warnings = warnings;
        return l;
    }
    let mut l = lay_groups(
        chart,
        &style,
        measure,
        prev,
        &same_sizes(chart, &style, measure),
        &mut warnings,
    );
    // Classes named but not written.
    let mut unknown: Vec<String> = Vec::new();
    let named = l
        .nodes
        .iter()
        .flat_map(|n| &n.classes)
        .chain(l.edges.iter().flat_map(|e| &e.classes))
        .chain(l.groups.iter().flat_map(|g| &g.classes));
    for c in named {
        if !classes.iter().any(|x| &x.name == c) && !unknown.contains(c) {
            unknown.push(c.clone());
        }
    }
    warnings.extend(unknown.into_iter().map(Warning::UnknownClass));
    l.title = chart.title.clone();
    l.desc = chart.desc.clone();
    l.theme = chart.theme;
    l.palette = palette;
    l.classes = classes;
    place_end_labels(&mut l, measure);
    refit(&mut l, measure);
    warnings.append(&mut l.warnings);
    l.warnings = warnings;
    l
}

/// Lays out a chart without groups whose nodes have the sizes given by id, for a program that draws the nodes itself. A
/// node without a size gets that of its label. No previous layout is used, so the same chart always gives the same layout.
pub fn layout_sized(
    chart: &Chart,
    style: &Style,
    measure: Measure<'_>,
    sizes: &BTreeMap<String, (f64, f64)>,
) -> Layout {
    let style = style.with(&chart.config);
    let member = memberships(&chart.items);
    let mut fixed = same_sizes(chart, &style, measure);
    fixed.extend(sizes.iter().map(|(id, size)| (id.clone(), *size)));
    lay(chart, &style, measure, None, &fixed, &member)
}

/// Puts the labels next to the ends of edges (multiplicities) a little away from the ends, to the side of the line.
pub(super) fn place_end_labels(l: &mut Layout, measure: Measure<'_>) {
    let size = l.style.font_size * 0.8;
    for e in &mut l.edges {
        let n = e.points.len();
        if n < 2 {
            continue;
        }
        let at = |p: Pt, q: Pt, label: &str| {
            if label.is_empty() {
                return None;
            }
            let (w, h) = text_size(measure, label, size, None);
            let (dx, dy) = (q.x - p.x, q.y - p.y);
            let d = (dx * dx + dy * dy).sqrt().max(1e-9);
            let (ux, uy) = (dx / d, dy / d);
            let along = 10.0 + h / 2.0;
            let side = 4.0 + w.max(h) / 2.0;
            Some(Pt {
                x: p.x + ux * along - uy * side,
                y: p.y + uy * along + ux * side,
            })
        };
        e.end_labels_at = (
            at(e.points[0], e.points[1], &e.end_labels.0),
            at(e.points[n - 1], e.points[n - 2], &e.end_labels.1),
        );
    }
}

/// Fits the drawing to everything in it, with the margin around and the title above.
pub(super) fn refit(l: &mut Layout, measure: Measure<'_>) {
    let style = l.style;
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut fit = |x: f64, y: f64| {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    };
    for b in &l.nodes {
        fit(b.center.x - b.w / 2.0, b.center.y - b.h / 2.0);
        fit(b.center.x + b.w / 2.0, b.center.y + b.h / 2.0);
    }
    let esize = style.font_size * 0.8;
    for e in &l.edges {
        for q in &e.points {
            fit(q.x, q.y);
        }
        for (p, t) in [
            (e.end_labels_at.0, &e.end_labels.0),
            (e.end_labels_at.1, &e.end_labels.1),
        ] {
            if let Some(p) = p {
                let (w, h) = text_size(measure, t, esize, None);
                fit(p.x - w / 2.0, p.y - h / 2.0);
                fit(p.x + w / 2.0, p.y + h / 2.0);
            }
        }
    }
    for gb in &l.groups {
        fit(gb.at.x, gb.at.y);
        fit(gb.at.x + gb.w, gb.at.y + gb.h);
    }
    let title = title_size(l, measure);
    if x0 > x1 {
        l.width = title.0.max(1.0) + 2.0 * style.margin;
        l.height = title.1.max(1.0) + 2.0 * style.margin;
        return;
    }
    let (sx, sy) = (style.margin - x0, style.margin + title.1 - y0);
    move_by(l, sx, sy);
    let w = (x1 - x0).max(title.0);
    if title.0 > x1 - x0 {
        // A title wider than the chart: center the chart under it.
        move_by(l, (title.0 - (x1 - x0)) / 2.0, 0.0);
    }
    l.width = w + 2.0 * style.margin;
    l.height = y1 - y0 + title.1 + 2.0 * style.margin;
}

/// Moves everything in the drawing.
pub(super) fn move_by(l: &mut Layout, dx: f64, dy: f64) {
    let nodes = l.nodes.iter_mut().map(|n| &mut n.center);
    let groups = l.groups.iter_mut().map(|g| &mut g.at);
    let edges = l.edges.iter_mut().flat_map(|e| {
        let (from, to) = &mut e.end_labels_at;
        let labels = [&mut e.label_at, from, to].into_iter().flatten();
        e.points.iter_mut().chain(labels)
    });
    for p in nodes.chain(groups).chain(edges) {
        p.x += dx;
        p.y += dy;
    }
}

/// The size of the title above the chart, with the space under it (nothing without a title).
pub(crate) fn title_size(l: &Layout, measure: Measure<'_>) -> (f64, f64) {
    if l.title.is_empty() {
        return (0.0, 0.0);
    }
    let (w, h) = text_size(
        measure,
        &format!("**{}**", l.title),
        l.style.font_size * 1.25,
        None,
    );
    (w, h + l.style.font_size)
}

/// A node of a chart, and where it is first written.
struct Written<'a> {
    node: Node,
    /// Whether a `node` writes it, and not only an edge.
    declared: bool,
    group: Option<&'a str>,
    at: &'a At,
}

/// The nodes in the order first written, by a node or an edge between nodes. Each is as its last `node` says and in the
/// group that `member` says, or else where it is first written.
fn written<'a>(
    flat: &Flat<'a>,
    groups: &[(&'a Group, Option<&'a str>)],
    member: &BTreeMap<String, Vec<String>>,
) -> Vec<Written<'a>> {
    let find = |id: &str| {
        groups
            .iter()
            .find(|g| g.0.id == id)
            .map(|g| g.0.id.as_str())
    };
    let labelled = |mut node: Node| {
        if node.label.is_empty() {
            node.label.clone_from(&node.id);
        }
        node
    };
    let mut out: Vec<Written> = Vec::new();
    let mut index: BTreeMap<&str, usize> = BTreeMap::new();
    let mut name = |id: &'a str, group: Option<&'a str>, at: &'a At, node: Option<&Node>| {
        let k = *index.entry(id).or_insert_with(|| {
            out.push(Written {
                node: labelled(Node::new(id)),
                declared: false,
                // The groups of the chart as written decide: an edge to a group names the group's first node here,
                // which must not move that node out of its group.
                group: match member.get(id) {
                    Some(path) => path.iter().rev().find_map(|g| find(g)),
                    None => group,
                },
                at,
            });
            out.len() - 1
        });
        if let Some(node) = node {
            let it = &mut out[k];
            if !std::mem::replace(&mut it.declared, true) {
                it.at = at;
            }
            it.node = labelled(node.clone());
        }
    };
    for &(item, group) in &flat.items {
        match item {
            Item::Node(n) if find(&n.id).is_none() => name(&n.id, group, &n.at, Some(n)),
            Item::Edge(e) if find(&e.from).is_none() && find(&e.to).is_none() => {
                name(&e.from, group, &e.at, None);
                name(&e.to, group, &e.at, None);
            }
            _ => {}
        }
    }
    out
}

/// The keys that find edges in the previous layout: their ends, and how many edges between the same ends came before.
fn edge_keys(edges: &[EdgePath]) -> Vec<String> {
    let mut seen: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let key = |e| {
        let (a, b) = EdgePath::ranked(e);
        let k = seen.entry((a, b)).or_default();
        *k += 1;
        format!("{a}\u{0}{b}\u{0}{k}")
    };
    edges.iter().map(key).collect()
}

/// A layout as the previous one of [`stable::relayout`].
fn previous(l: &Layout) -> stable::Previous {
    let index = by_id(&l.nodes);
    let ends = |e: &EdgePath| Some((*index.get(&*e.from)?, *index.get(&*e.to)?));
    let part = stable::parts(l.nodes.len(), l.edges.iter().filter_map(ends));
    let nodes = l.nodes.iter().zip(part).map(|(n, part)| {
        let node = stable::PrevNode {
            rank: n.rank,
            order: n.order,
            center: (n.center.x, n.center.y),
            alone: !l.edges.iter().any(|e| e.from == n.id || e.to == n.id),
            part,
        };
        (n.id.clone(), node)
    });
    let edges = l.edges.iter().zip(edge_keys(&l.edges)).map(|(e, key)| {
        let mut points: Vec<(f64, f64)> = e.points.iter().map(|q| (q.x, q.y)).collect();
        if e.kind.upward() {
            points.reverse();
        }
        (key, points)
    });
    stable::Previous {
        nodes: nodes.collect(),
        edges: edges.collect(),
    }
}

/// The places of the nodes by id.
fn by_id(nodes: &[NodeBox]) -> BTreeMap<&str, usize> {
    let ids = nodes.iter().enumerate();
    ids.map(|(i, n)| (n.id.as_str(), i)).collect()
}

/// Lays out a chart whose edges name nodes only (groups are taken care of by [`layout_from`]). `fixed` gives the
/// sizes of nodes that do not have that of their own text, and `member` the groups around each node.
pub(super) fn lay(
    chart: &Chart,
    style: &Style,
    measure: Measure<'_>,
    prev: Option<&Layout>,
    fixed: &BTreeMap<String, (f64, f64)>,
    member: &BTreeMap<String, Vec<String>>,
) -> Layout {
    let flat = Flat::new(&chart.items);
    // A group written twice is the first one; its items still count.
    let mut groups: Vec<(&Group, Option<&str>)> = Vec::new();
    for g in &flat.groups {
        if groups.iter().all(|x| x.0.id != g.0.id) {
            groups.push(*g);
        }
    }
    let written = written(&flat, &groups, member);
    let mut l = Layout {
        dir: chart.dir,
        width: 1.0,
        height: 1.0,
        title: String::new(),
        desc: String::new(),
        style: *style,
        theme: chart.theme,
        palette: Vec::new(),
        classes: Vec::new(),
        nodes: Vec::new(),
        edges: Vec::new(),
        groups: Vec::new(),
        warnings: Vec::new(),
        seq: None,
    };
    if flat.items.iter().any(|(i, _)| matches!(i, Item::Node(_))) {
        let unknown = written.iter().filter(|w| !w.declared).map(|w| &w.node.id);
        let unknown = unknown.filter(|id| !fixed.contains_key(*id));
        l.warnings = unknown.cloned().map(Warning::Undeclared).collect();
    }
    let parents: Vec<Option<&str>> = written.iter().map(|w| w.group).collect();
    for Written { node: n, at, .. } in written {
        let size = fixed.get(&n.id).copied();
        let (w, h) = size.unwrap_or_else(|| node_size(&n, chart.dir, style, measure));
        l.nodes.push(NodeBox {
            id: n.id,
            label: n.label,
            shape: n.shape,
            tone: n.tone,
            classes: n.classes,
            sections: n.sections,
            group_frame: false,
            center: Pt { x: 0.0, y: 0.0 },
            w,
            h,
            source: at.clone(),
            rank: 0,
            order: 0,
        });
    }
    let index = by_id(&l.nodes);
    let drawn = flat.edges();
    let drawn = drawn.filter(|e| groups.iter().all(|g| g.0.id != e.from && g.0.id != e.to));
    l.edges = drawn
        .map(|edge| EdgePath {
            from: edge.from.clone(),
            to: edge.to.clone(),
            label: edge.label.clone(),
            label_at: None,
            line: edge.stroke(),
            kind: edge.kind,
            tone: edge.tone,
            classes: edge.classes.clone(),
            from_mark: edge.from_mark(),
            to_mark: edge.to_mark(),
            end_labels: (edge.from_label.clone(), edge.to_label.clone()),
            end_labels_at: (None, None),
            points: Vec::new(),
            source: edge.at.clone(),
        })
        .collect();

    let group_at = |id: Option<&str>| groups.iter().position(|g| Some(g.0.id.as_str()) == id);
    let nodes = l.nodes.iter().zip(parents).map(|(b, parent)| stable::Node {
        id: b.id.clone(),
        w: b.w,
        h: b.h,
        group: group_at(parent),
        corner: corners(b),
    });
    let mut nodes: Vec<stable::Node> = nodes.collect();
    let small = style.font_size * 0.9;
    let edges = l.edges.iter().zip(edge_keys(&l.edges)).map(|(e, key)| {
        let marks = (mark_length(e.from_mark), mark_length(e.to_mark));
        stable::Edge {
            from: index[e.ranked().0],
            to: index[e.ranked().1],
            weight: e.kind.weight(),
            label: (!e.label.is_empty()).then(|| {
                let (w, h) = text_size(measure, &e.label, small, None);
                (w + 8.0, h + 8.0)
            }),
            marks: match e.kind.upward() {
                true => (marks.1, marks.0),
                false => marks,
            },
            key,
        }
    });
    let edges: Vec<stable::Edge> = edges.collect();
    let sgroups = groups.iter().map(|(group, parent)| stable::Group {
        parent: group_at(*parent),
        label: match text_size(measure, &group.label, small, None) {
            _ if group.label.is_empty() => (0.0, 0.0),
            (w, h) => (w, h + 6.0),
        },
    });
    let sgroups: Vec<stable::Group> = sgroups.collect();
    // Something for the frame of a group without nodes to stand around.
    for (g, (group, _)) in groups.iter().enumerate() {
        let empty = nodes.iter().all(|n| n.group != Some(g));
        if empty && sgroups.iter().all(|c| c.parent != Some(g)) {
            nodes.push(stable::Node {
                id: group.id.clone(),
                w: 0.0,
                h: 0.0,
                group: Some(g),
                corner: (0.0, 0.0),
            });
        }
    }
    let dir = match chart.dir {
        Dir::TB => stable::Dir::TB,
        Dir::BT => stable::Dir::BT,
        Dir::LR => stable::Dir::LR,
        Dir::RL => stable::Dir::RL,
    };
    let sp = stable::Spacing {
        node_sep: style.node_sep,
        edge_sep: 20.0,
        rank_sep: style.rank_sep,
        group_pad: style.padding,
    };
    let known = |p: &&Layout| p.nodes.iter().any(|n| index.contains_key(n.id.as_str()));
    let placed = match prev.filter(|p| p.dir == chart.dir).filter(known) {
        None => first::layout(drawing::Graph {
            dir,
            nodes: &nodes,
            edges: &edges,
            groups: &sgroups,
            sp,
        }),
        Some(p) => stable::relayout(dir, &nodes, &edges, &sgroups, sp, &previous(p)),
    };

    for (i, b) in l.nodes.iter_mut().enumerate() {
        let (x, y) = placed.nodes[i];
        (b.center, b.rank, b.order) = (Pt { x, y }, placed.ranks[i], placed.orders[i]);
    }
    for (e, (points, label)) in l.edges.iter_mut().zip(&placed.edges) {
        e.points = points.iter().map(|q| Pt { x: q.0, y: q.1 }).collect();
        if e.kind.upward() {
            e.points.reverse();
        }
        let label = label.filter(|_| !e.label.is_empty());
        e.label_at = label.map(|(x, y)| Pt { x, y });
    }
    let frames = groups.iter().zip(placed.groups);
    l.groups = frames
        .map(|(&(group, parent), (x, y, w, h))| group_box(group, parent, Pt { x, y }, w, h))
        .collect();
    end_at_outlines(&mut l);
    if !l.nodes.is_empty() || !l.groups.is_empty() {
        refit(&mut l, measure);
    }
    l
}

/// The frame of a group.
pub(super) fn group_box(group: &Group, parent: Option<&str>, at: Pt, w: f64, h: f64) -> GroupBox {
    GroupBox {
        id: group.id.clone(),
        label: group.label.clone(),
        parent: parent.map(str::to_string),
        classes: group.classes.clone(),
        at,
        w,
        h,
        source: group.at.clone(),
    }
}

/// Moves the ends of the lines, which are in the nodes, onto the outlines.
fn end_at_outlines(l: &mut Layout) {
    let index = by_id(&l.nodes);
    for e in &mut l.edges {
        let n = e.points.len();
        if n < 2 {
            continue;
        }
        if let Some(&b) = index.get(e.from.as_str()) {
            e.points[0] = leaves(&l.nodes[b], e.points[0], e.points[1]);
        }
        if let Some(&b) = index.get(e.to.as_str()) {
            e.points[n - 1] = leaves(&l.nodes[b], e.points[n - 1], e.points[n - 2]);
        }
        // The heads of the lines need a direction.
        let near = |a: Pt, b: Pt| (a.x - b.x).hypot(a.y - b.y) < 1.0;
        while e.points.len() > 2 && near(e.points[0], e.points[1]) {
            e.points.remove(1);
        }
        while let [.., _, a, b] = e.points[..]
            && near(a, b)
        {
            e.points.remove(e.points.len() - 2);
        }
    }
}
