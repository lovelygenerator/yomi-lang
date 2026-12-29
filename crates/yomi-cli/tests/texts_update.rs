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

// @spec: cli-texts.update.output texts-update.match texts-update.rekey cli-texts.update.dry-run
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

// @spec: texts-update.add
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

// @spec: cli-texts.update.exit-code
#[test]
fn update_fails_for_a_script_that_does_not_compile_or_a_table_it_cannot_read() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.script.yomi"),
        "label start {\n  let x: int = \"a\"\n}\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("en.texts"), "").unwrap();
    let out = yomi(
        dir.path(),
        &["texts", "update", "main.script.yomi", "en.texts"],
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));

    std::fs::write(
        dir.path().join("main.script.yomi"),
        "label start {\n  こんにちは\n}\n",
    )
    .unwrap();
    let out = yomi(
        dir.path(),
        &["texts", "update", "main.script.yomi", "none.texts"],
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    std::fs::write(dir.path().join("en.texts"), "").unwrap();
    let out = yomi(
        dir.path(),
        &["texts", "update", "main.script.yomi", "en.texts"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
}

// @spec: cli-texts.check.args cli-texts.update.args
#[test]
fn check_and_update_take_the_entry_file_the_table_and_the_module_directory() {
    let dir = tempfile::tempdir().unwrap();
    let mods = dir.path().join("mods");
    std::fs::create_dir_all(mods.join("town")).unwrap();
    std::fs::write(
        mods.join("main.script.yomi"),
        "use town::gate\n\nlabel start {\n  やあ #a1\n  jump gate::start\n}\n",
    )
    .unwrap();
    std::fs::write(
        mods.join("town/gate.script.yomi"),
        "label start {\n  門だ #g1\n  end\n}\n",
    )
    .unwrap();
    let args = ["mods/main.script.yomi", "--root", "mods"];
    let out = yomi(dir.path(), &[&["texts", "template"], &args[..]].concat());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let table = text(&out.stdout);
    assert!(table.contains("town::gate::start#g1\t門だ"), "{table}");
    std::fs::write(dir.path().join("en.texts"), &table).unwrap();
    let with_table = ["mods/main.script.yomi", "en.texts", "--root", "mods"];
    let out = yomi(dir.path(), &[&["texts", "check"], &with_table[..]].concat());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "the text table matches the script\n");
    let out = yomi(
        dir.path(),
        &[&["texts", "update"], &with_table[..]].concat(),
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        text(&out.stdout),
        "text table update: 0 moved, 0 added, 0 kept without a line\n"
    );
    // Without the directory the other module is not found
    let out = yomi(
        dir.path(),
        &["texts", "check", "mods/town/gate.script.yomi", "en.texts"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_ne!(text(&out.stdout), "the text table matches the script\n");
}
