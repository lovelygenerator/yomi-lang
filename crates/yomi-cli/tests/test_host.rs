//! Checks `yomi test --decls` and `--answer` (scripts that use the host's commands).

use std::process::Command;

use serde_json::Value;

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/host/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn yomi(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .arg("test")
        .arg(fixture("main.script.yomi"))
        .args(args)
        .output()
        .unwrap()
}

fn report(args: &[&str]) -> (Value, Option<i32>) {
    let out = yomi(args);
    let v = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    (v, out.status.code())
}

#[test]
fn without_the_declarations_the_script_does_not_compile() {
    let out = yomi(&["--json"]);
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn bool_and_plain_enum_answers_are_tried_and_other_types_wait_for_answers() {
    let decls = fixture("game.decls.json");
    let (r, code) = report(&["--json", "--decls", &decls]);
    assert_eq!(code, Some(1), "{r}");
    let stuck = r["unanswered"].as_array().unwrap();
    assert_eq!(stuck.len(), 1, "{r}");
    assert_eq!(stuck[0]["command"], "game::name");
    // Both answers of game::ask and both moods were tried; only the line after game::name was not reached
    assert_eq!(
        r["unreached_stops"],
        serde_json::json!(["main::start:17"]),
        "{r}"
    );
}

#[test]
fn answers_given_for_a_command_are_tried_and_written_as_json() {
    let decls = fixture("game.decls.json");
    let (r, code) = report(&[
        "--json",
        "--decls",
        &decls,
        "--answer",
        "game::name=\"ミオ\"",
        "--answer",
        "game::ask=false",
    ]);
    assert_eq!(code, Some(0), "{r}");
    let paths = r["paths"].as_array().unwrap();
    assert_eq!(paths.len(), 2, "{r}");
    assert_eq!(
        paths[0]["answers"],
        serde_json::json!(["false", "{\"args\":[],\"variant\":\"Happy\"}", "\"ミオ\""])
    );
}

#[test]
fn an_answer_for_a_built_in_command_or_a_wrong_value_is_an_error() {
    let decls = fixture("game.decls.json");
    for answer in ["ui::say=\"x\"", "game::ask=3", "nothing::here=1"] {
        let out = yomi(&["--decls", &decls, "--answer", answer]);
        assert_eq!(out.status.code(), Some(1), "{answer}");
        assert!(!out.stderr.is_empty(), "{answer}");
    }
}

#[test]
fn declarations_cannot_be_used_with_golden_files() {
    let decls = fixture("game.decls.json");
    let out = yomi(&["--decls", &decls, "--update"]);
    assert_eq!(out.status.code(), Some(2));
}
