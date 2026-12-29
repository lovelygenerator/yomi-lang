# PACKAGE_NAME

A sketch game made from the `game` template of `yomi new`.

## Files

- `yomi.toml`: the settings of the project (the entry file is `main.yomi`).
- `main.yomi`: the state `Game`, `update` that moves it on, `draw` that draws it, `label start` that runs the loop, and a
  test of `update`.

## What to write next

1. Add the state of the game (the score, where the enemies are) to `Game`.
2. In `update`, return the next state from the input and the time `dt`. As a `fn` without stop points, `#[test]` can check
   it.
3. In `draw`, return the list of shapes for the state.
4. When the calculations grow, split them into a module with `yomi new --file module <name>` and add tests with
   `yomi new --file test <name>`.

## Commands

- `yomi run`: run it.
- `yomi test`: run the tests and explore the branches.
- `yomi check`, `yomi fmt`: diagnostics and formatting.
- The language on one page: <https://github.com/lovelygenerator/yomi-lang/blob/main/guide/en/00-one-page.md> (give it
  first to an AI that writes scripts).
