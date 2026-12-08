//! yomi's standard packages (`flow`, `math`, `text`, `json`, `audio`, `image`, `screen`, `input`, `event`, `tween`,
//! `spatial`, `rand`, `grid`, `log`, `metrics`, `regex`, `geom`).
//!
//! The dependencies are `yomi-core`, `libm`, `regex`, `serde` and `serde_json` (`spec/packages/`). The host either
//! registers all 17 together with [`register_all`], or chooses among [`flow::Flow`], [`math::Math`], [`text::Text`],
//! [`json::Json`], [`audio::Audio`], [`image::Image`], [`screen::Screen`], [`input::Input`], [`event::Event`],
//! [`tween::Tween`], [`spatial::Spatial`], [`rand::Rand`], [`grid::GridPkg`], [`log::Log`], [`metrics::Metrics`], [`regex::RegexPkg`] and [`geom::Geom`] and
//! registers them with [`yomi_core::Registry::package`] (to register several at once, [`yomi_core::packages!`]).
//!
//! Sound (`audio`), images (`image`) and screen effects (`screen`) have state and cues (`Package::Cues`). The host reads
//! the cues from `Vm::package_cues` (and the state from `Vm::package_state`) at stop points to play sounds and draw
//! pictures. Input (`input`) consists of stop commands that
//! return values. Tweens and timelines (`tween`) are values that a script reads at a time, for animation. `spatial` finds
//! near points and pairs of points, so that a script does not compare every pair in a loop. `rand` draws random numbers
//! (with named streams), `grid` searches boards of cells, `log` hands records shaped like OpenTelemetry logs to the host
//! (as cues) and lets scripts write spans that may stay open across saves (`call log::span(name) { … }`), `metrics`
//! records values to counters, histograms and gauges that the host declared ([`metrics::declare`]), `regex` matches regular expressions, and `geom`
//! computes with 2D vectors and rectangles.
//!
//! For [`yomi_core::explore`], [`test_answers`] and [`test_answers_with_events`] give the answers to try at the stop
//! commands of these packages (`input.*` and `event::wait`). Add the answers for the host's own commands to them.

#![forbid(unsafe_code)]

pub mod audio;
mod check;
pub mod event;
pub mod flow;
pub mod geom;
pub mod grid;
pub mod image;
pub mod input;
pub mod json;
pub mod log;
pub mod math;
pub mod metrics;
pub mod rand;
pub mod regex;
pub mod screen;
pub mod spatial;
mod test_answers;
pub mod text;
pub mod tween;

pub use test_answers::{test_answers, test_answers_with_events};
use yomi_core::{ErrorCodeInfo, Registry, RegistryError, packages};

/// Registers `flow`, `math`, `text`, `json`, `audio`, `image`, `screen`, `input`, `event`, `tween`, `spatial`, `rand`,
/// `grid`, `log`, `metrics`, `regex` and `geom` together
/// (bulk registration in any order).
///
/// If registration fails (for example when the same name is already registered), the registry is unchanged.
pub fn register_all(reg: &mut Registry) -> Result<(), RegistryError> {
    reg.package_set(&packages![
        flow::Flow,
        math::Math,
        text::Text,
        json::Json,
        audio::Audio,
        image::Image,
        screen::Screen,
        input::Input,
        event::Event,
        tween::Tween,
        spatial::Spatial,
        rand::Rand,
        grid::GridPkg,
        log::Log,
        metrics::Metrics,
        regex::RegexPkg,
        geom::Geom
    ])
}

/// The list of error codes that the standard packages return as `CommandError` (in package order, then name order within
/// a package).
///
/// Codes are `package.error_name`. Arguments are named values decided by each code, with no message text (displaying it
/// is the host's job; checked mechanically against the "error codes" tables in `spec/packages/*.md` by tests).
pub fn error_codes() -> &'static [ErrorCodeInfo] {
    const CODES: &[ErrorCodeInfo] = &[
        ErrorCodeInfo::new("flow.negative_seconds", &["seconds"]),
        ErrorCodeInfo::new("text.empty_arg", &["command", "arg"]),
        ErrorCodeInfo::new("text.fill_not_grapheme", &["command"]),
        ErrorCodeInfo::new("text.negative", &["command", "arg"]),
        ErrorCodeInfo::new("text.out_of_range", &["command", "arg", "value"]),
        ErrorCodeInfo::new("text.result_too_large", &["command", "limit"]),
        ErrorCodeInfo::new("text.slice_range", &["start", "end", "len"]),
        ErrorCodeInfo::new("audio.channel_empty", &["command", "channel"]),
        ErrorCodeInfo::new("audio.negative", &["command", "arg"]),
        ErrorCodeInfo::new("audio.not_finite", &["command", "arg"]),
        ErrorCodeInfo::new("audio.out_of_unit_range", &["command", "arg"]),
        ErrorCodeInfo::new("image.negative", &["command", "arg"]),
        ErrorCodeInfo::new("image.not_finite", &["command", "arg"]),
        ErrorCodeInfo::new("image.not_positive", &["command", "arg"]),
        ErrorCodeInfo::new("image.out_of_unit_range", &["command", "arg"]),
        ErrorCodeInfo::new("image.slot_empty", &["command", "slot"]),
        ErrorCodeInfo::new("screen.negative", &["command", "arg"]),
        ErrorCodeInfo::new("screen.not_finite", &["command", "arg"]),
        ErrorCodeInfo::new("input.default_out_of_range", &["default", "min", "max"]),
        ErrorCodeInfo::new("input.integer_out_of_range", &["value", "min", "max"]),
        ErrorCodeInfo::new("input.max_len_not_positive", &["max_len"]),
        ErrorCodeInfo::new("input.range_reversed", &["min", "max"]),
        ErrorCodeInfo::new("input.text_too_long", &["max_len", "len"]),
        ErrorCodeInfo::new("event.duplicate_name", &["name"]),
        ErrorCodeInfo::new("event.empty_name", &["index"]),
        ErrorCodeInfo::new("event.negative_timeout", &["timeout"]),
        ErrorCodeInfo::new("event.no_names", &[]),
        ErrorCodeInfo::new("event.unexpected_timeout", &[]),
        ErrorCodeInfo::new("event.unknown_event", &["name"]),
        ErrorCodeInfo::new("tween.negative_time", &["command", "arg", "value"]),
        ErrorCodeInfo::new("tween.bad_count", &["command", "n"]),
        ErrorCodeInfo::new("tween.endless", &["command"]),
        ErrorCodeInfo::new("tween.unknown_channel", &["name"]),
        ErrorCodeInfo::new(
            "spatial.length_mismatch",
            &["command", "xs", "ys", "rs", "ws", "hs"],
        ),
        ErrorCodeInfo::new("spatial.negative_radius", &["command", "r"]),
        ErrorCodeInfo::new("spatial.negative_size", &["command", "w", "h"]),
        ErrorCodeInfo::new("rand.bounds_reversed", &["min", "max"]),
        ErrorCodeInfo::new("rand.invalid_ratio", &["n", "d"]),
        ErrorCodeInfo::new("rand.no_weight", &["len"]),
        ErrorCodeInfo::new("rand.negative_weight", &["index", "weight"]),
        ErrorCodeInfo::new("rand.weights_too_large", &["len"]),
        ErrorCodeInfo::new("rand.invalid_sample", &["n", "k"]),
        ErrorCodeInfo::new("grid.bad_shape", &["command", "width", "height", "len"]),
        ErrorCodeInfo::new("grid.negative_cell", &["command", "x", "y", "value"]),
        ErrorCodeInfo::new("grid.out_of_range", &["command", "x", "y"]),
        ErrorCodeInfo::new("grid.too_large", &["command", "width", "height"]),
        ErrorCodeInfo::new("grid.line_too_long", &["command", "len"]),
        ErrorCodeInfo::new("log.empty_key", &["command"]),
        ErrorCodeInfo::new("log.too_deep", &["limit"]),
        ErrorCodeInfo::new("metrics.empty_key", &["command"]),
        ErrorCodeInfo::new("metrics.negative", &["name", "value"]),
        ErrorCodeInfo::new("metrics.not_finite", &["name"]),
        ErrorCodeInfo::new("regex.bad_pattern", &["command", "reason"]),
        ErrorCodeInfo::new("regex.negative_limit", &["limit"]),
        ErrorCodeInfo::new("geom.negative_size", &["command", "w", "h"]),
    ];
    CODES
}
