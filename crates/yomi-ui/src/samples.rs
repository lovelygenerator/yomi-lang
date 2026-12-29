//! Samples for a host to check how it draws the shapes of this crate (the feature `samples`; the rules are in
//! `spec/packages/ui.md`).
//!
//! Draw every sample of [`all`] with the images of [`images`], and give the pixels to [`Sample::check`]. It looks at points
//! whose color does not depend on what a host may decide (the smoothing of edges, the space that colors are blended in, the
//! form of the letters).
//!
//! ```no_run
//! use yomi_ui::{PlainHost, samples};
//!
//! # fn draw(_: yomi_sketch::gfx::Size, _: &[yomi_sketch::gfx::Shape]) -> Vec<Vec<[u8; 4]>> { todo!() }
//! for sample in samples::all(&PlainHost) {
//!     let pixels = draw(sample.size, &sample.shapes);
//!     let misses = sample.check(1.0, |x, y| pixels[y as usize][x as usize]);
//!     assert!(misses.is_empty(), "{}: {misses:?}", sample.name);
//! }
//! ```

use std::fmt;

use yomi_sketch::gfx::{
    Align, Anchor, Color, Insets, Label, Paint, Point, Rect, Shape, Size, Sprite, Stroke,
    TextQuery, UNSET_COLOR,
};

use crate::style::UiHost;

const BACK: Color = Color::rgb(0.2, 0.2, 0.4);
const RED: Color = Color::rgb(1.0, 0.0, 0.0);
const GREEN: Color = Color::rgb(0.0, 1.0, 0.0);
const BLUE: Color = Color::rgb(0.0, 0.0, 1.0);
const YELLOW: Color = Color::rgb(1.0, 1.0, 0.0);

/// How much a channel may differ (of 255) from the color of the rule.
const TOLERANCE: u8 = 3;
/// How much a channel must differ from the background for a letter to be there.
const INK: u8 = 40;
/// How far the smoothed edges of letters may reach out of their box.
const MARGIN: f64 = 2.0;

/// Four squares: red, green, blue and yellow from the top left to the bottom right.
const QUAD: &str = "samples/quad.png";
/// Red corners of 8 pixels, green edges and a blue center.
const FRAME: &str = "samples/frame.png";
const WHITE: &str = "samples/white.png";

/// An image that the samples draw.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct SampleImage {
    /// The name in the shapes.
    pub name: &'static str,
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// The red, green, blue and opacity of the pixels in sRGB (not premultiplied), row by row from the top left.
    pub rgba: Vec<u8>,
}

/// The images of [`all`].
pub fn images() -> Vec<SampleImage> {
    let image = |name, size: u32, color: fn(u32, u32) -> Color| SampleImage {
        name,
        width: size,
        height: size,
        rgba: (0..size * size)
            .flat_map(|i| bytes(color(i % size, i / size)))
            .collect(),
    };
    vec![
        image(QUAD, 16, |x, y| match (x < 8, y < 8) {
            (true, true) => RED,
            (false, true) => GREEN,
            (true, false) => BLUE,
            (false, false) => YELLOW,
        }),
        image(FRAME, 64, |x, y| {
            let edge = |v| !(8..56).contains(&v);
            match (edge(x), edge(y)) {
                (true, true) => RED,
                (false, false) => BLUE,
                _ => GREEN,
            }
        }),
        image(WHITE, 8, |_, _| Color::WHITE),
    ]
}

/// Shapes to draw, with what has to be seen.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Sample {
    /// What it checks.
    pub name: &'static str,
    /// The size of the screen in logical pixels.
    pub size: Size,
    /// The shapes, from back to front. The first one fills the screen.
    pub shapes: Vec<Shape>,
    rules: Vec<Rule>,
}

/// A place where the drawing is not as it has to be.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Miss {
    /// The rule that is broken.
    pub rule: &'static str,
    /// Where, in logical pixels.
    pub at: Point,
    /// The color found there.
    pub found: [u8; 4],
}

impl fmt::Display for Miss {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b, _] = self.found;
        let Point { x, y } = self.at;
        write!(f, "{} (at {x}, {y}: rgb {r} {g} {b})", self.rule)
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Rule {
    says: &'static str,
    look: Look,
}

#[derive(Debug, Clone, PartialEq)]
enum Look {
    /// The pixel has one of the colors.
    Is(Point, Vec<Color>),
    /// Some pixel is not of the background (`None`) or is near the color.
    Ink(Rect, Option<Color>),
    /// Every pixel is of the background.
    Blank(Rect),
}

impl Sample {
    fn new(name: &'static str, w: f64, h: f64) -> Sample {
        Sample {
            name,
            size: Size { w, h },
            shapes: vec![filled(0.0, 0.0, w, h, BACK)],
            rules: Vec::new(),
        }
    }

    fn draw(mut self, shapes: impl IntoIterator<Item = Shape>) -> Self {
        self.shapes.extend(shapes);
        self
    }

    fn rule(mut self, says: &'static str, look: Look) -> Self {
        self.rules.push(Rule { says, look });
        self
    }

    fn is(self, says: &'static str, color: Color, points: &[(f64, f64)]) -> Self {
        self.one_of(says, &[color], points)
    }

    fn one_of(self, says: &'static str, colors: &[Color], points: &[(f64, f64)]) -> Self {
        points.iter().fold(self, |s, (x, y)| {
            s.rule(says, Look::Is(Point { x: *x, y: *y }, colors.to_vec()))
        })
    }

    fn ink(self, says: &'static str, r: Rect) -> Self {
        self.rule(says, Look::Ink(r, None))
    }

    fn blank(self, says: &'static str, r: Rect) -> Self {
        self.rule(says, Look::Blank(r))
    }

    /// Checks a drawing of the shapes, `scale` pixels to a logical pixel. `pixel` gives the red, green, blue and opacity (in
    /// sRGB) of the pixel in a column and a row from the top left. Empty when everything is as it has to be.
    pub fn check(&self, scale: f64, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<Miss> {
        let (columns, rows) = (
            (self.size.w * scale).round() as u32,
            (self.size.h * scale).round() as u32,
        );
        let back = bytes(BACK);
        let mut misses = Vec::new();
        for Rule { says, look } in &self.rules {
            let mut miss = |at, found| {
                misses.push(Miss {
                    rule: says,
                    at,
                    found,
                });
            };
            match look {
                Look::Is(at, colors) => {
                    let found = pixel((at.x * scale) as u32, (at.y * scale) as u32);
                    let near = |c: &Color| apart(found, bytes(*c)) <= TOLERANCE;
                    if !colors.iter().any(near) {
                        miss(*at, found);
                    }
                }
                Look::Ink(r, color) => {
                    let there = |p| match color {
                        Some(c) => apart(p, bytes(*c)) <= INK,
                        None => apart(p, back) > INK,
                    };
                    if !pixels(*r, scale, columns, rows).any(|(x, y)| there(pixel(x, y))) {
                        miss(Point { x: r.x, y: r.y }, back);
                    }
                }
                Look::Blank(r) => {
                    let ink = pixels(*r, scale, columns, rows)
                        .map(|(x, y)| (x, y, pixel(x, y)))
                        .find(|(_, _, p)| apart(*p, back) > TOLERANCE);
                    if let Some((x, y, p)) = ink {
                        let at = Point {
                            x: f64::from(x) / scale,
                            y: f64::from(y) / scale,
                        };
                        miss(at, p);
                    }
                }
            }
        }
        misses
    }
}

/// The pixels that are wholly in the rectangle and on the screen.
fn pixels(r: Rect, scale: f64, columns: u32, rows: u32) -> impl Iterator<Item = (u32, u32)> {
    let range = |from: f64, to: f64, end: u32| {
        ((from * scale).ceil().max(0.0) as u32)..((to * scale).floor().max(0.0) as u32).min(end)
    };
    let columns = range(r.x, r.x + r.w, columns);
    range(r.y, r.y + r.h, rows).flat_map(move |y| columns.clone().map(move |x| (x, y)))
}

/// The largest difference of a channel. The opacity of the screen is up to the host.
fn apart(a: [u8; 4], b: [u8; 4]) -> u8 {
    (0..3).map(|i| a[i].abs_diff(b[i])).max().unwrap_or(0)
}

fn bytes(c: Color) -> [u8; 4] {
    [c.r, c.g, c.b, c.a].map(|v| (v * 255.0).round() as u8)
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

fn painted(x: f64, y: f64, w: f64, h: f64, fill: Option<Color>, stroke: Option<Stroke>) -> Shape {
    Shape::Rect(x, y, w, h, Paint { fill, stroke })
}

fn filled(x: f64, y: f64, w: f64, h: f64, color: Color) -> Shape {
    painted(x, y, w, h, Some(color), None)
}

fn sprite(name: &str, x: f64, y: f64, w: f64, h: f64) -> Sprite {
    Sprite {
        w: Some(w),
        h: Some(h),
        ..Sprite::new(name, x, y)
    }
}

/// A text and the box where the host has to draw it.
fn text(host: &dyn UiHost, label: Label) -> (Shape, Rect) {
    let Size { w, h } = host.measure(&TextQuery {
        s: &label.s,
        size: label.size,
        font: label.font.as_deref(),
        max_width: label.max_width,
        line_height: label.line_height,
    });
    let x = match label.anchor {
        Anchor::Top => label.x - w / 2.0,
        Anchor::TopRight => label.x - w,
        _ => label.x,
    };
    let area = rect(x, label.y, w, h);
    (Shape::Text(label), area)
}

/// The half that `a` and `b` give when they are mixed evenly, in sRGB and in linear light.
fn half(a: Color, b: Color) -> [Color; 2] {
    use yomi_std::color::Space;
    [Space::Srgb, Space::LinearSrgb].map(|s| a.mix(b, 0.5, s))
}

/// Every sample. The boxes of the texts are those that `host` measures, so it has to measure with the font that it draws
/// with.
pub fn all(host: &dyn UiHost) -> Vec<Sample> {
    let mut all = rects();
    all.extend(images_of());
    all.extend(clips(host));
    all.extend(texts(host));
    all
}

/// The samples of the lines of `ui::graph` (`Polyline` and `Polygon`), for a host that shows graphs.
#[cfg(feature = "graph")]
pub fn lines() -> Vec<Sample> {
    use yomi_sketch::gfx::{Cap, Join};

    let at = |ps: &[(f64, f64)]| ps.iter().map(|(x, y)| Point { x: *x, y: *y }).collect();
    let fill = |color| Paint {
        fill: Some(color),
        stroke: None,
    };
    let bend = at(&[(20.0, 20.0), (80.0, 20.0), (80.0, 60.0)]);
    let head = at(&[(60.0, 30.0), (20.0, 10.0), (20.0, 50.0)]);
    let pen = Stroke {
        cap: Cap::Butt,
        join: Join::Round,
        ..Stroke::new(GREEN, 6.0)
    };
    vec![
        Sample::new("line", 100.0, 80.0)
            .draw([Shape::Polyline(bend, pen)])
            .is(
                "a line goes through its points, half of its width on each side",
                GREEN,
                &[(22.0, 18.5), (50.0, 21.5), (78.5, 40.0), (81.5, 58.0)],
            )
            .is(
                "a line ends at its first and its last point",
                BACK,
                &[(17.5, 20.0), (80.0, 62.5)],
            )
            .is(
                "a line is not closed and not filled",
                BACK,
                &[(50.0, 40.0), (70.0, 30.0)],
            ),
        Sample::new("arrowhead", 80.0, 60.0)
            .draw([
                filled(10.0, 25.0, 30.0, 10.0, GREEN),
                Shape::Polygon(head, fill(RED)),
            ])
            .is(
                "a polygon is closed and filled, over the shapes before it",
                RED,
                &[(22.0, 15.0), (22.0, 45.0), (30.0, 30.0), (55.0, 30.0)],
            )
            .is(
                "a polygon does not reach out of its sides",
                BACK,
                &[(50.0, 15.0), (50.0, 45.0), (63.0, 30.0)],
            ),
    ]
}

fn rects() -> Vec<Sample> {
    let pen = Stroke::new(GREEN, 6.0);
    vec![
        Sample::new("rect", 80.0, 60.0)
            .draw([
                filled(10.0, 10.0, 40.0, 30.0, RED),
                painted(60.0, 10.0, 10.0, 30.0, None, None),
            ])
            .is(
                "a rectangle fills its width and height from its top left",
                RED,
                &[(12.0, 12.0), (48.0, 12.0), (12.0, 38.0), (48.0, 38.0)],
            )
            .is(
                "a rectangle does not reach out of its width and height",
                BACK,
                &[(8.0, 20.0), (52.0, 20.0), (30.0, 8.0), (30.0, 42.0)],
            )
            .is(
                "a rectangle without a fill and an outline is white",
                Color::WHITE,
                &[(65.0, 25.0)],
            ),
        Sample::new("outline", 120.0, 60.0)
            .draw([
                painted(20.0, 20.0, 30.0, 20.0, Some(RED), Some(pen)),
                painted(80.0, 20.0, 30.0, 20.0, None, Some(pen)),
            ])
            .is(
                "half of the outline is outside of the edge and half inside, over the fill",
                GREEN,
                &[
                    (18.5, 30.0),
                    (21.5, 30.0),
                    (48.5, 30.0),
                    (51.5, 30.0),
                    (35.0, 18.5),
                    (35.0, 21.5),
                    (35.0, 38.5),
                    (35.0, 41.5),
                ],
            )
            .is(
                "the corners of the outline are sharp",
                GREEN,
                &[(18.5, 18.5), (51.5, 18.5), (18.5, 41.5), (51.5, 41.5)],
            )
            .is(
                "the outline is as wide as its width",
                BACK,
                &[(15.5, 30.0), (54.5, 30.0), (35.0, 15.5), (35.0, 44.5)],
            )
            .is(
                "the fill is inside of the outline",
                RED,
                &[(25.0, 25.0), (45.0, 35.0)],
            )
            .is("an outline alone does not fill", BACK, &[(95.0, 30.0)]),
        Sample::new("opacity", 60.0, 40.0)
            .draw([
                filled(10.0, 10.0, 40.0, 20.0, Color::WHITE),
                filled(
                    10.0,
                    10.0,
                    20.0,
                    20.0,
                    Color {
                        a: 0.5,
                        ..Color::BLACK
                    },
                ),
            ])
            .one_of(
                "a color with an opacity is mixed with what is behind it",
                &half(Color::WHITE, Color::BLACK),
                &[(20.0, 20.0)],
            )
            .is(
                "a color with an opacity stays in its shape",
                Color::WHITE,
                &[(40.0, 20.0)],
            ),
    ]
}

fn images_of() -> Vec<Sample> {
    let quarters = |s: Sample, x: f64, y: f64, w: f64, h: f64, says| {
        let (l, r) = (x + w / 4.0, x + w * 0.75);
        let (t, b) = (y + h / 4.0, y + h * 0.75);
        s.is(says, RED, &[(l, t)])
            .is(says, GREEN, &[(r, t)])
            .is(says, BLUE, &[(l, b)])
            .is(says, YELLOW, &[(r, b)])
    };
    let stretched = Sample::new("image", 120.0, 60.0).draw([
        Shape::Image(sprite(QUAD, 10.0, 10.0, 16.0, 16.0)),
        Shape::Image(sprite(QUAD, 40.0, 10.0, 60.0, 30.0)),
    ]);
    let stretched = quarters(
        stretched,
        10.0,
        10.0,
        16.0,
        16.0,
        "an image is the right way up from its top left",
    );
    let stretched = quarters(
        stretched,
        40.0,
        10.0,
        60.0,
        30.0,
        "an image is stretched to its width and height",
    )
    .is(
        "an image does not reach out of its width and height",
        BACK,
        &[(38.0, 25.0), (102.0, 25.0), (70.0, 8.0), (70.0, 42.0)],
    );

    let sliced = |x, y, w, h| {
        Shape::Image(Sprite {
            slice: Some(Insets {
                left: 8.0,
                top: 8.0,
                right: 8.0,
                bottom: 8.0,
            }),
            ..sprite(FRAME, x, y, w, h)
        })
    };
    let cut = Sprite {
        src: Some(rect(8.0, 0.0, 8.0, 8.0)),
        ..sprite(QUAD, 10.0, 10.0, 30.0, 30.0)
    };
    let tinted = Sprite {
        tint: RED,
        ..sprite(WHITE, 10.0, 10.0, 20.0, 20.0)
    };
    let faint = Sprite {
        alpha: 0.5,
        ..sprite(WHITE, 40.0, 10.0, 20.0, 20.0)
    };
    vec![
        stretched,
        Sample::new("image_part", 50.0, 50.0)
            .draw([Shape::Image(cut)])
            .is(
                "src is the part of the image that is stretched",
                GREEN,
                &[(15.0, 15.0), (25.0, 25.0), (35.0, 35.0)],
            ),
        // The first is larger than the image, the second smaller, the third smaller than its corners
        Sample::new("nine_slice", 180.0, 60.0)
            .draw([
                sliced(5.0, 5.0, 100.0, 50.0),
                sliced(115.0, 5.0, 30.0, 40.0),
                sliced(155.0, 5.0, 8.0, 40.0),
            ])
            .is(
                "the corners of nine slices keep their size",
                RED,
                &[
                    (7.0, 7.0),
                    (11.0, 11.0),
                    (103.0, 7.0),
                    (7.0, 53.0),
                    (99.0, 49.0),
                    (121.0, 11.0),
                    (139.0, 39.0),
                ],
            )
            .is(
                "the edges of nine slices are stretched along their side",
                GREEN,
                &[
                    (15.0, 7.0),
                    (95.0, 7.0),
                    (55.0, 11.0),
                    (7.0, 15.0),
                    (11.0, 45.0),
                    (125.0, 7.0),
                    (117.0, 25.0),
                ],
            )
            .is(
                "the center of nine slices is stretched both ways",
                BLUE,
                &[(15.0, 15.0), (95.0, 45.0), (130.0, 25.0)],
            )
            .is(
                "corners that do not fit shrink by one ratio",
                RED,
                &[(157.0, 7.0), (161.0, 7.0), (157.0, 43.0)],
            )
            .is(
                "corners that do not fit shrink by one ratio",
                GREEN,
                &[(157.0, 11.0), (161.0, 39.0)],
            ),
        Sample::new("tint", 70.0, 40.0)
            .draw([Shape::Image(tinted), Shape::Image(faint)])
            .is(
                "the tint is multiplied with the colors of the image",
                RED,
                &[(20.0, 20.0)],
            )
            .one_of(
                "the alpha is multiplied with the opacity of the image",
                &half(BACK, Color::WHITE),
                &[(50.0, 20.0)],
            ),
        Sample::new("order", 80.0, 60.0)
            .draw([
                filled(10.0, 10.0, 40.0, 40.0, RED),
                Shape::Image(sprite(WHITE, 20.0, 20.0, 40.0, 20.0)),
                filled(30.0, 10.0, 10.0, 40.0, GREEN),
                Shape::Image(sprite(WHITE, 30.0, 40.0, 10.0, 10.0)),
            ])
            .is(
                "an image is over the shapes before it",
                Color::WHITE,
                &[(25.0, 30.0), (55.0, 30.0), (35.0, 45.0)],
            )
            .is(
                "a rectangle is over the images before it",
                GREEN,
                &[(35.0, 30.0)],
            ),
        Sample::new("missing_image", 60.0, 40.0)
            .draw([
                Shape::Image(sprite("samples/missing.png", 10.0, 10.0, 20.0, 20.0)),
                filled(40.0, 10.0, 10.0, 20.0, RED),
            ])
            .is(
                "an image that is not there is left out",
                BACK,
                &[(20.0, 20.0)],
            )
            .is(
                "the shapes after an image that is not there are drawn",
                RED,
                &[(45.0, 20.0)],
            ),
    ]
}

fn clips(host: &dyn UiHost) -> Vec<Sample> {
    let (letters, area) = text(
        host,
        Label {
            color: RED,
            ..Label::new("HHHHHH", 10.0, 10.0, 24.0)
        },
    );
    let cut = area.x + area.w / 2.0;
    let behind = |s: Shape| Shape::Clip(rect(10.0, 10.0, 30.0, 30.0), vec![s]);
    vec![
        Sample::new("clip", 120.0, 60.0)
            .draw([
                behind(filled(0.0, 0.0, 60.0, 25.0, RED)),
                behind(Shape::Image(sprite(WHITE, 20.0, 25.0, 60.0, 30.0))),
                filled(70.0, 10.0, 10.0, 40.0, GREEN),
            ])
            .is(
                "a clip shows what is in its rectangle",
                RED,
                &[(12.0, 12.0), (38.0, 23.0)],
            )
            .is(
                "a clip shows what is in its rectangle",
                Color::WHITE,
                &[(38.0, 38.0)],
            )
            .is(
                "a clip cuts off rectangles and images",
                BACK,
                &[(5.0, 15.0), (45.0, 15.0), (45.0, 30.0), (30.0, 45.0)],
            )
            .is(
                "the shapes after a clip are not cut",
                GREEN,
                &[(75.0, 12.0), (75.0, 48.0)],
            ),
        Sample::new("nested_clip", 120.0, 60.0)
            .draw([
                Shape::Clip(
                    rect(10.0, 10.0, 40.0, 40.0),
                    vec![
                        Shape::Clip(
                            rect(30.0, 0.0, 40.0, 30.0),
                            vec![filled(0.0, 0.0, 120.0, 60.0, RED)],
                        ),
                        filled(12.0, 40.0, 60.0, 5.0, GREEN),
                    ],
                ),
                Shape::Clip(
                    rect(80.0, 10.0, 10.0, 40.0),
                    vec![Shape::Clip(
                        rect(100.0, 10.0, 10.0, 40.0),
                        vec![filled(0.0, 0.0, 120.0, 60.0, RED)],
                    )],
                ),
            ])
            .is(
                "a clip in a clip shows what is in both",
                RED,
                &[(32.0, 12.0), (48.0, 28.0)],
            )
            .is(
                "a clip in a clip shows what is in both",
                BACK,
                &[(20.0, 20.0), (60.0, 20.0), (40.0, 5.0), (40.0, 35.0)],
            )
            .is(
                "the outer clip goes on after the inner one",
                GREEN,
                &[(14.0, 42.0), (48.0, 42.0)],
            )
            .is(
                "the outer clip goes on after the inner one",
                BACK,
                &[(55.0, 42.0)],
            )
            .is(
                "clips that do not meet show nothing",
                BACK,
                &[(85.0, 30.0), (105.0, 30.0), (95.0, 30.0)],
            ),
        Sample::new("clip_text", area.w + 20.0, area.h + 20.0)
            .draw([Shape::Clip(
                Rect {
                    w: area.w / 2.0,
                    ..area
                },
                vec![letters],
            )])
            .ink(
                "a clip shows the letters in its rectangle",
                Rect {
                    w: area.w / 2.0,
                    ..area
                },
            )
            .blank(
                "a clip cuts off letters",
                rect(cut + 1.0, 0.0, area.w, area.h + 20.0),
            ),
    ]
}

fn texts(host: &dyn UiHost) -> Vec<Sample> {
    let size = 20.0;
    // The box of the longest line, for the size of the screens
    let (_, longest) = text(host, Label::new("HHHHHH\nH", 0.0, 0.0, size));
    let (width, height) = (longest.w + 40.0, longest.h + 20.0);
    let places = [
        ("text_left", Anchor::TopLeft, Align::Start, 20.0),
        ("text_center", Anchor::Top, Align::Center, width / 2.0),
        ("text_right", Anchor::TopRight, Align::End, width - 20.0),
    ];
    let mut all: Vec<Sample> = places
        .into_iter()
        .map(|(name, anchor, align, x)| {
            let (shape, area) = text(
                host,
                Label {
                    anchor,
                    align,
                    ..Label::new("HHHHHH\nH", x, 10.0, size)
                },
            );
            let line = area.h / 2.0;
            let top = Rect { h: line, ..area };
            let below = |from: f64, to: f64| {
                rect(
                    area.x + area.w * from,
                    area.y + line,
                    area.w * (to - from),
                    line,
                )
            };
            let (there, empty) = match align {
                Align::Start => (below(0.0, 0.25), vec![below(0.4, 1.0)]),
                Align::Center => (below(0.35, 0.65), vec![below(0.0, 0.3), below(0.7, 1.0)]),
                Align::End => (below(0.75, 1.0), vec![below(0.0, 0.6)]),
            };
            let end = area.x + area.w + MARGIN;
            let sample = Sample::new(name, width, height)
                .draw([shape])
                .ink(
                    "the anchor of the box of a text is at its x and y",
                    Rect {
                        w: area.w / 6.0,
                        ..top
                    },
                )
                .ink(
                    "the box of a text is as wide as it was measured",
                    Rect {
                        x: area.x + area.w * 5.0 / 6.0,
                        w: area.w / 6.0,
                        ..top
                    },
                )
                .blank(
                    "a text does not reach out of the box measured",
                    rect(0.0, 0.0, area.x - MARGIN, height),
                )
                .blank(
                    "a text does not reach out of the box measured",
                    rect(end, 0.0, width - end, height),
                )
                .blank(
                    "a text does not reach out of the box measured",
                    rect(0.0, 0.0, width, area.y - MARGIN),
                )
                .ink("a text has its lines in its box, aligned", there);
            empty.into_iter().fold(sample, |s, r| {
                s.blank("a text has its lines in its box, aligned", r)
            })
        })
        .collect();

    let (_, room) = text(host, Label::new("HHH HH", 0.0, 0.0, size));
    let (shape, area) = text(
        host,
        Label {
            max_width: Some(room.w),
            ..Label::new("HHH HHH", 10.0, 10.0, size)
        },
    );
    let line = area.h / 2.0;
    let end = 10.0 + room.w + MARGIN;
    all.push(
        Sample::new("text_wrap", room.w * 2.0 + 20.0, area.h + 20.0)
            .draw([shape])
            .ink(
                "a text has its first line at the top",
                Rect { h: line, ..area },
            )
            .ink(
                "a text goes on below where it does not fit its max_width",
                Rect {
                    y: area.y + line,
                    h: line,
                    ..area
                },
            )
            .blank(
                "a text does not reach out of its max_width",
                rect(end, 0.0, room.w * 2.0 + 20.0 - end, area.h + 20.0),
            ),
    );

    let big = |x, color| {
        let label = Label {
            color,
            ..Label::new("HHH", x, 10.0, 40.0)
        };
        text(host, label)
    };
    let (plain, first) = big(10.0, UNSET_COLOR);
    let (red, second) = big(20.0 + first.w, RED);
    let (hidden, third) = big(30.0 + first.w * 2.0, RED);
    all.push(
        Sample::new("text_color", first.w * 3.0 + 40.0, first.h + 20.0)
            .draw([
                plain,
                filled(second.x, second.y, second.w, second.h, Color::BLACK),
                red,
                hidden,
                filled(third.x - 5.0, 0.0, third.w + 10.0, third.h + 20.0, BACK),
            ])
            .rule(
                "a text without a color is white",
                Look::Ink(first, Some(Color::WHITE)),
            )
            .rule(
                "a text has its color, and is over the shapes before it",
                Look::Ink(second, Some(RED)),
            )
            .blank("a rectangle is over the texts before it", third),
    );
    all
}
