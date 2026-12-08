//! The `tween` package: values that change with time (tweens) and named tweens laid out in time (timelines). Query
//! commands only (`spec/packages/tween.md`).

use std::f64::consts::PI;

use yomi_core::{CommandError, Ctx, IntoValue, Package, PackageReg, Value, YomiType};

/// An easing function (`tween.Ease`). The formulas are those of the same names on easings.net.
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType)]
#[yomi(namespace = "tween")]
pub enum Ease {
    /// No easing.
    Linear,
    /// Quadratic, accelerating.
    InQuad,
    /// Quadratic, decelerating.
    OutQuad,
    /// Quadratic, accelerating then decelerating.
    InOutQuad,
    /// Cubic, accelerating.
    InCubic,
    /// Cubic, decelerating.
    OutCubic,
    /// Cubic, accelerating then decelerating.
    InOutCubic,
    /// Sine, accelerating.
    InSine,
    /// Sine, decelerating.
    OutSine,
    /// Sine, accelerating then decelerating.
    InOutSine,
    /// Pulls back first.
    InBack,
    /// Goes past the end, then comes back.
    OutBack,
    /// Pulls back first and goes past the end.
    InOutBack,
    /// Springs around the end.
    OutElastic,
    /// Bounces at the end.
    OutBounce,
}

impl Ease {
    /// The value of the easing function at `x` (clamped to 0 to 1).
    pub fn apply(self, x: f64) -> f64 {
        let x = x.clamp(0.0, 1.0);
        const C1: f64 = 1.70158;
        const C2: f64 = C1 * 1.525;
        const C3: f64 = C1 + 1.0;
        match self {
            Ease::Linear => x,
            Ease::InQuad => x * x,
            Ease::OutQuad => 1.0 - (1.0 - x) * (1.0 - x),
            Ease::InOutQuad => {
                if x < 0.5 {
                    2.0 * x * x
                } else {
                    1.0 - libm::pow(-2.0 * x + 2.0, 2.0) / 2.0
                }
            }
            Ease::InCubic => x * x * x,
            Ease::OutCubic => 1.0 - libm::pow(1.0 - x, 3.0),
            Ease::InOutCubic => {
                if x < 0.5 {
                    4.0 * x * x * x
                } else {
                    1.0 - libm::pow(-2.0 * x + 2.0, 3.0) / 2.0
                }
            }
            Ease::InSine => 1.0 - libm::cos(x * PI / 2.0),
            Ease::OutSine => libm::sin(x * PI / 2.0),
            Ease::InOutSine => -(libm::cos(PI * x) - 1.0) / 2.0,
            Ease::InBack => C3 * x * x * x - C1 * x * x,
            Ease::OutBack => 1.0 + C3 * libm::pow(x - 1.0, 3.0) + C1 * libm::pow(x - 1.0, 2.0),
            Ease::InOutBack => {
                if x < 0.5 {
                    libm::pow(2.0 * x, 2.0) * ((C2 + 1.0) * 2.0 * x - C2) / 2.0
                } else {
                    (libm::pow(2.0 * x - 2.0, 2.0) * ((C2 + 1.0) * (x * 2.0 - 2.0) + C2) + 2.0)
                        / 2.0
                }
            }
            Ease::OutElastic => {
                if x == 0.0 || x == 1.0 {
                    x
                } else {
                    let c4 = 2.0 * PI / 3.0;
                    libm::pow(2.0, -10.0 * x) * libm::sin((x * 10.0 - 0.75) * c4) + 1.0
                }
            }
            Ease::OutBounce => {
                const N1: f64 = 7.5625;
                const D1: f64 = 2.75;
                if x < 1.0 / D1 {
                    N1 * x * x
                } else if x < 2.0 / D1 {
                    let x = x - 1.5 / D1;
                    N1 * x * x + 0.75
                } else if x < 2.5 / D1 {
                    let x = x - 2.25 / D1;
                    N1 * x * x + 0.9375
                } else {
                    let x = x - 2.625 / D1;
                    N1 * x * x + 0.984375
                }
            }
        }
    }
}

/// A section of a tween: `secs` seconds to `to` (`tween.Step`).
#[derive(Debug, Clone, Copy, PartialEq, YomiType)]
#[yomi(namespace = "tween")]
pub struct Step {
    /// The value at the end of the section.
    pub to: f64,
    /// The length in seconds.
    pub secs: f64,
    /// The easing.
    pub ease: Ease,
}

/// A tween (`tween.Track`): a `float` that changes with time.
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "tween")]
pub struct Track {
    /// The value at the start.
    pub start: f64,
    /// The sections, in order.
    pub steps: Vec<Step>,
    /// How many times it plays (0: without end).
    pub plays: i64,
    /// Whether one play goes forward and then back along the same way.
    pub yoyo: bool,
    /// Whether it plays from its end back to its start (only for a tween that ends).
    pub reverse: bool,
}

impl Track {
    /// The value at the end of the sections.
    fn end(&self) -> f64 {
        self.steps.last().map_or(self.start, |s| s.to)
    }

    /// The length of the sections.
    fn base(&self) -> f64 {
        self.steps.iter().map(|s| s.secs).sum()
    }

    /// The length of one play.
    fn cycle(&self) -> f64 {
        if self.yoyo {
            2.0 * self.base()
        } else {
            self.base()
        }
    }

    /// The whole length (`None` without end).
    pub fn length(&self) -> Option<f64> {
        (self.plays > 0).then(|| self.cycle() * self.plays as f64)
    }

    /// The value at time `t`.
    pub fn at(&self, t: f64) -> f64 {
        match self.length() {
            Some(total) if self.reverse => self.forward_at(total - t),
            _ => self.forward_at(t),
        }
    }

    fn forward_at(&self, t: f64) -> f64 {
        if t < 0.0 {
            return self.start;
        }
        let base = self.base();
        if base == 0.0 {
            return self.end();
        }
        if let Some(total) = self.length()
            && t >= total
        {
            return if self.yoyo { self.start } else { self.end() };
        }
        let cycle = self.cycle();
        let mut u = t % cycle;
        if self.yoyo && u >= base {
            u = 2.0 * base - u;
        }
        let mut from = self.start;
        let mut acc = 0.0;
        for s in &self.steps {
            if u < acc + s.secs {
                return from + (s.to - from) * s.ease.apply((u - acc) / s.secs);
            }
            acc += s.secs;
            from = s.to;
        }
        self.end()
    }
}

/// A named tween in a timeline (`tween.Entry`).
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "tween")]
pub struct Entry {
    /// The name.
    pub name: String,
    /// When it starts.
    pub at: f64,
    /// The tween.
    pub track: Track,
}

/// Named tweens laid out in time (`tween.Timeline`).
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "tween")]
pub struct Timeline {
    /// The tweens, in the order they were added.
    pub entries: Vec<Entry>,
    /// The length of one play.
    pub span: f64,
    /// Whether a tween inside does not end.
    pub endless: bool,
    /// Whether it repeats without end (`cycle_forever`).
    pub looped: bool,
}

impl Timeline {
    /// The value named `name` at time `t` (`None` when there is no such name).
    pub fn get(&self, name: &str, t: f64) -> Option<f64> {
        let t = if self.looped && t >= 0.0 && self.span > 0.0 {
            t % self.span
        } else {
            t
        };
        let mut started: Option<&Entry> = None;
        let mut first: Option<&Entry> = None;
        for e in self.entries.iter().filter(|e| e.name == name) {
            if first.is_none_or(|f| e.at < f.at) {
                first = Some(e);
            }
            if e.at <= t && started.is_none_or(|s| e.at >= s.at) {
                started = Some(e);
            }
        }
        match started {
            Some(e) => Some(e.track.at(t - e.at)),
            None => first.map(|e| e.track.at(-1.0)),
        }
    }

    /// The names used, without duplicates, in the order they were first added.
    pub fn names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for e in &self.entries {
            if !out.contains(&e.name) {
                out.push(e.name.clone());
            }
        }
        out
    }

    /// Plays forward and then from the end back to the start (`None` for a timeline that does not end).
    pub fn mirrored(&self) -> Option<Timeline> {
        if self.endless || self.looped {
            return None;
        }
        let span = self.span;
        let mut entries = self.entries.clone();
        for e in self.entries.iter().rev() {
            let len = e.track.length()?;
            entries.push(Entry {
                name: e.name.clone(),
                at: 2.0 * span - (e.at + len),
                track: Track {
                    reverse: !e.track.reverse,
                    ..e.track.clone()
                },
            });
        }
        Some(Timeline {
            entries,
            span: 2.0 * span,
            endless: false,
            looped: false,
        })
    }

    /// Whether `t` is at or past the end.
    pub fn finished(&self, t: f64) -> bool {
        !self.endless && !self.looped && t >= self.span
    }
}

/// The `tween` package. It has no state.
pub struct Tween;

fn negative(command: &str, arg: &str, value: f64) -> CommandError {
    CommandError::with_code(
        "tween.negative_time",
        [
            ("command", command.into()),
            ("arg", arg.into()),
            ("value", value.to_string().into()),
        ],
    )
}

fn time(command: &str, arg: &str, value: f64) -> Result<f64, CommandError> {
    if value < 0.0 {
        Err(negative(command, arg, value))
    } else {
        Ok(value)
    }
}

fn count(command: &str, n: i64) -> Result<i64, CommandError> {
    if n < 1 {
        Err(CommandError::with_code(
            "tween.bad_count",
            [("command", command.into()), ("n", n.into())],
        ))
    } else {
        Ok(n)
    }
}

fn endless(command: &str) -> CommandError {
    CommandError::with_code("tween.endless", [("command", command.into())])
}

fn finite(x: f64) -> Result<f64, CommandError> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(CommandError::non_finite_float())
    }
}

fn step(
    command: &str,
    mut track: Track,
    to: f64,
    secs: f64,
    ease: Ease,
) -> Result<Track, CommandError> {
    let secs = time(command, "secs", secs)?;
    track.steps.push(Step {
        to: finite(to)?,
        secs,
        ease,
    });
    Ok(track)
}

/// Lays out `items`: the `i`-th starts at `start(i, the end so far)`. Only the items `may_be_endless` allows can be endless,
/// and none can be looped.
fn layout(
    command: &str,
    items: Vec<Timeline>,
    start: impl Fn(usize, f64) -> f64,
    may_be_endless: impl Fn(usize, usize) -> bool,
) -> Result<Timeline, CommandError> {
    let n = items.len();
    let mut entries = Vec::new();
    let mut end: f64 = 0.0;
    let mut last_end = 0.0;
    let mut any_endless = false;
    for (i, item) in items.into_iter().enumerate() {
        if item.looped || (item.endless && !may_be_endless(i, n)) {
            return Err(endless(command));
        }
        let at = start(i, last_end);
        for mut e in item.entries {
            e.at += at;
            entries.push(e);
        }
        last_end = at + item.span;
        end = end.max(last_end);
        any_endless |= item.endless;
    }
    Ok(Timeline {
        entries,
        span: finite(end)?,
        endless: any_endless,
        looped: false,
    })
}

fn seq(command: &str, items: Vec<Timeline>) -> Result<Timeline, CommandError> {
    layout(command, items, |_, prev| prev, |i, n| i + 1 == n)
}

fn par(command: &str, items: Vec<Timeline>) -> Result<Timeline, CommandError> {
    layout(command, items, |_, _| 0.0, |_, _| true)
}

fn ease_default() -> Value {
    Ease::Linear.into_value()
}

fn no_items() -> Value {
    Vec::<Timeline>::new().into_value()
}

impl Package for Tween {
    const NAME: &'static str = "tween";
    const STD: bool = true;
    const RULES_VERSION: u32 = 1;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Ease>()
            .ty::<Step>()
            .ty::<Track>()
            .ty::<Entry>()
            .ty::<Timeline>();
        register_tracks(reg);
        register_timelines(reg);
    }
}

/// The commands that build and read tweens, and `tween.ease`.
fn register_tracks(reg: &mut PackageReg<'_, Tween>) {
    reg.query("tween::from", |_: &Ctx<Tween>, value: f64| {
        Ok::<_, CommandError>(Track {
            start: finite(value)?,
            steps: Vec::new(),
            plays: 1,
            yoyo: false,
            reverse: false,
        })
    })
    .doc("value から始まり、区間のないトゥイーン")
    .param_names(&["value"]);
    reg.query(
        "tween::to",
        |_: &Ctx<Tween>, track: Track, value: f64, secs: f64, ease: Ease| {
            step("tween::to", track, value, secs, ease)
        },
    )
    .doc("区間を足す：secs 秒かけて value へ")
    .param_names(&["track", "value", "secs", "ease"])
    .defaults(&[("ease", ease_default())])
    .charge_by_size();
    reg.query(
        "tween::by",
        |_: &Ctx<Tween>, track: Track, delta: f64, secs: f64, ease: Ease| {
            let to = track.end() + delta;
            step("tween::by", track, to, secs, ease)
        },
    )
    .doc("区間を足す：secs 秒かけて、いまの終わりの値から delta だけ動く")
    .param_names(&["track", "delta", "secs", "ease"])
    .defaults(&[("ease", ease_default())])
    .charge_by_size();
    reg.query("tween::hold", |_: &Ctx<Tween>, track: Track, secs: f64| {
        let to = track.end();
        step("tween::hold", track, to, secs, Ease::Linear)
    })
    .doc("区間を足す：secs 秒、いまの終わりの値のまま止まる")
    .param_names(&["track", "secs"])
    .charge_by_size();
    reg.query("tween::repeat", |_: &Ctx<Tween>, track: Track, n: i64| {
        let n = count("tween::repeat", n)?;
        Ok::<_, CommandError>(Track { plays: n, ..track })
    })
    .doc("全体を n 回繰り返す")
    .param_names(&["track", "n"])
    .charge_by_size();
    reg.query("tween::forever", |_: &Ctx<Tween>, track: Track| Track {
        plays: 0,
        ..track
    })
    .doc("全体を、終わりなく繰り返す")
    .param_names(&["track"])
    .charge_by_size();
    reg.query("tween::yoyo", |_: &Ctx<Tween>, track: Track| Track {
        yoyo: true,
        ..track
    })
    .doc("1 回を「進んでから、同じ道を戻る」にする")
    .param_names(&["track"])
    .charge_by_size();
    reg.query("tween::at", |_: &Ctx<Tween>, track: Track, t: f64| {
        finite(track.at(t))
    })
    .doc("時刻 t の値")
    .param_names(&["track", "t"])
    .charge_by_size();
    reg.query("tween::length", |_: &Ctx<Tween>, track: Track| {
        track.length().ok_or_else(|| endless("tween::length"))
    })
    .doc("全体の長さ（終わらないトゥイーンは実行時エラー）")
    .param_names(&["track"])
    .charge_by_size();
    reg.query("tween::done", |_: &Ctx<Tween>, track: Track, t: f64| {
        track.length().is_some_and(|l| t >= l)
    })
    .doc("t が全体の長さ以上か")
    .param_names(&["track", "t"])
    .charge_by_size();
    reg.query("tween::ease", |_: &Ctx<Tween>, e: Ease, x: f64| {
        finite(e.apply(x))
    })
    .doc("イージングの関数の値（x は 0〜1 に収める）")
    .param_names(&["e", "x"]);
    reg.query("tween::lerp", |_: &Ctx<Tween>, a: f64, b: f64, x: f64| {
        finite(a + (b - a) * x)
    })
    .doc("a + (b − a) × x（x は収めない）")
    .param_names(&["a", "b", "x"]);
}

/// The commands that build and read timelines.
fn register_timelines(reg: &mut PackageReg<'_, Tween>) {
    reg.query(
        "tween::track",
        |_: &Ctx<Tween>, name: String, track: Track| {
            let span = track.length().unwrap_or(0.0);
            let endless = track.plays == 0;
            Ok::<_, CommandError>(Timeline {
                entries: vec![Entry {
                    name,
                    at: 0.0,
                    track,
                }],
                span: finite(span)?,
                endless,
                looped: false,
            })
        },
    )
    .doc("名前をつけたトゥイーン 1 本のタイムライン")
    .param_names(&["name", "track"])
    .charge_by_size();
    reg.query("tween::wait", |_: &Ctx<Tween>, secs: f64| {
        Ok::<_, CommandError>(Timeline {
            entries: Vec::new(),
            span: time("tween::wait", "secs", secs)?,
            endless: false,
            looped: false,
        })
    })
    .doc("何も動かない、長さ secs のタイムライン")
    .param_names(&["secs"]);
    reg.query("tween::seq", |_: &Ctx<Tween>, items: Vec<Timeline>| {
        seq("tween::seq", items)
    })
    .doc("順に並べる（次の要素は、前の要素が終わった時刻に始まる）")
    .param_names(&["items"])
    .defaults(&[("items", no_items())])
    .charge_by_size();
    reg.query("tween::par", |_: &Ctx<Tween>, items: Vec<Timeline>| {
        par("tween::par", items)
    })
    .doc("同時に始める（長さは、いちばん長い要素の長さ）")
    .param_names(&["items"])
    .defaults(&[("items", no_items())])
    .charge_by_size();
    reg.query(
        "tween::stagger",
        |_: &Ctx<Tween>, step: f64, items: Vec<Timeline>| {
            let step = time("tween::stagger", "step", step)?;
            layout("tween::stagger", items, |i, _| step * i as f64, |_, _| true)
        },
    )
    .doc("i 番目の要素を、時刻 i × step に始める")
    .param_names(&["step", "items"])
    .defaults(&[("items", no_items())])
    .charge_by_size();
    reg.query("tween::then", |_: &Ctx<Tween>, a: Timeline, b: Timeline| {
        seq("tween::then", vec![a, b])
    })
    .doc("seq([a, b]) と同じ")
    .param_names(&["a", "b"])
    .charge_by_size();
    reg.query("tween::with", |_: &Ctx<Tween>, a: Timeline, b: Timeline| {
        par("tween::with", vec![a, b])
    })
    .doc("par([a, b]) と同じ")
    .param_names(&["a", "b"])
    .charge_by_size();
    reg.query("tween::cycle", |_: &Ctx<Tween>, tl: Timeline, n: i64| {
        let n = count("tween::cycle", n)?;
        if tl.endless || tl.looped {
            return Err(endless("tween::cycle"));
        }
        let mut entries = Vec::new();
        for k in 0..n {
            for e in &tl.entries {
                let mut e = e.clone();
                e.at += tl.span * k as f64;
                entries.push(e);
            }
        }
        Ok(Timeline {
            entries,
            span: finite(tl.span * n as f64)?,
            endless: false,
            looped: false,
        })
    })
    .doc("全体を n 回繰り返す")
    .param_names(&["tl", "n"])
    .charge_by_size();
    reg.query("tween::cycle_forever", |_: &Ctx<Tween>, tl: Timeline| {
        if tl.endless {
            return Err(endless("tween::cycle_forever"));
        }
        Ok(Timeline { looped: true, ..tl })
    })
    .doc("全体を、終わりなく繰り返す")
    .param_names(&["tl"])
    .charge_by_size();
    reg.query(
        "tween::get",
        |_: &Ctx<Tween>, tl: Timeline, name: String, t: f64| match tl.get(&name, t) {
            Some(v) => finite(v),
            None => Err(CommandError::with_code(
                "tween.unknown_channel",
                [("name", name.into())],
            )),
        },
    )
    .doc("時刻 t の、名前 name の値")
    .param_names(&["tl", "name", "t"])
    .charge_by_size();
    reg.query("tween::span", |_: &Ctx<Tween>, tl: Timeline| {
        if tl.endless || tl.looped {
            Err(endless("tween::span"))
        } else {
            Ok(tl.span)
        }
    })
    .doc("全体の長さ（終わらないタイムラインは実行時エラー）")
    .param_names(&["tl"])
    .charge_by_size();
    reg.query("tween::finished", |_: &Ctx<Tween>, tl: Timeline, t: f64| {
        tl.finished(t)
    })
    .doc("t が全体の長さ以上か")
    .param_names(&["tl", "t"])
    .charge_by_size();
    reg.query("tween::mirror", |_: &Ctx<Tween>, tl: Timeline| {
        let m = tl.mirrored().ok_or_else(|| endless("tween::mirror"))?;
        finite(m.span)?;
        Ok::<_, CommandError>(m)
    })
    .doc("往復：再生したあと、終わりから逆に再生する（長さは 2 倍）")
    .param_names(&["tl"])
    .charge_by_size();
    reg.query("tween::names", |_: &Ctx<Tween>, tl: Timeline| tl.names())
        .doc("使っている名前の一覧（重複なし。最初に足した順）")
        .param_names(&["tl"])
        .charge_by_size();
}
