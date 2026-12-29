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

// @spec: cli-test.decls.answer-candidates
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

// @spec: cli-test.decls.answer-value cli-test.decls.answer-lines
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
        serde_json::json!(["false", "\"Happy\"", "\"ミオ\""])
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

// @spec: cli-test.decls.no-golden
#[test]
fn declarations_cannot_be_used_with_golden_files() {
    let decls = fixture("game.decls.json");
    let out = yomi(&["--decls", &decls, "--update"]);
    assert_eq!(out.status.code(), Some(2));
}

fn report_of(dir: &std::path::Path, script: &str, source: &str, args: &[&str]) -> Value {
    std::fs::write(dir.join(script), source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .current_dir(dir)
        .args(["test", script, "--json"])
        .args(args)
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)))
}

// @spec: cli-test.decls.other-commands cli-test.decls.input-answers
#[test]
fn other_host_commands_give_initial_values_and_every_input_answer_is_tried() {
    let dir = tempfile::tempdir().unwrap();
    let decls = fixture("game.decls.json");
    let zero = "use game\n\nlabel start {\n    game::give(\"potion\")\n    if game::gold() == 0 {\n        @game::say(\"zero\")\n    } else {\n        @game::say(\"other\")\n    }\n    end\n}\n";
    let r = report_of(dir.path(), "zero.yomi", zero, &["--decls", &decls]);
    assert_eq!(r["errors"], serde_json::json!([]), "{r}");
    assert_eq!(r["unreached_stops"], serde_json::json!(["zero::start:8"]));

    // An answer with a line break cannot be typed for `yomi run --auto`, so it is tried only without goldens
    let ask = "use std::input\n\nlabel start {\n    let s = @input::text(\"q\", \"a\\nb\", 10)\n    @ui::say(s)\n    end\n}\n";
    let answers = |r: &Value| -> Vec<String> {
        r["paths"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["answers"][0].as_str().unwrap().to_string())
            .collect()
    };
    let dir = tempfile::tempdir().unwrap();
    let r = report_of(dir.path(), "ask.yomi", ask, &[]);
    assert_eq!(answers(&r), ["aaaaaaaaaa"]);
    let r = report_of(dir.path(), "ask.yomi", ask, &["--decls", &decls]);
    assert_eq!(answers(&r), ["a\nb", "", "aaaaaaaaaa"]);
}
