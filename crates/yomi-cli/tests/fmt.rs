//! `yomi fmt` (section 6.13 of `spec/host/06-cli/`).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const MESSY: &str = "label start {\n  jump  start\n}\n";
const TIDY: &str = "label start {\n    jump start\n}\n";

fn yomi(args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .env("YOMI_CLI_LANG", "en")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("yomi を起動できる");
    if let Some(text) = stdin {
        child
            .stdin
            .take()
            .expect("標準入力")
            .write_all(text.as_bytes())
            .expect("書ける");
    }
    child.wait_with_output().expect("終わる")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8")
}

fn path(p: &Path) -> &str {
    p.to_str().expect("UTF-8 のパス")
}

// @spec: cli-fmt.write-only-changed
#[test]
fn check_lists_files_without_writing_and_write_makes_them_clean() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    std::fs::write(&file, MESSY).unwrap();

    let out = yomi(&["fmt", "--check", path(&file)], None);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("main.yomi: needs formatting"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), MESSY);

    let out = yomi(&["fmt", path(&file)], None);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), TIDY);

    let out = yomi(&["fmt", "--check", path(&file)], None);
    assert_eq!(out.status.code(), Some(0));
}

#[test]
fn stdout_prints_the_result_and_keeps_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    std::fs::write(&file, MESSY).unwrap();
    let out = yomi(&["fmt", "--stdout", path(&file)], None);
    assert_eq!(text(&out.stdout), TIDY);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), MESSY);
}

#[test]
fn stdin_is_formatted_as_the_given_path() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    std::fs::write(&file, TIDY).unwrap();
    let out = yomi(&["fmt", "-", "--stdin-path", path(&file)], Some(MESSY));
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stdout), TIDY);
}

// @spec: fmt.no-syntax-errors cli-fmt.syntax-errors
#[test]
fn nothing_is_written_when_one_file_has_a_syntax_error() {
    let dir = tempfile::tempdir().unwrap();
    let good = dir.path().join("a.yomi");
    let bad = dir.path().join("b.yomi");
    std::fs::write(&good, MESSY).unwrap();
    std::fs::write(&bad, "label start {\n    let x = (1 +\n}\n").unwrap();
    let out = yomi(&["fmt", path(dir.path())], None);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("b.yomi"));
    assert_eq!(std::fs::read_to_string(&good).unwrap(), MESSY);
}

// @spec: fmt.migrations.frozen-schema cli-fmt.schema-skipped
#[test]
fn frozen_schema_files_are_not_formatted() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), TIDY).unwrap();
    std::fs::create_dir(dir.path().join("schema")).unwrap();
    let frozen = dir.path().join("schema").join("v1.yomi");
    std::fs::write(&frozen, "not   formatted\n").unwrap();
    let out = yomi(&["fmt", path(dir.path())], None);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        std::fs::read_to_string(&frozen).unwrap(),
        "not   formatted\n"
    );
}

#[test]
fn fmt_rejects_invalid_stdout_and_stdin_options_and_handles_clean_files() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.yomi");
    let b = dir.path().join("b.yomi");
    std::fs::write(&a, TIDY).unwrap();
    std::fs::write(&b, TIDY).unwrap();

    // Already clean file -> exit 0.
    let out = yomi(&["fmt", path(&a)], None);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));

    // `--stdout` with more than one path -> error.
    let out = yomi(&["fmt", "--stdout", path(&a), path(&b)], None);
    assert_eq!(out.status.code(), Some(1));

    // `fmt -` without `--stdin-path` -> error.
    let out = yomi(&["fmt", "-"], Some(MESSY));
    assert_eq!(out.status.code(), Some(1));

    // `--stdin-path` outside `--root` -> error.
    let outside = tempfile::tempdir().unwrap();
    let other = outside.path().join("other.yomi");
    std::fs::write(&other, TIDY).unwrap();
    let out = yomi(
        &[
            "fmt",
            "-",
            "--root",
            path(dir.path()),
            "--stdin-path",
            path(&other),
        ],
        Some(MESSY),
    );
    assert_eq!(out.status.code(), Some(1));

    // Non-UTF-8 stdin -> error.
    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(["fmt", "-", "--stdin-path", path(&a)])
        .env("YOMI_CLI_LANG", "en")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&[0xff, 0xfe])
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(1));
}

const MESSY_CONTRACT: &str = "contract main for main {\n  invariant  1 > 0\n}\n";
const TIDY_CONTRACT: &str = "contract main for main {\n    invariant 1 > 0\n}\n";

// @spec: cli-fmt.contract-files
#[test]
fn contract_files_are_formatted_by_name_and_under_directories() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("main.yomi");
    let contract = dir.path().join("main.contract.yomi");
    std::fs::write(&script, MESSY).unwrap();
    std::fs::write(&contract, MESSY_CONTRACT).unwrap();

    let out = yomi(&["fmt", "--check", path(dir.path())], None);
    assert_eq!(out.status.code(), Some(1));
    let err = text(&out.stderr);
    assert!(
        err.contains("main.contract.yomi: needs formatting"),
        "{err}"
    );
    assert!(err.contains("main.yomi: needs formatting"), "{err}");

    let out = yomi(&["fmt", "--stdout", path(&contract)], None);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stdout), TIDY_CONTRACT);

    let out = yomi(&["fmt", path(dir.path())], None);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(&contract).unwrap(), TIDY_CONTRACT);
    assert_eq!(std::fs::read_to_string(&script).unwrap(), TIDY);

    let only = tempfile::tempdir().unwrap();
    let c = only.path().join("x.contract.yomi");
    std::fs::write(&c, MESSY_CONTRACT).unwrap();
    let out = yomi(&["fmt", path(only.path())], None);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(&c).unwrap(), TIDY_CONTRACT);
}

#[test]
fn contract_files_from_stdin_and_with_errors() {
    let dir = tempfile::tempdir().unwrap();
    let contract = dir.path().join("main.contract.yomi");
    let out = yomi(
        &["fmt", "-", "--stdin-path", path(&contract)],
        Some(MESSY_CONTRACT),
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), TIDY_CONTRACT);

    std::fs::write(&contract, "contract main for main {\n    modifies\n}\n").unwrap();
    let out = yomi(&["fmt", path(&contract)], None);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("main.contract.yomi:2:"),
        "{}",
        text(&out.stderr)
    );
}

// @spec: cli-fmt.write-procedure cli-fmt.with-assign-ids
#[test]
fn fmt_keeps_the_bom_the_line_endings_and_the_stable_ids() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("c.script.yomi");
    std::fs::write(
        &file,
        "\u{feff}label start {\r\n  やあ #a1\r\n      end\r\n}\r\n",
    )
    .unwrap();
    let out = yomi(&["fmt", path(&file)], None);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "\u{feff}label start {\r\n    やあ #a1\r\n    end\r\n}\r\n"
    );

    let file = dir.path().join("d.script.yomi");
    std::fs::write(&file, "label start {\n  やあ\n      end\n}\n").unwrap();
    assert_eq!(yomi(&["fmt", path(&file)], None).status.code(), Some(0));
    assert_eq!(
        yomi(&["assign-ids", path(&file)], None).status.code(),
        Some(0)
    );
    let with_ids = std::fs::read_to_string(&file).unwrap();
    assert!(with_ids.contains("やあ #"), "{with_ids}");
    assert_eq!(
        yomi(&["fmt", "--check", path(&file)], None).status.code(),
        Some(0)
    );
}

// @spec: bare-call.at-optional
#[test]
fn fmt_puts_the_at_on_stop_commands_only_when_the_script_compiles() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    let script = |call: &str| {
        format!(
            "use std::flow\n\nfn f(a: int) -> int {{\n    return a\n}}\n\nlabel start {{\n    let mut xs = [1]\n    {call}\n    @xs.push(2)\n    flow::wait(1.0)\n    end\n}}\n"
        )
    };
    std::fs::write(&file, script("@f(1)")).unwrap();
    let out = yomi(&["fmt", "--stdout", path(&file)], None);
    assert_eq!(
        text(&out.stdout),
        script("f(1)").replace("    flow::wait", "    @flow::wait")
    );
    // `@g(1)` does not compile, so every `@` stays as written
    std::fs::write(&file, script("@g(1)")).unwrap();
    let out = yomi(&["fmt", "--stdout", path(&file)], None);
    assert_eq!(text(&out.stdout), script("@g(1)"));
}
