//! The `geom` package: 2D `float` vectors, axis-aligned rectangles, affine transforms and curves, and their `fixed`
//! versions with an angle type (query commands only; `spec/packages/geom.md`).
//!
//! Square roots and trigonometric functions use `libm`, like `math`, so results are the same on every platform.
//! Rectangles are half-open: they contain `x <= px < x + w` and `y <= py < y + h`.

use crate::prelude::*;

use yomi_core::{BinaryOp, CommandError, Ctx, Package, PackageReg, UnaryOp, Value, YomiType};

mod fx;

pub use fx::{Angle, FxAffine, FxRect, FxVec2, STEPS_PER_TURN};

/// A vector or point (`geom::Vec2`).
#[derive(Debug, Clone, Copy, PartialEq, YomiType, serde::Serialize, serde::Deserialize)]
#[yomi(namespace = "geom")]
pub struct Vec2 {
    /// The x component.
    pub x: f64,
    /// The y component.
    pub y: f64,
}

/// An axis-aligned rectangle (`geom::Rect`): the top-left corner and the size.
#[derive(Debug, Clone, Copy, PartialEq, YomiType, serde::Serialize, serde::Deserialize)]
#[yomi(namespace = "geom")]
pub struct Rect {
    /// The left edge.
    pub x: f64,
    /// The top edge.
    pub y: f64,
    /// The width (not negative).
    pub w: f64,
    /// The height (not negative).
    pub h: f64,
}

/// A 2D affine transform (`geom::Affine`): it moves `(x, y)` to `(a·x + c·y + tx, b·x + d·y + ty)` (the order of CSS's
/// `matrix(a, b, c, d, tx, ty)`).
#[derive(Debug, Clone, Copy, PartialEq, YomiType, serde::Serialize, serde::Deserialize)]
#[yomi(namespace = "geom")]
pub struct Affine {
    /// The x of the image of the x axis.
    pub a: f64,
    /// The y of the image of the x axis.
    pub b: f64,
    /// The x of the image of the y axis.
    pub c: f64,
    /// The y of the image of the y axis.
    pub d: f64,
    /// The x of the translation.
    pub tx: f64,
    /// The y of the translation.
    pub ty: f64,
}

impl Affine {
    const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        tx: 0.0,
        ty: 0.0,
    };

    /// `self * m`: `m` first, then `self`.
    fn then_after(self, m: Affine) -> Affine {
        Affine {
            a: self.a * m.a + self.c * m.b,
            b: self.b * m.a + self.d * m.b,
            c: self.a * m.c + self.c * m.d,
            d: self.b * m.c + self.d * m.d,
            tx: self.a * m.tx + self.c * m.ty + self.tx,
            ty: self.b * m.tx + self.d * m.ty + self.ty,
        }
    }

    fn translation(p: Vec2) -> Affine {
        Affine {
            tx: p.x,
            ty: p.y,
            ..Affine::IDENTITY
        }
    }

    fn point(self, p: Vec2) -> Vec2 {
        v(
            self.a * p.x + self.c * p.y + self.tx,
            self.b * p.x + self.d * p.y + self.ty,
        )
    }

    fn vector(self, p: Vec2) -> Vec2 {
        v(self.a * p.x + self.c * p.y, self.b * p.x + self.d * p.y)
    }
}

/// The `geom` package.
pub struct Geom;

/// The angle equal to `a` in (−π, π].
fn wrap_angle(a: f64) -> f64 {
    let r = libm::remainder(a, core::f64::consts::TAU);
    if r <= -core::f64::consts::PI {
        r + core::f64::consts::TAU
    } else {
        r
    }
}

/// The point of the cubic Bézier curve at `t`, or its derivative.
fn bezier(p: [Vec2; 4], t: f64, tangent: bool) -> Vec2 {
    let u = 1.0 - t;
    let w = if tangent {
        [
            -3.0 * u * u,
            3.0 * u * u - 6.0 * u * t,
            6.0 * u * t - 3.0 * t * t,
            3.0 * t * t,
        ]
    } else {
        [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t]
    };
    bezier_sum(p, w)
}

/// The uniform Catmull-Rom spline through `points` at `t` (0 at the first point, 1 at the second, …), or its
/// derivative.
fn spline(cmd: &'static str, points: &[Vec2], t: f64, tangent: bool) -> Result<Vec2, CommandError> {
    let n = points.len();
    if n < 2 {
        return Err(CommandError::with_code(
            "geom.too_few_points",
            [("command", cmd.into()), ("len", (n as i64).into())],
        ));
    }
    let last = (n - 1) as f64;
    let t = t.clamp(0.0, last);
    let i = (t.floor() as usize).min(n - 2);
    let s = t - i as f64;
    let at = |k: isize| points[k.clamp(0, n as isize - 1) as usize];
    let i = i as isize;
    let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
    // 0.5 × (2·p1 + (−p0 + p2)·s + (2·p0 − 5·p1 + 4·p2 − p3)·s² + (−p0 + 3·p1 − 3·p2 + p3)·s³)
    let w = if tangent {
        [
            0.5 * (-1.0 + 4.0 * s - 3.0 * s * s),
            0.5 * (-10.0 * s + 9.0 * s * s),
            0.5 * (1.0 + 8.0 * s - 9.0 * s * s),
            0.5 * (-2.0 * s + 3.0 * s * s),
        ]
    } else {
        let (s2, s3) = (s * s, s * s * s);
        [
            0.5 * (-s + 2.0 * s2 - s3),
            0.5 * (2.0 - 5.0 * s2 + 3.0 * s3),
            0.5 * (s + 4.0 * s2 - 3.0 * s3),
            0.5 * (-s2 + s3),
        ]
    };
    let p = [p0, p1, p2, p3];
    Ok(bezier_sum(p, w))
}

fn bezier_sum(p: [Vec2; 4], w: [f64; 4]) -> Vec2 {
    v(
        p.iter().zip(w).map(|(q, k)| q.x * k).sum(),
        p.iter().zip(w).map(|(q, k)| q.y * k).sum(),
    )
}

fn v(x: f64, y: f64) -> Vec2 {
    Vec2 { x, y }
}

fn sub(a: Vec2, b: Vec2) -> Vec2 {
    v(a.x - b.x, a.y - b.y)
}

fn len(a: Vec2) -> f64 {
    libm::hypot(a.x, a.y)
}

/// The unit vector of a finite vector whose length is out of the range of `float`: of the one half as long.
#[cold]
fn unit_of_huge(a: Vec2) -> Vec2 {
    let half = v(a.x / 2.0, a.y / 2.0);
    let l = len(half);
    v(half.x / l, half.y / l)
}

fn checked(cmd: &'static str, r: Rect) -> Result<Rect, CommandError> {
    if r.w < 0.0 || r.h < 0.0 {
        return Err(CommandError::with_code(
            "geom.negative_size",
            [
                ("command", cmd.into()),
                ("w", Value::Float(r.w).to_text().into()),
                ("h", Value::Float(r.h).to_text().into()),
            ],
        ));
    }
    Ok(r)
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.w > 0.0
        && a.h > 0.0
        && b.w > 0.0
        && b.h > 0.0
        && a.x < b.x + b.w
        && b.x < a.x + a.w
        && a.y < b.y + b.h
        && b.y < a.y + a.h
}

/// The operators of `Vec2` (componentwise).
fn register_operators(reg: &mut PackageReg<'_, Geom>) {
    reg.binary_op(BinaryOp::Add, |_: &Ctx<Geom>, a: Vec2, b: Vec2| {
        v(a.x + b.x, a.y + b.y)
    });
    reg.binary_op(BinaryOp::Sub, |_: &Ctx<Geom>, a: Vec2, b: Vec2| sub(a, b));
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geom>, a: Vec2, k: f64| {
        v(a.x * k, a.y * k)
    });
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geom>, k: f64, a: Vec2| {
        v(a.x * k, a.y * k)
    });
    reg.binary_op(BinaryOp::Div, |_: &Ctx<Geom>, a: Vec2, k: f64| {
        if k == 0.0 {
            Err(CommandError::division_by_zero())
        } else {
            Ok(v(a.x / k, a.y / k))
        }
    });
    reg.unary_op(UnaryOp::Neg, |_: &Ctx<Geom>, a: Vec2| v(-a.x, -a.y));
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geom>, m1: Affine, m2: Affine| {
        m1.then_after(m2)
    });
}

/// The angles, transforms and curves.
fn register_transforms(reg: &mut PackageReg<'_, Geom>) {
    reg.query_const("geom::wrap_angle", |a: f64| wrap_angle(a))
        .param_names(&["a"]);
    reg.query_const("geom::lerp_angle", |a: f64, b: f64, x: f64| {
        a + wrap_angle(b - a) * x
    })
    .param_names(&["a", "b", "x"]);
    reg.query_const("geom::identity", || Affine::IDENTITY);
    reg.query_const("geom::translation", |p: Vec2| Affine::translation(p))
        .param_names(&["v"]);
    reg.query_const("geom::rotation", |angle: f64| {
        let (s, c) = (libm::sin(angle), libm::cos(angle));
        Affine {
            a: c,
            b: s,
            c: -s,
            d: c,
            tx: 0.0,
            ty: 0.0,
        }
    })
    .param_names(&["angle"]);
    reg.query_const("geom::scaling", |s: Vec2| Affine {
        a: s.x,
        d: s.y,
        ..Affine::IDENTITY
    })
    .param_names(&["s"]);
    reg.query_const("geom::around", |m: Affine, pivot: Vec2| {
        Affine::translation(pivot)
            .then_after(m)
            .then_after(Affine::translation(v(-pivot.x, -pivot.y)))
    })
    .param_names(&["m", "pivot"]);
    reg.query_const("geom::apply", |m: Affine, p: Vec2| m.point(p))
        .param_names(&["m", "p"]);
    reg.query_const("geom::apply_vector", |m: Affine, p: Vec2| m.vector(p))
        .param_names(&["m", "v"]);
    reg.query_const("geom::apply_rect", |m: Affine, r: Rect| {
        let r = checked("geom::apply_rect", r)?;
        let corners = [
            m.point(v(r.x, r.y)),
            m.point(v(r.x + r.w, r.y)),
            m.point(v(r.x, r.y + r.h)),
            m.point(v(r.x + r.w, r.y + r.h)),
        ];
        let (x0, x1) = corners
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p.x), hi.max(p.x))
            });
        let (y0, y1) = corners
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p.y), hi.max(p.y))
            });
        Ok::<_, CommandError>(Rect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        })
    })
    .param_names(&["m", "r"]);
    reg.query_const("geom::determinant", |m: Affine| m.a * m.d - m.b * m.c)
        .param_names(&["m"]);
    reg.query_const("geom::invert", |m: Affine| {
        let det = m.a * m.d - m.b * m.c;
        (det != 0.0).then_some(Affine {
            a: m.d / det,
            b: -m.b / det,
            c: -m.c / det,
            d: m.a / det,
            tx: (m.c * m.ty - m.d * m.tx) / det,
            ty: (m.b * m.tx - m.a * m.ty) / det,
        })
    })
    .param_names(&["m"]);
    reg.query_const(
        "geom::bezier_at",
        |p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f64| bezier([p0, p1, p2, p3], t, false),
    )
    .param_names(&["p0", "p1", "p2", "p3", "t"]);
    reg.query_const(
        "geom::bezier_tangent",
        |p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f64| bezier([p0, p1, p2, p3], t, true),
    )
    .param_names(&["p0", "p1", "p2", "p3", "t"]);
    reg.query_const("geom::spline_at", |points: Vec<Vec2>, t: f64| {
        spline("geom::spline_at", &points, t, false)
    })
    .param_names(&["points", "t"]);
    reg.query_const("geom::spline_tangent", |points: Vec<Vec2>, t: f64| {
        spline("geom::spline_tangent", &points, t, true)
    })
    .param_names(&["points", "t"]);
}

impl Package for Geom {
    const NAME: &'static str = "geom";
    const STD: bool = true;
    const RULES_VERSION: u32 = 1;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Vec2>();
        reg.ty::<Rect>();
        reg.ty::<Affine>();
        reg.ty::<FxVec2>();
        reg.ty::<FxRect>();
        reg.ty::<Angle>();
        reg.ty::<FxAffine>();
        register_operators(reg);
        fx::register_operators(reg);
        register_transforms(reg);
        fx::register_queries(reg);
        reg.source(include_str!("geom.yomi"));
        reg.query_const("geom::dot", |a: Vec2, b: Vec2| a.x * b.x + a.y * b.y)
            .param_names(&["a", "b"]);
        reg.query_const("geom::cross", |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x)
            .param_names(&["a", "b"]);
        reg.query_const("geom::len", |a: Vec2| len(a))
            .param_names(&["a"]);
        reg.query_const("geom::dist", |a: Vec2, b: Vec2| len(sub(b, a)))
            .param_names(&["a", "b"]);
        reg.query_const("geom::len_sq", |a: Vec2| a.x * a.x + a.y * a.y)
            .param_names(&["a"]);
        reg.query_const("geom::dist_sq", |a: Vec2, b: Vec2| {
            let d = sub(b, a);
            d.x * d.x + d.y * d.y
        })
        .param_names(&["a", "b"]);
        reg.query_const(
            "geom::move_towards",
            |a: Vec2, target: Vec2, max_dist: f64| {
                let d = sub(target, a);
                let l = len(d);
                if max_dist <= 0.0 {
                    a
                } else if l <= max_dist {
                    target
                } else if l.is_infinite() && d.x.is_finite() && d.y.is_finite() {
                    let u = unit_of_huge(d);
                    v(a.x + u.x * max_dist, a.y + u.y * max_dist)
                } else {
                    let k = max_dist / l;
                    v(a.x + d.x * k, a.y + d.y * k)
                }
            },
        )
        .param_names(&["a", "target", "max_dist"]);
        reg.query_const("geom::normalize", |a: Vec2| {
            let l = len(a);
            if l == 0.0 {
                v(0.0, 0.0)
            } else if l.is_infinite() {
                unit_of_huge(a)
            } else {
                v(a.x / l, a.y / l)
            }
        })
        .param_names(&["a"]);
        reg.query_const("geom::rotate", |a: Vec2, angle: f64| {
            let (s, c) = (libm::sin(angle), libm::cos(angle));
            v(a.x * c - a.y * s, a.x * s + a.y * c)
        })
        .param_names(&["a", "angle"]);
        reg.query_const("geom::angle", |a: Vec2| libm::atan2(a.y, a.x))
            .param_names(&["a"]);
        reg.query_const("geom::contains", |r: Rect, p: Vec2| {
            let r = checked("geom::contains", r)?;
            Ok::<_, CommandError>(r.x <= p.x && p.x < r.x + r.w && r.y <= p.y && p.y < r.y + r.h)
        })
        .param_names(&["r", "p"]);
        reg.query_const("geom::intersects", |a: Rect, b: Rect| {
            let cmd = "geom::intersects";
            Ok::<_, CommandError>(intersects(checked(cmd, a)?, checked(cmd, b)?))
        })
        .param_names(&["a", "b"]);
        reg.query_const("geom::intersection", |a: Rect, b: Rect| {
            let cmd = "geom::intersection";
            let (a, b) = (checked(cmd, a)?, checked(cmd, b)?);
            Ok::<_, CommandError>(intersects(a, b).then(|| {
                let (x, y) = (a.x.max(b.x), a.y.max(b.y));
                Rect {
                    x,
                    y,
                    w: (a.x + a.w).min(b.x + b.w) - x,
                    h: (a.y + a.h).min(b.y + b.h) - y,
                }
            }))
        })
        .param_names(&["a", "b"]);
        reg.query_const("geom::union", |a: Rect, b: Rect| {
            let cmd = "geom::union";
            let (a, b) = (checked(cmd, a)?, checked(cmd, b)?);
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Ok::<_, CommandError>(Rect {
                x,
                y,
                w: (a.x + a.w).max(b.x + b.w) - x,
                h: (a.y + a.h).max(b.y + b.h) - y,
            })
        })
        .param_names(&["a", "b"]);
        reg.query_const("geom::center", |r: Rect| {
            let r = checked("geom::center", r)?;
            Ok::<_, CommandError>(v(r.x + r.w / 2.0, r.y + r.h / 2.0))
        })
        .param_names(&["r"]);
    }
}
