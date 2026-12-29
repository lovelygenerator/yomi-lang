# yomi-bevy

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-bevy/README.ja.md)

A [Bevy](https://bevyengine.org/) plugin that runs [Yomi](https://github.com/lovelygenerator/yomi-lang) scripts: dialogue, quests and other game logic that can stop in the middle, be saved and resume.

```rust
App::new()
    .add_plugins(DefaultPlugins)
    .add_plugins(
        YomiPlugin::new(|reg: &mut Registry| {
            reg.stop::<(String,), ()>("ui::say")?;
            reg.bind(Sugar::Plain, "ui::say")?;
            Ok(())
        })
        .script("scripts/main.yomi")
        .immediate(["ui::say"]),
    );

// Start a script
commands.spawn(YomiRunner::new().start("main::start"));
```

- A script runs in a `YomiRunner` component. Stop commands come to the game as `YomiCommand` messages, and the game answers with `YomiResume` (`YomiResume::reply(&command, value)` answers the flow that sent it, for fibers). `flow::wait` and `event::wait` are handled by the plugin in virtual time (`Time<Virtual>`: pausing and speeding up follow it), and with `YomiPlugin::steps_per_second(60)` in fixed steps, 60 in a second, so that a wait always ends at the same step whatever the frame rate; `YomiEvent` delivers events. A runtime error ends the runner with `YomiFailed`; in a fiber it ends only that fiber, with `YomiFiberFailed`, and the others go on. A command with nothing to act on, such as `image::move` on an empty slot, sends `YomiCommandWarning`, and the script goes on.
- Scripts are assets (`.yomi`; `name.script.yomi` files are scripts with the script syntax, and the module name is the part before the first `.`). Editing a file replaces the program of the running scripts (hot reload). Named programs can be added while the app runs. `YomiPlugin::module(name, include_str!(…))` adds a library that is compiled into the app to every program, and `YomiPlugin::dialect(name, module)` (feature `unstable-dialect`, unstable) reads `*.<name>.yomi` files with a converter written in Yomi.
- A runner made with `start("")` waits idle: the game starts labels with arguments (`YomiRunner::start_label`; their end gives `YomiReturned`) and calls `fn`s for values (`YomiRunner::call_fn`), once per frame for example. With `YomiRunner::every_frame("main::update")`, the plugin starts the label in every frame, with the arguments in a `YomiArgs` component.
- Saves: `YomiRunner::save` and `load`. The persistent data (clear records, passed lines) is written with `save_persistent` and given back to a new runner with `YomiRunner::persistent` after the app starts again. `YomiRunner::persistent_revision` changes only when the persistent data may have changed, so the app can write it only then.
- Limits of a run (cost, value sizes, history length): `YomiPlugin::config` or `YomiRunner::config`.
- Text tables (`.texts`) for other languages, switched while the game runs.
- The cues of the `audio`, `image` and `screen` packages (`yomi-present`, registered with the standard packages; leave them out with `without_present()`) come out as messages; the game decides how to play and show them.

- The module `yomi_bevy::sketch` draws scripts that use the `gfx` and `frame` packages of `yomi-sketch` (sketches). When a script stops at `frame::next(shapes)`, the shapes are drawn on the runner's canvas, and the script resumes in the next frame with the elapsed time and the input (keys, mouse, gamepads and the input method: while the shapes hold a `gfx::ime(x, y)`, the window's input method is on with its candidates near the point). Fibers that stop at `frame::tick()` resume with the same time and input without drawing; only one fiber at a time may wait at `frame::next` (a second one fails the runner). The example `bouncing` (feature `window`) shows one. With `SketchPlugin::draw_while_stopped("main::draw")`, a `fn` of the script draws every frame while it is stopped elsewhere (a conversation, `flow::wait`). `SketchPlugin::font` and `fonts([(name, path)])` give the fonts of text, and `gfx::measure` measures with them once loaded; clips (`gfx::clip`) are drawn into images by cameras of their own. A runner with a `FrameRecorder` records the `frame::Tick` of each frame and saves every 30 frames: `SketchRewind { runner, frames }` takes it back (loads the save before and gives the recorded input again), and `SketchReplay { runner, recording }` runs it again from the start with the recorded input.

- With the package `ui` of `yomi-ui` registered too, the same module draws the screens and HUDs that the script builds (`ui::show`, `ui::frame`, `ui::overlay`) over the sketch, and gives them the pointer, the wheel, the keys and the gamepads. `SketchPlugin::ui_theme` gives the themes, `SketchPlugin::ui_style` the looks behind the style names, and a press of an `ui::action` in an overlay comes out as the message `SketchUiAction`. The feature `graph` adds `ui::graph` and `ui::link` (parts joined by lines). Answers of `ui::show` and `ui::frame` are not in the recordings of `FrameRecorder`.

Otherwise the UI is up to the game. The examples `dialogue_ui` and `mini_game_ui` (feature `window`) show one way with `bevy_ui`. The example `ui_samples` checks how the plugin draws the package `ui`.

| yomi-bevy | Bevy | yomi-core | Rust |
| --- | --- | --- | --- |
| 0.5 | 0.20 | 0.5 | 1.97.1 or later |

The specification is `spec/host/10-bevy/` in the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese). While the version is 0.x, the API may change.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
