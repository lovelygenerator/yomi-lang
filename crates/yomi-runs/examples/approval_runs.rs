//! Many approval flows (`examples/approval/approval.script.yomi`) kept in a directory with `yomi-runs`: each request is a run
//! that sleeps in the store until its approval arrives or its time limit passes.
//!
//! `cargo run -p yomi-runs --example approval_runs`

use std::path::Path;
use std::sync::Arc;

use yomi_core::{CompileOptions, Registry, Source, Sugar, Value, VmConfig, compile};
use yomi_runs::{DirStore, ManualClock, Reply, RunId, Runs};

type Handler = fn(&RunId, &str, &[Value], Option<&str>) -> Reply;

/// Answers the commands other than `event::wait` and `flow::wait`. Here it prints the lines.
fn handler(run: &RunId, command: &str, args: &[Value], _: Option<&str>) -> Reply {
    match (command, args.first()) {
        ("ui::say", Some(Value::Str(text))) => {
            println!("[{run}] {text}");
            Reply::Return(Value::Unit)
        }
        _ => Reply::Fail(format!("unknown command {command}")),
    }
}

/// Opens the runs kept in `dir`. A process that starts later opens the same directory and goes on.
fn open(
    source: &str,
    dir: &Path,
    clock: &ManualClock,
) -> Result<Runs<DirStore, Handler>, Box<dyn std::error::Error>> {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say")?;
    yomi_std::register_all(&mut reg)?;
    reg.bind(Sugar::Plain, "ui::say")?;
    // `approval.script.yomi` is a script file (plain lines)
    let (program, _warnings) = compile(
        &[Source::script("approval", source)],
        &reg,
        &CompileOptions::default(),
    )
    .map_err(|d| format!("{d:?}"))?;
    let program = Arc::new(program);
    let store = DirStore::open(dir)?;
    let runs = Runs::new(
        program,
        Arc::new(reg),
        VmConfig::default(),
        store,
        handler as Handler,
    )?;
    Ok(runs.clock(clock.clone()))
}

/// Runs three requests. Returns the final state of each run.
pub fn run(source: &str, dir: &Path) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let clock = ManualClock::new(0);
    let mut runs = open(source, dir, &clock)?;
    // Each request is a run. It saves itself in the directory at every wait.
    for (name, amount) in [("req-1", 8_000), ("req-2", 120_000), ("req-3", 600_000)] {
        let id = RunId::new(name)?;
        runs.start(id.clone(), None)?;
        runs.deliver("submitted", &format!(r#"{{"amount":{amount}}}"#), Some(&id))?;
    }
    println!("waiting for approval: {:?}", runs.waiting_for("approved"));

    // ... the process may exit here. Later, another process opens the same directory.
    drop(runs);
    let mut runs = open(source, dir, &clock)?;
    // The approval for one request arrives. The other one passes its time limit.
    runs.deliver("approved", "{}", Some(&RunId::new("req-2")?))?;
    if let Some(deadline) = runs.next_deadline() {
        clock.set(deadline);
    }
    runs.tick()?;
    Ok(runs
        .runs()
        .map(|m| format!("{}: {:?}", m.id, m.state))
        .collect())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/approval/approval.script.yomi");
    let source = std::fs::read_to_string(path)?;
    let dir = std::env::temp_dir().join(format!("yomi-runs-approval-{}", std::process::id()));
    let states = run(&source, &dir);
    std::fs::remove_dir_all(&dir)?;
    for state in states? {
        println!("{state}");
    }
    Ok(())
}
