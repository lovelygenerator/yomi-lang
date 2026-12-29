# yomi-ui

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-ui/README.ja.md)

The package `ui` of Yomi: scripts build HUDs and screens (a save menu, settings, a map) as a tree of parts, and the host lays the tree out, draws it and reads the input with this crate.

```
use std::log
use ui

label start {
    ui::overlay("hud", ui::gauge(72, 100).size(240, 16).margin(16))
    let event = @ui::show(ui::column(gap: 8) {
        text("Save", size: 32)
        button("slot1", "The forest")
        button("close", "Close")
    }.padding(32))
    match event {
        ui::Event::Pressed(id) => { @log::info("Pressed ${id}") }
        _ => {}
    }
}
```

```rust
yomi_ui::register(&mut registry)?;
// …compile and run; while flows wait, every frame (`view` is a `UiView`, `tick` a `frame::Tick`):
let input = UiInput::from(&tick);
if let Some(frame) = view.advance(&vm, &registry, size, &host, Some(&tick), &input) {
    draw(&frame.shapes);
    if let Some((fiber, value)) = frame.answer {
        vm.resume_fiber(fiber, Input::Return(value))?;
    }
}
```

- A tree is a plain value without functions, so a script that waits at `ui::show` can be saved, and overlays go into saves.
- `ui::frame` (the feature `frame`, off by default) shows a tree every frame, and returns the time that passed, the input that no part took and what was done on the parts. With `keys`, an `ui::canvas` takes keys while it has the focus. Together they make games that are played inside a screen.
- In tests, `UiPlayer` given to `yomi_sketch::play::TestOptions::player` lets a `#[test]` label use the screen, with input (`play::frame`) and with events (`ui::answer`).
- The parts: groups (`row`, `column`, `grid`, `stack`, `panel`, `scroll`), texts and images, buttons, `check`, `radio`, `tabs`, `dropdown`, `picker`, `slider`, `palette`, texts to write (`text_input`, `text_area`), `calendar`, `date_picker`, `color_picker`, `dialog`, `popover`, `toast`, `canvas` for shapes of the script, `graph`, which places parts joined by lines (the feature `graph`, off by default), and `pan`, whose inside is moved and scaled.
- The shapes are those of `gfx` (`yomi-sketch`), and only `Rect`, `Image`, `Text` and `Clip` (and the `Polyline`s and `Polygon`s of the lines of a `ui::graph`, with the feature `graph`, and the shapes of the script in an `ui::canvas`). Nothing here draws.
- The looks are a theme (`Theme::dark`, `light`, `framed`, or one made from your colors), which scripts choose with `ui::theme`. The feature `tokens` reads and writes its colors and lengths as design tokens (DTCG), and writes them as CSS.
- A host that draws them checks itself with the feature `samples`: shapes to draw, and a check of their pixels.
- The host tells the size of text and images, and the looks behind the names of the styles, with the trait `UiHost`. Every method has a default.
- In Bevy, `SketchPlugin` of `yomi-bevy` does all this.
- With the feature `reference`, `reference_texts()` gives the descriptions (English and Japanese) and examples of every command and type.

The specification is `spec/packages/ui.md`.

## License

MIT OR Apache-2.0
