//! Checks `yomi model`, `yomi diagram` and the chart outputs of `yomi verify` (`spec/host/06-cli/30-model.md`,
//! `31-diagram.md` and `27-verify.md`).

#[path = "common/scratch.rs"]
mod scratch;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;

fn approval() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/approval/approval.script.yomi")
}

fn yomi(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .args(args)
        .output()
        .unwrap()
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

// @spec: cli-model.output model.version model.start model.modules model.labels model.transitions model.variables model.access model.contracts model.names
#[test]
fn the_model_lists_labels_stops_variables_and_contract_rules() {
    let out = yomi(&["model".as_ref(), approval().as_os_str()]);
    let model: Value = serde_json::from_str(&ok(&out)).unwrap();
    assert_eq!(model["version"], 1);
    let start = &model["labels"][0];
    assert_eq!(start["name"], "approval::start", "{model}");
    assert!(
        start["stops"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "approval::start#wait_submit" && s["command"] == "event::wait"),
        "{start}"
    );
    assert!(
        model["access"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["label"] == "approval::review"
                && a["variable"] == "approval::amount"
                && a["mode"] == "write"),
        "{model}"
    );
    assert_eq!(model["start"], "approval::start");
    assert_eq!(model["modules"][0]["name"], "approval");
    assert!(
        model["modules"][0]["file"]
            .as_str()
            .unwrap()
            .ends_with("approval.script.yomi")
    );
    assert_eq!(start["module"], "approval");
    assert_eq!(start["params"], serde_json::json!([]));
    let jump = &model["transitions"][0];
    assert_eq!(
        (&jump["from"], &jump["to"], &jump["kind"]),
        (
            &Value::from("approval::start"),
            &Value::from("approval::review"),
            &Value::from("jump")
        )
    );
    let limit = &model["variables"][0];
    assert_eq!(limit["name"], "approval::auto_limit");
    assert_eq!(
        (&limit["kind"], &limit["type"]),
        (&Value::from("save"), &Value::from("int"))
    );
    let rules = model["contracts"][0]["rules"].as_array().unwrap();
    assert!(
        rules
            .iter()
            .any(|r| r["kind"] == "invariant" && r["targets"][0] == "approval::amount"),
        "{model}"
    );
}

// @spec: cli-diagram.layout diagram-api.chart diagram-api.path-chart diagram-api.states-chart
#[test]
fn diagrams_are_drawn_from_the_model_and_from_the_results_of_verify() {
    let dir = scratch::scratch("diagram");
    let report = dir.join("report.json");
    let out = yomi(&[
        "verify".as_ref(),
        approval().as_os_str(),
        "--json".as_ref(),
        "--graph".as_ref(),
    ]);
    let text = ok(&out);
    let doc: Value = serde_json::from_str(&text).unwrap();
    let path = doc["reached"][0]["path"].as_array().unwrap();
    assert_eq!(path[0]["at"], "approval::start#idle", "{doc}");
    assert!(path.last().unwrap()["answer"].is_null(), "{doc}");
    assert!(doc["coverage"]["unreached_stops"].is_array(), "{doc}");
    let graph = &doc["graphs"][0];
    assert!(graph["states"].as_array().unwrap().len() > 2, "{doc}");
    assert!(!graph["edges"].as_array().unwrap().is_empty(), "{doc}");
    std::fs::write(&report, text).unwrap();

    let labels = ok(&yomi(&[
        "diagram".as_ref(),
        "labels".as_ref(),
        approval().as_os_str(),
    ]));
    assert!(labels.contains("review"), "{labels}");
    let svg = dir.join("coverage.svg");
    ok(&yomi(&[
        "diagram".as_ref(),
        "coverage".as_ref(),
        approval().as_os_str(),
        "--report".as_ref(),
        report.as_os_str(),
        "--out".as_ref(),
        svg.as_os_str(),
    ]));
    assert!(std::fs::read_to_string(&svg).unwrap().starts_with("<svg"));
    for kind in ["path", "states"] {
        let chart = ok(&yomi(&[
            "diagram".as_ref(),
            kind.as_ref(),
            "--report".as_ref(),
            report.as_os_str(),
        ]));
        assert!(!chart.trim().is_empty(), "{kind}");
    }
    let missing = yomi(&["diagram".as_ref(), "path".as_ref()]);
    assert_eq!(missing.status.code(), Some(2));
    let none = yomi(&[
        "diagram".as_ref(),
        "path".as_ref(),
        "--report".as_ref(),
        report.as_os_str(),
        "--nth".as_ref(),
        "99".as_ref(),
    ]);
    assert_eq!(none.status.code(), Some(1));
}

// @spec: cli-verify.html.single-document
#[test]
fn verify_writes_an_html_report_with_the_charts() {
    let dir = scratch::scratch("verify-html");
    let html = dir.join("report.html");
    ok(&yomi(&[
        "verify".as_ref(),
        approval().as_os_str(),
        "--html".as_ref(),
        html.as_os_str(),
    ]));
    let page = std::fs::read_to_string(&html).unwrap();
    assert!(
        page.starts_with("<!DOCTYPE html>"),
        "{}",
        &page[..100.min(page.len())]
    );
    assert!(page.matches("<svg").count() >= 2);
}

// @spec: cli-diagram.errors
#[test]
fn a_json_that_is_not_results_is_refused() {
    let dir = scratch::scratch("diagram-not-verify");
    let report = dir.join("other.json");
    std::fs::write(&report, r#"{"paths": 1, "states": 3}"#).unwrap();
    let out = yomi(&[
        "diagram".as_ref(),
        "coverage".as_ref(),
        approval().as_os_str(),
        "--report".as_ref(),
        report.as_os_str(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("they are not the results of yomi verify, yomi test or yomi compat"),
        "{err}"
    );
}

/// Two modules with a `start` label; the entry is the later one in path order.
fn two_starts(dir: &Path) -> PathBuf {
    std::fs::write(
        dir.join("aaa.script.yomi"),
        "pub label start {\n  \"help\"\n}\n",
    )
    .unwrap();
    let entry = dir.join("game.script.yomi");
    std::fs::write(
        &entry,
        "use aaa\n\nlabel start {\n  \"hello\"\n  call aaa::start()\n}\n\nlabel lost {\n  \"nobody\"\n}\n",
    )
    .unwrap();
    entry
}

// @spec: cli-model.compile
#[test]
fn the_model_starts_from_the_entry_file() {
    let dir = scratch::scratch("model-start");
    let entry = two_starts(&dir);
    let model: Value =
        serde_json::from_str(&ok(&yomi(&["model".as_ref(), entry.as_os_str()]))).unwrap();
    assert_eq!(model["labels"][0]["name"], "aaa::start", "{model}");
    assert_eq!(model["start"], "game::start", "{model}");
}

#[test]
fn a_rule_without_a_path_is_drawn_without_stops() {
    let dir = scratch::scratch("diagram-no-path");
    let entry = two_starts(&dir);
    std::fs::write(
        dir.join("game.contract.yomi"),
        "contract game for game {\n  reach lost\n}\n",
    )
    .unwrap();
    let out = yomi(&["verify".as_ref(), entry.as_os_str(), "--json".as_ref()]);
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(doc["violations"][0]["outcome"], "unreachable", "{doc}");
    assert_eq!(doc["violations"][0]["path"], serde_json::json!([]), "{doc}");
    let report = dir.join("report.json");
    std::fs::write(&report, &out.stdout).unwrap();
    let chart = ok(&yomi(&[
        "diagram".as_ref(),
        "path".as_ref(),
        "--report".as_ref(),
        report.as_os_str(),
    ]));
    assert!(chart.contains("outcome: unreachable"), "{chart}");
    assert!(!chart.contains("1. "), "{chart}");
}

#[test]
fn an_empty_answer_is_shown_in_the_charts() {
    let dir = scratch::scratch("diagram-empty-answer");
    let report = dir.join("report.json");
    let text = ok(&yomi(&[
        "verify".as_ref(),
        approval().as_os_str(),
        "--json".as_ref(),
        "--graph".as_ref(),
    ]));
    std::fs::write(&report, text).unwrap();
    for (kind, nth) in [("path", "2"), ("states", "0")] {
        let chart = ok(&yomi(&[
            "diagram".as_ref(),
            kind.as_ref(),
            "--report".as_ref(),
            report.as_os_str(),
            "--nth".as_ref(),
            nth.as_ref(),
        ]));
        assert!(chart.contains("(empty line)"), "{kind}: {chart}");
    }
    let shown = ok(&yomi(&["verify".as_ref(), approval().as_os_str()]));
    assert!(shown.contains(", (empty line))"), "{shown}");
}

/// A script with a failing test, an error path, a dead end and a label nothing reaches.
const DOOR: &str = r##"use std::input

label start {
    let n = @input::integer("which door?", 1, 0, 2)
    if n == 0 {
        let gold = 10 / n
    } else if n == 1 {
        call trap()
    }
}

label trap {
    loop {
        @input::confirm("wait?")
    }
}

label secret {
    @input::confirm("found?")
}

#[test]
fn doors_are_three() {
    assert(2 == 3)
}
"##;

// @spec: cli-test.json.graph cli-diagram.nth
#[test]
fn the_results_of_test_are_drawn() {
    let dir = scratch::scratch("model_test_results");
    let script = dir.join("main.yomi");
    std::fs::write(&script, DOOR).unwrap();
    let html = dir.join("report.html");
    let out = yomi(&[
        "test".as_ref(),
        script.as_os_str(),
        "--json".as_ref(),
        "--graph".as_ref(),
        "--html".as_ref(),
        html.as_os_str(),
    ]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        doc["errors"][0]["path"][1],
        serde_json::json!({ "at": "main::start", "answer": null }),
        "{doc}"
    );
    assert_eq!(
        doc["dead_ends"][0]["path"][1]["at"], doc["dead_ends"][0]["at"],
        "{doc}"
    );
    assert_eq!(doc["paths"][0]["path"][1]["at"], "", "{doc}");
    assert!(!doc["graphs"][0]["states"].as_array().unwrap().is_empty());
    let page = std::fs::read_to_string(&html).unwrap();
    for part in [
        "<title>yomi test</title>",
        "main::doors_are_three",
        "assertion_failed",
        "<h2>coverage</h2>",
        "<h2>error: division_by_zero</h2>",
        "<h2>dead end: main::trap",
        "<h2>paths</h2>",
        "<h2>states (seed 0)</h2>",
    ] {
        assert!(page.contains(part), "{part}\n{page}");
    }

    let report = dir.join("report.json");
    std::fs::write(&report, &out.stdout).unwrap();
    let draw = |args: &[&std::ffi::OsStr]| {
        let mut all: Vec<&std::ffi::OsStr> = vec!["diagram".as_ref()];
        all.extend(args);
        all.extend(["--report".as_ref(), report.as_os_str()]);
        ok(&yomi(&all))
    };
    assert!(draw(&["path".as_ref()]).contains("division_by_zero"));
    assert!(draw(&["path".as_ref(), "--nth".as_ref(), "1".as_ref()]).contains("dead end"));
    assert!(draw(&["states".as_ref()]).contains("states (seed 0)"));
    assert!(draw(&["coverage".as_ref(), script.as_os_str()]).contains("secret"));
}

// @spec: cli-test.no-entry
#[test]
fn a_test_without_an_entry_file_reports_its_unit_tests_and_has_no_coverage() {
    let dir = scratch::scratch("model_test_skipped");
    std::fs::write(
        dir.join("yomi.toml"),
        "[project]\nname = \"rules\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let script = dir.join("rules.yomi");
    std::fs::write(&script, "#[test]\nfn adds() {\n    assert(1 + 1 == 2)\n}\n").unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_yomi"))
            .env("YOMI_CLI_LANG", "en")
            .current_dir(&*dir)
            .args(args)
            .output()
            .unwrap()
    };
    let out = ok(&run(&["test", "--json", "--graph", "--html", "r.html"]));
    std::fs::write(dir.join("r.json"), &out).unwrap();
    let doc: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(doc["skipped"], true, "{doc}");
    assert_eq!(doc["graphs"], serde_json::json!([]), "{doc}");
    let page = std::fs::read_to_string(dir.join("r.html")).unwrap();
    assert!(page.contains("rules::adds"), "{page}");
    assert!(!page.contains("<h2>coverage</h2>"), "{page}");
    let out = run(&["diagram", "coverage", "rules.yomi", "--report", "r.json"]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("The results have no coverage"),
        "{out:?}"
    );
}

// @spec: cli-verify.html.write-failed
#[test]
fn an_html_report_that_cannot_be_written_fails() {
    let dir = scratch::scratch("model_html_unwritable");
    let script = dir.join("main.yomi");
    std::fs::write(&script, "label start {\n}\n").unwrap();
    let html = dir.join("missing").join("r.html");
    let out = yomi(&[
        "test".as_ref(),
        script.as_os_str(),
        "--html".as_ref(),
        html.as_os_str(),
    ]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("Cannot write the report"),
        "{out:?}"
    );
}

// @spec: diagram-api.from-program
#[test]
fn a_model_made_from_a_program_has_no_start_files_or_contracts() {
    let mut reg = yomi_core::Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.bind(yomi_core::Sugar::Plain, "ui::say").unwrap();
    let src = "save var gold: int = 0\n\nlabel start {\n  はじめ\n  gold += 1\n  jump shop\n}\n\nlabel shop {\n  みせ\n}\n";
    let (program, _) = yomi_core::compile(
        &[yomi_core::Source::script("main", src)],
        &reg,
        &Default::default(),
    )
    .unwrap();
    let m = yomi_diagram::project::Model::from_program(&program);
    assert_eq!(m.start, None);
    assert!(m.modules.iter().all(|x| x.file.is_none()));
    assert!(m.contracts.is_empty());
    let labels: Vec<&str> = m.labels.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(labels, ["main::start", "main::shop"]);
    assert_eq!(m.variables[0].name, "main::gold");
}
