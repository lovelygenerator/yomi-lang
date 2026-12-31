# The Yomi guide

> Recite it, and it runs.

An introduction to using Yomi embedded in a Rust application. Following one example, it goes from writing scripts (Yomi programs) to writing the Rust host, saving and resuming, waiting for outside events, running safely, and testing and debugging.

The running example is a **purchase approval flow** (chapters 09, on sketches, and 10, on storing data, use other ones, chapter 11 is for moving from 0.4.0, chapter 12 is on preventing deadlocks, and chapter 13 is on microcontrollers). It receives a request (JSON), decides the approver by the amount, waits for the approval (sleeping, kept in a save), and reports the result.

| Chapter | Contents |
| --- | --- |
| [00 One page](00-one-page.md) | The way to write Yomi in one script (also to give to an AI) |
| [01 Getting started](01-getting-started.md) | Try it in the browser, install the `yomi` command, make a project and edit it while it runs, run the approval flow |
| [02 Script basics](02-script-basics.md) | Labels, variables, types, `match`, `fn`, `call`, parameters that rewrite places (`&mut`), list methods and ways to write `Option`, block arguments, labels that take blocks |
| [03 Embedding in Rust](03-embedding.md) | The registry, compiling, the VM, stop points |
| [04 Saving and resuming](04-save-and-resume.md) | Save, load, stable IDs, editing scripts, updating translation tables |
| [05 Waiting for events](05-waiting-for-events.md) | `event::wait`, time limits, reading what a sleeping save waits for, handling many runs together (`yomi-runs`) |
| [06 Working with JSON](06-json.md) | The `json` package |
| [07 Running safely](07-running-safely.md) | Limits and the stack they need, interruption, checking before running |
| [08 Testing and debugging](08-test-and-debug.md) | `yomi test` (including scripts that use host commands), `yomi verify` (contracts), `yomi model` and `yomi diagram` (charts), `yomi report` (the quality at a glance), `yomi debug` (including stopping at runtime errors), `yomi dap`, `--watch` |
| [09 Drawing sketches](09-sketch.md) | Drawing every frame with `gfx` and `frame`, input, lines and paints, `style`, `place`, paths, tweens (`tween`), drawing with Bevy |
| [10 Storing data](10-store.md) | The `store` package, conditions and orders, writing together (`apply`), trying it with `yomi` (`--store`, `[store]`), answering in Rust (`StoreHost`, SQLite) |
| [11 Moving from 0.4.0 to 0.5.0](11-migrate-0-5.md) | What `yomi fix --migrate` rewrites, what to fix by hand, what changes without an error, moving the host, saves |
| [12 Preventing deadlocks](12-deadlock.md) | Writing flows that do not wait for each other for ever, cancelling from the host, going back after a `deadlock`, finding it with `yomi test` |
| [13 Running on microcontrollers](13-microcontrollers.md) | The stack and heap it needs, limits to lower, scripts that do not use the stack, keeping runs short, saves in flash |

The Japanese version of this guide is in [`guide/`](../README.md).

## The example files

- Script: [`examples/approval/approval.script.yomi`](https://github.com/lovelygenerator/yomi-lang/blob/main/examples/approval/approval.script.yomi)
- Host (Rust): [`crates/yomi-std/examples/approval.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/examples/approval.rs) (`cargo run -p yomi-std --example approval`)
- A host that handles many runs together (chapter 05): [`crates/yomi-runs/examples/approval_runs.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-runs/examples/approval_runs.rs) (`cargo run -p yomi-runs --example approval_runs`)
- Sketch (chapter 09): [`crates/yomi-bevy/assets/bouncing.yomi`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-bevy/assets/bouncing.yomi), [`crates/yomi-bevy/examples/bouncing.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-bevy/examples/bouncing.rs)
- Store (chapter 10): [`crates/yomi-store/examples/shop.script.yomi`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-store/examples/shop.script.yomi), [`crates/yomi-store/examples/shop.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-store/examples/shop.rs) (`cargo run -p yomi-store --example shop`)

The scripts in the text pass `yomi check`, and the Rust code is taken from these hosts; tests make sure they have not drifted from the implementation. The scripts keep their Japanese text (the lines they say), as the example files do; the comments are translated.

## Before you start

The guide assumes you can write Rust. Yomi is at 0.x: its grammar and API may change. Saves written by 0.5.0 and later can be loaded by later versions. The full rules are in the specification ([`spec/`](../../spec/language/01-lexical.md), in Japanese). This guide is for getting the overall picture before reading the specification.
