# Changelog

Changes to the `yomi-otel` crate. Up to and including 0.5.0, all the crates shared one version, and their changes are listed in the repository's `CHANGELOG.md` (some changes of 0.5.0 are here instead). From then on, `yomi-otel` has its own version.

## 0.5.0 (2026-12-29)

### Added

- A fiber that a runtime error ended adds an `exception` event (`exception.type`, `exception.message`, `yomi.fiber`, `code.function.name`, `code.line.number`) to the span of the step.
