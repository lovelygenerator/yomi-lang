//! `--arg`: starting the start label with arguments in `run`, `test` and `debug`.

use super::decls::write_file;
use super::*;

const PAD: &str = "enum Pad { Left, Right }\n\nlabel update(pad: Pad, step: int = 1) -> int {\n  if pad == Left {\n    ひだり ${step}\n  } else {\n    みぎ ${step}\n  }\n  choice {\n    「続ける」 => 続けた\n    「やめる」 => やめた\n  }\n  return step\n}\n";

fn pad(test: &str) -> String {
    let dir = scratch(test);
    let _ = std::fs::remove_dir_all(dir.join("tests"));
    write_file(&dir, "pad.script.yomi", PAD)
        .to_str()
        .unwrap()
        .to_string()
}

const LEFT: &str = r#""Left""#;

// @spec: cli-run.arg.start cli-run.arg.returned
#[test]
fn run_starts_the_label_with_the_arguments_and_ends_at_its_end() {
    let path = pad("start_args_run");
    let o = yomi(
        &[
            "--lang", "en", "run", &path, "--start", "update", "--arg", LEFT, "--arg", "3",
        ],
        "\n1\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.starts_with("ひだり 3\n"), "{}", o.stdout);
    assert!(
        o.stdout.contains("続けた") && o.stdout.ends_with("(end)\n"),
        "{}",
        o.stdout
    );
    let o = yomi(
        &[
            "--lang",
            "en",
            "run",
            &path,
            "--start",
            "update",
            "--arg",
            r#""Right""#,
        ],
        "\n2\n",
    );
    assert!(o.stdout.starts_with("みぎ 1\n"), "{}", o.stdout);
}

// @spec: cli-run.arg.errors
#[test]
fn arguments_that_do_not_fit_are_reported_without_running() {
    let path = pad("start_args_bad");
    let o = yomi(
        &[
            "--lang", "en", "run", &path, "--start", "update", "--arg", "true",
        ],
        "",
    );
    assert_eq!(o.code, 1);
    assert_eq!(o.stdout, "");
    assert!(o.stderr.contains("update"), "{}", o.stderr);
    let o = yomi(
        &[
            "--lang", "en", "run", &path, "--start", "update", "--arg", LEFT, "--arg", "1",
            "--arg", "2",
        ],
        "",
    );
    assert_eq!(o.code, 1, "{}", o.stderr);
    let o = yomi(
        &[
            "--lang", "en", "run", &path, "--start", "missing", "--arg", "1",
        ],
        "",
    );
    assert_eq!(o.code, 1, "{}", o.stderr);
    let o = yomi(
        &[
            "--lang", "en", "run", &path, "--start", "update", "--arg", "{oops",
        ],
        "",
    );
    assert_eq!(o.code, 2, "{}", o.stderr);
}

#[test]
fn negative_numbers_are_arguments() {
    let path = pad("start_args_negative");
    let o = yomi(
        &[
            "--lang", "en", "run", &path, "--start", "update", "--arg", LEFT, "--arg", "-4",
        ],
        "\n1\n",
    );
    assert!(o.stdout.starts_with("ひだり -4\n"), "{}", o.stdout);
}

#[test]
fn test_explores_from_the_label_started_with_the_arguments() {
    let path = pad("start_args_test");
    let o = yomi(
        &[
            "--lang", "en", "test", &path, "--start", "update", "--arg", LEFT, "--json",
        ],
        "",
    );
    let r: serde_json::Value =
        serde_json::from_str(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", o.stdout));
    assert_eq!(r["paths"].as_array().unwrap().len(), 2, "{r}");
    assert!(r["errors"].as_array().unwrap().is_empty(), "{r}");
    let o = yomi(
        &[
            "--lang", "en", "test", &path, "--start", "update", "--arg", LEFT, "--update",
        ],
        "",
    );
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
    let o = yomi(
        &[
            "--lang", "en", "test", &path, "--start", "update", "--arg", LEFT,
        ],
        "",
    );
    assert_eq!(o.code, 0, "{}{}", o.stdout, o.stderr);
}

#[test]
fn debug_starts_the_label_with_the_arguments() {
    let path = pad("start_args_debug");
    let o = yomi(
        &[
            "--lang", "en", "debug", &path, "--start", "update", "--arg", LEFT, "--arg", "2",
        ],
        "c\n\n1\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("ひだり 2"), "{}", o.stdout);
}

// @spec: cli-run.arg.none
#[test]
fn a_start_label_with_parameters_without_defaults_needs_arguments() {
    let path = pad("start_args_missing");
    let o = yomi(&["--lang", "en", "run", &path, "--start", "update"], "");
    assert_eq!(o.code, 1);
    assert_eq!(o.stdout, "");
    assert!(o.stderr.contains("update"), "{}", o.stderr);
}

const STEPS: &str = "enum Pad { Left, Right }\nsave var x: int = 0\n\nlabel update(p: Pad) {\n  if p == Right {\n    x += 1\n  } else if x > 0 {\n    x -= 1\n  }\n  if x > 2 {\n    let xs = [1]\n    x = xs[5]\n  }\n}\n";

fn steps(test: &str) -> String {
    let dir = scratch(test);
    write_file(&dir, "steps.yomi", STEPS)
        .to_str()
        .unwrap()
        .to_string()
}

const RIGHT: &str = r#"["Right"]"#;
const LEFT_ARRAY: &str = r#"["Left"]"#;

// @spec: cli-test.frames.frame-arg cli-test.frames.answer-lines
#[test]
fn test_frames_explore_sequences_of_frame_arguments() {
    let path = steps("frames_seq");
    let json = |n: &str| {
        let o = yomi(
            &[
                "--lang",
                "en",
                "test",
                &path,
                "--start",
                "update",
                "--frames",
                n,
                "--frame-arg",
                LEFT_ARRAY,
                "--frame-arg",
                RIGHT,
                "--json",
            ],
            "",
        );
        let r: serde_json::Value = serde_json::from_str(&o.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}{}", o.stdout, o.stderr));
        (o.code, r)
    };
    let (code, r) = json("2");
    assert_eq!(code, 0, "{r}");
    assert!(r["errors"].as_array().unwrap().is_empty(), "{r}");
    assert!(
        r.get("golden").is_none()
            || r["golden"]["written"]
                .as_array()
                .is_none_or(|w| w.is_empty()),
        "{r}"
    );
    let (code, r) = json("3");
    assert_eq!(code, 1, "{r}");
    let answers = r["errors"][0]["answers"].as_array().unwrap();
    assert_eq!(answers.len(), 3, "{r}");
    let first = answers[0].as_str().unwrap().strip_prefix("frame ").unwrap();
    let first: serde_json::Value = serde_json::from_str(first).unwrap();
    assert_eq!(first, serde_json::json!(["Right"]), "{r}");
    let o = yomi(
        &[
            "--lang",
            "en",
            "test",
            &path,
            "--start",
            "update",
            "--frames",
            "2",
            "--frame-arg",
            LEFT_ARRAY,
        ],
        "",
    );
    assert!(o.stdout.contains("--frames"), "{}", o.stdout);
}

// @spec: cli-test.frames.exclusive
#[test]
fn test_frames_reject_bad_combinations_and_arguments() {
    let path = steps("frames_bad");
    let code = |args: &[&str]| {
        let mut a = vec!["--lang", "en", "test", &path, "--start", "update"];
        a.extend_from_slice(args);
        yomi(&a, "").code
    };
    assert_eq!(code(&["--frame-arg", RIGHT]), 2);
    assert_eq!(code(&["--frames", "2", "--arg", "1"]), 2);
    assert_eq!(code(&["--frames", "2", "--update"]), 2);
    assert_eq!(code(&["--frames", "0"]), 2);
    assert_eq!(code(&["--frames", "2", "--frame-arg", "{}"]), 2);
    assert_eq!(code(&["--frames", "2", "--frame-arg", "[1]"]), 1);
}
