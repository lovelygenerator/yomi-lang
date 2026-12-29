//! Checks that `yomi test` runs the `#[test]` fns even when the exploration cannot start (`spec/host/06-cli/17-test.md`).

use std::process::Command;

// @spec: cli-test.unit.without-entry cli-test.unit.program-tests cli-test.unit.cannot-explore
#[test]
fn tests_run_before_the_missing_start_label_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("t.yomi");
    std::fs::write(
        &file,
        "#[test]\nfn passes() { assert(true) }\n#[test]\nfn fails() { assert_eq(1, 2) }\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .arg("test")
        .arg(&file)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout.contains("test t::passes ... ok"), "{stdout}");
    assert!(
        stdout.contains("test result: 1 passed; 1 failed"),
        "{stdout}"
    );
    assert!(
        stderr.contains("the start label 't::start' does not exist"),
        "{stderr}"
    );
}

/// A game that a test label takes on frame by frame.
const GAME: &str = "use sketch::frame\nuse sketch::play\n\nsave var x: int = 0\n\nlabel start {\n  loop {\n    let { input } = @frame::tick()\n    x += if input.keys_pressed.contains(\"Space\") { 10 } else { 1 }\n  }\n}\n\n#[test]\nlabel walks {\n  spawn start()\n  @play::frames(30, frame::Input::default())\n  assert_eq(x, 30)\n}\n\n#[test(seed = 3)]\nlabel jumps {\n  spawn start()\n  @play::recorded(\"first/jump\")\n  assert_eq(x, 12)\n}\n\n#[test]\nlabel leaves {\n  spawn start()\n  @play::recorded(\"../secret\")\n}\n";

fn json(dir: &std::path::Path, args: &[&str]) -> serde_json::Value {
    let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(["test", "--json", "--max-states", "20"])
        .args(args)
        .arg(dir.join("main.yomi"))
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout).unwrap()
}

// @spec: cli-test.unit.recorded cli-test.json.frames cli-test.unit.coverage test-attr.label-answers
#[test]
fn labels_play_the_game_and_its_recordings() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), GAME).unwrap();
    let recordings = dir.path().join("tests/recordings");
    std::fs::create_dir_all(recordings.join("first")).unwrap();
    let recording = r#"{"seed":3,"ticks":[{"dt":0.1},{"dt":0.1,"input":{"keys_pressed":["Space"]}},{"dt":0.1}]}"#;
    std::fs::write(recordings.join("first/jump.json"), recording).unwrap();
    std::fs::write(dir.path().join("tests/secret.json"), recording).unwrap();

    let doc = json(dir.path(), &[]);
    let tests = doc["tests"].as_array().unwrap();
    assert_eq!(tests[0]["frames"], 30, "{doc}");
    assert_eq!(tests[1]["ok"], true, "{doc}");
    assert_eq!(tests[1]["frames"], 3);
    // A recording outside the directory is not read
    assert_eq!(tests[2]["code"], "play.recording_not_found", "{doc}");
    assert_eq!(tests[2]["line"], 30);
    // The labels of tests are not part of what the exploration should reach
    assert_eq!(doc["unreached_labels"], serde_json::json!([]));
    assert_eq!(doc["unreached_stops"], serde_json::json!([]));

    let doc = json(dir.path(), &["--max-frames", "10", "--filter", "walks"]);
    assert_eq!(doc["tests"].as_array().unwrap().len(), 1);
    assert_eq!(doc["tests"][0]["code"], "play.too_many_frames", "{doc}");
}

// @spec: cli-test.unit.output
#[test]
fn a_failed_check_reports_its_values_in_json() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.yomi"),
        "#[test]\nfn t() { assert_eq(1, 2, \"one\") }\n\nlabel start {\n  end\n}\n",
    )
    .unwrap();
    let doc = json(dir.path(), &[]);
    let expected =
        serde_json::json!({ "condition": "1 == 2", "left": "1", "right": "2", "message": "one" });
    assert_eq!(doc["tests"][0]["args"], expected);
}

/// A label that the exploration does not go into: it would read a random number and wait again and again.
const SKIPPED: &str = "use std::flow\n\nlabel start {\n  @flow::wait(0.5)\n  let won = call game()\n  if won {\n    @flow::wait(0.1)\n  } else {\n    @flow::wait(0.2)\n  }\n}\n\n#[history(local)]\n#[explore(skip)]\nlabel game() -> bool {\n  while random(1, 6) != 6 {\n    @flow::wait(1.0)\n  }\n  return true\n}\n";

// @spec: cli-test.report.skipped-labels
#[test]
fn golden_files_hold_what_a_label_not_gone_into_returned() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), SKIPPED).unwrap();
    let doc = json(dir.path(), &["--update"]);
    assert_eq!(doc["skipped_labels"], serde_json::json!(["main::game"]));
    assert_eq!(doc["unreached_stops"], serde_json::json!([]), "{doc}");
    assert_eq!(
        doc["golden"]["written"],
        serde_json::json!(["r1", "r2"]),
        "{doc}"
    );
    let golden = dir.path().join("tests/golden/r2.golden");
    let text = std::fs::read_to_string(&golden).unwrap();
    assert!(text.contains("answer main::game -> false\n"), "{text}");
    assert!(
        text.contains("0.2 seconds") && !text.contains("1.0 seconds"),
        "{text}"
    );

    let doc = json(dir.path(), &[]);
    assert_eq!(doc["golden"]["mismatched"], serde_json::json!([]), "{doc}");
}

#[test]
fn what_a_script_does_not_use_of_a_package_is_not_missing() {
    let dir = tempfile::tempdir().unwrap();
    let src = "use std::log\n\nlabel start {\n  @log::info(\"a\")\n}\n\nlabel lost {\n  @log::info(\"b\")\n}\n";
    std::fs::write(dir.path().join("main.yomi"), src).unwrap();
    let doc = json(dir.path(), &[]);
    assert_eq!(doc["unreached_labels"], serde_json::json!(["main::lost"]));
}

// @spec: cli-test.unit.fresh-vm test-attr.fresh-state test-attr.limits test-attr.result
#[test]
fn each_test_runs_in_a_new_vm_with_the_cost_limit() {
    let dir = tempfile::tempdir().unwrap();
    let source = "save var total: int = 0\n\n#[test]\nlabel first_adds() {\n    total += 1\n    assert_eq(total, 1)\n}\n\n#[test]\nlabel second_starts_fresh() {\n    assert_eq(total, 0)\n}\n\n#[test]\nfn fails() {\n    let xs: list<int> = []\n    assert_eq(xs[1], 0)\n}\n\n#[test]\nfn loops() {\n    let mut n = 0\n    for i in 0..100000 {\n        n += i\n    }\n    assert(n > 0)\n}\n\nlabel start {\n    @ui::say(\"a\")\n    end\n}\n";
    std::fs::write(dir.path().join("main.yomi"), source).unwrap();
    let oks = |doc: &serde_json::Value| -> Vec<bool> {
        doc["tests"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["ok"].as_bool().unwrap())
            .collect()
    };
    let doc = json(dir.path(), &[]);
    assert_eq!(oks(&doc), [true, true, false, true], "{doc}");
    assert_eq!(doc["tests"][2]["code"], "index_out_of_range");
    let doc = json(dir.path(), &["--max-cost", "1000"]);
    assert_eq!(oks(&doc), [true, true, false, false], "{doc}");
}

// @spec: test-attr.fn-callable test-attr.invariant test-attr.label-result
#[test]
fn a_test_can_be_called_and_a_label_test_ends_with_its_fibers_and_invariants_checked() {
    let dir = tempfile::tempdir().unwrap();
    let source = "#![invariant(total >= 0)]\nuse std::flow\n\nsave var total: int = 0\n\n#[test]\npub fn helper_test() {\n    assert(true)\n}\n\nfn twice() {\n    helper_test()\n    helper_test()\n}\n\n#[test]\nfn calls() {\n    twice()\n}\n\n#[test]\nlabel breaks_invariant {\n    total = -1\n    @flow::wait(1.0)\n}\n\nlabel forever {\n    loop {\n        @flow::wait(1.0)\n    }\n}\n\nlabel bad {\n    let xs: list<int> = []\n    total = xs[3]\n}\n\n#[test]\nlabel ends_while_fiber_runs {\n    spawn forever()\n    return\n}\n\n#[test]\nlabel fiber_fails {\n    spawn bad()\n    @flow::wait(1.0)\n}\n\n#[test]\nfn never_called() {}\n\nlabel start {\n    end\n}\n";
    std::fs::write(dir.path().join("main.yomi"), source).unwrap();
    let doc = json(dir.path(), &[]);
    let got: Vec<(String, bool)> = doc["tests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            (
                t["name"].as_str().unwrap().to_string(),
                t["ok"].as_bool().unwrap(),
            )
        })
        .collect();
    let want = [
        ("main::helper_test", true),
        ("main::calls", true),
        ("main::breaks_invariant", false),
        ("main::ends_while_fiber_runs", true),
        ("main::fiber_fails", false),
        ("main::never_called", true),
    ];
    assert_eq!(got.len(), want.len(), "{doc}");
    for ((name, ok), (want_name, want_ok)) in got.iter().zip(want) {
        assert_eq!((name.as_str(), *ok), (want_name, want_ok), "{doc}");
    }
    assert_eq!(doc["tests"][2]["code"], "invariant_failed", "{doc}");
    assert_eq!(doc["tests"][4]["code"], "index_out_of_range", "{doc}");
    // A test that nothing calls is not an unused item
    let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .arg("check")
        .arg(dir.path().join("main.yomi"))
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!text.contains("never_called"), "{text}");
}
