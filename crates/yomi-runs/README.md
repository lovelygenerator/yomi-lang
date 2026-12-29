# yomi-runs

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-runs/README.ja.md)

Keeps many sleeping runs of Yomi scripts in a store and resumes them when answers or events arrive or time limits pass: production flows that hand requests to agents and wait for people's decisions, and other scripts that wait for days.

```rust
let mut runs = Runs::new(program, registry, VmConfig::default(), DirStore::open("data")?, handler)?;
runs.start(RunId::new("req-1")?, None)?;        // runs to the first wait and saves
runs.deliver("approved", "{}", None)?;           // resumes the runs waiting for "approved"
runs.tick()?;                                    // resumes the runs whose time limit passed
```

- `event::wait` and `flow::wait` (`yomi-std`) are handled by `Runs`. Other stop commands go to your `Handler` (with the flow that stopped), which answers at once, puts the flow to sleep (`Runs::resume` later) or makes the run fail.
- The index keeps what each flow waits for, with the command's arguments and the stable ID of the stop point, so it can be read as a task board (`yomi runs` and the MCP `runs_*` tools of `yomi-cli` do).
- With `Runs::with_journal`, each run keeps a journal of where it stopped and what it was answered; `Runs::replay` runs the current script with those answers and tells whether it stops at the same places.
- Time limits are absolute times kept in the index; saves and scripts do not change. The clock can be replaced (`ManualClock` for tests).
- Each run has your name for it (`RunId`, any text) and a number (`RunKey`: a group and a sequence number). Stores can be moved or merged without number collisions.
- A save that cannot be loaded after the script changed is quarantined (`retry`); a failed run can go back to its wait (`revive`). Other runs go on.
- The persistent data of the script is shared by all runs.
- Stores: `MemoryStore`, `DirStore`, or your own `Store` (a database).
- An `Observer` (`Runs::with_observer`) sees each step of a run and can keep a context in the index; `yomi-otel` uses it to make one OpenTelemetry trace per run.

Runs advance one at a time on one thread. Delivery is at least once: if the process stops before a run is saved, the run stays at its previous wait and the event can be delivered again. The specification is `spec/host/12-runs.md` in the [repository](https://github.com/lovelygenerator/yomi-lang) (written in Japanese).

While the version is 0.x, the API and the format of the directory store may change.

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
