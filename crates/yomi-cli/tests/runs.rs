//! Checks `yomi runs` (`spec/host/06-cli/32-runs.md`) with the game production flow of `examples/game_dev`.

#![cfg(feature = "runs")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn example(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/game_dev")
        .join(name)
}

fn yomi(store: &Path, args: &[&str]) -> Output {
    let script = example("game_dev.script.yomi");
    let decls = example("game_dev.decls.json");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_yomi"));
    cmd.env("YOMI_CLI_LANG", "en").arg("runs").arg(args[0]);
    cmd.arg("--script")
        .arg(&script)
        .arg("--decls")
        .arg(&decls)
        .arg("--store")
        .arg(store);
    cmd.args(&args[1..]).output().unwrap()
}

fn ok(out: &Output) -> String {
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone()).unwrap()
}

fn json(out: &Output) -> Value {
    serde_json::from_str(&ok(out)).unwrap()
}

const REPORT: &str = r#"{"done": true, "summary": "ok", "artifacts": ["out/a"]}"#;

// @spec: cli-runs.journal cli-runs.advance.waits cli-runs.advance.events cli-runs.output.list cli-runs.answer.fiber runs-answer.type-checked
#[test]
fn a_flow_goes_from_the_task_board_to_the_release_and_replays() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("data");
    let started = json(&yomi(&store, &["start", "--id", "game-1", "--json"]));
    let wait = &started["steps"][0]["run"]["wait"][0];
    assert_eq!(wait["command"], "agent::task", "{started}");
    assert_eq!(wait["args"][0], "Planner");
    assert_eq!(wait["key"], "game_dev::start#draft_plan");

    ok(&yomi(&store, &["answer", "game-1", REPORT]));
    let delivered = json(&yomi(&store, &["deliver", "approve", "--json"]));
    let waits = delivered["steps"][0]["run"]["wait"]
        .as_array()
        .unwrap()
        .clone();
    let roles: Vec<&str> = waits
        .iter()
        .map(|w| w["args"][0].as_str().unwrap())
        .collect();
    assert_eq!(roles, ["Artist", "Sound", "Programmer"]);

    // More than one flow waits, so the flow must be chosen
    let out = yomi(&store, &["answer", "game-1", REPORT]);
    assert_eq!(out.status.code(), Some(2));
    for w in &waits {
        let fiber = w["fiber"].to_string();
        ok(&yomi(
            &store,
            &["answer", "game-1", REPORT, "--fiber", &fiber],
        ));
    }
    let listed = json(&yomi(&store, &["list", "--command", "ci::check", "--json"]));
    assert!(listed.as_array().unwrap().is_empty(), "{listed}");
    ok(&yomi(&store, &["answer", "game-1", REPORT]));
    let listed = json(&yomi(&store, &["list", "--command", "ci::check", "--json"]));
    assert_eq!(listed[0]["wait"][0]["args"][0], "out/a");
    ok(&yomi(
        &store,
        &["answer", "game-1", r#"{"passed": true, "log": ""}"#],
    ));
    ok(&yomi(&store, &["answer", "game-1", REPORT]));
    let listed = json(&yomi(
        &store,
        &["list", "--command", "judge::triage", "--json"],
    ));
    assert_eq!(listed[0]["wait"][0]["args"][0], "ok", "{listed}");
    // The confidence has a range in the declaration file: an answer out of it is refused and the run still waits
    let out = yomi(
        &store,
        &[
            "answer",
            "game-1",
            r#"{"severity": "Fine", "confidence": 150, "reason": "?"}"#,
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    let listed = json(&yomi(
        &store,
        &["list", "--command", "judge::triage", "--json"],
    ));
    assert_eq!(listed[0]["state"], "waiting", "{listed}");
    ok(&yomi(
        &store,
        &[
            "answer",
            "game-1",
            r#"{"severity": "Fine", "confidence": 90, "reason": "問題なし"}"#,
        ],
    ));
    let text = ok(&yomi(&store, &["deliver", "approve"]));
    assert!(text.contains("emit released out/a"), "{text}");
    assert!(text.contains("game-1") && text.contains("ended"), "{text}");

    let log = ok(&yomi(&store, &["log", "game-1", "--json"]));
    let kinds: Vec<String> = log
        .lines()
        .map(|l| {
            serde_json::from_str::<Value>(l).unwrap()["kind"]
                .as_str()
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(kinds.first().map(String::as_str), Some("started"));
    assert_eq!(kinds.last().map(String::as_str), Some("ended"));
    let replay = json(&yomi(&store, &["replay", "game-1", "--json"]));
    assert_eq!(replay["same"], true, "{replay}");
}

// @spec: cli-runs.failed-exit
#[test]
fn errors_are_argument_errors() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("data");
    assert_eq!(yomi(&store, &["show", "nobody"]).status.code(), Some(2));
    ok(&yomi(&store, &["start", "--id", "a"]));
    assert_eq!(yomi(&store, &["start", "--id", "a"]).status.code(), Some(2));
    let bad = yomi(&store, &["answer", "a", "42"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("cannot read 42"));
    assert_eq!(
        yomi(&store, &["deliver", "approve", "--to", "a"])
            .status
            .code(),
        Some(2)
    );
}

// @spec: project-file.runs-store
#[test]
fn the_store_comes_from_the_project_file() {
    let dir = tempfile::tempdir().unwrap();
    for f in ["game_dev.script.yomi", "game_dev.decls.json"] {
        std::fs::copy(example(f), dir.path().join(f)).unwrap();
    }
    std::fs::write(
        dir.path().join("yomi.toml"),
        "[project]\nname = \"studio\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"game_dev.script.yomi\"\n\n[host]\ndecls = \"game_dev.decls.json\"\n\n[runs]\nstore = \"runs-data\"\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .current_dir(dir.path())
        .args(["runs", "start", "--id", "x"])
        .output()
        .unwrap();
    ok(&out);
    assert!(dir.path().join("runs-data/group").exists());
}

// @spec: cli-runs.answer.value runs-answer.type-checked
#[test]
fn an_answer_that_cannot_be_read_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("data");
    ok(&yomi(&store, &["start", "--id", "game-1"]));
    let out = yomi(&store, &["answer", "game-1", r#"{"done": true}"#]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("as the return value of agent::task: ") && err.contains("summary"),
        "{err}"
    );
}

const GREETING: &str = "use std::event\n\nlabel start {\n    はじめます\n    村人「こんにちは」\n    @event::wait([\"go\"])\n    おわり\n    end\n}\n";

fn runs(dir: &Path, script: &str, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_yomi"));
    cmd.env("YOMI_CLI_LANG", "en")
        .current_dir(dir)
        .arg("runs")
        .arg(args[0])
        .args(["--script", script, "--store", "store"]);
    cmd.args(&args[1..]).output().unwrap()
}

// @spec: cli-runs.advance.unit-stops cli-runs.output.advance cli-runs.output.show cli-runs.compile cli-runs.lock
#[test]
fn lines_are_printed_while_a_run_advances_and_the_store_is_locked_for_each_call() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.script.yomi"), GREETING).unwrap();
    let started = ok(&runs(dir.path(), "a.script.yomi", &["start", "--id", "r1"]));
    let mut lines = started.lines();
    assert_eq!(lines.next(), Some("はじめます"));
    assert_eq!(lines.next(), Some("村人「こんにちは」"));
    let state = lines.next().unwrap();
    assert!(
        state.starts_with("r1 ") && state.ends_with("/1 waiting [0] event::wait(go)"),
        "{state}"
    );
    assert_eq!(lines.next(), None);
    assert_eq!(
        ok(&runs(dir.path(), "a.script.yomi", &["list"])),
        format!("{state}\n")
    );

    // With --json the lines are only in the journal
    let second = ok(&runs(
        dir.path(),
        "a.script.yomi",
        &["start", "--id", "r2", "--json"],
    ));
    assert_eq!(second.lines().count(), 1, "{second}");
    let step = &serde_json::from_str::<Value>(&second).unwrap()["steps"][0];
    assert_eq!(step["emitted"], serde_json::json!([]));
    assert_eq!(step["run"]["id"], "r2");
    assert_eq!(step["run"]["state"], "waiting");
    assert!(step["run"].get("saved_at").is_none(), "{step}");

    let shown = ok(&runs(dir.path(), "a.script.yomi", &["show", "r1"]));
    assert_eq!(
        shown,
        format!(
            "{}\n  [0] event::wait(go)\n",
            state.trim_end_matches(" [0] event::wait(go)")
        )
    );
    let shown = json(&runs(
        dir.path(),
        "a.script.yomi",
        &["show", "r1", "--json"],
    ));
    assert_eq!(shown["run"]["id"], "r1");
    assert!(shown["run"]["saved_at"].is_number(), "{shown}");
    assert_eq!(shown["waits"], shown["run"]["wait"]);
    assert_eq!(shown["waits"][0]["names"], serde_json::json!(["go"]));

    // A script that does not compile changes nothing
    std::fs::write(
        dir.path().join("bad.yomi"),
        "label start {\n    let x: int = \"a\"\n    end\n}\n",
    )
    .unwrap();
    let out = runs(dir.path(), "bad.yomi", &["deliver", "go"]);
    assert_eq!(out.status.code(), Some(1));
    std::fs::remove_file(dir.path().join("bad.yomi")).unwrap();

    // Another process holds the lock: nothing is done
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(dir.path().join("store/lock"))
        .unwrap();
    lock.lock().unwrap();
    let out = runs(dir.path(), "a.script.yomi", &["deliver", "go"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    lock.unlock().unwrap();

    let delivered = ok(&runs(dir.path(), "a.script.yomi", &["deliver", "go"]));
    let lines: Vec<&str> = delivered.lines().collect();
    assert_eq!(lines.len(), 4, "{delivered}");
    assert_eq!(lines[0], "おわり");
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("r1 ") && l.ends_with("/1 ended"))
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("r2 ") && l.ends_with("/2 ended"))
    );
}
