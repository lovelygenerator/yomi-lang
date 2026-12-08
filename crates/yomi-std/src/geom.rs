//! The `geom` package: 2D `float` vectors and axis-aligned rectangles (query commands only; `spec/packages/geom.md`).
//!
//! Square roots and trigonometric functions use `libm`, like `math`, so results are the same on every platform.
//! Rectangles are half-open: they contain `x <= px < x + w` and `y <= py < y + h`.

use yomi_core::{BinaryOp, CommandError, Ctx, Package, PackageReg, UnaryOp, Value, YomiType};

/// A vector or point (`geom::Vec2`).
#[derive(Debug, Clone, Copy, PartialEq, YomiType)]
#[yomi(namespace = "geom")]
pub struct Vec2 {
    /// The x component.
    pub x: f64,
    /// The y component.
    pub y: f64,
}

/// An axis-aligned rectangle (`geom::Rect`): the top-left corner and the size.
#[derive(Debug, Clone, Copy, PartialEq, YomiType)]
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

/// The `geom` package.
pub struct Geom;

fn v(x: f64, y: f64) -> Vec2 {
    Vec2 { x, y }
}

fn sub(a: Vec2, b: Vec2) -> Vec2 {
    v(a.x - b.x, a.y - b.y)
}

fn len(a: Vec2) -> f64 {
    libm::hypot(a.x, a.y)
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
    })
    .doc("足し算");
    reg.binary_op(BinaryOp::Sub, |_: &Ctx<Geom>, a: Vec2, b: Vec2| sub(a, b))
        .doc("引き算");
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geom>, a: Vec2, k: f64| {
        v(a.x * k, a.y * k)
    })
    .doc("k 倍");
    reg.binary_op(BinaryOp::Mul, |_: &Ctx<Geom>, k: f64, a: Vec2| {
        v(a.x * k, a.y * k)
    })
    .doc("k 倍");
    reg.binary_op(BinaryOp::Div, |_: &Ctx<Geom>, a: Vec2, k: f64| {
        if k == 0.0 {
            Err(CommandError::division_by_zero())
        } else {
            Ok(v(a.x / k, a.y / k))
        }
    })
    .doc("1 / k 倍（k が 0.0 なら実行時エラー）");
    reg.unary_op(UnaryOp::Neg, |_: &Ctx<Geom>, a: Vec2| v(-a.x, -a.y))
        .doc("向きを逆にしたもの");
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
        register_operators(reg);
        reg.query("geom::dot", |_: &Ctx<Geom>, a: Vec2, b: Vec2| {
            a.x * b.x + a.y * b.y
        })
        .doc("内積")
        .param_names(&["a", "b"]);
        reg.query("geom::cross", |_: &Ctx<Geom>, a: Vec2, b: Vec2| {
            a.x * b.y - a.y * b.x
        })
        .doc("外積の z 成分")
        .param_names(&["a", "b"]);
        reg.query("geom::len", |_: &Ctx<Geom>, a: Vec2| len(a))
            .doc("長さ")
            .param_names(&["a"]);
        reg.query("geom::dist", |_: &Ctx<Geom>, a: Vec2, b: Vec2| {
            len(sub(b, a))
        })
        .doc("2 点の距離")
        .param_names(&["a", "b"]);
        reg.query("geom::normalize", |_: &Ctx<Geom>, a: Vec2| {
            let l = len(a);
            if l == 0.0 {
                v(0.0, 0.0)
            } else {
                v(a.x / l, a.y / l)
            }
        })
        .doc("長さ 1 にしたもの（長さが 0 なら (0, 0)）")
        .param_names(&["a"]);
        reg.query("geom::lerp", |_: &Ctx<Geom>, a: Vec2, b: Vec2, t: f64| {
            v(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
        })
        .doc("a + (b - a) * t")
        .param_names(&["a", "b", "t"]);
        reg.query("geom::rotate", |_: &Ctx<Geom>, a: Vec2, angle: f64| {
            let (s, c) = (libm::sin(angle), libm::cos(angle));
            v(a.x * c - a.y * s, a.x * s + a.y * c)
        })
        .doc("angle（ラジアン）だけ回したもの")
        .param_names(&["a", "angle"]);
        reg.query("geom::angle", |_: &Ctx<Geom>, a: Vec2| {
            libm::atan2(a.y, a.x)
        })
        .doc("atan2(a.y, a.x)")
        .param_names(&["a"]);
        reg.query("geom::contains", |_: &Ctx<Geom>, r: Rect, p: Vec2| {
            let r = checked("geom::contains", r)?;
            Ok::<_, CommandError>(r.x <= p.x && p.x < r.x + r.w && r.y <= p.y && p.y < r.y + r.h)
        })
        .doc("r が点 p を含むか")
        .param_names(&["r", "p"]);
        reg.query("geom::intersects", |_: &Ctx<Geom>, a: Rect, b: Rect| {
            let cmd = "geom::intersects";
            Ok::<_, CommandError>(intersects(checked(cmd, a)?, checked(cmd, b)?))
        })
        .doc("重なるか")
        .param_names(&["a", "b"]);
        reg.query("geom::intersection", |_: &Ctx<Geom>, a: Rect, b: Rect| {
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
        .doc("重なる部分（重ならなければ None）")
        .param_names(&["a", "b"]);
        reg.query("geom::union", |_: &Ctx<Geom>, a: Rect, b: Rect| {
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
        .doc("両方を囲む最小の矩形")
        .param_names(&["a", "b"]);
        reg.query("geom::center", |_: &Ctx<Geom>, r: Rect| {
            let r = checked("geom::center", r)?;
            Ok::<_, CommandError>(v(r.x + r.w / 2.0, r.y + r.h / 2.0))
        })
        .doc("中心")
        .param_names(&["r"]);
    }
}
