//! `yomi release` (section 6.16 of `spec/host/06-cli/`).

use std::process::{Command, Output};

const GOOD: &str = "save var hp: int = 1\nlabel start {\n    one #a1\n    end\n}\n";

fn yomi(dir: &std::path::Path, args: &[&str]) -> Output {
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

// @spec: cli-release.ready-line
#[test]
fn release_freezes_when_every_check_passes_and_dry_run_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.script.yomi"), GOOD).unwrap();
    let out = yomi(dir.path(), &["release", "--dry-run"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!dir.path().join("schema").exists());
    let out = yomi(dir.path(), &["release"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(dir.path().join("schema/v1.schema.yomi").exists());
    assert!(text(&out.stdout).contains("ready for release"));
    // running again is fine (the frozen schema is up to date)
    assert_eq!(yomi(dir.path(), &["release"]).status.code(), Some(0));
}

// @spec: cli-release.exit-code cli-release.same-as-single
#[test]
fn release_requires_ids_only_with_the_option_and_stops_on_formatting() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.script.yomi"),
        "label start {\n    one\n    end\n}\n",
    )
    .unwrap();
    let out = yomi(dir.path(), &["release", "--require-ids"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("no stable ID"));
    assert!(!dir.path().join("schema").exists());
    // Without the option, lines without an ID are only reported
    let out = yomi(dir.path(), &["release"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("no stable ID"));
    assert!(dir.path().join("schema/v1.schema.yomi").exists());
    std::fs::remove_dir_all(dir.path().join("schema")).unwrap();
    std::fs::write(
        dir.path().join("main.script.yomi"),
        "label start {\n  one #a1\n  end\n}\n",
    )
    .unwrap();
    let out = yomi(dir.path(), &["release"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("needs formatting"));
    assert!(!dir.path().join("schema").exists());
}

#[test]
fn release_checks_that_saves_load() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.script.yomi"), GOOD).unwrap();
    std::fs::create_dir(dir.path().join("saves")).unwrap();
    std::fs::write(dir.path().join("saves/bad.sav"), b"garbage").unwrap();
    let out = yomi(dir.path(), &["release", "--saves", "saves"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("bad.sav"));
    assert!(!dir.path().join("schema").exists());
}

#[test]
fn saves_and_decls_can_be_used_together() {
    let dir = tempfile::tempdir().unwrap();
    let out = yomi(dir.path(), &["release", "--saves", "x", "--decls", "y"]);
    // Not an argument error (2): the declaration file is read and is missing
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn release_loads_real_save_and_persistent_files() {
    use std::io::Write;
    use std::process::Stdio;

    let dir = tempfile::tempdir().unwrap();
    let script = "save var hp: int = 1\npersistent var flag: bool = true\nlabel start {\n    one #a1\n    end\n}\n";
    std::fs::write(dir.path().join("main.script.yomi"), script).unwrap();
    std::fs::create_dir(dir.path().join("saves")).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args([
            "run",
            "main.script.yomi",
            "--persistent",
            "saves/persist.yomp",
        ])
        .current_dir(dir.path())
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
        .write_all(b":save saves/good.sav\n\n")
        .unwrap();
    let run_out = child.wait_with_output().unwrap();
    assert_eq!(run_out.status.code(), Some(0), "{}", text(&run_out.stderr));
    assert!(dir.path().join("saves/good.sav").exists());
    assert!(dir.path().join("saves/persist.yomp").exists());

    let out = yomi(dir.path(), &["release", "--saves", "saves"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("ready for release"));
}

#[test]
fn release_fails_on_warnings_unless_allowed_in_lints() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.script.yomi"),
        "label start {\n    let unused = 1\n    one #a1\n    end\n}\n",
    )
    .unwrap();
    let out = yomi(dir.path(), &["release", "--dry-run"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("unused"),
        "{}",
        text(&out.stderr)
    );

    std::fs::write(
        dir.path().join("yomi.toml"),
        "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[lints]\nunused_variable = \"allow\"\n",
    )
    .unwrap();
    let out = yomi(dir.path(), &["release", "--dry-run"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
}
