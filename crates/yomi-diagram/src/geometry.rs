//! Outlines of nodes and paths of edges.

use super::*;

/// Whether a point is in the outline of `b` (the bounding box for rectangles).
fn inside(b: &NodeBox, p: Pt) -> bool {
    let (x, y) = ((p.x - b.center.x).abs(), (p.y - b.center.y).abs());
    let (w, h) = (b.w / 2.0, b.h / 2.0);
    match b.shape {
        Shape::Stadium => {
            // The box with half circles at the short ends.
            let r = w.min(h);
            (x - (w - r)).max(0.0).hypot((y - (h - r)).max(0.0)) <= r
        }
        Shape::Rect
        | Shape::Round
        | Shape::Cylinder
        | Shape::Record
        | Shape::Fork
        | Shape::Note => x <= w && y <= h,
        Shape::Diamond => x / w + y / h <= 1.0,
        Shape::Circle | Shape::Initial | Shape::Final => x.hypot(y) <= w,
        Shape::Hexagon | Shape::Parallelogram => {
            let poly = outline_points(b);
            (0..poly.len()).all(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                (b.x - a.x) * (p.y - a.y) >= (b.y - a.y) * (p.x - a.x)
            })
        }
    }
}

/// Where the line from `from` in `b` to `to` leaves the outline of `b`; from the center if `from` is not in it.
pub(super) fn leaves(b: &NodeBox, from: Pt, to: Pt) -> Pt {
    let from = if inside(b, from) { from } else { b.center };
    let at = |t: f64| Pt {
        x: from.x + (to.x - from.x) * t,
        y: from.y + (to.y - from.y) * t,
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..40 {
        let t = (low + high) / 2.0;
        if inside(b, at(t)) {
            low = t;
        } else {
            high = t;
        }
    }
    at(low)
}

/// The radius of the corners of a node drawn as a rectangle.
pub(super) fn corner_radius(shape: Shape, h: f64) -> f64 {
    match shape {
        Shape::Rect | Shape::Record => 3.0,
        Shape::Round => 8.0_f64.min(h / 2.0),
        Shape::Stadium => h / 2.0,
        _ => 0.0,
    }
}

/// How much of the horizontal and of the vertical sides of a node is not straight at each end. A side without a straight
/// part counts as a whole.
pub(super) fn corners(b: &NodeBox) -> (f64, f64) {
    let r = match b.shape {
        Shape::Hexagon => (b.h / 4.0, 0.0),
        Shape::Parallelogram => (b.h / 2.0, 0.0),
        Shape::Cylinder => (0.0, 2.0 * cylinder_ry(b.w)),
        shape => {
            let r = corner_radius(shape, b.h);
            (r, r)
        }
    };
    let part = |r: f64, side: f64| if 2.0 * r < side - 1.0 { r } else { 0.0 };
    (part(r.0, b.w), part(r.1, b.h))
}

/// The corners of a node drawn as a polygon (hexagon, parallelogram), clockwise from the top left.
pub(super) fn outline_points(b: &NodeBox) -> Vec<Pt> {
    let (cx, cy, w, h) = (b.center.x, b.center.y, b.w, b.h);
    let (l, r, t, bt) = (cx - w / 2.0, cx + w / 2.0, cy - h / 2.0, cy + h / 2.0);
    let p = |x, y| Pt { x, y };
    match b.shape {
        Shape::Hexagon => {
            let m = h / 4.0;
            vec![
                p(l + m, t),
                p(r - m, t),
                p(r, cy),
                p(r - m, bt),
                p(l + m, bt),
                p(l, cy),
            ]
        }
        _ => {
            let k = h / 2.0;
            vec![p(l + k, t), p(r, t), p(r - k, bt), p(l, bt)]
        }
    }
}

/// The cubic Bézier curves of a uniform B-spline through three or more points (the curve that D3 calls `curveBasis`, as
/// mermaid draws its edges): the two control points and the end of each. The curve starts and ends with a straight line to
/// the end points, and stays inside the polygon of the points.
fn spline(p: &[Pt]) -> (Pt, Vec<[Pt; 3]>) {
    let mix = |p: &[(f64, Pt)], by: f64| Pt {
        x: p.iter().map(|(k, q)| k * q.x).sum::<f64>() / by,
        y: p.iter().map(|(k, q)| k * q.y).sum::<f64>() / by,
    };
    let seg = |p0: Pt, p1: Pt, x: Pt| {
        [
            mix(&[(2.0, p0), (1.0, p1)], 3.0),
            mix(&[(1.0, p0), (2.0, p1)], 3.0),
            mix(&[(1.0, p0), (4.0, p1), (1.0, x)], 6.0),
        ]
    };
    let n = p.len();
    let mut out: Vec<_> = p.windows(3).map(|w| seg(w[0], w[1], w[2])).collect();
    out.push(seg(p[n - 2], p[n - 1], p[n - 1]));
    (mix(&[(5.0, p[0]), (1.0, p[1])], 6.0), out)
}

/// An SVG path through the points ([`spline`]).
pub(super) fn smooth_path(p: &[Pt]) -> String {
    let mut d = format!("M{:.1},{:.1}", p[0].x, p[0].y);
    let last = p[p.len() - 1];
    if p.len() > 2 {
        let (start, curves) = spline(p);
        let _ = write!(d, " L{:.1},{:.1}", start.x, start.y);
        for [a, b, to] in curves {
            let _ = write!(
                d,
                " C{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}",
                a.x, a.y, b.x, b.y, to.x, to.y
            );
        }
    }
    let _ = write!(d, " L{:.1},{:.1}", last.x, last.y);
    d
}

/// The short straight lines that a curve is made of where it is drawn as a line through points.
const CURVE_STEPS: u32 = 8;

impl EdgePath {
    /// The points of the line as [`svg`](crate::svg) draws it with `curve`, with the curves as short straight lines: for a
    /// program that draws lines through points.
    pub fn flat(&self, curve: Curve) -> Vec<Pt> {
        if curve == Curve::Straight || self.points.len() < 3 {
            return self.points.clone();
        }
        let p = through_label(self);
        let (start, curves) = spline(&p);
        let mut out = vec![p[0], start];
        let mut from = start;
        for [a, b, to] in curves {
            out.extend((1..=CURVE_STEPS).map(|i| {
                let t = f64::from(i) / f64::from(CURVE_STEPS);
                let u = 1.0 - t;
                let at = |f: fn(Pt) -> f64| {
                    u * u * u * f(from)
                        + 3.0 * u * u * t * f(a)
                        + 3.0 * u * t * t * f(b)
                        + t * t * t * f(to)
                };
                Pt {
                    x: at(|q| q.x),
                    y: at(|q| q.y),
                }
            }));
            from = to;
        }
        out.push(p[p.len() - 1]);
        out
    }
}

/// The path of an edge.
pub(super) fn edge_path(e: &EdgePath) -> String {
    smooth_path(&through_label(e))
}

/// The points that the curve of an edge is made from. For a labeled edge, the point nearest the label is moved onto the label and two points are
/// put on either side of it along the line through its neighbors: a uniform B-spline passes through the middle of
/// three such points, so the curve goes through the label smoothly instead of bending there.
fn through_label(e: &EdgePath) -> Vec<Pt> {
    let p = &e.points;
    let k = e.label_at.and_then(|l| {
        (1..p.len().saturating_sub(1)).min_by(|&a, &b| {
            let da = (p[a].x - l.x).powi(2) + (p[a].y - l.y).powi(2);
            let db = (p[b].x - l.x).powi(2) + (p[b].y - l.y).powi(2);
            da.total_cmp(&db)
        })
    });
    let (Some(k), Some(l)) = (k, e.label_at) else {
        return p.clone();
    };
    let (a, b) = (p[k - 1], p[k + 1]);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len == 0.0 {
        return p.clone();
    }
    let dist = |q: Pt| ((q.x - l.x).powi(2) + (q.y - l.y).powi(2)).sqrt();
    let d = (dist(a).min(dist(b)) * 0.4).min(len * 0.25);
    let (ux, uy) = (dx / len * d, dy / len * d);
    let mut q: Vec<Pt> = p[..k].to_vec();
    q.push(Pt {
        x: l.x - ux,
        y: l.y - uy,
    });
    q.push(l);
    q.push(Pt {
        x: l.x + ux,
        y: l.y + uy,
    });
    q.extend_from_slice(&p[k + 1..]);
    q
}

/// An SVG path of straight lines through the points.
pub(super) fn straight_path(p: &[Pt]) -> String {
    let mut d = String::new();
    for (i, q) in p.iter().enumerate() {
        let _ = write!(
            d,
            "{}{:.1},{:.1}",
            if i == 0 { "M" } else { " L" },
            q.x,
            q.y
        );
    }
    d
}
