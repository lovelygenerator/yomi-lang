# 12 Preventing deadlocks

When every flow of a script (a fiber started with `spawn`; [chapter 03](03-embedding.md)) waits in `join`, `recv` or `send`, and none waits at a stop point, nothing can go on. `vm.run()` then returns the runtime error `deadlock`. It is not the failure of one flow: it stops the whole script.

This chapter shows how to prevent it, and how to go back when it happens.

## At a glance

| To do this | Write |
| --- | --- |
| Write a flow that sends values | `defer tx.close()` at its top (1 below) |
| Wait for a value that may not come | A time limit arm in `select` (2 below) |
| Cancel a flow from the host | Only `cancel_fiber` if the script has 1; otherwise `close_channel` after it (3 below) |
| Leave the whole scene | `jump_label` instead of `cancel_fiber` (4 below) |
| Go on after a `deadlock` | `restore` a snapshot taken before (5 below) |
| Find it before a release | `yomi test script` (6 below) |

## 1. Write `defer tx.close()` at the top of the flow that sends

This is the surest way. When in doubt, start here.

```yomi
label search(tx: Sender<int>) {
    defer tx.close()
    @ui::say("調べている")
    tx.send(3)
}

label start {
    let (tx, rx) = channel::<int>()
    let _h = spawn search(tx)
    match recv rx {
        Some(n) => @ui::say("${n} 個見つけた")
        None => @ui::say("調べるのをやめた")
    }
}
```

A `defer` runs when the flow ends normally, when it is cancelled, and when it ends by a runtime error. When the channel is closed, a flow waiting in `recv` gets `None` and goes on. Always write what the receiver does with `None`.

When several flows send to one channel, the first to close it makes `send` of the others a runtime error (`channel_closed`). Let the flow that started them all `join` them, and then close the channel.

With `join` there is nothing to close: when the flow waited for is cancelled, `join` gives `Err(JoinError::Cancelled)`, and when it ends by an error, `Err(JoinError::Failed(code))`.

## 2. Limit the time to wait for a value that may not come

```yomi
use std::flow

label search(tx: Sender<int>) {
    defer tx.close()
    @flow::wait(60.0)
    tx.send(3)
}

label start {
    let (tx, rx) = channel::<int>()
    let h = spawn search(tx)
    select {
        let found = recv rx => @ui::say("届いた：${found.unwrap_or(0)} 個")
        @flow::wait(5.0) => @ui::say("間に合わなかった")
    }
    h.cancel()
}
```

The `@flow::wait` arm is a stop point, so this wait is never a `deadlock`.

## 3. Cancel a flow from the host

A flow cancelled with `vm.cancel_fiber(fiber)` runs nothing more but its `defer`s. If the script has `defer tx.close()`, the host has nothing else to do.

If the script cannot be changed, the host closes the channel the main flow waits for, before it calls `run`.

```rust
/// Cancels `fiber`, and closes the channel that the main flow waits for.
fn cancel_and_close(vm: &mut Vm<'_>, fiber: FiberId) -> Result<(), VmError> {
    vm.cancel_fiber(fiber)?;
    if let Some(FiberState::Receiving(channel)) = vm.fiber_state(FiberId::MAIN) {
        vm.close_channel(channel)?;
    }
    Ok(())
}
```

`vm.fiber_state(FiberId::MAIN)` tells what the main flow waits for. If another flow is going to send to that channel, call `run` without closing it. Instead of closing it, the host can also give a value with `vm.send_channel(channel, value)`.

## 4. Use `jump_label` to leave the whole scene

To leave the scene for another label, there is no need to cancel the flows one by one. Call this while the script is stopped at a stop point.

```rust
vm.jump_label("main::gave_up", vec![])?;
```

It leaves the main flow and all the others, and then starts the label (the `defer`s run at the start of the next `run`). After `cancel_fiber` the script may not be stopped any more, and then it cannot be called (`not_idle`).

## 5. After a `deadlock`, go back to a snapshot

After a `deadlock` the VM cannot go on. `run`, `resume`, `send_channel`, `cancel_fiber` and `jump_label` fail with `poisoned`, and `save` and `snapshot` fail too. To go on, `restore` a snapshot taken before, or load a save with `Vm::load`.

Take the snapshot **before cancelling**. After it there may be no stop point left, and then a snapshot cannot be taken.

```rust
let before = vm.snapshot()?;
vm.cancel_fiber(fiber)?;
match vm.run() {
    Err(e) if matches!(e.kind, VmErrorKind::Deadlock { .. }) => {
        eprintln!("{e}");
        vm.restore(&before)?;
        vm.jump_label("main::gave_up", vec![])?;
    }
    other => _ = other?,
}
```

Doing the same again after going back gives the same `deadlock`. Go on in another way, such as moving to another label as here.

The arguments of the error tell the cause: `receiving` has the numbers of the flows waiting in `recv`, or in `send` on a full channel (0 is the main flow), and `reason` is why.

| `reason` | Meaning | Fix |
| --- | --- | --- |
| `recv`, `recv_main` | Waiting in `recv` on a channel that is not closed (`_main`: the main flow too) | `defer tx.close()` in the flow that sends |
| `send`, `send_main` | A channel with a capacity is full and no flow receives | Send without waiting with `tx.try_send(value)` (`false` when full), or keep the receiving flow alive |
| `waiting` | Flows wait for each other in `join` | Wait in one direction only |
| `self_join` | A flow waits for itself in `join` | Take its own handle out of what it waits for |

## 6. Find it before a release

`yomi test script` tries the paths a script can take, changing the choices and the order of the flows. If one ends in a `deadlock`, it prints the answers that lead there and the position.

```sh
yomi test main.yomi
```

A `cancel_fiber` from the host is not part of this check. Test in the host that `run` after cancelling returns `Ok`.

The host example of this chapter is [`crates/yomi-std/examples/cancel_fiber.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/examples/cancel_fiber.rs) (`cargo run -p yomi-std --example cancel_fiber`). The full rules are in [language/ 11.4](../../spec/language/11-stops-fibers/04-fibers.md) and [host/01-execution/ 1.4](../../spec/host/01-execution/04-run-resume.md).
