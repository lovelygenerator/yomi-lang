# Changelog

Changes to the `yomi-bevy` crate. Up to and including 0.5.0, all the crates shared one version, and their changes are listed in the repository's `CHANGELOG.md` (some changes of 0.5.0 are here instead). From then on, `yomi-bevy` has its own version.

## 0.5.0 (2026-12-29)

### Added

- `YomiPlugin::module(name, source)` adds a module of the core language from its text to every program, such as a library compiled into the app with `include_str!`. The name may have parts (`tables::field`).
- `YomiPlugin::dialect(name, module)` (feature `unstable-dialect`, unstable) reads the files `*.<name>.yomi` with a converter written in Yomi. They load and hot reload like the other scripts.
- The example `ui_samples` draws the samples of `yomi_ui::samples` without a window and checks their pixels.
- Sketches: the package `ui` of `yomi-ui`, when registered, is drawn over the shapes (`ui::show` and `ui::overlay`) and answers the input. `SketchPlugin::ui_style` gives the looks, `Sketch::ui` holds the shapes, and the message `SketchUiAction` tells that an `ui::action` was pressed in an overlay. The message `SketchUiCue` tells when to play a sound (hover, focus, press, change, back).
- The feature `graph` (off by default): `ui::graph` and `ui::link` of the package `ui`.
- Sketches: `ui::frame` of the package `ui` goes on every frame, with the input that no part took.
- Sketches: the texts of the package `ui` are written with the input method (`Sketch::ui_ime`), its notices go away with the time, and `SketchPlugin::ui_theme` gives the themes of `ui::theme`.
- `YomiPlugin::steps_per_second` counts `flow::wait` and the time limit of `event::wait` in fixed steps of virtual time: a wait always ends after the same number of steps whatever the frame rate, and waits in a row do not drift. It sets `VmConfig::step_rate` of every runner. Without it, waits are counted as before.
- `sketch::FrameRecording` is now `yomi_sketch::frame::FrameRecording`: `to_json` writes a recording that a test can play with `play::recorded` (`tests/recordings/<name>.json`).
- The message `YomiCommandWarning` (`runner`, `warning`): a command had nothing to act on (such as `image::move` on an empty slot) and left everything as it was. The runner goes on.
- The message `YomiFiberFailed` (`runner`, `fiber`, `error`): a runtime error in a fiber other than the main flow ends only that fiber, and the runner goes on. `YomiFailed` is still sent when the whole runner stops.

### Fixed

- Sketches: the corners of nine slices shrank wherever an image was drawn smaller than it is. They now keep their size unless the corners themselves do not fit.
- Sketches: a text at the edge of a `gfx::clip` with nothing else to see in it, such as the first line of a `ui::scroll`, was never drawn.
- A `flow::wait` or `event::wait` of a cancelled flow, such as an arm of `select` not chosen, stayed counted, and the runner failed with `fiber_not_stopped` when it was over.
- Sketches: the texts, images and later layers of a runner without a `Transform` were all drawn at the middle of the canvas, in an undefined order. The plugin now gives such a runner a `Transform` and a `Visibility`.
