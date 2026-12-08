# 03 Embedding in Rust

A script is run by a host (a Rust application). The script stops at commands the host registered, and goes on when the host returns a value. The host of this guide is [`crates/yomi-std/examples/approval.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/examples/approval.rs).

```text
cargo run -p yomi-std --example approval
```

## Dependencies

```toml
[dependencies]
yomi-core = "0.4"
yomi-std = "0.4"
```

`yomi-core` is the compiler, the VM and saves. `yomi-std` is the standard packages (`event`, `json`, `text` and others). Before a release, give the path in the repository.

## The registry

A script can use only the commands registered in the `Registry`. The approval flow's host makes one command that shows text, and registers the standard packages all at once. Then it binds plain lines (undecorated lines such as `申請を待っています。`) to that command.

```rust
let mut reg = Registry::new();
reg.stop::<(String,), ()>("ui::say")?;
yomi_std::register_all(&mut reg)?;
reg.bind(Sugar::Plain, "ui::say")?;
```

`reg.stop::<(String,), ()>` registers "a stop command that takes one `String` and returns nothing". The types come from the Rust types. Without the binding, a plain line in a script is a compile error.

## Compiling and running

```rust
// `approval.script.yomi` is a script file (plain lines)
let (program, _warnings) = compile(
    &[Source::script("approval", source)],
    &reg,
    &CompileOptions::default(),
)
.map_err(|d| format!("{d:?}"))?;
let config = VmConfig::default().max_cost_per_run(Some(100_000));
let mut vm = Vm::new(&program, &reg, config.clone())?;
```

`compile` type-checks the sources and makes a `Program`. On success the warnings come back too; errors come back as a list of diagnostics. The core does not read files, so each source is a `Source` with a name, a kind and the text. `approval.script.yomi` is a script (it can have plain lines, quote lines and stable IDs), so it is `Source::script`; the core language (`name.yomi`) is `Source::core`. Script syntax in the core language is the error `script_syntax_in_core`. `Source::from_path` decides the name and the kind from a file path. A `Vm` runs borrowing the `Program` and the `Registry`. `VmConfig` holds settings such as the limits of a run ([07 Running safely](07-running-safely.md)).

To put a `Vm` where borrowed references cannot be kept (a game engine's component, a long-lived task and so on), use `Vm::new_shared(Arc<Program>, Arc<Registry>, config)`. The `Vm` borrows nothing (`Vm<'static>`), and the `Program` and `Registry` are freed when the last `Vm` is dropped. Loading is `Vm::load_shared`.

`vm.run()` goes on to the next stop point or to the end of the script.

```rust
match vm.run()? {
    Yield::End => break,
    Yield::Stop { command, args, .. } => match reg.command(command).name.as_str() {
        "ui::say" => {
            if let Some(Value::Str(text)) = args.first() {
                shown.push(text.to_string());
            }
            vm.resume(Input::Return(Value::Unit))?;
        }
```

`Yield::Stop` is the command it stopped at (`command`) and its evaluated arguments (`args`). The host tells commands apart by name, does the work, and returns the return value with `vm.resume(Input::Return(value))`. The value's type must match the return type of the registered command.

When the host decides how often scripts run (once per frame, for example), it can start a label with arguments with `vm.start_label("main::update", args)` instead of running from the start label. At the end of the label, `Yield::Returned(value)` comes back and the VM is idle again. `vm.call_fn("main::draw", args)` calls a `fn` and returns its value. It can be called while the script is stopped too, and the VM's state (including the random numbers) does not change. When calling every frame, `program.label_entry("main::update")` and `program.fn_entry("main::draw")` resolve the names in advance, and `vm.start_label_entry` and `vm.call_fn_entry` use them. A VM without a start label is made with `VmConfig::start("")` (section 1.4b of [host/01-execution.md](../../spec/host/01-execution.md)).

## Next

At a stop point, the state can be saved as bytes. On to [04 Saving and resuming](04-save-and-resume.md).
