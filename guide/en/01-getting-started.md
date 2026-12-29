# 01 Getting started

In about five minutes you will run a script and edit it while it runs. After that comes the running example of this guide.

## Try it in the browser

To try Yomi without installing anything, open the [Playground](https://lovelygenerator.github.io/yomi-lang/). Pick a game from the list of examples, press Run, and change a number in the code while it runs. The edit is swapped in half a second later, and the game goes on from where it was.

To work on files of your own, use the `yomi` command below.

## Install the `yomi` command

With Rust 1.95 or later:

```sh
cargo install yomi-cli
yomi version
```

Without Rust, take a prebuilt binary (from 0.5.0 on) from the [Releases](https://github.com/lovelygenerator/yomi-lang/releases) and put it on your PATH.

## Make a project and run it

`yomi new` makes a new project directory from a template. Here we use the template `script`, for writing conversations.

```sh
yomi new my-story --template script
cd my-story
yomi run
```

`yomi run` stops at each line of text and goes on with Enter. Pick a choice by its number.

```text
Guide: Welcome. Where will you go?
1: To the town
2: To the forest
The town is busy.
(end)
```

What ran is `main.script.yomi`:

```yomi script
/// The one who speaks to the player
identity guide = "Guide"

label start {
    guide "Welcome. Where will you go?" #welcome
    choice {
        "To the town" #to_town     => jump town
        "To the forest" #to_forest => jump forest
    }
}

label town {
    The town is busy. #town
}

label forest {
    The forest is quiet. #forest
}
```

- A `label` is a section of a script. The run starts at `start`, and `jump` moves to another label.
- `guide "…"` is a line spoken by the speaker declared with `identity`. A line with no decoration is narration.
- `choice` offers choices. The `#town` and the like after a line are stable IDs, which tell lines apart. They are optional ([04 Saving and resuming](04-save-and-resume.md)).

## Edit it while it runs

Run it with `--watch`, and leave it at the first line.

```sh
yomi run --watch
```

In another window, change "Welcome." in `main.script.yomi` to something else and save the file. The new script is swapped in at the same stop, with no need to start over.

After an edit, check it with these two:

```sh
yomi check
yomi test
```

`yomi check` finds type errors and undefined names without running the script. `yomi test` walks through every choice and tells you if one leads to a runtime error.

## Make a game that draws

Without `--template`, `yomi new` makes a game that draws a picture every frame.

```sh
yomi new my-game
```

A terminal cannot show the picture, so `yomi run` only prints the number of shapes. To see it while you write, choose "A game (sketch)" under "New (templates)" in the list of examples of the Playground, which opens the same template. In an app of your own, Bevy can draw it ([09 Drawing sketches](09-sketch.md)).

The other templates are `flow` (a flow that waits for a host's command, with a contract) and `lib` (a library). `yomi init` makes a project in an existing directory.

## Add files to a project

`yomi new --file` adds one file at a time. The name is the module name; the kind decides where the file goes and its extension.

```sh
yomi new --file module combat          # combat.yomi (a pub fn and its test)
yomi new --file script quest::forest   # quest/forest.script.yomi
yomi new --file test combat            # tests/combat.yomi
yomi new --file contract quest::forest # quest/forest.contract.yomi (the skeleton of a contract)
```

With `--dry-run` nothing is written, and with `--json` the files and their texts are printed as JSON (for AI agents that check before writing).

## Set up an editor

For VS Code, the [extension](https://github.com/lovelygenerator/yomi-lang/tree/main/editors/vscode) gives highlighting, diagnostics as you type, completion and a debugger. It calls the `yomi` command on your PATH.

## Run the approval flow

This is the running example of the chapters that follow. It receives a purchase request, decides the approver by the amount, waits for the approval and reports the result. The later chapters explain what you do not know yet.

Make a new empty directory and save this there as `approval.script.yomi`. The directory should be empty because every `.yomi` file below the directory of the entry file is read as part of the same program (a directory below with a `yomi.toml` is another project and is left out). If you have the repository, the same file is in `examples/approval/` (some commands of the later chapters are run from the root of the repository).

```yomi script
// A purchase approval flow.
// When a request (JSON) arrives, it decides the approver by the amount, waits for the approval and reports the result.
// Run: yomi run examples/approval/approval.script.yomi
use std::event
use std::json

// Requests up to this amount (yen) pass without waiting for an approval
save var auto_limit: int = 10000
// How long to wait for the approval (seconds)
save var deadline: float = 86400.0
// The request being handled (kept as JSON)
save var request: str = ""
// The amount of the request being handled (yen)
save var amount: int = 0

// Decides the approver from the amount
fn approver_for(price: int) -> str {
    if price > 500000 {
        return "部長"
    }
    return "課長"
}

label start {
    申請を待っています。 #idle
    let r = @event::wait(["submitted"]) #wait_submit
    match r {
        Arrived(name, data) => {
            request = data
            jump review
        }
        TimedOut => {
            end
        }
    }
}

label review {
    match json::get_int(request, "amount") {
        Some(a) => {
            amount = a
        }
        None => {
            申請の形式が正しくありません。 #invalid
            end
        }
    }
    if amount <= auto_limit {
        jump approved
    }
    jump wait_approval
}

label wait_approval {
    ${approver_for(amount)}の承認を待っています（${amount} 円）。 #waiting
    let r = @event::wait(["approved", "rejected"], Some(deadline)) #wait_decision
    match r {
        Arrived(name, data) => {
            if name == "approved" {
                jump approved
            }
            match json::get_str(data, "reason") {
                Some(reason) => {
                    却下されました。理由：${reason} #rejected
                }
                None => {
                    却下されました。 #rejected_plain
                }
            }
            end
        }
        TimedOut => {
            期限が切れました。申請者に知らせます。 #expired
            end
        }
    }
}

label approved {
    承認されました。購買部へ回します。 #approved
    end
}
```

Check it, then run it.

```sh
yomi check approval.script.yomi
yomi run approval.script.yomi
```

At `@event::wait` the run takes the event that arrived as one line, `name data`. Press Enter to pass the first line. When `[event] submitted` appears, type `submitted {"amount":120000}`. Press Enter again, and when `[event] approved, rejected` appears, type `approved`.

```text
申請を待っています。
[event] submitted
課長の承認を待っています（120000 円）。
[event] approved, rejected (time limit 86400.0 s)
承認されました。購買部へ回します。
(end)
```

A request of 10000 yen or less passes without waiting for an approval. Sending `rejected {"reason":"予算超過"}` gives a rejection with a reason.

The input can also be given all at once. `--auto` does not stop at lines of text (on Windows, `printf` works in Git Bash, for example).

```sh
printf 'submitted {"amount":120000}\napproved\n' | yomi run approval.script.yomi --auto
```

## Next

[02 Script basics](02-script-basics.md) goes through the forms used in this script, one by one. To run scripts from Rust first, you can go on to [03 Embedding in Rust](03-embedding.md).
