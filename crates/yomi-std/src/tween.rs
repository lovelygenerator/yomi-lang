//! The `tween` package: values that change with time (tweens) and named tweens laid out in time (timelines), for any type
//! that implements `Lerp` (`spec/packages/tween.md`).
//!
//! The types and the functions are in the package's source (`tween.yomi`). Where a time falls (delay, plays, yoyo, reverse
//! and easing) is computed by the commands here, and only the interpolation (`lerp`) runs in the script. Hosts use the
//! same rules from Rust without a VM: [`Track`], [`Timeline`] and [`Player`] (saved with `serde`).

use crate::prelude::*;

mod anim;
mod ease;

pub use anim::{Layout, Lerp, Mark, Player, Pos, Slot, Timeline, Timing, Track, TweenError};
pub use ease::{BadEase, Ease, UnknownEase};

use yomi_core::{CommandError, Ctx, DiagArg, Package, PackageReg, Value};

/// The `tween` package. It has no state.
pub struct Tween;

fn error(command: &str, e: TweenError) -> CommandError {
    let code = e.code();
    let float = |v: f64| -> DiagArg { Value::Float(v).to_text().into() };
    match e {
        TweenError::NegativeTime { arg, value } => CommandError::with_code(
            code,
            [
                ("command", command.into()),
                ("arg", arg.into()),
                ("value", float(value)),
            ],
        ),
        TweenError::BadCount(n) => {
            CommandError::with_code(code, [("command", command.into()), ("n", n.into())])
        }
        TweenError::BadEase(ease) => CommandError::with_code(
            code,
            [
                ("command", command.into()),
                ("ease", ease.to_string().into()),
            ],
        ),
        TweenError::Endless => CommandError::with_code(code, [("command", command.into())]),
        TweenError::UnknownChannel(name) => CommandError::with_code(code, [("name", name.into())]),
    }
}

fn finite(x: f64) -> Result<f64, CommandError> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(CommandError::non_finite_float())
    }
}

fn track_of(timing: Timing) -> Track<f64> {
    Track {
        start: 0.0,
        ends: vec![0.0; timing.secs.len()],
        timing,
    }
}

impl Package for Tween {
    const NAME: &'static str = "tween";
    const STD: bool = true;
    const RULES_VERSION: u32 = 2;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Ease>()
            .ty::<Timing>()
            .ty::<Mark>()
            .ty::<Slot>()
            .ty::<Layout>();
        register_eases(reg);
        register_timings(reg);
        register_layouts(reg);
        reg.source(include_str!("tween.yomi"));
    }
}

fn register_eases(reg: &mut PackageReg<'_, Tween>) {
    // `tween::ease` is a function of the source, generic over the ratio (`tween::Ratio`); errors carry its name
    reg.query_const("tween::ease_float", |e: Ease, x: f64| {
        e.validate()
            .map_err(|b| error("tween::ease", TweenError::BadEase(b.0)))?;
        finite(e.apply(x))
    })
    .internal();
    reg.query_const("tween::ease_fixed", |e: Ease, x: yomi_core::Fixed| {
        e.validate()
            .map_err(|b| error("tween::ease", TweenError::BadEase(b.0)))?;
        // The easings stay within a few times the range 0 to 1, so the nearest `fixed` always exists
        yomi_core::Fixed::from_f64(finite(e.apply(x.to_f64()))?)
            .ok_or_else(CommandError::non_finite_float)
    })
    .internal();
    reg.query_const("tween::ease_named", |name: String| Ease::from_name(&name))
        .param_names(&["name"]);
    reg.query_const("tween::ease_name", |e: Ease| e.to_string())
        .param_names(&["e"]);
}

/// The internal commands on [`Timing`] that the source's tween functions call.
fn register_timings(reg: &mut PackageReg<'_, Tween>) {
    reg.query_const(
        "tween::timing_to",
        |command: String, timing: Timing, secs: f64, ease: Ease| {
            let track = track_of(timing)
                .to(0.0, secs, ease)
                .map_err(|e| error(&command, e))?;
            Ok::<_, CommandError>(track.timing)
        },
    )
    .internal()
    .charge_by_size();
    reg.query_const("tween::timing_delay", |timing: Timing, secs: f64| {
        let track = track_of(timing)
            .delay(secs)
            .map_err(|e| error("tween::delay", e))?;
        Ok::<_, CommandError>(track.timing)
    })
    .internal()
    .charge_by_size();
    reg.query_const("tween::timing_repeat", |timing: Timing, n: i64| {
        let track = track_of(timing)
            .repeat(n)
            .map_err(|e| error("tween::repeat", e))?;
        Ok::<_, CommandError>(track.timing)
    })
    .internal()
    .charge_by_size();
    reg.query_const("tween::timing_length", |timing: Timing| timing.length())
        .internal()
        .charge_by_size();
    reg.query_const("tween::timing_total", |timing: Timing| {
        timing
            .length()
            .ok_or_else(|| error("tween::length", TweenError::Endless))
    })
    .internal()
    .charge_by_size();
    reg.query_const("tween::locate", |timing: Timing, t: f64, flip: bool| {
        let p = timing.locate(t, flip);
        (p.from as i64, p.to as i64, p.x)
    })
    .internal()
    .charge_by_size();
}

/// The internal commands on [`Layout`] that the source's timeline functions call.
fn register_layouts(reg: &mut PackageReg<'_, Tween>) {
    reg.query_const("tween::layout_track", |name: String, timing: Timing| {
        Layout::track(&name, &timing)
    })
    .internal()
    .charge_by_size();
    reg.query_const("tween::layout_wait", |secs: f64| {
        Layout::wait(secs).map_err(|e| error("tween::wait", e))
    })
    .internal();
    reg.query_const("tween::layout_mark", |name: String| Layout::mark(&name))
        .internal();
    reg.query_const(
        "tween::layout_seq",
        |command: String, items: Vec<Layout>| Layout::seq(items).map_err(|e| error(&command, e)),
    )
    .internal()
    .charge_by_size();
    reg.query_const(
        "tween::layout_par",
        |command: String, items: Vec<Layout>| Layout::par(items).map_err(|e| error(&command, e)),
    )
    .internal()
    .charge_by_size();
    reg.query_const("tween::layout_stagger", |step: f64, items: Vec<Layout>| {
        Layout::stagger(step, items).map_err(|e| error("tween::stagger", e))
    })
    .internal()
    .charge_by_size();
    reg.query(
        "tween::layout_cycle",
        |ctx: &Ctx<Tween>, layout: Layout, n: i64| {
            // No more copies than are enough for the VM to refuse the result for its size
            let n = match layout.least_bytes() {
                0 => n,
                one => n.min((ctx.max_value_bytes() / one) as i64 + 1),
            };
            let l = layout.cycle(n).map_err(|e| error("tween::cycle", e))?;
            finite(l.span)?;
            Ok::<_, CommandError>(l)
        },
    )
    .internal()
    .charge_by_size();
    reg.query_const("tween::layout_cycle_forever", |layout: Layout| {
        layout
            .cycle_forever()
            .map_err(|e| error("tween::cycle_forever", e))
    })
    .internal()
    .charge_by_size();
    reg.query_const("tween::layout_mirror", |layout: Layout| {
        let l = layout.mirror().map_err(|e| error("tween::mirror", e))?;
        finite(l.span)?;
        Ok::<_, CommandError>(l)
    })
    .internal()
    .charge_by_size();
    reg.query_const("tween::pick", |layout: Layout, name: String, t: f64| {
        let (k, u, flip) = layout
            .pick(&name, t)
            .ok_or_else(|| error("tween::get", TweenError::UnknownChannel(name)))?;
        Ok::<_, CommandError>((k as i64, u, flip))
    })
    .internal()
    .charge_by_size();
    reg.query(
        "tween::layout_marks",
        |ctx: &Ctx<Tween>, layout: Layout, t0: f64, t1: f64| {
            let one = layout.marks_bytes();
            // The first repeat can give no marks. Enough for the VM to refuse the result for its size
            let most = ctx.max_value_bytes() / one.max(1) + 2;
            layout.marks_while(t0, t1, |done| {
                ctx.charge(one as u64 / 16)?;
                Ok::<_, CommandError>(done <= most)
            })
        },
    )
    .internal()
    .charge_by_size();
    reg.query_const("tween::layout_span", |layout: Layout| {
        layout
            .span()
            .ok_or_else(|| error("tween::span", TweenError::Endless))
    })
    .internal()
    .charge_by_size();
    reg.query_const("tween::layout_finished", |layout: Layout, t: f64| {
        layout.finished(t)
    })
    .internal()
    .charge_by_size();
    reg.query_const("tween::layout_names", |layout: Layout| layout.names())
        .internal()
        .charge_by_size();
}
