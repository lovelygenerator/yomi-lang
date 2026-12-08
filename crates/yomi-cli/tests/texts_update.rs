//! `yomi texts update` (section 6.7 of `spec/host/06-cli/`).

use std::process::{Command, Output};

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

const BEFORE: &str = "label start {\n  おはよう、旅人さん\n  今日はいい天気ですね\n  end\n}\n";
const AFTER: &str = "label start {\n  おはよう、旅人さん\n  今日はあいにくの雨ですね\n  end\n}\n";

#[test]
fn an_edited_line_moves_its_item_and_stays_stale() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("main.script.yomi");
    std::fs::write(&script, BEFORE).unwrap();
    let out = yomi(
        dir.path(),
        &[
            "texts",
            "template",
            "main.script.yomi",
            "--text-language",
            "en",
        ],
    );
    assert_eq!(out.status.code(), Some(0));
    let table = dir.path().join("en.texts");
    std::fs::write(&table, text(&out.stdout)).unwrap();
    assert_eq!(
        yomi(
            dir.path(),
            &["texts", "check", "main.script.yomi", "en.texts"]
        )
        .status
        .code(),
        Some(0)
    );
    std::fs::write(&script, AFTER).unwrap();
    let before = std::fs::read_to_string(&table).unwrap();
    // The dry run changes nothing
    let out = yomi(
        dir.path(),
        &[
            "texts",
            "update",
            "main.script.yomi",
            "en.texts",
            "--dry-run",
        ],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains(" -> "), "{}", text(&out.stdout));
    assert_eq!(std::fs::read_to_string(&table).unwrap(), before);
    // The real run moves the item
    let out = yomi(
        dir.path(),
        &["texts", "update", "main.script.yomi", "en.texts"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("1 moved, 0 added"));
    assert_ne!(std::fs::read_to_string(&table).unwrap(), before);
    // It matches the script again, but the edited line is reported as stale
    let out = yomi(
        dir.path(),
        &["texts", "check", "main.script.yomi", "en.texts"],
    );
    let err = text(&out.stderr);
    assert!(err.contains("has changed since"), "{err}");
    assert!(
        !err.contains("no translation") && !err.contains("is not used"),
        "{err}"
    );
    // Running it again changes nothing
    let after = std::fs::read_to_string(&table).unwrap();
    let out = yomi(
        dir.path(),
        &["texts", "update", "main.script.yomi", "en.texts"],
    );
    assert!(text(&out.stdout).contains("0 moved, 0 added"));
    assert_eq!(std::fs::read_to_string(&table).unwrap(), after);
}

#[test]
fn new_lines_are_added_and_unpaired_items_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.script.yomi"), BEFORE).unwrap();
    let out = yomi(dir.path(), &["texts", "template", "main.script.yomi"]);
    std::fs::write(dir.path().join("en.texts"), text(&out.stdout)).unwrap();
    // One line is added and one is edited: the numbers differ, so nothing is paired
    std::fs::write(
        dir.path().join("main.script.yomi"),
        "label start {\n  おはよう、旅人さん\n  今日はあいにくの雨ですね\n  さようなら\n  end\n}\n",
    )
    .unwrap();
    let out = yomi(
        dir.path(),
        &["texts", "update", "main.script.yomi", "en.texts"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("0 moved, 2 added, 1 kept"),
        "{}",
        text(&out.stdout)
    );
}
