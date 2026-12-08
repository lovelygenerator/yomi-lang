# yomi

[![CI](https://github.com/lovelygenerator/yomi-lang/actions/workflows/ci.yml/badge.svg)](https://github.com/lovelygenerator/yomi-lang/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/yomi-core.svg)](https://crates.io/crates/yomi-core)
[![docs.rs](https://img.shields.io/docsrs/yomi-core)](https://docs.rs/yomi-core)
[![MSRV](https://img.shields.io/badge/rust-1.91%2B-orange.svg)](#usage)
[![License](https://img.shields.io/crates/l/yomi-core.svg)](#license)

English | [日本語](README.ja.md)

> 詠めば、動く。 (*Recite it, and it runs.*)

yomi (詠み, "reciting") is a small, statically typed scripting language that you embed in a Rust application. A running script can stop in the middle, have its whole state saved as bytes, and resume later, even from a save made before the script was edited.

## Features

- **Stop, save, resume**: a script stops at stop commands that the host registers, and continues when the host returns a value. At a stop point, the call stack, variables and random state are saved together as one byte string, and an in-memory copy (rollback) can be taken as well. When a script is edited, fingerprints of the stop points kept in the save realign the saved position, and an optional stable ID at the end of a line pins it.
- **Static types**: local type inference with static types. Type errors and undefined names are found before the script runs, and the same diagnostics appear in the editor.
- **Deterministic**: the random state is part of the save, and the core never reads the clock. The same script and the same input always give the same result (replays, reproducible tests).
- **Sandboxed**: a script can only do what the host registers as commands. Steps per run, value size, total memory and call depth are all limited.
- **Easy to use from Rust**: register Rust functions and closures as commands as they are. Argument and return types come from the signature. Your own `struct` and `enum` can be passed with `#[derive(YomiType)]`, and failures are returned as `Result`.
- **Blocks for building values**: `f(args) { … }` passes a block as the last argument. A block for a `list` collects the values of its lines (also inside `for` and `if`), and the names of the module of the element type need no prefix there, so drawings and timelines read like small languages of their own (`gfx::place(160, 100) { rect(-4, 0, 8, 120); circle(0, 0, 6) }`). A label declared with `yields` takes a block of the caller's lines and runs it with `yield`, so a scene can wrap the caller's dialogue (and stop and save inside it).
- **Safe Rust only**: every crate has `#![forbid(unsafe_code)]`. There is no GC (values are reference counted) and no C toolchain is needed.
- **Thread-friendly**: `Program`, `Registry` and `Vm` are `Send + Sync`. Share the compiled script and the registry between threads, and run a VM on a worker thread or inside a game engine.
- **Internationalization**: identifiers may use Japanese and other scripts (UAX #31), strings are counted in grapheme clusters, and the text shown to players can be swapped per language (keyed by stable IDs, or by keys derived from the lines).

## Use cases

- Dialogue and scripts: visual novels, game conversations, quests and tutorials
- Scripts written by users: mods, rule settings, automation
- Scripts written by AI agents: check them first, then run them with limits
- Long-running procedures that wait for human input along the way

## Example

Script (`main.yomi`):

```
save var total: int = 0

label start {
  let n = @ask("How many?")
  total += n
  end
}
```

Host (Rust):

```rust
use yomi_core::{CompileOptions, Input, Registry, Source, Value, Vm, VmConfig, Yield, compile};

let mut reg = Registry::new();
reg.stop::<(String,), i64>("ask")?; // a command that stops the script and asks the host for an integer
let (program, _) = compile(&[Source::core("main", SOURCE)], &reg, &CompileOptions::default())
    .map_err(|d| format!("{d:?}"))?;

let mut vm = Vm::new(&program, &reg, VmConfig::default())?;
let Yield::Stop { args, .. } = vm.run()? else { unreachable!() }; // stops at `@ask`
let bytes = vm.save()?; // save the stop point

// Later (even in another process), resume
let (mut vm, _) = Vm::load(&program, &reg, VmConfig::default(), &bytes)?;
vm.resume(Input::Return(Value::Int(42)))?;
assert_eq!(vm.run()?, Yield::End);
```

## Sugar for dialogue

yomi has syntax sugar for writing conversations: the script DSL, written in `name.script.yomi` files (`name.yomi` is the core language). The host binds it to stop commands.

```
identity shopkeeper = "The shopkeeper"
save var favor: int = 0

label start {
    The shopkeeper leans out from the back of the shop.
    shopkeeper「Welcome! What are you looking for today?」 #a3f9k2
    choice {
        「Ask about the request」 #quest => { favor += 1; jump quest }
        「Come back later」       #leave => jump village
    }
}
```

- Plain lines (narration), quote lines (`name「text」`) and choices (`choice { … }`) each become a call to a stop command of the host.
- The `#id` at the end of a line is an optional stable ID. Saved positions and translated text are found without it, and a `#id` pins a line when the text changes a lot (`yomi assign-ids` can add the IDs for you).
- In a core language file (`name.yomi`), the script syntax gives a warning (it still compiles, and it becomes an error in a future version). The host passes the file kind with `CompileOptions::source_kind`, or gets it from the path with `module_from_path`.

## Status

Under development. While the version is 0.x, the grammar, the API and the save format may change.

- `crates/yomi-core`: the core of the language (parsing, type checking, VM, save)
- `crates/yomi-std`: the standard packages (`flow` `math` `text` `json` `audio` `image` `screen` `input` `event` `tween` `spatial` `rand` `grid` `log` `metrics` `regex` `geom`)
- `crates/yomi-sketch`: packages for drawing every frame, as in Processing (`gfx` for shapes and colors, `frame` for the stop point of each frame). The host draws the shapes.
- `crates/yomi-runs`: keeps many sleeping runs (business flows, bots) in a store and resumes them when events arrive or time limits pass, with a handler for the host's commands, quarantine of saves that cannot be loaded, and stores in memory or in a directory
- `crates/yomi-otel`: passes the records of the `log` package to OpenTelemetry through the Logs Bridge API (severity, attributes with their types, code attributes, a warning for dropped records, and the name of a `yomi-runs` run with the feature `runs`), and, with the feature `trace`, makes spans for the steps of a run and for the spans scripts write with `call log::span(…) { … }` (a run saved and resumed later is one trace, and a span may stay open across saves), and, with the feature `metrics`, records the lengths of steps and waits, the counts of runs and the values scripts record with the `metrics` package
- `crates/yomi-cli`: the `yomi` command (`check`, `run`, `repl`, `test`, `fmt`, `texts`, `release`, `assign-ids` and more). It also has a debugger (`yomi debug`, and `yomi dap` for editors), a Language Server for editors (`yomi lsp`) and an MCP server for AI agents (`yomi mcp`).
- `crates/yomi-derive`: the derive macro for command argument and return types
- `crates/yomi-bevy`: a Bevy 0.20 plugin (running scripts, messaging, `.yomi` assets, hot reload and programs added at run time). It also gives back the persistent data after the app starts again and sets the limits of a run. Because Bevy is a heavy dependency, it lives in a separate workspace (published to crates.io with the other crates). Run `cd crates/yomi-bevy && cargo test`. The windowed examples are `cargo run --example dialogue_ui --features window` (a small dialogue) and `cargo run --example mini_game_ui --features window` (play `examples/mini-game`, with a panel of the script's state and quests and three save slots). Its module `sketch` draws `yomi-sketch` sketches (shapes become meshes rebuilt every frame, with text and images as their own entities, and nested groups carry their transforms; the mouse and keys reach the script as the input of each frame); the example `cargo run --example bouncing --features window` shows bouncing balls, a windmill turned by nested groups, a Bézier wave, an arc timer, a star path filled by the even-odd rule and a pie drawn with an arc in a path (edit `assets/bouncing.yomi` while it runs).
- `editors/vscode`: a VS Code extension (syntax highlighting, a connection to `yomi lsp`, and `yomi dap` as a debugger)
- `guide/`: a guide (an introduction for developers who embed yomi in Rust; it follows a purchase-approval flow through scripts, host, save and resume, event waits and tests). Written in Japanese, with an English translation in `guide/en/`.
- `spec/`: the specification (language, host integration, packages). Written in Japanese.
- `examples/`: sample scripts

## Usage

Rust 1.91 or later (edition 2024) is required. `crates/yomi-bevy` needs Rust 1.97.1 or later, as Bevy 0.20 does.

```toml
[dependencies]
yomi-core = "0.4"
yomi-std = "0.4"   # when you use the standard packages
yomi-sketch = "0.4"   # when you draw every frame (gfx, frame)
yomi-runs = "0.4"   # when many runs sleep until events or time limits
yomi-otel = "0.4"   # to pass `log` records and run steps to OpenTelemetry
yomi-bevy = "0.4"   # in a Bevy 0.20 game (Rust 1.97.1 or later)
```

```bash
cargo install yomi-cli   # the `yomi` command
```

## Build

```bash
cargo build --release
cargo test
./target/release/yomi --help
```

## From editors and AI agents

- `yomi lsp`: diagnostics, completion, go to definition, references, hover, rename, highlighting of the same name, document and workspace symbols, formatting, code actions (replacing a misspelled name with a suggestion, rewriting old forms, adding stable IDs), signature help and inlay hints over LSP. For VS Code, use the extension in [editors/vscode](editors/vscode).
- `yomi mcp`: checking scripts, listing reserved words, diagnostic codes and the values the host allows (such as metric names), reading the specification and the guide, running and testing scripts in a sandbox, playing a script a stop at a time (answering, inspecting, evaluating and changing variables, and going back to an earlier state to try another branch), and checking, making and updating text tables, over MCP.
- `yomi dap`: a debugger over the Debug Adapter Protocol (breakpoints with conditions, hit counts and log messages, stepping back, changing variables and evaluating expressions). The VS Code extension uses it.
- `yomi lsp` and `yomi mcp` can be left out with build features (`lsp` and `mcp`, enabled by default).

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
