# Changelog

Changes to the `yomi-contract` crate. Up to and including 0.5.0, all the crates shared one version, and their changes are listed in the repository's `CHANGELOG.md` (some changes of 0.5.0 are here instead). From then on, `yomi-contract` has its own version.

## 0.5.0 (2026-12-29)

### Changed

- `protocol` counts a stop once, when the fiber stops there, however often other fibers are answered while it waits. The exploration tries every order of the fibers that wait at the same time (`ExploreConfig::orders`).
