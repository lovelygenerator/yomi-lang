# Changelog

Changes to the `yomi-wasm` crate. Up to and including 0.5.0, all the crates shared one version, and their changes are listed in the repository's `CHANGELOG.md` (some changes of 0.5.0 are here instead). From then on, `yomi-wasm` has its own version.

## 0.5.1 (2026-12-31)

### Added

- `YomiError.locals`: the names of the variables that made the position lost, on an error of a load or a reload.

## 0.5.0 (2026-12-29)

### Added

- `Yomi.report`: the counts of `coverage` have `skippedLabels`, the labels with `#[explore(skip)]` that the exploration did not go into.
- `Yomi.report(sources, { start?, maxStates? })`: the checks of `yomi report` on the given sources (errors and warnings, formatting, tests, paths, coverage and contract attributes) as one verdict, with the state, the counts and the problems of each, and what the exploration reached of each label.
- The package `ui` (`yomi-ui`) is registered. `Run.ui(width, height, tick, measure?)` lays out the trees of `ui::show` and `ui::overlay` and the notice of `ui::toast`, takes a `frame::Tick` and a function that measures text with the fonts of the page, and returns the shapes (as `Run.shapes` does), the event to answer with and the action pressed in an overlay.
- `Run.ui` also shows the tree of `ui::frame` and gives its answer at every tick. `runTests` runs `#[test]` labels that show screens.
- `Run.shapes(fiber)`: the shapes of a `frame::next` as one `Float64Array` and a table of strings, which is much faster to pass (also to another thread) than the JSON form.
- `Run.next({ omitArgs })` and `Run.waiting({ omitArgs })` leave out the arguments of the named commands. The other values are converted once instead of twice.
- `Run.elapse(seconds)`: lets time pass for the `flow::wait`s and answers those that end.
- `Run.fibers()` (the live fibers with their parent, label and state) and `Run.fiberEvents()` (the fibers started and ended in the last `next`, for a run made with `recordFibers: true`).
- `Program.runTests(filter?, recordings?)` also runs `#[test]` labels (`sketch::play`): `recordings` are the texts of the recordings by name, and the results have `frames`.
- `Run.commandWarnings()`: the warnings commands left in the last `next` (`fiber`, `code`, `message`, `module`, `label`, `line`), such as `image::move` on an empty slot. `next` goes on instead of throwing.
- `Run.failedFibers()`: the fibers that a runtime error ended in the last `next` (`fiber`, `code`, `message`, `module`, `label`, `line`). `next` goes on with the others instead of throwing.
