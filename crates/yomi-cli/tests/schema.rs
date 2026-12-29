//! `yomi schema freeze`, `yomi schema extract` and `yomi migrate-init` (sections 6.14 and 6.15 of `spec/host/06-cli/`).

use std::process::{Command, Output};

const V1: &str = "struct Item { id: str }\nsave var hp: int = 1\nsave var bag: list<Item> = []\nlabel start {\n    end\n}\n";
const V2: &str = "struct Item { id: str, n: int }\nsave var hp: float = 1.0\nsave var bag: list<Item> = []\nlabel start {\n    end\n}\n";

fn yomi(dir: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .current_dir(dir)
        .env("YOMI_CLI_LANG", "en")
        .output()
        .expect("yomi を起動できる")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8")
}

// @spec: cli-schema.freeze.output cli-schema.freeze.exists
#[test]
fn freeze_writes_the_file_once_and_reports_up_to_date() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), V1).unwrap();
    let out = yomi(dir.path(), &["schema", "freeze"]);
    assert_eq!(out.status.code(), Some(0));
    let frozen = std::fs::read_to_string(dir.path().join("schema/v1.schema.yomi")).unwrap();
    assert!(frozen.starts_with("schema 1 hash \""));
    assert!(frozen.contains("    save var hp: int\n"));
    let out = yomi(dir.path(), &["schema", "freeze"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(text(&out.stdout).contains("up to date"));
    // The frozen schema is accepted by `check`, and the scripts are unchanged
    let out = yomi(dir.path(), &["check", "main.yomi"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
}

#[test]
fn changed_schema_after_freeze_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), V1).unwrap();
    assert_eq!(
        yomi(dir.path(), &["schema", "freeze"]).status.code(),
        Some(0)
    );
    std::fs::write(dir.path().join("main.yomi"), V2).unwrap();
    let out = yomi(dir.path(), &["schema", "freeze"]);
    assert_eq!(out.status.code(), Some(1));
}

// @spec: cli-migrate-init.write cli-migrate-init.type-changed
#[test]
fn migrate_init_prints_or_appends_a_comment_template() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), V1).unwrap();
    assert_eq!(
        yomi(dir.path(), &["schema", "freeze"]).status.code(),
        Some(0)
    );
    std::fs::write(dir.path().join("main.yomi"), V2).unwrap();
    let out = yomi(dir.path(), &["migrate-init"]);
    assert_eq!(out.status.code(), Some(0));
    let template = text(&out.stdout);
    assert!(template.starts_with("migrate 2 {\n"));
    assert!(template.contains("    // convert v1::main::hp: int -> float = |v| v\n"));
    assert!(!dir.path().join("save.migrations.yomi").exists());
    assert_eq!(
        yomi(dir.path(), &["migrate-init", "--write"]).status.code(),
        Some(0)
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("save.migrations.yomi")).unwrap(),
        template
    );
    // migrate 2 now exists
    assert_eq!(yomi(dir.path(), &["migrate-init"]).status.code(), Some(1));
    // and freezing the new version works
    assert_eq!(
        yomi(dir.path(), &["schema", "freeze"]).status.code(),
        Some(0)
    );
    assert!(dir.path().join("schema/v2.schema.yomi").exists());
}

// @spec: cli-migrate-init.errors
#[test]
fn migrate_init_without_a_frozen_schema_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), V1).unwrap();
    assert_eq!(yomi(dir.path(), &["migrate-init"]).status.code(), Some(1));
}

// @spec: cli-schema.extract.bad-file
#[test]
fn extract_rejects_broken_files_and_existing_outputs() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("bad.sav"), b"not a save").unwrap();
    let out = yomi(dir.path(), &["schema", "extract", "bad.sav"]);
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn old_file_names_are_errors() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), V1).unwrap();
    assert_eq!(
        yomi(dir.path(), &["schema", "freeze"]).status.code(),
        Some(0)
    );
    std::fs::rename(
        dir.path().join("schema/v1.schema.yomi"),
        dir.path().join("schema/v1.yomi"),
    )
    .unwrap();
    std::fs::write(dir.path().join("migrations.yomi"), "").unwrap();
    let out = yomi(dir.path(), &["check", "main.yomi"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    let lines: Vec<&str> = err.lines().collect();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("schema/v1.yomi:1:1: error")),
        "{err}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("migrations.yomi:1:1: error")),
        "{err}"
    );
}

// @spec: cli-root.migration-files
#[test]
fn a_second_or_nested_migrations_file_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), V1).unwrap();
    std::fs::write(dir.path().join("a.migrations.yomi"), "").unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/b.migrations.yomi"), "").unwrap();
    let out = yomi(dir.path(), &["check", "main.yomi"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("sub/b.migrations.yomi"),
        "{}",
        text(&out.stderr)
    );
}

// @spec: cli-schema.extract.output cli-schema.extract.contents
#[test]
fn extract_writes_schema_from_real_save_and_rejects_existing_output_or_missing_input() {
    use std::io::Write;
    use std::process::Stdio;

    let dir = tempfile::tempdir().unwrap();
    let script = "save var hp: int = 10\npersistent var seen_intro: bool = true\nlabel start {\n    hello #h1\n    end\n}\n";
    std::fs::write(dir.path().join("main.script.yomi"), script).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(["run", "main.script.yomi", "--persistent", "p.yomp"])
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
        .write_all(b":save s.sav\n:quit\n")
        .unwrap();
    let run_out = child.wait_with_output().unwrap();
    assert_eq!(run_out.status.code(), Some(0), "{}", text(&run_out.stderr));
    assert!(dir.path().join("s.sav").exists());

    // Extract to stdout.
    let out = yomi(dir.path(), &["schema", "extract", "s.sav"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let extracted = text(&out.stdout);
    assert!(extracted.starts_with("schema 1 hash \""), "{extracted}");
    assert!(extracted.contains("save var hp: int"), "{extracted}");

    // Extract with `--out` writes the file, and refuses to overwrite an existing file.
    let out = yomi(
        dir.path(),
        &["schema", "extract", "s.sav", "--out", "v1.schema.yomi"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("v1.schema.yomi")).unwrap(),
        extracted
    );

    let out = yomi(
        dir.path(),
        &["schema", "extract", "s.sav", "--out", "v1.schema.yomi"],
    );
    assert_eq!(out.status.code(), Some(1));

    // Missing input file fails.
    let out = yomi(dir.path(), &["schema", "extract", "missing.sav"]);
    assert_eq!(out.status.code(), Some(1));
}

// @spec: cli-migrate-init.no-difference
#[test]
fn migrate_init_reports_no_changes_and_appends_to_existing_migrations_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), V1).unwrap();
    assert_eq!(
        yomi(dir.path(), &["schema", "freeze"]).status.code(),
        Some(0)
    );

    // No changes since freeze -> migrate-init succeeds and reports nothing changed.
    let out = yomi(dir.path(), &["migrate-init"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        !text(&out.stdout).contains("migrate 2"),
        "{}",
        text(&out.stdout)
    );

    // V1 -> V2 writes initial save.migrations.yomi, then V2 -> V3 appends to it.
    std::fs::write(dir.path().join("main.yomi"), V2).unwrap();
    assert_eq!(
        yomi(dir.path(), &["migrate-init", "--write"]).status.code(),
        Some(0)
    );
    assert_eq!(
        yomi(dir.path(), &["schema", "freeze"]).status.code(),
        Some(0)
    );

    let v3 = "struct Item { id: str, n: int }\nsave var hp: str = \"1\"\nsave var bag: list<Item> = []\nlabel start {\n    end\n}\n";
    std::fs::write(dir.path().join("main.yomi"), v3).unwrap();
    let out = yomi(dir.path(), &["migrate-init", "--write"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let mig = std::fs::read_to_string(dir.path().join("save.migrations.yomi")).unwrap();
    assert!(mig.contains("migrate 2 {"), "{mig}");
    assert!(mig.contains("migrate 3 {"), "{mig}");
}

// @spec: cli-schema.freeze.host-items
#[test]
fn freeze_writes_the_variables_and_types_of_a_declaration_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.yomi"),
        "use game\n\nlabel start {\n    game::level = 2\n    end\n}\n",
    )
    .unwrap();
    let decls = format!(
        "{}/tests/fixtures/host/game.decls.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let out = yomi(dir.path(), &["schema", "freeze", "--decls", &decls]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let frozen = std::fs::read_to_string(dir.path().join("schema/v1.schema.yomi")).unwrap();
    assert!(
        frozen.ends_with(
            "\nmodule game {\n    enum Mood { Happy, Angry }\n    save var level: int\n}\n"
        ),
        "{frozen}"
    );
}

// @spec: cli-check.migration-checks
#[test]
fn check_reports_the_frozen_schema_and_variables_never_read() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("main.yomi"),
        "save var hp: int = 1\nlabel start {\n    end\n}\n",
    )
    .unwrap();
    assert_eq!(
        yomi(dir.path(), &["schema", "freeze"]).status.code(),
        Some(0)
    );
    std::fs::write(
        dir.path().join("main.yomi"),
        "save var hp: float = 1.0\nlabel start {\n    let unused = 1\n    end\n}\n",
    )
    .unwrap();
    let out = yomi(dir.path(), &["check", "main.yomi"]);
    assert_eq!(out.status.code(), Some(0));
    let told = text(&out.stderr);
    assert!(
        told.contains("main.yomi:3:9: warning: 'unused' is declared but never read"),
        "{told}"
    );
    assert!(
        told.contains(
            "schema/v1.schema.yomi:1:1: warning: the schema changed after the freeze of version 1"
        ),
        "{told}"
    );
    let frozen = dir.path().join("schema/v1.schema.yomi");
    let edited = std::fs::read_to_string(&frozen)
        .unwrap()
        .replace("save var hp: int", "save var hp: str");
    std::fs::write(&frozen, edited).unwrap();
    let out = yomi(dir.path(), &["check", "main.yomi"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("does not match its recorded hash"),
        "{}",
        text(&out.stderr)
    );
}

fn frozen(version: u32, body: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in body.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("schema {version} hash \"{h:016x}\"\n{body}")
}

// @spec: migrate.deps.cli
#[test]
fn the_migration_files_of_a_dependency_are_read_and_freeze_writes_the_root_package_only() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "kit/yomi.toml",
        "[project]\nname = \"kit\"\nversion = \"0.1.0\"\n\n[lib]\n",
    );
    write("kit/store.yomi", "pub save var total: int = 0\n");
    write(
        "kit/schema/v1.schema.yomi",
        &frozen(1, "\nmodule kit::store {\n    save var count: int\n}\n"),
    );
    let migrate =
        |new: &str| format!("migrate 2 {{\n    rename v1::kit::store::count -> {new}\n}}\n");
    write("kit/save.migrations.yomi", &migrate("kit::store::total"));
    write(
        "game/yomi.toml",
        "[project]\nname = \"game\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"main.yomi\"\n\n[dependencies]\nkit = { path = \"../kit\" }\n",
    );
    write(
        "game/main.yomi",
        "use kit::store\nsave var hp: int = 7\nlabel start {\n    hp = store::total\n    end\n}\n",
    );
    let game = dir.path().join("game");
    let out = yomi(&game, &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));

    write("kit/save.migrations.yomi", &migrate("kit::store::tota"));
    let out = yomi(&game, &["check"]);
    assert_eq!(out.status.code(), Some(1));
    let err = text(&out.stderr);
    assert!(err.contains("save.migrations.yomi:2:"), "{err}");
    assert!(err.contains("kit::store::tota"), "{err}");

    write("kit/save.migrations.yomi", &migrate("kit::store::total"));
    let out = yomi(&game, &["schema", "freeze"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let schema = std::fs::read_to_string(game.join("schema/v1.schema.yomi")).unwrap();
    assert!(
        schema.contains("module main {\n    save var hp: int\n}"),
        "{schema}"
    );
    assert!(!schema.contains("kit::store"), "{schema}");
}

// @spec: cli-schema.freeze.library
#[test]
fn freeze_of_a_library_writes_its_own_modules_and_a_program_that_depends_on_it_reads_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "kit/yomi.toml",
        "[project]\nname = \"kit\"\nversion = \"0.1.0\"\n\n[lib]\n",
    );
    let store = |total: &str| {
        format!(
            "use std::color\npub struct Bag {{ n: int, tint: Option<color::Color> }}\npub save var total: {total}\npub save var bag: Bag = Bag {{ n: 0, tint: None }}\n"
        )
    };
    write("kit/store.yomi", &store("int = 0"));
    write(
        "game/yomi.toml",
        "[project]\nname = \"game\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"main.yomi\"\n\n[dependencies]\nkit = { path = \"../kit\" }\n",
    );
    write(
        "game/main.yomi",
        "use kit::store\nsave var hp: int = 7\nlabel start {\n    hp = store::total\n    end\n}\n",
    );
    let kit = dir.path().join("kit");
    let out = yomi(&kit, &["schema", "freeze"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let schema = std::fs::read_to_string(kit.join("schema/v1.schema.yomi")).unwrap();
    let body = schema.split_once('\n').unwrap().1;
    assert_eq!(
        body,
        "\nmodule kit::store {\n    struct Bag { n: int, tint: Option<color::Color> }\n    save var bag: kit::store::Bag\n    save var total: int\n}\n"
    );

    for project in ["kit", "game"] {
        let out = yomi(&dir.path().join(project), &["check"]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        assert_eq!(text(&out.stderr), "", "{project}");
    }

    write("kit/store.yomi", &store("float = 0.0"));
    let out = yomi(&kit, &["check"]);
    let err = text(&out.stderr);
    assert!(
        err.contains("schema/v1.schema.yomi:1:1: warning: the schema changed after the freeze"),
        "{err}"
    );
}

/// The template of `migrate-init` after the scripts change from `old` to `new`.
fn template(old: &str, new: &str) -> String {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), old).unwrap();
    assert_eq!(
        yomi(dir.path(), &["schema", "freeze"]).status.code(),
        Some(0)
    );
    std::fs::write(dir.path().join("main.yomi"), new).unwrap();
    let out = yomi(dir.path(), &["migrate-init"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    text(&out.stdout)
}

const TYPES_V1: &str = "struct Item { id: str, old: int }\nenum Mood { Sad, Happy(int) }\nstruct Keep { a: int, pairs: list<(str, int)> }\nsave var bag: list<Item> = []\nsave var mood: Mood = Mood::Sad\nsave var keep: Keep = Keep { a: 1, pairs: [] }\nlabel start {\n    end\n}\n";

// @spec: cli-migrate-init.convert-type cli-migrate-init.field-rename-candidates
#[test]
fn migrate_init_lists_the_types_that_a_load_cannot_fit() {
    // A field is gone, a variant has another name, and a field has another name
    let new = TYPES_V1
        .replace(
            "struct Item { id: str, old: int }",
            "struct Item { id: str }",
        )
        .replace(
            "enum Mood { Sad, Happy(int) }",
            "enum Mood { Blue, Happy(int) }",
        )
        .replace("Mood::Sad", "Mood::Blue")
        .replace("struct Keep { a: int,", "struct Keep { amount: int,")
        .replace("Keep { a: 1,", "Keep { amount: 1,");
    let t = template(TYPES_V1, &new);
    let lines: Vec<&str> = t.lines().map(str::trim).collect();
    assert!(lines.contains(&"// drop v1::main::Item.old"), "{t}");
    assert!(!t.contains("convert type v1::main::Item"), "{t}");
    assert!(
        lines.contains(&"// rename v1::main::Mood::Sad -> main::Mood::Blue"),
        "{t}"
    );
    assert!(
        lines.contains(&"// convert type v1::main::Mood -> main::Mood = |v| v"),
        "{t}"
    );
    assert!(
        lines.contains(&"// rename v1::main::Keep.a -> main::Keep.amount"),
        "{t}"
    );
    assert!(
        lines.contains(&"// convert type v1::main::Keep -> main::Keep = |v| v"),
        "{t}"
    );
    // The variables that hold them are candidates too
    assert!(
        lines.contains(
            &"// convert v1::main::bag: list<v1::main::Item> -> list<main::Item> = |v| v"
        ),
        "{t}"
    );
}

// @spec: cli-migrate-init.compatible-changes
#[test]
fn migrate_init_leaves_out_the_changes_that_a_load_fits() {
    // A field with a default value and a variant are added
    let new = TYPES_V1
        .replace(
            "struct Item { id: str, old: int }",
            "struct Item { id: str, old: int, n: int = 0 }",
        )
        .replace(
            "enum Mood { Sad, Happy(int) }",
            "enum Mood { Sad, Happy(int), Calm }",
        );
    assert_eq!(template(TYPES_V1, &new), "migrate 2 {\n}\n");
}
