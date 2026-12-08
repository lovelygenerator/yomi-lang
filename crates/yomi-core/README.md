# yomi-core

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-core/README.ja.md)

> 詠めば、動く。 (*Recite it, and it runs.*)

The core of the yomi language: parsing, type checking, the VM and saves. yomi is a small, statically typed scripting language that you embed in a Rust application. A running script can stop in the middle, have its state saved as bytes, and resume later.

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

- A host that drives scripts itself (once per frame, for example) can start a label with arguments (`Vm::start_label`; its end gives `Yield::Returned`) and call a `fn` for its value (`Vm::call_fn`), also while the script is stopped. Names can be resolved once in advance (`Program::label_entry`/`fn_entry`, then `start_label_entry`/`call_fn_entry`).
- Tools that point back into scripts can map bodies (character by character), stop points, host command calls (with constant argument values) and identity declarations to their positions in the source (`Program::bodies`, `Vm::stop_position`, `Program::command_calls`, `Program::identities`).
- The standard packages (`flow`, `math`, `text`, `json`, `audio`, `image`, `screen`, `input`, `event`) are in `yomi-std`.
- Keeping many sleeping runs in a store and resuming them on events and time limits is `yomi-runs`.
- The `yomi` command (checking, running, formatting, testing all branches, a debugger, REPL, Language Server, MCP server) is in `yomi-cli`.
- The specification of the language and the host integration is in `spec/` of the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese).

While the version is 0.x, the grammar, the API and the save format may change.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
