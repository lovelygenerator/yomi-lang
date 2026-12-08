# 01 Getting started

## Build the `yomi` command

At the root of the repository, run:

```sh
cargo build -p yomi-cli
```

This makes `target/debug/yomi`, written `yomi` from here on. Add `--release` when you look at performance.

## The first script

A script writes statements inside a `label`. A line with no decoration (a plain line) is text to show.

```yomi script
label start {
    こんにちは、yomi。
}
```

Save it as `hello.script.yomi`, then check and run it.

```sh
yomi check hello.script.yomi
yomi run hello.script.yomi
```

`yomi check` finds type errors and undefined names without running. `yomi run` stops at each stop point (here, each line of text) and goes on with Enter. The default start label is `start`.

## Run the approval flow

This is the running example of the guide. Here is all of it first; the later chapters explain what you do not know yet.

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

When `yomi run` stops at `@event::wait`, it takes an arrived event as one line, `name data`. Run the flow where a request arrives and the section manager (課長) approves it, giving all the input at once:

```sh
printf 'submitted {"amount":120000}\napproved\n' | yomi run examples/approval/approval.script.yomi --auto
```

```text
申請を待っています。
[event] submitted
課長の承認を待っています（120000 円）。
[event] approved, rejected (time limit 86400.0 s)
承認されました。購買部へ回します。
(end)
```

An amount of 10000 yen or less passes without waiting for an approval. Sending `rejected {"reason":"予算超過"}` rejects the request with a reason.

## Next

[02 Script basics](02-script-basics.md) goes through what this script uses, one thing at a time.
