//! Rules common to the commands: the display language from the environment, the default start label, the kinds of files,
//! and the exit codes of `eval`, `repl`, `model`, `diagram` and of `check` without an entry file.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const MAIN: &str = "save var gold: int = 7\n\nfn double(n: int) -> int {\n    return n * 2\n}\n\nlabel start {\n    end\n}\n";

const TWO_LABELS: &str =
    "label start {\n  あ\n  jump second\n}\n\nlabel second {\n  い\n  end\n}\n";

fn yomi_with(dir: &Path, env: &[(&str, &str)], args: &[&str], stdin: &str) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_yomi"));
    command.args(args).current_dir(dir);
    for name in ["YOMI_CLI_LANG", "LC_ALL", "LC_MESSAGES", "LANG"] {
        command.env_remove(name);
    }
    for (name, value) in env {
        command.env(name, value);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn yomi(dir: &Path, args: &[&str], stdin: &str) -> Output {
    yomi_with(dir, &[("YOMI_CLI_LANG", "en")], args, stdin)
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).unwrap()
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, source) in files {
        std::fs::write(dir.path().join(name), source).unwrap();
    }
    dir
}

// @spec: cli-lang.not-text-language
#[test]
fn the_display_language_does_not_change_the_text_of_the_script() {
    let dir = project(&[("a.script.yomi", TWO_LABELS)]);
    for (lang, end) in [("en", "(end)"), ("ja", "（おわり）")] {
        let out = yomi_with(
            dir.path(),
            &[("YOMI_CLI_LANG", lang)],
            &["run", "a.script.yomi"],
            "\n\n",
        );
        assert_eq!(text(&out.stdout), format!("あ\nい\n{end}\n"));
    }
}

// @spec: cli-exit.write-failure
#[test]
fn a_closed_pipe_makes_the_exit_code_one() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .arg("decls")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    assert_eq!(child.wait().unwrap().code(), Some(1));
}

// @spec: cli-lang.environment
#[test]
fn the_display_language_comes_from_the_first_valid_variable() {
    let dir = project(&[("a.script.yomi", TWO_LABELS)]);
    let end = |env: &[(&str, &str)]| {
        let out = yomi_with(dir.path(), env, &["run", "a.script.yomi"], "\n\n");
        text(&out.stdout).lines().last().unwrap().to_string()
    };
    assert_eq!(end(&[]), "(end)");
    assert_eq!(end(&[("LANG", "ja_JP.UTF-8")]), "（おわり）");
    assert_eq!(
        end(&[("LC_MESSAGES", "ja"), ("LANG", "en_US.UTF-8")]),
        "（おわり）"
    );
    assert_eq!(
        end(&[("LC_ALL", "ja_JP.UTF-8"), ("LC_MESSAGES", "en")]),
        "（おわり）"
    );
    assert_eq!(
        end(&[("YOMI_CLI_LANG", "en"), ("LC_ALL", "ja_JP.UTF-8")]),
        "(end)"
    );
    assert_eq!(end(&[("LANG", "fr_FR.UTF-8")]), "(end)");
}

// @spec: cli-root.default-start cli-root.file-kinds
#[test]
fn start_is_the_default_label_and_the_file_name_gives_the_kind() {
    let dir = project(&[("a.script.yomi", TWO_LABELS)]);
    let out = yomi(dir.path(), &["run", "a.script.yomi"], "\n\n");
    assert_eq!(text(&out.stdout), "あ\nい\n(end)\n");
    let out = yomi(
        dir.path(),
        &["run", "a.script.yomi", "--start", "second"],
        "\n",
    );
    assert_eq!(text(&out.stdout), "い\n(end)\n");

    // the same text as a core file is not a script of lines, and an unknown kind is refused
    let dir = project(&[("a.yomi", TWO_LABELS)]);
    assert_eq!(
        yomi(dir.path(), &["check", "a.yomi"], "").status.code(),
        Some(1)
    );
    let dir = project(&[("a.quest.yomi", TWO_LABELS)]);
    let out = yomi(dir.path(), &["check", "a.quest.yomi"], "");
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stdout).contains("'quest'") || text(&out.stderr).contains("'quest'"));
}

// @spec: cli-eval.compile cli-eval.names
#[test]
fn eval_sees_the_names_of_the_module_and_fails_when_the_script_does_not_compile() {
    let dir = project(&[("main.yomi", MAIN)]);
    let out = yomi(dir.path(), &["eval", "main.yomi", "double(gold) + 1"], "");
    assert_eq!(
        (out.status.code(), text(&out.stdout).as_str()),
        (Some(0), "15\n")
    );
    let dir = project(&[(
        "main.yomi",
        "label start {\n    let x: int = \"a\"\n    end\n}\n",
    )]);
    let out = yomi(dir.path(), &["eval", "main.yomi", "1"], "");
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("type mismatch"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(text(&out.stdout), "");
}

// @spec: cli-repl.exit-code cli-repl.streams
#[test]
fn the_repl_goes_on_after_a_mistake_and_ends_with_zero() {
    let dir = project(&[("main.yomi", MAIN)]);
    let out = yomi(
        dir.path(),
        &["repl", "main.yomi"],
        "double(gold)\nnope(1)\n1 + 2\n:quit\n",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "14\n3\n");
    assert!(text(&out.stderr).contains("nope"), "{}", text(&out.stderr));
    // the end of the input ends it too
    assert_eq!(
        yomi(dir.path(), &["repl", "main.yomi"], "1\n")
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        yomi(dir.path(), &["repl", "none.yomi"], "").status.code(),
        Some(1)
    );
    assert_eq!(
        yomi(dir.path(), &["repl", "--no-such-option"], "")
            .status
            .code(),
        Some(2)
    );
    let bad = project(&[(
        "main.yomi",
        "label start {\n    let x: int = \"a\"\n    end\n}\n",
    )]);
    let out = yomi(bad.path(), &["repl", "main.yomi"], "1\n");
    assert_eq!(
        (out.status.code(), text(&out.stdout).as_str()),
        (Some(1), "")
    );
}

// @spec: cli-check.no-entry
#[test]
fn a_library_is_checked_without_an_entry_file() {
    let dir = project(&[
        (
            "yomi.toml",
            "[project]\nname = \"lib\"\nversion = \"0.1.0\"\n\n[lib]\n",
        ),
        (
            "util.yomi",
            "pub fn two() -> int {\n    return 2\n}\n\nlabel unused {\n    end\n}\n",
        ),
    ]);
    let out = yomi(dir.path(), &["check"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!text(&out.stdout).contains("warning") && !text(&out.stderr).contains("warning"));
    std::fs::write(
        dir.path().join("broken.yomi"),
        "fn f() -> int {\n    return \"a\"\n}\n",
    )
    .unwrap();
    assert_eq!(yomi(dir.path(), &["check"], "").status.code(), Some(1));
}

// @spec: cli-model.exit-code cli-diagram.exit-code cli-diagram.missing-input
#[test]
fn model_and_diagram_end_with_zero_and_diagram_needs_a_script() {
    let dir = project(&[("main.yomi", MAIN)]);
    assert_eq!(
        yomi(dir.path(), &["model", "main.yomi"], "").status.code(),
        Some(0)
    );
    let out = yomi(dir.path(), &["diagram", "labels", "main.yomi"], "");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(
        yomi(empty.path(), &["diagram", "labels"], "").status.code(),
        Some(2)
    );
    assert_eq!(
        yomi(dir.path(), &["diagram", "path", "main.yomi"], "")
            .status
            .code(),
        Some(2)
    );
}

const BROKEN: &str = "label start {\n    let x: int = \"a\"\n    end\n}\n";

// @spec: cli-output.no-position
#[test]
fn an_error_without_a_position_names_the_file_and_a_runtime_error_tells_where() {
    let dir = project(&[(
        "rt.yomi",
        "fn pick(xs: list<int>) -> int {\n    xs[3]\n}\n\nlabel start {\n    let y = pick([])\n    assert(y == 0)\n    end\n}\n",
    )]);
    let out = yomi(dir.path(), &["check", "nope.yomi"], "");
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).starts_with("nope.yomi: error: cannot read nope.yomi"),
        "{}",
        text(&out.stderr)
    );
    let out = yomi(dir.path(), &["run", "rt.yomi"], "");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        text(&out.stderr),
        "rt.yomi: error: the list index 3 is out of range (the list has 0 items) (in rt::pick, line 2)\n"
    );
    let out = yomi_with(
        dir.path(),
        &[("YOMI_CLI_LANG", "ja")],
        &["run", "rt.yomi"],
        "",
    );
    assert_eq!(
        text(&out.stderr),
        "rt.yomi: エラー: list の添字 3 が範囲外です（要素は 0 個）（rt::pick の 2 行目）\n"
    );
}

// @spec: cli-assign-ids.outside-root
#[test]
fn assign_ids_refuses_a_file_outside_the_module_directory_and_a_path_without_scripts() {
    let dir = project(&[]);
    for sub in ["mods", "other", "empty"] {
        std::fs::create_dir(dir.path().join(sub)).unwrap();
    }
    std::fs::write(dir.path().join("mods/main.yomi"), MAIN).unwrap();
    std::fs::write(dir.path().join("other/x.yomi"), MAIN).unwrap();
    let out = yomi(
        dir.path(),
        &["assign-ids", "other/x.yomi", "--root", "mods"],
        "",
    );
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    let out = yomi(dir.path(), &["assign-ids", "empty"], "");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
}

// @spec: cli-schema.freeze.compile-errors cli-store.no-tables
#[test]
fn freeze_and_store_schema_write_nothing_for_a_script_that_does_not_compile() {
    let dir = project(&[("main.yomi", BROKEN)]);
    let out = yomi(dir.path(), &["schema", "freeze"], "");
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("main.yomi:2:18: error:"));
    assert!(!dir.path().join("schema").exists());

    let toml = "[project]\nname = \"app\"\nversion = \"0.1.0\"\n";
    let good = project(&[("main.yomi", MAIN), ("yomi.toml", toml)]);
    let out = yomi(good.path(), &["store", "schema"], "");
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("[store.tables]"),
        "{}",
        text(&out.stderr)
    );
    std::fs::write(
        dir.path().join("yomi.toml"),
        format!("{toml}\n[store.tables]\nhero = \"main::Hero\"\n"),
    )
    .unwrap();
    let out = yomi(dir.path(), &["store", "schema"], "");
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("main.yomi:2:18: error:"));
    assert_eq!(text(&out.stdout), "");
}

// @spec: cli-model.contract-files
#[test]
fn model_reads_the_rules_of_a_contract_without_checking_them() {
    let dir = project(&[
        ("main.yomi", MAIN),
        (
            "x.contract.yomi",
            "contract main for main {\n    reach nowhere_at_all\n    invariant ghost > 0\n}\n",
        ),
    ]);
    let out = yomi(
        dir.path(),
        &["model", "main.yomi", "--contract", "x.contract.yomi"],
        "",
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let rules = &json["contracts"][0]["rules"];
    assert_eq!(rules[0]["kind"], "reach");
    assert_eq!(rules[0]["text"], "nowhere_at_all");
    assert_eq!(rules[1]["kind"], "invariant");
    let out = yomi(
        dir.path(),
        &["model", "main.yomi", "--contract", "nope.contract.yomi"],
        "",
    );
    assert_eq!(out.status.code(), Some(1));
}

// @spec: cli.no-args-usage cli.help
#[test]
fn without_arguments_the_usage_goes_to_stderr_and_help_goes_to_stdout() {
    let dir = tempfile::tempdir().unwrap();
    for args in [&[][..], &["texts"][..]] {
        let out = yomi(dir.path(), args, "");
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(text(&out.stderr).contains("Usage: yomi"), "{args:?}");
    }
    for flag in ["-h", "--help"] {
        let out = yomi(dir.path(), &[flag], "");
        assert_eq!(out.status.code(), Some(0), "{flag}");
        assert!(text(&out.stdout).contains("Usage: yomi"), "{flag}");
        assert!(out.stderr.is_empty(), "{flag}");
    }
    let version = text(&yomi(dir.path(), &["version"], "").stdout);
    assert!(version.starts_with("yomi "), "{version}");
    for flag in ["-V", "--version"] {
        let out = yomi(dir.path(), &[flag], "");
        assert_eq!(out.status.code(), Some(0), "{flag}");
        assert_eq!(text(&out.stdout), version, "{flag}");
    }
}

// @spec: source.extension
#[test]
fn only_files_ending_in_yomi_are_scripts() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), MAIN).unwrap();
    // Files of other extensions beside the entry file are not read
    std::fs::write(dir.path().join("notes.txt"), "not a script {").unwrap();
    std::fs::write(dir.path().join("draft.yomi.bak"), "broken {").unwrap();
    assert!(
        yomi(dir.path(), &["check", "main.yomi"], "")
            .status
            .success()
    );
    std::fs::write(dir.path().join("game.txt"), MAIN).unwrap();
    assert_eq!(
        yomi(dir.path(), &["check", "game.txt"], "").status.code(),
        Some(1)
    );
}

// @spec: messages.package-texts.std
#[test]
fn the_standard_crates_give_a_text_in_both_languages_for_each_of_their_error_codes() {
    use yomi_core::messages::{Lang, Messages};
    use yomi_core::{DiagArg, VmErrorKind};
    let crates = [
        (yomi_std::error_codes(), yomi_std::package_texts()),
        (yomi_present::error_codes(), yomi_present::package_texts()),
        (yomi_sketch::error_codes(), yomi_sketch::package_texts()),
        (yomi_ui::error_codes(), yomi_ui::package_texts()),
    ];
    for (codes, texts) in crates {
        assert!(!codes.is_empty());
        for lang in [Lang::En, Lang::Ja] {
            let mut m = Messages::new(lang);
            m.add_package_texts(texts);
            for info in codes {
                let kind = VmErrorKind::CommandFailed {
                    code: info.code.to_string(),
                    args: info
                        .args
                        .iter()
                        .map(|a| (*a, DiagArg::Str("x".into())))
                        .collect(),
                };
                // Without a text, the code itself is shown
                let text = m.vm_error_kind(&kind);
                assert!(!text.contains(info.code), "{lang:?} {}: {text}", info.code);
            }
        }
    }
}

// @spec: cli.builtin-registry
#[test]
fn the_built_in_registry_has_every_package_and_the_sugars_and_decls_replace_it_for_check() {
    let script = "use std::math\nuse present::audio\nuse present::image\nuse present::screen\nuse sketch::gfx\nuse sketch::frame\nuse ui\nuse store\n\nlabel start {\n  素の行\n  「引用行」\n  choice {\n    「はい」 => end\n  }\n}\n";
    let decls = r#"{
  "format": "yomi-decls",
  "version": 3,
  "commands": [
    { "name": "stage::bg", "kind": "stop", "params": [{ "name": "name", "type": "str" }], "returns": null }
  ]
}"#;
    let dir = project(&[("main.script.yomi", script), ("host.json", decls)]);
    let o = yomi(dir.path(), &["check", "main.script.yomi"], "");
    assert_eq!(o.status.code(), Some(0), "{}", text(&o.stderr));
    assert!(text(&o.stdout).contains("0 errors"), "{}", text(&o.stdout));
    // The table made from the file has none of them
    let o = yomi(
        dir.path(),
        &["check", "--decls", "host.json", "main.script.yomi"],
        "",
    );
    assert_eq!(o.status.code(), Some(1));
    let out = text(&o.stdout) + &text(&o.stderr);
    assert!(
        out.contains("present::image") && out.contains("store"),
        "{out}"
    );
    // `run` adds the commands of the file to the built-in table
    let script = "label start {\n  @stage::bg(\"forest\")\n  森に着いた\n}\n";
    std::fs::write(dir.path().join("stage.script.yomi"), script).unwrap();
    let o = yomi(
        dir.path(),
        &["run", "--decls", "host.json", "stage.script.yomi"],
        "\n\n\n",
    );
    assert_eq!(o.status.code(), Some(0), "{}", text(&o.stderr));
    assert!(
        text(&o.stdout).contains("森に着いた"),
        "{}",
        text(&o.stdout)
    );
}

// @spec: reference-use.tools
#[test]
fn decls_writes_the_texts_of_the_built_in_packages_in_the_display_language() {
    let dir = tempfile::tempdir().unwrap();
    for (lang, told) in [
        ("en", "Stops for `seconds` seconds."),
        ("ja", "`seconds` 秒、止まる。"),
    ] {
        let o = yomi_with(dir.path(), &[("YOMI_CLI_LANG", lang)], &["decls"], "");
        assert_eq!(o.status.code(), Some(0), "{}", text(&o.stderr));
        let all: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
        let wait = all["commands"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == "flow::wait")
            .unwrap();
        let doc = wait["doc"].as_str().unwrap();
        assert!(doc.starts_with(told), "{lang}: {doc}");
    }
}
