# 09 Drawing sketches

yomi can also be used, like Processing, to draw a picture every frame (a **sketch**). The script makes the picture with pure `fn`s that return lists of shapes, and stops once per frame with `@frame::next(shapes)`. While it is stopped, the host draws the shapes, then resumes it with the elapsed time and the input.

Like any other script, a sketch runs on the VM that stops at stop points. So save and load, hot reload (`--watch` in [08 Testing and debugging](08-test-and-debug.md)) and `yomi debug` all work for sketches as they are.

The packages are `gfx` (shapes and colors) and `frame` (the frame stop point) of the `yomi-sketch` crate. Both are in the built-in registry of the `yomi` command.

## The first sketch

```yomi
use sketch::gfx
use sketch::frame

fn draw(x: float) -> list<gfx::Shape> {
    return gfx::scene() {
        clear(hex("#202830"))
        circle(x, 120, 20, fill(hsv(200, 0.6, 0.95)))
    }
}

label start {
    @frame::size(320, 240)
    let x = 20.0
    while true {
        let { dt } = @frame::next(draw(x))
        x += 80 * dt
        if x > 300 {
            x = 20.0
        }
    }
}
```

- The origin is the top left; x grows to the right and y grows downward. The unit is the logical pixel.
- Color components go from 0.0 to 1.0. `gfx::rgb255`, `gfx::hex` and `gfx::hsv` make colors from other notations.
- An integer literal (`120`) can be written as is for an argument that expects a `float`.
- `gfx::scene() { … }` is the list of the shapes of the lines in the block, in order (a block argument; see [02 Script basics](02-script-basics.md)). Inside the block, `gfx.` can be left out.
- Shapes are drawn in list order. Later shapes are drawn on top.
- `@frame::next` returns a `frame::Tick`. `let { dt } = …` takes the time since the previous frame (in seconds).
- State (`x`) is kept in the label's local variables. `fn`s are pure, so the list of shapes is made again each time it is drawn.

Without a screen, `yomi run` shows how it moves. It prints the shapes of `frame::next` on one line, and Enter goes to the next frame (1/60 second later).

## Taking input

The `input` of `frame::Tick` holds the mouse and keys of that frame.

```yomi
use sketch::gfx
use sketch::frame

fn draw(points: list<gfx::Point>) -> list<gfx::Shape> {
    return gfx::scene() {
        clear(gray(0.1))
        for p in points {
            circle(p.x, p.y, 6)
        }
    }
}

label start {
    let points: list<gfx::Point> = []
    while true {
        let { input } = @frame::next(draw(points))
        if let Some(p) = input.mouse {
            if input.mouse_pressed.contains("left") {
                points.push(p)
            }
        }
        if input.keys_pressed.contains("Backspace") && points.len() > 0 {
            points.remove(points.len() - 1)
        }
    }
}
```

- `mouse` is the cursor position (in canvas coordinates). It is `None` outside the window.
- `mouse_pressed`, `mouse_down` and `mouse_released` are lists of button names (`left`, `right`, `middle`).
- `keys_pressed`, `keys_down` and `keys_released` are lists of key names (W3C `code`: `Space`, `KeyA`, `ArrowLeft` and so on). Typed characters are in `text`, and the wheel is `wheel`.

## Shapes, lines and fills

| Command | Shape |
| --- | --- |
| `gfx::circle`, `gfx::ellipse`, `gfx::rect`, `gfx::polygon` | Shapes with a fill and an outline (`gfx::Paint`) |
| `gfx::line`, `gfx::polyline`, `gfx::bezier`, `gfx::arc` | Lines (`gfx::Stroke`) |
| `gfx::path` | Shapes made from a list of segments (holes, curves) |
| `gfx::text` | Text (one of 9 anchor points) |
| `gfx::image`, `gfx::image_sized` | Images (chosen by name) |
| `gfx::place`, `gfx::group`, `gfx::translate`, `gfx::rotate`, `gfx::scale` | Transform a group of shapes |
| `gfx::style` | Give a fill, line or text color to all shapes that do not set one |

Fills, lines and colors can be left out. Then the fill (`paint`), line (`pen`) and text color (`color`) of the enclosing `gfx::style` are used. Without a `style`, the fill is white, the line is white with width 1, and text is white. Make a line style with `gfx::pen(color, width)`; it is used both for line shapes and for outlines. Change the cap (`gfx::Cap`) and join (`gfx::Join`) with `gfx::with_cap` and `gfx::with_join`.

```yomi
use sketch::gfx

fn draw() -> list<gfx::Shape> {
    let pen = gfx::pen(gfx::hsv(40, 0.8, 1), 6)
    let round = gfx::with_cap(pen, gfx::Cap::Round)
    let sharp = gfx::with_join(pen, gfx::Join::Miter)
    return gfx::scene() {
        clear(gray(0.1))
        line(20, 30, 140, 30, round)
        polyline(sharp) { pt(20, 120); pt(60, 80); pt(100, 120); pt(140, 80) }
        bezier(pt(180, 120), pt(200, 20), pt(260, 20), pt(280, 120), pen)
        arc(pt(80, 190), 30, 0, 4.5, round)
        rect(180, 160, 80, 50, fill_stroke(gray(0.3), pen))
        style(fill(hsv(120, 0.5, 0.8))) {
            circle(40, 220, 10)
            rect(60, 210, 20, 20)
        }
    }
}

label start {
    let _shapes = draw()
    end
}
```

- Angles are in radians: 0 points right on the screen, and angles grow clockwise on the screen (they match the `sin` and `cos` methods of `float` as they are).
- A negative radius or width, or a `polygon` with fewer than 3 points, is a runtime error (codes such as `gfx.negative_size` and `gfx.too_few_points`).

## Building with groups

`gfx::place(x, y, angle: angle, scale: factor) { … }` transforms the group of shapes in the block: scale, then rotate, then move (every argument can be left out). Groups can nest, so a picture with parts that turn on their own can be written without computing coordinates. For different scales on x and y use `gfx::scale`; to pass a transform as a value use `gfx::group(gfx::transform(…))`.

```yomi
use std::math
use sketch::gfx
use sketch::frame

// Three blades turned around the hub, and the whole thing turned over time
fn windmill(t: float) -> gfx::Shape {
    return gfx::place(160, 100) {
        rect(-4, 0, 8, 120, fill(hex("#c8a46e")))
        place(angle: t * 1.5) {
            for k in range(0, 3) {
                place(angle: to_float(k) * math::tau() / 3) {
                    polygon(fill(gray(0.9))) { pt(0, 0); pt(70, -10); pt(70, 10) }
                }
            }
        }
    }
}

label start {
    let t = 0.0
    while true {
        let { dt } = @frame::next() {
            clear(gray(0.1))
            windmill(t)
        }
        t += dt
    }
}
```

`gfx::Shape` is a recursive type that contains itself (the list of shapes in a `Group`). Values nest up to 64 levels, so groups nest up to about 30 levels (beyond that, the runtime error `value_too_deep`).

## Making shapes with paths

A path is a list of `gfx::move_to`, `gfx::line_to`, `gfx::quad_to`, `gfx::cubic_to`, `gfx::arc_to` and `gfx::close`, which can be written in the block of `gfx::path(fill) { … }`. Starting again with `move_to` puts several outlines in one path. How overlapping parts are filled is chosen by the fill rule.

```yomi
use std::math
use sketch::gfx

fn square(x: float, y: float, size: float) -> list<gfx::Seg> {
    return [
        gfx::move_to(gfx::pt(x, y)),
        gfx::line_to(gfx::pt(x + size, y)),
        gfx::line_to(gfx::pt(x + size, y + size)),
        gfx::line_to(gfx::pt(x, y + size)),
        gfx::close(),
    ]
}

fn draw() -> list<gfx::Shape> {
    // With the even-odd rule, the inner square becomes a hole
    let frame_segs = square(20, 20, 120)
    for s in square(50, 50, 60) {
        frame_segs.push(s)
    }
    // A sector: a line from the center to the start of the arc, the arc, back to the center
    let c = gfx::pt(240, 80)
    return gfx::scene() {
        clear(gray(0.1))
        path(fill(hsv(200, 0.6, 0.9)), gfx::FillRule::EvenOdd, frame_segs)
        path(fill(hsv(55, 0.9, 1))) {
            move_to(c)
            arc_to(c, 60, 0.4, math::tau() - 0.4)
            close()
        }
    }
}

label start {
    let _shapes = draw()
    end
}
```

- The fill rule of `gfx::path` is nonzero (the default of SVG and Canvas). With nonzero, an outline drawn in the opposite direction becomes a hole.
- Choosing even-odd (`gfx::FillRule::EvenOdd`) with the second argument makes overlapping parts holes, whatever their direction.

## Moving with tweens

The standard package `std::tween` makes values that change over time (tweens). Start with `tween::from(start value)`, chain `to`, `by`, `hold`, `yoyo`, `forever` and so on, and read the value at time `t` with `at(t)`. Named tweens arranged with `seq` (one after another), `par` (at the same time) and `stagger` (each a little later) make a timeline, read with `get(name, t)`. Both are values without state, so they can be made in the drawing `fn` and used right away.

```yomi
use std::tween
use sketch::gfx
use sketch::frame

fn intro() -> tween::Timeline {
    return tween::seq() {
        par() {
            track("x", from(20).to(260, 0.8, ease: tween::Ease::OutCubic))
            track("size", from(0).to(24, 0.4, ease: tween::Ease::OutBack))
        }
        wait(0.3)
        track("x", from(260).to(160, 0.5, ease: tween::Ease::InOutSine))
    }
}

fn draw(t: float) -> list<gfx::Shape> {
    let tl = intro()
    let pulse = tween::from(1).to(1.2, 0.3, ease: tween::Ease::InOutSine).yoyo().forever()
    return gfx::scene() {
        clear(gray(0.1))
        place(tl.get("x", t), 120, scale: pulse.at(t)) {
            circle(0, 0, tl.get("size", t), fill(hsv(200, 0.6, 0.95)))
        }
    }
}

label start {
    let t = 0.0
    while true {
        let { dt } = @frame::next(draw(t))
        t += dt
    }
}
```

- Choose the easing with `tween::Ease` (`OutCubic`, `InOutSine`, `OutBack`, `OutBounce` and so on).
- To start partway, write `at(t - start time)` or `get(name, t - start time)`.
- The example above makes the timeline again each time it draws. The value is small, so the cost is small; to make it only once, keep it in a `let` of the label and pass it to the drawing `fn`.

```yomi
use std::tween
use sketch::gfx
use sketch::frame

fn draw(tl: tween::Timeline, t: float) -> list<gfx::Shape> {
    return gfx::scene() {
        circle(tl.get("x", t), 120, 16)
    }
}

label start {
    let tl = tween::track("x", tween::from(20).to(300, 1, ease: tween::Ease::InOutSine).yoyo().forever())
    let t = 0.0
    while true {
        let { dt } = @frame::next(draw(tl, t))
        t += dt
    }
}
```
- Whether it has ended is `done(t)` for a tween and `finished(t)` for a timeline.
- `mirror()` plays the timeline and then goes back from the end (twice as long). `names()` lists the names used; tests can use it to catch typos.
- To move points or colors, make one tween that goes from 0 to 1 and mix with `tween::lerp(a, b, k)` and `gfx::lerp_color`.

```yomi
use std::tween
use sketch::gfx

fn marker(tl: tween::Timeline, t: float) -> gfx::Shape {
    let k = tl.get("k", t)
    let x = tween::lerp(20, 300, k)
    let y = tween::lerp(40, 200, k)
    let c = gfx::lerp_color(gfx::rgb(1, 0.4, 0.2), gfx::rgb(0.2, 0.6, 1), k)
    return gfx::circle(x, y, 12, gfx::fill(c))
}

fn path_of() -> tween::Timeline {
    return tween::track("k", tween::from(0).to(1, 2, ease: tween::Ease::InOutSine)).mirror()
}
```

The full rules are in the spec, `spec/packages/tween.md`.

## Drawing with Bevy

The module `yomi_bevy::sketch` of `yomi-bevy` has the plugin that draws sketches in a Bevy app. The windowed example is `cargo run --example bouncing --features window` in `crates/yomi-bevy`.

Add the plugin that runs scripts and the plugin that draws to the app.

```rust
.add_plugins(YomiPlugin::new(yomi_sketch::register).script("bouncing.yomi"))
.add_plugins(SketchPlugin::default())
```

Place a camera and an entity that runs the script.

```rust
fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);
    commands.spawn(YomiRunner::new());
}
```

- Shapes become meshes, text becomes `Text2d`, and images become `Sprite`s, laid out on the canvas (the size given by `frame::size`).
- The mouse and keys reach the script as the input of that frame.
- Saving the script while it runs replaces it on the spot, and the state (local variables) carries on.

A host without Bevy draws the shapes of the `frame::next` stop point (`yomi_sketch::frame::shapes`) itself and resumes with a `frame::Tick` (`yomi_sketch::frame::Tick::idle(dt)` is a `Tick` without input). The full rules are in the spec, `spec/packages/gfx.md` and `frame.md`, and `spec/host/10-bevy/11-sketch.md`.
