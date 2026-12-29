//! `yomi run`, `yomi repl` and `yomi debug` answer the stop commands of `store` with a store (section 6.3 of
//! `spec/host/06-cli/`).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/store/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// Runs `yomi` in `dir` with `input` on standard input; the exit code, standard output and standard error.
fn yomi(dir: &Path, args: &[&str], input: &str) -> (Option<i32>, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

// @spec: cli-run.store.separate-from-save
#[test]
fn run_answers_store_with_an_empty_memory_each_time() {
    let dir = tempfile::tempdir().unwrap();
    let main = fixture("main.yomi");
    for _ in 0..2 {
        let (code, out, err) = yomi(dir.path(), &["run", &main, "--auto"], "");
        assert_eq!(code, Some(0), "{out}{err}");
        assert_eq!(out, "1 2 1 2\n(end)\n");
    }
}

// @spec: cli-run.store.path cli-run.store.failures
#[test]
fn run_with_store_file_keeps_rows_and_fails_on_a_read_error() {
    let dir = tempfile::tempdir().unwrap();
    let main = fixture("main.yomi");
    let (code, out, err) = yomi(
        dir.path(),
        &["run", &main, "--auto", "--store", "w.sqlite"],
        "",
    );
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(
        err.contains("the store failed to answer") && err.contains("no such table: hero"),
        "{err}"
    );
}

// @spec: cli-run.store.tables project-file.store
#[test]
fn project_store_runs_migrations_and_keeps_rows_between_runs() {
    let dir = tempfile::tempdir().unwrap();
    for f in ["yomi.toml", "main.yomi", "store/001_hero.sql"] {
        let to = dir.path().join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(fixture(&format!("project/{f}")), to).unwrap();
    }
    let (code, out, err) = yomi(dir.path(), &["run", "--auto"], "");
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(out, "1 2 1 2\n(end)\n");
    let (code, out, err) = yomi(dir.path(), &["run", "--auto"], "");
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(out, "3 4 2 4\n(end)\n");
    assert!(dir.path().join("world.sqlite").exists());
}

#[test]
fn repl_and_debug_answer_store() {
    let dir = tempfile::tempdir().unwrap();
    let input = "use store\nstruct Hero { id: int = 0, name: str }\nlet heroes: store::Table<Hero> = store::Table { name: \"hero\" }\nlet n = @store::delete_where(heroes, store::all())\nn\n";
    let (code, out, err) = yomi(dir.path(), &["repl"], input);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(out.contains("Ok(0)"), "{out}");
    let main = fixture("main.yomi");
    let (code, out, err) = yomi(dir.path(), &["debug", &main], "continue\n");
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(out.contains("1 2 1 2"), "{out}");
}

// @spec: cli-test.store.copy-per-branch cli-test.store.golden
#[test]
fn test_answers_store_with_a_copy_for_each_branch() {
    let dir = tempfile::tempdir().unwrap();
    let main = fixture("branches.script.yomi");
    let golden = dir.path().join("golden");
    let golden = golden.to_str().unwrap();
    let (code, out, err) = yomi(
        dir.path(),
        &["test", &main, "--update", "--golden", golden],
        "",
    );
    assert_eq!(code, Some(0), "{out}{err}");
    let add = std::fs::read_to_string(dir.path().join("golden/add.golden")).unwrap();
    let keep = std::fs::read_to_string(dir.path().join("golden/keep.golden")).unwrap();
    assert!(add.contains("足した 1\n数は 1"), "{add}");
    assert!(keep.contains("数は 0"), "{keep}");
    let (code, out, err) = yomi(dir.path(), &["test", &main, "--golden", golden], "");
    assert_eq!(code, Some(0), "{out}{err}");
}

// @spec: cli-test.store.path
#[test]
fn test_starts_from_the_store_file_and_never_writes_it() {
    let dir = tempfile::tempdir().unwrap();
    for f in ["yomi.toml", "main.yomi", "store/001_hero.sql"] {
        let to = dir.path().join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(fixture(&format!("project/{f}")), to).unwrap();
    }
    let (code, out, err) = yomi(dir.path(), &["test"], "");
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(!dir.path().join("world.sqlite").exists());
    let (code, out, err) = yomi(dir.path(), &["run", "--auto"], "");
    assert_eq!(code, Some(0), "{out}{err}");
    let file = std::fs::read(dir.path().join("world.sqlite")).unwrap();
    let (code, out, err) = yomi(dir.path(), &["test", "--update"], "");
    assert_eq!(code, Some(0), "{out}{err}");
    let golden = std::fs::read_to_string(dir.path().join("tests/golden/main.golden")).unwrap();
    assert!(golden.contains("3 4 2 4"), "{golden}");
    assert_eq!(
        std::fs::read(dir.path().join("world.sqlite")).unwrap(),
        file
    );
}

// @spec: cli-store.output cli-store.compare-with
#[test]
fn store_schema_writes_the_sql_and_run_stops_until_the_tables_fit() {
    let dir = tempfile::tempdir().unwrap();
    for f in ["yomi.toml", "main.yomi", "store/001_hero.sql"] {
        let to = dir.path().join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(fixture(&format!("project/{f}")), to).unwrap();
    }
    let toml = dir.path().join("yomi.toml");
    let mut text = std::fs::read_to_string(&toml).unwrap();
    text.push_str("\n[store.tables]\nhero = \"main::Hero\"\nitem = \"main::Item\"\n");
    std::fs::write(&toml, &text).unwrap();
    let main = dir.path().join("main.yomi");
    let script = std::fs::read_to_string(&main).unwrap().replace(
        "struct Hero { id: int = 0, name: str, hp: int }",
        "struct Hero { id: int = 0, name: str, hp: int, title: Option<str> = None }\nstruct Item { id: int = 0, name: str }",
    );
    std::fs::write(&main, script).unwrap();

    let (code, out, err) = yomi(dir.path(), &["run", "--auto"], "");
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(err.contains("missing hero.title, item"), "{err}");

    let (code, sql, err) = yomi(dir.path(), &["store", "schema"], "");
    assert_eq!(code, Some(0), "{sql}{err}");
    assert_eq!(
        sql,
        "ALTER TABLE \"hero\" ADD COLUMN \"title\" TEXT;\nCREATE TABLE \"item\" (\n  \"id\" INTEGER PRIMARY KEY,\n  \"name\" TEXT NOT NULL\n);\n"
    );
    std::fs::write(dir.path().join("store/002.sql"), &sql).unwrap();
    let text = text.replace(
        "migrations = [\"store/001_hero.sql\"]",
        "migrations = [\"store/001_hero.sql\", \"store/002.sql\"]",
    );
    std::fs::write(&toml, text).unwrap();
    let (code, out, err) = yomi(dir.path(), &["store", "schema"], "");
    assert_eq!((code, out.as_str()), (Some(0), ""), "{err}");
    let (code, out, err) = yomi(dir.path(), &["run", "--auto"], "");
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(out, "1 2 1 2\n(end)\n");
}

// @spec: cli-store.unfixable
#[test]
fn store_schema_reports_what_the_sql_cannot_fix() {
    let dir = tempfile::tempdir().unwrap();
    for f in ["yomi.toml", "main.yomi", "store/001_hero.sql"] {
        let to = dir.path().join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(fixture(&format!("project/{f}")), to).unwrap();
    }
    let toml = dir.path().join("yomi.toml");
    let mut text = std::fs::read_to_string(&toml).unwrap();
    text.push_str("\n[store.tables]\nhero = \"main::Hero\"\nshop = \"main::Shop\"\n");
    std::fs::write(&toml, text).unwrap();
    let (code, out, err) = yomi(dir.path(), &["store", "schema"], "");
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(err.contains("shop: main::Shop"), "{err}");

    let empty = tempfile::tempdir().unwrap();
    std::fs::copy(fixture("project/main.yomi"), empty.path().join("main.yomi")).unwrap();
    std::fs::write(
        empty.path().join("yomi.toml"),
        "[project]\nname = \"q\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let (code, out, err) = yomi(empty.path(), &["store", "schema"], "");
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(err.contains("[store.tables]"), "{err}");
}

// @spec: cli-check.store-tables cli-store.bad-row-type
#[test]
fn check_reports_store_tables_whose_type_cannot_be_rows() {
    let dir = tempfile::tempdir().unwrap();
    for f in ["yomi.toml", "main.yomi", "store/001_hero.sql"] {
        let to = dir.path().join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(fixture(&format!("project/{f}")), to).unwrap();
    }
    let toml = dir.path().join("yomi.toml");
    let mut text = std::fs::read_to_string(&toml).unwrap();
    text.push_str(
        "\n[store.tables]\nhero = \"main::Hero\"\nlog = \"main::Entry\"\nshop = \"main::Shop\"\n",
    );
    std::fs::write(&toml, text).unwrap();
    let main = dir.path().join("main.yomi");
    let mut script = std::fs::read_to_string(&main).unwrap();
    script.push_str("\nstruct Entry { text: str }\n");
    std::fs::write(&main, script).unwrap();
    let (code, out, err) = yomi(dir.path(), &["check"], "");
    assert_eq!(code, Some(1), "{out}{err}");
    assert_eq!(
        err,
        "yomi.toml:14:7: error: 'store.tables.log': main::Entry has no field 'id: int' (the key of the rows)\n\
         yomi.toml:15:8: error: 'store.tables.shop': main::Shop is not a type\n"
    );
    assert_eq!(out, "check: 2 errors, 0 warnings\n");
}

#[test]
fn check_allows_only_the_table_names_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let toml = "[project]\nname = \"quest\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"main.yomi\"\n\n[store.tables]\nhero = \"main::Hero\"\n";
    std::fs::write(dir.path().join("yomi.toml"), toml).unwrap();
    let main = "use store\n\nstruct Hero { id: int = 0, name: str }\n\nconst HEROES: store::Table<Hero> = store::Table { name: \"hero\" }\nconst OTHERS: store::Table<Hero> = store::Table { name: \"heros\" }\n\nlabel start {\n    let n = @store::count(HEROES)\n}\n";
    std::fs::write(dir.path().join("main.yomi"), main).unwrap();
    let (code, out, err) = yomi(dir.path(), &["check", "main.yomi"], "");
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(
        err.contains("main.yomi:6:") && err.contains("'heros'") && err.contains("hero"),
        "{err}"
    );
    assert_eq!(err.matches("error:").count(), 1, "{err}");
}

// @spec: cli-test.store.tables
#[test]
fn test_reports_a_failed_read_as_a_stop_that_cannot_be_answered_with_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("yomi.toml"),
        "[project]\nname = \"quest\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"main.yomi\"\n\n[store.tables]\nhero = \"main::Hero\"\n",
    )
    .unwrap();
    // The table `hero` holds `Hero`, and the script reads it as `Shop`
    std::fs::write(
        dir.path().join("main.yomi"),
        "use store\n\nstruct Hero { id: int = 0, name: str, hp: int }\nstruct Shop { id: int = 0, name: str }\n\nconst SHOPS: store::Table<Shop> = store::Table { name: \"hero\" }\n\nlabel start() {\n    let w = @store::insert(SHOPS, Shop { name: \"武器屋\", .. })\n    @ui::say(\"${w.is_err()}\")\n    let n = @store::count(SHOPS)\n    @ui::say(\"${n}\")\n}\n",
    )
    .unwrap();
    let (code, out, err) = yomi(dir.path(), &["test"], "");
    assert_eq!(code, Some(1), "{out}{err}");
    assert!(
        out.contains("A stop point cannot be answered: main::start:11 (command store::count;"),
        "{out}"
    );
    assert!(
        out.contains("\n  Invalid: the table hero holds main::Hero, not main::Shop\n"),
        "{out}"
    );
    let (code, json, err) = yomi(dir.path(), &["test", "--json"], "");
    assert_eq!(code, Some(1), "{json}{err}");
    assert!(
        json.contains("\"reason\": \"Invalid: the table hero holds main::Hero, not main::Shop\"")
            || json.contains(
                "\"reason\":\"Invalid: the table hero holds main::Hero, not main::Shop\""
            ),
        "{json}"
    );
}
