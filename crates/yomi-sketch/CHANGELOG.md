# Changelog

Changes to the `yomi-sketch` crate. Up to and including 0.5.0, all the crates shared one version, and their changes are listed in the repository's `CHANGELOG.md` (some changes of 0.5.0 are here instead). From then on, `yomi-sketch` has its own version.

## 0.5.0 (2026-12-29)

### Added

- `play::TestOptions::player` takes a `play::Player`: a package of the host can be shown in tests, take each frame and have commands that answer it (`play::Role`), as `yomi-ui` does for `ui::frame`, `ui::show` and `ui::answer`.
- `frame::check_delta` gives the error of a `dt` that a frame cannot have.
- `gfx::Sprite::pieces` divides nine slices into images that only stretch, for hosts that cannot draw nine slices.
- `gfx::Shape` and the types in it, `gfx::Size` and `gfx::Anchor` implement `Serialize` and `Deserialize`.
- `play::TestOptions::step_rate` counts `flow::wait` in fixed steps.
- `#[test]` labels can wait: `flow::wait` ends on a virtual clock (the one with the least time left first), and a frame of `play` passes its `dt`. More waits than `max_frames` is the new error `play.too_many_waits`.
- The package `play` tests games frame by frame: in a `#[test]` label, `play::frame(input)`, `play::frames(count, input)` and `play::recorded(name)` give frames to the game started with `spawn`. `yomi_sketch::play::run_test` runs the tests of a program (`TestOptions`, `TestReport`), for hosts with packages of their own.
- `frame::FrameRecording` (moved from `yomi-bevy`), with `to_json` and `from_json`: the file that `play::recorded` reads and the Playground saves.
