//! `yomi eval` (section 6.29 of `spec/host/06-cli/`).

use std::process::{Command, Output};

fn yomi(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .env("YOMI_CLI_LANG", "en")
        .output()
        .expect("spawn yomi")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8")
}

const SCRIPT: &str = "struct P { x: int }\nconst N: int = 3\nfn css() -> str { \"a {\\n  b: ${N};\\n}\\n\" }\nlabel start {\n    @ui::say(\"x\")\n}\n";

// @spec: cli-eval.output
#[test]
fn a_str_is_printed_as_it_is_and_other_values_as_in_interpolation() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    std::fs::write(&file, SCRIPT).unwrap();
    let f = file.to_str().unwrap();

    let out = yomi(&["eval", f, "css()"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "a {\n  b: 3;\n}\n");

    let out = yomi(&["eval", f, "P { x: N }"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "P { x: 3 }\n");
}

#[test]
fn output_writes_the_value_to_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    let css = dir.path().join("out.css");
    std::fs::write(&file, SCRIPT).unwrap();
    let out = yomi(&[
        "eval",
        file.to_str().unwrap(),
        "css()",
        "-o",
        css.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    assert!(out.stdout.is_empty());
    assert_eq!(std::fs::read_to_string(&css).unwrap(), "a {\n  b: 3;\n}\n");
}

// @spec: cli-eval.errors
#[test]
fn errors_in_the_expression_exit_with_code_1() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    std::fs::write(&file, SCRIPT).unwrap();
    let f = file.to_str().unwrap();
    for (expr, part) in [
        ("nope()", "unknown function 'nope'"),
        ("let a = 1", "not an expression"),
    ] {
        let out = yomi(&["eval", f, expr]);
        assert_eq!(out.status.code(), Some(1), "{expr}");
        assert!(text(&out.stderr).contains(part), "{}", text(&out.stderr));
    }
    let out = yomi(&["eval", f, "N", "--module", "other"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("no module other"),
        "{}",
        text(&out.stderr)
    );
}
