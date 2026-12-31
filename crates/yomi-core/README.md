# yomi-core

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-core/README.ja.md)

> 詠めば、動く。 (*Recite it, and it runs.*)

The core of the Yomi language: parsing, type checking, the VM and saves. Yomi is a small, statically typed scripting language that you embed in a Rust application. A running script can stop in the middle, have its state saved as bytes, and resume later.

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

- A host that drives scripts itself (once per frame, for example) can start a label with arguments (`Vm::start_label`; its end gives `Yield::Returned`) and call a `fn` for its value (`Vm::call_fn`), also while the script is stopped. `Vm::jump_label` leaves the current stop point and starts a label (a button that goes to a label from any stop point). Names can be resolved once in advance (`Program::label_entry`/`fn_entry`, then `start_label_entry`/`jump_label_entry`/`call_fn_entry`).
- Tools that point back into scripts can map bodies (character by character), stop points, host command calls (with constant argument values), calls and declarations of labels and `fn`s (with which parameter an argument passes on), label transitions (`jump`, `call`, `spawn`), identity declarations and string literals (character by character) to their positions in the source (`Program::bodies`, `Vm::stop_position`, `Program::command_calls`, `Program::unit_calls`, `Program::units`, `Program::label_transitions`, `Program::identities`, `Program::string_literals`).
- A compiled program can be written as bytes (`Program::to_bytes`) and read back (`Program::from_bytes`), so scripts can be compiled ahead of time. The compiler is behind the feature `compiler` (on by default); a host that only runs compiled programs uses `default-features = false, features = ["std"]` and leaves the compiler out of its build.
- Without the standard library: turn off the default feature `std` to build with `no_std` + `alloc` (targets with atomic compare-and-swap, such as `thumbv7em-none-eabihf`). Scripts, saves and compiled programs behave the same. The default limits are for a PC, so lower them to fit the memory of the device ([running on microcontrollers](https://github.com/lovelygenerator/yomi-lang/blob/main/guide/en/13-microcontrollers.md)).
- With the feature `messages`, `yomi_core::messages::Messages` turns diagnostics, runtime errors and load errors into English or Japanese text (the built-in packages add the texts of their command errors with their feature `messages`).
- With the feature `fmt`, `yomi_core::tools::format::format_source` formats a script into its one standard form (the feature `editor` enables it).
- With the feature `editor`, `yomi_core::tools::editor::Workspace` answers editors' queries (completion, hover, signature help, inlay hints, definitions, references, renaming, outlines, code actions) on scripts in memory, with 1-based lines and character columns.
- With the feature `json`, a registry can be written to and read from a declaration file (`Registry::export_decls`, `from_decls`, `add_decls`), and values pass as JSON (`Value::to_json`, `Program::value_from_json`), for tools and for hosts that are not written in Rust.
- With the feature `reference`, `yomi_core::reference::Reference` reads reference texts (descriptions in English and Japanese, and examples, of commands, types, variables, constants and operators) from TOML files keyed by the registered name, and `Registry::set_reference` makes the registry's descriptions follow the chosen language. Every `Reference` also describes the built-in methods (`str`, `list`, `map`, `Option` and others), which completion and hover show. The built-in packages give their texts with their feature `reference` (`reference_texts()`).
- With the feature `repl`, `yomi_core::tools::repl::Repl` evaluates expressions and runs lines on the spot, and `Vm::evaluate` evaluates an expression in a frame of a stopped VM.
- With the feature `dev` (it enables `repl`), the tools for development are available: exploring every branch of a script (`tools::explore`), the debugger (`Vm::run_debug`, `tools::debug::Debugger`, `Vm::call_stack`), adding stable IDs (`tools::ids`) and the files for save migrations (`tools::schema`). A host that only runs scripts needs none of these features.
- The names at the root of the crate and the modules `messages`, `reference` and `text` are the stable API, covered by semver. The tools under `yomi_core::tools` (features `fmt`, `editor`, `repl`, `dev` and `unstable-dialect`) are unstable and can change in any version.
- The standard packages (`flow`, `math`, `text`, `json`, `input`, `event` and more) are in `yomi-std`, and the packages for presenting scenes (`audio`, `image`, `screen`) are in `yomi-present`.
- Keeping many sleeping runs in a store and resuming them on events and time limits is `yomi-runs`.
- The `yomi` command (checking, running, formatting, testing all branches, a debugger, REPL, Language Server, MCP server) is in `yomi-cli`.
- The specification of the language and the host integration is in `spec/` of the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese).

While the version is 0.x, the grammar and the API may change. Saves written by 0.5.0 and later can be loaded by later versions.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
