# Changelog

Changes to the `yomi-runs` crate. Up to and including 0.5.0, all the crates shared one version, and their changes are listed in the repository's `CHANGELOG.md`. From then on, `yomi-runs` has its own version.

## 0.5.1 (2026-12-31)

### Security

- `DirStore` no longer writes through a symbolic link that others put into its directory.
