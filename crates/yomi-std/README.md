# yomi-std

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/README.ja.md)

The standard packages of the yomi language: `flow`, `math`, `text`, `json`, `audio`, `image`, `screen`, `input`, `event`, `tween`, `spatial`, `rand`, `grid`, `log`, `metrics`, `regex` and `geom`.

```rust
let mut reg = yomi_core::Registry::new();
yomi_std::register_all(&mut reg)?; // registers all of them at once
```

To pick packages, use `yomi_core::Registry::package`. The audio, image and screen effects keep state and cues. At a stop point, the host reads the cues with `Vm::package_cues` (and the state with `Vm::package_state`), plays the sounds and draws the pictures. For exploring every branch of a script (`yomi_core::explore`), `yomi_std::test_answers` gives the answers to try at `input.*` and `event::wait`. `tween` builds tweens and timelines (values that change with time, laid out in sequence and in parallel) as plain values that a script reads at a time. `spatial` finds near points, pairs of points within a distance and overlapping circles, so that a script does not compare every pair in a loop. `log` hands records shaped like OpenTelemetry logs to the host, and spans written as `call log::span("payment") { … }` that may stay open across saves. `metrics` records values to counters, histograms and gauges that the host declared with `yomi_std::metrics::declare` (a name or attribute it did not declare is a compile error; their units and descriptions reach the declaration file and the editor). The specification of each package is in `spec/packages/` of the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese).

While the version is 0.x, the commands and the shape of the state of the packages may change.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
