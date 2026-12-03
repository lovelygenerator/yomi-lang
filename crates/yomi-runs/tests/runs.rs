//! Tests of `Runs` against the rules of `spec/host/12-runs.md`.

use std::sync::{Arc, Mutex};

use yomi_core::{Program, Registry, Sugar, Value, VmConfig, compile};
use yomi_runs::{
    DirStore, Group, ManualClock, MemoryStore, Reply, RunId, RunKey, RunState, Runs, RunsError,
    Store, Wait,
};

const FLOW: &str = r#"import std::event
import std::flow

persistent var finished: int = 0

label start {
    受付 #hello
    let r = @event.wait(["approved", "rejected"], Some(60.0)) #wait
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
    @flow.wait(1.5)
    鳴った
}

label host {
    let v = @api.call("lookup") #call
    答え ${v}
}
"#;

fn registry() -> Arc<Registry> {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui.say").unwrap();
    reg.stop::<(String,), i64>("api.call").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    reg.bind(Sugar::Plain, "ui.say").unwrap();
    Arc::new(reg)
}

fn program(reg: &Registry, source: &str) -> Arc<Program> {
    Arc::new(compile(source, "main", reg).unwrap())
}

type Said = Arc<Mutex<Vec<String>>>;

/// A handler that records `ui.say`, answers `api.call` with what `answer` holds (or suspends when it holds `None`).
type BoxedHandler = Box<dyn FnMut(&RunId, &str, &[Value], Option<&str>) -> Reply + Send>;

fn handler(said: Said, answer: Arc<Mutex<Option<Reply>>>) -> BoxedHandler {
    Box::new(
        move |_: &RunId, command: &str, args: &[Value], _: Option<&str>| match command {
            "ui.say" => {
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
    assert_eq!(pending.command, "event.wait");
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
    let src = "import std::event\nlabel start {\n    let r = @event.wait([\"x\"], Some(0.0))\n}\n";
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
            command: "api.call".into()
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
            command: "api.call".into()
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
            command: "api.call".into()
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
            command: "api.call".into()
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
