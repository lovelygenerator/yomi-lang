# Changelog

Changes to the `yomi-diagram` crate.

## 0.1.0 (2026-12-29)

### Added

- First published version. Charts (`Chart`, `layout`, `layout_from`, `svg`, `ascii`), the label transition graph (`label_graph`), and the project model (`project::Model`, with `Model::from_program`) with the charts of labels, coverage, module variables, paths and explored states.
- `layout_sized` lays a chart out with node sizes that the caller gives, and `EdgePath::flat` gives a line with its curves as points, for programs that draw the chart themselves.
