# 03 Embedding in Rust

A script is run by a host (a Rust application). The script stops at commands the host registered, and goes on when the host returns a value. The host of this guide is [`crates/yomi-std/examples/approval.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/examples/approval.rs).

```text
cargo run -p yomi-std --example approval
```

## Dependencies

```toml
[dependencies]
yomi-core = "0.5"
yomi-std = "0.5"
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

`register_all` also registers the packages that have stop commands (`flow::wait`, `event::wait`, `input::text` and others; `yomi_std::STOP_COMMANDS`). A host that does not answer stop commands uses `yomi_std::register_compute` instead.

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

To put a `Vm` where borrowed references cannot be kept (a game engine's component, a long-lived task and so on), use `Vm::new_shared(Arc<Program>, Arc<Registry>, config)`. The `Vm` borrows nothing (`Vm<'static>`), and the `Program` and `Registry` are freed when the last `Vm` is dropped. Loading is `Vm::load_shared`. When VMs on many threads run one `Program` at the same time, give each thread a copy made with `program.unshared()`: the threads then do not wait for each other where strings and `enum` values are made.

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

When the host decides how often scripts run (once per frame, for example), it can start a label with arguments with `vm.start_label("main::update", args)` instead of running from the start label. At the end of the label, `Yield::Returned(value)` comes back and the VM is idle again. `vm.call_fn("main::draw", args)` calls a `fn` and returns its value. It can be called while the script is stopped too, and the VM's state (including the random numbers) does not change. A `fn` that draws with `random` therefore gives the same value at every call; `program.random_draws(&entry, &registry)` lists the places that draw, so a host can check beforehand. When calling every frame, `program.label_entry("main::update")` and `program.fn_entry("main::draw")` resolve the names in advance, and `vm.start_label_entry` and `vm.call_fn_entry` use them. To go to a label from any stop point (a button on the screen, for example), use `vm.jump_label("main::map", args)`. It leaves the current stop point without answering it and the call stack, and starts the label as `start_label` does (variables, package states and the history are kept). The `defer`s of the flows left run at the start of the next `run`, before the label. Take a `vm.snapshot()` before it to come back to the stop point with `restore`. A VM without a start label is made with `VmConfig::start("")` (section 1.4b of [host/01-execution/](../../spec/host/01-execution/README.md)).

## Flows side by side (fibers)

A script can start a label as another flow (a fiber) with `spawn label(args)`, such as a guard walking a round beside a conversation. Fibers are cooperative flows corresponding to coroutines in languages such as Unity or Kotlin, but unlike Lua or Python coroutines they are not suspended and resumed manually with `yield` (in Yomi, `yield` is only for labels that take a block). Flows pass values through channels made with `channel()` (`Sender<T>` and `Receiver<T>`). Waits are written `h.join()` and `rx.recv()`, or `join h` and `while let Some(v) = recv rx { … }`. `select { … }` takes whichever of several waits ends first, and an arm `@flow::wait(5.0) => …` is a time limit. `while let Some(r) = hs.join_next() { … }` takes the results of a list of flows in the order they end. A channel is closed with `close()`; writing `defer tx.close()` closes it when the block is left (also when the flow is cancelled), so it is not forgotten ([chapter 12](12-deadlock.md) shows how to keep flows from waiting for each other for ever). Flows switch automatically only at stop points, `join`, `recv`, `select`, and their ends, and `vm.run()` returns the stop point that has waited longest. The `fiber` of `Yield::Stop` is the number of the flow that stopped (`FiberId::MAIN` for the main flow). `vm.resume` answers the stop point `run` returned; `vm.resume_fiber(fiber, input)` answers the stop point of another flow, and `vm.waiting()` lists every stop point waiting. When a flow other than the main one hits a runtime error, only that flow ends and the others go on. Look at `vm.failed_fibers()` after each `vm.run()` to log the flow and its error (in the script, `h.join()` gives `Err(JoinError::Failed(code))`). With `VmConfig::default().record_fibers(true)`, `vm.fiber_events()` also tells the flows that started (which flow started them, and the label) and how each ended, to show a tree or a log of the flows. An error of the main flow is still the `Err` of `vm.run()`. A command with nothing to act on, such as `image::move` on an empty slot, leaves a warning without stopping the script: log `vm.command_warnings()` after each `vm.run()` (your own commands call `ctx.warn(code, args)` and return `Ok`). `h.cancel()` also cancels the flows that flow started. When a flow ends normally or by an error, the flows it started go on; they can look at how it ended through the handle `Fiber::parent()` gives, and decide for themselves whether to end. Scripts without `spawn` run as before ([language/ 11.4](../../spec/language/11-stops-fibers/04-fibers.md), [host/01-execution/](../../spec/host/01-execution/README.md) 1.4).

## Compiling ahead of time

To ship scripts compiled ahead of time, write the program as bytes with `program.to_bytes(&reg)` (passing the registry it was compiled with), and read them on the running side with `Program::from_bytes(&bytes, &reg)?`. Pass a registry with the same declarations as when compiling (otherwise `registry_mismatch`). A different version of Yomi cannot read them, so write them again after upgrading Yomi. On the command line, `yomi build script -o out` writes them and `yomi run out` runs them. A host that only runs compiled programs uses yomi-core with `default-features = false, features = ["std"]` and leaves the compiler out of its build; on embedded devices without the standard library it leaves out `std` too ([host/18-compiled.md](../../spec/host/18-compiled.md)).

## Next

At a stop point, the state can be saved as bytes. On to [04 Saving and resuming](04-save-and-resume.md).
