//! The samples for hosts, drawn by a small renderer: one that keeps the rules passes, and one that breaks a rule is told.
#![cfg(feature = "samples")]

use yomi_sketch::gfx::{
    Align, Anchor, Color, Label, Paint, Point, Rect, Shape, Size, Sprite, TextQuery,
    estimate_text_size, is_unset_color,
};
use yomi_ui::samples::{self, SampleImage};
use yomi_ui::{Kind, Node, PlainHost, UiState, layout};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Fault {
    None,
    ImagesLast,
    TextLast,
    NoClip,
    InnerClipOnly,
    OutlineInside,
    OutlineUnderFill,
    ImageInItsOwnSize,
    ImageUpsideDown,
    NoSource,
    NoSlices,
    NoTint,
    NoAlpha,
    AnchorIgnored,
    AlignIgnored,
    WrapIgnored,
    LargerFont,
    UnsetIsClear,
    StopsAtMissing,
}

const FAULTS: [Fault; 18] = [
    Fault::ImagesLast,
    Fault::TextLast,
    Fault::NoClip,
    Fault::InnerClipOnly,
    Fault::OutlineInside,
    Fault::OutlineUnderFill,
    Fault::ImageInItsOwnSize,
    Fault::ImageUpsideDown,
    Fault::NoSource,
    Fault::NoSlices,
    Fault::NoTint,
    Fault::NoAlpha,
    Fault::AnchorIgnored,
    Fault::AlignIgnored,
    Fault::WrapIgnored,
    Fault::LargerFont,
    Fault::UnsetIsClear,
    Fault::StopsAtMissing,
];

struct Screen {
    fault: Fault,
    scale: f64,
    columns: u32,
    pixels: Vec<Color>,
    images: Vec<SampleImage>,
}

fn overlap(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    Rect {
        x,
        y,
        w: (a.x + a.w).min(b.x + b.w) - x,
        h: (a.y + a.h).min(b.y + b.h) - y,
    }
}

impl Screen {
    fn draw(size: Size, shapes: &[Shape], scale: f64, fault: Fault) -> Screen {
        let (columns, rows) = (
            (size.w * scale).round() as u32,
            (size.h * scale).round() as u32,
        );
        let mut screen = Screen {
            fault,
            scale,
            columns,
            pixels: vec![Color::BLACK; (columns * rows) as usize],
            images: samples::images(),
        };
        let all = Rect {
            x: 0.0,
            y: 0.0,
            w: size.w,
            h: size.h,
        };
        screen.shapes(shapes, all);
        screen
    }

    fn check(sample: &samples::Sample, scale: f64, fault: Fault) -> Vec<samples::Miss> {
        let screen = Screen::draw(sample.size, &sample.shapes, scale, fault);
        sample.check(scale, |x, y| {
            let c = screen.pixels[(y * screen.columns + x) as usize];
            [c.r, c.g, c.b, c.a].map(|v| (v * 255.0).round() as u8)
        })
    }

    fn shapes(&mut self, shapes: &[Shape], clip: Rect) -> bool {
        let mut shapes: Vec<&Shape> = shapes.iter().collect();
        match self.fault {
            Fault::ImagesLast => shapes.sort_by_key(|s| matches!(s, Shape::Image(_))),
            Fault::TextLast => shapes.sort_by_key(|s| matches!(s, Shape::Text(_))),
            _ => {}
        }
        shapes.into_iter().all(|s| self.shape(s, clip))
    }

    /// Whether to go on.
    fn shape(&mut self, shape: &Shape, clip: Rect) -> bool {
        match shape {
            Shape::Rect(x, y, w, h, paint) => self.rect([*x, *y, *w, *h], *paint, clip),
            Shape::Image(s) => return self.image(s, clip),
            Shape::Text(l) => self.text(l, clip),
            Shape::Clip(r, inner) => {
                let clip = match self.fault {
                    Fault::NoClip => clip,
                    Fault::InnerClipOnly => *r,
                    _ => overlap(clip, *r),
                };
                return self.shapes(inner, clip);
            }
            Shape::Polyline(points, stroke) => {
                for w in points.windows(2) {
                    let half = stroke.width / 2.0;
                    let (x, y) = (w[0].x.min(w[1].x), w[0].y.min(w[1].y));
                    let (dx, dy) = ((w[1].x - w[0].x).abs(), (w[1].y - w[0].y).abs());
                    // The samples have only level and upright lines
                    let (x, y, w, h) = if dy == 0.0 {
                        (x, y - half, dx, stroke.width)
                    } else {
                        (x - half, y, stroke.width, dy)
                    };
                    self.fill(Rect { x, y, w, h }, clip, |_, _| stroke.color);
                }
            }
            Shape::Polygon(points, paint) => {
                let color = paint.fill.unwrap();
                let clear = Color { a: 0.0, ..color };
                let next = |i: usize| points[(i + 1) % points.len()];
                self.fill(clip, clip, |x, y| {
                    let side = |(i, a): (usize, &Point)| {
                        let b = next(i);
                        (b.x - a.x) * (y - a.y) > (b.y - a.y) * (x - a.x)
                    };
                    let inside = points.iter().enumerate().map(side);
                    let sides = inside.filter(|s| *s).count();
                    if sides == 0 || sides == points.len() {
                        color
                    } else {
                        clear
                    }
                });
            }
            s => panic!("{s:?}"),
        }
        true
    }

    /// Mixes `color` at the centers of the pixels in `r`.
    fn fill(&mut self, r: Rect, clip: Rect, color: impl Fn(f64, f64) -> Color) {
        let r = overlap(r, clip);
        for i in 0..self.pixels.len() {
            let (column, row) = (i as u32 % self.columns, i as u32 / self.columns);
            let x = (f64::from(column) + 0.5) / self.scale;
            let y = (f64::from(row) + 0.5) / self.scale;
            if x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h {
                let c = color(x, y);
                let back = self.pixels[i];
                let mix = |from: f64, to: f64| from + (to - from) * c.a;
                self.pixels[i] = Color::rgb(mix(back.r, c.r), mix(back.g, c.g), mix(back.b, c.b));
            }
        }
    }

    fn rect(&mut self, [x, y, w, h]: [f64; 4], paint: Paint, clip: Rect) {
        let paint = if self.fault == Fault::UnsetIsClear {
            paint
        } else {
            paint.resolved()
        };
        let edge = |x, y, w, h| Rect { x, y, w, h };
        if self.fault != Fault::OutlineUnderFill
            && let Some(c) = paint.fill
        {
            self.fill(edge(x, y, w, h), clip, |_, _| c);
        }
        if let Some(s) = paint.stroke {
            let t = s.width;
            let d = if self.fault == Fault::OutlineInside {
                0.0
            } else {
                t / 2.0
            };
            let (x, y, w, h) = (x - d, y - d, w + d * 2.0, h + d * 2.0);
            for r in [
                edge(x, y, w, t),
                edge(x, y + h - t, w, t),
                edge(x, y + t, t, h - t * 2.0),
                edge(x + w - t, y + t, t, h - t * 2.0),
            ] {
                self.fill(r, clip, |_, _| s.color);
            }
        }
        if self.fault == Fault::OutlineUnderFill
            && let Some(c) = paint.fill
        {
            self.fill(edge(x, y, w, h), clip, |_, _| c);
        }
    }

    fn image(&mut self, s: &Sprite, clip: Rect) -> bool {
        let Some(image) = self.images.iter().find(|i| i.name == s.name).cloned() else {
            return self.fault != Fault::StopsAtMissing;
        };
        let size = Size {
            w: f64::from(image.width),
            h: f64::from(image.height),
        };
        let mut s = s.clone();
        match self.fault {
            Fault::ImageInItsOwnSize => (s.w, s.h) = (None, None),
            Fault::NoSource => s.src = None,
            Fault::NoSlices => s.slice = None,
            Fault::NoTint => s.tint = Color::WHITE,
            Fault::NoAlpha => s.alpha = 1.0,
            _ => {}
        }
        for p in s.pieces(size) {
            let (Some(w), Some(h), Some(from)) = (p.w, p.h, p.src) else {
                panic!("{p:?}")
            };
            let to = Rect {
                x: p.x,
                y: p.y,
                w,
                h,
            };
            let upside_down = self.fault == Fault::ImageUpsideDown;
            self.fill(to, clip, |x, y| {
                let across = (x - to.x) / to.w;
                let mut down = (y - to.y) / to.h;
                if upside_down {
                    down = 1.0 - down;
                }
                let column = (from.x + from.w * across) as u32;
                let row = (from.y + from.h * down) as u32;
                let at = (row.min(image.height - 1) * image.width + column) as usize * 4;
                let v = |i: usize| f64::from(image.rgba[at + i]) / 255.0;
                Color {
                    r: v(0) * p.tint.r,
                    g: v(1) * p.tint.g,
                    b: v(2) * p.tint.b,
                    a: v(3) * p.tint.a * p.alpha,
                }
            });
        }
        true
    }

    /// Every letter is a block in the box that the estimate gives it. The lines break at the spaces.
    fn text(&mut self, l: &Label, clip: Rect) {
        let size = if self.fault == Fault::LargerFont {
            l.size * 1.5
        } else {
            l.size
        };
        let max = l.max_width.filter(|_| self.fault != Fault::WrapIgnored);
        let width = |s: &str| {
            let q = TextQuery {
                s,
                size,
                font: None,
                max_width: None,
                line_height: l.line_height,
            };
            estimate_text_size(&q).w
        };
        let mut lines: Vec<String> = Vec::new();
        for para in l.s.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let longer = if line.is_empty() {
                    word.to_string()
                } else {
                    format!("{line} {word}")
                };
                if max.is_some_and(|m| width(&longer) > m) && !line.is_empty() {
                    lines.push(std::mem::replace(&mut line, word.to_string()));
                } else {
                    line = longer;
                }
            }
            lines.push(line);
        }
        let widest = lines.iter().map(|s| width(s)).fold(0.0, f64::max);
        let left = match l.anchor {
            _ if self.fault == Fault::AnchorIgnored => l.x,
            Anchor::Top => l.x - widest / 2.0,
            Anchor::TopRight => l.x - widest,
            _ => l.x,
        };
        let color = if is_unset_color(l.color) && self.fault != Fault::UnsetIsClear {
            Color::WHITE
        } else {
            l.color
        };
        let step = size * l.line_height;
        for (row, line) in lines.iter().enumerate() {
            let start = match l.align {
                _ if self.fault == Fault::AlignIgnored => left,
                Align::Start => left,
                Align::Center => left + (widest - width(line)) / 2.0,
                Align::End => left + widest - width(line),
            };
            for (i, _) in line.char_indices().filter(|(_, c)| *c != ' ') {
                let block = Rect {
                    x: start + size * (0.5 * i as f64 + 0.05),
                    y: l.y + step * row as f64 + size * 0.2,
                    w: size * 0.4,
                    h: size * 0.8,
                };
                self.fill(block, clip, |_, _| color);
            }
        }
    }
}

// @spec: pkg-ui.shapes.order pkg-ui.host.scale
#[test]
fn a_renderer_that_keeps_the_rules_passes_at_every_scale() {
    for scale in [1.0, 1.5, 2.0, 3.0] {
        for sample in samples::all(&PlainHost) {
            let misses = Screen::check(&sample, scale, Fault::None);
            assert!(misses.is_empty(), "{} × {scale}: {misses:?}", sample.name);
        }
    }
}

// @spec: pkg-ui.check.points
#[test]
fn a_renderer_that_breaks_a_rule_is_told() {
    let all = samples::all(&PlainHost);
    for fault in FAULTS {
        let told = all.iter().any(|s| !Screen::check(s, 1.0, fault).is_empty());
        assert!(told, "{fault:?}");
    }
    let order = all.iter().find(|s| s.name == "order").unwrap();
    let miss = &Screen::check(order, 1.0, Fault::ImagesLast)[0];
    assert_eq!(
        miss.to_string(),
        "a rectangle is over the images before it (at 35, 30: rgb 255 255 255)"
    );
}

/// What `spec/packages/ui.md` promises of the shapes.
fn keeps_the_promises(shapes: &[Shape]) {
    for s in shapes {
        match s {
            Shape::Rect(_, _, w, h, _) => assert!(*w > 0.0 && *h > 0.0, "{s:?}"),
            Shape::Image(i) => assert!(i.w > Some(0.0) && i.h > Some(0.0), "{s:?}"),
            Shape::Text(l) => {
                assert!(
                    !l.s.is_empty() && l.line_height == Label::LINE_HEIGHT,
                    "{s:?}"
                );
            }
            Shape::Clip(r, inner) => {
                assert!(r.w > 0.0 && r.h > 0.0 && !inner.is_empty(), "{s:?}");
                keeps_the_promises(inner);
            }
            s => panic!("{s:?}"),
        }
    }
}

// @spec: pkg-ui.shapes.positive-size pkg-ui.shapes.text
#[test]
fn parts_without_an_area_or_letters_give_no_shapes() {
    let part = |kind: Kind| Node::new(kind);
    let small = |kind: Kind| Node {
        width: Some(0.0),
        height: Some(0.0),
        selected: true,
        ..Node::new(kind)
    };
    let text = |s: &str| Kind::Text(s.into(), 20.0, Color::WHITE, yomi_ui::Align::Start);
    let kinds = [
        text(""),
        text("a"),
        Kind::Image("none.png".into(), None, None, Color::WHITE, 1.0),
        Kind::Gauge(1.0, 2.0),
        Kind::Button,
        Kind::Check(true, String::new()),
        Kind::Slider(1.0, 0.0, 2.0, 1.0, false),
        Kind::Area,
        Kind::Picker(vec![String::new()], 0),
        Kind::Panel,
    ];
    let mut root = part(Kind::Column);
    for kind in kinds {
        let mut scroll = small(Kind::Scroll);
        scroll.children = vec![part(kind.clone())];
        root.children
            .extend([small(kind.clone()), part(kind), scroll]);
    }
    let size = Size { w: 300.0, h: 200.0 };
    let shapes = layout(&root, size, &UiState::default(), &PlainHost)
        .shapes(&UiState::default(), &PlainHost);
    assert!(shapes.len() > 5);
    keeps_the_promises(&shapes);
}

#[cfg(feature = "graph")]
#[test]
fn a_host_that_draws_lines_passes_and_one_without_them_is_told() {
    for scale in [1.0, 2.0] {
        for sample in samples::lines() {
            let misses = Screen::check(&sample, scale, Fault::None);
            assert!(misses.is_empty(), "{}: {misses:?}", sample.name);
            let mut without = sample.clone();
            without
                .shapes
                .retain(|s| !matches!(s, Shape::Polyline(..) | Shape::Polygon(..)));
            let misses = Screen::check(&without, scale, Fault::None);
            assert!(!misses.is_empty(), "{}", sample.name);
        }
    }
}
