# 04 Saving and resuming

What makes yomi special is that a script **can be saved where it stopped and resumed later**. Only a stop point (the state after `vm.run()` returned `Yield::Stop`) can be saved.

## Save and load

```rust
let bytes = vm.save()?;
```

`save` returns one byte string with a checksum. It holds the position, the calls in progress (the call stack), the variables, the random generator, the history of stop points, and each package's state. `persistent var`s are separate data shared by all saves, taken out separately with `save_persistent`.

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

While sleeping saves are around, you will want to fix the script. A save holds the **fingerprint** of the stop points of the label it stopped in (the hashes of the contents of the lines, in order), and on load it matches them against the edited script to find where it stopped. A line with a **stable ID** at its end (`#id`) is found by the ID. If nothing is found, it resumes from the start of the label. If the label is gone from the script, the save is no longer valid and loading fails.

- `yomi assign-ids script.script.yomi` writes automatic IDs onto stop points without one. With `--check`, it reports the missing lines without writing.
- A text replacement table (translations) can be rewritten for the edited script with `yomi texts update script.script.yomi table.texts`. Translations of edited lines keep their text under new keys, and `yomi texts check` reports translations whose original changed as `stale`. To ask an AI agent for translations, the MCP tools `texts_entries` (the key, original, translation and state of each text) and `texts_update` (returns the rewritten table; writes no file) are there.
- An added variable gets its default value. When a variable's type changes, write a save migration file (`name.migrations.yomi`). The rules are in [host/04-save/](../../spec/host/04-save/README.md) and [language/07-migrate.md](../../spec/language/07-migrate.md).
- When a variable's type changed, `LoadPolicy::Strict` (the default) makes loading fail, and `Lenient` resets it to its initial value and goes on (`yomi run --lenient`).

## Replacing the script of a running VM

During development, you want a saved script to take effect at the current stop point. `vm.reload(&new_program)` returns a VM with the stop point, variables, call stack and history carried over to the new script. If the position cannot be found, it is an `Err`, and the original VM is unchanged (for a VM held through an `Arc`, `vm.reload_shared(Arc<Program>)`). `yomi run --watch` does this automatically when the file changes, and `:reload` does it by hand.

## Rolling back

`vm.snapshot()` and `vm.restore()` are copies in memory that go back to an earlier stop point. They make no bytes, so they are light and suit a "back" action.

## Next

A sleeping save is resumed by an outside event. On to [05 Waiting for events](05-waiting-for-events.md).
