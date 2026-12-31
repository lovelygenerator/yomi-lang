# Yomi

[![CI](https://github.com/lovelygenerator/yomi-lang/actions/workflows/ci.yml/badge.svg)](https://github.com/lovelygenerator/yomi-lang/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/yomi-core.svg)](https://crates.io/crates/yomi-core)
[![docs.rs](https://img.shields.io/docsrs/yomi-core)](https://docs.rs/yomi-core)
[![MSRV](https://img.shields.io/badge/rust-1.95%2B-orange.svg)](#embed-it-in-rust)
[![License](https://img.shields.io/crates/l/yomi-core.svg)](#license)

English | [日本語](README.ja.md)

> 詠めば、動く。 (*Recite it, and it runs.*)

**Yomi is a small, statically typed scripting language for Rust apps and games. Change a script while it runs, stop it anywhere it waits, save it as bytes, and resume it later.**

**[Try it in your browser](https://lovelygenerator.github.io/yomi-lang/)** · [Getting started](guide/en/01-getting-started.md) · [The language on one page](guide/en/00-one-page.md) · [Guide](guide/en/README.md)

![The Yomi Playground: the color, the size and the speed of a running game are edited, and the game goes on with the new values](.github/assets/playground.gif)

*A game running in the Playground. Each edit is swapped in half a second later, and the game goes on from where it was.*

## Why Yomi

- **Try again at once.** Scripts compile when they are loaded, in about a millisecond. Edit one while it runs, and it goes on from the same place with its variables kept.
- **Stop, save and resume.** Where a script waits for its host, `vm.save()` turns the call stack, the variables and the random state into one byte string. `Vm::load()` resumes it, even in another process or after the script was edited.
- **The same input gives the same run.** Replays, rewinding and exact bug reports need no extra work, and `yomi test` can walk through every choice of a script.
- **Safe to hand to others.** A script can only do what the host registered, within limits on steps, the size of values and call depth. That suits mods, user settings and scripts written by AI agents.

Yomi is at 0.x: the grammar and the API may still change between versions. Saves written by 0.5.0 and later can be loaded by later versions.

## Try it

In the browser: open the [Playground](https://lovelygenerator.github.io/yomi-lang/), pick a game from the list of examples, press Run, and change a number in the code while it runs.

In a terminal (Rust 1.95 or later):

```bash
cargo install yomi-cli
yomi new my-story --template script
cd my-story
yomi run     # Enter goes on, a number picks a choice
yomi test    # walks through every choice
```

[Getting started](guide/en/01-getting-started.md) goes on from here, step by step.

## Embed it in Rust

```toml
[dependencies]
yomi-core = "0.5"
yomi-std = "0.5"   # when you use the standard packages
yomi-present = "0.5"   # to present scenes (audio, image, screen)
yomi-store = "0.5"   # to keep store rows in SQLite
yomi-sketch = "0.5"   # when you draw every frame (gfx, frame, play)
yomi-ui = "0.5"   # to build screens from parts (ui)
yomi-runs = "0.5"   # when many runs sleep until events or time limits
yomi-otel = "0.5"   # to pass `log` records and run steps to OpenTelemetry
yomi-bevy = "0.5"   # in a Bevy 0.20 game (Rust 1.97.1 or later)
```

The script (`main.yomi`) stops at `@ask`, a command that the host registers:

```
save var total: int = 0

label start {
  let n = @ask("How many?")
  total += n
  end
}
```

The host runs it, saves it while it waits, and resumes it with the answer:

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

The guide goes on with [embedding](guide/en/03-embedding.md) and [saving](guide/en/04-save-and-resume.md). For a Bevy game, start from the plugin [`yomi-bevy`](crates/yomi-bevy/README.md).

## Write dialogue as it reads

Files named `name.script.yomi` use the script DSL, for conversations and quests:

```
identity shopkeeper = "The shopkeeper"
save var favor: int = 0

label start {
    The shopkeeper leans out from the back of the shop.
    shopkeeper "Welcome! What are you looking for today?" #a3f9k2
    choice {
        "Ask about the request" #quest => { favor += 1; jump quest }
        "Come back later" #leave       => jump village
    }
}
```

- Plain lines (narration), quote lines (`name "text"`, or `name「text」` in Japanese) and choices each stop the script and hand the text to the host.
- The `#id` at the end of a line is an optional stable ID, which pins the line for saves and translations when its text changes a lot. `yomi assign-ids` adds them for you.
- The core language (`name.yomi`) is not tied to any genre, and the script DSL is one language layered on it. You can also build small languages of your own with blocks, such as `gfx::place(160, 100) { rect(-4, 0, 8, 120); circle(0, 0, 6) }`.

## Use cases

- Game logic, conversations, quests and tutorials
- Scripts written by users: mods, rule settings, automation
- Scripts written by AI agents: check them first, then run them with limits
- Long-running procedures that wait for people along the way, such as approvals

## Features

- **Static types, no long build**: local type inference with static types. Type errors and undefined names are found before the script runs, and the same diagnostics appear in the editor. Scripts are compiled when loaded, in about a millisecond, so there is no separate build step. The syntax follows a subset of Rust.
- **Sandboxed**: a script can only do what the host registers as commands. Steps per run, value size, the total size of variables and call depth are all limited. What this protects, and what is left to the host, is in the [security policy](SECURITY.md); the limits, their reasons and what to do on reaching one are in [chapter 07 of the guide](guide/en/07-running-safely.md).
- **Easy to use from Rust**: register Rust functions and closures as commands as they are. Argument and return types come from the signature. Your own `struct` and `enum` can be passed with `#[derive(YomiType)]`, and failures are returned as `Result`.
- **Safe Rust only**: every crate forbids `unsafe` code. There is no GC (values are reference counted). The core and the standard packages need no C toolchain; only `yomi-store` (with its feature `sqlite`) and the `yomi` command, which uses it, build SQLite from C.
- **Thread-friendly**: `Program`, `Registry` and `Vm` are `Send + Sync`. Share the compiled script and the registry between threads, and run a VM on a worker thread or inside a game engine.
- **Internationalization**: identifiers may use Japanese and other scripts (UAX #31), strings can be counted and cut by the characters seen on screen (grapheme clusters: `s.graphemes()` and `std::text`), and the text shown to players can be swapped per language (keyed by stable IDs, or by keys derived from the lines).
- **Small targets**: the core and the standard packages also build with `no_std` + `alloc` (32-bit targets with atomic compare-and-swap, such as Cortex-M4). The memory it needs and the settings are in [chapter 13 of the guide](guide/en/13-microcontrollers.md).

## Tools

- **VS Code**: the extension in [editors/vscode](editors/vscode) has highlighting, diagnostics, completion, rename, formatting and a debugger. Other editors can use `yomi lsp` (Language Server) and `yomi dap` (Debug Adapter Protocol).
- **AI agents**: `yomi mcp` is an MCP server that checks, fixes, runs and tests scripts in a sandbox, plays them one stop at a time, and gives the specification and the guide to read. Put `{ "command": "yomi", "args": ["mcp"] }` in the client's configuration.
- **Command line**: `yomi check`, `fmt`, `test`, `verify` (contracts), `diagram` (charts), `report` (the quality of a project at a glance), `debug` and more. See the README of [`yomi-cli`](crates/yomi-cli/README.md).

<details>
<summary><b>The project file <code>yomi.toml</code> and libraries</b></summary>

`yomi new` writes a `yomi.toml`, which gives the `yomi` command (and the Language Server) the defaults that would otherwise be arguments. It is searched for from the script's directory upward, and the command line takes priority. Only the tools read it; the runtime does not.

```toml
[project]
name = "quest"        # required: the package name (lowercase letters, digits and `_`)
version = "0.1.0"     # required: semver

[modules]
root = "src"          # the directory to search for modules
entry = "main.yomi"   # the entry script, so `yomi check` and `yomi run` need no file

[host]
decls = "target/yomi/decls.json"   # the declaration file the host wrote

[lints]
unused_variable = "allow"   # or "warn" (the default) or "deny"

[dependencies]   # libraries written in yomi; their modules are `use ui_kit::button`
ui_kit = { path = "../ui_kit" }
easing = { git = "https://github.com/someone/easing", tag = "v1.2.0" }
```

A library has `[lib]` in its `yomi.toml`. The resolved commits are written to `yomi.lock` (commit it); `yomi update` takes the commits the tags point to now, `yomi fetch` only takes them, and `yomi vendor <dir>` writes the dependencies' modules for hosts that read script files. Git dependencies are taken with the `git` command, and the package is found by its name anywhere in the repository. A workspace (`[workspace]` with `members`) shares one `yomi.lock` among its packages; choose a member with `-p <name>`, or run `check`, `test`, `fmt`, `assign-ids`, `texts` or `allowed` on all of them with `--workspace`. A library that also has commands written in Rust is a host package instead: its crate registers the commands and its script modules (`reg.source`, `reg.module`) and is shipped with Cargo.

</details>

## What is in this repository

| Place | What it is |
| --- | --- |
| [`yomi-core`](crates/yomi-core/README.md) | The language: parsing, type checking, the VM, saves and compiled programs |
| [`yomi-std`](crates/yomi-std/README.md) | The standard packages (`flow`, `math`, `json`, `event`, `rand`, `tween`, `color` and more) |
| [`yomi-present`](crates/yomi-present/README.md) | Presenting scenes: `audio`, `image`, `screen` |
| [`yomi-sketch`](crates/yomi-sketch/README.md) | Drawing every frame, as in Processing: `gfx`, `frame`, and `play` for tests that play a game |
| [`yomi-ui`](crates/yomi-ui/README.md) | HUDs and screens built as a tree of parts |
| [`yomi-store`](crates/yomi-store/README.md) | Rows of tables as structs, kept in memory, in SQLite or where the host chooses |
| [`yomi-runs`](crates/yomi-runs/README.md) | Many sleeping runs, resumed by answers, events and time limits |
| [`yomi-otel`](crates/yomi-otel/README.md) | Logs, traces and metrics to OpenTelemetry |
| [`yomi-contract`](crates/yomi-contract/README.md) | Contracts for scripts, checked by `yomi verify` (unstable) |
| [`yomi-resolver`](crates/yomi-resolver/README.md) | Reading `yomi.toml`, dependencies and modules, for tools (unstable) |
| [`yomi-diagram`](crates/yomi-diagram/README.md) | Charts of scripts as SVG and text (`yomi-text-metrics` measures the text) |
| [`yomi-bevy`](crates/yomi-bevy/README.md) | The Bevy 0.20 plugin (a separate workspace; Rust 1.97.1 or later) |
| [`yomi-cli`](crates/yomi-cli/README.md) | The `yomi` command |
| [`yomi-wasm`](crates/yomi-wasm/README.md) | The JavaScript API for browsers and Node.js (build it from the repository) |
| [`playground`](playground/README.md) | The page to write and run Yomi in a browser |
| [`guide`](guide/en/README.md) | The guide, in English and [Japanese](guide/README.md). [Moving from 0.4.0 to 0.5.0](guide/en/11-migrate-0-5.md) |
| [`spec`](spec/en/README.md) | The specification, in Japanese with English summaries |
| [`examples`](examples/README.md) | Sample scripts |

To build from the repository: `cargo build --release`, then `./target/release/yomi --help`. `cargo test` runs the tests.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
