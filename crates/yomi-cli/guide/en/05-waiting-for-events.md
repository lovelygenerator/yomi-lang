# 05 Waiting for events

A procedure that waits for outside events that may come at any time, such as an approval or a notice, may sleep for hours or days. In yomi, this is written with the stop command `@event::wait` of the standard package `event`.

## From the script

```yomi script
use std::event

label start {
    承認を待っています。 #waiting
    let r = @event::wait(["approved", "rejected"], Some(86400.0)) #wait_decision
    match r {
        Arrived(name, data) => {
            ${name} が届きました。 #arrived
        }
        TimedOut => {
            期限が切れました。 #expired
        }
    }
    end
}
```

- The first argument is the list of the names of the events to wait for. It stops until one of them arrives.
- The second argument is the time limit in seconds: `Some(seconds)` or `None` (no limit). Leaving it out means `None`.
- The return value is an `event::Outcome`: `Arrived(name, data)` (the name of the arrived event and its data as a string) or `TimedOut`. Tell them apart with `match`.
- The host decides the shape of the data; the core and the package do not interpret it. Passed as a JSON string, it can be read in the script with the `json` package ([06 Working with JSON](06-json.md)).

## From the host

When the script stops at `@event::wait`, `Yield::Stop` comes back. While it waits, it is an ordinary stop point, so it can be saved. The host saves it and lets it sleep, and when an event arrives, loads it and returns the value.

```rust
"event::wait" => {
    // The script is waiting. Save it and read the wait condition from the save, as a host does
    // for a script that sleeps for a long time.
    let bytes = vm.save()?;
    let wait = pending_stop(&bytes)?.expect("the save is at a stop point");
    waits.push(format!("{} {:?}", wait.command, wait.args));
    // ... time passes, the process may exit. Later, the event arrives and the host resumes from the save.
    let Some((name, data)) = events.next() else {
        break;
    };
    let (loaded, _report) = Vm::load(&program, &reg, config.clone(), &bytes)?;
    vm = loaded;
    let outcome = Outcome::Arrived(name.to_string(), data.to_string());
    vm.resume(Input::Return(outcome.into_value()))?;
}
```

`pending_stop(&bytes)` reads the stop point a save waits at (label, stable ID, command, arguments) without making a VM. Use it to look up "which events it waits for" in many sleeping saves and decide where an arrived event goes. The approval flow's host prints the wait conditions like this:

```text
[wait] event::wait [List([Str("submitted")]), Option(None)]
[wait] event::wait [List([Str("approved"), Str("rejected")]), Option(Some(Float(86400.0)))]
```

## The host measures time limits

The yomi core has no clock. The host measures the time limit and returns `Outcome::TimedOut` when it runs out, in real time or in virtual time for tests. When the wait began is not in the save; after loading, the host decides whether to count the time again or to measure from a time it kept itself.

The values the host returns are checked: `Arrived` with a name not in `names`, or `TimedOut` for a wait without a time limit, is a runtime error at `resume` (`event.unknown_event`, `event.unexpected_timeout`).

## Handling many runs together

In real use, the approval flow has one run per request, and tens or hundreds of saves sleep. Choosing where an arrived event goes, finding those whose time is up, loading, resuming and saving again: `Runs` of the crate `yomi-runs` takes care of this cycle.

```rust
let clock = ManualClock::new(0);
let mut runs = open(source, dir, &clock)?;
// Each request is a run. It saves itself in the directory at every wait.
for (name, amount) in [("req-1", 8_000), ("req-2", 120_000), ("req-3", 600_000)] {
    let id = RunId::new(name)?;
    runs.start(id.clone(), None)?;
    runs.deliver("submitted", &format!(r#"{{"amount":{amount}}}"#), Some(&id))?;
}
```

- `start` makes a run, takes it to its first wait and saves it. `deliver(name, data, to)` loads the runs waiting for that name, resumes them, and saves them again at their next wait. With `None` as `to`, every waiting run gets it.
- `tick` resumes the runs whose time is up with `TimedOut`. A time limit is an absolute time computed from when the wait began, kept in the index of `Runs` (the save does not change). The clock can be replaced through `Clock`; the example uses `ManualClock`, which is moved by hand.
- Commands other than `event::wait` and `flow::wait` (`ui::say` in the example) are answered by a handler the host gives: it can answer at once with a value, let the run sleep and answer later with `resume`, or fail.
- Runs are stored in memory (`MemoryStore`) or in a directory (`DirStore`); for a database, implement the `Store` trait. A directory opened again by another process goes on from where it was.
- A run has a name the host gives (`RunId`) and a number `Runs` gives (`RunKey`: a group and a sequence number). A save that no longer loads after the script changed is quarantined (fix it and read it again with `retry`), and a run that hit a runtime error can go back to its previous wait (`revive`).

The details are in [host/12-runs.md](../../spec/host/12-runs.md).

## With `yomi run`

`yomi run` delivers an event as one line, `name data`. The data can be left out. For a wait with a time limit, an empty line is `TimedOut`.

```text
approved {"approver":"tanaka"}
```

The details are in [packages/event.md](../../spec/packages/event.md).

## Next

Event data is usually JSON. On to [06 Working with JSON](06-json.md).
