//! A `ui::pan`: where what is inside it is seen, and its shapes in that place and size.

use yomi_sketch::gfx::{Label, Paint, Point, Rect, Shape, Sprite, Stroke, Transform};

use crate::input::UiState;
use crate::layout::Laid;
use crate::node::Kind;
use crate::style::UiHost;

/// How the inside of a part is moved and scaled: a point `p` is seen at `p * zoom + by`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct View {
    pub zoom: f64,
    pub by: Point,
}

impl View {
    pub fn rect(&self, r: Rect) -> Rect {
        let at = self.point(Point { x: r.x, y: r.y });
        Rect {
            x: at.x,
            y: at.y,
            w: r.w * self.zoom,
            h: r.h * self.zoom,
        }
    }

    pub fn point(&self, p: Point) -> Point {
        Point {
            x: p.x * self.zoom + self.by.x,
            y: p.y * self.zoom + self.by.y,
        }
    }

    /// The shape as it is seen, without a `Group`, so that a host need not scale one.
    pub fn shape(&self, shape: Shape, host: &dyn UiHost, out: &mut Vec<Shape>) {
        let k = self.zoom;
        let stroke = |s: Stroke| Stroke {
            width: s.width * k,
            ..s
        };
        let paint = |p: Paint| Paint {
            stroke: p.stroke.map(stroke),
            ..p
        };
        let points = |ps: Vec<Point>| ps.into_iter().map(|p| self.point(p)).collect();
        out.push(match shape {
            Shape::Rect(x, y, w, h, p) => {
                let r = self.rect(Rect { x, y, w, h });
                Shape::Rect(r.x, r.y, r.w, r.h, paint(p))
            }
            Shape::Text(l) => {
                let at = self.point(Point { x: l.x, y: l.y });
                Shape::Text(Label {
                    x: at.x,
                    y: at.y,
                    size: l.size * k,
                    max_width: l.max_width.map(|w| w * k),
                    ..l
                })
            }
            Shape::Image(s) => {
                // The borders of nine slices are in the pixels of the image, so they do not grow with it
                let size = host.image_size(&s.name);
                let size = size.filter(|_| s.slice.is_some() && k != 1.0);
                let images = size.map_or_else(|| vec![s.clone()], |size| s.pieces(size));
                out.extend(images.into_iter().map(|s| Shape::Image(self.image(s))));
                return;
            }
            Shape::Polyline(ps, s) => Shape::Polyline(points(ps), stroke(s)),
            Shape::Polygon(ps, p) => Shape::Polygon(points(ps), paint(p)),
            Shape::Clip(r, inside) => {
                let mut seen = Vec::new();
                for s in inside {
                    self.shape(s, host, &mut seen);
                }
                Shape::Clip(self.rect(r), seen)
            }
            // What the script gave to a `ui::canvas`
            Shape::Group(inside, t) => {
                let at = self.point(Point { x: t.x, y: t.y });
                let to = Transform {
                    x: at.x,
                    y: at.y,
                    scale_x: t.scale_x * k,
                    scale_y: t.scale_y * k,
                    ..t
                };
                Shape::Group(inside, to)
            }
            other => {
                let to = Transform {
                    x: self.by.x,
                    y: self.by.y,
                    scale_x: k,
                    scale_y: k,
                    ..Transform::IDENTITY
                };
                Shape::Group(vec![other], to)
            }
        });
    }

    fn image(&self, s: Sprite) -> Sprite {
        let at = self.point(Point { x: s.x, y: s.y });
        Sprite {
            x: at.x,
            y: at.y,
            w: s.w.map(|w| w * self.zoom),
            h: s.h.map(|h| h * self.zoom),
            ..s
        }
    }
}

/// The scale of a pan.
pub(crate) fn zoom(kind: &Kind) -> f64 {
    match kind {
        Kind::Pan(zoom, ..) => *zoom,
        _ => 1.0,
    }
}

impl Laid {
    pub(crate) fn is_pan(&self, id: &str) -> bool {
        self.find(id)
            .is_some_and(|i| matches!(self.parts[i].kind, Kind::Pan(..)))
    }

    /// How much of what is inside a pan is seen, in its own pixels, and whether there is more in each direction.
    fn window(&self, at: usize) -> (Point, Point) {
        let p = &self.parts[at];
        let k = zoom(&p.kind);
        let seen = Point {
            x: p.rect.w / k,
            y: p.rect.h / k,
        };
        let more = Point {
            x: p.content_width - seen.x,
            y: p.content_height - seen.y,
        };
        (seen, more)
    }

    /// Whether a pan has more inside than is seen.
    pub(crate) fn can_move(&self, at: usize) -> bool {
        let (_, more) = self.window(at);
        matches!(self.parts[at].kind, Kind::Pan(..)) && (more.x > 0.0 || more.y > 0.0)
    }

    /// The point inside a pan that is in the middle of it.
    pub(crate) fn center(&self, at: usize, state: &UiState) -> Point {
        let id = self.parts[at].id.as_deref();
        self.held(at, id.and_then(|id| state.center(id)))
    }

    /// The point nearest to `wanted` that can be in the middle of a pan, with nothing but the inside in sight (`None`: that
    /// of the top-left corner).
    pub(crate) fn held(&self, at: usize, wanted: Option<Point>) -> Point {
        let (seen, more) = self.window(at);
        let held = |wanted: Option<f64>, seen: f64, more: f64| {
            let first = seen / 2.0;
            if more <= 0.0 {
                first + more / 2.0
            } else {
                wanted.unwrap_or(first).clamp(first, first + more)
            }
        };
        Point {
            x: held(wanted.map(|p| p.x), seen.x, more.x),
            y: held(wanted.map(|p| p.y), seen.y, more.y),
        }
    }

    /// How the inside of a pan is seen: from the places of the layout to those of what is around the pan.
    pub(crate) fn view(&self, at: usize, state: &UiState) -> View {
        let p = &self.parts[at];
        let k = zoom(&p.kind);
        let center = self.center(at, state);
        View {
            zoom: k,
            by: Point {
                x: p.rect.x + p.rect.w / 2.0 - (p.rect.x + center.x) * k,
                y: p.rect.y + p.rect.h / 2.0 - (p.rect.y + center.y) * k,
            },
        }
    }

    /// The scale that the parts inside `at` are seen in.
    pub(crate) fn zoom_in(&self, at: usize) -> f64 {
        self.zoom_of(at) * zoom(&self.parts[at].kind)
    }

    /// The scale that a part is seen in.
    pub(crate) fn zoom_of(&self, at: usize) -> f64 {
        let around = std::iter::successors(self.parts[at].scroll, |s| self.parts[*s].scroll);
        around.map(|s| zoom(&self.parts[s].kind)).product()
    }

    /// A point of the screen among the places of [`Laid::local`] of the part.
    pub(crate) fn to_local(&self, at: usize, state: &UiState, p: Point) -> Point {
        let (seen, own, k) = (
            self.scrolled(at, state),
            self.local(at, state),
            self.zoom_of(at),
        );
        Point {
            x: own.x + (p.x - seen.x) / k,
            y: own.y + (p.y - seen.y) / k,
        }
    }
}
