# Changelog

Changes to the `yomi-contract` crate. Up to and including 0.5.0, all the crates shared one version, and their changes are listed in the repository's `CHANGELOG.md` (some changes of 0.5.0 are here instead). From then on, `yomi-contract` has its own version.

## 0.5.1 (2027-01-01)

### Added

- `ContractHost::untried`: the rules that no path of the search put to the test, so that nothing says that they hold.

### Changed

- `ContractHost` gives the numbers of the rules it tried in `ExploreHost::reached`, so `ExploreReport::witnesses` has more than the `reach` rules met. `reach_outcomes` is the same.
- The record of `protocol <b> leads to <a>` tells apart a path that has not stopped at `<b>` from one that has stopped at `<a>` after it, so a search with such a line can have more states.

## 0.5.0 (2026-12-29)

### Changed

- `protocol` counts a stop once, when the fiber stops there, however often other fibers are answered while it waits. The exploration tries every order of the fibers that wait at the same time (`ExploreConfig::orders`).
