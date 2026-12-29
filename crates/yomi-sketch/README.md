# yomi-sketch

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-sketch/README.ja.md)

Packages for drawing every frame (sketches, as in Processing) with the Yomi language: `gfx` (shapes, curves, text, images and colors, clips, and groups with nested transforms), `frame` (the stop point of each frame, with the elapsed time and the input) and `play` (tests that play a game frame by frame).

```rust
let mut reg = yomi_core::Registry::new();
yomi_sketch::register(&mut reg)?; // gfx, frame, then play
```

A script draws with pure `fn`s that return a `list<gfx::Shape>` (written as a block, `gfx::scene() { … }`, where the `gfx` functions need no `gfx::`), keeps its state in local variables of a label, and passes the shapes to `@frame::next(shapes)`:

```
use sketch::gfx
use sketch::frame
use std::color

fn draw(x: float) -> list<gfx::Shape> {
  return gfx::scene() {
    clear(color::hex("#202020"))
    circle(x, 120, 20, fill(color::hsv(3.49, 0.6, 0.9)))
  }
}

label start {
  @frame::size(320, 240)
  let mut x = 0.0
  while true {
    let { dt, input } = @frame::next(draw(x))
    x += 60 * dt
    if input.keys_pressed.contains("Space") {
      x = 0.0
    }
  }
}
```

The host draws the shapes of each `frame::next` stop (`yomi_sketch::frame::shapes`) and resumes with the seconds since the last frame and the input of the frame (`frame::Tick`: mouse, keys, text, wheel, gamepads and the text being composed in the input method). Nothing here draws or measures time. `gfx::measure` asks the host for the size of a text's box through `gfx::TextMeasurer` (lent with `VmConfig::host_data`), and estimates it when none is lent. Neither package has state, and a `frame::next` stop leaves the history once resumed, so a sketch can be saved, rolled back and hot-reloaded like any other script. Only one fiber per canvas may wait at `frame::next`; other fibers that update every frame wait at `@frame::tick()`, which returns the same `frame::Tick` without drawing. The specifications are `spec/packages/gfx.md` and `frame.md` in the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese).

Tests play the game: a `#[test]` label starts it with `spawn`, gives it frames of input with `play` and checks its state (a `save var`) with `assert`. `yomi test` runs them, and `yomi_sketch::play::run_test` runs them in hosts with packages of their own. `play::recorded("name")` gives the frames of a recording (`frame::FrameRecording`).

```
#[test]
label the_player_stops_at_the_wall {
  spawn start()
  @play::frames(600, frame::Input { keys_down: ["ArrowRight"], .. })
  assert_eq(x, 100)
}
```

While the version is 0.x, the commands and types may change.

With the feature `reference`, `reference_texts()` gives the descriptions (English and Japanese) and examples of every command and type of these packages, for `yomi_core::reference::Reference`.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
