# Changelog

Changes to the `yomi-ui` crate. It has its own version.

## 0.5.1 (2026-12-31)

### Security

- `ui::overlay` and `ui::remove` now add their work to `max_cost_per_run` by the number of overlays shown.

## 0.5.0 (2026-12-29)

- New crate: the package `ui` (experimental). Scripts build a HUD or a screen as a tree of parts (`ui::column`, `ui::button`, …) and show it with `ui::show`, which returns what a person pressed or changed, or with `ui::overlay`, which does not stop. The host lays the tree out with `layout`, draws the shapes (`gfx::Shape`) of `Laid::shapes` and passes the input to `input`.
- Parts and looks for screens with tabs, choices and confirmations: `ui::picker` (one of several texts), `ui::dialog` (parts in front of the whole screen, which takes the input), `.selected(on)` with `PartState::Selected`, and `.tooltip(s)`. The left stick of a gamepad moves the focus, and `UiFrame::cues` tells when to play a sound.
- Parts to write and choose with: `ui::text_input` and `ui::text_area` (with the caret, the keys and the input method), `ui::radio`, `ui::tabs`, `ui::dropdown`, `ui::palette`, `ui::calendar`, `ui::date_picker` and `ui::color_picker`; `ui::popover` (parts next to a part), `ui::canvas` (shapes of the script, with the points pressed), `ui::title`, `ui::icon_button`, `ui::toast` (a notice that goes away) and `ui::theme`. A button has `icon`, a check `caption` and a slider `live`. New events: `Edited`, `Dated`, `Colored` and `Touched`. A `canvas` also gives the shapes of the script, and `Group` around them.
- Parts joined by lines: `ui::graph` places its children in ranks (laid out by `yomi-diagram`) with the lines of `ui::link` between them, and `ui::pan` shows a part of something large, which is dragged, follows the focus and is scaled by the wheel (`Event::Changed` with the scale). `.id(s)` names any part. `ui::graph` and `ui::link` need the feature `graph` (off by default), which brings `yomi-diagram`; without it, a script that uses them does not compile. A graph also gives `Polyline` and `Polygon`, which `samples::lines` checks; a scale needs nothing from the host.
- Looks: `Theme` (dark, light or framed, made from `Roles`, which `KeyColors` and a `Mode` give; `Roles::issues` checks the contrast) is what `UiHost::theme` gives for the name of `ui::theme`. Looks go from one state to another over `UiHost::motion` seconds. The feature `tokens` reads and writes the roles as design tokens (DTCG) and writes them as CSS.
- For hosts, `UiView::frame` takes the whole `UiSlice` (the overlays, the notice and the theme), `UiInput` has `dt`, `held`, `text` and `preedit` and is made from a `frame::Tick`, and `UiFrame::ime` tells where text is written now.
- Games inside a screen: `ui::frame` (the feature `frame`, off by default) shows a tree every frame and returns a `ui::Tick` with the seconds, the input that no part took and the events of the parts. `ui::canvas` has `keys`: it takes the focus, and gives each of them as the new `Event::Key`. `UiView::advance` finds the tree that waits and gives the flow to resume with its value (`UiFrame::answer`), for `ui::show` and `ui::frame`. `UiInput` has `others`, the names of the keys that are none of `UiKey`.
- Tests of screens: `UiPlayer` for `yomi_sketch::play::TestOptions::player` gives the input of `play::frame` to the parts, and `ui::answer` gives an event.
- What a host has to keep when it draws the shapes is written in `spec/packages/ui.md`, and the feature `samples` checks it: `samples::all` gives shapes to draw, and `Sample::check` looks at the pixels. Shapes without an area and empty texts are no longer given.
