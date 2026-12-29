//! `yomi new`, `yomi new --file`, `yomi init` and `yomi verify --init` (sections 6.33 and 6.27 of `spec/host/06-cli/`).

use std::path::Path;
use std::process::{Command, Output};

fn yomi(dir: &Path, lang: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .current_dir(dir)
        .env("YOMI_CLI_LANG", lang)
        .output()
        .expect("yomi を起動できる")
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).expect("UTF-8")
}

fn ok(out: &Output, what: &str) {
    assert!(
        out.status.success(),
        "{what}: {}\n{}",
        text(&out.stdout),
        text(&out.stderr)
    );
}

// @spec: cli-new.formatted cli-new.language
#[test]
fn every_template_passes_check_test_and_fmt_in_both_languages() {
    for lang in ["en", "ja"] {
        for template in ["game", "script", "flow", "lib"] {
            let tmp = tempfile::tempdir().unwrap();
            let what = format!("{template} ({lang})");
            ok(
                &yomi(tmp.path(), lang, &["new", "my-app", "--template", template]),
                &what,
            );
            let dir = tmp.path().join("my-app");
            let toml = std::fs::read_to_string(dir.join("yomi.toml")).unwrap();
            assert!(toml.starts_with("[project]\nname = \"my_app\"\n"), "{toml}");
            let check = yomi(&dir, lang, &["check"]);
            ok(&check, &what);
            assert!(
                !text(&check.stdout).contains("warning"),
                "{what}: {}",
                text(&check.stdout)
            );
            ok(&yomi(&dir, lang, &["test"]), &what);
            ok(&yomi(&dir, lang, &["fmt", "--check", "."]), &what);
            if template == "flow" {
                ok(&yomi(&dir, lang, &["verify"]), &what);
            }
            let readme = std::fs::read_to_string(dir.join("README.md")).unwrap();
            assert!(readme.starts_with("# my_app\n"), "{what}: {readme}");
        }
    }
}

fn no_warnings(out: &Output, what: &str) {
    ok(out, what);
    assert!(
        !["warning", "警告"]
            .iter()
            .any(|w| text(&out.stdout).contains(w) || text(&out.stderr).contains(w)),
        "{what}: {}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
}

// @spec: cli-add.kinds
#[test]
fn every_file_kind_passes_check_test_fmt_and_verify_in_every_template() {
    for lang in ["en", "ja"] {
        for template in ["game", "script", "flow", "lib"] {
            let tmp = tempfile::tempdir().unwrap();
            let what = format!("{template} ({lang})");
            ok(
                &yomi(tmp.path(), lang, &["new", "app", "--template", template]),
                &what,
            );
            let dir = tmp.path().join("app");
            for (kind, name) in [
                ("module", "combat"),
                ("script", "quest::forest"),
                ("test", "combat"),
                ("test", "quest::forest"),
                ("contract", "quest::forest"),
            ] {
                ok(
                    &yomi(&dir, lang, &["new", "--file", kind, name]),
                    &format!("{what}: {kind} {name}"),
                );
            }
            for path in [
                "combat.yomi",
                "quest/forest.script.yomi",
                "tests/combat.yomi",
                "tests/quest/forest.yomi",
                "quest/forest.contract.yomi",
            ] {
                assert!(dir.join(path).is_file(), "{what}: {path}");
            }
            no_warnings(&yomi(&dir, lang, &["check"]), &what);
            let test = yomi(&dir, lang, &["test"]);
            no_warnings(&test, &what);
            for name in ["combat_works", "forest_works", "add_returns_the_sum"] {
                assert!(
                    text(&test.stdout).contains(name),
                    "{what}: {}",
                    text(&test.stdout)
                );
            }
            ok(&yomi(&dir, lang, &["fmt", "--check", "."]), &what);
            ok(
                &yomi(
                    &dir,
                    lang,
                    &[
                        "verify",
                        "quest/forest.script.yomi",
                        "--contract",
                        "quest/forest.contract.yomi",
                    ],
                ),
                &what,
            );
        }
    }
}

// @spec: cli-add.exists cli-add.missing-target cli-add.module-name
#[test]
fn a_file_is_refused_when_it_exists_has_no_target_or_has_a_bad_name() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(
        yomi(tmp.path(), "en", &["new", "--file", "module", "combat"])
            .status
            .code(),
        Some(2),
        "no project"
    );
    ok(&yomi(tmp.path(), "en", &["new", "g"]), "new");
    let dir = tmp.path().join("g");
    ok(
        &yomi(&dir, "en", &["new", "--file", "module", "combat"]),
        "module",
    );
    for args in [
        ["new", "--file", "module", "combat"],
        ["new", "--file", "script", "combat"],
        ["new", "--file", "test", "nope"],
        ["new", "--file", "contract", "nope"],
        ["new", "--file", "module", "a::fn"],
        ["new", "--file", "module", "quest/forest"],
    ] {
        assert_eq!(yomi(&dir, "en", &args).status.code(), Some(2), "{args:?}");
    }
    ok(
        &yomi(&dir, "en", &["new", "--file", "test", "combat"]),
        "test",
    );
    assert_eq!(
        yomi(&dir, "en", &["new", "--file", "test", "combat"])
            .status
            .code(),
        Some(2)
    );
}

fn json_of(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out.stdout)))
}

// @spec: cli-new.dry-run cli-new.json cli-new.json.files
#[test]
fn dry_run_writes_nothing_and_json_lists_the_files_with_their_texts() {
    let tmp = tempfile::tempdir().unwrap();
    let out = yomi(tmp.path(), "en", &["new", "g", "--dry-run"]);
    ok(&out, "dry run");
    assert!(
        text(&out.stdout).contains("would create g/main.yomi"),
        "{}",
        text(&out.stdout)
    );
    assert!(!tmp.path().join("g").exists());

    let out = yomi(tmp.path(), "en", &["new", "g", "--json", "--dry-run"]);
    ok(&out, "json dry run");
    let v = json_of(&out);
    assert_eq!(v["dry_run"], true);
    assert_eq!(v["files"][0]["path"], "g/yomi.toml");
    assert_eq!(v["files"][0]["action"], "create");
    assert!(
        v["files"][1]["text"]
            .as_str()
            .unwrap()
            .contains("label start")
    );
    assert_eq!(
        v["next"],
        serde_json::json!(["cd g && yomi run", "cd g && yomi test"])
    );
    assert!(!tmp.path().join("g").exists());

    let out = yomi(tmp.path(), "en", &["new", "g", "--json"]);
    ok(&out, "json");
    assert_eq!(json_of(&out)["dry_run"], false);
    let dir = tmp.path().join("g");
    assert!(dir.join("main.yomi").is_file());

    // init reports a file it keeps
    let other = tmp.path().join("other");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("main.yomi"), "label start {\n}\n").unwrap();
    let v = json_of(&yomi(&other, "en", &["init", "--json", "--dry-run"]));
    assert_eq!(v["files"][1]["path"], "main.yomi");
    assert_eq!(v["files"][1]["action"], "keep");
    assert_eq!(v["next"][0], "yomi run");
    assert!(!other.join("yomi.toml").exists());

    let v = json_of(&yomi(
        &dir,
        "en",
        &[
            "new",
            "--file",
            "script",
            "quest::forest",
            "--json",
            "--dry-run",
        ],
    ));
    assert_eq!(v["files"][0]["path"], "quest/forest.script.yomi");
    assert_eq!(
        v["next"],
        serde_json::json!(["yomi check", "yomi run quest/forest.script.yomi"])
    );
    assert!(!dir.join("quest").exists());

    ok(
        &yomi(&dir, "en", &["new", "--file", "script", "quest::forest"]),
        "script",
    );
    let v = json_of(&yomi(
        &dir,
        "en",
        &[
            "verify",
            "--init",
            "--json",
            "--dry-run",
            "quest/forest.script.yomi",
        ],
    ));
    assert_eq!(v["files"][0]["path"], "quest/forest.contract.yomi");
    assert!(
        v["files"][0]["text"]
            .as_str()
            .unwrap()
            .contains("contract forest for quest::forest")
    );
    assert_eq!(
        v["next"],
        serde_json::json!([
            "yomi verify quest/forest.script.yomi --contract quest/forest.contract.yomi"
        ])
    );
    assert!(!dir.join("quest/forest.contract.yomi").exists());
}

#[test]
fn new_refuses_a_path_that_exists_and_init_one_with_a_project() {
    let tmp = tempfile::tempdir().unwrap();
    ok(&yomi(tmp.path(), "en", &["new", "game"]), "new");
    assert_eq!(
        yomi(tmp.path(), "en", &["new", "game"]).status.code(),
        Some(2)
    );
    assert_eq!(
        yomi(&tmp.path().join("game"), "en", &["init"])
            .status
            .code(),
        Some(2)
    );
    // init keeps the files that exist
    let other = tmp.path().join("other");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("main.yomi"), "label start {\n}\n").unwrap();
    let out = yomi(&other, "en", &["init", "--template", "script"]);
    ok(&out, "init");
    assert!(other.join("yomi.toml").is_file());
    assert!(other.join("main.script.yomi").is_file());
    assert_eq!(
        std::fs::read_to_string(other.join("main.yomi")).unwrap(),
        "label start {\n}\n"
    );
}

#[test]
fn a_name_that_cannot_be_a_package_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(
        yomi(tmp.path(), "en", &["new", "9lives"]).status.code(),
        Some(2)
    );
    assert_eq!(
        yomi(tmp.path(), "en", &["new", "x", "--name", "Bad"])
            .status
            .code(),
        Some(2)
    );
    assert!(!tmp.path().join("x").exists());
    ok(
        &yomi(tmp.path(), "en", &["new", "9lives", "--name", "lives"]),
        "named",
    );
}

// @spec: cli-verify.init.output
#[test]
fn verify_init_writes_the_flow_contract_without_its_invariant() {
    let tmp = tempfile::tempdir().unwrap();
    ok(
        &yomi(tmp.path(), "en", &["new", "flow", "--template", "flow"]),
        "new",
    );
    let dir = tmp.path().join("flow");
    let made = std::fs::read_to_string(dir.join("main.contract.yomi")).unwrap();
    std::fs::remove_file(dir.join("main.contract.yomi")).unwrap();
    ok(&yomi(&dir, "en", &["verify", "--init"]), "init");
    let skeleton = std::fs::read_to_string(dir.join("main.contract.yomi")).unwrap();
    let body = |s: &str| -> Vec<String> {
        s.lines()
            .filter(|l| !l.starts_with("//") && !l.contains("invariant"))
            .map(str::to_string)
            .collect()
    };
    assert_eq!(body(&skeleton), body(&made), "{skeleton}");
    assert!(
        skeleton.contains("    input review::ask = \"Pass\"\n    input review::ask = \"Fail\"\n")
    );
    ok(&yomi(&dir, "en", &["verify"]), "verify");
    // It does not write over a contract
    assert_eq!(
        yomi(&dir, "en", &["verify", "--init"]).status.code(),
        Some(1)
    );
}

// @spec: cli-verify.init.name
#[test]
fn verify_init_writes_event_names_and_labels() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join("wait.script.yomi"),
        "use std::event\n\nlabel start {\n    let r = @event::wait([\"go\", \"stop\"]) #wait\n    match r {\n        Arrived(\"go\", _) => jump done\n        _ => end\n    }\n}\n\nlabel done {\n    Done. #done\n}\n",
    )
    .unwrap();
    ok(
        &yomi(tmp.path(), "en", &["verify", "--init", "wait.script.yomi"]),
        "init",
    );
    let skeleton = std::fs::read_to_string(tmp.path().join("wait.contract.yomi")).unwrap();
    assert!(
        skeleton.ends_with(
            "contract wait for wait {\n    reach done\n    can always end\n    event go\n    event stop\n}\n"
        ),
        "{skeleton}"
    );
}

// @spec: cli-new.output cli-new.json.next cli-new.exit-code
#[test]
fn new_lists_the_files_it_wrote_and_the_next_command() {
    let tmp = tempfile::tempdir().unwrap();
    let out = yomi(tmp.path(), "en", &["new", "my-app"]);
    ok(&out, "new");
    assert_eq!(
        text(&out.stdout),
        "created my-app/yomi.toml\ncreated my-app/main.yomi\ncreated my-app/README.md\nnext: cd my-app && yomi run / cd my-app && yomi test\n"
    );

    let json = json_of(&yomi(tmp.path(), "en", &["new", "other", "--json"]));
    assert_eq!(
        json["next"],
        serde_json::json!(["cd other && yomi run", "cd other && yomi test"])
    );

    // a file where the directory should be: nothing can be written
    std::fs::write(tmp.path().join("blocker"), "x").unwrap();
    let out = yomi(tmp.path(), "en", &["new", "blocker/app"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
}

// @spec: cli-add.root cli-add.next-command cli-add.language
#[test]
fn a_file_goes_under_the_module_root_and_tells_the_next_command_in_the_display_language() {
    let tmp = tempfile::tempdir().unwrap();
    ok(&yomi(tmp.path(), "en", &["new", "g"]), "new");
    let dir = tmp.path().join("g");
    std::fs::create_dir(dir.join("src")).unwrap();
    std::fs::rename(dir.join("main.yomi"), dir.join("src/main.yomi")).unwrap();
    let toml = std::fs::read_to_string(dir.join("yomi.toml")).unwrap();
    std::fs::write(
        dir.join("yomi.toml"),
        toml.replace("[modules]\n", "[modules]\nroot = \"src\"\n"),
    )
    .unwrap();

    let out = yomi(&dir, "en", &["new", "--file", "module", "game::items"]);
    ok(&out, "module");
    assert_eq!(
        text(&out.stdout),
        "created src/game/items.yomi\nnext: yomi check / yomi test\n"
    );
    let module = std::fs::read_to_string(dir.join("src/game/items.yomi")).unwrap();
    assert!(module.contains("`use game::items`"), "{module}");

    let out = yomi(&dir, "en", &["new", "--file", "script", "intro"]);
    assert_eq!(
        text(&out.stdout),
        "created src/intro.script.yomi\nnext: yomi check / yomi run src/intro.script.yomi\n"
    );
    let out = yomi(&dir, "en", &["new", "--file", "test", "game::items"]);
    assert_eq!(
        text(&out.stdout),
        "created src/tests/game/items.yomi\nnext: yomi test\n"
    );
    let out = yomi(&dir, "en", &["new", "--file", "contract", "game::items"]);
    assert_eq!(
        text(&out.stdout),
        "created src/game/items.contract.yomi\nnext: yomi verify src/game/items.yomi --contract src/game/items.contract.yomi\n"
    );

    let out = yomi(&dir, "ja", &["new", "--file", "module", "game::bag"]);
    assert_eq!(
        text(&out.stdout),
        "src/game/bag.yomi を作りました\n次は：yomi check / yomi test\n"
    );
    let module = std::fs::read_to_string(dir.join("src/game/bag.yomi")).unwrap();
    assert!(module.starts_with("//! モジュール game::bag。"), "{module}");

    ok(
        &yomi(tmp.path(), "en", &["new", "l", "--template", "lib"]),
        "lib",
    );
    let lib = tmp.path().join("l");
    ok(
        &yomi(&lib, "en", &["new", "--file", "module", "util::math"]),
        "lib module",
    );
    let module = std::fs::read_to_string(lib.join("util/math.yomi")).unwrap();
    assert!(module.contains("`use crate::util::math`"), "{module}");
}

// @spec: cli-verify.init.comment
#[test]
fn verify_init_starts_the_contract_with_a_comment_in_the_display_language() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(
        tmp.path().join("main.yomi"),
        "label start {\n    @ui::say(\"a\")\n    end\n}\n",
    )
    .unwrap();
    for (lang, first) in [
        (
            "en",
            "// A skeleton of a contract written by yomi verify --init. Add invariant and requires lines, and edit the input lines.\n",
        ),
        (
            "ja",
            "// yomi verify --init が書いた契約の骨組み。invariant・requires の行を足し、input の行を直す。\n",
        ),
    ] {
        ok(
            &yomi(tmp.path(), lang, &["verify", "--init", "main.yomi"]),
            lang,
        );
        let file = tmp.path().join("main.contract.yomi");
        let skeleton = std::fs::read_to_string(&file).unwrap();
        assert!(skeleton.starts_with(first), "{skeleton}");
        assert!(
            skeleton.ends_with("contract main for main {\n    can always end\n}\n"),
            "{skeleton}"
        );
        std::fs::remove_file(file).unwrap();
    }
}
