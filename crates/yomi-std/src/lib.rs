//! Yomi's standard packages (`flow`, `math`, `text`, `json`, `input`, `event`, `tween`, `spatial`, `rand`, `grid`, `log`,
//! `metrics`, `regex`, `geom`, `color`, `time`, `noise`, `heap`, `hash`).
//!
//! The dependencies are `yomi-core`, `libm`, `regex`, `jiff`, `serde`, `serde_json` and `unicode-width`
//! (`spec/packages/`). The host registers all 19 together with [`register_all`], only the 16 without stop commands with
//! [`register_compute`], only
//! `flow`, `event` and `input` (the stop commands in [`STOP_COMMANDS`], which the host answers) with [`register_stops`],
//! or chooses among [`flow::Flow`], [`math::Math`], [`text::Text`],
//! [`json::Json`], [`input::Input`], [`event::Event`],
//! [`tween::Tween`], [`spatial::Spatial`], [`rand::Rand`], [`grid::GridPkg`], [`log::Log`], [`metrics::Metrics`], [`regex::RegexPkg`], [`geom::Geom`], [`color::ColorPkg`], [`time::TimePkg`], [`noise::Noise`], [`heap::Heap`] and [`hash::HashPkg`] and
//! registers them with [`yomi_core::Registry::package`] (to register several at once, [`yomi_core::packages!`]).
//!
//! Sound, images and screen effects for scenes are in the separate crate `yomi-present`. What a script receives from the
//! host comes through stop commands (`input` returns values, `event::wait` waits for events, `flow` waits); what it hands
//! to the host goes through cues (`event::emit` hands named events, `log` and `metrics` hand records). Tweens and timelines (`tween`) are values that a script reads at a time, for animation. `spatial` finds
//! near points and pairs of points, so that a script does not compare every pair in a loop. `rand` draws random numbers
//! (with named streams), `grid` searches boards of cells, `log` hands records shaped like OpenTelemetry logs to the host
//! (as cues) and lets scripts write spans that may stay open across saves (`call log::span(name) { … }`), `metrics`
//! records values to counters, histograms and gauges that the host declared ([`metrics::declare`]), `regex` matches regular expressions, `geom`
//! computes with 2D vectors and rectangles, `noise` gives Perlin noise from coordinates and a seed, `heap` keeps a
//! priority queue in a `list`, and `hash` gives a hash of a value's contents that is the same on every machine.
//!
//! The feature `std` is on by default. Without it the crate builds with `no_std` and `alloc`, like `yomi-core`; `regex` is
//! then slower and compiles a pattern on each call.
//!
//! With the feature `reference`, `reference_texts()` gives the descriptions (English and Japanese) and examples of every
//! command and type of these packages, for `yomi_core::reference::Reference`.
//!
//! With the feature `angle-table`, `geom::Angle` reads its sine and cosine from a built-in quarter-turn table (about
//! 64 KB) instead of computing them; the results are the same.
//!
//! For `yomi_core::tools::explore::explore` (feature `dev` of `yomi-core`), [`test_answers`] and [`test_answers_with_events`] give the answers to try at the stop
//! commands of these packages (`input.*` and `event::wait`). Add the answers for the host's own commands to them.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;
#[cfg(any(feature = "std", test))]
extern crate std;

mod float;
mod prelude;

pub mod color;
pub mod event;
pub mod flow;
pub mod geom;
pub mod grid;
pub mod hash;
pub mod heap;
pub mod input;
pub mod json;
pub mod log;
pub mod math;
pub mod metrics;
pub mod noise;
pub mod rand;
pub mod regex;
pub mod spatial;
mod test_answers;
pub mod text;
pub mod time;
pub mod tween;

pub use test_answers::{test_answers, test_answers_with_events};
use yomi_core::{ErrorCodeInfo, Registry, RegistryError, packages};

/// The stop commands of the standard packages (`flow`, `event` and `input`). A host that registers these packages answers
/// them (`spec/host/03-packages.md`, 3.8).
pub const STOP_COMMANDS: &[&str] = &[
    "flow::wait",
    "flow::wait_input",
    "event::wait",
    "input::text",
    "input::integer",
    "input::confirm",
];

/// Registers all 19 standard packages together: those of [`register_compute`] and those of [`register_stops`] (bulk
/// registration in any order).
///
/// If registration fails (for example when the same name is already registered), the registry is unchanged.
pub fn register_all(reg: &mut Registry) -> Result<(), RegistryError> {
    reg.package_set(&packages![
        flow::Flow,
        math::Math,
        text::Text,
        json::Json,
        input::Input,
        event::Event,
        tween::Tween,
        spatial::Spatial,
        rand::Rand,
        grid::GridPkg,
        log::Log,
        metrics::Metrics,
        regex::RegexPkg,
        geom::Geom,
        color::ColorPkg,
        time::TimePkg,
        noise::Noise,
        heap::Heap,
        hash::HashPkg
    ])
}

/// Registers the 16 standard packages that have no stop commands (`math`, `text`, `json`, `tween`, `spatial`, `rand`,
/// `grid`, `log`, `metrics`, `regex`, `geom`, `color`, `time`, `noise`, `heap` and `hash`) together. A host that does not answer stop commands
/// uses this instead of [`register_all`].
///
/// If registration fails, the registry is unchanged.
pub fn register_compute(reg: &mut Registry) -> Result<(), RegistryError> {
    reg.package_set(&packages![
        math::Math,
        text::Text,
        json::Json,
        tween::Tween,
        spatial::Spatial,
        rand::Rand,
        grid::GridPkg,
        log::Log,
        metrics::Metrics,
        regex::RegexPkg,
        geom::Geom,
        color::ColorPkg,
        time::TimePkg,
        noise::Noise,
        heap::Heap,
        hash::HashPkg
    ])
}

/// Registers the 3 standard packages that have stop commands (`flow`, `event` and `input`) together. The host answers
/// their stop commands ([`STOP_COMMANDS`]).
///
/// If registration fails, the registry is unchanged.
pub fn register_stops(reg: &mut Registry) -> Result<(), RegistryError> {
    reg.package_set(&packages![flow::Flow, event::Event, input::Input])
}

/// The texts of the command errors of these packages (every code of [`error_codes`]), in English and Japanese, for
/// [`yomi_core::messages::Messages::add_package_texts`].
#[cfg(feature = "messages")]
pub fn package_texts() -> yomi_core::messages::PackageTexts {
    yomi_core::messages::PackageTexts::new(
        include_str!("../locales/en/messages.ftl"),
        include_str!("../locales/ja/messages.ftl"),
    )
}

/// The reference texts (descriptions and examples in English and Japanese) of these packages, one per package in name
/// order, for [`yomi_core::reference::Reference::add_package_texts`].
#[cfg(feature = "reference")]
pub fn reference_texts() -> &'static [yomi_core::reference::ReferenceTexts] {
    const TEXTS: &[yomi_core::reference::ReferenceTexts] = &[
        yomi_core::reference::ReferenceTexts::new(
            "color",
            include_str!("../reference/en/color.toml"),
            include_str!("../reference/ja/color.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "event",
            include_str!("../reference/en/event.toml"),
            include_str!("../reference/ja/event.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "flow",
            include_str!("../reference/en/flow.toml"),
            include_str!("../reference/ja/flow.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "geom",
            include_str!("../reference/en/geom.toml"),
            include_str!("../reference/ja/geom.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "grid",
            include_str!("../reference/en/grid.toml"),
            include_str!("../reference/ja/grid.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "hash",
            include_str!("../reference/en/hash.toml"),
            include_str!("../reference/ja/hash.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "heap",
            include_str!("../reference/en/heap.toml"),
            include_str!("../reference/ja/heap.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "input",
            include_str!("../reference/en/input.toml"),
            include_str!("../reference/ja/input.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "json",
            include_str!("../reference/en/json.toml"),
            include_str!("../reference/ja/json.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "log",
            include_str!("../reference/en/log.toml"),
            include_str!("../reference/ja/log.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "math",
            include_str!("../reference/en/math.toml"),
            include_str!("../reference/ja/math.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "metrics",
            include_str!("../reference/en/metrics.toml"),
            include_str!("../reference/ja/metrics.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "noise",
            include_str!("../reference/en/noise.toml"),
            include_str!("../reference/ja/noise.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "rand",
            include_str!("../reference/en/rand.toml"),
            include_str!("../reference/ja/rand.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "regex",
            include_str!("../reference/en/regex.toml"),
            include_str!("../reference/ja/regex.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "spatial",
            include_str!("../reference/en/spatial.toml"),
            include_str!("../reference/ja/spatial.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "text",
            include_str!("../reference/en/text.toml"),
            include_str!("../reference/ja/text.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "time",
            include_str!("../reference/en/time.toml"),
            include_str!("../reference/ja/time.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "tween",
            include_str!("../reference/en/tween.toml"),
            include_str!("../reference/ja/tween.toml"),
        ),
    ];
    TEXTS
}

/// The list of error codes that the standard packages return as `CommandError` (in package order, then name order within
/// a package).
///
/// Codes are `package.error_name`. Arguments are named values decided by each code, with no message text (displaying it
/// is the host's job; checked mechanically against the "error codes" tables in `spec/packages/*.md` by tests).
pub fn error_codes() -> &'static [ErrorCodeInfo] {
    const CODES: &[ErrorCodeInfo] = &[
        ErrorCodeInfo::new("flow.negative_seconds", &["seconds"]),
        ErrorCodeInfo::new("text.bad_template", &["command", "position"]),
        ErrorCodeInfo::new("text.empty_arg", &["command", "arg"]),
        ErrorCodeInfo::new("text.fill_not_grapheme", &["command"]),
        ErrorCodeInfo::new("text.negative", &["command", "arg"]),
        ErrorCodeInfo::new("text.out_of_range", &["command", "arg", "value"]),
        ErrorCodeInfo::new("text.result_too_large", &["command", "limit"]),
        ErrorCodeInfo::new("text.slice_range", &["start", "end", "len"]),
        ErrorCodeInfo::new("text.unknown_placeholder", &["command", "name"]),
        ErrorCodeInfo::new("input.default_out_of_range", &["default", "min", "max"]),
        ErrorCodeInfo::new("input.integer_out_of_range", &["value", "min", "max"]),
        ErrorCodeInfo::new("input.max_len_not_positive", &["max_len"]),
        ErrorCodeInfo::new("input.range_reversed", &["min", "max"]),
        ErrorCodeInfo::new("input.text_too_long", &["max_len", "len"]),
        ErrorCodeInfo::new("event.duplicate_name", &["name"]),
        ErrorCodeInfo::new("event.empty_emit_name", &[]),
        ErrorCodeInfo::new("event.empty_name", &["index"]),
        ErrorCodeInfo::new("event.negative_timeout", &["timeout"]),
        ErrorCodeInfo::new("event.no_names", &[]),
        ErrorCodeInfo::new("event.unexpected_timeout", &[]),
        ErrorCodeInfo::new("event.unknown_event", &["name"]),
        ErrorCodeInfo::new("tween.negative_time", &["command", "arg", "value"]),
        ErrorCodeInfo::new("tween.bad_count", &["command", "n"]),
        ErrorCodeInfo::new("tween.bad_ease", &["command", "ease"]),
        ErrorCodeInfo::new("tween.endless", &["command"]),
        ErrorCodeInfo::new("tween.unknown_channel", &["name"]),
        ErrorCodeInfo::new(
            "spatial.length_mismatch",
            &["command", "xs", "ys", "rs", "ws", "hs"],
        ),
        ErrorCodeInfo::new("spatial.negative_radius", &["command", "r"]),
        ErrorCodeInfo::new("spatial.negative_size", &["command", "w", "h"]),
        ErrorCodeInfo::new("rand.bounds_reversed", &["min", "max"]),
        ErrorCodeInfo::new("rand.invalid_probability", &["p"]),
        ErrorCodeInfo::new("rand.invalid_ratio", &["n", "d"]),
        ErrorCodeInfo::new("rand.no_weight", &["len"]),
        ErrorCodeInfo::new("rand.negative_weight", &["index", "weight"]),
        ErrorCodeInfo::new("rand.weights_too_large", &["len"]),
        ErrorCodeInfo::new("rand.invalid_sample", &["n", "k"]),
        ErrorCodeInfo::new("rand.invalid_len", &["len"]),
        ErrorCodeInfo::new("rand.invalid_state", &[]),
        ErrorCodeInfo::new("rand.negative_sd", &["sd"]),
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
        ErrorCodeInfo::new("geom.too_few_points", &["command", "len"]),
        ErrorCodeInfo::new("color.out_of_range", &["command", "arg", "value"]),
        ErrorCodeInfo::new("color.invalid_hex", &["code"]),
        ErrorCodeInfo::new("color.duplicate_name", &["name"]),
        ErrorCodeInfo::new("color.empty_gradient", &["command"]),
        ErrorCodeInfo::new("color.unordered_stops", &["command", "index"]),
        ErrorCodeInfo::new("color.bad_count", &["command", "n"]),
        ErrorCodeInfo::new("time.invalid_date", &["command", "year", "month", "day"]),
        ErrorCodeInfo::new("time.invalid_duration", &["command", "secs", "nanos"]),
        ErrorCodeInfo::new("time.invalid_offset", &["command", "offset"]),
        ErrorCodeInfo::new(
            "time.invalid_time",
            &["command", "hour", "minute", "second", "nanos"],
        ),
        ErrorCodeInfo::new("time.out_of_range", &["command"]),
        ErrorCodeInfo::new("noise.bad_octaves", &["command", "octaves"]),
        ErrorCodeInfo::new("noise.out_of_range", &["command", "arg", "value"]),
    ];
    CODES
}

#[cfg(all(test, feature = "messages"))]
mod messages_tests {
    use crate::prelude::*;
    use yomi_core::DiagArg;
    use yomi_core::messages::{Lang, Messages};

    fn keys(ftl: &str) -> Vec<String> {
        let mut keys: Vec<String> = ftl
            .lines()
            .filter(|l| l.starts_with("std-error-"))
            .filter_map(|l| l.split_once('='))
            .map(|(k, _)| k.trim().to_string())
            .collect();
        keys.sort();
        keys
    }

    #[test]
    fn every_error_code_has_text_in_en_and_ja() {
        let mut codes: Vec<String> = super::error_codes()
            .iter()
            .map(|c| format!("std-error-{}", c.code.replace('.', "-")))
            .collect();
        codes.sort();
        for ftl in [
            include_str!("../locales/en/messages.ftl"),
            include_str!("../locales/ja/messages.ftl"),
        ] {
            assert_eq!(keys(ftl), codes);
        }
        for lang in [Lang::En, Lang::Ja] {
            let mut m = Messages::new(lang);
            m.add_package_texts(super::package_texts());
            for c in super::error_codes() {
                let args: Vec<(&'static str, DiagArg)> =
                    c.args.iter().map(|n| (*n, DiagArg::Int(7))).collect();
                let text = m.command_error(c.code, &args).expect(c.code);
                assert!(
                    !text.contains("{$") && !text.is_empty(),
                    "{lang:?} {}: {text}",
                    c.code
                );
            }
        }
    }
}

#[cfg(all(test, feature = "reference"))]
mod reference_tests {
    use crate::prelude::*;
    use yomi_core::Registry;
    use yomi_core::reference::{check_coverage, check_examples};

    fn registry() -> Registry {
        use crate::metrics::{MetricDecl, declare};
        let mut reg = Registry::new();
        super::register_all(&mut reg).unwrap();
        // The metric names the examples use
        declare(
            &mut reg,
            &[
                MetricDecl::counter("quest.accepted").attributes(&["region"]),
                MetricDecl::histogram("load.seconds").unit("s"),
                MetricDecl::gauge("party.size"),
            ],
        )
        .unwrap();
        reg
    }

    #[test]
    fn every_item_has_descriptions_in_en_and_ja_and_every_command_has_an_example() {
        let reg = registry();
        let mut issues = Vec::new();
        for t in super::reference_texts() {
            issues.extend(check_coverage(&reg, t).unwrap());
        }
        let lines: Vec<String> = issues
            .iter()
            .map(|i| format!("{} {:?} {}", i.lang.tag(), i.kind, i.key))
            .collect();
        assert!(lines.is_empty(), "{}", lines.join("\n"));
    }

    #[test]
    fn every_example_type_checks() {
        let reg = registry();
        let mut lines = Vec::new();
        for t in super::reference_texts() {
            for i in check_examples(&reg, t).unwrap() {
                lines.push(format!(
                    "{} {}[{}]: {:?}",
                    i.lang.tag(),
                    i.key,
                    i.index,
                    i.diagnostics
                ));
            }
        }
        assert!(lines.is_empty(), "{}", lines.join("\n"));
    }

    #[test]
    fn every_package_has_texts() {
        let reg = registry();
        let mut packages: Vec<String> = reg.packages().map(|p| p.name).collect();
        packages.sort();
        let texts: Vec<&str> = super::reference_texts()
            .iter()
            .map(|t| t.package())
            .collect();
        assert_eq!(packages, texts);
    }
}
