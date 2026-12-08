# yomi-sketch

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-sketch/README.ja.md)

Packages for drawing every frame (sketches, as in Processing) with the yomi language: `gfx` (shapes, curves, text, images and colors, and groups with nested transforms) and `frame` (the stop point of each frame, with the elapsed time and the input).

```rust
let mut reg = yomi_core::Registry::new();
yomi_sketch::register(&mut reg)?; // gfx, then frame
```

A script draws with pure `fn`s that return a `list<gfx::Shape>` (written as a block, `gfx::scene() { … }`, where the `gfx` functions need no `gfx.`), keeps its state in local variables of a label, and passes the shapes to `@frame::next(shapes)`:

```
use sketch::gfx
use sketch::frame

fn draw(x: float) -> list<gfx::Shape> {
  return gfx::scene() {
    clear(hex("#202020"))
    circle(x, 120, 20, fill(hsv(200, 0.6, 0.9)))
  }
}

label start {
  @frame::size(320, 240)
  let x = 0.0
  while true {
    let { dt, input } = @frame::next(draw(x))
    x += 60 * dt
    if input.keys_pressed.contains("Space") {
      x = 0.0
    }
  }
}
```

The host draws the shapes of each `frame::next` stop (`yomi_sketch::frame::shapes`) and resumes with the seconds since the last frame and the input of the frame (`frame::Tick`: mouse, keys, text and wheel). Nothing here draws or measures time. Neither package has state, and a `frame::next` stop leaves the history once resumed, so a sketch can be saved, rolled back and hot-reloaded like any other script. The specifications are `spec/packages/gfx.md` and `frame.md` in the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese).

While the version is 0.x, the commands and types may change.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
