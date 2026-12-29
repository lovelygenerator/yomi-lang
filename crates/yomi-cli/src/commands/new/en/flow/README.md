# PACKAGE_NAME

A flow of work that waits for a host's stop command, made from the `flow` template of `yomi new`.

## Files

- `yomi.toml`: the settings of the project (the entry file, the declaration file and the store of `yomi runs`).
- `host.decls.json`: the declarations of the stop command `review::ask` that the host answers and of its answer type
  `review::Verdict`.
- `main.script.yomi`: the flow that asks for a review and branches on the result.
- `main.contract.yomi`: the contract of the flow (`invariant`, `reach`, `can always end`, `input`).

## What to write next

1. Add the commands and types that the flow waits for to `host.decls.json` (a Rust host can write them with
   `Registry::export_decls`).
2. Write the flow that calls the commands and branches on their results in `main.script.yomi`.
3. To make the contract again, remove `main.contract.yomi`, run `yomi verify --init` and add `invariant` and `requires`
   lines.

## Commands

- `yomi verify`: check the contract.
- `yomi test`: explore the branches.
- `yomi runs start`: run it as a task board (`yomi runs list` shows what it waits for).
- The language on one page: <https://github.com/lovelygenerator/yomi-lang/blob/main/guide/en/00-one-page.md> (give it
  first to an AI that writes scripts).
