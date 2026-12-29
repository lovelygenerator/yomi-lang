//! The sizes of the nodes: their text, the outline around it, and what makes them equal.

use super::*;

/// The size of a node's box: its text with the padding, grown to hold the outline.
pub(super) fn node_size(n: &Node, dir: Dir, style: &Style, measure: Measure<'_>) -> (f64, f64) {
    match n.shape {
        Shape::Initial => return (20.0, 20.0),
        Shape::Final => return (24.0, 24.0),
        Shape::Fork if matches!(dir, Dir::LR | Dir::RL) => return (8.0, 70.0),
        Shape::Fork => return (70.0, 8.0),
        _ => {}
    }
    outline_size(n.shape, inner_size(n, style, measure), style)
}

/// The id and the size of a node.
type SizedNode = (String, (f64, f64));

/// The sizes by id of the nodes that [`NodeSize`] makes equal (none for [`NodeSize::Fit`]).
pub(super) fn same_sizes(
    chart: &Chart,
    style: &Style,
    measure: Measure<'_>,
) -> BTreeMap<String, (f64, f64)> {
    let mut out = BTreeMap::new();
    if style.node_size == NodeSize::Fit {
        return out;
    }
    // As written last, and those that only edges name.
    let mut nodes: BTreeMap<String, Node> = memberships(&chart.items)
        .into_keys()
        .map(|id| (id.clone(), Node::new(id)))
        .collect();
    for (item, _) in Flat::new(&chart.items).items {
        if let Item::Node(n) = item
            && let Some(node) = nodes.get_mut(&n.id)
        {
            node.clone_from(n);
        }
    }
    let mut shapes: Vec<(Shape, Vec<SizedNode>)> = Vec::new();
    for (id, mut n) in nodes {
        if matches!(n.shape, Shape::Initial | Shape::Final | Shape::Fork) {
            continue;
        }
        if n.label.is_empty() {
            n.label.clone_from(&id);
        }
        let it = (id, inner_size(&n, style, measure));
        match shapes.iter_mut().find(|s| s.0 == n.shape) {
            Some(s) => s.1.push(it),
            None => shapes.push((n.shape, vec![it])),
        }
    }
    let most = |sizes: &[SizedNode]| {
        let max = |a: (f64, f64), b: &SizedNode| (a.0.max(b.1.0), a.1.max(b.1.1));
        sizes.iter().fold((0.0, 0.0), max)
    };
    for (shape, mut nodes) in shapes {
        let all_high = style.node_size == NodeSize::Same;
        // The outline is drawn around the largest text, because the room it leaves for the text depends on its height.
        let text = most(&nodes);
        for (_, size) in &mut nodes {
            let high = if all_high { text.1 } else { size.1 };
            *size = outline_size(shape, (text.0, high), style);
        }
        let full = most(&nodes);
        for (id, (_, h)) in nodes {
            let same = all_high || shape == Shape::Circle;
            out.insert(id, (full.0, if same { full.1 } else { h }));
        }
    }
    out
}

/// The size of what is in a node: its text, or a whole record.
fn inner_size(n: &Node, style: &Style, measure: Measure<'_>) -> (f64, f64) {
    match n.shape {
        Shape::Record => record_size(n, style, measure),
        _ => text_size(measure, &n.label, style.font_size, Some(style.wrap_width)),
    }
}

/// The size of a node's box around what is in it ([`inner_size`]).
fn outline_size(shape: Shape, (tw, th): (f64, f64), style: &Style) -> (f64, f64) {
    let (mut w, mut h) = (tw + 2.0 * style.padding, th + 2.0 * style.padding);
    match shape {
        Shape::Record => return (tw, th),
        Shape::Rect | Shape::Round | Shape::Initial | Shape::Final | Shape::Fork | Shape::Note => {}
        Shape::Stadium => w += h * 0.5,
        Shape::Diamond => {
            // A diamond that holds the text box: twice the box in each direction would be the exact fit; use a
            // little less so it does not grow too tall.
            w = tw * 1.6 + 2.0 * style.padding;
            h = th * 1.6 + 2.0 * style.padding + 8.0;
        }
        Shape::Circle => {
            let d = (w * w + h * h).sqrt();
            w = d;
            h = d;
        }
        Shape::Cylinder => h += 2.0 * cylinder_ry(w),
        Shape::Hexagon => w += h * 0.5,
        Shape::Parallelogram => w += h * 0.5,
    }
    (w, h)
}

/// The height of the ellipse at each end of a cylinder of width `w`.
pub(super) fn cylinder_ry(w: f64) -> f64 {
    (w * 0.08).clamp(5.0, 12.0)
}

/// The lines of a record: the title, then each section, each line with its height.
fn record_size(n: &Node, style: &Style, measure: Measure<'_>) -> (f64, f64) {
    let lh = style.font_size * LINE_HEIGHT;
    let pad = style.padding * 0.6;
    let (tw, th) = text_size(measure, &format!("**{}**", n.label), style.font_size, None);
    let mut w = tw + 2.0 * style.padding;
    let mut h = th + 2.0 * pad;
    for sec in &n.sections {
        let mut sh = if sec.is_empty() { lh } else { 0.0 };
        for line in sec {
            let (lw, _) = text_size(measure, line, style.font_size, None);
            w = w.max(lw + 2.0 * style.padding);
            sh += broken(line).len() as f64 * lh;
        }
        h += sh + 2.0 * pad;
    }
    (w, h)
}
