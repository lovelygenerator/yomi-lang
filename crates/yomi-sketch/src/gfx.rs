//! The `gfx` package: the types of shapes and colors and the query commands that make them (`spec/packages/gfx.md`).
//!
//! Nothing is drawn here. Scripts build a `list<gfx::Shape>` and pass it to `frame::next`; the host draws it. Coordinates
//! are logical pixels from the top-left corner (x right, y down), color components are `0.0..=1.0`, and later shapes are
//! drawn over earlier ones.

use std::sync::Arc;

use yomi_core::{CommandError, Ctx, IntoValue, Package, PackageReg, Value, YomiType};

/// A color (`color::Color` of the standard package `color`).
pub use yomi_std::color::Color;
/// A rectangle (`geom::Rect` of the standard package `geom`).
pub use yomi_std::geom::Rect;

/// The color that is not specified (transparent black; the default color of text). `gfx::style` replaces it, and what is
/// left is drawn white.
pub const UNSET_COLOR: Color = Color::TRANSPARENT;

/// Whether a color is not specified ([`UNSET_COLOR`]).
pub fn is_unset_color(c: Color) -> bool {
    c == UNSET_COLOR
}

/// The color to draw: white when not specified.
pub fn resolved_color(c: Color) -> Color {
    if is_unset_color(c) { Color::WHITE } else { c }
}

/// How a line or an outline is drawn.
#[derive(Debug, Clone, Copy, PartialEq, YomiType, serde::Serialize, serde::Deserialize)]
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
    /// The line that is not specified (transparent, width 0; the default of the commands that take a line). `gfx::style`
    /// replaces it, and what is left is drawn white with width 1.
    pub const UNSET: Stroke = Stroke::new(UNSET_COLOR, 0.0);

    /// A line of the color and width with butt ends and round corners.
    pub const fn new(color: Color, width: f64) -> Stroke {
        Stroke {
            color,
            width,
            cap: Cap::Butt,
            join: Join::Round,
        }
    }

    /// Whether the line is not specified.
    pub fn is_unset(&self) -> bool {
        *self == Stroke::UNSET
    }

    /// The line to draw: white with width 1 when not specified.
    pub fn resolved(self) -> Stroke {
        if self.is_unset() {
            Stroke::new(Color::WHITE, 1.0)
        } else {
            self
        }
    }
}

/// How a shape is filled and outlined. `None` draws nothing for that part, except that a paint with neither (`Paint::UNSET`)
/// is not specified: `gfx::style` replaces it, and what is left is filled white.
#[derive(Debug, Clone, Copy, PartialEq, YomiType, serde::Serialize, serde::Deserialize)]
#[yomi(namespace = "gfx")]
pub struct Paint {
    /// The fill color.
    pub fill: Option<Color>,
    /// The outline.
    pub stroke: Option<Stroke>,
}

impl Paint {
    /// The paint that is not specified (the default of the commands that take a paint).
    pub const UNSET: Paint = Paint {
        fill: None,
        stroke: None,
    };

    /// Whether the paint is not specified.
    pub fn is_unset(&self) -> bool {
        self.fill.is_none() && self.stroke.is_none()
    }

    /// The paint to draw: white fill when not specified, and an outline that is not specified drawn white with width 1.
    pub fn resolved(self) -> Paint {
        if self.is_unset() {
            Paint {
                fill: Some(Color::WHITE),
                stroke: None,
            }
        } else {
            Paint {
                fill: self.fill,
                stroke: self.stroke.map(Stroke::resolved),
            }
        }
    }
}

/// The shape of the ends of an open outline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType, serde::Serialize, serde::Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType, serde::Serialize, serde::Deserialize)]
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
#[derive(Debug, Clone, PartialEq, YomiType, serde::Serialize, serde::Deserialize)]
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
    /// Text.
    Text(Label),
    /// An image.
    Image(Sprite),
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
    /// Shapes drawn only inside the rectangle (in the coordinates of the enclosing groups, as the smallest axis-aligned
    /// rectangle around its corners).
    Clip(Rect, Vec<Shape>),
    /// Not drawn: asks the host to turn the input method on while the frame is shown, with its candidates near the point.
    Ime(Point),
}

/// How an image is drawn (`Shape::Image`).
#[derive(Debug, Clone, PartialEq, YomiType, serde::Serialize, serde::Deserialize)]
#[yomi(namespace = "gfx")]
pub struct Sprite {
    /// The name of the image (the host decides where it is).
    pub name: String,
    /// The left edge.
    pub x: f64,
    /// The top edge.
    pub y: f64,
    /// The width (`None`: the width of the part drawn, one image pixel to one logical pixel).
    pub w: Option<f64>,
    /// The height (`None`: as for the width).
    pub h: Option<f64>,
    /// The part of the image to draw, in image pixels from its top-left corner (`None`: the whole image).
    pub src: Option<Rect>,
    /// Nine-slice borders in image pixels: the corners keep their size, the edges and the center stretch.
    pub slice: Option<Insets>,
    /// Multiplied with each pixel's color (white keeps the colors).
    pub tint: Color,
    /// Multiplied with the opacity.
    pub alpha: f64,
}

impl Sprite {
    /// The whole image at (x, y) in its own size, not tinted, opaque.
    pub fn new(name: impl Into<String>, x: f64, y: f64) -> Sprite {
        Sprite {
            name: name.into(),
            x,
            y,
            w: None,
            h: None,
            src: None,
            slice: None,
            tint: Color::WHITE,
            alpha: 1.0,
        }
    }

    /// The images without `slice` that draw this one, each with its place, its size and the part of the image (`src`) that is
    /// stretched over it, for a host that cannot draw nine slices. `size` is the size of the whole image in pixels. The corners
    /// shrink by one ratio where the sprite is too small for them, and borders wider than the part drawn do not divide it.
    pub fn pieces(&self, size: Size) -> Vec<Sprite> {
        let part = self.src.unwrap_or(Rect {
            x: 0.0,
            y: 0.0,
            w: size.w,
            h: size.h,
        });
        let (w, h) = (self.w.unwrap_or(part.w), self.h.unwrap_or(part.h));
        let none = Insets {
            left: 0.0,
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
        };
        let i = self
            .slice
            .filter(|i| i.left + i.right <= part.w && i.top + i.bottom <= part.h)
            .unwrap_or(none);
        let shrink = [(w, i.left + i.right), (h, i.top + i.bottom)]
            .into_iter()
            .filter(|(room, borders)| borders > room)
            .fold(1.0, |k: f64, (room, borders)| k.min(room / borders));
        let cuts = |start: f64, all: f64, first: f64, last: f64| {
            [start, start + first, start + all - last, start + all]
        };
        let (from_x, to_x) = (
            cuts(part.x, part.w, i.left, i.right),
            cuts(self.x, w, i.left * shrink, i.right * shrink),
        );
        let (from_y, to_y) = (
            cuts(part.y, part.h, i.top, i.bottom),
            cuts(self.y, h, i.top * shrink, i.bottom * shrink),
        );
        let area = |xs: &[f64; 4], ys: &[f64; 4], column: usize, row: usize| Rect {
            x: xs[column],
            y: ys[row],
            w: xs[column + 1] - xs[column],
            h: ys[row + 1] - ys[row],
        };
        (0..9)
            .filter_map(|n| {
                let (column, row) = (n % 3, n / 3);
                let from = area(&from_x, &from_y, column, row);
                let to = area(&to_x, &to_y, column, row);
                let empty = |r: Rect| r.w <= 0.0 || r.h <= 0.0;
                (!empty(from) && !empty(to)).then(|| Sprite {
                    x: to.x,
                    y: to.y,
                    w: Some(to.w),
                    h: Some(to.h),
                    src: Some(from),
                    slice: None,
                    ..self.clone()
                })
            })
            .collect()
    }
}

/// How text is drawn (`Shape::Text`).
#[derive(Debug, Clone, PartialEq, YomiType, serde::Serialize, serde::Deserialize)]
#[yomi(namespace = "gfx")]
pub struct Label {
    /// The text (`\n` starts a new line).
    pub s: String,
    /// The x of the anchor point.
    pub x: f64,
    /// The y of the anchor point.
    pub y: f64,
    /// The size of the letters in logical pixels.
    pub size: f64,
    /// The color (not specified when transparent; see [`UNSET_COLOR`]).
    pub color: Color,
    /// Which point of the text's box is placed at (x, y).
    pub anchor: Anchor,
    /// The name of the font, which the host looks up (`None`: the host's default).
    pub font: Option<String>,
    /// The width at which lines wrap (`None`: lines wrap only at `\n`).
    pub max_width: Option<f64>,
    /// How the lines are aligned in the box.
    pub align: Align,
    /// The distance between lines as a multiple of the size.
    pub line_height: f64,
}

impl Label {
    /// The default distance between lines as a multiple of the size.
    pub const LINE_HEIGHT: f64 = 1.2;

    /// Text at (x, y) with its top-left corner there, in the default font, color not specified, not wrapped.
    pub fn new(s: impl Into<String>, x: f64, y: f64, size: f64) -> Label {
        Label {
            s: s.into(),
            x,
            y,
            size,
            color: UNSET_COLOR,
            anchor: Anchor::TopLeft,
            font: None,
            max_width: None,
            align: Align::Start,
            line_height: Label::LINE_HEIGHT,
        }
    }
}

/// The widths of the four borders of a rectangle.
#[derive(Debug, Clone, Copy, PartialEq, YomiType, serde::Serialize, serde::Deserialize)]
#[yomi(namespace = "gfx")]
pub struct Insets {
    /// The left border.
    pub left: f64,
    /// The top border.
    pub top: f64,
    /// The right border.
    pub right: f64,
    /// The bottom border.
    pub bottom: f64,
}

/// A width and a height.
#[derive(Debug, Clone, Copy, PartialEq, YomiType, serde::Serialize, serde::Deserialize)]
#[yomi(namespace = "gfx")]
pub struct Size {
    /// The width.
    pub w: f64,
    /// The height.
    pub h: f64,
}

/// How the lines of a text are aligned in its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType, serde::Serialize, serde::Deserialize)]
#[yomi(namespace = "gfx")]
pub enum Align {
    /// To the left.
    Start,
    /// To the center.
    Center,
    /// To the right.
    End,
}

/// What `gfx::measure` measures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextQuery<'a> {
    /// The text.
    pub s: &'a str,
    /// The size of the letters.
    pub size: f64,
    /// The name of the font (`None`: the host's default).
    pub font: Option<&'a str>,
    /// The width at which lines wrap.
    pub max_width: Option<f64>,
    /// The distance between lines as a multiple of the size.
    pub line_height: f64,
}

/// Measures text for `gfx::measure` with the fonts that the host draws with.
pub trait MeasureText: Send + Sync {
    /// The size of the box of the laid-out text, or `None` when it cannot be measured now (the font is not loaded yet),
    /// in which case [`estimate_text_size`] is used.
    fn measure(&self, query: &TextQuery<'_>) -> Option<Size>;
}

/// The measurer that `gfx::measure` uses, lent by the host with `VmConfig::host_data(Arc::new(TextMeasurer::new(…)))`
/// (or `Vm::set_host_data`). Without one, `gfx::measure` gives [`estimate_text_size`].
#[derive(Clone)]
pub struct TextMeasurer(Arc<dyn MeasureText>);

impl TextMeasurer {
    /// A measurer that uses `m`.
    pub fn new(m: impl MeasureText + 'static) -> TextMeasurer {
        TextMeasurer(Arc::new(m))
    }

    /// The size of the box, measured, or estimated when it cannot be measured.
    pub fn measure(&self, query: &TextQuery<'_>) -> Size {
        self.0
            .measure(query)
            .unwrap_or_else(|| estimate_text_size(query))
    }
}

/// The size of a text's box when no font can measure it: a grapheme cluster whose display width is 2 (East Asian Width
/// W or F) is `size` wide, others half of it; each line (`\n`) is folded at `max_width` with the rules of `text::wrap`
/// (`yomi_std::text::fold_lines`: after a space, before or after a wide cluster, not before `。` or after `「`, and inside
/// a word only when it is wider than a line), and a line's width leaves out its trailing spaces; the height is the number
/// of lines times `size * line_height`.
pub fn estimate_text_size(query: &TextQuery<'_>) -> Size {
    if query.s.is_empty() {
        return Size { w: 0.0, h: 0.0 };
    }
    let max = query.max_width.unwrap_or(f64::INFINITY);
    let mut lines = 0usize;
    let mut widest = 0.0f64;
    for para in query.s.split('\n') {
        let clusters: Vec<(&str, f64)> = yomi_core::text::graphemes(para)
            .map(|g| {
                let w = match yomi_std::text::cluster_width(g) {
                    2 => query.size,
                    _ => query.size * 0.5,
                };
                (g, w)
            })
            .collect();
        for r in yomi_std::text::fold_lines(&clusters, max) {
            lines += 1;
            widest = widest.max(clusters[r].iter().map(|c| c.1).sum());
        }
    }
    Size {
        w: widest,
        h: lines as f64 * query.size * query.line_height,
    }
}

/// One segment of a path. Each moves the current point to its last point.
#[derive(Debug, Clone, Copy, PartialEq, YomiType, serde::Serialize, serde::Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType, serde::Serialize, serde::Deserialize)]
#[yomi(namespace = "gfx")]
pub enum FillRule {
    /// Inside where the outlines wind around the point a number of times other than zero (an outline drawn the other way
    /// cuts a hole).
    NonZero,
    /// Inside where a ray from the point crosses the outlines an odd number of times (overlaps are holes).
    EvenOdd,
}

/// A point on the canvas (logical pixels from the top-left corner, y down).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, YomiType, serde::Serialize, serde::Deserialize,
)]
#[yomi(namespace = "gfx")]
pub struct Point {
    /// Right from the left edge.
    pub x: f64,
    /// Down from the top edge.
    pub y: f64,
}

/// A transform of a group: scale, then rotate, then move. Angles are radians, clockwise on the screen.
#[derive(Debug, Clone, Copy, PartialEq, YomiType, serde::Serialize, serde::Deserialize)]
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType, serde::Serialize, serde::Deserialize)]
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

/// What `gfx::style` gives the shapes inside it that do not specify them.
#[derive(Clone, Copy)]
struct Style {
    paint: Paint,
    pen: Stroke,
    color: Color,
}

/// Gives the shapes (inside groups too) the paint, line and text color of `style` where they do not specify them.
fn styled(shapes: Vec<Shape>, style: Style) -> Vec<Shape> {
    let set = |p: Paint| if p.is_unset() { style.paint } else { p };
    let pen = |s: Stroke| if s.is_unset() { style.pen } else { s };
    shapes
        .into_iter()
        .map(|shape| match shape {
            Shape::Circle(x, y, r, p) => Shape::Circle(x, y, r, set(p)),
            Shape::Rect(x, y, w, h, p) => Shape::Rect(x, y, w, h, set(p)),
            Shape::Ellipse(x, y, rx, ry, p) => Shape::Ellipse(x, y, rx, ry, set(p)),
            Shape::Polygon(points, p) => Shape::Polygon(points, set(p)),
            Shape::Path(segs, p, rule) => Shape::Path(segs, set(p), rule),
            Shape::Line(x1, y1, x2, y2, s) => Shape::Line(x1, y1, x2, y2, pen(s)),
            Shape::Polyline(points, s) => Shape::Polyline(points, pen(s)),
            Shape::Bezier(p0, c1, c2, p1, s) => Shape::Bezier(p0, c1, c2, p1, pen(s)),
            Shape::Arc(c, r, a, b, s) => Shape::Arc(c, r, a, b, pen(s)),
            Shape::Text(label) if is_unset_color(label.color) => Shape::Text(Label {
                color: style.color,
                ..label
            }),
            Shape::Group(inner, t) => Shape::Group(styled(inner, style), t),
            Shape::Clip(r, inner) => Shape::Clip(r, styled(inner, style)),
            other => other,
        })
        .collect()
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

fn not_negative(command: &str, arg: &str, value: Option<f64>) -> Result<(), CommandError> {
    value.map_or(Ok(()), |v| size(command, arg, v).map(drop))
}

fn check_sprite(command: &str, sp: &Sprite) -> Result<(), CommandError> {
    not_negative(command, "w", sp.w)?;
    not_negative(command, "h", sp.h)?;
    if let Some(r) = sp.src {
        size(command, "src", r.w)?;
        size(command, "src", r.h)?;
    }
    if let Some(i) = sp.slice {
        for v in [i.left, i.top, i.right, i.bottom] {
            size(command, "slice", v)?;
        }
    }
    unit(command, "alpha", sp.alpha)?;
    Ok(())
}

fn check_label(command: &str, l: &Label) -> Result<(), CommandError> {
    size(command, "size", l.size)?;
    not_negative(command, "max_width", l.max_width)?;
    size(command, "line_height", l.line_height)?;
    Ok(())
}

impl Package for Gfx {
    const NAME: &'static str = "gfx";
    const NAMESPACE: Option<&'static str> = Some("sketch");
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Cap>()
            .ty::<Join>()
            .ty::<Stroke>()
            .ty::<Paint>()
            .ty::<Anchor>()
            .ty::<Point>()
            .ty::<Transform>()
            .ty::<Seg>()
            .ty::<FillRule>()
            .ty::<Insets>()
            .ty::<Size>()
            .ty::<Align>()
            .ty::<Sprite>()
            .ty::<Label>()
            .ty::<Shape>();
        register_paints_and_shapes(reg);
        register_paths(reg);
        register_groups(reg);
        register_outlines(reg);
    }
}

/// Pens, paints, and the shapes that take them directly (clear, circle, rect, line, text, images).
fn register_paints_and_shapes(reg: &mut PackageReg<'_, Gfx>) {
    reg.query("gfx::pen", |_: &Ctx<Gfx>, color: Color, width: f64| {
        Ok::<_, CommandError>(Stroke::new(color, size("gfx::pen", "width", width)?))
    })
    .param_names(&["color", "width"]);
    reg.query("gfx::fill", |_: &Ctx<Gfx>, color: Color| Paint {
        fill: Some(color),
        stroke: None,
    })
    .param_names(&["color"]);
    reg.query("gfx::stroke", |_: &Ctx<Gfx>, pen: Stroke| Paint {
        fill: None,
        stroke: Some(pen),
    })
    .param_names(&["pen"]);
    reg.query(
        "gfx::fill_stroke",
        |_: &Ctx<Gfx>, fill: Color, pen: Stroke| Paint {
            fill: Some(fill),
            stroke: Some(pen),
        },
    )
    .param_names(&["fill", "pen"]);
    reg.query("gfx::clear", |_: &Ctx<Gfx>, color: Color| {
        Shape::Clear(color)
    })
    .param_names(&["color"]);
    reg.query(
        "gfx::circle",
        |_: &Ctx<Gfx>, x: f64, y: f64, r: f64, paint: Paint| {
            Ok::<_, CommandError>(Shape::Circle(x, y, size("gfx::circle", "r", r)?, paint))
        },
    )
    .param_names(&["x", "y", "r", "paint"])
    .defaults(&[("paint", unset())]);
    reg.query(
        "gfx::rect",
        |_: &Ctx<Gfx>, x: f64, y: f64, w: f64, h: f64, paint: Paint| {
            Ok::<_, CommandError>(Shape::Rect(
                x,
                y,
                size("gfx::rect", "w", w)?,
                size("gfx::rect", "h", h)?,
                paint,
            ))
        },
    )
    .param_names(&["x", "y", "w", "h", "paint"])
    .defaults(&[("paint", unset())]);
    reg.query(
        "gfx::line",
        |_: &Ctx<Gfx>, x1: f64, y1: f64, x2: f64, y2: f64, pen: Stroke| {
            Shape::Line(x1, y1, x2, y2, pen)
        },
    )
    .param_names(&["x1", "y1", "x2", "y2", "pen"])
    .defaults(&[("pen", unset_pen())]);
    reg.query(
        "gfx::text",
        |_: &Ctx<Gfx>,
         s: String,
         x: f64,
         y: f64,
         size: f64,
         color: Color,
         anchor: Anchor,
         font: Option<String>,
         max_width: Option<f64>,
         align: Align| {
            let label = Label {
                s,
                x,
                y,
                size,
                color,
                anchor,
                font,
                max_width,
                align,
                line_height: Label::LINE_HEIGHT,
            };
            check_label("gfx::text", &label)?;
            Ok::<_, CommandError>(Shape::Text(label))
        },
    )
    .param_names(&[
        "s",
        "x",
        "y",
        "size",
        "color",
        "anchor",
        "font",
        "max_width",
        "align",
    ])
    .defaults(&[
        ("color", UNSET_COLOR.into_value()),
        ("anchor", Anchor::TopLeft.into_value()),
        ("font", Option::<String>::None.into_value()),
        ("max_width", Option::<f64>::None.into_value()),
        ("align", Align::Start.into_value()),
    ]);
    reg.query(
        "gfx::image",
        |_: &Ctx<Gfx>,
         name: String,
         x: f64,
         y: f64,
         w: Option<f64>,
         h: Option<f64>,
         src: Option<Rect>,
         slice: Option<Insets>,
         tint: Color,
         alpha: f64| {
            let sprite = Sprite {
                name,
                x,
                y,
                w,
                h,
                src,
                slice,
                tint,
                alpha,
            };
            check_sprite("gfx::image", &sprite)?;
            Ok::<_, CommandError>(Shape::Image(sprite))
        },
    )
    .param_names(&["name", "x", "y", "w", "h", "src", "slice", "tint", "alpha"])
    .defaults(&[
        ("w", Option::<f64>::None.into_value()),
        ("h", Option::<f64>::None.into_value()),
        ("src", Option::<Rect>::None.into_value()),
        ("slice", Option::<Insets>::None.into_value()),
        ("tint", Color::WHITE.into_value()),
        ("alpha", Value::Float(1.0)),
    ]);
    reg.query(
        "gfx::image_sized",
        |_: &Ctx<Gfx>, name: String, x: f64, y: f64, w: f64, h: f64| {
            let sprite = Sprite {
                w: Some(w),
                h: Some(h),
                ..Sprite::new(name, x, y)
            };
            check_sprite("gfx::image_sized", &sprite)?;
            Ok::<_, CommandError>(Shape::Image(sprite))
        },
    )
    .param_names(&["name", "x", "y", "w", "h"]);
    reg.query(
        "gfx::with_image_alpha",
        |_: &Ctx<Gfx>, shape: Shape, a: f64| {
            let a = unit("gfx::with_image_alpha", "a", a)?;
            match shape {
                Shape::Image(sp) => Ok(Shape::Image(Sprite { alpha: a, ..sp })),
                _ => Err(CommandError::with_code(
                    "gfx.not_image",
                    [("command", "gfx::with_image_alpha".into())],
                )),
            }
        },
    )
    .param_names(&["shape", "a"]);
    reg.query("gfx::insets", |_: &Ctx<Gfx>, all: f64| {
        size("gfx::insets", "all", all)?;
        Ok::<_, CommandError>(Insets {
            left: all,
            top: all,
            right: all,
            bottom: all,
        })
    })
    .param_names(&["all"]);
    reg.query(
        "gfx::insets4",
        |_: &Ctx<Gfx>, left: f64, top: f64, right: f64, bottom: f64| {
            for (arg, v) in [
                ("left", left),
                ("top", top),
                ("right", right),
                ("bottom", bottom),
            ] {
                size("gfx::insets4", arg, v)?;
            }
            Ok::<_, CommandError>(Insets {
                left,
                top,
                right,
                bottom,
            })
        },
    )
    .param_names(&["left", "top", "right", "bottom"]);
    reg.query(
        "gfx::measure",
        |ctx: &Ctx<Gfx>,
         s: String,
         size: f64,
         font: Option<String>,
         max_width: Option<f64>,
         line_height: f64| {
            self::size("gfx::measure", "size", size)?;
            not_negative("gfx::measure", "max_width", max_width)?;
            self::size("gfx::measure", "line_height", line_height)?;
            let query = TextQuery {
                s: &s,
                size,
                font: font.as_deref(),
                max_width,
                line_height,
            };
            Ok::<_, CommandError>(match ctx.host::<TextMeasurer>() {
                Some(m) => m.measure(&query),
                None => estimate_text_size(&query),
            })
        },
    )
    .param_names(&["s", "size", "font", "max_width", "line_height"])
    .defaults(&[
        ("font", Option::<String>::None.into_value()),
        ("max_width", Option::<f64>::None.into_value()),
        ("line_height", Value::Float(Label::LINE_HEIGHT)),
    ])
    .charge_by_size();
}

/// Path segments, line ends and corners, and paths.
fn register_paths(reg: &mut PackageReg<'_, Gfx>) {
    reg.query("gfx::move_to", |_: &Ctx<Gfx>, p: Point| Seg::MoveTo(p))
        .param_names(&["p"]);
    reg.query("gfx::line_to", |_: &Ctx<Gfx>, p: Point| Seg::LineTo(p))
        .param_names(&["p"]);
    reg.query("gfx::quad_to", |_: &Ctx<Gfx>, c: Point, p: Point| {
        Seg::QuadTo(c, p)
    })
    .param_names(&["c", "p"]);
    reg.query(
        "gfx::cubic_to",
        |_: &Ctx<Gfx>, c1: Point, c2: Point, p: Point| Seg::CubicTo(c1, c2, p),
    )
    .param_names(&["c1", "c2", "p"]);
    reg.query(
        "gfx::arc_to",
        |_: &Ctx<Gfx>, center: Point, r: f64, start: f64, end: f64| {
            Ok::<_, CommandError>(Seg::ArcTo(center, size("gfx::arc_to", "r", r)?, start, end))
        },
    )
    .param_names(&["center", "r", "start", "end"]);
    reg.query("gfx::with_cap", |_: &Ctx<Gfx>, pen: Stroke, cap: Cap| {
        Stroke { cap, ..pen }
    })
    .param_names(&["pen", "cap"]);
    reg.query("gfx::with_join", |_: &Ctx<Gfx>, pen: Stroke, join: Join| {
        Stroke { join, ..pen }
    })
    .param_names(&["pen", "join"]);
    reg.query("gfx::close", |_: &Ctx<Gfx>| Seg::Close);
    reg.query(
        "gfx::path",
        |_: &Ctx<Gfx>, paint: Paint, rule: FillRule, segs: Vec<Seg>| {
            path("gfx::path", segs, paint, rule)
        },
    )
    .param_names(&["paint", "rule", "segs"])
    .defaults(&[
        ("paint", unset()),
        ("rule", FillRule::NonZero.into_value()),
        ("segs", empty::<Seg>()),
    ]);
}

/// Points, transforms, groups (`group`, `translate`, `rotate`, `scale`, `place`), `style` and `scene`.
fn register_groups(reg: &mut PackageReg<'_, Gfx>) {
    reg.query("gfx::pt", |_: &Ctx<Gfx>, x: f64, y: f64| Point { x, y })
        .param_names(&["x", "y"]);
    reg.query(
        "gfx::transform",
        |_: &Ctx<Gfx>, x: f64, y: f64, rotate: f64, scale_x: f64, scale_y: f64| Transform {
            x,
            y,
            rotate,
            scale_x,
            scale_y,
        },
    )
    .param_names(&["x", "y", "rotate", "scale_x", "scale_y"]);
    reg.query(
        "gfx::group",
        |_: &Ctx<Gfx>, t: Transform, shapes: Vec<Shape>| Shape::Group(shapes, t),
    )
    .param_names(&["t", "shapes"])
    .defaults(&[("shapes", empty::<Shape>())]);
    reg.query(
        "gfx::translate",
        |_: &Ctx<Gfx>, x: f64, y: f64, shapes: Vec<Shape>| {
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
    .param_names(&["x", "y", "shapes"])
    .defaults(&[("shapes", empty::<Shape>())]);
    reg.query(
        "gfx::rotate",
        |_: &Ctx<Gfx>, angle: f64, shapes: Vec<Shape>| {
            Shape::Group(
                shapes,
                Transform {
                    rotate: angle,
                    ..Transform::IDENTITY
                },
            )
        },
    )
    .param_names(&["angle", "shapes"])
    .defaults(&[("shapes", empty::<Shape>())]);
    reg.query(
        "gfx::scale",
        |_: &Ctx<Gfx>, sx: f64, sy: f64, shapes: Vec<Shape>| {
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
    .param_names(&["sx", "sy", "shapes"])
    .defaults(&[("shapes", empty::<Shape>())]);
    reg.query(
        "gfx::place",
        |_: &Ctx<Gfx>, x: f64, y: f64, angle: f64, scale: f64, shapes: Vec<Shape>| {
            let scale = size("gfx::place", "scale", scale)?;
            Ok::<_, CommandError>(Shape::Group(
                shapes,
                Transform {
                    x,
                    y,
                    rotate: angle,
                    scale_x: scale,
                    scale_y: scale,
                },
            ))
        },
    )
    .param_names(&["x", "y", "angle", "scale", "shapes"])
    .defaults(&[
        ("x", Value::Float(0.0)),
        ("y", Value::Float(0.0)),
        ("angle", Value::Float(0.0)),
        ("scale", Value::Float(1.0)),
        ("shapes", empty::<Shape>()),
    ]);
    reg.query(
        "gfx::style",
        |_: &Ctx<Gfx>, paint: Paint, pen: Stroke, color: Color, shapes: Vec<Shape>| {
            let style = Style { paint, pen, color };
            Shape::Group(styled(shapes, style), Transform::IDENTITY)
        },
    )
    .param_names(&["paint", "pen", "color", "shapes"])
    .defaults(&[
        ("paint", unset()),
        ("pen", unset_pen()),
        ("color", UNSET_COLOR.into_value()),
        ("shapes", empty::<Shape>()),
    ])
    .charge_by_size();
    reg.query(
        "gfx::clip",
        |_: &Ctx<Gfx>, x: f64, y: f64, w: f64, h: f64, shapes: Vec<Shape>| {
            let w = size("gfx::clip", "w", w)?;
            let h = size("gfx::clip", "h", h)?;
            Ok::<_, CommandError>(Shape::Clip(Rect { x, y, w, h }, shapes))
        },
    )
    .param_names(&["x", "y", "w", "h", "shapes"])
    .defaults(&[("shapes", empty::<Shape>())]);
    reg.query("gfx::ime", |_: &Ctx<Gfx>, x: f64, y: f64| {
        Shape::Ime(Point { x, y })
    })
    .param_names(&["x", "y"]);
    reg.query("gfx::scene", |_: &Ctx<Gfx>, shapes: Vec<Shape>| shapes)
        .param_names(&["shapes"])
        .defaults(&[("shapes", empty::<Shape>())]);
}

/// Polygons, polylines, curves, ellipses and arcs.
fn register_outlines(reg: &mut PackageReg<'_, Gfx>) {
    reg.query(
        "gfx::polygon",
        |_: &Ctx<Gfx>, paint: Paint, points: Vec<Point>| {
            enough("gfx::polygon", &points, 3)?;
            Ok::<_, CommandError>(Shape::Polygon(points, paint))
        },
    )
    .param_names(&["paint", "points"])
    .defaults(&[("paint", unset()), ("points", empty::<Point>())]);
    reg.query(
        "gfx::polyline",
        |_: &Ctx<Gfx>, pen: Stroke, points: Vec<Point>| {
            enough("gfx::polyline", &points, 2)?;
            Ok::<_, CommandError>(Shape::Polyline(points, pen))
        },
    )
    .param_names(&["pen", "points"])
    .defaults(&[("pen", unset_pen()), ("points", empty::<Point>())]);
    reg.query(
        "gfx::bezier",
        |_: &Ctx<Gfx>, p0: Point, c1: Point, c2: Point, p1: Point, pen: Stroke| {
            Shape::Bezier(p0, c1, c2, p1, pen)
        },
    )
    .param_names(&["p0", "c1", "c2", "p1", "pen"])
    .defaults(&[("pen", unset_pen())]);
    reg.query(
        "gfx::ellipse",
        |_: &Ctx<Gfx>, x: f64, y: f64, rx: f64, ry: f64, paint: Paint| {
            Ok::<_, CommandError>(Shape::Ellipse(
                x,
                y,
                size("gfx::ellipse", "rx", rx)?,
                size("gfx::ellipse", "ry", ry)?,
                paint,
            ))
        },
    )
    .param_names(&["x", "y", "rx", "ry", "paint"])
    .defaults(&[("paint", unset())]);
    reg.query(
        "gfx::arc",
        |_: &Ctx<Gfx>, center: Point, r: f64, start: f64, end: f64, pen: Stroke| {
            Ok::<_, CommandError>(Shape::Arc(
                center,
                size("gfx::arc", "r", r)?,
                start,
                end,
                pen,
            ))
        },
    )
    .param_names(&["center", "r", "start", "end", "pen"])
    .defaults(&[("pen", unset_pen())]);
}

/// The default of paint parameters (not specified).
fn unset() -> Value {
    Paint::UNSET.into_value()
}

/// The default of pen parameters (not specified).
fn unset_pen() -> Value {
    Stroke::UNSET.into_value()
}

/// The default of list parameters (the empty list).
fn empty<T: IntoValue>() -> Value {
    Vec::<T>::new().into_value()
}

/// The point of the first `Shape::Ime` in the shapes (depth first, in list order), in canvas coordinates: the transforms
/// of the enclosing groups are applied. `None` if there is none.
pub fn ime_point(shapes: &[Shape]) -> Option<Point> {
    shapes.iter().find_map(|shape| match shape {
        Shape::Ime(p) => Some(*p),
        Shape::Clip(_, inner) => ime_point(inner),
        Shape::Group(inner, t) => ime_point(inner).map(|p| {
            let (sin, cos) = t.rotate.sin_cos();
            let (x, y) = (p.x * t.scale_x, p.y * t.scale_y);
            Point {
                x: cos * x - sin * y + t.x,
                y: sin * x + cos * y + t.y,
            }
        }),
        _ => None,
    })
}
