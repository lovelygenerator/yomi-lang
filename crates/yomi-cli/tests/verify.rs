//! Checks `yomi verify` (contracts: `uses`, `modifies` and invariants; `spec/host/06-cli/27-verify.md`).

#[path = "common/scratch.rs"]
mod scratch;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

fn examples() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/approval")
}

fn verify(script: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .arg("verify")
        .arg(script)
        .args(extra)
        .output()
        .unwrap()
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: {}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

/// A copy of the approval example in `name`, with `edit` applied to the script.
fn copy(name: &str, edit: impl Fn(String) -> String, contract: Option<&str>) -> std::path::PathBuf {
    let dir = scratch::scratch(name);
    let script = fs::read_to_string(examples().join("approval.script.yomi")).unwrap();
    fs::write(dir.join("approval.script.yomi"), edit(script)).unwrap();
    let c = match contract {
        Some(c) => c.to_string(),
        None => fs::read_to_string(examples().join("approval.contract.yomi")).unwrap(),
    };
    fs::write(dir.join("approval.contract.yomi"), c).unwrap();
    dir.join("approval.script.yomi")
}

#[test]
fn the_approval_example_keeps_its_contract() {
    let out = verify(&examples().join("approval.script.yomi"), &["--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let r = json(&out);
    assert_eq!(r["breaches"], Value::Array(vec![]), "{r}");
    assert_eq!(r["violations"], Value::Array(vec![]), "{r}");
    assert_eq!(r["halted"], false);
}

// @spec: cli-verify.json.path cli-verify.exit-code cli-verify.output cli-verify.json.outcome
#[test]
fn a_broken_invariant_comes_with_its_shortest_path_and_values() {
    let script = copy(
        "verify-broken",
        |s| s.replace("            amount = a\n", "            amount = a - 1\n"),
        None,
    );
    let out = verify(&script, &["--json"]);
    assert_eq!(out.status.code(), Some(1));
    let r = json(&out);
    let v = &r["violations"][0];
    assert_eq!(v["rule"], "amount >= 0", "{r}");
    assert_eq!(v["outcome"], "false");
    assert_eq!(
        v["answers"],
        serde_json::json!(["submitted {\"amount\": 0}"])
    );
    assert_eq!(v["at"], "approval::approved#approved");
    assert_eq!(v["variables"]["approval::amount"], -1);
    assert_eq!(r["halted"], true);
    // The human form says the same
    let text = String::from_utf8_lossy(&verify(&script, &[]).stdout).into_owned();
    assert!(
        text.contains("approval.contract.yomi:4) is false at approval::approved#approved"),
        "{text}"
    );
}

// @spec: cli-verify.json.breaches
#[test]
fn writes_outside_modifies_are_breaches() {
    let script = copy(
        "verify-modifies",
        |s| {
            s.replace(
                "            amount = a\n",
                "            amount = a\n            deadline = 1.0\n",
            )
        },
        None,
    );
    let r = json(&verify(&script, &["--json"]));
    let kinds: Vec<(&str, &str, &Value)> = r["breaches"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["kind"].as_str().unwrap(),
                b["name"].as_str().unwrap(),
                &b["label"],
            )
        })
        .collect();
    assert_eq!(
        kinds,
        [
            ("modifies", "approval::deadline", &Value::Null),
            ("modifies", "approval::deadline", &Value::from("review")),
        ],
        "{r}"
    );
}

#[test]
fn errors_in_a_contract_file_are_reported_with_their_place() {
    let script = copy(
        "verify-errors",
        |s| s,
        Some("contract approval for approval {\n    invariant amount\n    uses nothing::here\n}\n"),
    );
    let out = verify(&script, &[]);
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("approval.contract.yomi:2:1: error: [contract_not_bool]"),
        "{err}"
    );
    assert!(
        err.contains("approval.contract.yomi:3:1: error: [contract_unknown_command]"),
        "{err}"
    );
}

// @spec: contract-file.not-source
#[test]
fn contract_files_are_not_modules() {
    let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .args(["check"])
        .arg(examples().join("approval.script.yomi"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// @spec: cli-verify.answer-lines cli-verify.json.violation-kinds cli-verify.json.outcome
#[test]
fn a_broken_protocol_is_reported_with_its_line_and_the_answers() {
    let dir = scratch::scratch("verify-protocol");
    fs::write(
        dir.join("main.yomi"),
        "use std::input\n\nlabel start {\n    loop {\n        let n = @input::integer(\"what?\", 0, 0, 9)\n        if n == 1 {\n            @input::confirm(\"pay?\")\n        }\n        if n == 2 {\n            end\n        }\n    }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.contract.yomi"),
        "contract flow for main {\n    protocol @input::confirm at most 1\n    input input::integer in 1..=2\n}\n",
    )
    .unwrap();
    let out = verify(&dir.join("main.yomi"), &["--json"]);
    assert_eq!(out.status.code(), Some(1));
    let r = json(&out);
    let v = &r["violations"][0];
    assert_eq!(v["kind"], "protocol", "{r}");
    assert_eq!(v["rule"], "@input::confirm at most 1", "{r}");
    assert_eq!(v["kind"], "protocol", "{r}");
    assert_eq!(v["outcome"], "at_most", "{r}");
    assert_eq!(v["line"], 2, "{r}");
    assert_eq!(v["answers"].as_array().unwrap().len(), 3, "{r}");
    let out = verify(&dir.join("main.yomi"), &[]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("The protocol `@input::confirm at most 1` (")
            && text.contains("main.contract.yomi:2) is broken at main::start:7"),
        "{text}"
    );
}

// @spec: contract-api.command-auto-answers cli-verify.json.auto-inputs contract-auto.report
#[test]
fn commands_without_answers_are_tried_with_values_from_their_type_and_the_literals() {
    let dir = scratch::scratch("verify-auto");
    fs::write(
        dir.join("game.decls.json"),
        r#"{
  "format": "yomi-decls",
  "version": 2,
  "packages": [ { "name": "game", "version": 1, "depends": [] } ],
  "commands": [
    { "name": "game::count", "kind": "stop", "params": [], "returns": "int" },
    { "name": "game::name", "kind": "stop", "params": [], "returns": "str" }
  ],
  "variables": [],
  "types": []
}"#,
    )
    .unwrap();
    fs::write(
        dir.join("main.yomi"),
        "use game\n\nsave var bad: bool = false\n\nlabel start {\n    let n = @game::count()\n    let s = @game::name()\n    if n == 42 && s == \"勇者\" {\n        bad = true\n    }\n    end\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.contract.yomi"),
        "contract flow for main {\n    invariant !bad\n}\n",
    )
    .unwrap();
    let decls = dir.join("game.decls.json");
    let out = verify(
        &dir.join("main.yomi"),
        &["--json", "--decls", decls.to_str().unwrap()],
    );
    assert_eq!(out.status.code(), Some(1));
    let r = json(&out);
    assert_eq!(r["violations"][0]["rule"], "!bad", "{r}");
    assert_eq!(
        r["violations"][0]["answers"],
        serde_json::json!(["42", "\"勇者\""]),
        "{r}"
    );
    let auto: Vec<&str> = r["auto_inputs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["command"].as_str().unwrap())
        .collect();
    assert_eq!(auto, ["game::count", "game::name"], "{r}");
}

// @spec: cli-verify.json.can-always-end cli-verify.json.reached contract-liveness.iddfs
#[test]
fn threads_and_iterative_deepening_agree_with_the_breadth_first_search() {
    let script = examples().join("approval.script.yomi");
    let one = json(&verify(&script, &["--json"]));
    let four = json(&verify(&script, &["--json", "--jobs", "4"]));
    assert_eq!(one, four);
    let out = verify(&script, &["--json", "--search", "iddfs"]);
    assert_eq!(out.status.code(), Some(1));
    let deep = json(&out);
    let outcomes: Vec<(&str, &str)> = deep["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["kind"].as_str().unwrap(), v["outcome"].as_str().unwrap()))
        .collect();
    assert_eq!(outcomes, [("can_always_end", "unknown")], "{deep}");
    assert_eq!(
        deep["reached"].as_array().unwrap().len(),
        one["reached"].as_array().unwrap().len()
    );
    assert_eq!(deep["states"], one["states"]);
}

// @spec: cli-verify.json.found-by cli-verify.json.errors contract-invariant.bounds
#[test]
fn after_the_cut_off_runs_with_random_answers_find_deeper_errors() {
    let dir = scratch::scratch("verify-fuzz");
    fs::write(
        dir.join("main.yomi"),
        "use std::input\n\nsave var n: int = 0\n\nlabel start {\n    loop {\n        let d = @input::integer(\"how many?\", 1, 1, 3)\n        n += d\n        if n == 30 {\n            let z = n - 30\n            n = 1 / z\n        }\n    }\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.contract.yomi"),
        "contract flow for main {\n    invariant n >= 0\n    input input::integer in 1..=3\n}\n",
    )
    .unwrap();
    let out = verify(&dir.join("main.yomi"), &["--json", "--max-states", "20"]);
    assert_eq!(out.status.code(), Some(1));
    let r = json(&out);
    assert_eq!(r["truncated"], true);
    assert_eq!(r["fuzz_runs"], 1000);
    assert_eq!(r["errors"][0]["found_by"], "fuzz", "{r}");
    let out = verify(
        &dir.join("main.yomi"),
        &["--json", "--max-states", "20", "--fuzz-runs", "0"],
    );
    let r = json(&out);
    assert_eq!(r["errors"], Value::Array(vec![]), "{r}");
    assert_eq!(r["fuzz_runs"], 0);
}

// @spec: contract-attrs.also-checked contract.verify
#[test]
fn a_contract_attribute_on_a_fn_is_enough_without_contract_files() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    let script = "#[requires(n > 0)]\nfn half(n: int) -> int {\n    n / 2\n}\n\nsave var x: int = 0\n\nlabel start {\n    x = half(0)\n    end\n}\n";
    std::fs::write(&file, script).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_yomi"))
        .arg("verify")
        .arg(&file)
        .env("YOMI_CLI_LANG", "en")
        .output()
        .unwrap();
    let shown = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{shown}");
    assert!(shown.contains("n > 0"), "{shown}");
}

// @spec: cli-verify.json.reach cli-verify.json.coverage cli-verify.json.graph
#[test]
fn a_label_never_reached_is_told_with_the_coverage_and_the_graph() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("main.script.yomi");
    std::fs::write(
        &script,
        "save var x: int = 0\n\nlabel start {\n  choice {\n    「左」 #a => {\n      x = 1\n    }\n    「右」 #b => {\n      x = 2\n    }\n  }\n  end\n}\n\nlabel never {\n  x = 3\n  end\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("main.contract.yomi"),
        "contract c for main {\n    reach never\n    reach start\n}\n",
    )
    .unwrap();
    let out = verify(&script, &["--json", "--graph"]);
    assert_eq!(out.status.code(), Some(1));
    let r = json(&out);
    let v = &r["violations"][0];
    assert_eq!(
        (&v["kind"], &v["outcome"]),
        (&"reach".into(), &"unreachable".into()),
        "{r}"
    );
    assert!(v["seed"].is_null() && v["at"].is_null(), "{r}");
    assert_eq!(v["answers"], serde_json::json!([]));
    assert_eq!(v["variables"], serde_json::json!({}));
    assert_eq!(
        r["coverage"],
        serde_json::json!({
            "skipped_labels": [],
            "unreached_labels": ["main::never"],
            "unreached_stops": []
        })
    );
    assert_eq!(
        r["graphs"],
        serde_json::json!([{
            "seed": 0,
            "states": [
                { "at": null, "broken": false },
                { "at": "main::start:4", "broken": false }
            ],
            "edges": [
                { "from": 1, "to": 0, "answer": "#a" },
                { "from": 1, "to": 0, "answer": "#b" }
            ]
        }])
    );
    let deep = json(&verify(
        &script,
        &["--json", "--graph", "--search", "iddfs"],
    ));
    assert_eq!(deep["graphs"], serde_json::json!([]));
}

// @spec: contract-invariant.when contract-input.event contract-requires.spawn explore-watch.entered-violation
#[test]
fn events_are_tried_and_a_spawned_label_is_entered_when_it_first_runs() {
    let dir = scratch::scratch("verify-event-spawn");
    // `n` breaks the invariant before the first run only, and `helper` sets it after its entry
    fs::write(
        dir.join("main.yomi"),
        "use std::event\n\nsave var n: int = -1\n\nlabel helper(k: int) {\n    n = 7\n}\n\nlabel start {\n    n = 0\n    let e = @event::wait([\"done\", \"other\"])\n    match e {\n        event::Outcome::Arrived(name, _) => {\n            if name == \"done\" {\n                n = 5\n            }\n        }\n        event::Outcome::TimedOut => {}\n    }\n    spawn helper(-3)\n    @event::wait([\"done\"])\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("main.contract.yomi"),
        "contract flow for main {\n    invariant n >= 0\n    event done = {\"x\": 1}\n    event other = null\n    label helper {\n        requires k >= 0\n    }\n}\n",
    )
    .unwrap();
    let out = verify(&dir.join("main.yomi"), &["--json"]);
    assert_eq!(out.status.code(), Some(1));
    let r = json(&out);
    let v = r["violations"].as_array().unwrap();
    assert_eq!(v.len(), 1, "{r}");
    assert_eq!(v[0]["kind"], "requires", "{r}");
    assert_eq!(v[0]["at"], "main::helper", "{r}");
    assert_eq!(
        v[0]["answers"],
        serde_json::json!(["done {\"x\": 1}"]),
        "{r}"
    );
    assert_eq!(v[0]["variables"]["main::n"], 5, "{r}");
}

// @spec: contract-auto.limit contract-auto.not-in-test
#[test]
fn automatic_answers_are_cut_at_32_and_are_not_made_by_yomi_test() {
    let dir = scratch::scratch("verify-auto-limit");
    let branches: String = (0..40)
        .map(|i| format!("    if n == {} {{\n        n = 0\n    }}\n", 100 + i))
        .collect();
    fs::write(
        dir.join("main.yomi"),
        format!("save var n: int = 0\n\nlabel start {{\n    let (a, b) = @game::count()\n    n = a + b\n{branches}}}\n"),
    )
    .unwrap();
    fs::write(
        dir.join("main.contract.yomi"),
        "contract flow for main {\n    invariant true\n}\n",
    )
    .unwrap();
    let decls = dir.join("game.decls.json");
    fs::write(
        &decls,
        r#"{ "format": "yomi-decls", "version": 3, "commands": [
  { "name": "game::count", "kind": "stop", "params": [], "returns": "(int, int)" } ] }"#,
    )
    .unwrap();
    let script = dir.join("main.yomi");
    let r = json(&verify(
        &script,
        &["--json", "--decls", decls.to_str().unwrap()],
    ));
    assert_eq!(
        r["auto_inputs"],
        serde_json::json!([{ "command": "game::count", "answers": 32 }]),
        "{r}"
    );
    let test = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .arg("test")
        .arg(&script)
        .args(["--decls", decls.to_str().unwrap()])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&test.stdout);
    assert!(text.contains("cannot be answered"), "{text}");
}

// @spec: contract-uses.module
#[test]
fn a_command_called_in_a_block_without_its_package_name_is_checked_by_uses() {
    let dir = scratch::scratch("verify-uses-block");
    let script = dir.join("shop.yomi");
    fs::write(
        &script,
        "use ui\n\nlabel start {\n    let p = ui::panel() {\n        text(\"a\")\n        image(\"b\")\n    }\n    end\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("shop.contract.yomi"),
        "contract shop for shop {\n    uses ui::panel, ui::text\n}\n",
    )
    .unwrap();
    let out = verify(&script, &[]);
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("ui::image"), "{text}");
    assert!(!text.contains("ui::text"), "{text}");
}

/// A script that ends after one stop, with a label that nothing enters, and a contract with a rule for each.
fn with_an_untried_rule(name: &str) -> std::path::PathBuf {
    let dir = scratch::scratch(name);
    let script = "\
use std::flow

save var tries: int = 0

label start {
    tries += 1
    @flow::wait(1.0)
    @flow::wait(1.0)
    end
}

label never {
    end
}
";
    let contract = "\
contract main for main {
    invariant tries >= 0
    label never {
        requires tries > 100
    }
    protocol event::wait at most 1
}
";
    fs::write(dir.join("main.yomi"), script).unwrap();
    fs::write(dir.join("main.contract.yomi"), contract).unwrap();
    dir.join("main.yomi")
}

// @spec: cli-verify.untried cli-verify.require-tried cli-verify.json.untried
#[test]
fn rules_never_tried_are_listed_and_fail_only_when_asked() {
    let script = with_an_untried_rule("verify-untried");
    // Paths are shown with `/` on Windows too
    let dir = format!("{}/", script.parent().unwrap().display()).replace('\\', "/");
    let out = verify(&script, &[]);
    let text = String::from_utf8_lossy(&out.stdout).replace(&dir, "");
    assert_eq!(out.status.code(), Some(0), "{text}");
    for line in [
        "`requires tries > 100` (main.contract.yomi:4) was never tried: it takes a path that enters main::never",
        "`protocol @event::wait at most 1` (main.contract.yomi:6) was never tried: it takes a path that stops at @event::wait",
        "Rules that hold: 1, rules never tried: 2 (in the states explored)",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }
    assert!(!text.contains("Every rule holds"), "{text}");
    assert!(!text.contains("did not look at everything"), "{text}");

    let html = script.with_file_name("report.html");
    let out = verify(
        &script,
        &[
            "--require-tried",
            "--json",
            "--html",
            html.to_str().unwrap(),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let r = json(&out);
    assert_eq!(r["violations"], serde_json::json!([]), "{r}");
    assert_eq!(
        serde_json::from_str::<Value>(&r["untried"].to_string().replace(&dir, "")).unwrap(),
        serde_json::json!([
            { "contract": "main", "contract_file": "main.contract.yomi", "line": 4,
              "kind": "requires", "rule": "tries > 100" },
            { "contract": "main", "contract_file": "main.contract.yomi", "line": 6,
              "kind": "protocol", "rule": "@event::wait at most 1" },
        ])
    );
    let page = fs::read_to_string(&html).unwrap();
    assert!(page.contains("rules never tried"), "{page}");
}

// @spec: cli-verify.untried
#[test]
fn a_cut_off_search_says_that_a_path_may_still_try_the_rule() {
    let script = with_an_untried_rule("verify-untried-cut");
    let out = verify(&script, &["--max-states", "1", "--fuzz-runs", "0"]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(text.contains("may still try it"), "{text}");
    // Every rule of the example is tried
    let out = verify(
        &examples().join("approval.script.yomi"),
        &["--require-tried"],
    );
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{text}");
    assert!(text.contains("Every rule holds"), "{text}");
}
