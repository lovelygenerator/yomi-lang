//! Tests of `Runs` against the rules of `spec/host/12-runs.md`.

use std::sync::{Arc, Mutex};

use yomi_core::{FiberId, Program, Registry, Sugar, Value, Vm, VmConfig, Yield};
use yomi_runs::{
    DirStore, FiberWait, Group, ManualClock, MemoryStore, Reply, RunId, RunKey, RunMeta, RunState,
    Runs, RunsError, Stop, Store, Wait,
};

const FLOW: &str = r#"use std::event
use std::flow

persistent var finished: int = 0

label start {
    受付 #hello
    let r = @event::wait(["approved", "rejected"], Some(60.0)) #wait
    match r {
        Arrived(name, data) => {
            結果 ${name} ${data}
        }
        TimedOut => {
            期限切れ
        }
    }
    finished = finished + 1
}

label timer {
    @flow::wait(1.5)
    鳴った
}

label host {
    let v = @api::call("lookup") #call
    答え ${v}
}

label courier(name: str) -> int {
    let r = @event::wait([name])
    ${name} が届いた
    return 1
}

label fibers {
    let a = spawn courier("letter")
    let b = spawn courier("parcel")
    let v = @api::call("lookup") #call2
    let x = a.join()
    let y = b.join()
    合計 ${v + x.unwrap_or(0) + y.unwrap_or(0)}
}

label emits {
    @event::emit("submitted", "r-1")
    受け付けた
    @event::emit("notified")
    @event::wait(["go"]) #go
    @event::emit("done", "r-1")
}
"#;

fn registry() -> Arc<Registry> {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.stop::<(String,), i64>("api::call").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    reg.bind(Sugar::Plain, "ui::say").unwrap();
    Arc::new(reg)
}

fn program(reg: &Registry, source: &str) -> Arc<Program> {
    Arc::new(compile_script(source, "main", reg).unwrap())
}

type Said = Arc<Mutex<Vec<String>>>;

/// A handler that records `ui::say`, answers `api::call` with what `answer` holds (or suspends when it holds `None`).
type BoxedHandler = Box<dyn FnMut(&RunId, &Stop<'_>) -> Reply + Send>;

fn handler(said: Said, answer: Arc<Mutex<Option<Reply>>>) -> BoxedHandler {
    Box::new(move |_: &RunId, stop: &Stop<'_>| match stop.command {
        "ui::say" => {
            if let Some(Value::Str(s)) = stop.args.first() {
                said.lock().unwrap().push(s.to_string());
            }
            Reply::Return(Value::Unit)
        }
        _ => answer.lock().unwrap().clone().unwrap_or(Reply::Suspend),
    })
}

struct Fixture<S: Store> {
    runs: Runs<S, BoxedHandler>,
    said: Said,
    answer: Arc<Mutex<Option<Reply>>>,
    clock: ManualClock,
    reg: Arc<Registry>,
}

fn fixture<S: Store>(store: S) -> Fixture<S> {
    let reg = registry();
    let said = Said::default();
    let answer = Arc::new(Mutex::new(None));
    let clock = ManualClock::new(1_000_000);
    let h = handler(said.clone(), answer.clone());
    let runs = Runs::new(
        program(&reg, FLOW),
        reg.clone(),
        VmConfig::default(),
        store,
        h,
    )
    .unwrap()
    .clock(clock.clone());
    Fixture {
        runs,
        said,
        answer,
        clock,
        reg,
    }
}

fn id(s: &str) -> RunId {
    RunId::new(s).unwrap()
}

fn group(s: &str) -> Group {
    Group::new(s).unwrap()
}

// @spec: runs.saved-on-stop runs.shared-program runs.wait-index
#[test]
fn start_waits_and_deliver_ends() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    let step = f.runs.start(id("a"), None).unwrap();
    assert_eq!(
        step.key,
        RunKey {
            group: group("g1"),
            seq: 1
        }
    );
    assert_eq!(
        step.state,
        RunState::Waiting(vec![
            on_main(Wait::Event {
                names: vec!["approved".into(), "rejected".into()],
                deadline: Some(1_000_000 + 60_000),
            })
            .with_key(Some("main::start#wait".into()))
        ])
    );
    assert_eq!(f.runs.waiting_for("rejected"), vec![&id("a")]);
    assert_eq!(f.runs.next_deadline(), Some(1_060_000));
    let pending = f.runs.pending(&id("a")).unwrap().unwrap();
    assert_eq!(pending.command, "event::wait");
    let steps = f.runs.deliver("approved", "ok", None).unwrap();
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].state, RunState::Ended);
    assert!(steps[0].load_report.is_some());
    assert_eq!(*f.said.lock().unwrap(), ["受付", "結果 approved ok"]);
    assert!(f.runs.store().load(&steps[0].key).unwrap().is_none());
    assert!(f.runs.deliver("approved", "", None).unwrap().is_empty());
}

#[test]
fn deliver_to_one_run_and_errors() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    f.runs.start(id("a"), None).unwrap();
    f.runs.start(id("b"), None).unwrap();
    let steps = f.runs.deliver("rejected", "", Some(&id("b"))).unwrap();
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].id, id("b"));
    assert!(matches!(
        f.runs.get(&id("a")).unwrap().state,
        RunState::Waiting(_)
    ));
    assert!(matches!(
        f.runs.deliver("other", "", Some(&id("a"))),
        Err(RunsError::NotWaiting(_))
    ));
    assert!(matches!(
        f.runs.deliver("approved", "", Some(&id("zz"))),
        Err(RunsError::UnknownRun(_))
    ));
    assert!(matches!(
        f.runs.start(id("a"), None),
        Err(RunsError::DuplicateId(_))
    ));
}

// @spec: runs-step.flow-wait runs-deadline.computed runs-deadline.tick
#[test]
fn tick_times_out_in_deadline_order() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    f.runs.start(id("b"), None).unwrap();
    f.clock.advance(1);
    f.runs.start(id("a"), Some("timer")).unwrap();
    assert_eq!(f.runs.next_deadline(), Some(1_001_501));
    assert!(f.runs.tick().unwrap().is_empty());
    f.clock.advance(60_000);
    let steps = f.runs.tick().unwrap();
    let order: Vec<_> = steps.iter().map(|s| s.id.as_str().to_string()).collect();
    assert_eq!(order, ["a", "b"]);
    assert!(steps.iter().all(|s| s.state == RunState::Ended));
    assert_eq!(*f.said.lock().unwrap(), ["受付", "鳴った", "期限切れ"]);
}

// @spec: runs-deadline.timeout runs-handler.closure
#[test]
fn zero_timeout_waits_for_the_next_tick() {
    let reg = registry();
    let src = "use std::event\nlabel start {\n    let r = @event::wait([\"x\"], Some(0.0))\n}\n";
    let clock = ManualClock::new(5);
    let mut runs = Runs::new(
        program(&reg, src),
        reg,
        VmConfig::default(),
        MemoryStore::with_group(group("g")),
        |_: &RunId, _: &Stop<'_>| Reply::Return(Value::Unit),
    )
    .unwrap()
    .clock(clock);
    let step = runs.start(id("a"), None).unwrap();
    assert!(matches!(
        step.state,
        RunState::Waiting(w) if matches!(w.as_slice(), [FiberWait { wait: Wait::Event { deadline: Some(5), .. }, .. }])
    ));
    assert_eq!(runs.tick().unwrap()[0].state, RunState::Ended);
}

// @spec: runs-step.handler
#[test]
fn host_command_suspends_and_resumes() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    let step = f.runs.start(id("a"), Some("host")).unwrap();
    assert_eq!(step.state, RunState::Waiting(vec![call_wait()]));
    let pending = f.runs.pending(&id("a")).unwrap().unwrap();
    assert_eq!(pending.args, vec![Value::Str("lookup".into())]);
    assert!(matches!(
        f.runs.deliver("x", "", Some(&id("a"))),
        Err(RunsError::NotWaiting(_))
    ));
    let step = f
        .runs
        .resume(&id("a"), FiberId::MAIN, Value::Int(7))
        .unwrap();
    assert_eq!(step.state, RunState::Ended);
    assert_eq!(*f.said.lock().unwrap(), ["答え 7"]);
    assert!(matches!(
        f.runs.resume(&id("a"), FiberId::MAIN, Value::Int(1)),
        Err(RunsError::NotWaiting(_))
    ));
}

#[test]
fn host_command_answered_at_once() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    *f.answer.lock().unwrap() = Some(Reply::Return(Value::Int(3)));
    assert_eq!(
        f.runs.start(id("a"), Some("host")).unwrap().state,
        RunState::Ended
    );
    assert_eq!(*f.said.lock().unwrap(), ["答え 3"]);
}

// @spec: runs-step.runtime-error runs-step.rerun runs-store.save
#[test]
fn failed_run_keeps_its_save_and_revives() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    f.runs.start(id("a"), Some("host")).unwrap();
    // A return value of the wrong type is a runtime error of `resume`.
    let step = f
        .runs
        .resume(&id("a"), FiberId::MAIN, Value::Str("x".into()))
        .unwrap();
    let RunState::Failed { wait, .. } = &step.state else {
        panic!("{:?}", step.state);
    };
    assert_eq!(*wait, Some(vec![call_wait()]));
    assert!(f.runs.store().load(&step.key).unwrap().is_some());
    assert!(matches!(
        f.runs.resume(&id("a"), FiberId::MAIN, Value::Int(1)),
        Err(RunsError::NotWaiting(_))
    ));
    let step = f.runs.revive(&id("a")).unwrap();
    assert_eq!(step.state, RunState::Waiting(vec![call_wait()]));
    assert_eq!(
        f.runs
            .resume(&id("a"), FiberId::MAIN, Value::Int(1))
            .unwrap()
            .state,
        RunState::Ended
    );
    assert!(matches!(
        f.runs.revive(&id("a")),
        Err(RunsError::NotWaiting(_))
    ));
}

#[test]
fn reply_fail_and_failure_in_start() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    *f.answer.lock().unwrap() = Some(Reply::Fail("down".into()));
    let step = f.runs.start(id("a"), Some("host")).unwrap();
    assert_eq!(
        step.state,
        RunState::Failed {
            error: "down".into(),
            wait: None
        }
    );
    assert!(f.runs.store().load(&step.key).unwrap().is_none());
    assert!(matches!(
        f.runs.revive(&id("a")),
        Err(RunsError::NotWaiting(_))
    ));
    assert!(matches!(
        f.runs.start(id("b"), Some("nowhere")),
        Err(RunsError::Vm(_))
    ));
}

// @spec: runs-persistent.shared
#[test]
fn persistent_data_is_shared() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    for name in ["a", "b", "c"] {
        f.runs.start(id(name), None).unwrap();
    }
    f.runs.deliver("approved", "", None).unwrap();
    let src = format!("{FLOW}\nlabel count {{\n    数 ${{finished}}\n}}\n");
    f.runs.set_program(program(&f.reg, &src));
    f.runs.start(id("d"), Some("count")).unwrap();
    assert_eq!(f.said.lock().unwrap().last().unwrap(), "数 3");
}

// @spec: runs-group.default
#[test]
fn ids_and_groups() {
    assert!(RunId::new("注文/2026 #1 user@example.com").is_ok());
    assert!(matches!(RunId::new(""), Err(RunsError::InvalidId(_))));
    assert!(RunId::new("a\nb").is_err());
    assert!(RunId::new("x".repeat(129)).is_err());
    assert!(RunId::new("x".repeat(128)).is_ok());
    assert!(Group::new("node-a_1").is_ok());
    for bad in ["", "Node", "-a", "_a", "a.b", &"a".repeat(33)] {
        assert!(
            matches!(Group::new(bad), Err(RunsError::InvalidGroup(_))),
            "{bad}"
        );
    }
    let g = Group::random().unwrap();
    assert_eq!(g.as_str().len(), 16);
    assert!(Group::new(g.as_str()).is_ok());
    assert_eq!(
        RunKey {
            group: group("g"),
            seq: 12
        }
        .to_string(),
        "g/12"
    );
}

// @spec: runs-group.sequence runs-store.next-seq runs-group.restart-after-remove
#[test]
fn numbers_are_per_group_and_never_reused() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    f.runs.start(id("a"), None).unwrap();
    let b = f.runs.start_in(&group("other"), id("b"), None).unwrap();
    assert_eq!(
        b.key,
        RunKey {
            group: group("other"),
            seq: 1
        }
    );
    f.runs.remove(&id("a")).unwrap();
    assert!(f.runs.get(&id("a")).is_none());
    let a = f.runs.start(id("a"), None).unwrap();
    assert_eq!(
        a.key,
        RunKey {
            group: group("g1"),
            seq: 2
        }
    );
    assert!(
        f.runs
            .find(&RunKey {
                group: group("g1"),
                seq: 1
            })
            .is_none()
    );
    assert_eq!(f.runs.find(&a.key).unwrap().id, id("a"));
}

// @spec: runs-dir-store.open runs-dir-store.file.save runs-dir-store.file.index runs-dir-store.no-run-id-in-names
#[test]
fn dir_store_keeps_runs_across_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let key = {
        let mut f = fixture(DirStore::open_with_group(dir.path(), group("node-a")).unwrap());
        f.runs.start(id("Req/1"), None).unwrap();
        f.runs.start(id("req/1"), None).unwrap();
        f.runs.start(id("ended"), Some("timer")).unwrap();
        f.clock.advance(2_000);
        f.runs.tick().unwrap();
        f.runs.get(&id("Req/1")).unwrap().key.clone()
    };
    assert_eq!(
        std::fs::read_to_string(dir.path().join("group")).unwrap(),
        "node-a"
    );
    assert!(dir.path().join("runs/node-a/1.save").exists());
    assert!(!dir.path().join("runs/node-a/3.save").exists());
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("runs/node-a/1.json")).unwrap())
            .unwrap();
    assert_eq!(json["version"], 2);
    assert_eq!(json["id"], "Req/1");
    assert_eq!(json["group"], "node-a");
    assert_eq!(json["seq"], 1);
    assert_eq!(json["state"], "waiting");
    assert_eq!(json["wait"][0]["fiber"], 0);
    assert_eq!(json["wait"][0]["kind"], "event");
    assert_eq!(json["wait"][0]["names"][1], "rejected");
    assert_eq!(json["wait"][0]["deadline"], 1_060_000);

    let mut f = fixture(DirStore::open(dir.path()).unwrap());
    assert_eq!(f.runs.default_group(), &group("node-a"));
    assert_eq!(f.runs.runs().count(), 3);
    assert_eq!(f.runs.get(&id("ended")).unwrap().state, RunState::Ended);
    assert_eq!(f.runs.get(&id("Req/1")).unwrap().key, key);
    let steps = f.runs.deliver("approved", "", None).unwrap();
    assert_eq!(steps.len(), 2);
    assert_eq!(f.runs.start(id("new"), None).unwrap().key.seq, 4);
    assert_eq!(
        DirStore::open_with_group(dir.path(), group("node-b"))
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidInput
    );
}

// @spec: runs-dir-store.open-with-group runs-dir-store.file.group runs-store.unreadable-index runs-group.default-name
#[test]
fn dir_store_random_group_and_bad_index() {
    let dir = tempfile::tempdir().unwrap();
    let store = DirStore::open(dir.path()).unwrap();
    let g = store.default_group().clone();
    assert_eq!(DirStore::open(dir.path()).unwrap().default_group(), &g);
    std::fs::create_dir_all(dir.path().join(format!("runs/{g}"))).unwrap();
    std::fs::write(
        dir.path().join(format!("runs/{g}/1.json")),
        r#"{"version":2}"#,
    )
    .unwrap();
    let reg = registry();
    let r = Runs::new(
        program(&reg, FLOW),
        reg,
        VmConfig::default(),
        store,
        |_: &RunId, _: &Stop<'_>| Reply::Suspend,
    );
    assert!(matches!(r, Err(RunsError::Index(_))));
}

// @spec: runs-quarantine.not-advanced
#[test]
fn quarantined_run_is_retried_after_the_fix() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = fixture(DirStore::open_with_group(dir.path(), group("g")).unwrap());
    f.runs.start(id("a"), None).unwrap();
    f.runs.start(id("b"), None).unwrap();
    let path = dir.path().join("runs/g/1.save");
    let good = std::fs::read(&path).unwrap();
    let mut broken = good.clone();
    let last = broken.len() - 1;
    broken[last] ^= 0xff;
    std::fs::write(&path, &broken).unwrap();

    let steps = f.runs.deliver("approved", "", None).unwrap();
    assert!(matches!(steps[0].state, RunState::Quarantined { .. }));
    assert_eq!(steps[1].state, RunState::Ended);
    assert_eq!(std::fs::read(&path).unwrap(), broken);
    assert!(f.runs.waiting_for("approved").is_empty());
    assert!(matches!(
        f.runs.retry(&id("a")).unwrap().state,
        RunState::Quarantined { .. }
    ));

    std::fs::write(&path, &good).unwrap();
    // The time limit is counted again from the retry
    f.clock.advance(5_000);
    let step = f.runs.retry(&id("a")).unwrap();
    assert!(matches!(
        &step.state,
        RunState::Waiting(w) if matches!(w.as_slice(), [FiberWait { wait: Wait::Event { deadline: Some(d), .. }, .. }] if *d == 1_000_000 + 5_000 + 60_000)
    ));
    assert!(step.load_report.is_some());
    assert_eq!(
        f.runs.deliver("approved", "", None).unwrap()[0].state,
        RunState::Ended
    );
    assert!(matches!(
        f.runs.retry(&id("a")),
        Err(RunsError::NotWaiting(_))
    ));
}

#[test]
fn quarantined_host_wait_is_retried() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = fixture(DirStore::open_with_group(dir.path(), group("g")).unwrap());
    f.runs.start(id("a"), Some("host")).unwrap();
    let path = dir.path().join("runs/g/1.save");
    let good = std::fs::read(&path).unwrap();
    let mut broken = good.clone();
    let last = broken.len() - 1;
    broken[last] ^= 0xff;
    std::fs::write(&path, &broken).unwrap();
    assert!(matches!(
        f.runs
            .resume(&id("a"), FiberId::MAIN, Value::Int(1))
            .unwrap()
            .state,
        RunState::Quarantined { .. }
    ));

    std::fs::write(&path, &good).unwrap();
    let step = f.runs.retry(&id("a")).unwrap();
    assert_eq!(step.state, RunState::Waiting(vec![call_wait()]));
    assert_eq!(
        f.runs
            .resume(&id("a"), FiberId::MAIN, Value::Int(7))
            .unwrap()
            .state,
        RunState::Ended
    );
    assert_eq!(*f.said.lock().unwrap(), ["答え 7"]);
}

// @spec: runs.single-thread runs-group.send
#[test]
fn runs_and_stores_are_send() {
    fn send<T: Send>() {}
    send::<Runs<MemoryStore, BoxedHandler>>();
    send::<Runs<DirStore, BoxedHandler>>();
}

#[test]
fn a_label_started_by_the_host_ends_the_run_at_its_end() {
    // A save taken while a label the host started with `start_label` waits
    let reg = registry();
    let program = program(&reg, FLOW);
    let mut vm = Vm::new(&program, &reg, VmConfig::default().start("")).unwrap();
    vm.start_label("main::timer", vec![]).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let save = vm.save().unwrap();
    let mut store = MemoryStore::with_group(group("g"));
    let key = RunKey {
        group: group("g"),
        seq: store.next_seq(&group("g")).unwrap(),
    };
    let state = RunState::Waiting(vec![on_main(Wait::Timer {
        deadline: 1_001_500,
    })]);
    store
        .save(
            &RunMeta::new(id("hosted"), key, state, 1_000_000),
            Some(&save),
        )
        .unwrap();
    let mut f = fixture(store);
    f.clock.advance(2_000);
    let steps = f.runs.tick().unwrap();
    assert_eq!(steps.len(), 1);
    assert_eq!(f.runs.get(&id("hosted")).unwrap().state, RunState::Ended);
    assert_eq!(*f.said.lock().unwrap(), ["鳴った"]);
}

/// Test helper: compiles one script module, with the warnings.
fn compile_script_with_warnings(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<(yomi_core::Program, Vec<yomi_core::Diagnostic>), Vec<yomi_core::Diagnostic>> {
    yomi_core::compile(
        &[yomi_core::Source::script(module, source)],
        registry,
        &yomi_core::CompileOptions::default(),
    )
}

/// Test helper: compiles one script module.
fn compile_script(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    compile_script_with_warnings(source, module, registry).map(|(p, _)| p)
}

type Events = Arc<Mutex<Vec<String>>>;

/// Records the calls; `trace` gives `tp-<n>` after the n-th step when the run had no trace yet.
struct Recorder {
    events: Events,
    started: usize,
    fresh: bool,
}

impl yomi_runs::Observer for Recorder {
    fn step_started(&mut self, s: &yomi_runs::StepStart<'_>) {
        self.started += 1;
        self.fresh = s.trace.is_none();
        self.events.lock().unwrap().push(format!(
            "started {} {} {} {:?}",
            s.id.as_str(),
            s.key.seq,
            s.kind.name(),
            s.trace
        ));
    }

    fn trace(&mut self, _: &RunId) -> Option<String> {
        // Keeps the context of the first step, as an observer of traces does
        self.fresh.then(|| format!("tp-{}", self.started))
    }

    fn on_yield(&mut self, id: &RunId, _: &Vm<'_>, result: &Result<Yield, yomi_core::VmError>) {
        let what = match result {
            Ok(Yield::Stop { .. }) => "stop",
            Ok(_) => "end",
            Err(_) => "error",
        };
        self.events
            .lock()
            .unwrap()
            .push(format!("yield {} {what}", id.as_str()));
    }

    fn step_finished(&mut self, meta: &RunMeta) {
        let state = match meta.state {
            RunState::Waiting(_) => "waiting",
            RunState::Ended => "ended",
            RunState::Failed { .. } => "failed",
            _ => "other",
        };
        self.events.lock().unwrap().push(format!(
            "finished {} {state} {:?}",
            meta.id.as_str(),
            meta.trace
        ));
    }

    fn step_aborted(&mut self, id: &RunId, _: &RunsError) {
        self.events
            .lock()
            .unwrap()
            .push(format!("aborted {}", id.as_str()));
    }
}

// @spec: runs-observer.step-started runs-observer.step-finished runs-observer.trace
#[test]
fn observer_sees_steps_and_the_first_trace_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let events = Events::default();
    {
        let f = fixture(DirStore::open_with_group(dir.path(), group("g")).unwrap());
        let mut runs = f.runs.with_observer(Recorder {
            events: events.clone(),
            started: 0,
            fresh: false,
        });
        runs.start(id("a"), None).unwrap();
        runs.deliver("approved", "ok", None).unwrap();
        runs.start(id("b"), Some("host")).unwrap();
        assert_eq!(runs.get(&id("b")).unwrap().trace.as_deref(), Some("tp-3"));
        assert!(matches!(
            runs.start(id("b"), None),
            Err(RunsError::DuplicateId(_))
        ));
    }
    assert_eq!(
        *events.lock().unwrap(),
        [
            "started a 1 start None",
            "yield a stop",
            "yield a stop",
            "finished a waiting Some(\"tp-1\")",
            "started a 1 deliver Some(\"tp-1\")",
            "yield a stop",
            "yield a end",
            "finished a ended Some(\"tp-1\")",
            "started b 2 start None",
            "yield b stop",
            "finished b waiting Some(\"tp-3\")",
        ]
    );
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("runs/g/2.json")).unwrap()).unwrap();
    assert_eq!(json["trace"], "tp-3");

    events.lock().unwrap().clear();
    let f = fixture(DirStore::open(dir.path()).unwrap());
    let mut runs = f.runs.with_observer(Recorder {
        events: events.clone(),
        started: 10,
        fresh: false,
    });
    assert_eq!(runs.get(&id("b")).unwrap().trace.as_deref(), Some("tp-3"));
    runs.resume(&id("b"), FiberId::MAIN, Value::Int(7)).unwrap();
    assert_eq!(runs.get(&id("b")).unwrap().trace.as_deref(), Some("tp-3"));
    assert_eq!(
        *events.lock().unwrap(),
        [
            "started b 2 resume Some(\"tp-3\")",
            "yield b stop",
            "yield b end",
            "finished b ended Some(\"tp-3\")",
        ]
    );
}

#[test]
fn without_an_observer_no_trace_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = fixture(DirStore::open_with_group(dir.path(), group("g")).unwrap());
    f.runs.start(id("a"), None).unwrap();
    assert_eq!(f.runs.get(&id("a")).unwrap().trace, None);
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.path().join("runs/g/1.json")).unwrap()).unwrap();
    assert!(json.get("trace").is_none());
}

/// Records the waits and the counts it is told.
#[derive(Clone, Default)]
struct Counter {
    seen: Arc<Mutex<Vec<String>>>,
}

impl yomi_runs::Observer for Counter {
    fn step_started(&mut self, s: &yomi_runs::StepStart<'_>) {
        let wait = s.wait.map(|w| match w {
            Wait::Event { .. } => "event",
            Wait::Timer { .. } => "timer",
            _ => "host",
        });
        self.seen.lock().unwrap().push(format!(
            "{} {:?} {:?}",
            s.kind.name(),
            wait,
            s.waited.map(|d| d.as_millis())
        ));
    }

    fn counts(&mut self, counts: &std::collections::BTreeMap<Group, yomi_runs::RunCounts>) {
        let text: Vec<String> = counts
            .iter()
            .map(|(g, c)| {
                format!(
                    "{}:{}/{}/{}/{}",
                    g.as_str(),
                    c.waiting,
                    c.ended,
                    c.failed,
                    c.quarantined
                )
            })
            .collect();
        self.seen.lock().unwrap().push(text.join(" "));
    }
}

// @spec: runs-observer.on-yield runs-observer.counts
#[test]
fn observer_is_told_the_waits_and_the_counts() {
    let f = fixture(MemoryStore::new().unwrap());
    let clock = f.clock.clone();
    let counter = Counter::default();
    let mut runs = f.runs.with_observer(counter.clone());
    runs.start(id("a"), None).unwrap();
    runs.start(id("b"), Some("host")).unwrap();
    clock.advance(2_500);
    runs.deliver("approved", "ok", None).unwrap();
    runs.resume(&id("b"), FiberId::MAIN, Value::Int(1)).unwrap();
    runs.remove(&id("a")).unwrap();
    assert_eq!(runs.counts().values().next().unwrap().ended, 1);
    let seen = counter.seen.lock().unwrap().clone();
    let g = runs.default_group().as_str().to_string();
    assert_eq!(
        seen,
        [
            String::new(),
            "start None None".to_string(),
            format!("{g}:1/0/0/0"),
            "start None None".to_string(),
            format!("{g}:2/0/0/0"),
            "deliver Some(\"event\") Some(2500)".to_string(),
            format!("{g}:1/1/0/0"),
            "resume Some(\"host\") Some(2500)".to_string(),
            format!("{g}:0/2/0/0"),
            format!("{g}:0/1/0/0"),
        ]
    );
}

// @spec: runs-step.emit
#[test]
fn emitted_events_are_collected_in_order_across_host_replies_and_not_delivered() {
    use yomi_std::event::Emitted;
    let e = |name: &str, data: &str| Emitted::new(name, data);
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    let step = f.runs.start(id("a"), Some("emits")).unwrap();
    assert!(
        matches!(&step.state, RunState::Waiting(w) if matches!(w.as_slice(), [FiberWait { wait: Wait::Event { .. }, .. }]))
    );
    assert_eq!(step.emitted, [e("submitted", "r-1"), e("notified", "")]);
    assert_eq!(*f.said.lock().unwrap(), ["受け付けた"]);
    let steps = f.runs.deliver("go", "", None).unwrap();
    assert_eq!(steps[0].state, RunState::Ended);
    assert_eq!(steps[0].emitted, [e("done", "r-1")]);
    let waiting = f.runs.start(id("b"), None).unwrap();
    assert!(waiting.emitted.is_empty());
}

fn on_main(w: Wait) -> FiberWait {
    FiberWait::new(FiberId::MAIN, w)
}

/// The wait of the label `host` at `@api::call("lookup") #call`.
fn call_wait() -> FiberWait {
    on_main(Wait::Host {
        command: "api::call".into(),
        args: r#"["lookup"]"#.into(),
    })
    .with_key(Some("main::host#call".into()))
}

// @spec: runs-step.multiple runs-step.event-wait
#[test]
fn each_flow_of_a_run_waits_on_its_own_and_is_resumed_by_its_event() {
    let mut f = fixture(MemoryStore::new().unwrap());
    let step = f.runs.start(id("a"), Some("fibers")).unwrap();
    let RunState::Waiting(waits) = &step.state else {
        panic!("{:?}", step.state);
    };
    let fibers: Vec<u32> = waits.iter().map(|w| w.fiber.get()).collect();
    assert_eq!(fibers, [0, 1, 2]);
    assert!(matches!(waits[0].wait, Wait::Host { .. }));
    assert_eq!(f.runs.waiting_for("parcel"), vec![&id("a")]);
    // The parcel arrives: only its flow is resumed, the others keep waiting
    let step = f.runs.deliver("parcel", "", None).unwrap().remove(0);
    let RunState::Waiting(waits) = &step.state else {
        panic!("{:?}", step.state);
    };
    let fibers: Vec<u32> = waits.iter().map(|w| w.fiber.get()).collect();
    assert_eq!(fibers, [0, 1]);
    assert_eq!(*f.said.lock().unwrap(), ["parcel が届いた"]);
    assert!(matches!(
        f.runs.resume(&id("a"), FiberId::new(1), Value::Int(1)),
        Err(RunsError::NotWaiting(_))
    ));
    f.runs
        .resume(&id("a"), FiberId::MAIN, Value::Int(10))
        .unwrap();
    let step = f.runs.deliver("letter", "", None).unwrap().remove(0);
    assert_eq!(step.state, RunState::Ended);
    assert_eq!(
        *f.said.lock().unwrap(),
        ["parcel が届いた", "letter が届いた", "合計 12"]
    );
}

#[test]
fn an_index_entry_with_one_wait_is_read_as_the_wait_of_the_main_flow() {
    let dir = tempfile::tempdir().unwrap();
    {
        let mut f = fixture(DirStore::open(dir.path()).unwrap());
        f.runs.start(id("a"), None).unwrap();
    }
    let group = std::fs::read_to_string(dir.path().join("group")).unwrap();
    let path = dir.path().join(format!("runs/{group}/1.json"));
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let one = json["wait"][0].clone();
    json["wait"] = one;
    json["wait"].as_object_mut().unwrap().remove("fiber");
    std::fs::write(&path, serde_json::to_vec(&json).unwrap()).unwrap();
    let f = fixture(DirStore::open(dir.path()).unwrap());
    let RunState::Waiting(waits) = &f.runs.get(&id("a")).unwrap().state else {
        panic!("待っている");
    };
    assert_eq!(waits.len(), 1);
    assert_eq!(waits[0].fiber, FiberId::MAIN);
}

/// A memory store that counts the writes of persistent data.
struct CountingStore {
    inner: MemoryStore,
    persistent_writes: Arc<Mutex<usize>>,
}

impl Store for CountingStore {
    fn default_group(&self) -> &Group {
        self.inner.default_group()
    }
    fn next_seq(&mut self, group: &Group) -> std::io::Result<u64> {
        self.inner.next_seq(group)
    }
    fn list(&self) -> std::io::Result<Vec<RunMeta>> {
        self.inner.list()
    }
    fn load(&self, key: &RunKey) -> std::io::Result<Option<Vec<u8>>> {
        self.inner.load(key)
    }
    fn save(&mut self, meta: &RunMeta, save: Option<&[u8]>) -> std::io::Result<()> {
        self.inner.save(meta, save)
    }
    fn remove(&mut self, key: &RunKey) -> std::io::Result<()> {
        self.inner.remove(key)
    }
    fn load_persistent(&self) -> std::io::Result<Option<Vec<u8>>> {
        self.inner.load_persistent()
    }
    fn save_persistent(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        *self.persistent_writes.lock().unwrap() += 1;
        self.inner.save_persistent(bytes)
    }
}

// @spec: runs-dir-store.file.persistent runs-persistent.write-order
#[test]
fn persistent_data_is_written_only_when_a_step_may_change_it() {
    let writes = Arc::new(Mutex::new(0));
    let mut f = fixture(CountingStore {
        inner: MemoryStore::with_group(group("g1")),
        persistent_writes: writes.clone(),
    });
    // The first pass marks the stop point as read; a second run passing the same stop changes nothing
    f.runs.start(id("t1"), Some("timer")).unwrap();
    assert_eq!(*writes.lock().unwrap(), 1);
    f.runs.start(id("t2"), Some("timer")).unwrap();
    assert_eq!(*writes.lock().unwrap(), 1);
    f.runs.start(id("a"), None).unwrap();
    f.runs.start(id("b"), None).unwrap();
    let after_start = *writes.lock().unwrap();
    // `finished` changes, and the lines after the wait are read for the first time
    f.runs.deliver("approved", "", None).unwrap();
    assert!(*writes.lock().unwrap() > after_start);
    let src = format!("{FLOW}\nlabel count {{\n    数 ${{finished}}\n}}\n");
    f.runs.set_program(program(&f.reg, &src));
    f.runs.start(id("d"), Some("count")).unwrap();
    assert_eq!(f.said.lock().unwrap().last().unwrap(), "数 2");
}

// @spec: runs-observer.step-aborted
#[test]
fn observer_step_aborted_fires_and_backwards_clock_clamps_wait() {
    #[derive(Default, Clone)]
    struct AbortObserver {
        aborted: Arc<Mutex<Vec<String>>>,
        waits: Arc<Mutex<Vec<Option<std::time::Duration>>>>,
    }
    impl yomi_runs::Observer for AbortObserver {
        fn step_started(&mut self, step: &yomi_runs::StepStart<'_>) {
            self.waits.lock().unwrap().push(step.waited);
        }
        fn step_aborted(&mut self, id: &RunId, err: &RunsError) {
            self.aborted.lock().unwrap().push(format!(
                "{}:{}",
                id.as_str(),
                matches!(err, RunsError::Vm(_))
            ));
        }
    }

    let f = fixture(MemoryStore::new().unwrap());
    let clock = f.clock.clone();
    let obs = AbortObserver::default();
    let mut runs = f.runs.with_observer(obs.clone());

    // Starting a missing label fails inside observed() and triggers step_aborted.
    let err = runs.start(id("bad"), Some("no_such_label")).unwrap_err();
    assert!(matches!(err, RunsError::Vm(_)), "{err:?}");
    assert_eq!(*obs.aborted.lock().unwrap(), ["bad:true"]);

    // Moving the clock backwards clamps waited duration to 0.
    runs.start(id("ok"), None).unwrap();
    clock.set(0);
    runs.deliver("approved", "yes", Some(&id("ok"))).unwrap();
    assert_eq!(
        obs.waits.lock().unwrap().last().copied(),
        Some(Some(std::time::Duration::ZERO))
    );
}

// @spec: runs-store.duplicate-index
#[test]
fn duplicate_index_unknown_run_and_multi_fiber_same_event_and_timer() {
    // Unknown run errors & pending() on ended run.
    let mut f = fixture(MemoryStore::new().unwrap());
    let missing = id("nope");
    assert!(matches!(
        f.runs.resume(&missing, FiberId::MAIN, Value::Unit),
        Err(RunsError::UnknownRun(_))
    ));
    assert!(matches!(
        f.runs.retry(&missing),
        Err(RunsError::UnknownRun(_))
    ));
    assert!(matches!(
        f.runs.revive(&missing),
        Err(RunsError::UnknownRun(_))
    ));
    assert!(matches!(
        f.runs.remove(&missing),
        Err(RunsError::UnknownRun(_))
    ));
    assert!(matches!(
        f.runs.pending(&missing),
        Err(RunsError::UnknownRun(_))
    ));

    // Duplicate RunId in store index is rejected by Runs::new.
    struct DupStore(MemoryStore);
    impl Store for DupStore {
        fn default_group(&self) -> &Group {
            self.0.default_group()
        }
        fn next_seq(&mut self, group: &Group) -> std::io::Result<u64> {
            self.0.next_seq(group)
        }
        fn list(&self) -> std::io::Result<Vec<RunMeta>> {
            let m1 = RunMeta::new(
                id("dup"),
                RunKey {
                    group: group("g1"),
                    seq: 1,
                },
                RunState::Ended,
                1,
            );
            let m2 = RunMeta::new(
                id("dup"),
                RunKey {
                    group: group("g1"),
                    seq: 2,
                },
                RunState::Ended,
                2,
            );
            Ok(vec![m1, m2])
        }
        fn load(&self, key: &RunKey) -> std::io::Result<Option<Vec<u8>>> {
            self.0.load(key)
        }
        fn save(&mut self, meta: &RunMeta, save: Option<&[u8]>) -> std::io::Result<()> {
            self.0.save(meta, save)
        }
        fn remove(&mut self, key: &RunKey) -> std::io::Result<()> {
            self.0.remove(key)
        }
        fn load_persistent(&self) -> std::io::Result<Option<Vec<u8>>> {
            self.0.load_persistent()
        }
        fn save_persistent(&mut self, bytes: &[u8]) -> std::io::Result<()> {
            self.0.save_persistent(bytes)
        }
    }
    let reg = registry();
    let prog = program(&reg, FLOW);
    let err = Runs::new(
        prog,
        reg,
        VmConfig::default(),
        DupStore(MemoryStore::with_group(group("g1"))),
        |_: &RunId, _: &Stop<'_>| Reply::Return(Value::Unit),
    )
    .err()
    .unwrap();
    assert!(matches!(err, RunsError::Index(_)), "{err:?}");

    // Two fibers waiting on the same event wake together on one deliver(), and two timers wake together on tick().
    let multi_src = r#"use std::event
use std::flow

label wait_ping(tag: str) -> str {
    let _ = @event::wait(["ping"], None)
    return tag
}

label start_ping {
    let a = spawn wait_ping("A")
    let b = spawn wait_ping("B")
    let _ = @event::wait(["ping"], None)
    let ra_opt = a.join()
    let rb_opt = b.join()
    let ra = ra_opt.unwrap_or("")
    let rb = rb_opt.unwrap_or("")
    結果 ${ra}${rb}
    return
}

label wait_timer(tag: str) -> str {
    @flow::wait(2.0)
    return tag
}

label start_timers {
    let a = spawn wait_timer("X")
    let b = spawn wait_timer("Y")
    @flow::wait(2.0)
    let ra_opt = a.join()
    let rb_opt = b.join()
    let ra = ra_opt.unwrap_or("")
    let rb = rb_opt.unwrap_or("")
    タイマー ${ra}${rb}
    return
}
"#;
    f.runs.set_program(program(&f.reg, multi_src));
    f.runs.start(id("p1"), Some("start_ping")).unwrap();
    let steps = f.runs.deliver("ping", "", Some(&id("p1"))).unwrap();
    assert_eq!(steps[0].state, RunState::Ended);
    assert_eq!(f.runs.pending(&id("p1")).unwrap(), None);
    assert!(f.said.lock().unwrap().iter().any(|s| s == "結果 AB"));

    f.runs.start(id("t1"), Some("start_timers")).unwrap();
    f.clock.advance(2_500);
    let steps = f.runs.tick().unwrap();
    assert_eq!(steps[0].state, RunState::Ended);
    assert!(f.said.lock().unwrap().iter().any(|s| s == "タイマー XY"));
}

#[test]
fn dir_store_remove_corruption_and_reopen_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    {
        let store = DirStore::open(dir.path()).unwrap();
        assert_eq!(store.path(), dir.path());
        let mut f = fixture(store);
        // Start a timer run, a failed run, and a removed run.
        f.runs.start(id("timer_run"), Some("timer")).unwrap();
        f.runs.start(id("gone"), Some("timer")).unwrap();
        f.runs.remove(&id("gone")).unwrap();
        // Trigger a persistent variable update via `approved` path.
        f.runs.start(id("done"), None).unwrap();
        f.runs.deliver("approved", "ok", Some(&id("done"))).unwrap();
    }

    // Stray .tmp file under runs/<group>/ must be ignored cleanly on reopen.
    let g = std::fs::read_to_string(dir.path().join("group")).unwrap();
    std::fs::write(
        dir.path().join(format!("runs/{g}/999.json.tmp")),
        b"partial",
    )
    .unwrap();

    // Reopen and verify timer_run & persistent data survived while `gone` stayed removed.
    {
        let f = fixture(DirStore::open(dir.path()).unwrap());
        assert!(f.runs.get(&id("gone")).is_none());
        assert!(matches!(
            f.runs.get(&id("timer_run")).unwrap().state,
            RunState::Waiting(ref w) if matches!(w.as_slice(), [FiberWait { wait: Wait::Timer { .. }, .. }])
        ));
    }

    // Corrupt JSON entry fails list() with InvalidData.
    let corrupt_dir = tempfile::tempdir().unwrap();
    let _ = DirStore::open(corrupt_dir.path()).unwrap();
    let g2 = std::fs::read_to_string(corrupt_dir.path().join("group")).unwrap();
    std::fs::create_dir_all(corrupt_dir.path().join(format!("runs/{g2}"))).unwrap();
    std::fs::write(
        corrupt_dir.path().join(format!("runs/{g2}/1.json")),
        b"{bad",
    )
    .unwrap();
    let store = DirStore::open(corrupt_dir.path()).unwrap();
    assert_eq!(
        store.list().unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );

    // Corrupt `group` file fails DirStore::open with InvalidData.
    let bad_group = tempfile::tempdir().unwrap();
    std::fs::write(bad_group.path().join("group"), "bad/group/name!").unwrap();
    assert_eq!(
        DirStore::open(bad_group.path()).unwrap_err().kind(),
        std::io::ErrorKind::InvalidData
    );
}

fn kinds(lines: &[String]) -> Vec<serde_json::Value> {
    lines
        .iter()
        .map(|l| {
            let mut v: serde_json::Value = serde_json::from_str(l).unwrap();
            let m = v.as_object_mut().unwrap();
            m.remove("at");
            v
        })
        .collect()
}

// @spec: runs.journal runs-dir-store.file.journal runs-store.journal
#[test]
fn journal_records_stops_answers_and_the_end() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    f.runs = f.runs.with_journal();
    f.runs.start(id("a"), Some("host")).unwrap();
    f.runs
        .resume(&id("a"), FiberId::MAIN, Value::Int(7))
        .unwrap();
    let lines = f.runs.journal(&id("a")).unwrap();
    assert_eq!(
        kinds(&lines),
        vec![
            serde_json::json!({"n": 1, "kind": "started", "label": "host"}),
            serde_json::json!({"n": 2, "kind": "stopped", "fiber": 0, "key": "main::host#call", "command": "api::call", "args": ["lookup"]}),
            serde_json::json!({"n": 3, "kind": "answered", "fiber": 0, "by": "resume", "value": 7}),
            serde_json::json!({"n": 4, "kind": "stopped", "fiber": 0, "key": null, "command": "ui::say", "args": ["答え 7"]}),
            serde_json::json!({"n": 5, "kind": "answered", "fiber": 0, "by": "handler", "value": null}),
            serde_json::json!({"n": 6, "kind": "ended"}),
        ]
    );
    let at: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(at["at"], 1_000_000);
}

// @spec: runs-store.journal
#[test]
fn no_journal_unless_asked() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    f.runs.start(id("a"), Some("host")).unwrap();
    assert!(f.runs.journal(&id("a")).unwrap().is_empty());
}

// @spec: runs-replay.result runs-replay.answers runs-replay.after-edit
#[test]
fn replay_matches_the_journal_and_finds_a_changed_script() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    f.runs = f.runs.with_journal();
    f.runs.start(id("a"), None).unwrap();
    f.clock.advance(10);
    f.runs.deliver("approved", "ok", Some(&id("a"))).unwrap();
    f.runs.start(id("b"), Some("host")).unwrap();
    assert!(f.runs.replay(&id("a")).unwrap().same);
    assert!(f.runs.replay(&id("b")).unwrap().same);

    f.runs.set_program(program(
        &f.reg,
        &FLOW.replace("結果 ${name}", "結末 ${name}"),
    ));
    let r = f.runs.replay(&id("a")).unwrap();
    assert!(!r.same);
    let expected: serde_json::Value = serde_json::from_str(r.expected.as_deref().unwrap()).unwrap();
    let actual: serde_json::Value = serde_json::from_str(r.actual.as_deref().unwrap()).unwrap();
    assert_eq!(expected["args"][0], "結果 approved ok");
    assert_eq!(actual["args"][0], "結末 approved ok");
    assert!(r.at.is_some());
    // The run still waiting is replayed up to its wait
    assert!(f.runs.replay(&id("b")).unwrap().same);
}

// @spec: runs.stop-index
#[test]
fn task_board_has_arguments_keys_and_fibers() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    f.runs = f.runs.with_journal();
    let step = f.runs.start(id("a"), Some("fibers")).unwrap();
    let RunState::Waiting(waits) = &step.state else {
        panic!("{:?}", step.state);
    };
    let host = waits
        .iter()
        .find(|w| matches!(w.wait, Wait::Host { .. }))
        .unwrap();
    assert_eq!(host.key.as_deref(), Some("main::fibers#call2"));
    assert!(
        matches!(&host.wait, Wait::Host { command, args } if command == "api::call" && args == r#"["lookup"]"#)
    );
    let fiber = host.fiber;
    f.runs.deliver("letter", "", None).unwrap();
    f.runs.resume(&id("a"), fiber, Value::Int(5)).unwrap();
    let step = f.runs.deliver("parcel", "", None).unwrap();
    assert_eq!(step[0].state, RunState::Ended);
    assert!(f.said.lock().unwrap().contains(&"合計 7".to_string()));
    assert!(f.runs.replay(&id("a")).unwrap().same);
}

// @spec: runs-handler.stop
#[test]
fn handler_sees_the_fiber() {
    let reg = registry();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    let handler = move |_: &RunId, stop: &Stop<'_>| {
        if stop.command == "api::call" {
            s.lock().unwrap().push(stop.fiber);
            return Reply::Suspend;
        }
        Reply::Return(Value::Unit)
    };
    let mut runs = Runs::new(
        program(&reg, FLOW),
        reg.clone(),
        VmConfig::default(),
        MemoryStore::with_group(group("g1")),
        handler,
    )
    .unwrap();
    let step = runs.start(id("a"), Some("fibers")).unwrap();
    let RunState::Waiting(waits) = &step.state else {
        panic!();
    };
    let host = waits
        .iter()
        .find(|w| matches!(w.wait, Wait::Host { .. }))
        .unwrap();
    assert_eq!(*seen.lock().unwrap(), vec![host.fiber]);
}

// @spec: runs-dir-store.journal-append
#[test]
fn dir_store_keeps_the_journal_after_the_end_and_drops_a_cut_line() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = fixture(DirStore::open(dir.path()).unwrap());
    f.runs = f.runs.with_journal();
    let step = f.runs.start(id("a"), Some("host")).unwrap();
    f.runs
        .resume(&id("a"), FiberId::MAIN, Value::Int(1))
        .unwrap();
    let path = dir
        .path()
        .join(format!("runs/{}/{}.journal", step.key.group, step.key.seq));
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.lines().count(), 6);
    std::fs::write(&path, format!("{text}{{\"n\":7,\"ki")).unwrap();
    assert_eq!(f.runs.journal(&id("a")).unwrap().len(), 6);
    f.runs.remove(&id("a")).unwrap();
    assert!(!path.exists());
}

#[test]
fn index_of_version_1_is_read_without_keys_and_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let store = DirStore::open_with_group(dir.path(), group("g1")).unwrap();
    std::fs::create_dir_all(dir.path().join("runs/g1")).unwrap();
    std::fs::write(
        dir.path().join("runs/g1/1.json"),
        r#"{"version":1,"id":"old","group":"g1","seq":1,"saved_at":5,"state":"waiting","wait":[{"fiber":0,"kind":"host","command":"api::call"}]}"#,
    )
    .unwrap();
    let metas = store.list().unwrap();
    assert_eq!(
        metas[0].state,
        RunState::Waiting(vec![on_main(Wait::Host {
            command: "api::call".into(),
            args: "[]".into(),
        })])
    );
}

// @spec: runs-handler.bad-reply
#[test]
fn a_reply_of_the_wrong_type_fails_the_run() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    *f.answer.lock().unwrap() = Some(Reply::Return(Value::Str("x".into())));
    let step = f.runs.start(id("a"), Some("host")).unwrap();
    assert!(
        matches!(step.state, RunState::Failed { .. }),
        "{:?}",
        step.state
    );
    assert!(f.said.lock().unwrap().is_empty());
}

// @spec: runs-memory-store.new
#[test]
fn a_memory_store_makes_its_group_at_random_or_takes_the_given_one() {
    let (a, b) = (MemoryStore::new().unwrap(), MemoryStore::new().unwrap());
    assert_ne!(a.default_group(), b.default_group());
    assert_eq!(
        MemoryStore::with_group(group("g1")).default_group(),
        &group("g1")
    );
}

// @spec: runs-dir-store.file.next-seq runs-dir-store.atomic-write runs-dir-store.list runs-index.unknown-keys
#[test]
fn a_dir_store_keeps_the_next_number_leaves_no_temporary_file_and_reads_only_its_indexes() {
    let dir = tempfile::tempdir().unwrap();
    let runs_dir = dir.path().join("runs/g");
    {
        let mut f = fixture(DirStore::open_with_group(dir.path(), group("g")).unwrap());
        assert!(!runs_dir.join("next_seq").exists());
        f.runs.start(id("a"), None).unwrap();
        f.runs.start(id("b"), None).unwrap();
        assert_eq!(
            std::fs::read_to_string(runs_dir.join("next_seq"))
                .unwrap()
                .trim(),
            "3"
        );
        let names: Vec<String> = std::fs::read_dir(&runs_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().all(|n| !n.ends_with(".tmp")), "{names:?}");
    }
    // A cut temporary file, a file of another name and an unknown key are passed over
    std::fs::write(runs_dir.join("9.json.tmp"), "{").unwrap();
    std::fs::write(runs_dir.join("notes.txt"), "memo").unwrap();
    let index = runs_dir.join("1.json");
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    json["added_later"] = serde_json::json!({"x": 1});
    std::fs::write(&index, serde_json::to_vec(&json).unwrap()).unwrap();
    let mut f = fixture(DirStore::open(dir.path()).unwrap());
    assert_eq!(f.runs.runs().count(), 2);
    assert_eq!(f.runs.deliver("approved", "", None).unwrap().len(), 2);
    assert_eq!(f.runs.start(id("c"), None).unwrap().key.seq, 3);
}

/// Records the order of the writes.
struct OrderStore {
    inner: MemoryStore,
    writes: Arc<Mutex<Vec<&'static str>>>,
    broken_persistent: Arc<Mutex<bool>>,
    fail_save: Arc<Mutex<bool>>,
}

impl Store for OrderStore {
    fn default_group(&self) -> &Group {
        self.inner.default_group()
    }
    fn next_seq(&mut self, group: &Group) -> std::io::Result<u64> {
        self.inner.next_seq(group)
    }
    fn list(&self) -> std::io::Result<Vec<RunMeta>> {
        self.inner.list()
    }
    fn load(&self, key: &RunKey) -> std::io::Result<Option<Vec<u8>>> {
        self.inner.load(key)
    }
    fn save(&mut self, meta: &RunMeta, save: Option<&[u8]>) -> std::io::Result<()> {
        if *self.fail_save.lock().unwrap() {
            return Err(std::io::Error::other("disk full"));
        }
        self.writes.lock().unwrap().push("save");
        self.inner.save(meta, save)
    }
    fn remove(&mut self, key: &RunKey) -> std::io::Result<()> {
        self.inner.remove(key)
    }
    fn load_persistent(&self) -> std::io::Result<Option<Vec<u8>>> {
        if *self.broken_persistent.lock().unwrap() {
            return Ok(Some(b"not persistent data".to_vec()));
        }
        self.inner.load_persistent()
    }
    fn save_persistent(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.writes.lock().unwrap().push("persistent");
        self.inner.save_persistent(bytes)
    }
    fn append_journal(&mut self, key: &RunKey, lines: &[String]) -> std::io::Result<()> {
        if *self.fail_save.lock().unwrap() {
            return Err(std::io::Error::other("disk full"));
        }
        self.writes.lock().unwrap().push("journal");
        self.inner.append_journal(key, lines)
    }
    fn load_journal(&self, key: &RunKey) -> std::io::Result<Option<String>> {
        self.inner.load_journal(key)
    }
}

// @spec: runs-persistent.write-order runs-persistent.load-failure runs-persistent.loaded-each-step
#[test]
fn persistent_data_is_written_after_the_save_and_a_broken_one_quarantines_the_run() {
    let writes = Arc::new(Mutex::new(Vec::new()));
    let broken = Arc::new(Mutex::new(false));
    let mut f = fixture(OrderStore {
        inner: MemoryStore::with_group(group("g1")),
        writes: writes.clone(),
        broken_persistent: broken.clone(),
        fail_save: Arc::default(),
    });
    f.runs.start(id("a"), None).unwrap();
    assert_eq!(*writes.lock().unwrap(), ["save", "persistent"]);
    // A run that fails writes back the values at the error
    let src = format!(
        "{FLOW}\nlabel boom {{\n    finished = finished + 10\n    let n = 1 / (finished - finished)\n    来ない ${{n}}\n}}\nlabel count {{\n    数 ${{finished}}\n}}\n"
    );
    f.runs.set_program(program(&f.reg, &src));
    let step = f.runs.start(id("x"), Some("boom")).unwrap();
    assert!(
        matches!(step.state, RunState::Failed { .. }),
        "{:?}",
        step.state
    );
    f.runs.start(id("c"), Some("count")).unwrap();
    assert_eq!(f.said.lock().unwrap().last().unwrap(), "数 10");
    // Unreadable persistent data: a run is quarantined, and a new run is not started
    *broken.lock().unwrap() = true;
    let steps = f.runs.deliver("approved", "", None).unwrap();
    assert!(
        matches!(steps[0].state, RunState::Quarantined { .. }),
        "{:?}",
        steps[0].state
    );
    assert!(matches!(f.runs.start(id("d"), None), Err(RunsError::Vm(_))));
    *broken.lock().unwrap() = false;
    assert!(matches!(
        f.runs.retry(&id("a")).unwrap().state,
        RunState::Waiting(_)
    ));
}

// @spec: runs-observer.step-kind runs-observer.read-only
#[test]
fn the_observer_is_told_the_kind_of_each_step_and_changes_nothing() {
    let go = |events: Option<Events>| {
        let f = fixture(MemoryStore::with_group(group("g1")));
        let said = f.said.clone();
        let clock = f.clock.clone();
        let mut runs = match events {
            Some(events) => f.runs.with_observer(Recorder {
                events,
                started: 0,
                fresh: false,
            }),
            None => f.runs,
        };
        let mut states = vec![runs.start(id("t"), Some("timer")).unwrap().state];
        clock.advance(2_000);
        states.push(runs.tick().unwrap()[0].state.clone());
        states.push(runs.start(id("h"), Some("host")).unwrap().state);
        states.push(
            runs.resume(&id("h"), FiberId::MAIN, Value::Str("x".into()))
                .unwrap()
                .state,
        );
        states.push(runs.revive(&id("h")).unwrap().state);
        states.push(
            runs.resume(&id("h"), FiberId::MAIN, Value::Int(2))
                .unwrap()
                .state,
        );
        states.push(runs.start(id("a"), None).unwrap().state);
        states.push(runs.deliver("approved", "", None).unwrap()[0].state.clone());
        let said = said.lock().unwrap().clone();
        (states, said)
    };
    let events = Events::default();
    assert_eq!(go(Some(events.clone())), go(None));
    let kinds: Vec<String> = events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e.starts_with("started"))
        .map(|e| e.split(' ').nth(3).unwrap().to_string())
        .collect();
    // `revive` moves no script, so the observer is not told
    assert_eq!(
        kinds,
        [
            "start", "tick", "start", "resume", "resume", "start", "deliver"
        ]
    );
}

// @spec: runs-crash.before-save runs-journal.when
#[test]
fn a_step_that_is_not_saved_leaves_the_store_as_it_was_and_the_event_is_delivered_again() {
    let fail = Arc::new(Mutex::new(false));
    let writes = Arc::new(Mutex::new(Vec::new()));
    let mut f = fixture(OrderStore {
        inner: MemoryStore::with_group(group("g1")),
        writes: writes.clone(),
        broken_persistent: Arc::default(),
        fail_save: fail.clone(),
    });
    f.runs = f.runs.with_journal();
    f.runs.start(id("a"), None).unwrap();
    // The lines of a step are written before its index
    assert_eq!(*writes.lock().unwrap(), ["journal", "save", "persistent"]);
    let before = f.runs.journal(&id("a")).unwrap();
    assert!(!before.is_empty());
    *fail.lock().unwrap() = true;
    assert!(f.runs.deliver("approved", "ok", None).is_err());
    // The handler ran once already; the store still has the wait and no line of the lost step
    assert_eq!(f.said.lock().unwrap().last().unwrap(), "結果 approved ok");
    assert_eq!(f.runs.journal(&id("a")).unwrap(), before);
    assert_eq!(f.runs.waiting_for("approved"), [&id("a")]);
    *fail.lock().unwrap() = false;
    let steps = f.runs.deliver("approved", "ok", None).unwrap();
    assert_eq!(steps[0].state, RunState::Ended);
    assert_eq!(
        f.said
            .lock()
            .unwrap()
            .iter()
            .filter(|s| *s == "結果 approved ok")
            .count(),
        2
    );
    assert!(f.runs.replay(&id("a")).unwrap().same);
}

// @spec: runs-replay.skipped-lines runs-replay.seed-and-persistent
#[test]
fn a_replay_passes_over_retries_and_revivals_and_does_not_read_the_stored_persistent_data() {
    let broken = Arc::new(Mutex::new(false));
    let mut f = fixture(OrderStore {
        inner: MemoryStore::with_group(group("g1")),
        writes: Arc::default(),
        broken_persistent: broken.clone(),
        fail_save: Arc::default(),
    });
    f.runs = f.runs.with_journal();
    let src = format!(
        "{FLOW}\nlabel count {{\n    数 ${{finished}}\n    @event::wait([\"go\"]) #go\n    後 ${{finished}}\n}}\n"
    );
    f.runs.set_program(program(&f.reg, &src));
    // Quarantined and retried
    f.runs.start(id("a"), None).unwrap();
    *broken.lock().unwrap() = true;
    f.runs.deliver("approved", "", None).unwrap();
    *broken.lock().unwrap() = false;
    f.runs.retry(&id("a")).unwrap();
    // Failed and revived
    f.runs.start(id("h"), Some("host")).unwrap();
    f.runs
        .resume(&id("h"), FiberId::MAIN, Value::Str("x".into()))
        .unwrap();
    f.runs.revive(&id("h")).unwrap();
    f.runs
        .resume(&id("h"), FiberId::MAIN, Value::Int(2))
        .unwrap();
    // `count` reads `finished` as 0; then the stored value changes
    f.runs.start(id("c"), Some("count")).unwrap();
    f.runs.deliver("approved", "", None).unwrap();
    f.runs.deliver("go", "", None).unwrap();
    assert_eq!(f.said.lock().unwrap().last().unwrap(), "後 1");
    for run in ["a", "h"] {
        let kinds = kinds(&f.runs.journal(&id(run)).unwrap());
        assert!(
            kinds
                .iter()
                .any(|k| k["kind"] == "retried" || k["kind"] == "revived"),
            "{kinds:?}"
        );
        let r = f.runs.replay(&id(run)).unwrap();
        assert!(
            r.same,
            "{run} {:?} {:?} {:?}\n{}",
            r.at,
            r.expected,
            r.actual,
            f.runs.journal(&id(run)).unwrap().join("\n")
        );
    }
    // The replay starts from the `VmConfig` (no persistent data), so the line after the wait differs
    let r = f.runs.replay(&id("c")).unwrap();
    assert!(!r.same);
    assert!(r.expected.unwrap().contains("後 1") && r.actual.unwrap().contains("後 0"));
}

// @spec: runs-quarantine.load-rules
#[test]
fn a_run_is_loaded_by_the_rules_of_the_config_given_to_runs() {
    let reg = registry();
    let old = "save var n: int = 1\nlabel start {\n    受付 #hello\n    @event::wait([\"go\"]) #wait\n    続き ${n} #next\n}\n";
    let new = old.replace("n: int = 1", "n: str = \"一\"");
    let state_after_edit = |cfg: VmConfig| {
        let mut runs = Runs::new(
            program(&reg, &format!("use std::event\n{old}")),
            reg.clone(),
            cfg,
            MemoryStore::with_group(group("g1")),
            |_: &RunId, _: &Stop<'_>| Reply::Return(Value::Unit),
        )
        .unwrap();
        runs.start(id("a"), None).unwrap();
        runs.set_program(program(&reg, &format!("use std::event\n{new}")));
        runs.deliver("go", "", None).unwrap()[0].state.clone()
    };
    assert!(matches!(
        state_after_edit(VmConfig::default()),
        RunState::Quarantined { .. }
    ));
    assert!(!matches!(
        state_after_edit(VmConfig::default().load_policy(yomi_core::LoadPolicy::Lenient)),
        RunState::Quarantined { .. }
    ));
}

// @spec: runs-step.by-registry-name
#[test]
fn waits_are_told_apart_by_the_names_in_the_registry() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let start = |name: &str| {
        let mut reg = Registry::new();
        reg.stop::<(f64,), ()>(name).unwrap();
        let reg = Arc::new(reg);
        let src = format!("label start {{\n    @{name}(1.5)\n}}\n");
        let s = seen.clone();
        let mut runs = Runs::new(
            program(&reg, &src),
            reg.clone(),
            VmConfig::default(),
            MemoryStore::with_group(group("g1")),
            move |_: &RunId, stop: &Stop<'_>| {
                s.lock().unwrap().push(stop.command.to_string());
                Reply::Suspend
            },
        )
        .unwrap()
        .clock(ManualClock::new(1_000));
        runs.start(id("a"), None).unwrap().state
    };
    // A command of another name goes to the handler, whatever it does
    assert!(matches!(
        start("timer::wait"),
        RunState::Waiting(w) if matches!(w.as_slice(), [FiberWait { wait: Wait::Host { .. }, .. }])
    ));
    assert_eq!(*seen.lock().unwrap(), ["timer::wait"]);
    // The name `flow::wait` is the wait for time, also when the host registered it
    let state = start("flow::wait");
    assert!(
        matches!(&state, RunState::Waiting(w) if !matches!(w.as_slice(), [FiberWait { wait: Wait::Host { .. }, .. }])),
        "{state:?}"
    );
    assert_eq!(seen.lock().unwrap().len(), 1);
}
