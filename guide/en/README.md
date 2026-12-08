# The yomi guide

> Recite it, and it runs.

An introduction to using yomi embedded in a Rust application. Following one example, it goes from writing scripts (yomi programs) to writing the Rust host, saving and resuming, waiting for outside events, running safely, and testing and debugging.

The running example is a **purchase approval flow** (chapter 09, on sketches, uses another one). It receives a request (JSON), decides the approver by the amount, waits for the approval (sleeping, kept in a save), and reports the result.

| Chapter | Contents |
| --- | --- |
| [01 Getting started](01-getting-started.md) | Build the `yomi` command and run the approval flow |
| [02 Script basics](02-script-basics.md) | Labels, variables, types, `match`, `fn`, `call`, parameters that rewrite places (`&mut`), list methods and ways to write `Option`, block arguments, labels that take blocks |
| [03 Embedding in Rust](03-embedding.md) | The registry, compiling, the VM, stop points |
| [04 Saving and resuming](04-save-and-resume.md) | Save, load, stable IDs, editing scripts, updating translation tables |
| [05 Waiting for events](05-waiting-for-events.md) | `event::wait`, time limits, reading what a sleeping save waits for, handling many runs together (`yomi-runs`) |
| [06 Working with JSON](06-json.md) | The `json` package |
| [07 Running safely](07-running-safely.md) | Limits, interruption, checking before running |
| [08 Testing and debugging](08-test-and-debug.md) | `yomi test` (including scripts that use host commands), `yomi debug` (including stopping at runtime errors), `yomi dap`, `--watch` |
| [09 Drawing sketches](09-sketch.md) | Drawing every frame with `gfx` and `frame`, input, lines and paints, `style`, `place`, paths, tweens (`tween`), drawing with Bevy |

The Japanese version of this guide is in [`guide/`](../README.md).

## The example files

- Script: [`examples/approval/approval.script.yomi`](https://github.com/lovelygenerator/yomi-lang/blob/main/examples/approval/approval.script.yomi)
- Host (Rust): [`crates/yomi-std/examples/approval.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/examples/approval.rs) (`cargo run -p yomi-std --example approval`)
- A host that handles many runs together (chapter 05): [`crates/yomi-runs/examples/approval_runs.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-runs/examples/approval_runs.rs) (`cargo run -p yomi-runs --example approval_runs`)
- Sketch (chapter 09): [`crates/yomi-bevy/assets/bouncing.yomi`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-bevy/assets/bouncing.yomi), [`crates/yomi-bevy/examples/bouncing.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-bevy/examples/bouncing.rs)

The scripts in the text pass `yomi check`, and the Rust code is taken from these hosts; tests make sure they have not drifted from the implementation. The scripts keep their Japanese text (the lines they say), as the example files do; the comments are translated.

## Before you start

The guide assumes you can write Rust. yomi is at 0.x: its grammar, API and save format may change. The full rules are in the specification ([`spec/`](../../spec/language/01-lexical.md), in Japanese). This guide is for getting the overall picture before reading the specification.
