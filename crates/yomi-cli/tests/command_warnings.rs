//! Warnings of commands in the commands that run and explore scripts (`spec/host/06-cli/`, 6.3, 6.17 and 6.27).

#[path = "common/scratch.rs"]
mod scratch;

use std::process::{Command, Output, Stdio};

use serde_json::Value;

fn yomi(args: &[&str], stdin: &str) -> Output {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The child may end before it reads everything
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    child.wait_with_output().unwrap()
}

fn script(name: &str, text: &str) -> String {
    let file = scratch::scratch(name).join("a.yomi");
    std::fs::write(&file, text).unwrap();
    file.to_str().unwrap().to_string()
}

/// Without the image, every round moves an empty slot.
const MOVES: &str = "use present::image\nuse std::input\nlabel start {\n  let shown = @input::confirm(\"show?\")\n  if shown {\n    @image::show(\"left\", \"guide\")\n  }\n  for i in 0..3 {\n    @image::move(\"left\", 0.5, 0.0)\n    @ui::say(\"round ${i}\")\n  }\n}\n";
const TOLD: &str = "the slot \"left\" of image::move is empty (in a::start, line 9)";

// @spec: cli-debug.command-warnings
#[test]
fn a_run_goes_on_and_tells_each_place_once() {
    let file = script("warn_run", MOVES);
    for (command, input) in [("run", "n\n\n\n\n"), ("debug", "continue\nn\n\n\n\n")] {
        let o = yomi(&[command, &file], input);
        let (out, err) = (
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr),
        );
        assert_eq!(o.status.code(), Some(0), "{command}: {out}{err}");
        assert!(out.contains("round 2"), "{command}: {out}");
        assert_eq!(err.matches(TOLD).count(), 1, "{command}: {err}");
        assert!(err.contains("warning: "), "{command}: {err}");
    }
}

// @spec: cli-test.report.warnings explore.command-warnings
#[test]
fn test_and_verify_fail_on_a_warning_and_look_past_it() {
    let file = script("warn_test", MOVES);
    let contract = "contract a for a {\n    ensures true\n}\n";
    std::fs::write(file.replace(".yomi", ".contract.yomi"), contract).unwrap();
    for command in ["test", "verify"] {
        let o = yomi(&[command, &file], "");
        let out = String::from_utf8_lossy(&o.stdout);
        assert_eq!(o.status.code(), Some(1), "{command}: {out}");
        assert!(
            out.contains("Path with a warning (seed 0, answers: n)"),
            "{command}: {out}"
        );
        assert_eq!(out.matches(TOLD).count(), 1, "{command}: {out}");

        let o = yomi(&[command, &file, "--json"], "");
        let doc: Value = serde_json::from_slice(&o.stdout).unwrap();
        assert_eq!(doc["errors"], serde_json::json!([]), "{command}");
        let [w] = &doc["warnings"].as_array().unwrap()[..] else {
            panic!("{command}: {doc}");
        };
        assert_eq!(w["code"], "image.slot_empty");
        assert_eq!(w["args"]["slot"], "left");
        assert_eq!((&w["label"], &w["line"]), (&"start".into(), &9.into()));
        assert_eq!(w["answers"], serde_json::json!(["n"]));
        assert_eq!(w["path"][1]["at"], "a::start");
        if command == "test" {
            assert_eq!(doc["unreached_stops"], serde_json::json!([]));
            assert_eq!(doc["paths"].as_array().unwrap().len(), 2);
        } else {
            assert_eq!(w["found_by"], "search");
        }
    }
}

// @spec: test-attr.command-warning
#[test]
fn a_test_label_fails_on_a_warning() {
    let file = script(
        "warn_unit",
        "use present::audio\n#[test]\nlabel quiet {\n  @audio::volume(\"bgm\", 0.5)\n}\n#[test]\nlabel plays {\n  @audio::play(\"bgm\", \"town\")\n  @audio::volume(\"bgm\", 0.5)\n}\nlabel start {\n}\n",
    );
    let o = yomi(&["test", &file], "");
    let out = String::from_utf8_lossy(&o.stdout);
    assert_eq!(o.status.code(), Some(1), "{out}");
    assert!(out.contains("1 passed; 1 failed"), "{out}");
    assert!(out.contains("audio::volume is not playing"), "{out}");
}

#[test]
fn a_repl_input_tells_its_warnings() {
    let o = yomi(
        &["repl"],
        "use present::image\n@image::flip(\"left\", true)\n1 + 1\n",
    );
    let (out, err) = (
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr),
    );
    assert!(err.contains("of image::flip is empty"), "{err}");
    assert!(out.contains('2'), "{out}");
}
