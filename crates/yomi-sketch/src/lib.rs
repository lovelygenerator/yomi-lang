//! Packages for drawing every frame (sketches) with Yomi: [`gfx::Gfx`] (shapes, curves, groups, clips, text and images; colors are `color::Color` of the standard package `color`) and [`frame::Frame`] (the stop
//! point of each frame).
//!
//! A script draws with pure `fn`s that return a `list<gfx::Shape>`, keeps its state in local variables of a label, and
//! passes the shapes to `@frame::next(shapes)`. The host draws the shapes and resumes with the elapsed seconds and the input
//! of the frame (`frame::Tick`). Neither
//! package has state, and `frame::next` is not kept in the history once resumed, so a sketch can be saved, rolled back and
//! reloaded like any other script.
//!
//! ```
//! use yomi_core::{CompileOptions, Input, IntoValue, Registry, Source, Vm, VmConfig, Yield, compile};
//!
//! let mut reg = Registry::new();
//! yomi_sketch::register(&mut reg).unwrap();
//! let src = "use sketch::gfx\nuse sketch::frame\nuse std::color\n\nfn draw(x: float) -> list<gfx::Shape> {\n  return [gfx::circle(x, 20, 5, gfx::fill(color::gray(1)))]\n}\n\nlabel start {\n  let mut x = 0.0\n  while x < 2 {\n    let { dt } = @frame::next(draw(x))\n    x += dt\n  }\n}\n";
//! let (program, _) = compile(&[Source::core("main", src)], &reg, &CompileOptions::default()).unwrap();
//! let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
//! let mut frames = 0;
//! while let Yield::Stop { args, .. } = vm.run().unwrap() {
//!     let shapes = yomi_sketch::frame::shapes(&args).unwrap();
//!     assert_eq!(shapes.len(), 1);
//!     frames += 1;
//!     vm.resume(Input::Return(yomi_sketch::frame::Tick::idle(1.0).into_value())).unwrap();
//! }
//! assert_eq!(frames, 2);
//! ```
//!
//! Games are tested frame by frame with [`play`]: a `#[test]` label starts the game, gives it frames of input and checks it
//! with `assert` ([`play::run_test`]).
//!
//! With the feature `reference`, `reference_texts()` gives the descriptions (English and Japanese) and examples of every
//! command and type of these packages, for `yomi_core::reference::Reference`.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
#![forbid(unsafe_code)]

pub mod frame;
pub mod gfx;
pub mod play;

use yomi_core::{ErrorCodeInfo, IntoValue, Registry, RegistryError, Value, Yield};

/// The seconds answered at `frame::next` when there is no real clock (tools and branch exploration): one frame at 60 fps.
pub const TOOL_FRAME_SECONDS: f64 = 1.0 / 60.0;

/// The answers to try at the stop commands of these packages when exploring the branches of a script
/// (`yomi_core::tools::explore::explore`): `()` for `frame::size`, a [`frame::Tick`] of [`TOOL_FRAME_SECONDS`] without input for
/// `frame::next` and `frame::tick`. `None` for other stop points.
pub fn test_answers(registry: &Registry, stop: &Yield) -> Option<Vec<Value>> {
    let Yield::Stop { command, .. } = stop else {
        return None;
    };
    match registry.command(*command).name.as_str() {
        "frame::size" => Some(vec![Value::Unit]),
        "frame::next" | "frame::tick" => {
            Some(vec![frame::Tick::idle(TOOL_FRAME_SECONDS).into_value()])
        }
        _ => None,
    }
}

/// Registers `gfx`, `frame` (which uses the types of `gfx`) and `play` (which uses those of `frame`), and before them the standard packages `color` and
/// `geom` when they are not registered yet (`gfx` uses `color::Color` and `geom::Rect`). If registration fails, the registry is unchanged for the package that
/// failed.
pub fn register(reg: &mut Registry) -> Result<(), RegistryError> {
    if !reg.packages().any(|p| p.name == "color") {
        reg.package::<yomi_std::color::ColorPkg>()?;
    }
    if !reg.packages().any(|p| p.name == "geom") {
        reg.package::<yomi_std::geom::Geom>()?;
    }
    reg.package::<gfx::Gfx>()?;
    reg.package::<frame::Frame>()?;
    reg.package::<play::Play>()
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
            "frame",
            include_str!("../reference/en/frame.toml"),
            include_str!("../reference/ja/frame.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "gfx",
            include_str!("../reference/en/gfx.toml"),
            include_str!("../reference/ja/gfx.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "play",
            include_str!("../reference/en/play.toml"),
            include_str!("../reference/ja/play.toml"),
        ),
    ];
    TEXTS
}

/// The list of error codes that these packages return as `CommandError` (in package order, then name order within a
/// package). Codes are `package.error_name`; the arguments are named values with no message text.
pub fn error_codes() -> &'static [ErrorCodeInfo] {
    const CODES: &[ErrorCodeInfo] = &[
        ErrorCodeInfo::new("gfx.color_out_of_range", &["command", "arg", "value"]),
        ErrorCodeInfo::new("gfx.negative_size", &["command", "arg", "value"]),
        ErrorCodeInfo::new("gfx.not_image", &["command"]),
        ErrorCodeInfo::new("gfx.too_few_points", &["command", "count"]),
        ErrorCodeInfo::new("gfx.path_without_start", &["command"]),
        ErrorCodeInfo::new("frame.invalid_size", &["width", "height"]),
        ErrorCodeInfo::new("frame.negative_delta", &["value"]),
        ErrorCodeInfo::new("play.invalid_recording", &["name"]),
        ErrorCodeInfo::new("play.negative_count", &["count"]),
        ErrorCodeInfo::new("play.nothing_waits", &[]),
        ErrorCodeInfo::new("play.recording_not_found", &["name"]),
        ErrorCodeInfo::new("play.seed_mismatch", &["name", "recorded", "seed"]),
        ErrorCodeInfo::new("play.too_many_frames", &["max"]),
        ErrorCodeInfo::new("play.too_many_waits", &["max"]),
        ErrorCodeInfo::new("play.unanswered", &["stop"]),
    ];
    CODES
}

#[cfg(all(test, feature = "messages"))]
mod messages_tests {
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
    use yomi_core::Registry;
    use yomi_core::reference::{check_coverage, check_examples};

    fn registry() -> Registry {
        let mut reg = Registry::new();
        yomi_std::register_all(&mut reg).unwrap();
        super::register(&mut reg).unwrap();
        reg
    }

    #[test]
    fn every_item_has_descriptions_in_en_and_ja_and_every_command_has_an_example() {
        let reg = registry();
        let mut lines = Vec::new();
        for t in super::reference_texts() {
            for i in check_coverage(&reg, t).unwrap() {
                lines.push(format!("{} {:?} {}", i.lang.tag(), i.kind, i.key));
            }
        }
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
}
