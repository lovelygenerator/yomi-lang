//! The places of the children of a `ui::graph` and the lines between them (laid out by `yomi-diagram`).

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use yomi_core::{CommandError, YomiType};
use yomi_diagram::{Chart, Curve, Edge, EdgePath, Item, Pt, metrics};
use yomi_sketch::gfx::{
    Anchor, Cap, Color, Insets, Join, Label, Paint, Point, Rect, Shape, Size, Stroke,
};

use crate::layout::{Looks, measure_text};
use crate::node::{Kind, Node};
use crate::style::{PartState, UiHost};

/// The direction in which the ranks of a `ui::graph` go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "ui")]
pub enum Dir {
    /// To the right.
    Right,
    /// To the left.
    Left,
    /// Downwards.
    Down,
    /// Upwards.
    Up,
}

/// The length of an arrowhead: the least, and as a multiple of the width of the line.
const HEAD: (f64, f64) = (8.0, 4.0);
/// The length of a dash and of the space after it, as multiples of the width of the line.
const DASH: (f64, f64) = (4.0, 3.0);
/// The size of the letters on a line as a multiple of the size that `yomi-diagram` is given.
const LABEL_SIZE: f64 = 0.9;

/// A graph with the places of its children and its lines, from the top-left corner of what it draws.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Graph {
    pub size: Size,
    lines: Vec<Line>,
    /// Where it is, from the corner of its part.
    pub corner: Point,
}

#[derive(Debug, Clone, PartialEq)]
struct Line {
    points: Vec<Point>,
    text: Option<(String, Point)>,
    arrow: bool,
    dashed: bool,
    style: Option<String>,
    selected: bool,
}

impl Node {
    /// Checks that every link of the tree is in a graph, between two other children of it.
    pub(crate) fn check_graphs(&self, command: &str) -> Result<(), CommandError> {
        if let Kind::Link(..) = self.kind {
            return self.misplaced(command);
        }
        self.check_links(command)
    }

    fn check_links(&self, command: &str) -> Result<(), CommandError> {
        let in_graph = matches!(self.kind, Kind::Graph(..));
        let ids: HashSet<&str> = self.linkable().filter_map(|c| c.id.as_deref()).collect();
        for c in &self.children {
            if let Kind::Link(from, to, ..) = &c.kind {
                if !in_graph {
                    return c.misplaced(command);
                }
                if let Some(id) = [from, to].into_iter().find(|id| !ids.contains(id.as_str())) {
                    return Err(CommandError::with_code(
                        "ui.unknown_link",
                        [("command", command.into()), ("id", id.clone().into())],
                    ));
                }
            }
            c.check_links(command)?;
        }
        Ok(())
    }

    /// The children of a graph that lines go between.
    pub(crate) fn linkable(&self) -> impl Iterator<Item = &Node> {
        let children = self.children.iter();
        children.filter(|c| !matches!(c.kind, Kind::Link(..)) && !c.kind.is_front())
    }

    fn misplaced(&self, command: &str) -> Result<(), CommandError> {
        let Kind::Link(from, to, ..) = &self.kind else {
            return Ok(());
        };
        Err(CommandError::with_code(
            "ui.misplaced_link",
            [
                ("command", command.into()),
                ("from", from.clone().into()),
                ("to", to.clone().into()),
            ],
        ))
    }
}

/// Lays the children of `node` out, whose sizes (with their margins) are `sizes` in the order of [`Node::linkable`]. Gives
/// their top-left corners in the same order.
pub(crate) fn arrange(node: &Node, sizes: &[Size], looks: Looks<'_>) -> (Graph, Vec<Point>) {
    let (dir, rank_gap) = match node.kind {
        Kind::Graph(dir, rank_gap) => (dir, rank_gap),
        _ => (Dir::Right, 0.0),
    };
    // A child without an id gets a name that no id is
    let names: Vec<String> = (node.linkable().enumerate())
        .map(|(i, c)| c.id.clone().unwrap_or_else(|| format!("\u{1f}{i}")))
        .collect();
    let links: Vec<&Node> = (node.children.iter())
        .filter(|c| match &c.kind {
            Kind::Link(from, to, ..) => names.contains(from) && names.contains(to),
            _ => false,
        })
        .collect();
    let nodes = names.iter().map(yomi_diagram::Node::new).map(Item::Node);
    let edges = links.iter().filter_map(|c| match &c.kind {
        Kind::Link(from, to, text, ..) => Some(Item::Edge(Edge {
            from: from.clone(),
            to: to.clone(),
            label: text.clone(),
            ..Edge::default()
        })),
        _ => None,
    });
    let chart = Chart {
        dir: match dir {
            Dir::Right => yomi_diagram::Dir::LR,
            Dir::Left => yomi_diagram::Dir::RL,
            Dir::Down => yomi_diagram::Dir::TB,
            Dir::Up => yomi_diagram::Dir::BT,
        },
        items: nodes.chain(edges).collect(),
        ..Chart::default()
    };
    let (text_size, font) = text_of(looks, None);
    let style = yomi_diagram::Style {
        font_size: text_size / LABEL_SIZE,
        node_sep: node.gap,
        rank_sep: rank_gap,
        margin: 0.0,
        curve: Curve::Smooth,
        ..yomi_diagram::Style::default()
    };
    let letters = Letters {
        host: looks.host,
        size: text_size,
        font,
    };
    let boxes: BTreeMap<String, (f64, f64)> = (names.iter().cloned())
        .zip(sizes.iter().map(|s| (s.w, s.h)))
        .collect();
    let laid = yomi_diagram::layout_sized(&chart, &style, &letters, &boxes);
    let mut lines: Vec<Line> = links
        .iter()
        .zip(&laid.edges)
        .map(|(c, e)| line_of(c, e, style.curve))
        .collect();
    let places: BTreeMap<&str, Point> = (laid.nodes.iter())
        .map(|n| {
            let (x, y) = (n.center.x - n.w / 2.0, n.center.y - n.h / 2.0);
            (n.id.as_str(), Point { x, y })
        })
        .collect();
    let mut corners: Vec<Point> = names.iter().map(|id| places[id.as_str()]).collect();

    // A text may reach further than the lines and the parts, which `yomi-diagram` fits the drawing to
    let mut fit = Fit::default();
    for (at, s) in corners.iter().zip(sizes) {
        fit.add(at.x, at.y);
        fit.add(at.x + s.w, at.y + s.h);
    }
    for l in &lines {
        l.points.iter().for_each(|p| fit.add(p.x, p.y));
        if let Some((s, at)) = &l.text {
            let (size, font) = text_of(looks, l.style.as_deref());
            let text = measure_text(looks.host, s, size, font.as_deref(), None);
            fit.add(at.x - text.w / 2.0, at.y - text.h / 2.0);
            fit.add(at.x + text.w / 2.0, at.y + text.h / 2.0);
        }
    }
    let (from, size) = fit.done();
    let points = (lines.iter_mut()).flat_map(|l| {
        let text = l.text.as_mut().map(|(_, at)| at);
        l.points.iter_mut().chain(text)
    });
    for p in points.chain(&mut corners) {
        (p.x, p.y) = (p.x - from.x, p.y - from.y);
    }
    let graph = Graph {
        size,
        lines,
        corner: Point { x: 0.0, y: 0.0 },
    };
    (graph, corners)
}

/// The size and the font of the text of a link.
fn text_of(looks: Looks<'_>, style: Option<&str>) -> (f64, Option<String>) {
    let look = looks.of("link", style, PartState::Normal);
    let (size, font) = looks.theme.text();
    (look.text_size.unwrap_or(size), look.font.or(font))
}

fn line_of(link: &Node, path: &EdgePath, curve: Curve) -> Line {
    let point = |p: Pt| Point { x: p.x, y: p.y };
    let (text, arrow, dashed) = match &link.kind {
        Kind::Link(_, _, text, arrow, dashed) => (text.as_str(), *arrow, *dashed),
        _ => ("", false, false),
    };
    Line {
        points: path.flat(curve).into_iter().map(point).collect(),
        text: path.label_at.map(|at| (text.to_string(), point(at))),
        arrow,
        dashed,
        style: link.style.clone(),
        selected: link.selected,
    }
}

/// The letters of the host, for the texts of the lines.
struct Letters<'a> {
    host: &'a dyn UiHost,
    size: f64,
    font: Option<String>,
}

impl metrics::Metrics for Letters<'_> {
    fn advance(&self, cluster: &str, _: metrics::Face) -> f64 {
        let width = |s: &str| measure_text(self.host, s, self.size, self.font.as_deref(), None).w;
        if self.size <= 0.0 {
            return 0.0;
        }
        // Many fonts are measured without the spaces at the end of a line
        (width(&format!("{cluster}|")) - width("|")) / self.size
    }

    fn family(&self) -> &str {
        ""
    }
}

/// The rectangle around points.
#[derive(Default)]
struct Fit(Option<(Point, Point)>);

impl Fit {
    fn add(&mut self, x: f64, y: f64) {
        let (a, b) = self.0.get_or_insert((Point { x, y }, Point { x, y }));
        (a.x, a.y) = (a.x.min(x), a.y.min(y));
        (b.x, b.y) = (b.x.max(x), b.y.max(y));
    }

    fn done(self) -> (Point, Size) {
        let zero = Point { x: 0.0, y: 0.0 };
        let (a, b) = self.0.unwrap_or((zero, zero));
        let (w, h) = (b.x - a.x, b.y - a.y);
        (a, Size { w, h })
    }
}

impl Graph {
    /// Puts the graph in the middle of what is inside its part.
    pub fn center_in(&mut self, part: Size, padding: &Insets) {
        let (left, top) = (padding.left, padding.top);
        let room = |all: f64, own: f64| ((all - own) / 2.0).max(0.0);
        self.corner = Point {
            x: left + room(part.w - left - padding.right, self.size.w),
            y: top + room(part.h - top - padding.bottom, self.size.h),
        };
    }

    /// Draws the lines of the graph, whose part is at `r`.
    pub fn draw(&self, r: Rect, looks: Looks<'_>, text: Color, out: &mut Vec<Shape>) {
        let corner = Point {
            x: r.x + self.corner.x,
            y: r.y + self.corner.y,
        };
        // The ones chosen in front of the others
        for chosen in [false, true] {
            for l in self.lines.iter().filter(|l| l.selected == chosen) {
                l.draw(corner, looks, text, out);
            }
        }
    }
}

impl Line {
    fn draw(&self, corner: Point, looks: Looks<'_>, text: Color, out: &mut Vec<Shape>) {
        let state = if self.selected {
            PartState::Selected
        } else {
            PartState::Normal
        };
        let look = looks.of("link", self.style.as_deref(), state);
        let moved = |p: &Point| Point {
            x: p.x + corner.x,
            y: p.y + corner.y,
        };
        let mut points: Vec<Point> = self.points.iter().map(moved).collect();
        if let Some(stroke) = look.stroke {
            let stroke = Stroke {
                cap: Cap::Butt,
                join: Join::Round,
                ..stroke
            };
            let mut head = None;
            if self.arrow {
                let tip = points.last().copied();
                let back = HEAD.0.max(stroke.width * HEAD.1);
                shorten(&mut points, back);
                head = tip.zip(points.last().copied());
            }
            let dashes = if self.dashed {
                dashes(&points, stroke.width * DASH.0, stroke.width * DASH.1)
            } else {
                vec![points]
            };
            let lines = dashes.into_iter().filter(|p| p.len() > 1);
            out.extend(lines.map(|p| Shape::Polyline(p, stroke)));
            if let Some((tip, base)) = head {
                out.extend(arrowhead(tip, base, stroke.color));
            }
        }
        if let Some((s, at)) = &self.text {
            let (size, font) = text_of(looks, self.style.as_deref());
            let at = moved(at);
            out.push(Shape::Text(Label {
                color: look.text_color.unwrap_or(text),
                anchor: Anchor::Center,
                align: yomi_sketch::gfx::Align::Center,
                font,
                ..Label::new(s, at.x, at.y, size)
            }));
        }
    }
}

fn length(a: Point, b: Point) -> f64 {
    (b.x - a.x).hypot(b.y - a.y)
}

fn between(a: Point, b: Point, share: f64) -> Point {
    Point {
        x: a.x + (b.x - a.x) * share,
        y: a.y + (b.y - a.y) * share,
    }
}

/// Takes `back` off the end of a line, but not all of it.
fn shorten(points: &mut Vec<Point>, mut back: f64) {
    while let [.., a, b] = points[..] {
        let long = length(a, b);
        if long > back || points.len() == 2 {
            let share = if long > 0.0 {
                (back / long).min(0.9)
            } else {
                0.0
            };
            points.pop();
            points.push(between(b, a, share));
            return;
        }
        back -= long;
        points.pop();
    }
}

/// A line as short ones with spaces between them.
fn dashes(points: &[Point], on: f64, off: f64) -> Vec<Vec<Point>> {
    if on + off <= 0.0 {
        return vec![points.to_vec()];
    }
    let mut out: Vec<Vec<Point>> = Vec::new();
    let (mut drawing, mut left) = (true, on);
    let mut dash: Vec<Point> = points.first().copied().into_iter().collect();
    for w in points.windows(2) {
        let (mut from, to) = (w[0], w[1]);
        let mut long = length(from, to);
        while long > left {
            from = between(from, to, left / long);
            long -= left;
            if drawing {
                dash.push(from);
                out.push(std::mem::take(&mut dash));
            } else {
                dash = vec![from];
            }
            drawing = !drawing;
            left = if drawing { on } else { off };
        }
        left -= long;
        if drawing {
            dash.push(to);
        }
    }
    if drawing {
        out.push(dash);
    }
    out
}

fn arrowhead(tip: Point, base: Point, color: Color) -> Option<Shape> {
    let long = length(base, tip);
    if long <= 0.0 {
        return None;
    }
    let (x, y) = ((tip.x - base.x) * 0.5, (tip.y - base.y) * 0.5);
    let side = |k: f64| Point {
        x: base.x - y * k,
        y: base.y + x * k,
    };
    let paint = Paint {
        fill: Some(color),
        stroke: None,
    };
    Some(Shape::Polygon(vec![tip, side(1.0), side(-1.0)], paint))
}
