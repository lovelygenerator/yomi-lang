//! `yomi fix` (section 6.25 of `spec/host/06-cli/`).

use std::path::Path;
use std::process::{Command, Output};

fn yomi(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .env("YOMI_CLI_LANG", "en")
        .output()
        .expect("spawn yomi")
}

fn yomi_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .current_dir(dir)
        .args(args)
        .env("YOMI_CLI_LANG", "en")
        .output()
        .expect("spawn yomi")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8")
}

fn path(p: &Path) -> &str {
    p.to_str().expect("UTF-8 path")
}

// @spec: mut.fix
#[test]
fn check_and_write_fix_diagnostics_and_report_nothing_when_clean() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    let before = "fn count() -> int {\n    let x = 1\n    x = x + 1\n    return x\n}\n";
    let expected = "fn count() -> int {\n    let mut x = 1\n    x = x + 1\n    return x\n}\n";
    std::fs::write(&file, before).unwrap();

    let out = yomi(&["fix", "--check", path(&file)]);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("will fix assign_to_immutable"), "{stdout}");
    assert!(stdout.contains("would fix 1 places (1 files"), "{stdout}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

    let out = yomi(&["fix", path(&file)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("fixed assign_to_immutable"), "{stdout}");
    assert!(stdout.contains("fixed 1 places (1 files)"), "{stdout}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), expected);

    let out = yomi(&["fix", "--check", path(&file)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    assert!(text(&out.stdout).contains("nothing to fix"));

    let out = yomi(&["fix", path(&file)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    assert!(text(&out.stdout).contains("nothing to fix"));
}

#[test]
fn diff_prints_changed_lines_without_writing_for_same_and_different_line_counts() {
    let dir = tempfile::tempdir().unwrap();

    // Same line count: removes `mut` in place.
    let same = dir.path().join("same.yomi");
    let same_src = "fn value() -> int {\n    let mut x = 1\n    return x\n}\n";
    std::fs::write(&same, same_src).unwrap();

    let out = yomi(&["fix", "--diff", path(&same)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("will fix unused_mut"), "{stdout}");
    assert!(stdout.contains("--- "), "{stdout}");
    assert!(stdout.contains("+++ "), "{stdout}");
    assert!(stdout.contains("@@ 2 @@"), "{stdout}");
    assert!(stdout.contains("-    let mut x = 1"), "{stdout}");
    assert!(stdout.contains("+    let x = 1"), "{stdout}");
    assert!(stdout.contains("would fix 1 places"), "{stdout}");
    assert_eq!(std::fs::read_to_string(&same).unwrap(), same_src);

    // Different line count: inserts `use std::text` at top.
    let added = dir.path().join("added.yomi");
    let added_src = "fn trim(s: str) -> str {\n    return text::trim(s)\n}\n";
    std::fs::write(&added, added_src).unwrap();

    let out = yomi(&["fix", "--diff", path(&added)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("will fix module_not_imported"), "{stdout}");
    assert!(stdout.contains("+use std::text"), "{stdout}");
    assert_eq!(std::fs::read_to_string(&added).unwrap(), added_src);
}

// @spec: mut.fix cli-fix.repeat
#[test]
fn multiple_rounds_apply_cascading_fixes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    // Round 1 fixes `assign_to_immutable` on `a`; once the error is gone, round 2 sees `unused_mut` on `b`.
    let before =
        "fn calc() -> int {\n    let a = 1\n    let mut b = 2\n    a = a + b\n    return a\n}\n";
    let expected =
        "fn calc() -> int {\n    let mut a = 1\n    let b = 2\n    a = a + b\n    return a\n}\n";
    std::fs::write(&file, before).unwrap();

    let out = yomi(&["fix", path(&file)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("fixed assign_to_immutable"), "{stdout}");
    assert!(stdout.contains("fixed unused_mut"), "{stdout}");
    assert!(stdout.contains("fixed 2 places (1 files)"), "{stdout}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), expected);
}

#[test]
fn migrate_rewrites_str_methods_and_reports_unrewritable_places() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    let before = concat!(
        "fn measure(s: str) -> int {\n",
        "    return s.len()\n",
        "}\n",
        "\n",
        "fn shadowed(s: str, text: int) -> Option<int> {\n",
        "    let _ = text\n",
        "    return s.find(\"a\")\n",
        "}\n",
    );
    std::fs::write(&file, before).unwrap();

    // Without `--migrate`, nothing is rewritten.
    let out = yomi(&["fix", "--check", path(&file)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    assert!(text(&out.stdout).contains("nothing to fix"));

    // With `--migrate`, `s.len()` is rewritten, and the `s.find` beside the name `text` calls the command by another name.
    let out = yomi(&["fix", "--migrate", path(&file)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    let stdout = text(&out.stdout);
    let stderr = text(&out.stderr);
    assert!(stdout.contains("fixed str_unit_changed"), "{stdout}");
    assert!(stderr.is_empty(), "{stderr}");
    let after = std::fs::read_to_string(&file).unwrap();
    assert!(after.contains("s.graphemes().count()"), "{after}");
    assert!(after.contains("text_find(s, \"a\")"), "{after}");
    assert!(
        after.starts_with("use std::text::find as text_find\n"),
        "{after}"
    );
}

#[test]
fn migrate_rewrites_deprecated_pub_and_lists_the_other_deprecated_forms() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    let before = concat!(
        "pub(super) fn bonus() -> int {\n",
        "    3\n",
        "}\n",
        "\n",
        "label start {\n",
        "    let n = bonus()\n",
        "    let h = spawn {\n",
        "        return n\n",
        "    }\n",
        "    h.join()\n",
        "    end\n",
        "}\n",
    );
    std::fs::write(&file, before).unwrap();

    let out = yomi(&["fix", path(&file)]);
    assert!(text(&out.stdout).contains("nothing to fix"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

    let out = yomi(&["fix", "--migrate", path(&file)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    let stderr = text(&out.stderr);
    assert!(stderr.contains("main.yomi:7:13: warning"), "{stderr}");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        before.replace("pub(super)", "pub(crate)")
    );
}

// @spec: cli-fix.remaining-errors
#[test]
fn remaining_errors_keep_written_fixes_and_exit_with_code_1() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    let before = concat!(
        "fn broken() -> int {\n",
        "    let x = 1\n",
        "    x = x + 1\n",
        "    return \"not an int\"\n",
        "}\n",
    );
    std::fs::write(&file, before).unwrap();

    let out = yomi(&["fix", path(&file)]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stdout).contains("fixed assign_to_immutable"));
    assert!(!text(&out.stderr).is_empty());
    let after = std::fs::read_to_string(&file).unwrap();
    assert!(after.contains("let mut x = 1"), "{after}");
}

// @spec: cli-fix.outside-root
#[test]
fn project_default_root_and_error_cases() {
    // No paths and no yomi.toml -> fails with fix-no-paths.
    let empty = tempfile::tempdir().unwrap();
    let out = yomi_in(empty.path(), &["fix"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("give the scripts to fix"),
        "{}",
        text(&out.stderr)
    );

    // Project with yomi.toml -> fixes all scripts under modules.root.
    let proj = tempfile::tempdir().unwrap();
    let src_dir = proj.path().join("scripts");
    std::fs::create_dir(&src_dir).unwrap();
    std::fs::write(
        proj.path().join("yomi.toml"),
        "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[modules]\nroot = \"scripts\"\n",
    )
    .unwrap();
    let main = src_dir.join("main.yomi");
    std::fs::write(
        &main,
        "fn step() -> int {\n    let mut n = 3\n    return n\n}\n",
    )
    .unwrap();

    let out = yomi_in(proj.path(), &["fix"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(&main).unwrap(),
        "fn step() -> int {\n    let n = 3\n    return n\n}\n"
    );

    // Path outside `--root` -> fails.
    let outside = tempfile::tempdir().unwrap();
    let stray = outside.path().join("stray.yomi");
    std::fs::write(&stray, "fn f() -> int {\n    return 1\n}\n").unwrap();
    let out = yomi(&["fix", "--root", path(&src_dir), path(&stray)]);
    assert_eq!(out.status.code(), Some(1));

    // Missing `--decls` -> fails.
    let out = yomi(&[
        "fix",
        "--decls",
        path(&proj.path().join("missing.json")),
        path(&main),
    ]);
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn patterns_of_a_joined_fiber_are_rewritten_to_ok_and_err() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.yomi");
    let before = "label main() -> int {\n    let h = spawn work()\n    match h.join() {\n        Some(v) => return v,\n        None => return 0,\n    }\n}\n\nlabel work() -> int {\n    return 1\n}\n";
    std::fs::write(&file, before).unwrap();
    let out = yomi(&["fix", path(&file)]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let after = std::fs::read_to_string(&file).unwrap();
    assert_eq!(
        after,
        before.replace("Some(v)", "Ok(v)").replace("None", "Err(_)")
    );
}

// @spec: cli-fix.no-format cli-fix.unused-mut
#[test]
fn fix_keeps_the_layout_bom_and_line_endings_and_leaves_mut_while_errors_remain() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.yomi");
    std::fs::write(
        &file,
        "\u{feff}label start {\r\n      let mut   x = 1\r\n    assert(x == 1)\r\n    end\r\n}\r\n",
    )
    .unwrap();
    let out = yomi(&["fix", path(&file)]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "\u{feff}label start {\r\n      let x = 1\r\n    assert(x == 1)\r\n    end\r\n}\r\n"
    );

    let other = tempfile::tempdir().unwrap();
    let file = other.path().join("b.yomi");
    let source = "label start {\n    let mut x = 1\n    let y: int = \"a\"\n    assert(x == 1)\n    end\n}\n";
    std::fs::write(&file, source).unwrap();
    let out = yomi(&["fix", path(&file)]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), source);
}

// @spec: cli-fix.missing-dollar-compiles
#[test]
fn fix_adds_the_dollar_only_where_the_script_still_compiles() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.yomi");
    let before = "label start {\n    let name = \"x\"\n    assert(\"{name}\" != \"{name.len}\")\n    end\n}\n";
    std::fs::write(&file, before).unwrap();
    let out = yomi(&["fix", path(&file)]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        before.replace("{name}", "${name}")
    );
    let out = yomi(&["check", path(&file)]);
    assert!(
        text(&out.stderr).contains("write '${name.len}'"),
        "{}",
        text(&out.stderr)
    );
}
