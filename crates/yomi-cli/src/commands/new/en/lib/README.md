# PACKAGE_NAME

A Yomi library made from the `lib` template of `yomi new`.

## Files

- `yomi.toml`: the settings of the project (`[lib]` makes it a library).
- `lib.yomi`: a `pub fn` and its test. Other packages use it with `use PACKAGE_NAME::lib`.

## What to write next

1. Replace the `pub fn` in `lib.yomi` with the calculations of this library, and fix the test to match.
2. Add a module with `yomi new --file module <name>` and tests with `yomi new --file test <name>`.
3. Write this package in `[dependencies]` of the `yomi.toml` that uses it.

## Commands

- `yomi test`: run the tests.
- `yomi check`, `yomi fmt`: diagnostics and formatting.
- The language on one page: <https://github.com/lovelygenerator/yomi-lang/blob/main/guide/en/00-one-page.md> (give it
  first to an AI that writes scripts).
