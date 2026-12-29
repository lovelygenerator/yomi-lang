//! Turns shapes into triangles with vertex colors (no Bevy types, so it can be checked without a GPU).

use lyon_tessellation::math::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillTessellator, FillVertex, LineCap, LineJoin, StrokeOptions,
    StrokeTessellator, StrokeVertex, VertexBuffers,
};
use std::f64::consts::TAU;
use yomi_sketch::gfx::{
    Cap, Color, FillRule, Join, Label, Paint, Point, Rect, Seg, Shape, Sprite, Stroke, Transform,
};

/// An affine map of canvas coordinates (origin at the top-left, y down): `(x, y)` goes to
/// `(a·x + c·y + e, b·x + d·y + f)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    /// The image of the x axis (`a`, `b`).
    pub a: f64,
    /// See `a`.
    pub b: f64,
    /// The image of the y axis (`c`, `d`).
    pub c: f64,
    /// See `c`.
    pub d: f64,
    /// The move (`e`, `f`).
    pub e: f64,
    /// See `e`.
    pub f: f64,
}

impl Affine {
    /// The map that changes nothing.
    pub const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// The map of a group's transform: scale, then rotate, then move.
    pub fn of(t: &Transform) -> Affine {
        let (sin, cos) = t.rotate.sin_cos();
        Affine {
            a: cos * t.scale_x,
            b: sin * t.scale_x,
            c: -sin * t.scale_y,
            d: cos * t.scale_y,
            e: t.x,
            f: t.y,
        }
    }

    /// `inner` first, then `self`.
    pub fn then(&self, inner: &Affine) -> Affine {
        Affine {
            a: self.a * inner.a + self.c * inner.b,
            b: self.b * inner.a + self.d * inner.b,
            c: self.a * inner.c + self.c * inner.d,
            d: self.b * inner.c + self.d * inner.d,
            e: self.a * inner.e + self.c * inner.f + self.e,
            f: self.b * inner.e + self.d * inner.f + self.f,
        }
    }

    /// Maps a point.
    pub fn apply(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// The rotation (radians, clockwise on the screen) and the scale along the mapped x and y axes. A shear is not kept.
    pub fn decompose(&self) -> (f64, f64, f64) {
        let sx = self.a.hypot(self.b);
        let det = self.a * self.d - self.b * self.c;
        let sy = if sx > 0.0 {
            det / sx
        } else {
            self.c.hypot(self.d)
        };
        (self.b.atan2(self.a), sx, sy)
    }

    /// The largest length that a unit length can become (to choose how finely curves are cut).
    fn stretch(&self) -> f64 {
        self.a.hypot(self.b).max(self.c.hypot(self.d))
    }
}

/// A shape with the map of the groups around it.
pub type Placed<'a> = (&'a Shape, Affine);

/// A part of a shape list drawn by one entity: a run of shapes that are neither text nor images (one mesh), one text, one
/// image, or the layers of a clip. Groups are taken apart: each shape carries the map of its groups.
#[derive(Debug, Clone, PartialEq)]
pub enum Layer<'a> {
    /// Consecutive shapes drawn as one mesh.
    Mesh(Vec<Placed<'a>>),
    /// A `Shape::Text`, and the map.
    Text(&'a Label, Affine),
    /// A `Shape::Image`, and the map.
    Image(&'a Sprite, Affine),
    /// Layers drawn only inside a rectangle of the canvas (already cut by the clips around it; it may be empty).
    Clip(Rect, Vec<Layer<'a>>),
}

/// The shapes in drawing order with the maps of their groups (groups themselves are not listed; a clip is listed as one
/// shape).
pub fn flatten(shapes: &[Shape]) -> Vec<Placed<'_>> {
    fn walk<'a>(shapes: &'a [Shape], m: Affine, out: &mut Vec<Placed<'a>>) {
        for shape in shapes {
            match shape {
                Shape::Group(inner, t) => walk(inner, m.then(&Affine::of(t)), out),
                _ => out.push((shape, m)),
            }
        }
    }
    let mut out = Vec::new();
    walk(shapes, Affine::IDENTITY, &mut out);
    out
}

/// The canvas rectangle of a clip's range under a map: the smallest axis-aligned rectangle around its four corners.
pub fn clip_bounds(r: &Rect, m: Affine) -> Rect {
    let corners = [
        (r.x, r.y),
        (r.x + r.w, r.y),
        (r.x, r.y + r.h),
        (r.x + r.w, r.y + r.h),
    ]
    .map(|p| m.apply(p));
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in corners {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    }
}

fn overlap(a: &Rect, b: &Rect) -> Rect {
    let (x0, y0) = (a.x.max(b.x), a.y.max(b.y));
    let (x1, y1) = ((a.x + a.w).min(b.x + b.w), (a.y + a.h).min(b.y + b.h));
    Rect {
        x: x0,
        y: y0,
        w: (x1 - x0).max(0.0),
        h: (y1 - y0).max(0.0),
    }
}

/// Splits shapes into layers, in drawing order. A `Clear` inside a clip fills the whole canvas, so it ends the clip's
/// layer there and the rest of the clip continues in a new one.
pub fn split_layers(shapes: &[Shape]) -> Vec<Layer<'_>> {
    /// A piece in drawing order and the clips around it (each clip by its place in the walk, and its rectangle).
    enum Piece<'a> {
        Shape(Placed<'a>),
        Text(&'a Label, Affine),
        Image(&'a Sprite, Affine),
    }
    type Clips = Vec<(usize, Rect)>;
    fn walk<'a>(
        shapes: &'a [Shape],
        m: Affine,
        clips: &mut Clips,
        next: &mut usize,
        out: &mut Vec<(Piece<'a>, Clips)>,
    ) {
        for shape in shapes {
            match shape {
                Shape::Group(inner, t) => walk(inner, m.then(&Affine::of(t)), clips, next, out),
                Shape::Clip(r, inner) => {
                    let mut range = clip_bounds(r, m);
                    if let Some((_, outer)) = clips.last() {
                        range = overlap(outer, &range);
                    }
                    clips.push((*next, range));
                    *next += 1;
                    walk(inner, m, clips, next, out);
                    clips.pop();
                }
                Shape::Ime(..) => {}
                Shape::Clear(..) => out.push((Piece::Shape((shape, m)), Vec::new())),
                Shape::Text(l) => out.push((Piece::Text(l, m), clips.clone())),
                Shape::Image(s) => out.push((Piece::Image(s, m), clips.clone())),
                _ => out.push((Piece::Shape((shape, m)), clips.clone())),
            }
        }
    }
    fn build<'a>(
        pieces: &mut std::iter::Peekable<impl Iterator<Item = (Piece<'a>, Clips)>>,
        depth: usize,
        id: Option<usize>,
    ) -> Vec<Layer<'a>> {
        let mut out = Vec::new();
        let mut run = Vec::new();
        let inside = |clips: &Clips| match id {
            None => true,
            Some(id) => clips.get(depth - 1).is_some_and(|c| c.0 == id),
        };
        while let Some((_, clips)) = pieces.peek() {
            if !inside(clips) {
                break;
            }
            if let Some(&(inner, range)) = clips.get(depth) {
                if !run.is_empty() {
                    out.push(Layer::Mesh(std::mem::take(&mut run)));
                }
                out.push(Layer::Clip(range, build(pieces, depth + 1, Some(inner))));
                continue;
            }
            let Some((piece, _)) = pieces.next() else {
                break;
            };
            let layer = match piece {
                Piece::Shape(p) => {
                    run.push(p);
                    continue;
                }
                Piece::Text(l, m) => Layer::Text(l, m),
                Piece::Image(s, m) => Layer::Image(s, m),
            };
            if !run.is_empty() {
                out.push(Layer::Mesh(std::mem::take(&mut run)));
            }
            out.push(layer);
        }
        if !run.is_empty() {
            out.push(Layer::Mesh(run));
        }
        out
    }
    let mut pieces = Vec::new();
    walk(
        shapes,
        Affine::IDENTITY,
        &mut Vec::new(),
        &mut 0,
        &mut pieces,
    );
    build(&mut pieces.into_iter().peekable(), 0, None)
}

/// Triangles with one color per vertex. Positions are world units with the canvas center at the origin and y up.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Geometry {
    /// Vertex positions (`z` is 0).
    pub positions: Vec<[f32; 3]>,
    /// Vertex colors as sRGB components with opacity, each `0.0..=1.0`.
    pub colors: Vec<[f32; 4]>,
    /// Three indices per triangle, in drawing order.
    pub indices: Vec<u32>,
}

/// The number of sides of the polygon drawn for a circle of radius `r` (more for larger circles).
pub fn circle_segments(r: f64) -> u32 {
    (r.max(0.0).sqrt() * 6.0).ceil().clamp(12.0, 128.0) as u32
}

type P = (f64, f64);

/// Adds triangles given in canvas coordinates: maps them with the groups' map, then to the world.
struct Pen<'g> {
    g: &'g mut Geometry,
    m: Affine,
    width: f64,
    height: f64,
}

impl Pen<'_> {
    fn vertex(&mut self, p: P, color: [f32; 4]) -> u32 {
        let (x, y) = self.m.apply(p);
        let g = &mut *self.g;
        g.positions.push([
            (x - self.width / 2.0) as f32,
            (self.height / 2.0 - y) as f32,
            0.0,
        ]);
        g.colors.push(color);
        (g.positions.len() - 1) as u32
    }

    fn triangles(&mut self, points: &[P], tris: &[[usize; 3]], color: [f32; 4]) {
        let ids: Vec<u32> = points.iter().map(|&p| self.vertex(p, color)).collect();
        for t in tris {
            self.g.indices.extend(t.iter().map(|&k| ids[k]));
        }
    }

    fn quad(&mut self, corners: [P; 4], color: [f32; 4]) {
        self.triangles(&corners, &[[0, 1, 2], [0, 2, 3]], color);
    }

    /// A band between two outlines with the same number of points (`outer[k]` pairs with `inner[k]`).
    fn band(&mut self, outer: &[P], inner: &[P], closed: bool, color: [f32; 4]) {
        let n = outer.len();
        let mut points = outer.to_vec();
        points.extend_from_slice(inner);
        let steps = if closed { n } else { n.saturating_sub(1) };
        let tris: Vec<[usize; 3]> = (0..steps)
            .flat_map(|k| {
                let next = (k + 1) % n;
                [[k, next, n + next], [k, n + next, n + k]]
            })
            .collect();
        self.triangles(&points, &tris, color);
    }

    fn fan(&mut self, center: P, rim: &[P], color: [f32; 4]) {
        let mut points = vec![center];
        points.extend_from_slice(rim);
        let n = rim.len();
        let tris: Vec<[usize; 3]> = (0..n).map(|k| [0, 1 + k, 1 + (k + 1) % n]).collect();
        self.triangles(&points, &tris, color);
    }

    /// The number of sides for a circle of radius `r` after the map.
    fn segments(&self, r: f64) -> u32 {
        circle_segments(r * self.m.stretch())
    }

    fn segment(&mut self, a: P, b: P, width: f64, color: [f32; 4]) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = dx.hypot(dy);
        if len > 0.0 && width > 0.0 {
            let (nx, ny) = (-dy / len * width / 2.0, dx / len * width / 2.0);
            self.quad(
                [
                    (a.0 + nx, a.1 + ny),
                    (a.0 - nx, a.1 - ny),
                    (b.0 - nx, b.1 - ny),
                    (b.0 + nx, b.1 + ny),
                ],
                color,
            );
        }
    }

    /// Straight segments through the points, with round joins (and the closing segment if `closed`). The outline is one
    /// shape without overlaps, so translucent lines keep one opacity: on the inside of a turn, the two segments meet at the
    /// crossing of their edges, and the outside is filled by an arc around the corner. A corner whose segments are too short
    /// for that crossing (a sharp turn back) is drawn as a circle that overlaps them.
    fn path(&mut self, points: &[P], width: f64, closed: bool, color: [f32; 4]) {
        let points = distinct(points, closed);
        if width <= 0.0 || points.len() < 2 {
            return;
        }
        let h = width / 2.0;
        let n = points.len();
        let edges = if closed { n } else { n - 1 };
        let dirs: Vec<(P, f64)> = (0..edges)
            .map(|k| {
                let (a, b) = (points[k], points[(k + 1) % n]);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len = dx.hypot(dy);
                ((dx / len, dy / len), len)
            })
            .collect();
        let normal = |k: usize| (-dirs[k].0.1 * h, dirs[k].0.0 * h);
        // The two edges of each segment at its start and end: (left, right) with left on the side of `normal`
        let mut ends: Vec<[(P, P); 2]> = (0..edges)
            .map(|k| {
                let (a, b) = (points[k], points[(k + 1) % n]);
                let (nx, ny) = normal(k);
                [
                    ((a.0 + nx, a.1 + ny), (a.0 - nx, a.1 - ny)),
                    ((b.0 + nx, b.1 + ny), (b.0 - nx, b.1 - ny)),
                ]
            })
            .collect();
        let joins: Vec<usize> = if closed {
            (0..n).collect()
        } else {
            (1..n - 1).collect()
        };
        let mut wedges = Vec::new();
        let mut discs = Vec::new();
        for v in joins {
            let (a, b) = ((v + edges - 1) % edges, v % edges);
            let (da, db) = (dirs[a].0, dirs[b].0);
            let cross = da.0 * db.1 - da.1 * db.0;
            let dot = da.0 * db.0 + da.1 * db.1;
            if cross.abs() < 1e-9 && dot > 0.0 {
                continue;
            }
            // How far the inner crossing lies back along each segment
            let back = h * cross.abs() / (1.0 + dot);
            if 1.0 + dot < 1e-9 || back > dirs[a].1 / 2.0 || back > dirs[b].1 / 2.0 {
                discs.push(points[v]);
                continue;
            }
            let side = cross.signum();
            let (na, nb) = (normal(a), normal(b));
            let p = points[v];
            let scale = side / (1.0 + dot);
            let inner = (p.0 + (na.0 + nb.0) * scale, p.1 + (na.1 + nb.1) * scale);
            let (outer_a, outer_b) = if side > 0.0 {
                ends[a][1].0 = inner;
                ends[b][0].0 = inner;
                (ends[a][1].1, ends[b][0].1)
            } else {
                ends[a][1].1 = inner;
                ends[b][0].1 = inner;
                (ends[a][1].0, ends[b][0].0)
            };
            let start = (outer_a.1 - p.1).atan2(outer_a.0 - p.0);
            let turn = (outer_b.1 - p.1).atan2(outer_b.0 - p.0) - start;
            let turn = (turn + TAU / 2.0).rem_euclid(TAU) - TAU / 2.0;
            let steps = ((f64::from(self.segments(h)) * turn.abs() / TAU).ceil() as u32).max(1);
            let mut rim = vec![inner];
            rim.extend((0..=steps).map(|k| {
                let t = start + turn * f64::from(k) / f64::from(steps);
                (p.0 + h * t.cos(), p.1 + h * t.sin())
            }));
            wedges.push(rim);
        }
        for [(l0, r0), (l1, r1)] in ends {
            self.quad([l0, r0, r1, l1], color);
        }
        for rim in wedges {
            let tris: Vec<[usize; 3]> = (1..rim.len() - 1).map(|k| [0, k, k + 1]).collect();
            self.triangles(&rim, &tris, color);
        }
        let sides = self.segments(h);
        for (x, y) in discs {
            self.fan((x, y), &ellipse_ring(x, y, h, h, sides), color);
        }
    }
}

/// The points without repeats of the previous point (and, when closed, without the last point repeating the first).
fn distinct(points: &[P], closed: bool) -> Vec<P> {
    let mut out: Vec<P> = Vec::with_capacity(points.len());
    for &p in points {
        if out.last() != Some(&p) {
            out.push(p);
        }
    }
    if closed && out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

fn rgba(c: Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a].map(|x| x.clamp(0.0, 1.0) as f32)
}

fn ellipse_ring(cx: f64, cy: f64, rx: f64, ry: f64, n: u32) -> Vec<P> {
    (0..n)
        .map(|k| {
            let a = TAU * f64::from(k) / f64::from(n);
            (cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

fn rect_outline(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

fn pt(p: Point) -> P {
    (p.x, p.y)
}

/// The points of a cubic Bézier curve, cut finer for longer control polygons.
fn bezier_points(p: [P; 4], stretch: f64) -> Vec<P> {
    let len: f64 = p
        .windows(2)
        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
        .sum();
    let n = ((len * stretch / 4.0).ceil() as u32).clamp(8, 256);
    (0..=n)
        .map(|k| {
            let t = f64::from(k) / f64::from(n);
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            (
                w.iter().zip(&p).map(|(w, q)| w * q.0).sum(),
                w.iter().zip(&p).map(|(w, q)| w * q.1).sum(),
            )
        })
        .collect()
}

/// Triangles that fill a simple polygon (ear clipping). A polygon that crosses itself is filled as a fan from its first
/// point.
pub fn triangulate(points: &[P]) -> Vec<[usize; 3]> {
    let n = points.len();
    if n < 3 {
        return Vec::new();
    }
    let area: f64 = (0..n)
        .map(|k| {
            let (a, b) = (points[k], points[(k + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum();
    let sign = if area >= 0.0 { 1.0 } else { -1.0 };
    let cross = |o: P, a: P, b: P| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
    let mut left: Vec<usize> = (0..n).collect();
    let mut out = Vec::with_capacity(n - 2);
    while left.len() > 3 {
        let m = left.len();
        let ear = (0..m).find(|&k| {
            let (i, j, l) = (left[(k + m - 1) % m], left[k], left[(k + 1) % m]);
            let (a, b, c) = (points[i], points[j], points[l]);
            if cross(a, b, c) * sign <= 0.0 {
                return false;
            }
            left.iter().all(|&q| {
                q == i
                    || q == j
                    || q == l
                    || !(cross(a, b, points[q]) * sign >= 0.0
                        && cross(b, c, points[q]) * sign >= 0.0
                        && cross(c, a, points[q]) * sign >= 0.0)
            })
        });
        let Some(k) = ear else {
            return (1..n - 1).map(|k| [0, k, k + 1]).collect();
        };
        out.push([left[(k + m - 1) % m], left[k], left[(k + 1) % m]]);
        left.remove(k);
    }
    out.push([left[0], left[1], left[2]]);
    out
}

/// Tessellates `shapes` (groups included) for a canvas of `width` × `height` logical pixels. Script coordinates (origin at
/// the top-left, y down) become world coordinates with the canvas center at the origin and y up. Later shapes come later in
/// `indices`. Text, images and clips are not drawn here ([`split_layers`]).
pub fn tessellate(shapes: &[Shape], width: f64, height: f64) -> Geometry {
    tessellate_placed(&flatten(shapes), width, height)
}

/// Tessellates shapes that carry the maps of their groups ([`flatten`], [`Layer::Mesh`]).
pub fn tessellate_placed(shapes: &[Placed<'_>], width: f64, height: f64) -> Geometry {
    let mut g = Geometry::default();
    for &(shape, m) in shapes {
        let mut pen = Pen {
            g: &mut g,
            m,
            width,
            height,
        };
        draw(&mut pen, shape);
    }
    g
}

fn draw(pen: &mut Pen<'_>, shape: &Shape) {
    match *shape {
        Shape::Text(..)
        | Shape::Image(..)
        | Shape::Group(..)
        | Shape::Clip(..)
        | Shape::Ime(..) => {}
        Shape::Clear(c) => {
            pen.m = Affine::IDENTITY;
            pen.quad(
                rect_outline(0.0, 0.0, pen.width, pen.height)
                    .try_into()
                    .unwrap(),
                rgba(c),
            );
        }
        Shape::Circle(x, y, r, p) => ellipse(pen, x, y, r, r, p.resolved()),
        Shape::Path(ref segs, paint, rule) => path_shape(pen, segs, paint.resolved(), rule),
        Shape::Ellipse(x, y, rx, ry, p) => ellipse(pen, x, y, rx, ry, p.resolved()),
        Shape::Rect(x, y, w, h, paint) => {
            let Paint { fill, stroke } = paint.resolved();
            let (x0, y0, x1, y1) = (x, y, x + w, y + h);
            if let Some(c) = fill
                && w > 0.0
                && h > 0.0
            {
                pen.quad([(x0, y0), (x1, y0), (x1, y1), (x0, y1)], rgba(c));
            }
            if let Some(s) = stroke
                && s.width > 0.0
            {
                let d = s.width / 2.0;
                let outer = rect_outline(x0 - d, y0 - d, x1 + d, y1 + d);
                let (ix, iy) = ((w / 2.0).min(d), (h / 2.0).min(d));
                let inner = rect_outline(x0 + ix, y0 + iy, x1 - ix, y1 - iy);
                pen.band(&outer, &inner, true, rgba(s.color));
            }
        }
        Shape::Line(x1, y1, x2, y2, s) => {
            let s = s.resolved();
            if s.cap == Cap::Butt {
                pen.segment((x1, y1), (x2, y2), s.width, rgba(s.color));
            } else {
                let (a, b) = (Point { x: x1, y: y1 }, Point { x: x2, y: y2 });
                stroke_segs(pen, &[Seg::MoveTo(a), Seg::LineTo(b)], s);
            }
        }
        Shape::Polygon(ref points, paint) => {
            let paint = paint.resolved();
            let ps: Vec<P> = points.iter().copied().map(pt).collect();
            if let Some(c) = paint.fill {
                let tris = triangulate(&ps);
                pen.triangles(&ps, &tris, rgba(c));
            }
            if let Some(st) = paint.stroke {
                if st.join == Join::Round {
                    pen.path(&ps, st.width, true, rgba(st.color));
                } else {
                    let mut segs = vec![Seg::MoveTo(points[0])];
                    segs.extend(points[1..].iter().map(|&p| Seg::LineTo(p)));
                    segs.push(Seg::Close);
                    stroke_segs(pen, &segs, st);
                }
            }
        }
        Shape::Polyline(ref points, s) => {
            let s = s.resolved();
            if s.cap == Cap::Butt && s.join == Join::Round {
                let ps: Vec<P> = points.iter().copied().map(pt).collect();
                pen.path(&ps, s.width, false, rgba(s.color));
            } else if let Some((&first, rest)) = points.split_first() {
                let mut segs = vec![Seg::MoveTo(first)];
                segs.extend(rest.iter().map(|&p| Seg::LineTo(p)));
                stroke_segs(pen, &segs, s);
            }
        }
        Shape::Bezier(p0, c1, c2, p1, s) => {
            let s = s.resolved();
            if s.cap == Cap::Butt && s.join == Join::Round {
                let ps = bezier_points([pt(p0), pt(c1), pt(c2), pt(p1)], pen.m.stretch());
                pen.path(&ps, s.width, false, rgba(s.color));
            } else {
                stroke_segs(pen, &[Seg::MoveTo(p0), Seg::CubicTo(c1, c2, p1)], s);
            }
        }
        Shape::Arc(center, r, start, end, s) => {
            let s = s.resolved();
            if s.width <= 0.0 || r <= 0.0 {
                return;
            }
            if s.cap != Cap::Butt {
                let first = Point {
                    x: center.x + r * start.cos(),
                    y: center.y + r * start.sin(),
                };
                stroke_segs(
                    pen,
                    &[Seg::MoveTo(first), Seg::ArcTo(center, r, start, end)],
                    s,
                );
                return;
            }
            let width = s.width;
            let sweep = (end - start).clamp(-TAU, TAU);
            let full = pen.segments(r + width / 2.0);
            let n = ((f64::from(full) * sweep.abs() / TAU).ceil() as u32).max(1);
            let (cx, cy) = pt(center);
            let at = |rad: f64| -> Vec<P> {
                (0..=n)
                    .map(|k| {
                        let a = start + sweep * f64::from(k) / f64::from(n);
                        (cx + rad * a.cos(), cy + rad * a.sin())
                    })
                    .collect()
            };
            let outer = at(r + width / 2.0);
            let inner = at((r - width / 2.0).max(0.0));
            pen.band(&outer, &inner, false, rgba(s.color));
        }
    }
}

/// Draws only the line of the segments.
fn stroke_segs(pen: &mut Pen<'_>, segs: &[Seg], s: Stroke) {
    let line = Paint {
        fill: None,
        stroke: Some(s),
    };
    path_shape(pen, segs, line, FillRule::NonZero);
}

/// The path of the segments in canvas coordinates. A segment after `Close` (other than `MoveTo`) starts from the start of
/// the closed outline.
fn lyon_path(segs: &[Seg]) -> Path {
    let at = |p: Point| point(p.x as f32, p.y as f32);
    let mut b = Path::builder();
    let (mut open, mut start) = (false, None);
    for seg in segs {
        let reopen = |b: &mut lyon_tessellation::path::path::Builder, open: &mut bool| {
            if !*open && let Some(s) = start {
                b.begin(at(s));
                *open = true;
            }
            *open
        };
        match *seg {
            Seg::MoveTo(p) => {
                if open {
                    b.end(false);
                }
                b.begin(at(p));
                (open, start) = (true, Some(p));
            }
            Seg::LineTo(p) => {
                if reopen(&mut b, &mut open) {
                    b.line_to(at(p));
                }
            }
            Seg::QuadTo(c, p) => {
                if reopen(&mut b, &mut open) {
                    b.quadratic_bezier_to(at(c), at(p));
                }
            }
            Seg::CubicTo(c1, c2, p) => {
                if reopen(&mut b, &mut open) {
                    b.cubic_bezier_to(at(c1), at(c2), at(p));
                }
            }
            Seg::ArcTo(c, r, start_angle, end_angle) => {
                let at_angle =
                    |a: f64| point((c.x + r * a.cos()) as f32, (c.y + r * a.sin()) as f32);
                let first = at_angle(start_angle);
                if reopen(&mut b, &mut open) {
                    b.line_to(first);
                } else {
                    continue;
                }
                // Cubic curves of at most a quarter turn each (k is the length of their handles)
                let sweep = (end_angle - start_angle).clamp(-TAU, TAU);
                let parts = (sweep.abs() / (TAU / 4.0)).ceil().max(1.0) as u32;
                let step = sweep / f64::from(parts);
                let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
                for i in 0..parts {
                    let a0 = start_angle + step * f64::from(i);
                    let a1 = a0 + step;
                    let c1 = point(
                        (c.x + r * a0.cos() - k * a0.sin()) as f32,
                        (c.y + r * a0.sin() + k * a0.cos()) as f32,
                    );
                    let c2 = point(
                        (c.x + r * a1.cos() + k * a1.sin()) as f32,
                        (c.y + r * a1.sin() - k * a1.cos()) as f32,
                    );
                    b.cubic_bezier_to(c1, c2, at_angle(a1));
                }
            }
            Seg::Close => {
                if open {
                    b.end(true);
                    open = false;
                }
            }
        }
    }
    if open {
        b.end(false);
    }
    b.build()
}

fn path_shape(pen: &mut Pen<'_>, segs: &[Seg], paint: Paint, rule: FillRule) {
    let stretch = pen.m.stretch();
    if segs.is_empty() || stretch <= 0.0 {
        return;
    }
    let path = lyon_path(segs);
    // About a quarter of a logical pixel on the screen
    let tolerance = (0.25 / stretch) as f32;
    let to_points = |b: VertexBuffers<[f32; 2], u32>| -> (Vec<P>, Vec<[usize; 3]>) {
        let points = b
            .vertices
            .iter()
            .map(|v| (f64::from(v[0]), f64::from(v[1])))
            .collect();
        let tris = b
            .indices
            .chunks(3)
            .map(|t| [t[0] as usize, t[1] as usize, t[2] as usize])
            .collect();
        (points, tris)
    };
    if let Some(c) = paint.fill {
        let mut buf = VertexBuffers::new();
        let rule = match rule {
            FillRule::NonZero => lyon_tessellation::FillRule::NonZero,
            FillRule::EvenOdd => lyon_tessellation::FillRule::EvenOdd,
        };
        let options = FillOptions::tolerance(tolerance).with_fill_rule(rule);
        let done = FillTessellator::new().tessellate_path(
            &path,
            &options,
            &mut BuffersBuilder::new(&mut buf, |v: FillVertex| v.position().to_array()),
        );
        if done.is_ok() {
            let (points, tris) = to_points(buf);
            pen.triangles(&points, &tris, rgba(c));
        }
    }
    if let Some(s) = paint.stroke
        && s.width > 0.0
    {
        let mut buf = VertexBuffers::new();
        let options = StrokeOptions::tolerance(tolerance)
            .with_line_width(s.width as f32)
            .with_line_join(match s.join {
                Join::Round => LineJoin::Round,
                Join::Miter => LineJoin::MiterClip,
                Join::Bevel => LineJoin::Bevel,
            })
            .with_miter_limit(4.0)
            .with_line_cap(match s.cap {
                Cap::Butt => LineCap::Butt,
                Cap::Round => LineCap::Round,
                Cap::Square => LineCap::Square,
            });
        let done = StrokeTessellator::new().tessellate_path(
            &path,
            &options,
            &mut BuffersBuilder::new(&mut buf, |v: StrokeVertex| v.position().to_array()),
        );
        if done.is_ok() {
            let (points, tris) = to_points(buf);
            pen.triangles(&points, &tris, rgba(s.color));
        }
    }
}

fn ellipse(pen: &mut Pen<'_>, x: f64, y: f64, rx: f64, ry: f64, Paint { fill, stroke }: Paint) {
    let stroke_width = stroke.map_or(0.0, |s| s.width);
    let n = pen.segments(rx.max(ry) + stroke_width / 2.0);
    if let Some(c) = fill
        && rx > 0.0
        && ry > 0.0
    {
        pen.fan((x, y), &ellipse_ring(x, y, rx, ry, n), rgba(c));
    }
    if let Some(s) = stroke
        && s.width > 0.0
    {
        let d = s.width / 2.0;
        let outer = ellipse_ring(x, y, rx + d, ry + d, n);
        let inner = ellipse_ring(x, y, (rx - d).max(0.0), (ry - d).max(0.0), n);
        pen.band(&outer, &inner, true, rgba(s.color));
    }
}

#[cfg(test)]
mod tests;
