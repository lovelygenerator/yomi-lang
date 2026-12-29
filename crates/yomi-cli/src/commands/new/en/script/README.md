# PACKAGE_NAME

A project in the script DSL made from the `script` template of `yomi new`.

## Files

- `yomi.toml`: the settings of the project (the entry file is `main.script.yomi`).
- `main.script.yomi`: a speaker (`identity`), body lines, a choice and `jump` to labels.

## What to write next

1. Add body lines and choices. The `#…` after a line is its stable ID; `yomi assign-ids` adds them.
2. When the scenes grow, split them into modules with `yomi new --file script <name>` and enter them with
   `jump <name>::start`.
3. Keep the state (items, affinity) in `save var`, and write calculations as `fn` in a module made with
   `yomi new --file module <name>`.

## Commands

- `yomi run`: run it.
- `yomi test`: explore the branches through every choice.
- `yomi check`, `yomi fmt`, `yomi assign-ids`: diagnostics, formatting and stable IDs.
- The language on one page: <https://github.com/lovelygenerator/yomi-lang/blob/main/guide/en/00-one-page.md> (give it
  first to an AI that writes scripts).
