//! Dialects in a project: `[dialects]` of `yomi.toml` (sections 6.22 and 20 of `spec/host/`).

use std::path::Path;
use std::process::{Command, Output};

fn yomi(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .current_dir(dir)
        .env("YOMI_CLI_LANG", "en")
        .output()
        .expect("yomi を起動できる")
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).expect("UTF-8")
}

/// A converter for `name = number` lines (each becomes `fn name() -> int`).
const KV: &str = r#"use dialect

fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut core = ""
    let mut lines: list<int> = []
    let mut problems: list<dialect::Problem> = []
    let mut n = 0
    for line in input.src.lines() {
        n += 1
        let t = line.trim()
        if t == "" {
            continue
        }
        let parts = t.split("=")
        if parts.len() != 2 {
            problems.push(dialect::Problem::error(n, 1, "expected name = number"))
            continue
        }
        core = "${core}pub fn ${parts[0].trim()}() -> int {\n    return ${parts[1].trim()}\n}\n"
        lines.push(n)
        lines.push(n)
        lines.push(n)
    }
    let mut b = dialect::Builder::new()
    b.core = core
    b.lines = lines
    b.problems = problems
    return b.finish()
}

fn format(input: dialect::Input) -> Option<str> {
    let mut out = ""
    for line in input.src.lines() {
        let parts = line.split("=")
        if parts.len() == 2 {
            out = "${out}${parts[0].trim()} = ${parts[1].trim()}\n"
        } else {
            out = "${out}${line}\n"
        }
    }
    return Some(out)
}

fn tokens(input: dialect::Input) -> list<dialect::Token> {
    let mut out: list<dialect::Token> = []
    let mut n = 0
    for line in input.src.lines() {
        n += 1
        if line.len() > 0 {
            out.push(dialect::Token::new(n, 1, 1, dialect::TokenKind::Name))
        }
    }
    return out
}
"#;

fn project(toml_extra: &str, values: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        dir.path().join("yomi.toml"),
        format!("[project]\nname = \"game\"\nversion = \"0.1.0\"\n[modules]\nroot = \"src\"\nentry = \"main.yomi\"\n{toml_extra}"),
    )
    .unwrap();
    std::fs::write(src.join("kv.yomi"), KV).unwrap();
    std::fs::write(src.join("values.kv.yomi"), values).unwrap();
    std::fs::write(
        src.join("main.yomi"),
        "use values\n\nlabel start {\n    if values::a() + values::b() == 5 {\n        end\n    }\n}\n",
    )
    .unwrap();
    dir
}

const DIALECTS: &str = "[dialects]\nkv = \"kv\"\n";

// @spec: project-file.dialects dialect-tools.cli
#[test]
fn check_and_run_compile_dialect_files_with_their_converters() {
    let dir = project(DIALECTS, "a = 2\nb = 3\n");
    let out = yomi(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = yomi(dir.path(), &["run", "--auto"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
}

/// The declarations of a host with one stop command and no functions to run.
const HOST_DECLS: &str = r#"{ "format": "yomi-decls", "version": 3, "commands": [
    { "name": "stage::bgm", "kind": "stop", "params": [{ "name": "id", "type": "str" }], "returns": null }
] }"#;

// @spec: dialect-tools.cli-decls
#[test]
fn dialect_files_compile_in_a_project_with_a_declaration_file() {
    let dir = project(
        &format!("[host]\ndecls = \"host.decls.json\"\n{DIALECTS}"),
        "a = 2\nb=3\n",
    );
    std::fs::write(dir.path().join("host.decls.json"), HOST_DECLS).unwrap();
    std::fs::write(
        dir.path().join("src/main.yomi"),
        "use values\n\nlabel start {\n    if values::a() + values::b() == 5 {\n        @stage::bgm(\"town\")\n    }\n    end\n}\n",
    )
    .unwrap();
    for args in [
        &["check"][..],
        &["fix"],
        &["fmt", "src"],
        &["run", "--auto"],
    ] {
        let out = yomi(dir.path(), args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            text(&out.stderr)
        );
    }
    let written = std::fs::read_to_string(dir.path().join("src/values.kv.yomi")).unwrap();
    assert_eq!(written, "a = 2\nb = 3\n");

    // The whole declarations of the command (every package is there twice: declared, and to run the converters)
    std::fs::write(
        dir.path().join("host.decls.json"),
        yomi(dir.path(), &["decls"]).stdout,
    )
    .unwrap();
    std::fs::write(
        dir.path().join("src/main.yomi"),
        "use values\n\nlabel start {\n    if values::a() == 2 {\n        end\n    }\n}\n",
    )
    .unwrap();
    let out = yomi(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
}

#[test]
fn dialect_problems_point_at_the_dialect_file() {
    let dir = project(DIALECTS, "a = 2\nb 3\n");
    let out = yomi(dir.path(), &["check"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("src/values.kv.yomi:2:1: error:"), "{err}");
    assert!(err.contains("expected name = number"), "{err}");
}

#[test]
fn without_the_table_a_dialect_file_is_an_unknown_dsl() {
    let dir = project("", "a = 2\nb = 3\n");
    let out = yomi(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("kv"), "{}", text(&out.stderr));
}

// @spec: cli-fmt.dialects
#[test]
fn fmt_formats_dialect_files_with_the_converter() {
    let dir = project(DIALECTS, "a=2\nb   =  3\n");
    let out = yomi(dir.path(), &["fmt", "--check", "src"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("values.kv.yomi: needs formatting"), "{err}");
    let out = yomi(dir.path(), &["fmt", "src"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let written = std::fs::read_to_string(dir.path().join("src/values.kv.yomi")).unwrap();
    assert_eq!(written, "a = 2\nb = 3\n");
}

#[test]
fn fmt_formats_dialect_embeddings_with_the_converter() {
    let dir = project(DIALECTS, "a = 2\nb = 3\n");
    let main = dir.path().join("src/main.yomi");
    std::fs::write(
        &main,
        "use values\n\nscript kv {\n  c=4\n}\n\nlabel start {\n    if values::a() + c() == 6 {\n        end\n    }\n}\n",
    )
    .unwrap();
    let out = yomi(dir.path(), &["fmt", "--check", "src"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("main.yomi: needs formatting"), "{err}");
    let out = yomi(dir.path(), &["fmt", "src"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let written = std::fs::read_to_string(&main).unwrap();
    assert!(written.contains("script kv {\n    c = 4\n}\n"), "{written}");
    let out = yomi(dir.path(), &["fmt", "--check", "src"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = yomi(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
}

#[test]
fn reserved_dialect_names_are_project_file_errors() {
    let dir = project("[dialects]\nscript = \"kv\"\n", "a = 2\nb = 3\n");
    let out = yomi(dir.path(), &["check"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("yomi.toml"), "{err}");
    assert!(err.contains("reserved"), "{err}");
}

/// A project with a `main.yomi` and no dialect.
fn bare_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("yomi.toml"),
        "[project]\nname = \"game\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"main.yomi\"\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("main.yomi"), "label start {\n    end\n}\n").unwrap();
    dir
}

// @spec: cli-dialect.new.module cli-dialect.new.example cli-dialect.new.output dialect-tools.cli-dialect
#[test]
fn dialect_new_makes_a_working_dialect_and_its_case() {
    let dir = bare_project();
    let out = yomi(dir.path(), &["dialect", "new", "note"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let toml = std::fs::read_to_string(dir.path().join("yomi.toml")).unwrap();
    assert!(
        toml.ends_with("[dialects]\nnote = \"note_dialect\"\n"),
        "{toml}"
    );
    assert!(dir.path().join("note_dialect.yomi").is_file());
    let cases = dir.path().join("tests/dialects/note");
    assert!(cases.join("example.note.yomi").is_file());
    let expected = std::fs::read_to_string(cases.join("example.note.lowered")).unwrap();
    assert!(
        expected.starts_with("yomi-dialect-lowered 1\n--- core\npub fn hello() -> str {\n"),
        "{expected}"
    );
    // The project still compiles: the cases are not modules
    let out = yomi(dir.path(), &["check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let out = yomi(dir.path(), &["dialect", "test"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("1 passed, 0 failed"),
        "{}",
        text(&out.stdout)
    );
    // A second time keeps the files and the table
    let out = yomi(dir.path(), &["dialect", "new", "note"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("yomi.toml")).unwrap(),
        toml
    );
    // A reserved name
    let out = yomi(dir.path(), &["dialect", "new", "script"]);
    assert_eq!(out.status.code(), Some(2));
}

// @spec: cli-dialect.test.expected-file cli-dialect.test.examples
#[test]
fn dialect_test_compares_and_updates_the_expected_files() {
    let dir = bare_project();
    assert!(
        yomi(dir.path(), &["dialect", "new", "note"])
            .status
            .success()
    );
    let cases = dir.path().join("tests/dialects/note");
    std::fs::write(cases.join("example.note.yomi"), "hello = Hi!\n").unwrap();
    std::fs::write(cases.join("bad.note.yomi"), "oops\n").unwrap();
    let out = yomi(dir.path(), &["dialect", "test"]);
    assert_eq!(out.status.code(), Some(1));
    let err = text(&out.stderr);
    assert!(
        err.contains("example.note.yomi: error: the lowered result differs"),
        "{err}"
    );
    assert!(err.contains("+     return \"Hi!\""), "{err}");
    assert!(
        text(&out.stdout).contains("bad.note.yomi: no expected file yet"),
        "{}",
        text(&out.stdout)
    );
    let out = yomi(dir.path(), &["dialect", "test", "--update"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let bad = std::fs::read_to_string(cases.join("bad.note.lowered")).unwrap();
    assert_eq!(
        bad,
        "yomi-dialect-lowered 1\n--- core\n--- problems\n1:1: error: write `key = text`\n--- diagnostics\n"
    );
    assert!(yomi(dir.path(), &["dialect", "test"]).status.success());
    // An expected file without its case goes with --update
    std::fs::remove_file(cases.join("bad.note.yomi")).unwrap();
    let out = yomi(dir.path(), &["dialect", "test"]);
    assert!(
        text(&out.stdout).contains("no case for this expected file"),
        "{}",
        text(&out.stdout)
    );
    assert!(
        yomi(dir.path(), &["dialect", "test", "--update"])
            .status
            .success()
    );
    assert!(!cases.join("bad.note.lowered").exists());
    // A case may have a name that a dialect cannot have
    std::fs::write(cases.join("schema.note.yomi"), "hello = Hi!\n").unwrap();
    let out = yomi(dir.path(), &["dialect", "test", "--update"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(cases.join("schema.note.lowered").exists());
    // A dialect the project does not have
    assert_eq!(
        yomi(dir.path(), &["dialect", "test", "nope"]).status.code(),
        Some(2)
    );
}

/// A converter whose spans and line numbers do not fit.
const BROKEN: &str = r#"use dialect

fn lower(input: dialect::Input) -> dialect::Lowered {
    let span = dialect::Span::new(1, 1, 50, 1, 1, 1)
    let mut b = dialect::Builder::new()
    b.core = "fn a() {\n}\n"
    b.lines = [1, 9]
    b.spans = [span]
    return b.finish()
}
"#;

// @spec: cli-dialect.test.mapping-check
#[test]
fn dialect_test_fails_on_mappings_that_do_not_fit() {
    let dir = bare_project();
    let toml = dir.path().join("yomi.toml");
    let mut t = std::fs::read_to_string(&toml).unwrap();
    t.push_str("\n[dialects]\nbroken = \"broken\"\n");
    std::fs::write(&toml, t).unwrap();
    std::fs::write(dir.path().join("broken.yomi"), BROKEN).unwrap();
    let cases = dir.path().join("tests/dialects/broken");
    std::fs::create_dir_all(&cases).unwrap();
    std::fs::write(cases.join("one.broken.yomi"), "x\n").unwrap();
    let out = yomi(dir.path(), &["dialect", "test", "--update"]);
    assert_eq!(out.status.code(), Some(1));
    let err = text(&out.stderr);
    assert!(err.contains("line number 2 of the converter is 9"), "{err}");
    assert!(
        err.contains("span 1 of the converter is outside its line"),
        "{err}"
    );
}

// @spec: cli-dialect.expand.default
#[test]
fn dialect_lower_prints_the_core_source() {
    let dir = project("[dialects]\nkv = \"kv\"\n", "hp = 10\nmp = 5\n");
    let out = yomi(dir.path(), &["dialect", "lower", "src/values.kv.yomi"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "pub fn hp() -> int {\n    return 10\n}\npub fn mp() -> int {\n    return 5\n}\n"
    );
    let out = yomi(
        dir.path(),
        &["dialect", "lower", "--json", "src/values.kv.yomi"],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["lines"], serde_json::json!([1, 1, 1, 2, 2, 2]));
    assert_eq!(v["problems"], serde_json::json!([]));
    // Problems go to standard error, and a file that is not a dialect file is an error
    std::fs::write(dir.path().join("src/values.kv.yomi"), "hp\n").unwrap();
    let out = yomi(dir.path(), &["dialect", "lower", "src/values.kv.yomi"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("src/values.kv.yomi:1:1: error: expected name = number"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(
        yomi(dir.path(), &["dialect", "lower", "src/main.yomi"])
            .status
            .code(),
        Some(1)
    );
}

/// A project whose script calls the labels that a dialect file and an embedding declare.
#[test]
fn assign_ids_compiles_the_dialect_files() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    write(
        "yomi.toml",
        "[project]\nname = \"p\"\nversion = \"0.1.0\"\n\n[dialects]\nlb = \"conv\"\n",
    );
    write(
        "conv.yomi",
        "use dialect\n\npub fn lower(input: dialect::Input) -> dialect::Lowered {\n    let mut b = dialect::Builder::new()\n    b.line(1, \"use std::flow\")\n    for l in dialect::lines(input.src) {\n        b.line(l.number, \"pub label ${l.body}() {\")\n        b.line(l.number, \"    @flow::wait(1.0)\")\n        b.line(l.number, \"}\")\n    }\n    b.finish()\n}\n",
    );
    write("d.lb.yomi", "one\n");
    let host =
        "use std::flow\n\npub label zero() {\n    @flow::wait(1.0)\n}\n\nscript lb {\n    two\n}\n";
    write("host.yomi", host);
    write(
        "main.script.yomi",
        "use d\nuse host\n\nlabel start {\n    やあ\n    call d::one()\n    call host::two()\n}\n",
    );
    let o = yomi(dir.path(), &["check", "main.script.yomi"]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    let o = yomi(dir.path(), &["assign-ids", ".", "--seed", "1"]);
    assert!(o.status.success(), "{}", text(&o.stderr));
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    assert_eq!(read("main.script.yomi").matches(" #").count(), 3);
    assert_eq!(
        (read("d.lb.yomi").as_str(), read("host.yomi").as_str()),
        ("one\n", host)
    );
    let o = yomi(dir.path(), &["assign-ids", ".", "--check"]);
    assert!(o.status.success(), "{}", text(&o.stderr));
}

/// A converter whose core source does not end with a newline.
const NO_NEWLINE: &str = r#"use dialect

fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut b = dialect::Builder::new()
    b.core = "pub fn a() {\n}"
    b.lines = [1, 1]
    return b.finish()
}
"#;

// @spec: cli-dialect.test.directory cli-dialect.test.summary cli-dialect.test.exit-code cli-dialect.test.diagnostics cli-dialect.test.core-newline cli-dialect.test.no-spans cli-dialect.test.problems cli-dialect.test.failure
#[test]
fn dialect_test_reads_one_directory_for_each_dialect_and_writes_what_the_core_compiles_to() {
    let dir = bare_project();
    let out = yomi(dir.path(), &["dialect", "test"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        text(&out.stdout),
        "no dialect cases (tests/dialects does not exist)\n"
    );
    assert!(
        yomi(dir.path(), &["dialect", "new", "note"])
            .status
            .success()
    );
    let toml = dir.path().join("yomi.toml");
    let mut t = std::fs::read_to_string(&toml).unwrap();
    t.push_str("raw = \"raw\"\n");
    std::fs::write(&toml, t).unwrap();
    std::fs::write(dir.path().join("raw.yomi"), NO_NEWLINE).unwrap();
    let cases = dir.path().join("tests/dialects");
    std::fs::create_dir_all(cases.join("raw")).unwrap();
    std::fs::create_dir_all(cases.join(".hidden")).unwrap();
    std::fs::write(cases.join("raw/one.raw.yomi"), "x\n").unwrap();
    std::fs::write(cases.join("note/dup.note.yomi"), "hello = a\nhello = b\n").unwrap();
    std::fs::write(cases.join("note/bad.note.yomi"), "oops\n").unwrap();

    let out = yomi(dir.path(), &["dialect", "test", "--update"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "dialect cases: 4, 4 passed, 0 failed, 0 without an expected file\nexpected files: 3 written, 0 removed\n"
    );
    assert_eq!(
        std::fs::read_to_string(cases.join("note/dup.note.lowered")).unwrap(),
        "yomi-dialect-lowered 1\n--- core\npub fn hello() -> str {\n    return \"a\"\n}\npub fn hello() -> str {\n    return \"b\"\n}\n--- problems\n--- diagnostics\n2:5: error: the name 'hello' is already defined; use another name\n"
    );
    assert_eq!(
        std::fs::read_to_string(cases.join("note/bad.note.lowered")).unwrap(),
        "yomi-dialect-lowered 1\n--- core\n--- problems\n1:1: error: write `key = text`\n--- diagnostics\n"
    );
    assert_eq!(
        std::fs::read_to_string(cases.join("raw/one.raw.lowered")).unwrap(),
        "yomi-dialect-lowered 1\n--- core\npub fn a() {\n}\n\\ no newline at the end\n--- problems\n--- diagnostics\n"
    );
    // The expected files are in English whatever the display language is
    let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(["dialect", "test"])
        .current_dir(dir.path())
        .env("YOMI_CLI_LANG", "ja")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));

    // A directory of a dialect the project does not have, and a converter that cannot be used
    std::fs::create_dir_all(cases.join("ghost")).unwrap();
    let out = yomi(dir.path(), &["dialect", "test"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr)
            .contains("tests/dialects/ghost: error: the project has no dialect `ghost`"),
        "{}",
        text(&out.stderr)
    );
    assert!(
        text(&out.stdout).contains("dialect cases: 4, 4 passed, 1 failed"),
        "{}",
        text(&out.stdout)
    );
    std::fs::remove_dir(cases.join("ghost")).unwrap();
    std::fs::write(dir.path().join("raw.yomi"), "use nope_missing\n").unwrap();
    let out = yomi(dir.path(), &["dialect", "test"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("raw.yomi:1:5: error: unknown module 'nope_missing'"),
        "{}",
        text(&out.stderr)
    );
}

// @spec: cli-dialect.new.bad-name cli-dialect.new.manifest-line cli-dialect.expand.json cli-dialect.expand.unusable cli-dialect.expand.with-modules
#[test]
fn dialect_new_adds_one_line_and_lower_tells_the_mapping_as_json() {
    let dir = bare_project();
    for name in ["1bad", "dialect", "script"] {
        let out = yomi(dir.path(), &["dialect", "new", name]);
        assert_eq!(out.status.code(), Some(2), "{name}");
    }
    assert!(
        yomi(dir.path(), &["dialect", "new", "note"])
            .status
            .success()
    );
    let toml = dir.path().join("yomi.toml");
    let mut t = std::fs::read_to_string(&toml).unwrap();
    t.push_str("\n[time]\nsteps-per-second = 60\n");
    std::fs::write(&toml, &t).unwrap();
    assert!(
        yomi(dir.path(), &["dialect", "new", "memo"])
            .status
            .success()
    );
    assert_eq!(
        std::fs::read_to_string(&toml).unwrap(),
        t.replace(
            "note = \"note_dialect\"\n",
            "note = \"note_dialect\"\nmemo = \"memo_dialect\"\n"
        )
    );

    // A file under the case directory is lowered with the modules of the project
    let case = dir.path().join("tests/dialects/note/dup.note.yomi");
    std::fs::write(&case, "hello = a\nhello = b\n").unwrap();
    let out = yomi(
        dir.path(),
        &[
            "dialect",
            "lower",
            "tests/dialects/note/dup.note.yomi",
            "--json",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        json["core"],
        "pub fn hello() -> str {\n    return \"a\"\n}\npub fn hello() -> str {\n    return \"b\"\n}\n"
    );
    assert_eq!(json["lines"], serde_json::json!([1, 1, 1, 2, 2, 2]));
    assert_eq!(
        json["spans"][1],
        serde_json::json!({"core_line": 4, "core_col": 4, "core_len": 5, "line": 2, "col": 1, "len": 5})
    );
    assert_eq!(json["problems"], serde_json::json!([]));
    assert_eq!(json["mapping_errors"], serde_json::json!([]));
    assert_eq!(
        json["diagnostics"],
        serde_json::json!([{"line": 2, "col": 5, "severity": "error", "code": "duplicate_name",
            "message": "the name 'hello' is already defined; use another name"}])
    );
    std::fs::write(&case, "oops\n").unwrap();
    let out = yomi(
        dir.path(),
        &[
            "dialect",
            "lower",
            "tests/dialects/note/dup.note.yomi",
            "--json",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        json["problems"],
        serde_json::json!([{"line": 1, "col": 1, "severity": "error", "message": "write `key = text`", "fixes": []}])
    );

    std::fs::write(dir.path().join("note_dialect.yomi"), "use nope_missing\n").unwrap();
    let out = yomi(
        dir.path(),
        &["dialect", "lower", "tests/dialects/note/dup.note.yomi"],
    );
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stdout), "");
    assert!(
        text(&out.stderr).contains("note_dialect.yomi:1:5: error: unknown module 'nope_missing'"),
        "{}",
        text(&out.stderr)
    );
}
