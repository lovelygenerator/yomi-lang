# 13 Running on microcontrollers

`yomi-core` and `yomi-std` also run on microcontrollers without the standard library (`no_std` + `alloc`). But the default limits are for a PC and are larger than the memory of a microcontroller, and running out of stack or heap stops the board without returning an error.

This chapter shows the settings, and the way to write scripts, for running safely in a small memory. The measured numbers are rough values from QEMU's Cortex-M4F, built with `opt-level = "s"` and LTO.

## At a glance

| To do this | Write |
| --- | --- |
| Check that the device can run Yomi | It needs atomic compare-and-swap and a heap (1 below) |
| Save flash and heap | Compile on a PC and register only the packages you use (2 below) |
| Keep the stack from overflowing | Decide its size, then lower `max_call_depth` (3 below) |
| Write scripts that do not use the stack | Recurse from a `for` (4 below) |
| Stop before the heap runs out | Lower `max_total_bytes` and the like (5 below) |
| Not hold the CPU for long | Lower `max_cost_per_run` and interrupt from a timer (6 below) |
| Go on after a power cut | Write saves to two places in turn (7 below) |

## 1. Check that the device can run Yomi

It needs the instructions for atomic compare-and-swap, and a heap allocator.

| Target | Runs |
| --- | --- |
| Cortex-M4, M7 and the like (`thumbv7em-none-eabihf`) | Yes (checked on QEMU) |
| Cortex-M0, M0+ (`thumbv6m-none-eabi`) | No (no compare-and-swap) |
| RISC-V without compare-and-swap (`riscv32imc-unknown-none-elf`) | No (the same reason) |

Turn off the default features in the dependencies.

```toml
yomi-core = { version = "0.5", default-features = false }
yomi-std = { version = "0.5", default-features = false }
```

## 2. Compile on a PC and register only the packages you use

Compile the script on a PC, and put only the bytes of `Program::to_bytes` on the device. The device reads them.

```rust
let program = Program::from_bytes(&bytes, &reg).map_err(|e| format!("{e:?}"))?;
```

| Setup | Flash | Heap |
| --- | --- | --- |
| All standard packages registered, compiled on a PC | about 2.5 MB | about 370 KB |
| All standard packages registered, compiled on the device | about 4.2 MB | about 370 KB, and working space while compiling |

Most of the heap goes to the registry of the standard packages. Register only the packages you use, instead of `register_all`, to make it smaller. A registry with one command of your own takes less than 1 KB.

The side that compiles and the side that reads must have the same version of Yomi and the same registered commands and packages. If not, `from_bytes` returns `version_mismatch` or `registry_mismatch`. After changing either, make the bytes again.

## 3. Decide the size of the stack and lower the call depth

Many microcontrollers have nothing that tells you the stack overflowed. It silently breaks the memory next to it, so estimate the size first.

| Work | Rough stack |
| --- | --- |
| Running a script (no recursion or iterators) | about 3 KB |
| Taking elements through 1, 30 or 62 `map`s stacked on an iterator | about 5 KB, 31 KB, 59 KB |
| Saving, loading | about 5 KB, about 7 KB (about 14 KB when values nest close to 64 levels) |
| Compiling on the device | from about 28 KB (more for deeper expressions and types) |

Recursion inside a function passed to `map` and the like, or inside a method of an `impl`, uses up to about 5.5 KB a level. Lowering `max_call_depth` limits how deep it goes.

| `max_call_depth` | Stack used by the heaviest recursion |
| --- | --- |
| 4 | about 21 KB |
| 8 | about 43 KB |
| 16 | about 88 KB |
| 32 | about 176 KB |

`max_call_depth` has no effect on recursion where the function of `flat_map` returns another `flat_map`. It goes on to the fixed limit of 128 levels, and uses about 120 KB. In scripts of your own, avoid this form. For scripts from strangers, provide 120 KB on top of the table above, or do not run them on a microcontroller.

Add the stack of the host's functions and interrupts to the estimate. Then check on the device.

- Fill the stack area with a known value, run the script, and see how much of it changed.
- Put the stack at the end of the memory, with `flip-link` for example. An overflow then raises an exception before it breaks variables.

## 4. Recurse from a `for`

Recursion that calls a `fn` directly uses only the heap. With this script the stack stays at about 3 KB, however many quests it follows through `needs`.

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

Written as `quests[id].needs.iter().map(|need| depth(quests, need)).max()`, it uses about 4 KB of stack for each level. For other fixes, see [07 Running safely](07-running-safely.md).

## 5. Lower the limits to fit the heap

When the heap runs out, no `Err` comes back: the program panics. Fit the limits to the device, so that a runtime error stops the script before that.

```rust
VmConfig::default()
    .max_cost_per_run(Some(100_000))
    .max_call_depth(8)
    .max_fibers(4)
    .max_value_bytes(16 * 1024)
    .max_total_bytes(Some(64 * 1024))
    .history_limit(8)
```

| Setting | Default | On a microcontroller |
| --- | --- | --- |
| `max_total_bytes` | 64 MiB | Counts only the total of variables. Start from 1/4 of the heap you can use, or less |
| `max_value_bytes` | 16 MiB | Make it smaller than `max_total_bytes` |
| `max_fibers` | 256 | The number of flows you use (the main flow counts) |
| `history_limit` | 200 entries | Keeps texts and the like at every stop. 0 if you do not use the history |

With `max_total_bytes` at 64 KB, a script that kept adding to a `list` used about 100 KB, including the copy made while growing. Arguments that are not changed and values in the middle of an expression are not counted: passing a `list` of 500 elements through 14 levels of recursion used about 200 KB. Run the heaviest part of your script, look at the peak use of the allocator, and decide from it.

## 6. Keep each `run` short

`run` does not return until the next stop point or a limit. Until then, input and output in the same task, and feeding the watchdog, wait.

A cost of 100,000 is about 2.3 to 5.7 million instructions. Even at 1 cycle per instruction, that takes 20 to 60 ms at 100 MHz. A real board takes longer, by the waits of its flash. The default of 50 million is 500 times that.

To stop by time, call the interrupt token from a timer interrupt.

```rust,ignore
let handle = vm.interrupt_handle();
// In the timer interrupt, when the time is up:
handle.interrupt();
```

The script stops between instructions with the runtime error `interrupted`. Split long work in the script with stop points such as `flow::wait`, and it can go on from there.

`float` has 64 bits. On a device whose FPU has only 32 bits (such as Cortex-M4F), it is computed in software. If the work is mostly basic arithmetic, `fixed` is faster.

## 7. Write saves to two places in turn

A save is about 400 bytes for a small script, and about 2.6 KB for the example that uses standard packages. If the power is cut while writing it to flash, that save is broken.

- Write to two areas in turn, with a number. If the newer one cannot be read, `Vm::load` returns an error, so read the older one.
- Flash wears out with rewriting. Write only where you want to keep the state, not at every stop point.
- After you update the program, saves already on the device are read across the change of the script. See [04 Saving and resuming](04-save-and-resume.md) for how to handle it.

The host example of this chapter is [`examples/embedded`](https://github.com/lovelygenerator/yomi-lang/tree/main/examples/embedded) (`cargo run --release`). The full rules are in [host/01-execution/ 1.9](../../spec/host/01-execution/09-limits.md) and [host/18-compiled.md](../../spec/host/18-compiled.md).
