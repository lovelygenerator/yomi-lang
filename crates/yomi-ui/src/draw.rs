//! The shapes that draw a laid-out tree (`Laid::shapes`).

use yomi_sketch::gfx::{
    self, Color, Insets, Label, Paint, Point, Rect, Shape, Size, Sprite, Stroke, TextQuery,
    Transform, is_unset_color,
};

use crate::dates;
use crate::edit;
use crate::input::UiState;
use crate::layout::{
    CHECK_BOX, CHECK_GAP, Laid, Looks, NO_INSETS, Part, SLIDER_KNOB, WRAP_SLACK, inner,
    measure_text, name_of,
};
use crate::node::{Align, Kind};
use crate::style::{PartState, Style, UiHost};

/// The thickness of the bar of a slider.
const SLIDER_BAR: f64 = 6.0;
/// The space between a check's edge and its mark, as a share of its size.
const CHECK_INSET: f64 = 0.25;
/// The width of the bar at the side of a scroll, and the least height of it.
const SCROLL_BAR: f64 = 4.0;
const SCROLL_BAR_MIN: f64 = 16.0;
/// How far inside the second outline is.
const INNER: f64 = 4.0;
/// The width of the caret, and the height of the line under text that is being composed.
const CARET: f64 = 2.0;
/// The space between a notice and the edge of the screen.
const TOAST_MARGIN: f64 = 32.0;

/// The states that a part goes between: from the first to the second, by the share that has passed (1: it is there).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Now {
    pub from: PartState,
    pub to: PartState,
    pub share: f64,
}

/// What a part takes from the parts around it.
#[derive(Clone, Copy)]
struct Around {
    /// The color of the text.
    text: Color,
    /// The state of the button around it.
    button: Option<Now>,
}

/// The text of a text input as it is drawn, with the text that is being composed in it.
struct Written {
    text: String,
    /// The caret, in bytes of `text`, when it has the focus.
    caret: Option<usize>,
    /// The bytes of the text being composed.
    composed: std::ops::Range<usize>,
    /// How far the text is moved to the left to keep the caret in sight.
    shift: f64,
}

impl Laid {
    /// The shapes that draw the tree, in drawing order. Only `Rect`, `Image`, `Text` and `Clip` are used, besides
    /// `Polyline` and `Polygon` for the lines of `ui::graph` and what the script gave to `ui::canvas`, so a host that draws
    /// these four can show every tree without a graph and a canvas.
    pub fn shapes(&self, state: &UiState, host: &dyn UiHost) -> Vec<Shape> {
        let mut out = Vec::new();
        let around = Around {
            text: self.theme.text_color(),
            button: None,
        };
        let looks = self.looks(host);
        for i in 0..self.parts.len() {
            if i == 0 || self.parts[i].kind.is_front() {
                self.draw(i, state, looks, around, &mut out);
            }
        }
        self.draw_tooltip(state, looks, &mut out);
        out
    }

    fn looks<'a>(&'a self, host: &'a dyn UiHost) -> Looks<'a> {
        Looks {
            host,
            theme: &self.theme,
        }
    }

    fn name(&self, at: usize) -> &'static str {
        let p = &self.parts[at];
        name_of(&self.parts, p.id.as_deref(), &p.kind, p.owner)
    }

    /// The tooltip of the part under the pointer, else of the one that has the focus: below the part, or above it where
    /// there is no room.
    fn draw_tooltip(&self, state: &UiState, looks: Looks<'_>, out: &mut Vec<Shape>) {
        let Some(at) = state.pointed().and_then(|id| self.find(id)) else {
            return;
        };
        let of = |at: usize| self.parts[at].tooltip.as_deref().filter(|s| !s.is_empty());
        let owner = self.parts[at].owner;
        let Some(s) = of(at).or_else(|| of(owner?)) else {
            return;
        };
        let part = self.visible(at, state);
        let place = |size| self.next_to(part, size);
        draw_note(s, "tooltip", self.size.w / 2.0, looks, place, out);
    }

    /// Where the input method shows its candidates: below the caret of the text that has the focus. `None` when no text has
    /// it, and then the host turns the input method (or the keyboard on the screen) off.
    pub fn ime(&self, state: &UiState, host: &dyn UiHost) -> Option<Point> {
        let at = self.find(state.focused_part()?)?;
        let p = &self.parts[at];
        if !p.answers() || !p.kind.is_text() {
            return None;
        }
        let r = inner(&self.local(at, state), &p.padding);
        let written = p.written(state, host, r.w);
        let (start, row) = edit::line_of(&written.text, written.caret?);
        let before = &written.text[start..written.caret?];
        let x = r.x + p.width_of(host, before) - written.shift;
        let y = r.y + p.line_height() * (row + 1) as f64 - self.scroll_of(at, state);
        let (seen, own, k) = (
            self.scrolled(at, state),
            self.local(at, state),
            self.zoom_of(at),
        );
        Some(Point {
            x: seen.x + (x.clamp(r.x, r.x + r.w) - own.x) * k,
            y: seen.y + (y.clamp(r.y, r.y + r.h) - own.y) * k,
        })
    }

    fn draw(
        &self,
        at: usize,
        state: &UiState,
        looks: Looks<'_>,
        around: Around,
        out: &mut Vec<Shape>,
    ) {
        let p = &self.parts[at];
        let host = looks.host;
        let now = around.button.unwrap_or_else(|| state.now(p));
        let style = if p.kind.is_group() {
            Style::default()
        } else {
            let look = |state| looks.of_part(p, self.name(at), state);
            blend(look, now)
        };
        let rect = self.local(at, state);
        let text = style.text_color.unwrap_or(around.text);
        let r = inner(&rect, &p.padding);
        draw_box(&style, p.background(rect), out);
        if let Some(mark) = &style.cursor {
            let line = p.middle(host, mark, rect);
            let left = Rect {
                x: rect.x + p.text_size * 0.25,
                ..line
            };
            out.push(p.label(mark, text, Align::Start, left));
        }
        match &p.kind {
            Kind::Text(s, _, color, align) if !s.is_empty() => {
                let color = if is_unset_color(*color) { text } else { *color };
                out.push(p.label(s, color, *align, r));
            }
            Kind::Image(name, src, slice, tint, alpha) => {
                if r.w > 0.0 && r.h > 0.0 {
                    out.push(Shape::Image(Sprite {
                        src: *src,
                        slice: *slice,
                        tint: *tint,
                        alpha: *alpha,
                        ..sprite(name, r)
                    }));
                }
            }
            Kind::Gauge(value, max) => {
                let share = if *max > 0.0 {
                    (value / max).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let w = r.w * share;
                fill(style.accent, Rect { w, ..r }, out);
            }
            Kind::Check(on, caption) => {
                let b = p.background(rect);
                if *on {
                    let (dx, dy) = (b.w * CHECK_INSET, b.h * CHECK_INSET);
                    let mark = Rect {
                        x: b.x + dx,
                        y: b.y + dy,
                        w: b.w - dx * 2.0,
                        h: b.h - dy * 2.0,
                    };
                    fill(style.accent, mark, out);
                }
                if !caption.is_empty() {
                    let line = p.middle(host, caption, r);
                    let x = b.x + b.w + CHECK_GAP;
                    out.push(p.label(caption, text, Align::Start, Rect { x, ..line }));
                }
            }
            Kind::Slider(value, min, max, ..) => {
                let value = state.dragged(p).unwrap_or(*value);
                let share = if max > min {
                    ((value - min) / (max - min)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let w = SLIDER_KNOB.min(rect.w);
                let x = rect.x + (rect.w - w) * share;
                fill(style.accent, Rect { x, w, ..rect }, out);
            }
            Kind::Picker(options, index) => {
                let chosen = chosen(options, *index);
                let line = p.middle(host, chosen, r);
                out.push(p.label("‹", text, Align::Start, line));
                if !chosen.is_empty() {
                    out.push(p.label(chosen, text, Align::Center, line));
                }
                out.push(p.label("›", text, Align::End, line));
            }
            Kind::Dropdown(options, index) => {
                p.draw_opener(chosen(options, *index), text, host, r, out);
            }
            Kind::DatePicker(value, ..) => {
                p.draw_opener(&dates::text(value), text, host, r, out);
            }
            Kind::ColorPicker(value, _) => fill(Some(*value), r, out),
            Kind::TextInput(..) | Kind::TextArea(..) => {
                let top = self.scroll_of(at, state);
                self.draw_written(p, state, host, &style, text, top, r, out);
            }
            Kind::Canvas(shapes, _) => draw_canvas(shapes, rect, out),
            _ => {}
        }
        #[cfg(feature = "graph")]
        if let Some(graph) = &p.graph {
            graph.draw(rect, looks, text, out);
        }
        let around = Around {
            text,
            button: match p.kind {
                Kind::Button => Some(now),
                _ => around.button,
            },
        };
        let mut inside = Vec::new();
        let mut child = at + 1;
        while child < p.end {
            if !self.parts[child].kind.is_front() {
                self.draw(child, state, looks, around, &mut inside);
            }
            child = self.parts[child].end;
        }
        if p.kind == Kind::Scroll {
            self.draw_scroll_bar(at, state, style.accent, rect, &mut inside);
            if !inside.is_empty() && rect.w > 0.0 && rect.h > 0.0 {
                out.push(Shape::Clip(rect, inside));
            }
        } else if matches!(p.kind, Kind::Pan(..)) {
            // The view is from the layout to the screen around the pan, where the pan itself may be scrolled
            let mut view = self.view(at, state);
            view.by.x += rect.x - p.rect.x;
            view.by.y += rect.y - p.rect.y;
            let mut seen = Vec::with_capacity(inside.len());
            for s in inside {
                view.shape(s, host, &mut seen);
            }
            if !seen.is_empty() && rect.w > 0.0 && rect.h > 0.0 {
                out.push(Shape::Clip(rect, seen));
            }
        } else {
            out.append(&mut inside);
        }
    }

    fn draw_scroll_bar(
        &self,
        at: usize,
        state: &UiState,
        color: Option<Color>,
        r: Rect,
        out: &mut Vec<Shape>,
    ) {
        let hidden = self.max_scroll(at);
        if hidden <= 0.0 {
            return;
        }
        let h = (r.h * r.h / (r.h + hidden)).max(SCROLL_BAR_MIN).min(r.h);
        let bar = Rect {
            x: r.x + r.w - SCROLL_BAR,
            y: r.y + (r.h - h) * self.scroll_of(at, state) / hidden,
            w: SCROLL_BAR,
            h,
        };
        fill(color, bar, out);
    }

    #[expect(clippy::too_many_arguments)]
    fn draw_written(
        &self,
        p: &Part,
        state: &UiState,
        host: &dyn UiHost,
        style: &Style,
        color: Color,
        top: f64,
        r: Rect,
        out: &mut Vec<Shape>,
    ) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let written = p.written(state, host, r.w);
        let (Kind::TextInput(_, empty) | Kind::TextArea(_, empty, _)) = &p.kind else {
            return;
        };
        let (text, color) = if written.text.is_empty() {
            (empty.as_str(), self.theme.muted())
        } else {
            (written.text.as_str(), color)
        };
        let step = p.line_height();
        // A line of text is in the middle of a taller place
        let room = match p.kind {
            Kind::TextInput(..) => ((r.h - step) / 2.0).max(0.0),
            _ => 0.0,
        };
        let line = |row: usize| Rect {
            x: r.x - written.shift,
            y: r.y + room + step * row as f64 - top,
            w: r.w,
            h: step,
        };
        let mut inside = Vec::new();
        for (row, s) in text.split('\n').enumerate() {
            let at = line(row);
            if !s.is_empty() && at.y + step > r.y && at.y < r.y + r.h {
                inside.push(p.label(s, color, Align::Start, at));
            }
        }
        if let Some(caret) = written.caret {
            let (start, row) = edit::line_of(&written.text, caret);
            let x_of = |i: usize| p.width_of(host, &written.text[start..i.max(start)]);
            let at = line(row);
            let composed = Rect {
                x: at.x + x_of(written.composed.start),
                y: at.y + step - CARET,
                w: x_of(written.composed.end) - x_of(written.composed.start),
                h: CARET,
            };
            fill(style.accent, composed, &mut inside);
            let x = at.x + x_of(caret);
            fill(style.accent, Rect { x, w: CARET, ..at }, &mut inside);
        }
        if !inside.is_empty() {
            // The caret stands out of the text at both ends
            let clip = Rect {
                x: r.x - CARET,
                w: r.w + CARET * 2.0,
                ..r
            };
            out.push(Shape::Clip(clip, inside));
        }
    }
}

fn chosen(options: &[String], index: i64) -> &str {
    let chosen = usize::try_from(index).ok().and_then(|i| options.get(i));
    chosen.map_or("", String::as_str)
}

/// The look between two states.
fn blend(look: impl Fn(PartState) -> Style, now: Now) -> Style {
    let to = look(now.to);
    if now.share >= 1.0 || now.from == now.to {
        return to;
    }
    let from = look(now.from);
    let mix = |a: Color, b: Color| a.mix(b, now.share, yomi_std::color::Space::Srgb);
    let clear = |c: Color| Color { a: 0.0, ..c };
    // What only one of them has comes or goes as it gets clear
    let color = |a: Option<Color>, b: Option<Color>| match (a, b) {
        (Some(a), Some(b)) => Some(mix(a, b)),
        (None, Some(b)) => Some(mix(clear(b), b)),
        (Some(a), None) => Some(mix(a, clear(a))),
        (None, None) => None,
    };
    let stroke = |a: Option<Stroke>, b: Option<Stroke>| {
        let color = color(a.map(|s| s.color), b.map(|s| s.color))?;
        Some(Stroke { color, ..b.or(a)? })
    };
    Style {
        fill: color(from.fill, to.fill),
        stroke: stroke(from.stroke, to.stroke),
        inner: stroke(from.inner, to.inner),
        accent: color(from.accent, to.accent),
        text_color: match (from.text_color, to.text_color) {
            (Some(a), Some(b)) => Some(mix(a, b)),
            (_, b) => b,
        },
        ..to
    }
}

/// The shapes of a script, from the top-left corner of the part.
fn draw_canvas(shapes: &[Shape], r: Rect, out: &mut Vec<Shape>) {
    if shapes.is_empty() || r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    // Rectangles are moved one by one, so a color picker needs no `Group`
    let moved: Option<Vec<Shape>> = shapes
        .iter()
        .map(|s| match s {
            Shape::Rect(x, y, w, h, paint) => Some(Shape::Rect(r.x + x, r.y + y, *w, *h, *paint)),
            _ => None,
        })
        .collect();
    let inside = moved.unwrap_or_else(|| {
        let to = Transform {
            x: r.x,
            y: r.y,
            ..Transform::IDENTITY
        };
        vec![Shape::Group(shapes.to_vec(), to)]
    });
    out.push(Shape::Clip(r, inside));
}

/// A text on a background, at the place that `place` gives for its size.
fn draw_note(
    s: &str,
    name: &str,
    widest: f64,
    looks: Looks<'_>,
    place: impl Fn(Size) -> Point,
    out: &mut Vec<Shape>,
) {
    let style = looks.of(name, None, PartState::Normal);
    let padding = style.padding.unwrap_or(NO_INSETS);
    let (text_size, font) = looks.theme.text();
    let text_size = style.text_size.unwrap_or(text_size);
    let font = style.font.clone().or(font);
    let natural = measure_text(looks.host, s, text_size, font.as_deref(), None);
    let text = measure_text(looks.host, s, text_size, font.as_deref(), Some(widest));
    let (w, h) = (
        text.w + padding.left + padding.right,
        text.h + padding.top + padding.bottom,
    );
    let at = place(Size { w, h });
    let r = Rect {
        x: at.x,
        y: at.y,
        w,
        h,
    };
    draw_box(&style, r, out);
    let inside = inner(&r, &padding);
    out.push(Shape::Text(Label {
        color: style.text_color.unwrap_or(looks.theme.text_color()),
        anchor: gfx::Anchor::TopLeft,
        font,
        max_width: (natural.w > widest + WRAP_SLACK).then_some(inside.w),
        ..Label::new(s, inside.x, inside.y, text_size)
    }));
}

/// A notice (`ui::toast`) at the bottom of the screen.
pub(crate) fn draw_toast(s: &str, size: Size, looks: Looks<'_>, out: &mut Vec<Shape>) {
    if s.is_empty() {
        return;
    }
    let place = |note: Size| Point {
        x: (size.w - note.w) / 2.0,
        y: (size.h - note.h - TOAST_MARGIN).max(0.0),
    };
    draw_note(s, "toast", size.w * 0.75, looks, place, out);
}

/// The background of a look: the shadow, the color with the outlines, and the image over it.
fn draw_box(style: &Style, r: Rect, out: &mut Vec<Shape>) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    if let Some(s) = &style.shadow {
        let r = Rect {
            x: r.x + s.x,
            y: r.y + s.y,
            ..r
        };
        out.push(rect_shape(r, Some(s.color), None));
    }
    if style.fill.is_some() || style.stroke.is_some() {
        out.push(rect_shape(r, style.fill, style.stroke));
    }
    if style.inner.is_some() && r.w > INNER * 2.0 && r.h > INNER * 2.0 {
        let all = Insets {
            left: INNER,
            top: INNER,
            right: INNER,
            bottom: INNER,
        };
        out.push(rect_shape(inner(&r, &all), None, style.inner));
    }
    if let Some(image) = &style.image {
        out.push(Shape::Image(Sprite {
            slice: image.slice,
            tint: image.tint,
            ..sprite(&image.name, r)
        }));
    }
}

impl Part {
    /// Whether a person can press it or change it now.
    pub(crate) fn answers(&self) -> bool {
        self.enabled
            && !self.in_button
            && !self.behind
            && self.id.is_some()
            && self.kind.is_single()
    }

    /// Whether what is in it can be moved up and down.
    pub(crate) fn scrolls(&self) -> bool {
        matches!(self.kind, Kind::Scroll | Kind::TextArea(..))
    }

    /// The place of the background: of a slider the bar, of a check with a text the box.
    fn background(&self, r: Rect) -> Rect {
        let of_height = |h: f64| Rect {
            y: r.y + (r.h - h) / 2.0,
            h,
            ..r
        };
        match &self.kind {
            Kind::Slider(..) => of_height(SLIDER_BAR.min(r.h)),
            Kind::Check(_, caption) if !caption.is_empty() => Rect {
                w: CHECK_BOX,
                ..of_height(CHECK_BOX)
            },
            _ => r,
        }
    }

    /// The place of a line of text in the middle of the height of `r`.
    fn middle(&self, host: &dyn UiHost, s: &str, r: Rect) -> Rect {
        let line = measure_text(host, s, self.text_size, self.font.as_deref(), None);
        Rect {
            y: r.y + (r.h - line.h) / 2.0,
            ..r
        }
    }

    pub(crate) fn line_height(&self) -> f64 {
        self.text_size * Label::LINE_HEIGHT
    }

    /// The width of a part of a line, with the spaces at its end.
    pub(crate) fn width_of(&self, host: &dyn UiHost, s: &str) -> f64 {
        if s.is_empty() {
            return 0.0;
        }
        let width = |s: &str| {
            let query = TextQuery {
                s,
                size: self.text_size,
                font: self.font.as_deref(),
                max_width: None,
                line_height: Label::LINE_HEIGHT,
            };
            host.measure(&query).w
        };
        if s.ends_with(char::is_whitespace) {
            // Many fonts are measured without the spaces at the end of a line
            return width(&format!("{s}|")) - width("|");
        }
        width(s)
    }

    /// The text of a text input, and where it is moved to.
    fn written(&self, state: &UiState, host: &dyn UiHost, w: f64) -> Written {
        let value = match &self.kind {
            Kind::TextInput(value, _) | Kind::TextArea(value, ..) => value.as_str(),
            _ => "",
        };
        let Some(caret) = state.caret(self, value) else {
            return Written {
                text: value.to_string(),
                caret: None,
                composed: 0..0,
                shift: 0.0,
            };
        };
        let composed = state.composed();
        let mut text = value.to_string();
        text.insert_str(caret, composed);
        let end = caret + composed.len();
        let start = edit::line_of(&text, end).0;
        let x = self.width_of(host, &text[start..end]);
        Written {
            text,
            caret: Some(end),
            composed: caret..end,
            shift: (x - w).max(0.0),
        }
    }

    /// The caret of the place in a text input nearest to a point, from the top-left corner of its text.
    pub(crate) fn caret_at(
        &self,
        state: &UiState,
        host: &dyn UiHost,
        w: f64,
        at: Point,
    ) -> Option<usize> {
        let (Kind::TextInput(value, _) | Kind::TextArea(value, ..)) = &self.kind else {
            return None;
        };
        let shift = self.written(state, host, w).shift;
        let last = value.matches('\n').count();
        let row = match self.kind {
            Kind::TextArea(..) => (at.y / self.line_height()).max(0.0) as usize,
            _ => 0,
        };
        let width = |s: &str| self.width_of(host, s);
        Some(edit::nearest(value, row.min(last), at.x + shift, width))
    }

    /// The text of a part that opens something, with a mark at the right.
    fn draw_opener(&self, s: &str, color: Color, host: &dyn UiHost, r: Rect, out: &mut Vec<Shape>) {
        let line = self.middle(host, s, r);
        if !s.is_empty() {
            out.push(self.label(s, color, Align::Start, line));
        }
        let mark = Label {
            anchor: gfx::Anchor::Right,
            color,
            font: self.font.clone(),
            ..Label::new("▼", r.x + r.w, r.y + r.h / 2.0, self.text_size * 0.6)
        };
        out.push(Shape::Text(mark));
    }

    fn label(&self, s: &str, color: Color, align: Align, r: Rect) -> Shape {
        let (x, anchor, align) = match align {
            Align::Start | Align::Stretch => (r.x, gfx::Anchor::TopLeft, gfx::Align::Start),
            Align::Center => (r.x + r.w / 2.0, gfx::Anchor::Top, gfx::Align::Center),
            Align::End => (r.x + r.w, gfx::Anchor::TopRight, gfx::Align::End),
        };
        Shape::Text(Label {
            color,
            anchor,
            align,
            font: self.font.clone(),
            max_width: self.wraps.then_some(r.w),
            ..Label::new(s, x, r.y, self.text_size)
        })
    }
}

fn sprite(name: &str, r: Rect) -> Sprite {
    Sprite {
        w: Some(r.w),
        h: Some(r.h),
        ..Sprite::new(name, r.x, r.y)
    }
}

fn rect_shape(r: Rect, fill: Option<Color>, stroke: Option<Stroke>) -> Shape {
    Shape::Rect(r.x, r.y, r.w, r.h, Paint { fill, stroke })
}

fn fill(color: Option<Color>, r: Rect, out: &mut Vec<Shape>) {
    if let Some(color) = color
        && r.w > 0.0
        && r.h > 0.0
    {
        out.push(rect_shape(r, Some(color), None));
    }
}
