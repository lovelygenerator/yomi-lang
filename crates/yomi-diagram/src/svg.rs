//! Writing a laid-out chart as SVG.

use super::*;

/// The start tag of the `<g>` around an element of the drawing, with what it is and where it was written as attributes
/// ([`Element`] gives the same in Rust): `class` and `data-kind` (`node`, `edge` or `group`), `data-id` (not for an
/// edge), `extra`, and `data-module`, `data-line` and `data-col` (0 if unknown).
pub(crate) fn open_g(class: &str, kind: &str, id: &str, extra: &[(&str, &str)], at: &At) -> String {
    let mut g = format!(r#"<g class="{}" data-kind="{kind}""#, esc(class));
    if !id.is_empty() {
        let _ = write!(g, r#" data-id="{}""#, esc(id));
    }
    for (name, value) in extra {
        let _ = write!(g, r#" {name}="{}""#, esc(value));
    }
    let _ = write!(
        g,
        r#" data-module="{}" data-line="{}" data-col="{}">"#,
        esc(&at.module),
        at.line,
        at.col
    );
    g
}

pub(crate) fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// How [`svg_with`] writes a drawing.
#[derive(Debug, Clone, Default)]
pub struct SvgOptions {
    /// How the colors are given.
    pub colors: Colors,
    /// CSS written at the start of the drawing's style: for example `@font-face` rules with the fonts embedded, so
    /// that the drawing shows the same anywhere (the letters it needs are [`text_chars`]).
    pub font_css: String,
}

/// Every character drawn as text in a laid-out chart (labels, titles, sections, the title and the description).
pub fn text_chars(l: &Layout) -> BTreeSet<char> {
    let mut out = BTreeSet::new();
    let mut add = |s: &str| out.extend(s.chars().filter(|c| !c.is_control()));
    add(&l.title);
    add(&l.desc);
    for n in &l.nodes {
        add(&n.label);
        n.sections.iter().flatten().for_each(|s| add(s));
    }
    for e in &l.edges {
        add(&e.label);
        add(&e.end_labels.0);
        add(&e.end_labels.1);
    }
    for g in &l.groups {
        add(&g.label);
    }
    out
}

/// Writes a laid-out chart as SVG (with CSS variables for its colors: [`Colors::Vars`]).
pub fn svg(l: &Layout, measure: Measure<'_>) -> String {
    svg_with(l, &SvgOptions::default(), measure)
}

/// The FNV-1a hash of `s`, for ids that are the same for the same drawing.
pub(super) fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The marker for the mark `m` (none for [`End::Bare`] and [`End::Auto`]).
pub(super) fn marker_id(m: End) -> Option<&'static str> {
    Some(match m {
        End::Auto | End::Bare => return None,
        End::Arrow => "arrow",
        End::Open => "open",
        End::Hollow => "hollow",
        End::Diamond => "diamond",
        End::HollowDiamond => "hollow-diamond",
        End::One => "one",
        End::ZeroOrOne => "zero-or-one",
        End::ZeroOrMany => "zero-or-many",
        End::OneOrMany => "one-or-many",
        End::Cross => "cross",
    })
}

/// How far each of the [`MARKERS`] reaches along the line.
pub(super) fn mark_length(m: End) -> f64 {
    match m {
        End::Auto | End::Bare => 0.0,
        End::Arrow | End::Open | End::Hollow | End::Cross => 12.0,
        End::Diamond | End::HollowDiamond | End::One => 15.0,
        End::ZeroOrOne | End::ZeroOrMany | End::OneOrMany => 20.0,
    }
}

/// The markers, each drawn for the end of a line (pointing in the direction of the line, its tip at the node).
pub(super) const MARKERS: &str = r##"<defs><marker id="arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto-start-reverse"><path class="marker-fill" d="M0,0 L10,5 L0,10 z"/></marker>
<marker id="open" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="9" markerHeight="9" orient="auto-start-reverse"><path class="marker-stroke" d="M1,1 L9,5 L1,9" stroke-width="1.4"/></marker>
<marker id="hollow" viewBox="0 0 12 12" refX="11" refY="6" markerWidth="12" markerHeight="12" markerUnits="userSpaceOnUse" orient="auto-start-reverse"><path class="marker-hollow" d="M1,1 L11,6 L1,11 z" stroke-width="1.2"/></marker>
<marker id="diamond" viewBox="0 0 16 10" refX="15" refY="5" markerWidth="16" markerHeight="10" markerUnits="userSpaceOnUse" orient="auto-start-reverse"><path class="marker-fill" d="M1,5 L8,1 L15,5 L8,9 z"/></marker>
<marker id="hollow-diamond" viewBox="0 0 16 10" refX="15" refY="5" markerWidth="16" markerHeight="10" markerUnits="userSpaceOnUse" orient="auto-start-reverse"><path class="marker-hollow" d="M1,5 L8,1 L15,5 L8,9 z" stroke-width="1.2"/></marker>
<marker id="one" viewBox="0 0 16 12" refX="15" refY="6" markerWidth="16" markerHeight="12" markerUnits="userSpaceOnUse" orient="auto-start-reverse"><path class="marker-stroke" d="M6,1 L6,11 M10,1 L10,11" stroke-width="1.4"/></marker>
<marker id="zero-or-one" viewBox="0 0 20 12" refX="19" refY="6" markerWidth="20" markerHeight="12" markerUnits="userSpaceOnUse" orient="auto-start-reverse"><circle class="marker-hollow" cx="5" cy="6" r="4" stroke-width="1.4"/><path class="marker-stroke" d="M13,1 L13,11" stroke-width="1.4"/></marker>
<marker id="zero-or-many" viewBox="0 0 22 12" refX="21" refY="6" markerWidth="22" markerHeight="12" markerUnits="userSpaceOnUse" orient="auto-start-reverse"><circle class="marker-hollow" cx="5" cy="6" r="4" stroke-width="1.4"/><path class="marker-stroke" d="M11,6 L21,1 M11,6 L21,11 M11,6 L21,6" stroke-width="1.4"/></marker>
<marker id="cross" viewBox="0 0 12 12" refX="10" refY="6" markerWidth="12" markerHeight="12" markerUnits="userSpaceOnUse" orient="auto-start-reverse"><path class="marker-stroke" d="M3,1 L11,11 M3,11 L11,1" stroke-width="1.8"/></marker>
<marker id="one-or-many" viewBox="0 0 22 12" refX="21" refY="6" markerWidth="22" markerHeight="12" markerUnits="userSpaceOnUse" orient="auto-start-reverse"><path class="marker-stroke" d="M7,1 L7,11 M11,6 L21,1 M11,6 L21,11 M11,6 L21,6" stroke-width="1.4"/></marker></defs>
"##;

/// The class attribute's value for an element: its kind, its tone and its classes (`cls-名前`).
fn class_attr(kind: &str, tone: Tone, classes: &[String]) -> String {
    let mut c = kind.to_string();
    if let Some(t) = tone.class_name() {
        c.push(' ');
        c.push_str(t);
    }
    for x in classes.iter().filter(|x| theme::good_class_name(x)) {
        c.push_str(" cls-");
        c.push_str(x);
    }
    c
}

/// The CSS of the classes of `l`, scoped to the drawing with the id `id`.
pub(super) fn class_rules(l: &Layout, id: &str, dark: bool, colors: Colors) -> String {
    let mut s = String::new();
    let color = |c: &str| theme::class_color(c, dark, &l.palette, colors);
    for c in &l.classes {
        let mut shape = String::new();
        if !c.fill.is_empty() {
            let _ = write!(shape, "fill: {}; ", color(&c.fill));
        }
        if !c.stroke.is_empty() {
            let _ = write!(shape, "stroke: {}; ", color(&c.stroke));
        }
        if c.width > 0.0 {
            let _ = write!(shape, "stroke-width: {}; ", c.width);
        }
        if c.dash {
            shape.push_str("stroke-dasharray: 5 3; ");
        }
        let mut line = String::new();
        if !c.stroke.is_empty() {
            let _ = write!(line, "stroke: {}; ", color(&c.stroke));
        }
        if c.width > 0.0 {
            let _ = write!(line, "stroke-width: {}; ", c.width);
        }
        if c.dash {
            line.push_str("stroke-dasharray: 5 3; ");
        }
        let n = &c.name;
        if !shape.is_empty() {
            let _ = writeln!(
                s,
                "#{id} .node.cls-{n} .node-shape, #{id} .group.cls-{n} .group-frame {{ {}}}",
                shape
            );
        }
        if !line.is_empty() {
            let _ = writeln!(s, "#{id} .edge.cls-{n} .edge-path {{ {}}}", line);
        }
        if !c.text.is_empty() {
            let _ = writeln!(s, "#{id} .cls-{n} text {{ fill: {}; }}", color(&c.text));
        }
    }
    s
}

/// The rules for the drawing's parts, with `c` giving the CSS of a named color.
pub(super) fn part_rules(c: &dyn Fn(&str) -> String) -> String {
    format!(
        r#".diagram-bg {{ fill: {bg}; }}
.diagram-text {{ fill: {text}; }}
.diagram-title {{ fill: {text}; font-weight: bold; }}
.group-frame {{ stroke: {group_stroke}; stroke-width: 1; }}
.group-depth-0 {{ fill: {group_0}; }}
.group-depth-1 {{ fill: {group_1}; }}
.group-depth-2 {{ fill: {group_2}; }}
.group-label {{ fill: {group_text}; }}
.node .node-shape {{ fill: {node}; stroke: {node_stroke}; stroke-width: 1.5; }}
.node .node-line {{ stroke: {node_stroke}; stroke-width: 1; }}
.node .node-dot {{ fill: {text}; stroke: none; }}
.node.tone-start .node-shape {{ fill: {start}; stroke: {start_stroke}; stroke-width: 2; }}
.node.tone-muted .node-shape {{ fill: {muted}; stroke: {muted_stroke}; stroke-dasharray: 4 3; }}
.node.tone-muted text {{ fill: {text_muted}; }}
.node.tone-error .node-shape {{ fill: {error}; stroke: {error_stroke}; stroke-width: 2; }}
.edge .edge-path {{ fill: none; stroke: {edge}; stroke-width: 1.5; }}
.edge .edge-path.thick {{ stroke-width: 3; }}
.edge .edge-label-bg {{ fill: {bg}; }}
.edge.tone-muted .edge-path {{ stroke: {muted_stroke}; }}
.edge.tone-muted text {{ fill: {text_muted}; }}
.edge.tone-error .edge-path {{ stroke: {error_stroke}; }}
.marker-fill {{ fill: {edge}; }}
.marker-stroke {{ fill: none; stroke: {edge}; }}
.marker-hollow {{ fill: {bg}; stroke: {edge}; }}
.seq-life {{ fill: none; stroke: {node_stroke}; stroke-width: 1; stroke-dasharray: 4 4; }}
.seq-bar {{ fill: {group_1}; stroke: {node_stroke}; stroke-width: 1; }}
.seq-frame {{ fill: none; stroke: {group_stroke}; stroke-width: 1.2; }}
.seq-rect {{ fill: {group_0}; stroke: none; }}
.seq-box {{ fill: none; stroke: {group_stroke}; stroke-width: 1; }}
.seq-cross {{ fill: none; stroke: {node_stroke}; stroke-width: 2; }}
.seq-tab {{ fill: {group_1}; stroke: {group_stroke}; stroke-width: 1; }}
.seq-part {{ fill: none; stroke: {group_stroke}; stroke-width: 1; stroke-dasharray: 5 4; }}
.seq-frame-kind {{ fill: {group_text}; font-weight: bold; }}
.note .note-shape, .node .note-shape {{ fill: {mark}; stroke: {node_stroke}; stroke-width: 1; }}
.actor circle {{ fill: {node}; stroke: {node_stroke}; stroke-width: 1.5; }}
.actor path {{ fill: none; stroke: {node_stroke}; stroke-width: 1.5; }}
"#,
        bg = c("bg"),
        text = c("text"),
        text_muted = c("text_muted"),
        node = c("node"),
        node_stroke = c("node_stroke"),
        edge = c("edge"),
        group_0 = c("group_0"),
        group_1 = c("group_1"),
        group_2 = c("group_2"),
        group_stroke = c("group_stroke"),
        group_text = c("group_text"),
        start = c("start"),
        start_stroke = c("start_stroke"),
        muted = c("muted"),
        muted_stroke = c("muted_stroke"),
        mark = c("mark"),
        error = c("error"),
        error_stroke = c("error_stroke"),
    )
}

/// Writes a laid-out chart as SVG, as `opts` says.
pub fn svg_with(l: &Layout, opts: &SvgOptions, measure: Measure<'_>) -> String {
    let style = &l.style;
    let dark = l.theme == Theme::Dark;
    let colors = opts.colors;
    let mark = theme::color_value("mark", dark, &l.palette, Colors::Plain);
    let mark = match colors {
        Colors::Vars => "var(--d-mark)".to_string(),
        Colors::Plain => mark,
    };
    let mut body = String::new();
    let s = &mut body;
    if let Some(q) = &l.seq {
        let color = |c: &str| theme::class_color(c, dark, &l.palette, colors);
        seq::draw(s, l, q, &mark, &color, measure);
    }
    // Groups behind everything, outer groups first, so inner frames sit on top.
    for gb in &l.groups {
        let depth = {
            let mut d = 0;
            let mut p = gb.parent.as_deref();
            while let Some(id) = p {
                d += 1;
                p = l
                    .groups
                    .iter()
                    .find(|x| x.id == id)
                    .and_then(|x| x.parent.as_deref());
            }
            d
        };
        let depth_cls = ["group-depth-0", "group-depth-1", "group-depth-2"][depth.min(2)];
        let _ = writeln!(
            s,
            "{}",
            open_g(
                &class_attr("group", Tone::Normal, &gb.classes),
                "group",
                &gb.id,
                &[],
                &gb.source
            )
        );
        let _ = writeln!(
            s,
            r#"<rect class="group-frame {depth_cls}" x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="6"/>"#,
            gb.at.x, gb.at.y, gb.w, gb.h
        );
        if !gb.label.is_empty() {
            let size = style.font_size * 0.9;
            for (i, t) in broken(&gb.label).iter().enumerate() {
                let _ = writeln!(
                    s,
                    r#"<text class="group-label" x="{:.1}" y="{:.1}" font-size="{size:.1}" dominant-baseline="hanging">{}</text>"#,
                    gb.at.x + 8.0,
                    gb.at.y + 6.0 + size * LINE_HEIGHT * i as f64,
                    spans(t, size, &mark)
                );
            }
        }
        s.push_str("</g>\n");
    }
    for e in &l.edges {
        if e.points.is_empty() {
            continue;
        }
        let ends = [("data-from", e.from.as_str()), ("data-to", e.to.as_str())];
        let _ = writeln!(
            s,
            "{}",
            open_g(
                &class_attr("edge", e.tone, &e.classes),
                "edge",
                "",
                &ends,
                &e.source
            )
        );
        let dash = if e.line == Line::Dashed {
            r#" stroke-dasharray="6 4""#
        } else {
            ""
        };
        let thick = if e.line == Line::Thick { " thick" } else { "" };
        let mut heads = String::new();
        if let Some(m) = marker_id(e.from_mark) {
            let _ = write!(heads, r#" marker-start="url(#{m})""#);
        }
        if let Some(m) = marker_id(e.to_mark) {
            let _ = write!(heads, r#" marker-end="url(#{m})""#);
        }
        let d = match style.curve {
            Curve::Smooth => edge_path(e),
            Curve::Straight => straight_path(&e.points),
        };
        let _ = writeln!(
            s,
            r#"<path class="edge-path{thick}" d="{d}"{dash}{heads}/>"#
        );
        if let Some(p) = e.label_at {
            let size = style.font_size * 0.9;
            let (w, h) = text_size(measure, &e.label, size, None);
            let _ = write!(
                s,
                r#"<rect class="edge-label-bg" x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}"/>"#,
                p.x - w / 2.0 - 2.0,
                p.y - h / 2.0 - 2.0,
                w + 4.0,
                h + 4.0,
            );
            let lines = broken(&e.label);
            let lh = size * LINE_HEIGHT;
            let top = p.y - lh * (lines.len() as f64 - 1.0) / 2.0;
            for (i, t) in lines.iter().enumerate() {
                let _ = write!(
                    s,
                    r#"<text class="diagram-text" x="{:.1}" y="{:.1}" font-size="{size:.1}" text-anchor="middle" dominant-baseline="central">{}</text>"#,
                    p.x,
                    top + lh * i as f64,
                    spans(t, size, &mark)
                );
            }
            s.push('\n');
        }
        let esize = style.font_size * 0.8;
        for (p, t) in [
            (e.end_labels_at.0, &e.end_labels.0),
            (e.end_labels_at.1, &e.end_labels.1),
        ] {
            if let Some(p) = p {
                for (i, line) in broken(t).iter().enumerate() {
                    let _ = writeln!(
                        s,
                        r#"<text class="diagram-text end-label" x="{:.1}" y="{:.1}" font-size="{esize:.1}" text-anchor="middle" dominant-baseline="central">{}</text>"#,
                        p.x,
                        p.y + esize * LINE_HEIGHT * i as f64,
                        spans(line, esize, &mark)
                    );
                }
            }
        }
        s.push_str("</g>\n");
    }
    for n in l.nodes.iter().filter(|n| !n.group_frame) {
        let (cx, cy, w, h) = (n.center.x, n.center.y, n.w, n.h);
        let _ = writeln!(
            s,
            "{}",
            open_g(
                &class_attr("node", n.tone, &n.classes),
                "node",
                &n.id,
                &[],
                &n.source
            )
        );
        let (x0, y0, x1, y1) = (cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0);
        let poly = |s: &mut String, pts: &[Pt]| {
            let pts: Vec<String> = pts
                .iter()
                .map(|p| format!("{:.1},{:.1}", p.x, p.y))
                .collect();
            let _ = writeln!(
                s,
                r#"<polygon class="node-shape" points="{}"/>"#,
                pts.join(" ")
            );
        };
        match n.shape {
            Shape::Rect | Shape::Round | Shape::Stadium | Shape::Record => {
                let rx = corner_radius(n.shape, h);
                let _ = writeln!(
                    s,
                    r#"<rect class="node-shape" x="{x0:.1}" y="{y0:.1}" width="{w:.1}" height="{h:.1}" rx="{rx:.1}"/>"#
                );
            }
            Shape::Diamond => poly(
                s,
                &[
                    Pt { x: cx, y: y0 },
                    Pt { x: x1, y: cy },
                    Pt { x: cx, y: y1 },
                    Pt { x: x0, y: cy },
                ],
            ),
            Shape::Hexagon | Shape::Parallelogram => poly(s, &outline_points(n)),
            Shape::Circle => {
                let _ = writeln!(
                    s,
                    r#"<circle class="node-shape" cx="{cx:.1}" cy="{cy:.1}" r="{:.1}"/>"#,
                    w / 2.0
                );
            }
            Shape::Cylinder => {
                let ry = cylinder_ry(w);
                let rx = w / 2.0;
                let _ = writeln!(
                    s,
                    r#"<path class="node-shape" d="M{x0:.1},{:.1} A{rx:.1},{ry:.1} 0 0 1 {x1:.1},{:.1} L{x1:.1},{:.1} A{rx:.1},{ry:.1} 0 0 1 {x0:.1},{:.1} Z"/>"#,
                    y0 + ry,
                    y0 + ry,
                    y1 - ry,
                    y1 - ry
                );
                let _ = writeln!(
                    s,
                    r#"<path class="node-line" fill="none" d="M{x0:.1},{:.1} A{rx:.1},{ry:.1} 0 0 0 {x1:.1},{:.1}"/>"#,
                    y0 + ry,
                    y0 + ry
                );
            }
            Shape::Initial => {
                let _ = writeln!(
                    s,
                    r#"<circle class="node-dot" cx="{cx:.1}" cy="{cy:.1}" r="{:.1}"/>"#,
                    w / 2.0
                );
            }
            Shape::Fork => {
                let _ = writeln!(
                    s,
                    r#"<rect class="node-dot" x="{x0:.1}" y="{y0:.1}" width="{w:.1}" height="{h:.1}" rx="2.0"/>"#
                );
            }
            Shape::Note => {
                let fold = 8.0_f64.min(h / 2.0);
                let _ = writeln!(
                    s,
                    r#"<path class="node-shape note-shape" d="M{x0:.1},{y0:.1} L{:.1},{y0:.1} L{x1:.1},{:.1} L{x1:.1},{y1:.1} L{x0:.1},{y1:.1} Z"/>"#,
                    x1 - fold,
                    y0 + fold
                );
            }
            Shape::Final => {
                let _ = writeln!(
                    s,
                    r#"<circle class="node-shape" cx="{cx:.1}" cy="{cy:.1}" r="{:.1}"/>"#,
                    w / 2.0
                );
                let _ = writeln!(
                    s,
                    r#"<circle class="node-dot" cx="{cx:.1}" cy="{cy:.1}" r="{:.1}"/>"#,
                    w / 2.0 - 5.0
                );
            }
        }
        match n.shape {
            Shape::Initial | Shape::Final | Shape::Fork => {}
            Shape::Record => record_text(s, n, style, &mark),
            _ => {
                let lines = lines_of(&n.label, style, measure);
                let lh = style.font_size * LINE_HEIGHT;
                let mid = if n.shape == Shape::Cylinder {
                    cy + cylinder_ry(w) / 2.0
                } else {
                    cy
                };
                let top = mid - lh * (lines.len() as f64 - 1.0) / 2.0;
                for (i, t) in lines.iter().enumerate() {
                    let _ = writeln!(
                        s,
                        r#"<text class="diagram-text" x="{cx:.1}" y="{:.1}" text-anchor="middle" dominant-baseline="central">{}</text>"#,
                        top + lh * i as f64,
                        spans(t, style.font_size, &mark)
                    );
                }
            }
        }
        s.push_str("</g>\n");
    }
    if !l.title.is_empty() {
        let size = style.font_size * 1.25;
        let _ = writeln!(
            s,
            r#"<text class="diagram-title" x="{:.1}" y="{:.1}" font-size="{size:.1}" text-anchor="middle" dominant-baseline="hanging">{}</text>"#,
            l.width / 2.0,
            style.margin,
            esc(&l.title)
        );
    }

    let id = format!("yd-{:012x}", fnv(&body) & 0xffff_ffff_ffff);
    let mut out = String::new();
    let label = if l.title.is_empty() {
        String::new()
    } else {
        format!(r#" aria-labelledby="{id}-title""#)
    };
    let inline = match colors {
        Colors::Vars if !l.palette.is_empty() => {
            let decls: Vec<String> = l
                .palette
                .iter()
                .map(|(n, c)| format!("--d-{}: {c}", n.replace('_', "-")))
                .collect();
            format!(r#" style="{}""#, esc(&decls.join("; ")))
        }
        _ => String::new(),
    };
    let _ = writeln!(
        out,
        r##"<svg xmlns="http://www.w3.org/2000/svg" id="{id}" class="yomi-diagram {theme}" role="img"{label} width="{w:.0}" height="{h:.0}" viewBox="0 0 {w:.1} {h:.1}" font-family="{family}" font-size="{fs}"{inline}>"##,
        theme = theme::theme_class(l.theme),
        w = l.width,
        h = l.height,
        fs = style.font_size,
        family = esc(measure.family()),
    );
    if !l.title.is_empty() {
        let _ = writeln!(out, r#"<title id="{id}-title">{}</title>"#, esc(&l.title));
    }
    if !l.desc.is_empty() {
        let _ = writeln!(out, "<desc>{}</desc>", esc(&l.desc));
    }
    out.push_str("<style>\n");
    if !opts.font_css.is_empty() {
        out.push_str(&opts.font_css);
        out.push('\n');
    }
    match colors {
        Colors::Vars => {
            out.push_str(&theme::theme_rules(l.theme));
            out.push_str(&part_rules(&|n| {
                format!("var(--d-{})", n.replace('_', "-"))
            }));
        }
        Colors::Plain => {
            out.push_str(&part_rules(&|n| {
                theme::color_value(n, dark, &l.palette, Colors::Plain)
            }));
        }
    }
    out.push_str(&class_rules(l, &id, dark, colors));
    out.push_str("</style>\n");
    out.push_str(MARKERS);
    out.push_str("<rect class=\"diagram-bg\" width=\"100%\" height=\"100%\"/>\n");
    out.push_str(&body);
    out.push_str("</svg>\n");
    out
}

/// The text of a record: the title in bold, a line, then each section's lines from the left, with a line between
/// sections.
pub(super) fn record_text(s: &mut String, n: &NodeBox, style: &Style, mark: &str) {
    let lh = style.font_size * LINE_HEIGHT;
    let pad = style.padding * 0.6;
    let (x0, x1) = (n.center.x - n.w / 2.0, n.center.x + n.w / 2.0);
    let mut y = n.center.y - n.h / 2.0 + pad;
    for t in broken(&format!("**{}**", n.label)) {
        let _ = writeln!(
            s,
            r#"<text class="diagram-text" x="{:.1}" y="{:.1}" text-anchor="middle" dominant-baseline="central">{}</text>"#,
            n.center.x,
            y + lh / 2.0,
            spans(&t, style.font_size, mark)
        );
        y += lh;
    }
    y += pad;
    for sec in &n.sections {
        let _ = writeln!(
            s,
            r#"<line class="node-line" x1="{x0:.1}" y1="{y:.1}" x2="{x1:.1}" y2="{y:.1}"/>"#
        );
        y += pad;
        for line in sec {
            for t in broken(line) {
                let _ = writeln!(
                    s,
                    r#"<text class="diagram-text" x="{:.1}" y="{:.1}" dominant-baseline="central">{}</text>"#,
                    x0 + style.padding,
                    y + lh / 2.0,
                    spans(&t, style.font_size, mark)
                );
                y += lh;
            }
        }
        if sec.is_empty() {
            y += lh;
        }
        y += pad;
    }
}
