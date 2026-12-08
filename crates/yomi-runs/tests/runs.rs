//! Tests of `Runs` against the rules of `spec/host/12-runs.md`.

use std::sync::{Arc, Mutex};

use yomi_core::{Program, Registry, Sugar, Value, Vm, VmConfig, Yield};
use yomi_runs::{
    DirStore, Group, ManualClock, MemoryStore, Reply, RunId, RunKey, RunMeta, RunState, Runs,
    RunsError, Store, Wait,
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
type BoxedHandler = Box<dyn FnMut(&RunId, &str, &[Value], Option<&str>) -> Reply + Send>;

fn handler(said: Said, answer: Arc<Mutex<Option<Reply>>>) -> BoxedHandler {
    Box::new(
        move |_: &RunId, command: &str, args: &[Value], _: Option<&str>| match command {
            "ui::say" => {
                if let Some(Value::Str(s)) = args.first() {
                    said.lock().unwrap().push(s.to_string());
                }
                Reply::Return(Value::Unit)
            }
            _ => answer.lock().unwrap().clone().unwrap_or(Reply::Suspend),
        },
    )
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
        RunState::Waiting(Wait::Event {
            names: vec!["approved".into(), "rejected".into()],
            deadline: Some(1_000_000 + 60_000),
        })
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
        |_: &RunId, _: &str, _: &[Value], _: Option<&str>| Reply::Return(Value::Unit),
    )
    .unwrap()
    .clock(clock);
    let step = runs.start(id("a"), None).unwrap();
    assert!(matches!(
        step.state,
        RunState::Waiting(Wait::Event {
            deadline: Some(5),
            ..
        })
    ));
    assert_eq!(runs.tick().unwrap()[0].state, RunState::Ended);
}

#[test]
fn host_command_suspends_and_resumes() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    let step = f.runs.start(id("a"), Some("host")).unwrap();
    assert_eq!(
        step.state,
        RunState::Waiting(Wait::Host {
            command: "api::call".into()
        })
    );
    let pending = f.runs.pending(&id("a")).unwrap().unwrap();
    assert_eq!(pending.args, vec![Value::Str("lookup".into())]);
    assert!(matches!(
        f.runs.deliver("x", "", Some(&id("a"))),
        Err(RunsError::NotWaiting(_))
    ));
    let step = f.runs.resume(&id("a"), Value::Int(7)).unwrap();
    assert_eq!(step.state, RunState::Ended);
    assert_eq!(*f.said.lock().unwrap(), ["答え 7"]);
    assert!(matches!(
        f.runs.resume(&id("a"), Value::Int(1)),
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

#[test]
fn failed_run_keeps_its_save_and_revives() {
    let mut f = fixture(MemoryStore::with_group(group("g1")));
    f.runs.start(id("a"), Some("host")).unwrap();
    // A return value of the wrong type is a runtime error of `resume`.
    let step = f.runs.resume(&id("a"), Value::Str("x".into())).unwrap();
    let RunState::Failed { wait, .. } = &step.state else {
        panic!("{:?}", step.state);
    };
    assert_eq!(
        *wait,
        Some(Wait::Host {
            command: "api::call".into()
        })
    );
    assert!(f.runs.store().load(&step.key).unwrap().is_some());
    assert!(matches!(
        f.runs.resume(&id("a"), Value::Int(1)),
        Err(RunsError::NotWaiting(_))
    ));
    let step = f.runs.revive(&id("a")).unwrap();
    assert_eq!(
        step.state,
        RunState::Waiting(Wait::Host {
            command: "api::call".into()
        })
    );
    assert_eq!(
        f.runs.resume(&id("a"), Value::Int(1)).unwrap().state,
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
    assert_eq!(json["version"], 1);
    assert_eq!(json["id"], "Req/1");
    assert_eq!(json["group"], "node-a");
    assert_eq!(json["seq"], 1);
    assert_eq!(json["state"], "waiting");
    assert_eq!(json["wait"]["kind"], "event");
    assert_eq!(json["wait"]["names"][1], "rejected");
    assert_eq!(json["wait"]["deadline"], 1_060_000);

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
        |_: &RunId, _: &str, _: &[Value], _: Option<&str>| Reply::Suspend,
    );
    assert!(matches!(r, Err(RunsError::Index(_))));
}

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
        RunState::Waiting(Wait::Event { deadline: Some(d), .. }) if *d == 1_000_000 + 5_000 + 60_000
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
        f.runs.resume(&id("a"), Value::Int(1)).unwrap().state,
        RunState::Quarantined { .. }
    ));

    std::fs::write(&path, &good).unwrap();
    let step = f.runs.retry(&id("a")).unwrap();
    assert_eq!(
        step.state,
        RunState::Waiting(Wait::Host {
            command: "api::call".into()
        })
    );
    assert_eq!(
        f.runs.resume(&id("a"), Value::Int(7)).unwrap().state,
        RunState::Ended
    );
    assert_eq!(*f.said.lock().unwrap(), ["答え 7"]);
}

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
    let state = RunState::Waiting(Wait::Timer {
        deadline: 1_001_500,
    });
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
    runs.resume(&id("b"), Value::Int(7)).unwrap();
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
    runs.resume(&id("b"), Value::Int(1)).unwrap();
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
