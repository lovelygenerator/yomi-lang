//! Groups: which nodes they hold, and the layout of those with a direction of their own.

use super::*;

/// The items of a chart with the groups taken apart, in the order written.
#[derive(Default)]
pub(super) struct Flat<'a> {
    /// The nodes and the edges, with the group each is in.
    pub(super) items: Vec<(&'a Item, Option<&'a str>)>,
    /// The groups, with the group each is in.
    pub(super) groups: Vec<(&'a Group, Option<&'a str>)>,
    pub(super) classes: Vec<&'a Class>,
}

impl<'a> Flat<'a> {
    pub(super) fn new(items: &'a [Item]) -> Self {
        let mut flat = Flat::default();
        flat.add(items, None);
        flat
    }

    fn add(&mut self, items: &'a [Item], parent: Option<&'a str>) {
        for item in items {
            match item {
                Item::Node(_) | Item::Edge(_) => self.items.push((item, parent)),
                Item::Group(g, inner) => {
                    self.groups.push((g, parent));
                    self.add(inner, Some(&g.id));
                }
                Item::Chain(inner) => self.add(inner, parent),
                Item::Class(c) => self.classes.push(c),
                _ => {}
            }
        }
    }

    pub(super) fn edges(&self) -> impl Iterator<Item = &'a Edge> {
        self.items.iter().filter_map(|(item, _)| match item {
            Item::Edge(e) => Some(e),
            _ => None,
        })
    }
}

/// The group each node is in, with the groups the node is in from the outside in: the group of its first `node`, or,
/// for a node only edges name, the group where it is first named.
pub(super) fn memberships(items: &[Item]) -> BTreeMap<String, Vec<String>> {
    fn walk(
        items: &[Item],
        path: &mut Vec<String>,
        groups: &BTreeSet<String>,
        out: &mut BTreeMap<String, Vec<String>>,
        edges: bool,
    ) {
        for item in items {
            match item {
                Item::Node(n) if !groups.contains(&n.id) => {
                    out.entry(n.id.clone()).or_insert_with(|| path.clone());
                }
                Item::Edge(e) if edges => {
                    for id in [&e.from, &e.to] {
                        if !groups.contains(id) {
                            out.entry(id.clone()).or_insert_with(|| path.clone());
                        }
                    }
                }
                Item::Group(g, inner) => {
                    path.push(g.id.clone());
                    walk(inner, path, groups, out, edges);
                    path.pop();
                }
                Item::Chain(inner) => walk(inner, path, groups, out, edges),
                _ => {}
            }
        }
    }
    let groups = Flat::new(items)
        .groups
        .iter()
        .map(|g| g.0.id.clone())
        .collect();
    let mut out = BTreeMap::new();
    walk(items, &mut Vec::new(), &groups, &mut out, false);
    walk(items, &mut Vec::new(), &groups, &mut out, true);
    out
}

/// The groups of a chart, with their items and the groups around each (outside in).
type GroupPath<'a> = (&'a Group, &'a [Item], Vec<String>);

/// The groups of `items`, each with the groups it is inside (outside in).
fn group_paths(items: &[Item]) -> Vec<GroupPath<'_>> {
    fn walk<'a>(items: &'a [Item], path: &mut Vec<String>, out: &mut Vec<GroupPath<'a>>) {
        for item in items {
            match item {
                Item::Group(g, inner) => {
                    out.push((g, inner, path.clone()));
                    path.push(g.id.clone());
                    walk(inner, path, out);
                    path.pop();
                }
                Item::Chain(inner) => walk(inner, path, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(items, &mut Vec::new(), &mut out);
    out
}

/// Which groups the nodes and the groups of a chart are in.
pub(super) struct Nesting<'a> {
    flat: Flat<'a>,
    /// The groups around each node (outside in).
    member: BTreeMap<String, Vec<String>>,
    groups: Vec<GroupPath<'a>>,
}

impl<'a> Nesting<'a> {
    fn new(items: &'a [Item]) -> Self {
        Nesting {
            flat: Flat::new(items),
            member: memberships(items),
            groups: group_paths(items),
        }
    }

    fn is_group(&self, id: &str) -> bool {
        self.groups.iter().any(|g| g.0.id == id)
    }

    /// Whether the group `g` has the node in it.
    fn has_node(&self, g: &str, id: &str) -> bool {
        self.member
            .get(id)
            .is_some_and(|p| p.iter().any(|x| x == g))
    }

    /// Whether the group `g` has the node or the group in it, or is that group.
    pub(super) fn holds(&self, g: &str, id: &str) -> bool {
        if self.is_group(id) {
            let mut same = self.groups.iter().filter(|x| x.0.id == id);
            g == id || same.any(|x| x.2.iter().any(|y| y == g))
        } else {
            self.has_node(g, id)
        }
    }

    /// The first node named inside a group (where edges to the group go).
    fn first_node(&self, g: &str) -> Option<&'a str> {
        let ids = self.flat.items.iter().flat_map(|(item, _)| match item {
            Item::Node(n) => vec![n.id.as_str()],
            Item::Edge(e) => vec![e.from.as_str(), e.to.as_str()],
            _ => Vec::new(),
        });
        let mut nodes = ids.filter(|id| !self.is_group(id));
        nodes.find(|id| self.has_node(g, id))
    }

    /// The groups to lay out alone, outermost first: those with a direction, unless an edge joins a node inside to one
    /// outside. A group inside one of them is taken care of when that is laid out.
    fn alone(&self, warnings: &mut Vec<Warning>) -> Vec<&GroupPath<'a>> {
        let mut out: Vec<&GroupPath> = Vec::new();
        for group in self.groups.iter().filter(|g| g.0.dir.is_some()) {
            let id = &group.0.id;
            if group.2.iter().any(|p| out.iter().any(|b| &b.0.id == p)) {
                continue;
            }
            let crossing = self.flat.edges().find(|e| {
                let attached = e.from == *id || e.to == *id;
                !attached && self.holds(id, &e.from) != self.holds(id, &e.to)
            });
            match crossing {
                Some(e) => warnings.push(Warning::GroupDirIgnored(
                    id.clone(),
                    e.from.clone(),
                    e.to.clone(),
                )),
                None => out.push(group),
            }
        }
        out
    }
}

/// Takes what is inside the groups laid out alone out of a chart: each is a node with the group's id. The ends of the
/// other edges are these boxes or nodes.
struct Outer<'a> {
    nesting: &'a Nesting<'a>,
    boxed: Vec<&'a str>,
    /// The edges inside each box that are written outside it.
    moved: BTreeMap<&'a str, Vec<Item>>,
    /// The other edges as written.
    kept: Vec<Edge>,
    warnings: Vec<Warning>,
}

impl<'a> Outer<'a> {
    fn items(&mut self, items: &[Item]) -> Vec<Item> {
        let mut out = Vec::new();
        for item in items {
            match item {
                Item::Group(g, _) if self.boxed.contains(&g.id.as_str()) => {
                    let mut n = Node::new(g.id.clone());
                    n.label = g.id.clone();
                    n.at = g.at.clone();
                    out.push(Item::Node(n));
                }
                Item::Group(g, inner) => out.push(Item::Group(g.clone(), self.items(inner))),
                Item::Chain(inner) => out.push(Item::Chain(self.items(inner))),
                Item::Edge(e) => {
                    if let Some(edge) = self.edge(e) {
                        self.kept.push(e.clone());
                        out.push(Item::Edge(edge));
                    }
                }
                other => out.push(other.clone()),
            }
        }
        out
    }

    /// The edge between boxes and nodes, unless it is inside a box or can not be drawn.
    fn edge(&mut self, e: &Edge) -> Option<Edge> {
        let nesting = self.nesting;
        let box_of = |id: &str| self.boxed.iter().copied().find(|g| nesting.holds(g, id));
        if let Some(g) = box_of(&e.from)
            && box_of(&e.to) == Some(g)
            && e.from != g
            && e.to != g
        {
            let moved = self.moved.entry(g).or_default();
            moved.push(Item::Edge(e.clone()));
            return None;
        }
        let around = |g: &str, id: &str| g != id && nesting.is_group(g) && nesting.holds(g, id);
        if around(&e.from, &e.to) || around(&e.to, &e.from) {
            let warning = Warning::EdgeIntoOwnGroup(e.from.clone(), e.to.clone());
            self.warnings.push(warning);
            return None;
        }
        let mut out = e.clone();
        for end in [&mut out.from, &mut out.to] {
            if self.boxed.contains(&end.as_str()) || !nesting.is_group(end) {
                continue;
            }
            let Some(node) = nesting.first_node(end) else {
                let warning = Warning::EdgeToEmptyGroup(e.from.clone(), e.to.clone());
                self.warnings.push(warning);
                return None;
            };
            *end = node.to_string();
        }
        Some(out)
    }
}

/// Lays out `chart` with its groups taken care of: groups with a direction of their own become boxes laid out alone,
/// edges to groups go to a node inside, and the rest is [`lay`]. `sizes` gives the sizes of nodes that do not have that of
/// their own text.
pub(super) fn lay_groups(
    chart: &Chart,
    style: &Style,
    measure: Measure<'_>,
    prev: Option<&Layout>,
    sizes: &BTreeMap<String, (f64, f64)>,
    warnings: &mut Vec<Warning>,
) -> Layout {
    let nesting = Nesting::new(&chart.items);
    let boxed = nesting.alone(warnings);
    let mut outer = Outer {
        nesting: &nesting,
        boxed: boxed.iter().map(|g| g.0.id.as_str()).collect(),
        moved: BTreeMap::new(),
        kept: Vec::new(),
        warnings: Vec::new(),
    };
    let items = outer.items(&chart.items);
    warnings.append(&mut outer.warnings);

    // Each box alone, with the height of its label.
    let size = style.font_size * 0.9;
    let mut boxes: Vec<(&GroupPath, Layout, f64)> = Vec::new();
    let mut fixed = sizes.clone();
    for path in boxed {
        let (g, inner, _) = path;
        let mut items = inner.to_vec();
        items.extend(outer.moved.remove(g.id.as_str()).unwrap_or_default());
        let chart = Chart {
            dir: g.dir.unwrap_or(chart.dir),
            items,
            ..Default::default()
        };
        let style = Style {
            margin: style.padding,
            ..*style
        };
        let prev = prev.map(|p| inner_previous(p, &nesting, &g.id, chart.dir));
        let inner = lay_groups(&chart, &style, measure, prev.as_ref(), sizes, warnings);
        let label = if g.label.is_empty() {
            0.0
        } else {
            let text = text_size(measure, &g.label, size, None);
            text.1.max(size * LINE_HEIGHT) + 6.0
        };
        fixed.insert(g.id.clone(), (inner.width, inner.height + label));
        boxes.push((path, inner, label));
    }
    let chart = Chart {
        items,
        ..chart.clone()
    };
    let mut l = lay(&chart, style, measure, prev, &fixed, &nesting.member);
    let boxed = outer.boxed;
    for n in &mut l.nodes {
        n.group_frame = boxed.contains(&n.id.as_str());
    }
    // The edges as written: their ends are the groups again, and their lines stop at the frames.
    for (e, written) in l.edges.iter_mut().zip(outer.kept) {
        (e.from, e.to) = (written.from, written.to);
    }
    for (group, inner, label) in boxes {
        put_box(&mut l, group, inner, label);
    }
    outer_first(&mut l.groups);
    // The groups in a box are done when it is laid out.
    let done = |g: &&GroupPath| g.2.iter().any(|x| boxed.contains(&x.as_str()));
    let here = nesting.groups.iter().filter(|g| !done(g));
    let here: Vec<&str> = here.map(|g| g.0.id.as_str()).collect();
    level_frames(&mut l, &here, &nesting, measure);
    // Cut the lines of edges to groups at the frames.
    let frame = |id: &str| {
        let mut groups = l.groups.iter();
        groups.find(|g| g.id == id && !boxed.contains(&g.id.as_str()))
    };
    for e in &mut l.edges {
        if let Some(g) = frame(&e.to) {
            clip_end(&mut e.points, g, true);
        }
        if let Some(g) = frame(&e.from) {
            clip_end(&mut e.points, g, false);
        }
    }
    l
}

/// Puts the layout of a group laid out alone in its place, under its frame and its label.
fn put_box(l: &mut Layout, (group, _, path): &GroupPath<'_>, mut inner: Layout, label: f64) {
    let Some(node) = l.nodes.iter().find(|n| n.id == group.id) else {
        return;
    };
    let (w, h) = (node.w, node.h);
    let at = Pt {
        x: node.center.x - w / 2.0,
        y: node.center.y - h / 2.0,
    };
    move_by(&mut inner, at.x, at.y + label);
    for g in inner.groups.iter_mut().filter(|g| g.parent.is_none()) {
        g.parent = Some(group.id.clone());
    }
    let parent = path.last().map(String::as_str);
    l.groups.push(group_box(group, parent, at, w, h));
    l.groups.extend(inner.groups);
    l.nodes.extend(inner.nodes);
    l.edges.extend(inner.edges);
    l.warnings.extend(inner.warnings);
}

/// Puts outer groups before the groups inside them.
fn outer_first(groups: &mut [GroupBox]) {
    let parents = groups.iter().map(|g| (g.id.clone(), g.parent.clone()));
    let mut parent: BTreeMap<String, Option<String>> = BTreeMap::new();
    for (id, p) in parents {
        parent.entry(id).or_insert(p);
    }
    let up = |id: &str| parent.get(id).and_then(Option::as_ref);
    groups.sort_by_cached_key(|g| std::iter::successors(up(&g.id), |id| up(id)).count());
}

/// The part of `prev` inside the group `g`, as the previous layout of the group laid out alone.
fn inner_previous(prev: &Layout, nesting: &Nesting<'_>, g: &str, dir: Dir) -> Layout {
    let inside = |id: &str| nesting.has_node(g, id);
    Layout {
        dir,
        nodes: prev
            .nodes
            .iter()
            .filter(|n| inside(&n.id))
            .cloned()
            .collect(),
        edges: prev
            .edges
            .iter()
            .filter(|e| inside(&e.from) && inside(&e.to))
            .cloned()
            .collect(),
        groups: Vec::new(),
        warnings: Vec::new(),
        ..prev.clone()
    }
}

/// Cuts the line `points` where it crosses into the frame of `g`: at its end (`at_end`) or at its start.
fn clip_end(points: &mut Vec<Pt>, g: &GroupBox, at_end: bool) {
    if points.len() < 2 {
        return;
    }
    if !at_end {
        points.reverse();
    }
    let inside = |p: Pt| p.x > g.at.x && p.x < g.at.x + g.w && p.y > g.at.y && p.y < g.at.y + g.h;
    if let Some(i) = points.iter().position(|p| inside(*p))
        && i > 0
    {
        let (a, b) = (points[i - 1], points[i]);
        // The point of a–b on the frame: the largest step from `a` that stays outside.
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..40 {
            let m = (lo + hi) / 2.0;
            let q = Pt {
                x: a.x + (b.x - a.x) * m,
                y: a.y + (b.y - a.y) * m,
            };
            if inside(q) { hi = m } else { lo = m }
        }
        points.truncate(i);
        points.push(Pt {
            x: a.x + (b.x - a.x) * lo,
            y: a.y + (b.y - a.y) * lo,
        });
    }
    if !at_end {
        points.reverse();
    }
}
