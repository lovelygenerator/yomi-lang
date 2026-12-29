# yomi-diagram

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-diagram/README.ja.md)

Charts of Yomi scripts, as SVG and as text, the same on every machine: text is measured with the widths of Noto Sans JP built into the crate (`yomi-text-metrics`), not with the fonts installed.

- `project`: the **project model**, what the compiled scripts are made of, as one JSON document: the modules, the labels with their stop points, the transitions between labels (`jump`, `call`, `spawn`), the module variables and the labels that read and write them, and the rules of the contract files with the names they point at (`Model::from_program`). From the model and the results of exploring the scripts, it draws the charts of the labels (with the coverage of a search over them), the module variables, one path (a sequence chart of the stops and the answers) and the explored states.
- `Chart`, `layout` and `svg` / `ascii`: a chart (flowcharts with groups, and sequence charts), its layout, and its output. `layout_from` keeps the places of the nodes between runs, so small edits keep a chart steady.
- `label_graph`: the label transition graph of the playground.

The `yomi` command draws these charts with `yomi model` (the model as JSON), `yomi diagram` (`labels`, `variables`, `path`, `coverage`, `states`) and `--html` of `yomi verify`, `yomi test` and `yomi compat` (a report with the charts). The specification is `spec/host/23-diagram.md` in the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese).

The API and the form of the model are unstable while the version is 0.x.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
