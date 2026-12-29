# yomi-std

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/README.ja.md)

The standard packages of the Yomi language: `flow`, `math`, `text`, `json`, `input`, `event`, `tween`, `spatial`, `rand`, `grid`, `log`, `metrics`, `regex`, `geom`, `color`, `time`, `noise`, `heap` and `hash`.

```rust
let mut reg = yomi_core::Registry::new();
yomi_std::register_all(&mut reg)?; // registers all of them at once
```

`flow`, `event` and `input` have stop commands, which the host answers (`yomi_std::STOP_COMMANDS`). A host that does not answer them registers the other packages with `yomi_std::register_compute` (and `register_stops` registers only those three). What a script receives from the host comes through stop commands; what it hands to the host comes through cues (`event::emit` hands named events, `log` and `metrics` hand records). To pick packages, use `yomi_core::Registry::package`. Sounds, images and screen effects for scenes are in the crate `yomi-present` (`use present::audio`). For exploring every branch of a script (`yomi_core::tools::explore`, with the feature `dev` of `yomi-core`), `yomi_std::test_answers` gives the answers to try at `input::*` and `event::wait`. `tween` builds tweens and timelines (values that change with time, laid out in sequence and in parallel) as plain values that a script reads at a time. `spatial` finds near points, pairs of points within a distance and overlapping circles, so that a script does not compare every pair in a loop. `log` hands records shaped like OpenTelemetry logs to the host, and spans written as `call log::span("payment") { … }` that may stay open across saves. `metrics` records values to counters, histograms and gauges that the host declared with `yomi_std::metrics::declare` (a name or attribute it did not declare is a compile error; their units and descriptions reach the declaration file and the editor). `noise` gives Perlin noise and its fractal sums from coordinates and a seed (the same everywhere, drawing no random numbers). `heap` keeps a priority queue (a min-heap) in a `list`. `text` also measures display width (wide characters count 2), wraps lines with Japanese line-breaking rules, converts kana and full-width forms, and fills `{name}` templates. The specification of each package is in `spec/packages/` of the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese).

The feature `std` is on by default. Without it the crate builds with `no_std` and `alloc` (for embedded devices), like `yomi-core`.

While the version is 0.x, the commands and the shape of the state of the packages may change.

With the feature `reference`, `reference_texts()` gives the descriptions (English and Japanese) and examples of every command and type of these packages, for `yomi_core::reference::Reference`.

With the feature `angle-table`, `geom::Angle` reads its sine and cosine from a built-in quarter-turn table (about 64 KB) instead of computing them; the results are the same.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
