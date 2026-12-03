//! The `gfx` package: the types of shapes and colors and the query commands that make them (`spec/packages/gfx.md`).
//!
//! Nothing is drawn here. Scripts build a `list<gfx.Shape>` and pass it to `frame.next`; the host draws it. Coordinates
//! are logical pixels from the top-left corner (x right, y down), color components are `0.0..=1.0`, and later shapes are
//! drawn over earlier ones.

use yomi_core::{CommandError, Ctx, Package, PackageReg, YomiType};

/// A color. Each component is `0.0..=1.0` when made with the commands of `gfx`.
#[derive(Debug, Clone, Copy, PartialEq, YomiType)]
#[yomi(namespace = "gfx")]
pub struct Color {
    /// Red.
    pub r: f64,
    /// Green.
    pub g: f64,
    /// Blue.
    pub b: f64,
    /// Opacity (1.0 is opaque).
    pub a: f64,
}

/// How a line or an outline is drawn.
#[derive(Debug, Clone, Copy, PartialEq, YomiType)]
#[yomi(namespace = "gfx")]
pub struct Stroke {
    /// The color.
    pub color: Color,
    /// The width.
    pub width: f64,
    /// The ends of open lines.
    pub cap: Cap,
    /// The corners.
    pub join: Join,
}

impl Stroke {
    /// A line of the color and width with butt ends and round corners.
    pub const fn new(color: Color, width: f64) -> Stroke {
        Stroke {
            color,
            width,
            cap: Cap::Butt,
            join: Join::Round,
        }
    }
}

/// How a shape is filled and outlined. `None` draws nothing for that part.
#[derive(Debug, Clone, Copy, PartialEq, YomiType)]
#[yomi(namespace = "gfx")]
pub struct Paint {
    /// The fill color.
    pub fill: Option<Color>,
    /// The outline.
    pub stroke: Option<Stroke>,
}

/// The shape of the ends of an open outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType)]
#[yomi(namespace = "gfx")]
pub enum Cap {
    /// Ends at the end point.
    Butt,
    /// A half circle past the end point.
    Round,
    /// A half square past the end point.
    Square,
}

/// The shape of the corners of an outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType)]
#[yomi(namespace = "gfx")]
pub enum Join {
    /// A circle around the corner.
    Round,
    /// A sharp corner, cut off as with `Bevel` where it would reach out more than 4 times half the width.
    Miter,
    /// The corner cut off straight.
    Bevel,
}

/// A shape to draw.
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "gfx")]
pub enum Shape {
    /// Fills the whole drawing area with the color.
    Clear(Color),
    /// A circle: center x, center y, radius.
    Circle(f64, f64, f64, Paint),
    /// A rectangle: left x, top y, width, height.
    Rect(f64, f64, f64, f64, Paint),
    /// A line: start x, start y, end x, end y.
    Line(f64, f64, f64, f64, Stroke),
    /// Text: the string, the x and y of the anchor point, the size of the letters, color, and which point of the text's
    /// box is placed at (x, y).
    Text(String, f64, f64, f64, Color, Anchor),
    /// An image: its name, the left and top, the width and height (`None` for the image's own size), and opacity.
    Image(String, f64, f64, Option<f64>, Option<f64>, f64),
    /// Shapes drawn with a transform (in list order, as one shape).
    Group(Vec<Shape>, Transform),
    /// A closed polygon through the points.
    Polygon(Vec<Point>, Paint),
    /// An open line through the points.
    Polyline(Vec<Point>, Stroke),
    /// A cubic Bézier curve: start, first control point, second control point, end.
    Bezier(Point, Point, Point, Point, Stroke),
    /// An ellipse: center x, center y, horizontal radius, vertical radius.
    Ellipse(f64, f64, f64, f64, Paint),
    /// An arc of a circle: center, radius, start angle, end angle (radians, clockwise on the screen from the right).
    Arc(Point, f64, f64, f64, Stroke),
    /// Outlines made of segments, filled by the rule.
    Path(Vec<Seg>, Paint, FillRule),
}

/// One segment of a path. Each moves the current point to its last point.
#[derive(Debug, Clone, Copy, PartialEq, YomiType)]
#[yomi(namespace = "gfx")]
pub enum Seg {
    /// Starts a new outline at the point.
    MoveTo(Point),
    /// A straight line to the point.
    LineTo(Point),
    /// A quadratic Bézier curve: control point, end.
    QuadTo(Point, Point),
    /// A cubic Bézier curve: first control point, second control point, end.
    CubicTo(Point, Point, Point),
    /// An arc of a circle: center, radius, start angle, end angle (radians, clockwise on the screen from the right). A straight
    /// line joins the current point to the start of the arc.
    ArcTo(Point, f64, f64, f64),
    /// Closes the outline with a straight line back to its start (the current point goes back there too).
    Close,
}

/// Which points of a path are inside, where outlines overlap or cross.
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType)]
#[yomi(namespace = "gfx")]
pub enum FillRule {
    /// Inside where the outlines wind around the point a number of times other than zero (an outline drawn the other way
    /// cuts a hole).
    NonZero,
    /// Inside where a ray from the point crosses the outlines an odd number of times (overlaps are holes).
    EvenOdd,
}

/// A point on the canvas (logical pixels from the top-left corner, y down).
#[derive(Debug, Clone, Copy, PartialEq, YomiType)]
#[yomi(namespace = "gfx")]
pub struct Point {
    /// Right from the left edge.
    pub x: f64,
    /// Down from the top edge.
    pub y: f64,
}

/// A transform of a group: scale, then rotate, then move. Angles are radians, clockwise on the screen.
#[derive(Debug, Clone, Copy, PartialEq, YomiType)]
#[yomi(namespace = "gfx")]
pub struct Transform {
    /// Moves right.
    pub x: f64,
    /// Moves down.
    pub y: f64,
    /// Rotation in radians (clockwise on the screen, since y is down).
    pub rotate: f64,
    /// Horizontal scale.
    pub scale_x: f64,
    /// Vertical scale.
    pub scale_y: f64,
}

impl Transform {
    /// The transform that changes nothing.
    pub const IDENTITY: Transform = Transform {
        x: 0.0,
        y: 0.0,
        rotate: 0.0,
        scale_x: 1.0,
        scale_y: 1.0,
    };
}

/// Which point of a text's box is placed at its (x, y).
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType)]
#[yomi(namespace = "gfx")]
pub enum Anchor {
    /// The top-left corner.
    TopLeft,
    /// The middle of the top edge.
    Top,
    /// The top-right corner.
    TopRight,
    /// The middle of the left edge.
    Left,
    /// The center.
    Center,
    /// The middle of the right edge.
    Right,
    /// The bottom-left corner.
    BottomLeft,
    /// The middle of the bottom edge.
    Bottom,
    /// The bottom-right corner.
    BottomRight,
}

impl Anchor {
    /// The anchor as a fraction of the box from its center, x right and y up (`TopLeft` is `(-0.5, 0.5)`).
    pub fn offset(self) -> (f64, f64) {
        let x = match self {
            Anchor::TopLeft | Anchor::Left | Anchor::BottomLeft => -0.5,
            Anchor::Top | Anchor::Center | Anchor::Bottom => 0.0,
            Anchor::TopRight | Anchor::Right | Anchor::BottomRight => 0.5,
        };
        let y = match self {
            Anchor::TopLeft | Anchor::Top | Anchor::TopRight => 0.5,
            Anchor::Left | Anchor::Center | Anchor::Right => 0.0,
            Anchor::BottomLeft | Anchor::Bottom | Anchor::BottomRight => -0.5,
        };
        (x, y)
    }
}

/// The `gfx` package. It has no state; all commands are queries, so they can be called inside `fn`.
pub struct Gfx;

fn out_of_range(command: &str, arg: &str, value: f64) -> CommandError {
    CommandError::with_code(
        "gfx.color_out_of_range",
        [
            ("command", command.into()),
            ("arg", arg.into()),
            ("value", value.to_string().into()),
        ],
    )
}

fn unit(command: &str, arg: &str, value: f64) -> Result<f64, CommandError> {
    if (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(out_of_range(command, arg, value))
    }
}

fn byte(command: &str, arg: &str, value: i64) -> Result<f64, CommandError> {
    if (0..=255).contains(&value) {
        Ok(value as f64 / 255.0)
    } else {
        Err(out_of_range(command, arg, value as f64))
    }
}

fn size(command: &str, arg: &str, value: f64) -> Result<f64, CommandError> {
    if value >= 0.0 {
        Ok(value)
    } else {
        Err(CommandError::with_code(
            "gfx.negative_size",
            [
                ("command", command.into()),
                ("arg", arg.into()),
                ("value", value.to_string().into()),
            ],
        ))
    }
}

fn path(
    command: &str,
    segs: Vec<Seg>,
    paint: Paint,
    rule: FillRule,
) -> Result<Shape, CommandError> {
    match segs.first() {
        None | Some(Seg::MoveTo(_)) => Ok(Shape::Path(segs, paint, rule)),
        Some(_) => Err(CommandError::with_code(
            "gfx.path_without_start",
            [("command", command.into())],
        )),
    }
}

fn enough(command: &str, points: &[Point], min: usize) -> Result<(), CommandError> {
    if points.len() >= min {
        Ok(())
    } else {
        Err(CommandError::with_code(
            "gfx.too_few_points",
            [
                ("command", command.into()),
                ("count", (points.len() as i64).into()),
            ],
        ))
    }
}

fn text(
    command: &str,
    s: String,
    x: f64,
    y: f64,
    letters: f64,
    color: Color,
    anchor: Anchor,
) -> Result<Shape, CommandError> {
    Ok(Shape::Text(
        s,
        x,
        y,
        size(command, "size", letters)?,
        color,
        anchor,
    ))
}

fn rgba(command: &str, r: f64, g: f64, b: f64, a: f64) -> Result<Color, CommandError> {
    Ok(Color {
        r: unit(command, "r", r)?,
        g: unit(command, "g", g)?,
        b: unit(command, "b", b)?,
        a: unit(command, "a", a)?,
    })
}

/// Parses `#RRGGBB` or `#RRGGBBAA` (hexadecimal, either case).
pub fn parse_hex(code: &str) -> Result<Color, CommandError> {
    let invalid = || CommandError::with_code("gfx.invalid_hex", [("code", code.into())]);
    let digits = code.strip_prefix('#').ok_or_else(invalid)?;
    if !(digits.len() == 6 || digits.len() == 8) || !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let part = |i: usize| -> f64 {
        let v = u8::from_str_radix(&digits[i..i + 2], 16).expect("checked hex digits");
        f64::from(v) / 255.0
    };
    let a = if digits.len() == 8 { part(6) } else { 1.0 };
    Ok(Color {
        r: part(0),
        g: part(2),
        b: part(4),
        a,
    })
}

/// Converts hue (degrees; taken modulo 360), saturation and value to an opaque color.
pub fn hsv(h: f64, s: f64, v: f64) -> Result<Color, CommandError> {
    let s = unit("gfx.hsv", "s", s)?;
    let v = unit("gfx.hsv", "v", v)?;
    let h = h.rem_euclid(360.0) / 60.0;
    let sector = h.floor();
    let f = h - sector;
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match sector as i64 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    Ok(Color { r, g, b, a: 1.0 })
}

/// The components of a color as integers `0..=255` (red, green, blue, opacity). Each is multiplied by 255 and rounded half
/// away from zero; values outside `0.0..=1.0` (made without the commands) are clamped.
pub fn to_rgba255(c: Color) -> [i64; 4] {
    [c.r, c.g, c.b, c.a].map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as i64)
}

impl Package for Gfx {
    const NAME: &'static str = "gfx";
    const NAMESPACE: Option<&'static str> = Some("sketch");
    type State = ();
    type Persistent = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Color>()
            .ty::<Cap>()
            .ty::<Join>()
            .ty::<Stroke>()
            .ty::<Paint>()
            .ty::<Anchor>()
            .ty::<Point>()
            .ty::<Transform>()
            .ty::<Seg>()
            .ty::<FillRule>()
            .ty::<Shape>();
        reg.query("gfx.rgb", |_: &Ctx<Gfx>, r: f64, g: f64, b: f64| {
            rgba("gfx.rgb", r, g, b, 1.0)
        })
        .doc("色（不透明度 1.0。各成分は 0.0〜1.0）")
        .param_names(&["r", "g", "b"]);
        reg.query(
            "gfx.rgba",
            |_: &Ctx<Gfx>, r: f64, g: f64, b: f64, a: f64| rgba("gfx.rgba", r, g, b, a),
        )
        .doc("色（各成分は 0.0〜1.0）")
        .param_names(&["r", "g", "b", "a"]);
        reg.query("gfx.rgb255", |_: &Ctx<Gfx>, r: i64, g: i64, b: i64| {
            Ok::<_, CommandError>(Color {
                r: byte("gfx.rgb255", "r", r)?,
                g: byte("gfx.rgb255", "g", g)?,
                b: byte("gfx.rgb255", "b", b)?,
                a: 1.0,
            })
        })
        .doc("0〜255 の整数から、色（不透明度 1.0）")
        .param_names(&["r", "g", "b"]);
        reg.query(
            "gfx.rgba255",
            |_: &Ctx<Gfx>, r: i64, g: i64, b: i64, a: i64| {
                Ok::<_, CommandError>(Color {
                    r: byte("gfx.rgba255", "r", r)?,
                    g: byte("gfx.rgba255", "g", g)?,
                    b: byte("gfx.rgba255", "b", b)?,
                    a: byte("gfx.rgba255", "a", a)?,
                })
            },
        )
        .doc("0〜255 の整数から、色")
        .param_names(&["r", "g", "b", "a"]);
        reg.query("gfx.hex", |_: &Ctx<Gfx>, code: String| parse_hex(&code))
            .doc("#RRGGBB または #RRGGBBAA から、色")
            .param_names(&["code"]);
        reg.query("gfx.hsv", |_: &Ctx<Gfx>, h: f64, s: f64, v: f64| {
            hsv(h, s, v)
        })
        .doc("色相（度）・彩度・明度から、色（不透明度 1.0）")
        .param_names(&["h", "s", "v"]);
        reg.query("gfx.gray", |_: &Ctx<Gfx>, v: f64| {
            rgba("gfx.gray", v, v, v, 1.0)
        })
        .doc("灰色（rgb(v, v, v)）")
        .param_names(&["v"]);
        reg.query("gfx.with_alpha", |_: &Ctx<Gfx>, color: Color, a: f64| {
            Ok::<_, CommandError>(Color {
                a: unit("gfx.with_alpha", "a", a)?,
                ..color
            })
        })
        .doc("不透明度だけを替えた色")
        .param_names(&["color", "a"]);
        reg.query(
            "gfx.lerp_color",
            |_: &Ctx<Gfx>, from: Color, to: Color, t: f64| {
                let t = unit("gfx.lerp_color", "t", t)?;
                let mix = |a: f64, b: f64| a + (b - a) * t;
                Ok::<_, CommandError>(Color {
                    r: mix(from.r, to.r),
                    g: mix(from.g, to.g),
                    b: mix(from.b, to.b),
                    a: mix(from.a, to.a),
                })
            },
        )
        .doc("2 つの色の、成分ごとの線形補間（t は 0.0〜1.0）")
        .param_names(&["from", "to", "t"]);
        reg.query("gfx.to_rgba255", |_: &Ctx<Gfx>, color: Color| {
            to_rgba255(color).to_vec()
        })
        .doc("色を、0〜255 の整数 4 つ（赤・緑・青・不透明度）にする")
        .param_names(&["color"]);
        reg.query("gfx.to_hex", |_: &Ctx<Gfx>, color: Color| {
            let [r, g, b, a] = to_rgba255(color);
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        })
        .doc("色を、#rrggbbaa（小文字）にする")
        .param_names(&["color"]);
        reg.query("gfx.pen", |_: &Ctx<Gfx>, color: Color, width: f64| {
            Ok::<_, CommandError>(Stroke::new(color, size("gfx.pen", "width", width)?))
        })
        .doc("線の描き方（端は切りっぱなし、角は丸）")
        .param_names(&["color", "width"]);
        reg.query("gfx.fill", |_: &Ctx<Gfx>, color: Color| Paint {
            fill: Some(color),
            stroke: None,
        })
        .doc("塗るだけの Paint（輪郭なし）")
        .param_names(&["color"]);
        reg.query("gfx.stroke", |_: &Ctx<Gfx>, pen: Stroke| Paint {
            fill: None,
            stroke: Some(pen),
        })
        .doc("輪郭だけの Paint（塗らない）")
        .param_names(&["pen"]);
        reg.query(
            "gfx.fill_stroke",
            |_: &Ctx<Gfx>, fill: Color, pen: Stroke| Paint {
                fill: Some(fill),
                stroke: Some(pen),
            },
        )
        .doc("塗りと輪郭の Paint")
        .param_names(&["fill", "pen"]);
        reg.query("gfx.clear", |_: &Ctx<Gfx>, color: Color| {
            Shape::Clear(color)
        })
        .doc("描く範囲の全体を、その色で塗る")
        .param_names(&["color"]);
        reg.query(
            "gfx.circle",
            |_: &Ctx<Gfx>, x: f64, y: f64, r: f64, paint: Paint| {
                Ok::<_, CommandError>(Shape::Circle(x, y, size("gfx.circle", "r", r)?, paint))
            },
        )
        .doc("円（中心の x, y と半径）")
        .param_names(&["x", "y", "r", "paint"]);
        reg.query(
            "gfx.rect",
            |_: &Ctx<Gfx>, x: f64, y: f64, w: f64, h: f64, paint: Paint| {
                Ok::<_, CommandError>(Shape::Rect(
                    x,
                    y,
                    size("gfx.rect", "w", w)?,
                    size("gfx.rect", "h", h)?,
                    paint,
                ))
            },
        )
        .doc("長方形（左上の x, y と幅・高さ）")
        .param_names(&["x", "y", "w", "h", "paint"]);
        reg.query(
            "gfx.line",
            |_: &Ctx<Gfx>, x1: f64, y1: f64, x2: f64, y2: f64, pen: Stroke| {
                Shape::Line(x1, y1, x2, y2, pen)
            },
        )
        .doc("線（始点・終点）")
        .param_names(&["x1", "y1", "x2", "y2", "pen"]);
        reg.query(
            "gfx.text",
            |_: &Ctx<Gfx>, s: String, x: f64, y: f64, size: f64, color: Color| {
                text("gfx.text", s, x, y, size, color, Anchor::TopLeft)
            },
        )
        .doc("文字（左上を (x, y) に合わせる。size は文字の大きさ）")
        .param_names(&["s", "x", "y", "size", "color"]);
        reg.query(
            "gfx.text_at",
            |_: &Ctx<Gfx>, s: String, x: f64, y: f64, size: f64, color: Color, anchor: Anchor| {
                text("gfx.text_at", s, x, y, size, color, anchor)
            },
        )
        .doc("文字（anchor の位置を (x, y) に合わせる）")
        .param_names(&["s", "x", "y", "size", "color", "anchor"]);
        reg.query("gfx.image", |_: &Ctx<Gfx>, name: String, x: f64, y: f64| {
            Shape::Image(name, x, y, None, None, 1.0)
        })
        .doc("画像（左上を (x, y) に置く。元の大きさ）")
        .param_names(&["name", "x", "y"]);
        reg.query(
            "gfx.image_sized",
            |_: &Ctx<Gfx>, name: String, x: f64, y: f64, w: f64, h: f64| {
                Ok::<_, CommandError>(Shape::Image(
                    name,
                    x,
                    y,
                    Some(size("gfx.image_sized", "w", w)?),
                    Some(size("gfx.image_sized", "h", h)?),
                    1.0,
                ))
            },
        )
        .doc("画像（左上を (x, y) に置き、幅と高さを指定する）")
        .param_names(&["name", "x", "y", "w", "h"]);
        reg.query(
            "gfx.with_image_alpha",
            |_: &Ctx<Gfx>, shape: Shape, a: f64| {
                let a = unit("gfx.with_image_alpha", "a", a)?;
                match shape {
                    Shape::Image(name, x, y, w, h, _) => Ok(Shape::Image(name, x, y, w, h, a)),
                    _ => Err(CommandError::with_code(
                        "gfx.not_image",
                        [("command", "gfx.with_image_alpha".into())],
                    )),
                }
            },
        )
        .doc("画像の不透明度を替える（画像でなければ実行時エラー）")
        .param_names(&["shape", "a"]);
        reg.query("gfx.move_to", |_: &Ctx<Gfx>, p: Point| Seg::MoveTo(p))
            .doc("パスの区切り：新しい輪郭を始める")
            .param_names(&["p"]);
        reg.query("gfx.line_to", |_: &Ctx<Gfx>, p: Point| Seg::LineTo(p))
            .doc("パスの区切り：直線")
            .param_names(&["p"]);
        reg.query("gfx.quad_to", |_: &Ctx<Gfx>, c: Point, p: Point| {
            Seg::QuadTo(c, p)
        })
        .doc("パスの区切り：2 次のベジェ曲線（制御点・終点）")
        .param_names(&["c", "p"]);
        reg.query(
            "gfx.cubic_to",
            |_: &Ctx<Gfx>, c1: Point, c2: Point, p: Point| Seg::CubicTo(c1, c2, p),
        )
        .doc("パスの区切り：3 次のベジェ曲線（制御点 2 つ・終点）")
        .param_names(&["c1", "c2", "p"]);
        reg.query(
            "gfx.arc_to",
            |_: &Ctx<Gfx>, center: Point, r: f64, start: f64, end: f64| {
                Ok::<_, CommandError>(Seg::ArcTo(center, size("gfx.arc_to", "r", r)?, start, end))
            },
        )
        .doc("パスの区切り：円弧（中心・半径・始めと終わりの角度。いまの点から弧の始めまでは直線）")
        .param_names(&["center", "r", "start", "end"]);
        reg.query("gfx.with_cap", |_: &Ctx<Gfx>, pen: Stroke, cap: Cap| {
            Stroke { cap, ..pen }
        })
        .doc("線の端の形を替える")
        .param_names(&["pen", "cap"]);
        reg.query("gfx.with_join", |_: &Ctx<Gfx>, pen: Stroke, join: Join| {
            Stroke { join, ..pen }
        })
        .doc("線の角の形を替える")
        .param_names(&["pen", "join"]);
        reg.query("gfx.close", |_: &Ctx<Gfx>| Seg::Close)
            .doc("パスの区切り：輪郭を始めの点へ閉じる");
        reg.query("gfx.path", |_: &Ctx<Gfx>, segs: Vec<Seg>, paint: Paint| {
            path("gfx.path", segs, paint, FillRule::NonZero)
        })
        .doc("パス（塗りの規則は非ゼロ）")
        .param_names(&["segs", "paint"]);
        reg.query(
            "gfx.path_with",
            |_: &Ctx<Gfx>, segs: Vec<Seg>, paint: Paint, rule: FillRule| {
                path("gfx.path_with", segs, paint, rule)
            },
        )
        .doc("塗りの規則を選んだパス")
        .param_names(&["segs", "paint", "rule"]);
        reg.query("gfx.pt", |_: &Ctx<Gfx>, x: f64, y: f64| Point { x, y })
            .doc("点")
            .param_names(&["x", "y"]);
        reg.query(
            "gfx.transform",
            |_: &Ctx<Gfx>, x: f64, y: f64, rotate: f64, scale_x: f64, scale_y: f64| Transform {
                x,
                y,
                rotate,
                scale_x,
                scale_y,
            },
        )
        .doc("変換（拡大・縮小、回転（ラジアン、画面で時計回り）、移動の順）")
        .param_names(&["x", "y", "rotate", "scale_x", "scale_y"]);
        reg.query(
            "gfx.group",
            |_: &Ctx<Gfx>, shapes: Vec<Shape>, t: Transform| Shape::Group(shapes, t),
        )
        .doc("図形をまとめ、変換をかける")
        .param_names(&["shapes", "t"]);
        reg.query(
            "gfx.translate",
            |_: &Ctx<Gfx>, shapes: Vec<Shape>, x: f64, y: f64| {
                Shape::Group(
                    shapes,
                    Transform {
                        x,
                        y,
                        ..Transform::IDENTITY
                    },
                )
            },
        )
        .doc("図形をまとめて動かす")
        .param_names(&["shapes", "x", "y"]);
        reg.query(
            "gfx.rotate",
            |_: &Ctx<Gfx>, shapes: Vec<Shape>, angle: f64| {
                Shape::Group(
                    shapes,
                    Transform {
                        rotate: angle,
                        ..Transform::IDENTITY
                    },
                )
            },
        )
        .doc("図形をまとめて原点のまわりに回す（ラジアン、画面で時計回り）")
        .param_names(&["shapes", "angle"]);
        reg.query(
            "gfx.scale",
            |_: &Ctx<Gfx>, shapes: Vec<Shape>, sx: f64, sy: f64| {
                Shape::Group(
                    shapes,
                    Transform {
                        scale_x: sx,
                        scale_y: sy,
                        ..Transform::IDENTITY
                    },
                )
            },
        )
        .doc("図形をまとめて原点を中心に拡大・縮小する")
        .param_names(&["shapes", "sx", "sy"]);
        reg.query(
            "gfx.polygon",
            |_: &Ctx<Gfx>, points: Vec<Point>, paint: Paint| {
                enough("gfx.polygon", &points, 3)?;
                Ok::<_, CommandError>(Shape::Polygon(points, paint))
            },
        )
        .doc("多角形（3 点以上。閉じた形）")
        .param_names(&["points", "paint"]);
        reg.query(
            "gfx.polyline",
            |_: &Ctx<Gfx>, points: Vec<Point>, pen: Stroke| {
                enough("gfx.polyline", &points, 2)?;
                Ok::<_, CommandError>(Shape::Polyline(points, pen))
            },
        )
        .doc("折れ線（2 点以上）")
        .param_names(&["points", "pen"]);
        reg.query(
            "gfx.bezier",
            |_: &Ctx<Gfx>, p0: Point, c1: Point, c2: Point, p1: Point, pen: Stroke| {
                Shape::Bezier(p0, c1, c2, p1, pen)
            },
        )
        .doc("3 次のベジェ曲線（始点・制御点 2 つ・終点）")
        .param_names(&["p0", "c1", "c2", "p1", "pen"]);
        reg.query(
            "gfx.ellipse",
            |_: &Ctx<Gfx>, x: f64, y: f64, rx: f64, ry: f64, paint: Paint| {
                Ok::<_, CommandError>(Shape::Ellipse(
                    x,
                    y,
                    size("gfx.ellipse", "rx", rx)?,
                    size("gfx.ellipse", "ry", ry)?,
                    paint,
                ))
            },
        )
        .doc("楕円（中心と、横・縦の半径）")
        .param_names(&["x", "y", "rx", "ry", "paint"]);
        reg.query(
            "gfx.arc",
            |_: &Ctx<Gfx>, center: Point, r: f64, start: f64, end: f64, pen: Stroke| {
                Ok::<_, CommandError>(Shape::Arc(
                    center,
                    size("gfx.arc", "r", r)?,
                    start,
                    end,
                    pen,
                ))
            },
        )
        .doc("円弧（中心・半径・始めと終わりの角度（ラジアン、右から画面で時計回り））")
        .param_names(&["center", "r", "start", "end", "pen"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_codes_parse_with_and_without_alpha() {
        assert_eq!(
            parse_hex("#ff8000").unwrap(),
            Color {
                r: 1.0,
                g: 128.0 / 255.0,
                b: 0.0,
                a: 1.0
            }
        );
        assert_eq!(parse_hex("#FFFFFF00").unwrap().a, 0.0);
        for bad in ["ff8000", "#ff80", "#ff800g", "#ff8000f", ""] {
            assert!(parse_hex(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn hsv_covers_each_sector_and_wraps_the_hue() {
        let c = |h| {
            let c = hsv(h, 1.0, 1.0).unwrap();
            (c.r, c.g, c.b)
        };
        assert_eq!(c(0.0), (1.0, 0.0, 0.0));
        assert_eq!(c(120.0), (0.0, 1.0, 0.0));
        assert_eq!(c(240.0), (0.0, 0.0, 1.0));
        assert_eq!(c(360.0), c(0.0));
        assert_eq!(c(-120.0), c(240.0));
        assert_eq!(hsv(0.0, 0.0, 0.5).unwrap().g, 0.5);
        assert!(hsv(0.0, 1.5, 1.0).is_err());
    }

    #[test]
    fn rgba255_rounds_half_away_from_zero_and_clamps() {
        let c = Color {
            r: 0.5,
            g: 1.0,
            b: 0.0,
            a: 2.0,
        };
        assert_eq!(to_rgba255(c), [128, 255, 0, 255]);
    }
}
