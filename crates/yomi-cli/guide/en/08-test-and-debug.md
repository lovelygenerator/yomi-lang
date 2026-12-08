# 08 Testing and debugging

## `yomi test`: following every branch

`yomi test` tries every branch of a script (choices, input, waits) and finds where each one ends up.

```sh
yomi test examples/approval/approval.script.yomi
```

```text
States examined: 3
Paths that reach the end: 1
Stop points never reached:
  approval::wait_approval#waiting
  approval::wait_approval#wait_decision
  approval::wait_approval#rejected
  approval::wait_approval#rejected_plain
  approval::wait_approval#expired
  approval::approved#approved
Labels never entered:
  approval::wait_approval
  approval::approved
```

It reports **stop points that are never reached**. This is because, by default, `yomi test` tries `@event::wait` with an **event with empty data**. The approval flow reads the amount from the request's JSON, so with empty data it ends at `invalid` and never gets past the wait for approval.

Give the event data with `--event name=data`. Repeat the same name to try each value as a branch.

```sh
yomi test examples/approval/approval.script.yomi \
  --event 'submitted={"amount":500}' \
  --event 'submitted={"amount":120000}' \
  --event 'submitted={"amount":600000}'
```

```text
States examined: 13
Paths that reach the end: 7
Stop points never reached:
  approval::review#invalid
  approval::wait_approval#rejected
```

When data is given for a name, empty data is not tried (write `--event name=` to try it too). The stop points still not reached are paths that the given amounts do not take (`invalid` and so on).

To compare in finer detail, feed input to `yomi run --auto` and compare its output (this can go into CI).

```sh
printf 'submitted {"amount":120000}\napproved\n' | yomi run approval.script.yomi --auto > actual.txt
diff expected.txt actual.txt
```

`yomi test` can also:

- Compare the output of each path with the golden files in `tests/golden/`. `--update` rewrites them.
- Fail when a stop point is never reached or a choice is never taken, with `--require-coverage`.
- Explore with different random seeds, with `--seeds N`.
- Explore a label the host starts in every frame (with `start_label`), with `--frames N` and `--frame-arg '[JSON of the arguments]'` (one per candidate), to try combinations of inputs. Golden files are not used then.
- Report paths that lead to an error with the list of answers that reproduces them; the exit code is 1.

### Scripts that use the host's commands

A script that uses commands a host such as a game registered itself (`@game::ask` and so on) cannot be compiled with the built-in registry alone. Pass the declaration file the host wrote (the JSON of `Registry::export_decls`) with `--decls`, and those commands are added for the exploration. The script and declaration file of the example below are in `crates/yomi-cli/tests/fixtures/host/`.

```sh
yomi test main.script.yomi --decls game.decls.json
```

```text
States examined: 13
Paths that reach the end: 0
A stop point cannot be answered: main::start:16 (command game::name; seed 0, answers: false, {"args":[],"variant":"Happy"})
Stop points never reached:
  main::start:17
Golden files were not used, because the host's commands are used
```

Answers to the host's stop commands are made from their return types: one for `()`, `true` and `false` for `bool`, and every variant for an `enum` without data. For other types (`game::name` above returns `str`), give the values to try with `--answer command=JSON value`. Repeat it to make that many branches.

```sh
yomi test main.script.yomi --decls game.decls.json --answer 'game::name="ミオ"'
```

```text
States examined: 17
Paths that reach the end: 4
Golden files were not used, because the host's commands are used
```

- The host's effect and query commands are not run; they return the initial value of their return type (`0`, `""`, `false` and so on).
- `yomi run` cannot answer the host's commands, so golden files are not used in this case.
- The MCP `test` tool takes the same `decls` and `answers`.

## `yomi debug`: stopping line by line

```sh
yomi debug approval.script.yomi
```

It stops at the first line of the start label. While paused, type commands as they are: `step` (`s`), `next` (`n`), `finish`, `continue` (`c`), `break line` (`b`), `vars`, `bt`, `list`, `quit` and so on. At the script's stop points, type answers as in `yomi run`, and prefix debugger commands with `:`. Here it stops at the line that waits for approval to look at the variables:

```text
-> approval:25 (start)
25 |     申請を待っています。 #idle
breakpoint 1 at approval:55
申請を待っています。
[event] submitted
-> approval:55 (wait_approval)
55 |     ${approver_for(amount)}の承認を待っています（${amount} 円）。 #waiting
```

`vars` shows `request` and `amount`, and `bt` shows the call stack. It stops just before the line with the breakpoint (`break 55`).

### Stopping at runtime errors

When a runtime error such as division by zero happens, it stops at that line. It cannot go on, but `bt`, `vars`, `print` and `list` show the call stack and the variables at the time of the error. `quit` ends it (the exit code is 1).

```text
報酬を分けます。
shop.script.yomi: error: division by zero (label shop::share, line 2)
-> shop:2 (share)
2 |     let each = total / people
*#0 shop:2 (share)
 #1 shop:10 (start)
total / 2 = 60
```

Above, `bt` and `print total / 2` were typed. It shows that `people` is 0 and that the call came from line 10.

## `yomi dap`: from the editor

`yomi dap` is a Debug Adapter Protocol server. Start `yomi dap` from an editor that supports DAP, and you can use breakpoints, stepping and variables in the editor. Answers at stop points are typed in the debug console. By default it stops at runtime errors (the "runtime error" exception breakpoint), where you can look at the call stack and the variables. The rules are in the `yomi dap` section of [host/06-cli/](../../spec/host/06-cli/README.md).

## `--watch`: running while editing

```sh
yomi run approval.script.yomi --watch
```

When you save the script, it is replaced with the new one, keeping the stop point. On a compile error, the diagnostics are printed and the current run goes on. `:reload` replaces it by hand.

## Stepping through with MCP

To try scripts from an AI agent, use the interactive run of the MCP server (`yomi mcp`). Pass a script to `play_start`, and it runs up to the first place that needs an answer (a choice, `input.*`, `event::wait`) and returns a state ID (such as `p1`). Pass an ID and an answer (written like one input line of `yomi run`) to `play_answer`, and it goes on to the next place that needs an answer and returns a new ID.

- Old IDs stay. Give a different answer to the same ID to try another branch.
- `play_inspect` shows the variables and the call stack, and `play_eval` evaluates an expression. `play_set` makes a new state with a variable changed.
- `play_export` returns the state's save in base64. `Vm::load` it in a Rust host to go on from the same place.

## Next steps

- The rules for writing scripts: [`spec/language/`](../../spec/language/01-lexical.md)
- The rules for working with the host: [`spec/host/`](../../spec/host/01-execution.md)
- The standard packages: [`spec/packages/`](../../spec/packages/event.md)
