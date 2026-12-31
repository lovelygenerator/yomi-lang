//! Tweens, timelines and players as plain Rust values: the same rules as the scripts' `tween`, usable without a VM and
//! saved with `serde`.

use crate::prelude::*;

use core::fmt;

use serde::{Deserialize, Serialize};

use yomi_core::{Fixed, FromValue, IntoValue, StructValue, Ty, Value, YomiType};

use super::ease::Ease;
use crate::color::{Color, Matrix};
use crate::geom::{Rect, Vec2};

/// A value that can be interpolated: the Rust side of the scripts' built-in trait `Lerp`. The results are the same as the
/// scripts' `a.lerp(b, x)`.
pub trait Lerp: Clone {
    /// The value between `self` (`x` = 0) and `other` (`x` = 1).
    fn lerp(&self, other: &Self, x: f64) -> Self;
}

impl Lerp for f64 {
    fn lerp(&self, other: &f64, x: f64) -> f64 {
        self + (other - self) * x
    }
}

impl Lerp for i64 {
    /// Rounded to the nearest integer (halves away from zero); `other` or `self`, whichever is nearer, when out of range.
    fn lerp(&self, other: &i64, x: f64) -> i64 {
        yomi_core::checked_lerp_int(*self, *other, x).unwrap_or(if x >= 0.5 {
            *other
        } else {
            *self
        })
    }
}

impl Lerp for Fixed {
    /// Rounded to the nearest value (halves away from zero); `other` or `self`, whichever is nearer, when out of range.
    fn lerp(&self, other: &Fixed, x: f64) -> Fixed {
        self.checked_lerp(*other, x)
            .unwrap_or(if x >= 0.5 { *other } else { *self })
    }
}

impl Lerp for Vec2 {
    fn lerp(&self, other: &Vec2, x: f64) -> Vec2 {
        Vec2 {
            x: self.x.lerp(&other.x, x),
            y: self.y.lerp(&other.y, x),
        }
    }
}

impl Lerp for Rect {
    fn lerp(&self, other: &Rect, x: f64) -> Rect {
        Rect {
            x: self.x.lerp(&other.x, x),
            y: self.y.lerp(&other.y, x),
            w: self.w.lerp(&other.w, x),
            h: self.h.lerp(&other.h, x),
        }
    }
}

impl Lerp for Color {
    /// Componentwise in sRGB, clamped to `0.0..=1.0` (`color::mix` with `Srgb`).
    fn lerp(&self, other: &Color, x: f64) -> Color {
        self.mix(*other, x, crate::color::Space::Srgb)
    }
}

impl Lerp for Matrix {
    fn lerp(&self, other: &Matrix, x: f64) -> Matrix {
        Matrix::lerp(self, other, x)
    }
}

/// Why a tween or timeline could not be built or read. [`TweenError::code`] is the error code of the scripts.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum TweenError {
    /// A length or time is negative (`tween.negative_time`).
    NegativeTime {
        /// The argument.
        arg: &'static str,
        /// The value.
        value: f64,
    },
    /// A count is below 1 (`tween.bad_count`).
    BadCount(i64),
    /// An easing with bad data (`tween.bad_ease`).
    BadEase(Ease),
    /// The length of something without end, or something without end where it cannot be (`tween.endless`).
    Endless,
    /// No tween has the name (`tween.unknown_channel`).
    UnknownChannel(String),
}

impl TweenError {
    /// The error code (`tween.negative_time` and so on).
    pub fn code(&self) -> &'static str {
        match self {
            TweenError::NegativeTime { .. } => "tween.negative_time",
            TweenError::BadCount(_) => "tween.bad_count",
            TweenError::BadEase(_) => "tween.bad_ease",
            TweenError::Endless => "tween.endless",
            TweenError::UnknownChannel(_) => "tween.unknown_channel",
        }
    }
}

impl fmt::Display for TweenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TweenError::NegativeTime { arg, value } => {
                write!(f, "`{arg}` must not be negative: {value}")
            }
            TweenError::BadCount(n) => write!(f, "the count must be 1 or more: {n}"),
            TweenError::BadEase(e) => write!(f, "invalid easing `{e}`"),
            TweenError::Endless => f.write_str("it does not end"),
            TweenError::UnknownChannel(n) => write!(f, "no tween is named `{n}`"),
        }
    }
}

impl core::error::Error for TweenError {}

fn time(arg: &'static str, value: f64) -> Result<f64, TweenError> {
    if value < 0.0 {
        Err(TweenError::NegativeTime { arg, value })
    } else {
        Ok(value)
    }
}

fn count(n: i64) -> Result<i64, TweenError> {
    if n < 1 {
        Err(TweenError::BadCount(n))
    } else {
        Ok(n)
    }
}

/// The timing of a tween without its values (`tween::Timing`): the sections' lengths and easings, the delay, the plays and
/// the direction.
#[derive(Debug, Clone, PartialEq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "tween")]
#[non_exhaustive]
pub struct Timing {
    /// The length of each section, in seconds (not negative).
    pub secs: Vec<f64>,
    /// The easing of each section (as many as `secs`).
    pub eases: Vec<Ease>,
    /// The seconds before it starts (once, before the plays).
    pub delay: f64,
    /// How many times it plays (0: without end).
    pub plays: i64,
    /// Whether one play goes forward and then back along the same way.
    pub yoyo: bool,
    /// Whether it plays from its end back to its start (only for a tween that ends).
    pub reverse: bool,
}

/// Where a time falls: the value is `values[from].lerp(values[to], x)` where `values` is the start and then the end of each
/// section.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Pos {
    /// The index of the value before.
    pub from: usize,
    /// The index of the value after.
    pub to: usize,
    /// How far between them (eased).
    pub x: f64,
}

impl Pos {
    const fn at(i: usize) -> Pos {
        Pos {
            from: i,
            to: i,
            x: 0.0,
        }
    }
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            secs: Vec::new(),
            eases: Vec::new(),
            delay: 0.0,
            plays: 1,
            yoyo: false,
            reverse: false,
        }
    }
}

impl Timing {
    fn base(&self) -> f64 {
        self.secs.iter().sum()
    }

    fn cycle(&self) -> f64 {
        if self.yoyo {
            2.0 * self.base()
        } else {
            self.base()
        }
    }

    fn plays_length(&self) -> Option<f64> {
        (self.plays > 0).then(|| self.cycle() * self.plays as f64)
    }

    /// The whole length including the delay (`None` without end).
    pub fn length(&self) -> Option<f64> {
        self.plays_length().map(|l| self.delay + l)
    }

    /// Where time `t` falls. `flip` plays it backwards once more (as the second half of a mirrored timeline).
    pub fn locate(&self, t: f64, flip: bool) -> Pos {
        let t = t - self.delay;
        match self.plays_length() {
            Some(total) if self.reverse != flip => self.forward(total - t),
            _ => self.forward(t),
        }
    }

    fn forward(&self, t: f64) -> Pos {
        let n = self.secs.len();
        if t < 0.0 {
            return Pos::at(0);
        }
        let base = self.base();
        if base == 0.0 {
            return Pos::at(n);
        }
        if let Some(total) = self.plays_length()
            && t >= total
        {
            return Pos::at(if self.yoyo { 0 } else { n });
        }
        let mut u = t % self.cycle();
        if self.yoyo && u >= base {
            u = 2.0 * base - u;
        }
        let mut acc = 0.0;
        for (i, (secs, ease)) in self.secs.iter().zip(&self.eases).enumerate() {
            if u < acc + secs {
                return Pos {
                    from: i,
                    to: i + 1,
                    x: ease.apply((u - acc) / secs),
                };
            }
            acc += secs;
        }
        Pos::at(n)
    }
}

/// A tween (`tween::Track<T>`): a value that changes with time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Track<T> {
    /// The value at the start.
    pub start: T,
    /// The value at the end of each section.
    pub ends: Vec<T>,
    /// The timing.
    pub timing: Timing,
}

impl<T: Lerp> Track<T> {
    /// A tween that starts at `value` and has no sections.
    pub fn from(value: T) -> Track<T> {
        Track {
            start: value,
            ends: Vec::new(),
            timing: Timing::default(),
        }
    }

    /// The value at the end of the sections.
    pub fn end(&self) -> &T {
        self.ends.last().unwrap_or(&self.start)
    }

    /// Adds a section: `secs` seconds to `value`.
    pub fn to(mut self, value: T, secs: f64, ease: Ease) -> Result<Track<T>, TweenError> {
        let secs = time("secs", secs)?;
        let ease = ease.validate().map_err(|e| TweenError::BadEase(e.0))?;
        self.ends.push(value);
        self.timing.secs.push(secs);
        self.timing.eases.push(ease);
        Ok(self)
    }

    /// Adds a section that stays at the end value for `secs` seconds.
    pub fn hold(self, secs: f64) -> Result<Track<T>, TweenError> {
        let end = self.end().clone();
        self.to(end, secs, Ease::Linear)
    }

    /// Waits `secs` seconds before it starts (once, before the plays).
    pub fn delay(mut self, secs: f64) -> Result<Track<T>, TweenError> {
        self.timing.delay = time("secs", secs)?;
        Ok(self)
    }

    /// Plays `n` times (1 or more).
    pub fn repeat(mut self, n: i64) -> Result<Track<T>, TweenError> {
        self.timing.plays = count(n)?;
        Ok(self)
    }

    /// Plays without end.
    pub fn forever(mut self) -> Track<T> {
        self.timing.plays = 0;
        self
    }

    /// Makes one play go forward and then back along the same way.
    pub fn yoyo(mut self) -> Track<T> {
        self.timing.yoyo = true;
        self
    }

    /// The value at time `t` (seconds from its start).
    pub fn at(&self, t: f64) -> T {
        self.value_at(self.timing.locate(t, false))
    }

    /// The value at a [`Pos`].
    pub fn value_at(&self, p: Pos) -> T {
        let v = |i: usize| {
            if i == 0 {
                &self.start
            } else {
                &self.ends[i - 1]
            }
        };
        if p.from == p.to {
            v(p.from).clone()
        } else {
            v(p.from).lerp(v(p.to), p.x)
        }
    }

    /// The whole length (`None` without end).
    pub fn length(&self) -> Option<f64> {
        self.timing.length()
    }

    /// Whether `t` is at or past the end (`false` without end).
    pub fn done(&self, t: f64) -> bool {
        self.length().is_some_and(|l| t >= l)
    }
}

impl<T: Lerp + core::ops::Add<Output = T>> Track<T> {
    /// Adds a section: `secs` seconds from the end value `e` to `e + delta`.
    pub fn by(self, delta: T, secs: f64, ease: Ease) -> Result<Track<T>, TweenError> {
        let to = self.end().clone() + delta;
        self.to(to, secs, ease)
    }
}

/// A named moment in a timeline (`tween::Mark`).
#[derive(Debug, Clone, PartialEq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "tween")]
#[non_exhaustive]
pub struct Mark {
    /// The name.
    pub name: String,
    /// The time from the start of the timeline.
    pub at: f64,
}

/// The least size of a [`Mark`] or a [`Slot`] in a script, without its name.
const ITEM_BYTES: usize = 40;

/// One named tween in a [`Layout`] (`tween::Slot`).
#[derive(Debug, Clone, PartialEq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "tween")]
#[non_exhaustive]
pub struct Slot {
    /// The name.
    pub name: String,
    /// When it starts.
    pub at: f64,
    /// The index of its tween in the timeline's tweens.
    pub track: i64,
    /// Whether it plays backwards (the second half of a mirrored timeline).
    pub flip: bool,
    /// The whole length of its tween (`None` without end).
    pub length: Option<f64>,
}

/// How a timeline lays out its tweens and marks in time, without their values (`tween::Layout`).
#[derive(Debug, Clone, PartialEq, YomiType, Serialize, Deserialize)]
#[yomi(namespace = "tween")]
#[non_exhaustive]
pub struct Layout {
    /// The named tweens, in the order they were added.
    pub slots: Vec<Slot>,
    /// The marks, in the order they were added.
    pub marks: Vec<Mark>,
    /// How many tweens the timeline has.
    pub tracks: i64,
    /// The length of one play.
    pub span: f64,
    /// Whether a tween inside does not end.
    pub endless: bool,
    /// Whether it repeats without end (`cycle_forever`).
    pub looped: bool,
}

impl Layout {
    fn empty(span: f64) -> Layout {
        Layout {
            slots: Vec::new(),
            marks: Vec::new(),
            tracks: 0,
            span,
            endless: false,
            looped: false,
        }
    }

    /// One named tween with this timing, starting at 0.
    pub fn track(name: &str, timing: &Timing) -> Layout {
        let length = timing.length();
        Layout {
            slots: vec![Slot {
                name: name.to_string(),
                at: 0.0,
                track: 0,
                flip: false,
                length,
            }],
            tracks: 1,
            span: length.unwrap_or(0.0),
            endless: length.is_none(),
            ..Layout::empty(0.0)
        }
    }

    /// Nothing for `secs` seconds.
    pub fn wait(secs: f64) -> Result<Layout, TweenError> {
        Ok(Layout::empty(time("secs", secs)?))
    }

    /// A mark at 0 and length 0.
    pub fn mark(name: &str) -> Layout {
        Layout {
            marks: vec![Mark {
                name: name.to_string(),
                at: 0.0,
            }],
            ..Layout::empty(0.0)
        }
    }

    fn arrange(
        items: Vec<Layout>,
        start: impl Fn(usize, f64) -> f64,
        may_be_endless: impl Fn(usize, usize) -> bool,
    ) -> Result<Layout, TweenError> {
        let n = items.len();
        let mut out = Layout::empty(0.0);
        let mut last_end = 0.0;
        for (i, item) in items.into_iter().enumerate() {
            if item.looped || (item.endless && !may_be_endless(i, n)) {
                return Err(TweenError::Endless);
            }
            let at = start(i, last_end);
            out.slots.extend(item.slots.into_iter().map(|s| Slot {
                at: s.at + at,
                track: s.track + out.tracks,
                ..s
            }));
            out.marks
                .extend(item.marks.into_iter().map(|m| Mark { at: m.at + at, ..m }));
            out.tracks += item.tracks;
            last_end = at + item.span;
            out.span = out.span.max(last_end);
            out.endless |= item.endless;
        }
        Ok(out)
    }

    /// One after another. Only the last may be without end.
    pub fn seq(items: Vec<Layout>) -> Result<Layout, TweenError> {
        Layout::arrange(items, |_, prev| prev, |i, n| i + 1 == n)
    }

    /// All at once.
    pub fn par(items: Vec<Layout>) -> Result<Layout, TweenError> {
        Layout::arrange(items, |_, _| 0.0, |_, _| true)
    }

    /// The `i`-th at `i × step`.
    pub fn stagger(step: f64, items: Vec<Layout>) -> Result<Layout, TweenError> {
        let step = time("step", step)?;
        Layout::arrange(items, |i, _| step * i as f64, |_, _| true)
    }

    /// Repeats `n` times (1 or more).
    pub fn cycle(self, n: i64) -> Result<Layout, TweenError> {
        let n = count(n)?;
        if self.endless || self.looped {
            return Err(TweenError::Endless);
        }
        let mut out = Layout {
            span: self.span * n as f64,
            tracks: self.tracks,
            ..Layout::empty(0.0)
        };
        let plays = if self.slots.is_empty() && self.marks.is_empty() {
            0
        } else {
            n
        };
        for k in 0..plays {
            let shift = self.span * k as f64;
            out.slots.extend(self.slots.iter().map(|s| Slot {
                at: s.at + shift,
                ..s.clone()
            }));
            out.marks.extend(self.marks.iter().map(|m| Mark {
                at: m.at + shift,
                ..m.clone()
            }));
        }
        Ok(out)
    }

    /// Repeats without end. A timeline without end or of length 0 is [`TweenError::Endless`].
    pub fn cycle_forever(self) -> Result<Layout, TweenError> {
        if self.endless || self.looped || self.span == 0.0 {
            return Err(TweenError::Endless);
        }
        Ok(Layout {
            looped: true,
            ..self
        })
    }

    /// Plays forward and then from the end back to the start (twice as long).
    pub fn mirror(mut self) -> Result<Layout, TweenError> {
        if self.endless || self.looped {
            return Err(TweenError::Endless);
        }
        let s = self.span;
        let back: Vec<Slot> = self
            .slots
            .iter()
            .rev()
            .map(|slot| {
                let len = slot.length.ok_or(TweenError::Endless)?;
                Ok(Slot {
                    at: 2.0 * s - (slot.at + len),
                    flip: !slot.flip,
                    ..slot.clone()
                })
            })
            .collect::<Result<_, TweenError>>()?;
        let marks: Vec<Mark> = self
            .marks
            .iter()
            .rev()
            .map(|m| Mark {
                at: 2.0 * s - m.at,
                ..m.clone()
            })
            .collect();
        self.slots.extend(back);
        self.marks.extend(marks);
        self.span = 2.0 * s;
        Ok(self)
    }

    /// Which tween gives the value named `name` at time `t`: its index, the time from its start and whether it plays
    /// backwards. `None` when no tween has the name.
    pub fn pick(&self, name: &str, t: f64) -> Option<(usize, f64, bool)> {
        let t = if self.looped && t >= 0.0 && self.span > 0.0 {
            t % self.span
        } else {
            t
        };
        let mut started: Option<&Slot> = None;
        let mut first: Option<&Slot> = None;
        for s in self.slots.iter().filter(|s| s.name == name) {
            if first.is_none_or(|f| s.at < f.at) {
                first = Some(s);
            }
            if s.at <= t && started.is_none_or(|b| s.at >= b.at) {
                started = Some(s);
            }
        }
        let (s, u) = match started {
            Some(s) => (s, t - s.at),
            None => (first?, -1.0),
        };
        Some((s.track as usize, u, s.flip))
    }

    /// The marks after `t0` and at or before `t1`, in time order (the order they were added for equal times). Marks of a
    /// timeline repeated without end are counted for every repeat.
    pub fn marks_between(&self, t0: f64, t1: f64) -> Vec<Mark> {
        self.marks_while(t0, t1, |_| Ok::<_, core::convert::Infallible>(true))
            .unwrap_or_else(|e| match e {})
    }

    /// [`Self::marks_between`] that asks `go_on` before each repeat, with the number of repeats done. When it says `false`,
    /// the marks found so far are the result.
    pub(super) fn marks_while<E>(
        &self,
        t0: f64,
        t1: f64,
        mut go_on: impl FnMut(usize) -> Result<bool, E>,
    ) -> Result<Vec<Mark>, E> {
        if t1 <= t0 || self.marks.is_empty() {
            return Ok(Vec::new());
        }
        let mut out: Vec<Mark> = Vec::new();
        let inside = |at: f64| t0 < at && at <= t1;
        if self.looped && self.span > 0.0 {
            let mut k = (t0 / self.span).floor().max(0.0);
            let mut done = 0;
            while k * self.span <= t1 && go_on(done)? {
                done += 1;
                for m in &self.marks {
                    let at = k * self.span + m.at;
                    if inside(at) {
                        out.push(Mark {
                            name: m.name.clone(),
                            at,
                        });
                    }
                }
                // Past 2^53 the repeats cannot be told apart
                if k + 1.0 == k {
                    break;
                }
                k += 1.0;
            }
        } else {
            out.extend(self.marks.iter().filter(|m| inside(m.at)).cloned());
        }
        out.sort_by(|a, b| a.at.total_cmp(&b.at));
        Ok(out)
    }

    /// The least size of its tweens and marks in a script (`Value::approx_bytes`).
    pub(super) fn least_bytes(&self) -> usize {
        let slots = self.slots.iter().map(|s| ITEM_BYTES + s.name.len());
        slots.sum::<usize>() + self.marks_bytes()
    }

    /// The least size of its marks in a script.
    pub(super) fn marks_bytes(&self) -> usize {
        let marks = self.marks.iter().map(|m| ITEM_BYTES + m.name.len());
        marks.sum()
    }

    /// The length of one play (`None` without end).
    pub fn span(&self) -> Option<f64> {
        (!self.endless && !self.looped).then_some(self.span)
    }

    /// Whether `t` is at or past the end (`false` without end).
    pub fn finished(&self, t: f64) -> bool {
        self.span().is_some_and(|s| t >= s)
    }

    /// The names of the tweens, without duplicates, in the order they were first added.
    pub fn names(&self) -> Vec<String> {
        let mut seen = alloc::collections::BTreeSet::new();
        (self.slots.iter())
            .filter(|s| seen.insert(&s.name))
            .map(|s| s.name.clone())
            .collect()
    }
}

/// Named tweens laid out in time (`tween::Timeline<T>`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Timeline<T> {
    /// The tweens.
    pub tracks: Vec<Track<T>>,
    /// How they are laid out.
    pub layout: Layout,
}

impl<T: Lerp> Timeline<T> {
    /// One named tween, starting at 0.
    pub fn track(name: &str, track: Track<T>) -> Timeline<T> {
        Timeline {
            layout: Layout::track(name, &track.timing),
            tracks: vec![track],
        }
    }

    /// Nothing for `secs` seconds.
    pub fn wait(secs: f64) -> Result<Timeline<T>, TweenError> {
        Ok(Timeline {
            tracks: Vec::new(),
            layout: Layout::wait(secs)?,
        })
    }

    /// A mark at 0 and length 0.
    pub fn mark(name: &str) -> Timeline<T> {
        Timeline {
            tracks: Vec::new(),
            layout: Layout::mark(name),
        }
    }

    fn combine(
        items: Vec<Timeline<T>>,
        f: impl FnOnce(Vec<Layout>) -> Result<Layout, TweenError>,
    ) -> Result<Timeline<T>, TweenError> {
        let mut tracks = Vec::new();
        let mut layouts = Vec::new();
        for tl in items {
            tracks.extend(tl.tracks);
            layouts.push(tl.layout);
        }
        Ok(Timeline {
            tracks,
            layout: f(layouts)?,
        })
    }

    /// One after another.
    pub fn seq(items: Vec<Timeline<T>>) -> Result<Timeline<T>, TweenError> {
        Timeline::combine(items, Layout::seq)
    }

    /// All at once.
    pub fn par(items: Vec<Timeline<T>>) -> Result<Timeline<T>, TweenError> {
        Timeline::combine(items, Layout::par)
    }

    /// The `i`-th at `i × step`.
    pub fn stagger(step: f64, items: Vec<Timeline<T>>) -> Result<Timeline<T>, TweenError> {
        Timeline::combine(items, |l| Layout::stagger(step, l))
    }

    /// Repeats `n` times.
    pub fn cycle(self, n: i64) -> Result<Timeline<T>, TweenError> {
        Ok(Timeline {
            layout: self.layout.cycle(n)?,
            tracks: self.tracks,
        })
    }

    /// Repeats without end.
    pub fn cycle_forever(self) -> Result<Timeline<T>, TweenError> {
        Ok(Timeline {
            layout: self.layout.cycle_forever()?,
            tracks: self.tracks,
        })
    }

    /// Plays forward and then back.
    pub fn mirror(self) -> Result<Timeline<T>, TweenError> {
        Ok(Timeline {
            layout: self.layout.mirror()?,
            tracks: self.tracks,
        })
    }

    /// The value named `name` at time `t`.
    pub fn get(&self, name: &str, t: f64) -> Result<T, TweenError> {
        let (k, u, flip) = self
            .layout
            .pick(name, t)
            .ok_or_else(|| TweenError::UnknownChannel(name.to_string()))?;
        let track = &self.tracks[k];
        Ok(track.value_at(track.timing.locate(u, flip)))
    }
}

/// An animation and the time played so far, for a host that advances it every frame and saves it with `serde`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Player<A> {
    /// The tween or timeline.
    pub anim: A,
    /// The seconds played.
    pub elapsed: f64,
}

impl<A> Player<A> {
    /// Starts at 0 seconds.
    pub fn new(anim: A) -> Player<A> {
        Player { anim, elapsed: 0.0 }
    }

    /// Moves the time by `dt` seconds (negative moves back).
    pub fn advance(&mut self, dt: f64) -> &mut Player<A> {
        self.elapsed += dt;
        self
    }
}

impl<T: Lerp> Player<Track<T>> {
    /// The value now.
    pub fn value(&self) -> T {
        self.anim.at(self.elapsed)
    }

    /// Whether it has ended.
    pub fn finished(&self) -> bool {
        self.anim.done(self.elapsed)
    }
}

impl<T: Lerp> Player<Timeline<T>> {
    /// The value named `name` now.
    pub fn get(&self, name: &str) -> Result<T, TweenError> {
        self.anim.get(name, self.elapsed)
    }

    /// Whether it has ended.
    pub fn finished(&self) -> bool {
        self.anim.layout.finished(self.elapsed)
    }

    /// Moves the time by `dt` seconds and returns the marks passed (after the old time and at or before the new one).
    pub fn advance_marks(&mut self, dt: f64) -> Vec<Mark> {
        let t0 = self.elapsed;
        self.elapsed += dt;
        self.anim.layout.marks_between(t0, self.elapsed)
    }
}

impl<T: YomiType> YomiType for Track<T> {
    fn ty() -> Ty {
        Ty::Struct("tween::Track".into(), vec![T::ty()].into())
    }
}

impl<T: Lerp + IntoValue> IntoValue for Track<T> {
    fn into_value(self) -> Value {
        Value::Struct(yomi_core::Shared::new(StructValue::from_pairs(
            "tween::Track",
            [
                ("start", self.start.into_value()),
                ("ends", self.ends.into_value()),
                ("timing", self.timing.into_value()),
            ],
        )))
    }
}

impl<T: Lerp + FromValue> FromValue for Track<T> {
    fn from_value(v: &Value) -> Option<Self> {
        let Value::Struct(st) = v else {
            return None;
        };
        if st.ty() != "tween::Track" {
            return None;
        }
        let track = Track {
            start: T::from_value(st.get("start")?)?,
            ends: Vec::from_value(st.get("ends")?)?,
            timing: Timing::from_value(st.get("timing")?)?,
        };
        let n = track.ends.len();
        (track.timing.secs.len() == n && track.timing.eases.len() == n).then_some(track)
    }
}

impl<T: YomiType> YomiType for Timeline<T> {
    fn ty() -> Ty {
        Ty::Struct("tween::Timeline".into(), vec![T::ty()].into())
    }
}

impl<T: Lerp + IntoValue> IntoValue for Timeline<T> {
    fn into_value(self) -> Value {
        Value::Struct(yomi_core::Shared::new(StructValue::from_pairs(
            "tween::Timeline",
            [
                ("tracks", self.tracks.into_value()),
                ("layout", self.layout.into_value()),
            ],
        )))
    }
}

impl<T: Lerp + FromValue> FromValue for Timeline<T> {
    fn from_value(v: &Value) -> Option<Self> {
        let Value::Struct(st) = v else {
            return None;
        };
        if st.ty() != "tween::Timeline" {
            return None;
        }
        let tl = Timeline {
            tracks: Vec::from_value(st.get("tracks")?)?,
            layout: Layout::from_value(st.get("layout")?)?,
        };
        let n = tl.tracks.len();
        let ok = usize::try_from(tl.layout.tracks) == Ok(n)
            && tl
                .layout
                .slots
                .iter()
                .all(|s| usize::try_from(s.track).is_ok_and(|k| k < n));
        ok.then_some(tl)
    }
}
