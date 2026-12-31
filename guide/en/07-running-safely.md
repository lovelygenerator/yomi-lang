# 07 Running safely

When you run scripts written by AI agents or users, what matters is that the host is not harmed even if a script does something unexpected. Yomi supports this in three ways.

## A script can do only what is registered

Scripts cannot touch files or the network directly. What a script can do is limited to the commands the host registered in its `Registry`. The approval flow's host registered only `ui::say`, which shows the text, and the standard packages. To add a command that sends notices, the host registers it with limits on where and how often it sends.

Scripts are checked for types and names when they are compiled. A script that calls a command that is not registered fails before it runs.

## Running has limits

```rust
let config = VmConfig::default().max_cost_per_run(Some(100_000));
```

Set the limits in `VmConfig`. When one is exceeded, the script stops with a runtime error and the host gets `Err`.

| Setting | Meaning | Default |
| --- | --- | --- |
| `max_cost_per_run` | The amount of work (cost) in one `run`: 1 per instruction, plus an amount by size for operations on large `list`s or strings | 50 million |
| `max_call_depth` | The depth of `call` and `fn` calls (including recursion) | 256 |
| `max_fibers` | The number of flows alive at the same time (the main flow included) | 256 |
| `max_value_bytes` | The size of one value | 16 MiB |
| `max_total_bytes` | The total size of the values held in variables | 64 MiB |

A script with an endless loop is also stopped by `max_cost_per_run`. The cost is counted by fixed rules, not by time, so a script that works on large values over and over stops at the same place on every machine. Work inside the commands a host registers can be added with `ctx.charge(amount)` (the core counts the size of the arguments and the result; `.charge_by_size()` counts them at a higher rate, for heavy work in proportion to the size). The state of the random numbers is part of the save, and the core never reads a clock. The same script with the same input always gives the same result, so problems can be reproduced.

### Limits that cannot be changed

These limits have fixed numbers. They keep the host's stack from overflowing, which would end the whole process.

| Limit | Number | Error |
| --- | --- | --- |
| Nesting of values (a `struct` in a `list` in a …) | 64 levels | `value_too_deep` |
| Steps stacked on an iterator (`map`, `filter`, `chain` and the like; the source counts as one) | 64 levels | `value_too_deep` |
| Nesting of functions run inside an instruction (passed to `map`, `fold`, `sort_by` and the like, or methods of your `impl` of `Iterator`, `Display`, `Eq` and `Ord`) | 128 levels | `call_depth_exceeded` |
| Nested taking of elements from iterators (the function of `flat_map` returning another `flat_map`, for example) | 128 levels | `call_depth_exceeded` |

Calling directly with `fn` or `call` does not use the host's stack. Only `max_call_depth` limits its depth.

### Limits of the compiler

Even a short script can stand for something huge: with lines such as `type B = (A, A)`, a type or a constant doubles at every line. These fixed numbers keep the compiler from using up the memory. Going over one is a compile error, before the script runs.

| Limit | Number | Error |
| --- | --- | --- |
| Size of a type written out (`list<(int, str)>` has 4 parts) | 256 parts | `type_too_large` |
| Values in the default value of a `struct` or an `enum` | 4,096 values | `type_too_large` |
| Total size of constants and initial values | 64 MiB | `const_too_large` |
| Total work of `const fn` calls (counted like the default of `max_cost_per_run`) | 50 million | `const_eval_failed` |

If a type is too large, declare a `struct` in place of the tuple. The name of a `struct` counts as one part, whatever it holds. If a default value is too large, make the field a `list` or an `Option` (their defaults are empty and count as one). If a constant is too large, let the host pass the data, or make it in a `fn` when the script runs.

The length of the source has no limit. For scripts from strangers, limit the size in the host before you compile them.

### When a script reaches a limit

`value_too_deep` appears when a loop keeps stacking steps on an iterator, as in `it = it.chain(…)`. Add to a `list` with `extend` or `push`.

For `call_depth_exceeded`, first check that the recursion ends. If deep recursion is right, call the function from a `for`, not from a function passed to `map`. The following stops when it follows more than 128 quests in a row through `needs`.

```text
fn depth(quests: list<Quest>, id: int) -> int {
    1 + quests[id].needs.iter().map(|need| depth(quests, need)).max().unwrap_or(0)  // call_depth_exceeded
}
```

With `for`, only `max_call_depth` counts, and the host can raise it.

```yomi
struct Quest {
    needs: list<int>,
}

fn depth(quests: list<Quest>, id: int) -> int {
    let mut deepest = 0
    for need in quests[id].needs {
        deepest = deepest.max(depth(quests, need))
    }
    deepest + 1
}
```

### The stack the host needs

Run the VM on a thread with a stack of 1 MiB or more, or 16 MiB for deep recursion in a debug build. If the stack is too small there is no error: the whole process ends.

| Build | Rough use at 128 levels | Stack to provide |
| --- | --- | --- |
| Optimized (`--release`) | about 0.7 MB | 1 MiB or more |
| Debug | about 10 MB | 16 MiB |

These were measured on x86-64 Linux. The default is 1 MiB for the main thread on Windows and for wasm, and 2 MiB for threads made in Rust, so an optimized build needs no setting. The exception is a thread of 1 MiB where the host uses about 0.3 MB or more before it calls the VM: make it larger. To get more, make a thread with the size.

```rust,ignore
std::thread::Builder::new()
    .stack_size(16 * 1024 * 1024)
    .spawn(move || run_script(program))?;
```

For microcontrollers with less than 1 MiB of stack, see [13 Running on microcontrollers](13-microcontrollers.md). The full rules are in [host/01-execution/ 1.9](../../spec/host/01-execution/09-limits.md).

## Interrupting from another thread

To stop a long-running script from outside, use an interrupt token. Take the token (`Send + Sync`) from the `Vm`, pass it to a watcher thread, measure the time there, and call `interrupt()`.

```rust,ignore
let handle = vm.interrupt_handle();
// On the watcher thread, when the deadline comes:
handle.interrupt();
```

The script stops with the runtime error `interrupted` at the next check point (between instructions, or after returning from a command). The request stays until the host calls `handle.reset()`. Functions the host registers (slow I/O and the like) can check for a request with `Ctx::interrupted()`. The wall-clock deadline is kept by the host's watcher thread, not by the core.

## Check before running

Check a script written by an AI agent with `yomi check` before running it. Errors and warnings are reported with their positions. To check without the Rust host, write the host's registry out to a declaration file (JSON) and pass it.

```sh
yomi check agent-script.yomi --decls host.decls.json
```

The Rust host writes the declaration file from its registry (`yomi decls` writes the one for the built-in registry; the rules are in [host/02-registry.md](../../spec/host/02-registry.md)). `yomi mcp` offers the same check to AI agents as an MCP server.

## Next

On to [08 Testing and debugging](08-test-and-debug.md).
