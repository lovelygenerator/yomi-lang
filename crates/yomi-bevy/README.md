# yomi-bevy

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-bevy/README.ja.md)

A [Bevy](https://bevyengine.org/) plugin that runs [yomi](https://github.com/lovelygenerator/yomi-lang) scripts: dialogue, quests and other game logic that can stop in the middle, be saved and resume.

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

- A script runs in a `YomiRunner` component. Stop commands come to the game as `YomiCommand` messages, and the game answers with `YomiResume`. `flow::wait` and `event::wait` are handled by the plugin in virtual time (`Time<Virtual>`: pausing and speeding up follow it); `YomiEvent` delivers events.
- Scripts are assets (`.yomi`; `name.script.yomi` files are scripts with the script syntax, and the module name is the part before the first `.`). Editing a file replaces the program of the running scripts (hot reload). Named programs can be added while the app runs.
- A runner made with `start("")` waits idle: the game starts labels with arguments (`YomiRunner::start_label`; their end gives `YomiReturned`) and calls `fn`s for values (`YomiRunner::call_fn`), once per frame for example. With `YomiRunner::every_frame("main::update")`, the plugin starts the label in every frame, with the arguments in a `YomiArgs` component.
- Saves: `YomiRunner::save` and `load`. The persistent data (clear records, passed lines) is written with `save_persistent` and given back to a new runner with `YomiRunner::persistent` after the app starts again.
- Limits of a run (cost, value sizes, history length): `YomiPlugin::config` or `YomiRunner::config`.
- Text tables (`.texts`) for other languages, switched while the game runs.
- The cues of the `audio`, `image` and `screen` packages come out as messages; the game decides how to play and show them.

- The module `yomi_bevy::sketch` draws scripts that use the `gfx` and `frame` packages of `yomi-sketch` (sketches). When a script stops at `frame::next(shapes)`, the shapes are drawn on the runner's canvas, and the script resumes in the next frame with the elapsed time and the input (keys and mouse). The example `bouncing` (feature `window`) shows one.

The UI is up to the game. The examples `dialogue_ui` and `mini_game_ui` (feature `window`) show one way with `bevy_ui`.

| yomi-bevy | Bevy | yomi-core | Rust |
| --- | --- | --- | --- |
| 0.2 | 0.20 | 0.2 | 1.97.1 or later |

The specification is `spec/host/10-bevy/` in the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese). While the version is 0.x, the API may change.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
