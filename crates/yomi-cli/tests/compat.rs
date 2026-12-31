//! `yomi compat` and the save samples of `yomi release` (sections 6.28 and 6.16 of `spec/host/06-cli/`).

use std::process::{Command, Output};

const SHOP: &str = "use std::input

save var gold: int = 10

label start {
    loop {
        let n = @input::integer(\"buy?\", 0, 0, 3)
        gold -= n
        let again = @input::confirm(\"again?\")
        if !again {
            end
        }
    }
}
";

fn yomi(dir: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .current_dir(dir)
        .env("YOMI_CLI_LANG", "en")
        .output()
        .expect("yomi starts")
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).expect("UTF-8")
}

fn json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}\n{}", text(&out.stdout), text(&out.stderr)))
}

/// A project with the shop script released once (version 1 and its save samples).
fn released() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), SHOP).unwrap();
    let out = yomi(dir.path(), &["release"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("wrote 2 save samples"),
        "{}",
        text(&out.stdout)
    );
    dir
}

// @spec: cli-compat.record.files cli-compat.record.no-overwrite cli-compat.record.explore cli-compat.record.persistent
#[test]
fn release_freezes_one_sample_per_stop_point_and_keeps_them() {
    let dir = released();
    let index: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join("schema/v1.saves/index.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(index["version"], 1);
    let stops: Vec<&str> = index["saves"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["stop"].as_str())
        .collect();
    assert_eq!(stops, ["main::start:7", "main::start:9"]);
    // The persistent data sample comes last
    assert_eq!(index["saves"][2]["file"], "persistent.data", "{index}");
    assert_eq!(index["saves"][2]["persistent"], true, "{index}");
    assert!(dir.path().join("schema/v1.saves/2.save").exists());
    let out = yomi(dir.path(), &["release"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("is already there"),
        "{}",
        text(&out.stdout)
    );
    let out = yomi(dir.path(), &["compat", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let r = json(&out);
    assert_eq!(r["failed"], 0, "{r}");
    assert_eq!(r["saves"][0]["resolved_by"], "hash", "{r}");
    assert_eq!(r["saves"][0]["version"], 1, "{r}");
}

// @spec: cli-compat.json.error cli-compat.check.load-error cli-compat.check.output
#[test]
fn compat_reports_a_save_that_no_longer_loads() {
    let dir = released();
    std::fs::write(
        dir.path().join("main.yomi"),
        SHOP.replace("save var gold: int = 10", "save var gold: str = \"\"")
            .replace("        gold -= n\n", "        gold = \"${n}\"\n"),
    )
    .unwrap();
    let out = yomi(dir.path(), &["compat", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let r = json(&out);
    assert_eq!(r["saves"][0]["loaded"], false, "{r}");
    assert_eq!(r["saves"][0]["error"], "schema_mismatch", "{r}");
    let out = yomi(dir.path(), &["compat"]);
    assert!(
        text(&out.stderr).contains("error: schema/v1.saves/1.save (version 1, main::start:7)"),
        "{}",
        text(&out.stderr)
    );
    assert!(
        text(&out.stdout).contains("Saves: 3, failed: 2"),
        "{}",
        text(&out.stdout)
    );
}

// @spec: cli-compat.json.errors
#[test]
fn compat_explores_on_from_each_save_and_reports_runtime_errors() {
    let dir = released();
    // The new version divides by the amount: buying nothing after a load is an error
    std::fs::write(
        dir.path().join("main.yomi"),
        SHOP.replace("        gold -= n\n", "        gold -= 10 / n\n"),
    )
    .unwrap();
    let out = yomi(dir.path(), &["compat", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
    let r = json(&out);
    let errors = r["saves"][0]["errors"].as_array().unwrap();
    assert_eq!(errors[0]["code"], "division_by_zero", "{r}");
    assert_eq!(errors[0]["answers"], serde_json::json!(["0"]), "{r}");
}

// @spec: cli-compat.check.position-lost cli-compat.check.exit-code
#[test]
fn compat_fails_on_lost_positions_and_warns_with_allow_lost_positions() {
    let dir = released();
    // A question before the first one, whose answer the first one asks with: the save there has no value for it
    std::fs::write(
        dir.path().join("main.yomi"),
        SHOP.replace(
            "        let n = @input::integer(\"buy?\", 0, 0, 3)\n",
            "        let m = @input::integer(\"how many shops?\", 1, 1, 2)\n        let n = @input::integer(\"buy at ${m}?\", 0, 0, 3)\n",
        ),
    )
    .unwrap();
    let out = yomi(dir.path(), &["compat", "--json"]);
    let r = json(&out);
    assert_eq!(r["positions_lost"], 1, "{r}");
    assert_eq!(r["saves"][0]["error"], "position_lost", "{r}");
    assert_eq!(out.status.code(), Some(1), "{r}");
    let out = yomi(dir.path(), &["compat"]);
    assert!(
        text(&out.stderr).contains("main::start::m"),
        "{}",
        text(&out.stderr)
    );
    let out = yomi(dir.path(), &["compat", "--allow-lost-positions", "--json"]);
    let r = json(&out);
    assert_eq!(r["positions_lost"], 1, "{r}");
    assert_eq!(r["saves"][0]["resolved_by"], "label_start", "{r}");
    assert_eq!(out.status.code(), Some(0), "{r}");
    let out = yomi(dir.path(), &["compat", "--allow-lost-positions"]);
    assert!(
        text(&out.stderr).contains("its position was lost"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn compat_without_samples_or_saves_says_so() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), SHOP).unwrap();
    let out = yomi(dir.path(), &["compat"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("No saves to check"));
}

// @spec: cli-release.compat
#[test]
fn release_checks_the_samples_of_earlier_versions() {
    let dir = released();
    std::fs::write(
        dir.path().join("main.yomi"),
        SHOP.replace("        gold -= n\n", "        gold -= 10 / n\n"),
    )
    .unwrap();
    let out = yomi(dir.path(), &["release", "--dry-run"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
    assert!(
        text(&out.stdout).contains("Error path"),
        "{}",
        text(&out.stdout)
    );
}

// @spec: cli-compat.check.contracts cli-compat.json.broken
#[test]
fn compat_checks_the_invariants_of_the_contracts_while_exploring_on() {
    let dir = released();
    std::fs::write(
        dir.path().join("main.yomi"),
        SHOP.replace("        gold -= n\n", "        gold -= n * 5\n"),
    )
    .unwrap();
    std::fs::write(
        dir.path().join("main.contract.yomi"),
        "contract shop for main {\n    invariant gold >= 0\n    protocol @input::confirm at most 1\n}\n",
    )
    .unwrap();
    let out = yomi(dir.path(), &["compat", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    let r = json(&out);
    let broken = &r["saves"][0]["broken"][0];
    assert_eq!(broken["kind"], "invariant", "{r}");
    assert_eq!(broken["rule"], "gold >= 0", "{r}");
    assert_eq!(broken["file"], "main.contract.yomi", "{r}");
    // The rules about whole runs (the protocol) are not checked from a save
    assert!(
        r["saves"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s["broken"].as_array().unwrap())
            .all(|b| b["kind"] == "invariant"),
        "{r}"
    );
    let out = yomi(dir.path(), &["compat"]);
    assert!(
        text(&out.stdout).contains("broken rule: main.contract.yomi:2 invariant gold >= 0"),
        "{}",
        text(&out.stdout)
    );
}

// @spec: cli-compat.record.decls
#[test]
fn samples_are_taken_and_checked_with_a_declaration_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.yomi"),
        "save var gold: int = 10\n\nlabel start {\n    let ok = @shop::open()\n    if ok {\n        gold -= 1\n    }\n    @shop::wait()\n}\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("host.decls.json"),
        r#"{
  "format": "yomi-decls",
  "version": 2,
  "commands": [
    { "name": "shop::open", "kind": "stop", "params": [], "returns": "bool" },
    { "name": "shop::wait", "kind": "stop", "params": [], "returns": null }
  ]
}
"#,
    )
    .unwrap();
    let out = yomi(dir.path(), &["release", "--decls", "host.decls.json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("wrote 2 save samples"),
        "{}",
        text(&out.stdout)
    );
    let out = yomi(
        dir.path(),
        &["compat", "--decls", "host.decls.json", "--json"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(json(&out)["failed"], 0);
}

// @spec: cli-compat.html.single-document cli-compat.json.paths
#[test]
fn the_results_of_compat_are_drawn() {
    let dir = released();
    std::fs::write(
        dir.path().join("main.yomi"),
        SHOP.replace("        gold -= n\n", "        gold -= 10 / n\n"),
    )
    .unwrap();
    let out = yomi(dir.path(), &["compat", "--json", "--html", "r.html"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    std::fs::write(dir.path().join("r.json"), &out.stdout).unwrap();
    let r = json(&out);
    let path = &r["saves"][0]["errors"][0]["path"];
    assert_eq!(path[0]["at"], r["saves"][0]["stop"], "{r}");
    assert_eq!(path[0]["answer"], "0", "{r}");
    let page = std::fs::read_to_string(dir.path().join("r.html")).unwrap();
    for part in [
        "<title>yomi compat</title>",
        "<td>schema/v1.saves/1.save</td>",
        "<h2>schema/v1.saves/1.save: error: division_by_zero</h2>",
    ] {
        assert!(page.contains(part), "{part}\n{page}");
    }
    let out = yomi(dir.path(), &["diagram", "path", "--report", "r.json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("division_by_zero"));
    for (args, message) in [
        (
            &["diagram", "coverage", "main.yomi", "--report", "r.json"][..],
            "The results have no coverage",
        ),
        (
            &["diagram", "states", "--report", "r.json"][..],
            "The results have no graph of the states",
        ),
    ] {
        let out = yomi(dir.path(), args);
        assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
        assert!(text(&out.stderr).contains(message), "{}", text(&out.stderr));
    }
}

// @spec: cli-compat.html.always-written
#[test]
fn compat_without_saves_still_writes_its_results() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), SHOP).unwrap();
    let out = yomi(dir.path(), &["compat", "--json", "--html", "r.html"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(json(&out)["saves"], serde_json::json!([]));
    assert!(dir.path().join("r.html").exists());
}

// @spec: cli-compat.json.version-stop
#[test]
fn a_given_save_has_no_stop_and_its_version_comes_from_the_load() {
    let dir = released();
    std::fs::create_dir(dir.path().join("saves")).unwrap();
    std::fs::copy(
        dir.path().join("schema/v1.saves/1.save"),
        dir.path().join("saves/a.save"),
    )
    .unwrap();
    let out = yomi(dir.path(), &["compat", "--saves", "saves", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let r = json(&out);
    let given = r["saves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["file"] == "saves/a.save")
        .unwrap_or_else(|| panic!("{r}"));
    assert_eq!(given["stop"], serde_json::Value::Null, "{r}");
    assert_eq!(given["version"], 1, "{r}");
    assert!(r["saves"][0]["stop"].is_string(), "{r}");
}

// @spec: cli-compat.record.stop-when
#[test]
fn the_samples_of_a_script_without_an_end_are_those_of_the_stops_reached() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.yomi"),
        "save var n: int = 0\n\nlabel start {\n    loop {\n        n += 1\n        @ui::say(\"tick\")\n        if n > 20000 {\n            @ui::say(\"far\")\n            end\n        }\n    }\n}\n",
    )
    .unwrap();
    let out = yomi(dir.path(), &["release"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let index: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join("schema/v1.saves/index.json")).unwrap(),
    )
    .unwrap();
    let stops: Vec<&str> = index["saves"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["stop"].as_str())
        .collect();
    assert_eq!(stops, ["main::start:6"], "{index}");
}
