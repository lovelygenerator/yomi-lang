//! The shapes of `frame::next` as one array of numbers (`Run.shapes`; the table is in `spec/host/16-wasm.md`, 16.5a).

use yomi_sketch::gfx::{
    Align, Anchor, Cap, Color, FillRule, Join, Label, Paint, Point, Seg, Shape, Sprite, Stroke,
    UNSET_COLOR,
};

/// The numbers of the operations. They never change; new ones are added at the end.
mod op {
    pub const CLEAR: u8 = 1;
    pub const CIRCLE: u8 = 2;
    pub const ELLIPSE: u8 = 3;
    pub const RECT: u8 = 4;
    pub const LINE: u8 = 5;
    pub const POLYLINE: u8 = 6;
    pub const POLYGON: u8 = 7;
    pub const BEZIER: u8 = 8;
    pub const ARC: u8 = 9;
    pub const PATH: u8 = 10;
    pub const TEXT: u8 = 11;
    pub const IMAGE: u8 = 12;
    pub const GROUP: u8 = 13;
    pub const GROUP_END: u8 = 14;
    pub const CLIP: u8 = 15;
    pub const CLIP_END: u8 = 16;
    pub const IME: u8 = 17;
}

/// A value that is not there.
const NONE: f64 = f64::NAN;

#[derive(Default)]
pub struct Shapes {
    pub data: Vec<f64>,
    pub strings: Vec<String>,
}

impl Shapes {
    pub fn new(shapes: &[Shape]) -> Shapes {
        let mut out = Shapes::default();
        out.shapes(shapes);
        out
    }

    fn shapes(&mut self, shapes: &[Shape]) {
        for s in shapes {
            self.shape(s);
        }
    }

    /// One operation: its number, the count of its values and the values that `f` puts.
    fn op(&mut self, op: u8, f: impl FnOnce(&mut Self)) {
        self.data.extend([f64::from(op), 0.0]);
        let start = self.data.len();
        f(self);
        self.data[start - 1] = (self.data.len() - start) as f64;
    }

    fn put<const N: usize>(&mut self, values: [f64; N]) {
        self.data.extend(values);
    }

    fn color(&mut self, c: Color) {
        self.put([c.r, c.g, c.b, c.a]);
    }

    fn points(&mut self, points: &[Point]) {
        self.data.extend(points.iter().flat_map(|p| [p.x, p.y]));
    }

    fn string(&mut self, s: &str) -> f64 {
        let at = self.strings.iter().position(|t| t == s);
        at.unwrap_or_else(|| {
            self.strings.push(s.to_string());
            self.strings.len() - 1
        }) as f64
    }

    fn stroke(&mut self, s: Stroke) {
        self.color(s.color);
        let cap = match s.cap {
            Cap::Butt => 0.0,
            Cap::Round => 1.0,
            Cap::Square => 2.0,
        };
        let join = match s.join {
            Join::Round => 0.0,
            Join::Miter => 1.0,
            Join::Bevel => 2.0,
        };
        self.put([s.width, cap, join]);
    }

    fn paint(&mut self, p: Paint) {
        let p = p.resolved();
        match p.fill {
            Some(c) => self.color(c),
            None => self.put([NONE; 4]),
        }
        match p.stroke {
            Some(s) => self.stroke(s),
            None => self.put([NONE; 7]),
        }
    }

    fn seg(&mut self, s: Seg) {
        match s {
            Seg::MoveTo(p) => self.put([0.0, p.x, p.y]),
            Seg::LineTo(p) => self.put([1.0, p.x, p.y]),
            Seg::QuadTo(c, p) => self.put([2.0, c.x, c.y, p.x, p.y]),
            Seg::CubicTo(c, d, p) => self.put([3.0, c.x, c.y, d.x, d.y, p.x, p.y]),
            Seg::ArcTo(c, r, from, to) => self.put([4.0, c.x, c.y, r, from, to]),
            Seg::Close => self.put([5.0]),
        }
    }

    fn text(&mut self, l: &Label) {
        let s = self.string(&l.s);
        let font = l.font.as_deref().map_or(NONE, |f| self.string(f));
        self.put([s, font, l.x, l.y, l.size]);
        self.color(if l.color == UNSET_COLOR {
            Color::WHITE
        } else {
            l.color
        });
        let anchor = match l.anchor {
            Anchor::TopLeft => 0.0,
            Anchor::Top => 1.0,
            Anchor::TopRight => 2.0,
            Anchor::Left => 3.0,
            Anchor::Center => 4.0,
            Anchor::Right => 5.0,
            Anchor::BottomLeft => 6.0,
            Anchor::Bottom => 7.0,
            Anchor::BottomRight => 8.0,
        };
        let align = match l.align {
            Align::Start => 0.0,
            Align::Center => 1.0,
            Align::End => 2.0,
        };
        self.put([anchor, l.max_width.unwrap_or(NONE), align, l.line_height]);
    }

    fn image(&mut self, s: &Sprite) {
        let name = self.string(&s.name);
        self.put([name, s.x, s.y, s.w.unwrap_or(NONE), s.h.unwrap_or(NONE)]);
        self.put(s.src.map_or([NONE; 4], |r| [r.x, r.y, r.w, r.h]));
        self.put(
            s.slice
                .map_or([NONE; 4], |i| [i.left, i.top, i.right, i.bottom]),
        );
        self.color(s.tint);
        self.put([s.alpha]);
    }

    fn shape(&mut self, s: &Shape) {
        match s {
            Shape::Clear(c) => self.op(op::CLEAR, |o| o.color(*c)),
            Shape::Circle(x, y, r, p) => self.op(op::CIRCLE, |o| {
                o.put([*x, *y, *r]);
                o.paint(*p);
            }),
            Shape::Ellipse(x, y, rx, ry, p) => self.op(op::ELLIPSE, |o| {
                o.put([*x, *y, *rx, *ry]);
                o.paint(*p);
            }),
            Shape::Rect(x, y, w, h, p) => self.op(op::RECT, |o| {
                o.put([*x, *y, *w, *h]);
                o.paint(*p);
            }),
            Shape::Line(x1, y1, x2, y2, st) => self.op(op::LINE, |o| {
                o.put([*x1, *y1, *x2, *y2]);
                o.stroke(st.resolved());
            }),
            Shape::Polyline(ps, st) => self.op(op::POLYLINE, |o| {
                o.stroke(st.resolved());
                o.points(ps);
            }),
            Shape::Polygon(ps, p) => self.op(op::POLYGON, |o| {
                o.paint(*p);
                o.points(ps);
            }),
            Shape::Bezier(a, b, c, d, st) => self.op(op::BEZIER, |o| {
                o.points(&[*a, *b, *c, *d]);
                o.stroke(st.resolved());
            }),
            Shape::Arc(c, r, from, to, st) => self.op(op::ARC, |o| {
                o.put([c.x, c.y, *r, *from, *to]);
                o.stroke(st.resolved());
            }),
            Shape::Path(segs, p, rule) => self.op(op::PATH, |o| {
                o.paint(*p);
                o.put([match rule {
                    FillRule::NonZero => 0.0,
                    FillRule::EvenOdd => 1.0,
                }]);
                for s in segs {
                    o.seg(*s);
                }
            }),
            Shape::Text(l) => self.op(op::TEXT, |o| o.text(l)),
            Shape::Image(s) => self.op(op::IMAGE, |o| o.image(s)),
            Shape::Group(inner, t) => {
                self.op(op::GROUP, |o| {
                    o.put([t.x, t.y, t.rotate, t.scale_x, t.scale_y]);
                });
                self.shapes(inner);
                self.op(op::GROUP_END, |_| {});
            }
            Shape::Clip(r, inner) => {
                self.op(op::CLIP, |o| o.put([r.x, r.y, r.w, r.h]));
                self.shapes(inner);
                self.op(op::CLIP_END, |_| {});
            }
            Shape::Ime(p) => self.op(op::IME, |o| o.put([p.x, p.y])),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_operation_holds_its_number_and_the_count_of_its_values() {
        let red = Color::rgb(1.0, 0.0, 0.0);
        let fill = Paint {
            fill: Some(red),
            stroke: None,
        };
        let shapes = [
            Shape::Clip(
                yomi_sketch::gfx::Rect {
                    x: 1.0,
                    y: 2.0,
                    w: 3.0,
                    h: 4.0,
                },
                vec![Shape::Circle(5.0, 6.0, 7.0, fill)],
            ),
            Shape::Text(Label::new("a", 0.0, 0.0, 14.0)),
            Shape::Text(Label::new("a", 0.0, 9.0, 14.0)),
        ];
        let out = Shapes::new(&shapes);
        assert_eq!(out.data[..6], [15.0, 4.0, 1.0, 2.0, 3.0, 4.0]);
        assert_eq!(
            out.data[6..15],
            [2.0, 14.0, 5.0, 6.0, 7.0, 1.0, 0.0, 0.0, 1.0]
        );
        assert!(out.data[15..22].iter().all(|v| v.is_nan()));
        assert_eq!(out.data[22..24], [16.0, 0.0]);
        assert_eq!(out.strings, ["a"]);
        let (mut at, mut ops) = (0, Vec::new());
        while at < out.data.len() {
            ops.push(out.data[at]);
            at += 2 + out.data[at + 1] as usize;
        }
        assert_eq!(
            (at, ops),
            (out.data.len(), vec![15.0, 2.0, 16.0, 11.0, 11.0])
        );
    }

    // @spec: wasm-shapes.color-and-stroke wasm-shapes.path
    #[test]
    fn a_paint_is_eleven_numbers_and_a_path_lists_its_segments_by_kind() {
        let stroke = Stroke {
            color: Color::rgb(0.0, 1.0, 0.0),
            width: 3.0,
            cap: Cap::Square,
            join: Join::Bevel,
        };
        let paint = Paint {
            fill: Some(Color::rgb(1.0, 0.0, 0.0)),
            stroke: Some(stroke),
        };
        let p = |x, y| Point { x, y };
        let segs = vec![
            Seg::MoveTo(p(1.0, 2.0)),
            Seg::LineTo(p(3.0, 4.0)),
            Seg::QuadTo(p(5.0, 6.0), p(7.0, 8.0)),
            Seg::CubicTo(p(9.0, 10.0), p(11.0, 12.0), p(13.0, 14.0)),
            Seg::ArcTo(p(15.0, 16.0), 17.0, 0.5, 1.5),
            Seg::Close,
        ];
        let out = Shapes::new(&[Shape::Path(segs, paint, FillRule::EvenOdd)]);
        let values = &out.data[2..];
        // The fill, then the line: its color, width, end and corner
        assert_eq!(values[..4], [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(values[4..11], [0.0, 1.0, 0.0, 1.0, 3.0, 2.0, 2.0]);
        assert_eq!(values[11], 1.0);
        assert_eq!(
            values[12..],
            [
                0.0, 1.0, 2.0, // MoveTo
                1.0, 3.0, 4.0, // LineTo
                2.0, 5.0, 6.0, 7.0, 8.0, // QuadTo
                3.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, // CubicTo
                4.0, 15.0, 16.0, 17.0, 0.5, 1.5, // ArcTo
                5.0, // Close
            ]
        );
    }

    // @spec: wasm-shapes.unset-paint
    #[test]
    fn what_is_not_specified_gets_the_default_look() {
        let unset = Shapes::new(&[
            Shape::Rect(0.0, 0.0, 1.0, 1.0, Paint::UNSET),
            Shape::Line(0.0, 0.0, 1.0, 1.0, Stroke::UNSET),
        ]);
        assert_eq!(unset.data[6..10], [1.0; 4]);
        assert_eq!(unset.data[17 + 2 + 4..][..5], [1.0; 5]);
        let text = Shapes::new(&[Shape::Text(Label::new("a", 0.0, 0.0, 14.0))]);
        assert_eq!(text.data[2 + 5..][..4], [1.0; 4]);
    }
}
