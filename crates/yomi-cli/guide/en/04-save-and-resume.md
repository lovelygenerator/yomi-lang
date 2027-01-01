# 04 Saving and resuming

What makes Yomi special is that a script **can be saved where it stopped and resumed later**. Only a stop point (the state after `vm.run()` returned `Yield::Stop`) can be saved.

## Save and load

```rust
let bytes = vm.save()?;
```

`save` returns one byte string with a checksum. It holds the position, the calls in progress (the call stack), the variables, the random generator, the history of stop points, and each package's state. `persistent var`s are separate data shared by all saves, taken out separately with `save_persistent`. Both start with a 32-byte header holding the kind of data, the format version and the schema version and hash, which `SaveHeader::read` reads without loading (to show the version in a list of saves, for example).

To resume, make a VM with `Vm::load` from the same scripts and registry. It can be another process.

```rust
let (loaded, _report) = Vm::load(&program, &reg, config.clone(), &bytes)?;
vm = loaded;
```

The loaded VM is stopped at the same stop point as when it was saved. The host returns the value that stop point asks for with `resume`, and the run goes on.

## Try it with `yomi run`

Run the approval flow up to waiting for the approval, save it, and resume it in another process (`:save` and `:load` are interactive commands of `yomi run`).

```sh
printf '\nsubmitted {"amount":120000}\n\n:save wait.save\n:quit\n' | yomi run approval.script.yomi
```

```text
申請を待っています。
[event] submitted
課長の承認を待っています（120000 円）。
[event] approved, rejected (time limit 86400.0 s)
saved to wait.save
```

```sh
printf ':load wait.save\napproved\n\n' | yomi run approval.script.yomi
```

```text
申請を待っています。
loaded from wait.save
[event] approved, rejected (time limit 86400.0 s)
承認されました。購買部へ回します。
(end)
```

The second process starts before the request arrives, but `:load` moves it to where it waits for the approval, and `approved` resumes it. The amount and `request` are the ones in the save.

## Resuming after the script is edited

While sleeping saves are around, you will want to fix the script. A save holds the **fingerprint** of the stop points of the label it stopped in (the hashes of the contents of the lines, in order), and on load it matches them against the edited script to find where it stopped. A line with a **stable ID** at its end (`#id`) is found by the ID. If neither the ID nor a line with the same contents is found, the position is lost (an edited line can be guessed by closeness, but `Strict` does not take a guess; give the stopping lines of a published script IDs): under `LoadPolicy::Strict` (the default) loading fails (`position_lost`), and under `Lenient` a guessed position is taken, and without one a label that can start without arguments (the label it stopped in, or a caller of it) starts again from its top. Arguments are never made up to go on. If the label is gone from the script, the save is no longer valid and loading fails (when it was only renamed, `rename label` in the migration file keeps it going; see below).

- The text and the options of the line it stopped at appear as they were when saved. They are made again, from the edited script and the current values, when the text of that line was edited or when the line reads a `persistent var` or `seen`. When only a `fn` or an option's `if` that the line uses was edited, the result appears the next time the script comes to that line (a hot reload shows it at once).
- A `call` can have an ID too (`call shop(30) #buy`). A save made inside the called label also holds which `call` of the caller it returns to, so a script whose `call` arguments get edited needs IDs on its `call`s as well.
- `yomi assign-ids script.script.yomi` writes automatic IDs onto stop points and `call`s without one. With `--check`, it reports the missing lines without writing.
- A text replacement table (translations) can be rewritten for the edited script with `yomi texts update script.script.yomi table.texts`. Translations of edited lines keep their text under new keys, and `yomi texts check` reports translations whose original changed as `stale`. To ask an AI agent for translations, the MCP tools `texts_entries` (the key, original, translation and state of each text) and `texts_update` (returns the rewritten table; writes no file) are there.
- Of the local variables of a label (`let`, `for`), only those read after the stop point have to match. Adding a `let` after it, or removing a variable that is not read later, keeps the position. When you add a variable before the stop point and read it after, the save has no value for it, so the position is lost (`position_lost`, with the name of the variable). Swapping in an edit while running (hot reload) works the same way.
- An added `save var` gets its default value. When a variable's type changes, write a save migration file (`name.migrations.yomi`). The rules are in [host/04-save/](../../spec/host/04-save/README.md) and [language/14-migrate.md](../../spec/language/14-migrate.md).
- A `save var` can also hold a named `fn` (`save var on_rest: fn(int) -> int = heal`), a label (`save var next: label() = town`) and the handles of flows and channels (`save var bgm: Option<Fiber<()>> = None`). A `fn` or a label is saved by its name, so when you rename one, write `rename fn v1::game::heal -> game::recover` or `rename label v1::game::town -> game::village` in the migration file (also when saves are stopped in the renamed label). Without it, or when it is removed, it counts as a change of the type of the variable. A lambda cannot be put there: it has no name to come back by.
- When you add fields with default values or variants to a `struct` or `enum`, or change the order of its declaration, loading fits the values to the current shape by name (`LoadReport::adapted_types`). When you remove a field, write `drop Type.field` in the migration file; when you rename a field or a variant, `rename`; when you change how a type is built, `convert type`. Each is written once per type, however many variables hold it.
- Variables declared by the host are in the frozen schemas and the migrations too. For host types (`#[derive(YomiType)]`), write old names with `#[yomi(alias = "old_name")]`, and default values of added fields with `#[yomi(default)]` (the `Default` value) or `#[yomi(default = "path::to::function")]`.
- When a variable's type changed, `LoadPolicy::Strict` (the default) makes loading fail, and `Lenient` resets it to its initial value and goes on (`yomi run --lenient`).

### Checking compatibility before a release

To check that the saves of the previous release still load, run `yomi release --dry-run --saves <directory of saves>`. It reports the differences from the frozen schema that no migration handles, and checks that the saves load under `Strict`, without writing a frozen schema.

`yomi release` also writes save samples beside the frozen schema, in `schema/v<version>.saves/`: the save of the first arrival at each stop point, found by exploring. From the next version on, `yomi compat` loads the samples into the current scripts under `Strict`, reports saves that lost their position as failures, and explores the branches after each load for runtime errors. `yomi release` checks the samples of earlier versions in the same way.

```
yomi compat                          # check every sample
yomi compat --saves played-saves/    # add real saves
yomi compat --allow-lost-positions   # lost positions only warn; check what follows the restart
```

The samples show whether a migration (`migrate`) you wrote works for the saves of every stop point of the old version.

Saves that hold host types load only with the host's registry, so check them in the host's code (a test, or a step before a release) by passing the saves kept from the previous release to `Vm::load` with `Strict` (`cargo run -p yomi-std --example approval -- <directory of saves>`).

```rust
    let mut loaded = 0;
    for entry in std::fs::read_dir(dir)? {
        let bytes = std::fs::read(entry?.path())?;
        let config = VmConfig::default().load_policy(LoadPolicy::Strict);
        let (_, report) = Vm::load(&program, &reg, config, &bytes)?;
        if !report.migrate_failed_vars.is_empty() {
            return Err(format!("migration failed: {:?}", report.migrate_failed_vars).into());
        }
        loaded += 1;
    }
```

## Stopping while holding function values or iterators

Local variables holding function values can be used across stop points. A save holds no code, but the name of an `fn`, or the place where a lambda is written plus its captured values, and loading looks up the same function in the current script. When a lambda's body is rewritten, it is not found and the position is lost (the error `position_lost` under the default `LoadPolicy::Strict`; under `Lenient` the label starts again; formatting-only differences such as spaces count as the same).

Iterators (`Iter<T>`) keep a position partway through, so they do not go into saves. A save at a stop point holding one keeps the state at the last stop point without iterators (the checkpoint) and the inputs since then (resume values, and variables written with `set_var` while stopped), and loading runs the script again from the checkpoint to get back (a replay). A replay does not report the stops to the host, so side effects such as sounds and screens do not happen twice. Effect commands are called again in a replay, so register one that changes no state and only works outside it (such as writing a log) with `.skip_on_replay()`. When the script is edited and the replay no longer matches, loading goes back to the checkpoint, and `LoadReport::replay` tells why.

## Replacing the script of a running VM

During development, you want a saved script to take effect at the current stop point. `vm.reload(&new_program)` returns a VM with the stop point, variables, call stack and history carried over to the new script. If the position cannot be found, it is an `Err`, and the original VM is unchanged (for a VM held through an `Arc`, `vm.reload_shared(Arc<Program>)`). `yomi run --watch` does this automatically when the file changes, and `:reload` does it by hand.

## Rolling back

`vm.snapshot()` and `vm.restore()` are copies in memory that go back to an earlier stop point. They make no bytes, so they are light and suit a "back" action.

## Next

A sleeping save is resumed by an outside event. On to [05 Waiting for events](05-waiting-for-events.md).
