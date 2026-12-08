# 07 Running safely

When you run scripts written by AI agents or users, what matters is that the host is not harmed even if a script does something unexpected. yomi supports this in three ways.

## 1. A script can do only what is registered

Scripts cannot touch files or the network directly. What a script can do is limited to the commands the host registered in its `Registry`. The approval flow's host registered only `ui::say`, which shows the text, and the standard packages. To add a command that sends notices, the host registers it with limits on where and how often it sends.

Scripts are checked for types and names when they are compiled. A script that calls a command that is not registered fails before it runs.

## 2. Running has limits

```rust
let config = VmConfig::default().max_cost_per_run(Some(100_000));
```

Set the limits in `VmConfig`. When one is exceeded, the script stops with a runtime error and the host gets `Err`.

| Setting | Meaning | Default |
| --- | --- | --- |
| `max_cost_per_run` | The amount of work (cost) in one `run`: 1 per instruction, plus an amount by size for operations on large `list`s or strings | 50 million |
| `max_call_depth` | The depth of `call` and `fn` calls (including recursion) | 256 |
| `max_value_bytes` | The size of one value | 16 MiB |
| `max_total_bytes` | The total size of the values held in variables | 64 MiB |

A script with an endless loop is also stopped by `max_cost_per_run`. The cost is counted by fixed rules, not by time, so a script that works on large values over and over stops at the same place on every machine. Work inside the commands a host registers can be added with `ctx.charge(amount)` (`.charge_by_size()` counts by the size of the arguments and the result). The state of the random numbers is part of the save, and the core never reads a clock. The same script with the same input always gives the same result, so problems can be reproduced.

## 3. Interrupting from another thread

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
