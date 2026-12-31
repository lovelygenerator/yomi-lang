//! The package `ui` of Yomi: scripts build HUDs and screens (a save menu, a map, a gauge) as a tree of parts, and the host
//! lays it out, draws it and reads the input with this crate.
//!
//! - Scripts write `use ui`, build a [`Node`] with `ui::column(gap: 8) { … }`, `ui::button("close", "Close")` and so on, and
//!   show it with `@ui::show(node)`, which stops until a person presses or changes something and returns a [`Event`].
//!   `ui::frame(node)` (feature `frame`) shows it every frame, for games inside a screen, and `ui::overlay(id, node)` while the script goes on. A tree is a plain value: it goes into saves.
//! - The host calls [`layout()`] when the tree or the size of the screen changes, [`Laid::shapes`] to draw, and
//!   [`input()`] with what the person did. The shapes are those of `gfx` ([`yomi_sketch::gfx::Shape`]), and only `Rect`,
//!   `Image`, `Text` and `Clip`, besides the lines of `ui::graph` (feature `graph`) and what a script gives to `ui::canvas`. What the host knows (the size of text and images, the looks of the styles) it tells with
//!   [`UiHost`]. Nothing here draws.
//!
//! ```
//! use yomi_core::{CompileOptions, Input, IntoValue, Registry, Source, Vm, VmConfig, Yield, compile};
//! use yomi_sketch::gfx::Size;
//! use yomi_ui::{Event, PlainHost, UiInput, UiKey, UiState};
//!
//! let mut reg = Registry::new();
//! yomi_ui::register(&mut reg).unwrap();
//! let src = "use ui\n\nlabel start {\n  @ui::show(ui::button(\"ok\", \"OK\"))\n}\n";
//! let (program, _) = compile(&[Source::core("main", src)], &reg, &CompileOptions::default()).unwrap();
//! let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
//! let Yield::Stop { args, .. } = vm.run().unwrap() else { panic!() };
//!
//! let node = yomi_ui::shown(&args).unwrap();
//! let mut state = UiState::default();
//! let laid = yomi_ui::layout(&node, Size { w: 1280.0, h: 720.0 }, &state, &PlainHost);
//! let shapes = laid.shapes(&state, &PlainHost); // draw these
//! # assert_eq!(shapes.len(), 2);
//! let mut keys = UiInput::default();
//! keys.keys = vec![UiKey::Next, UiKey::Accept];
//! let event = yomi_ui::input(&laid, &mut state, &keys, &PlainHost).unwrap();
//! assert_eq!(event, Event::Pressed("ok".into()));
//! vm.resume(Input::Return(event.into_value())).unwrap();
//! ```
//!
//! [`UiView`] does these steps for the tree that is shown and the overlays together: a host calls [`UiView::advance`] every
//! frame, and resumes the flow of [`UiFrame::answer`]. [`UiPlayer`] does it in the tests of scripts.
//!
//! The looks come from a [`Theme`], and a host changes them with [`UiHost::style`] and [`UiHost::theme`].
//!
//! With the feature `frame`, scripts have `ui::frame` and `ui::Tick`, which the host answers every frame. Without it, a
//! script that uses them does not compile.
//!
//! With the feature `graph`, scripts have `ui::graph` and `ui::link` (parts joined by lines, laid out by `yomi-diagram`),
//! and the host also draws `Polyline` and `Polygon`. Without it, a script that uses them does not compile.
//!
//! With the feature `samples`, `samples` has shapes to draw and checks their pixels, for the tests of a host that draws.
//!
//! With the feature `reference`, `reference_texts()` gives the descriptions (English and Japanese) and examples of every
//! command and type of the package, for `yomi_core::reference::Reference`.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
#![forbid(unsafe_code)]

mod compose;
mod dates;
mod draw;
mod edit;
#[cfg(feature = "frame")]
mod frame;
#[cfg(feature = "graph")]
mod graph;
mod input;
mod layout;
mod node;
mod package;
mod pan;
mod play;
#[cfg(feature = "samples")]
pub mod samples;
mod style;
mod theme;
#[cfg(feature = "tokens")]
pub mod tokens;
mod view;

#[cfg(feature = "frame")]
pub use frame::Tick;
#[cfg(feature = "graph")]
pub use graph::Dir;
pub use input::{UiInput, UiKey, UiState, input};
pub use layout::{Laid, layout};
pub use node::{Align, Anchor, Event, Kind, Node, Touch};
pub use package::{Overlay, Toast, Ui, UiSlice, shown};
pub use play::UiPlayer;
pub use style::{DEFAULT_TEXT_SIZE, PartState, PlainHost, Shadow, Style, StyleImage, UiHost};
pub use theme::{
    Contrast, ContrastIssue, Density, KeyColors, Mode, Roles, Scheme, Theme, contrast,
};
pub use view::{UiCue, UiFrame, UiView};

use yomi_core::{ErrorCodeInfo, IntoValue, Registry, RegistryError, Value, Yield};

/// Registers `ui`, and before it the packages whose types it uses (`color`, `geom` and `time` of `yomi-std`, `gfx` of
/// `yomi-sketch`, and its `frame` with the feature `frame`) when they are not registered yet. A host that also calls `yomi_std::register_all` or
/// `yomi_sketch::register` calls them first.
pub fn register(reg: &mut Registry) -> Result<(), RegistryError> {
    let has = |reg: &Registry, name: &str| reg.packages().any(|p| p.name == name);
    if !has(reg, "color") {
        reg.package::<yomi_std::color::ColorPkg>()?;
    }
    if !has(reg, "geom") {
        reg.package::<yomi_std::geom::Geom>()?;
    }
    if !has(reg, "time") {
        reg.package::<yomi_std::time::TimePkg>()?;
    }
    if !has(reg, "gfx") {
        reg.package::<yomi_sketch::gfx::Gfx>()?;
    }
    #[cfg(feature = "frame")]
    if !has(reg, "frame") {
        reg.package::<yomi_sketch::frame::Frame>()?;
    }
    reg.package::<Ui>()
}

/// The answers to try at `ui::show` and `ui::frame` when exploring the branches of a script (`yomi_core::tools::explore::explore`): a press
/// of each button and area, the other state of each check, both ends of each slider, the other choices, an empty text and `a`,
/// the first and the last day of the month, the swatches, the keys of a canvas, and `Dismissed`; at `ui::frame` also a frame without any of them. Parts that are disabled are left out. `None` for other stop points.
pub fn test_answers(registry: &Registry, stop: &Yield) -> Option<Vec<Value>> {
    let Yield::Stop { command, args, .. } = stop else {
        return None;
    };
    let name = &registry.command(*command).name;
    #[cfg(feature = "frame")]
    if name == "ui::frame" {
        let events = node::answers(&shown(args)?).into_iter().map(Some);
        let ticks = std::iter::once(None).chain(events).map(Tick::idle);
        return Some(ticks.map(IntoValue::into_value).collect());
    }
    if name != "ui::show" {
        return None;
    }
    let events = node::answers(&shown(args)?);
    Some(events.into_iter().map(IntoValue::into_value).collect())
}

/// The texts of the command errors of the package (every code of [`error_codes`]), in English and Japanese, for
/// [`yomi_core::messages::Messages::add_package_texts`].
#[cfg(feature = "messages")]
pub fn package_texts() -> yomi_core::messages::PackageTexts {
    yomi_core::messages::PackageTexts::new(
        include_str!("../locales/en/messages.ftl"),
        include_str!("../locales/ja/messages.ftl"),
    )
}

/// The reference texts (descriptions and examples in English and Japanese) of the package (also of the features `frame` and `graph`), for [`yomi_core::reference::Reference::add_package_texts`].
#[cfg(feature = "reference")]
pub fn reference_texts() -> &'static [yomi_core::reference::ReferenceTexts] {
    const TEXTS: &[yomi_core::reference::ReferenceTexts] =
        &[yomi_core::reference::ReferenceTexts::new(
            "ui",
            include_str!("../reference/en/ui.toml"),
            include_str!("../reference/ja/ui.toml"),
        )];
    TEXTS
}

/// The list of error codes (also those of the features) that the package returns as `CommandError` (in name order). Codes are `package.error_name`; the arguments are named values with no message text.
pub fn error_codes() -> &'static [ErrorCodeInfo] {
    const CODES: &[ErrorCodeInfo] = &[
        ErrorCodeInfo::new("ui.duplicate_id", &["command", "id"]),
        ErrorCodeInfo::new("ui.invalid_columns", &["command", "part", "arg", "value"]),
        ErrorCodeInfo::new("ui.invalid_date", &["command", "part", "arg", "value"]),
        ErrorCodeInfo::new("ui.invalid_index", &["command", "part", "arg", "value"]),
        ErrorCodeInfo::new("ui.invalid_weekdays", &["command", "part", "arg", "value"]),
        ErrorCodeInfo::new("ui.invalid_zoom", &["command", "part", "arg", "value"]),
        ErrorCodeInfo::new("ui.misplaced_link", &["command", "from", "to"]),
        ErrorCodeInfo::new("ui.negative_size", &["command", "part", "arg", "value"]),
        ErrorCodeInfo::new("ui.not_finite", &["command", "part", "arg", "value"]),
        ErrorCodeInfo::new("ui.nothing_shown", &[]),
        ErrorCodeInfo::new("ui.out_of_unit_range", &["command", "part", "arg", "value"]),
        ErrorCodeInfo::new("ui.range_reversed", &["command", "part", "arg", "value"]),
        ErrorCodeInfo::new("ui.reserved_key", &["command", "key"]),
        ErrorCodeInfo::new("ui.unknown_anchor", &["command", "id"]),
        ErrorCodeInfo::new("ui.unknown_id", &["command", "id"]),
        ErrorCodeInfo::new("ui.unknown_link", &["command", "id"]),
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

// The texts are those of the whole package, with the features
#[cfg(all(test, feature = "reference", feature = "frame", feature = "graph"))]
mod reference_tests {
    use yomi_core::Registry;
    use yomi_core::reference::{check_coverage, check_examples};

    fn registry() -> Registry {
        let mut reg = Registry::new();
        yomi_std::register_all(&mut reg).unwrap();
        yomi_sketch::register(&mut reg).unwrap();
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
