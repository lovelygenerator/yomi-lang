# yomi-sketch-bevy

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-sketch-bevy/README.ja.md)

Draws [yomi](https://github.com/lovelygenerator/yomi-lang) sketches in [Bevy](https://bevyengine.org/): scripts that draw every frame with the `gfx` and `frame` packages of `yomi-sketch`.

```rust
App::new()
    .add_plugins(DefaultPlugins)
    .add_plugins(YomiPlugin::new(yomi_sketch::register).script("sketches/ball.yomi"))
    .add_plugins(SketchPlugin::default());
```

- Works on top of `yomi-bevy`. When a script stops at `frame.next(shapes)`, the plugin draws the shapes on the runner's canvas and resumes it in the next frame with the elapsed seconds and the input (keys, mouse).
- Shapes, paths and lines are tessellated with lyon; text and images are drawn as `Text2d` and `Sprite`.
- `SketchPlugin::fixed_step` runs the sketch with a fixed time step; `SketchPlugin::font` sets the font.

| yomi-sketch-bevy | Bevy | yomi-core | Rust |
| --- | --- | --- | --- |
| 0.2 | 0.20 | 0.2 | 1.97.1 or later |

The specification is `spec/host/11-sketch-bevy.md` and `spec/packages/gfx.md`, `frame.md` in the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese). While the version is 0.x, the API may change.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
