# 08 Testing and debugging

## `#[test]` and `assert`: checking computations

Computations without stop points, such as a hit test run every frame, are checked with `fn`s marked `#[test]`. `assert`, `assert_eq` and `assert_ne` work like Rust's `assert!` and the others (without `!`).

```yomi
fn hit(px: float, rock_x: float) -> bool {
    (rock_x - px).abs() < 8.0
}

#[test]
fn a_rock_on_the_player_hits() {
    assert(hit(100.0, 104.0))
    assert_eq(hit(100.0, 200.0), false, "a rock far away does not hit")
}
```

`yomi test` runs the `#[test]` fns and labels (below) of the project before exploring the branches.

```text
test main::a_rock_on_the_player_hits ... ok
test result: 1 passed; 0 failed
```

A failure is the runtime error `assertion_failed` (with the condition as written, and both values for `assert_eq`), and the exit code is 1. `--filter text` runs only the tests whose path contains the text. Each test starts from the same random seed and does not change module variables. In the Playground, the Test button runs them. The rules are in [3.11 Tests](../../spec/language/03-items/11-tests.md).

## `#[test]` labels: playing the game

A game that runs every frame can be played from a label marked `#[test]`. Start it with `spawn`, take it on with `sketch::play`, and check its state with `assert`.

```yomi
use sketch::frame
use sketch::play

save var x: int = 0

label start {
    loop {
        let { input } = @frame::tick()
        if input.keys_down.contains("ArrowRight") {
            x = (x + 2).min(100)
        }
    }
}

#[test]
label the_player_stops_at_the_wall {
    spawn start()
    @play::frames(600, frame::Input { keys_down: ["ArrowRight"], .. })
    assert_eq(x, 100)
}

#[test(seed = 7)]
label random_keys_keep_the_player_inside {
    spawn start()
    for _ in 0..600 {
        let key = ["ArrowLeft", "ArrowRight"][random(0, 1)]
        @play::frame(frame::Input { keys_down: [key], .. })
        assert(x >= 0 && x <= 100)
    }
}
```

Keep the state to check in a `save var` (a test cannot read the local variables of a label). A condition that always holds can be written as `#![invariant(…)]`, which is checked in every frame of the tests too. Input saved with "Save recording" in the Playground or with yomi-bevy can be put in `tests/recordings/name.json` and given with `@play::recorded("name")`. "Test" in the Playground can give the recordings saved or opened there, by the file name without `.json`, until the page is closed. The rules are in [the package play](../../spec/packages/play.md).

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
- Try every order of answering when two or more fibers (`spawn`) wait at the same time, so that a path where the time runs out before an answer is covered too. When there are too many states, `--orders stopped` tries only the order in which they stopped (`yomi verify` has it too).
- Fail when a stop point is never reached or a choice is never taken, with `--require-coverage`.
- Explore with different random seeds, with `--seeds N`.
- Explore a label the host starts in every frame (with `start_label`), with `--frames N` and `--frame-arg '[JSON of the arguments]'` (one per candidate), to try combinations of inputs. Golden files are not used then.
- Report paths that lead to an error with the list of answers that reproduces them; the exit code is 1.

### Labels that are not explored inside

A label that stops again and again, such as a small game opened in the middle of a talk, makes the number of states grow until the exploration never reaches the rest of the talk. With `#[explore(skip)]` on the label, `yomi test` does not go in: it goes on once with each value the label can return (`true` and `false` for a `bool`). Check the game itself with `#[test]` labels.

```yomi
use std::log
use std::flow

label start {
    let opened = call open_box()
    if opened {
        @log::info("The box opened.")
    } else {
        @log::info("The lock did not give way.")
    }
}

#[history(local)]
#[explore(skip)]
label open_box() -> bool {
    let mut pins = 0
    while pins < 3 {
        @flow::wait_input()
        if random(1, 6) == 1 { return false }
        pins += 1
    }
    return true
}
```

`Labels not explored inside` in the report lists them.

`#[history(local)]` is another attribute, which has nothing to do with the exploration: when the label is left, the stop points passed inside it leave the history, so that a game that stops many times does not push the talk before it out of the history. `:back` of `yomi run` too goes back to before the label once it is left. The rules of both are in [3.12 Label attributes](../../spec/language/03-items/12-label-attributes.md).

### Scripts that use the host's commands

A script that uses commands a host such as a game registered itself (`@game::ask` and so on) cannot be compiled with the built-in registry alone. Pass the declaration file the host wrote (the JSON of `Registry::export_decls`) with `--decls`, and those commands are added for the exploration. The script and declaration file of the example below are in `crates/yomi-cli/tests/fixtures/host/`. With `decls = "game.decls.json"` under `[host]` in the project file `yomi.toml`, `--decls` can be left out. Given the same declaration file, `yomi run` and `yomi repl` stop at the host's stop commands as `[host] game::ask("買う？") -> bool`, and you type the return value as JSON (`true`, `"Mio"` and so on).

```sh
yomi test main.script.yomi --decls game.decls.json
```

```text
States examined: 13
Paths that reach the end: 0
A stop point cannot be answered: main::start:16 (command game::name; seed 0, answers: false, "Happy")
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

## `yomi verify`: checking what a contract asks

Write what a module must keep to in a contract file (`name.contract.yomi`) beside the scripts, and `yomi verify` checks it. The scripts do not change (contracts are unstable).

```text
// examples/approval/approval.contract.yomi
contract approval for approval {
    invariant amount >= 0
    invariant auto_limit > 0
    modifies request, amount
    label review {
        uses json::get_int
        modifies amount
    }
    event submitted = {"amount": 0}
    event submitted = {"amount": 600000}
    event approved
}
```

- `invariant`: an expression that must be true at every stop point and at the end. It is checked while the branches are explored.
- `uses` and `modifies`: the commands the module may call and the module variables it may write. They are checked without running the scripts.
- `protocol`: the order and the number of the stops at stop commands. `protocol @shop::approve before @shop::pay` (approve before paying), `protocol @shop::pay at most 1` (pay once at most) and `protocol @shop::pay never after @shop::cancel` (no paying after cancelling). They are checked while the branches are explored. With `returns`, as in `protocol @shop::approve returns true before @shop::pay`, only the stops answered with that value count (the approval was `true`). `protocol @shop::pay eventually` (pay before the end) and `protocol @shop::ask leads to @shop::pay` (once asked, pay before the end) are checked at the end of each path.
- `event` and `input`: answers to try while exploring.

```
yomi verify examples/approval/approval.script.yomi
```

If `amount = a` in `review` becomes `amount = a - 1`, a request for 0 breaks the invariant, and the shortest path to it comes out with the values at that point:

```text
The invariant `amount >= 0` (approval.contract.yomi:4) is false at approval::approved#approved (seed 0, answers: submitted {"amount": 0})
  values: approval::auto_limit = 10000, approval::deadline = 86400.0, approval::request = "{\"amount\": 0}", approval::amount = -1
```

- By default the search stops at the first broken rule (an invariant or a protocol); `--all` reports every one, and `--json` writes a form for programs.
- A host command with no other answers is tried with answers made from its return type and the literals of the scripts (the `42` of `if n == 42`, and so on); the commands answered this way are listed.
- When there are so many states that the search stops at `--max-states`, runs with answers picked at random (1000 by default, `--fuzz-runs`) look further, and a counterexample they find is made shorter and smaller first. `--jobs 4` tries each depth in parallel, and `--search iddfs` uses less memory (the shortest counterexamples are the same).
- A rule that no path tried (a `requires` of a label that nothing enters, a `protocol` of a command that nothing stops at) is not shown to hold, so it is listed as `was never tried`. `--require-tried` makes it a failure.
- The MCP `verify` tool checks contracts too (found under `path`, or given in `contracts` as text or as structured JSON).
- The details are in `spec/dsl/contract/`, `spec/host/22-contract.md` and `spec/host/06-cli/27-verify.md` of the specification.

### Contracts written in the script (attributes)

Conditions that hold on entry, on return and at every stop can also be written in the script as attributes. These are checked on every run, and `yomi verify` checks them by exploring even without contract files.

```yomi
#![invariant(gold >= 0)]

save var gold: int = 100

#[requires(price > 0 && gold >= price)]
#[ensures(|_| gold == old(gold) - price)]
label buy(price: int) {
    gold -= price
}

label start {
    call buy(30)
    end
}
```

- `#[requires]` is checked on entry, `#[ensures]` on return to the caller (`old(expr)` is the value on entry), and `#![invariant]` before the module stops and before the end. A broken one is a runtime error (`requires_failed` and so on) with the condition and the values.
- Conditions cannot use randomness, writes, blocks or lambdas (so that checking them or not gives the same result). A host can skip the checks with `VmConfig::contracts` set to `Skip`.
- The details are in `spec/language/03-items/10-contracts.md` of the specification.

### Seeing it in charts

The whole of the scripts and the results of a search can also be seen as charts. `yomi model` writes the whole of the scripts (labels, stop points, transitions, module variables and the labels that read and write them, and the names the rules of the contracts point at) as JSON, and `yomi diagram` draws it.

```
yomi diagram labels examples/approval/approval.script.yomi --out labels.svg
yomi verify examples/approval/approval.script.yomi --json --graph > report.json
yomi diagram coverage examples/approval/approval.script.yomi --report report.json --out coverage.svg
yomi diagram path --report report.json
yomi verify examples/approval/approval.script.yomi --html report.html
yomi test examples/approval/approval.script.yomi --html test.html
```

- `labels` shows the transitions between labels, `variables` the labels that read and write the module variables, `coverage` the labels and stop points the search never reached, `path` the path to a broken rule or a `reach` met (a sequence chart of the stops and the answers), and `states` the states the search went through. The extension of `--out` picks SVG or HTML; without it, the chart is drawn as text.
- `yomi verify --html` writes one HTML file with a summary of the results and these charts. `yomi test --html` does the same for the results of the tests, the coverage and the failing paths, and `yomi compat --html` for the result of each old save and the failing paths.
- `yomi diagram --report` also reads the results of `yomi test --json` and `yomi compat --json` (only `path` can be drawn for `compat`).
- The MCP tool `model` returns the same model. The details are in `spec/host/06-cli/30-model.md`, `31-diagram.md` and `spec/host/23-diagram.md` of the specification.

### Seeing the quality at a glance: `yomi report`

`yomi report` runs the check, the format check, the tests, the exploration of the branches, the contracts and the check of old saves in one go, and shows the overall result (passed, needs attention or failed) and the state of each.

```sh
yomi report                      # on the terminal: the result, each check and what to look at first
yomi report --html report.html   # the same with charts, in one HTML file that can be passed on as it is
```

- The Playground shows the same verdict in its "Quality" view (without old saves, contract files and golden files). The mark of the verdict is always on the tab, also while you write.
- The entry file is `modules.entry` of `yomi.toml` (or give it: `yomi report main.yomi`).
- The exit code is 1 when something failed, and 0 when something only needs attention (warnings, formatting, places never reached, a search that was cut off).
- What is not checked, such as when there are no tests or no contracts, is shown as "Not checked" and does not count as passed.
- The details are in `spec/host/06-cli/34-report.md` of the specification.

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
shop.script.yomi: error: division by zero (in shop::share, line 2)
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

In the Playground too, editing while a script runs swaps in the new code half a second later, keeping the stop point. With a script that runs frames, "Back 1 s" takes the run back a little to try again, and "Replay input" gives the recorded input again from the start to the fixed code, to see the same moment again.

## Stepping through with MCP

To try scripts from an AI agent, use the interactive run of the MCP server (`yomi mcp`). Pass a script to `play_start`, and it runs up to the first place that needs an answer (a choice, `input.*`, `event::wait`) and returns a state ID (such as `p1`). Pass an ID and an answer (written like one input line of `yomi run`) to `play_answer`, and it goes on to the next place that needs an answer and returns a new ID.

- Old IDs stay. Give a different answer to the same ID to try another branch.
- `play_inspect` shows the variables and the call stack, and `play_eval` evaluates an expression. `play_set` makes a new state with a variable changed.
- `play_export` returns the state's save in base64. `Vm::load` it in a Rust host to go on from the same place.

## Next steps

- The rules for writing scripts: [`spec/language/`](../../spec/language/01-lexical.md)
- The rules for working with the host: [`spec/host/`](../../spec/host/01-execution/README.md)
- The standard packages: [`spec/packages/`](../../spec/packages/event.md)
