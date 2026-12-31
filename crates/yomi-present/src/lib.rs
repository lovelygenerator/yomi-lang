//! Packages for presenting scenes with Yomi: [`audio::Audio`] (sounds kept playing on channels, sound effects and
//! voices), [`image::Image`] (images placed in named slots) and [`screen::Screen`] (whole-screen effects).
//!
//! These are for scripts that stop at points (lines, choices, waits) and have the host redraw the scene there. Each
//! package keeps its state (what is playing or shown) in a state slice, so the scene comes back after a load or rollback,
//! and hands one-time events to the host as cues (`Package::Cues`). The host reads the cues from `Vm::package_cues` (and
//! the state from `Vm::package_state`) at stop points to play sounds and draw pictures. Nothing here plays or draws.
//!
//! Scripts bring them in with `use present::audio`, `use present::image` and `use present::screen`. The commands do not
//! stop, so a sketch that draws every frame can use `audio` too.
//!
//! ```
//! use yomi_core::{CompileOptions, Registry, Source, Vm, VmConfig, Yield, compile};
//! use yomi_present::audio::{Audio, AudioCue};
//!
//! let mut reg = Registry::new();
//! yomi_present::register(&mut reg).unwrap();
//! reg.stop::<(), ()>("ui::wait").unwrap();
//! let src = "use present::audio\n\nlabel start {\n  @audio::play(\"bgm\", \"town\")\n  @ui::wait()\n}\n";
//! let (program, _) = compile(&[Source::core("main", src)], &reg, &CompileOptions::default()).unwrap();
//! let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
//! assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
//! let cues = vm.package_cues::<Audio>().unwrap();
//! assert!(matches!(&cues[0], AudioCue::Play { name, .. } if &**name == "town"));
//! ```
//!
//! With the feature `reference`, `reference_texts()` gives the descriptions (English and Japanese) and examples of every
//! command and type of these packages, for `yomi_core::reference::Reference`.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
#![forbid(unsafe_code)]

pub mod audio;
mod check;
pub mod image;
pub mod screen;

use yomi_core::{ErrorCodeInfo, Registry, RegistryError, packages};

/// Registers `audio`, `image` and `screen` together (in any order). If registration fails (for example when the same
/// name is already registered), the registry is unchanged.
pub fn register(reg: &mut Registry) -> Result<(), RegistryError> {
    reg.package_set(&packages![audio::Audio, image::Image, screen::Screen])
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
            "audio",
            include_str!("../reference/en/audio.toml"),
            include_str!("../reference/ja/audio.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "image",
            include_str!("../reference/en/image.toml"),
            include_str!("../reference/ja/image.toml"),
        ),
        yomi_core::reference::ReferenceTexts::new(
            "screen",
            include_str!("../reference/en/screen.toml"),
            include_str!("../reference/ja/screen.toml"),
        ),
    ];
    TEXTS
}

/// The list of error codes that these packages return as `CommandError` (in package order, then name order within a
/// package). Codes are `package.error_name`; the arguments are named values with no message text.
pub fn error_codes() -> &'static [ErrorCodeInfo] {
    const CODES: &[ErrorCodeInfo] = &[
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
