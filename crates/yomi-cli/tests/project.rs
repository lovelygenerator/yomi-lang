//! The project file `yomi.toml` (section 6.22 of `spec/host/06-cli/`).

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

/// A project `game/` whose modules are under `game/src`, with a core-language module and a script module.
fn project(toml: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("game/src/town");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(dir.path().join("game/yomi.toml"), toml).unwrap();
    std::fs::write(
        dir.path().join("game/src/main.yomi"),
        "use std::math\nlabel start {\n    let x = 1\n    end\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("shop.script.yomi"),
        "label start {\n    いらっしゃい\n    end\n}\n",
    )
    .unwrap();
    dir
}

const BASE: &str = "[project]\nname = \"game\"\nversion = \"0.1.0\"\n[modules]\nroot = \"src\"\nentry = \"main.yomi\"\n";

// @spec: cli-project.find-manifest project-file.search project-file.project-root project-file.displayed-paths project-file.entry project-file.root
#[test]
fn check_finds_the_project_from_a_subdirectory_and_uses_the_entry() {
    let dir = project(BASE);
    let out = yomi(&dir.path().join("game/src/town"), &["check"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    // the entry is shown relative to the current directory
    assert!(err.contains("../../src/main.yomi:1:5: warning:"), "{err}");
    assert!(text(&out.stdout).contains("0 errors, 2 warnings"));
}

// @spec: project-lints.allow project-lints.deny
#[test]
fn lints_allow_and_deny_warnings() {
    let dir = project(&format!(
        "{BASE}[lints]\nunused_variable = \"allow\"\nunused_import = \"deny\"\n"
    ));
    let out = yomi(&dir.path().join("game"), &["check"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("src/main.yomi:1:5: error:"), "{err}");
    assert!(!err.contains("never read"), "{err}");
    // a denied warning stops `run` like a compile error
    let out = yomi(&dir.path().join("game"), &["run", "--auto"]);
    assert_eq!(out.status.code(), Some(1));
}

// @spec: project-file.root project-lints.warn
#[test]
fn arguments_take_priority_over_the_project_file() {
    let dir = project(BASE);
    std::fs::write(
        dir.path().join("game/other.yomi"),
        "label start {\n    end\n}\n",
    )
    .unwrap();
    // the root of the project file does not hold other.yomi
    let out = yomi(&dir.path().join("game"), &["check", "other.yomi"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    let out = yomi(
        &dir.path().join("game"),
        &["check", "other.yomi", "--root", "."],
    );
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(err.contains("src/main.yomi:1:5: warning:"), "{err}");
}

/// The top of the drive of the temporary directory.
fn drive_top() -> String {
    let real = std::fs::canonicalize(std::env::temp_dir()).unwrap();
    let top = real.ancestors().last().unwrap().display().to_string();
    // `\\?\C:\` of Windows
    top.trim_start_matches(r"\\?\").replace('\\', "/")
}

// @spec: project-file.root-drive-top cli-root.drive-top
#[test]
fn the_top_of_a_drive_is_not_searched_for_modules() {
    let up = "../".repeat(40);
    for root in ["/", &drive_top(), &up] {
        let toml = BASE.replace("root = \"src\"", &format!("root = \"{root}\""));
        assert_ne!(toml, BASE);
        let dir = project(&toml);
        let game = dir.path().join("game");
        for args in [&["check"][..], &["store", "schema"], &["fmt", "--check"]] {
            let out = yomi(&game, args);
            let err = text(&out.stderr);
            assert_eq!(out.status.code(), Some(1), "{root} {args:?}: {err}");
            assert!(err.contains("is the top of a drive"), "{err}");
        }
        let dir = project(BASE);
        let game = dir.path().join("game");
        for args in [
            &["check", "--root", root][..],
            &["store", "schema", "--root", root],
            &["run", "--auto", "--root", root],
        ] {
            let out = yomi(&game, args);
            let err = text(&out.stderr);
            assert_eq!(out.status.code(), Some(2), "{args:?}: {err}");
            assert!(err.contains("cannot be the top of a drive"), "{err}");
        }
    }
}

// @spec: project-file.manifest-path project-file.entry
#[test]
fn a_missing_entry_or_manifest_is_an_argument_error() {
    let dir = tempfile::tempdir().unwrap();
    let out = yomi(dir.path(), &["check"]);
    assert_eq!(out.status.code(), Some(2));
    let out = yomi(dir.path(), &["--manifest-path", "none.toml", "check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("none.toml"));
}

// @spec: cli-project.manifest-path project-file.manifest-path project-file.errors project-file.error-key
#[test]
fn manifest_path_chooses_the_file_and_errors_in_it_stop_the_command() {
    let dir = project(
        "[project]\nyomi-version = \"99.0\"\nname = \"game\"\nversion = \"0.1.0\"\n[modules]\nroot = 1\n[extra]\n",
    );
    let out = yomi(dir.path(), &["check", "--manifest-path", "game/yomi.toml"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 3, "{err}");
    assert!(lines[0].starts_with("game/yomi.toml:2:16: error: this project needs Yomi 99.0"));
    assert!(lines[1].starts_with("game/yomi.toml:6:8: error: 'modules.root' must be a string"));
    assert!(lines[2].starts_with("game/yomi.toml:7:1: warning: unknown key 'extra'"));
}

// @spec: project-file.decls project-file.missing-files
#[test]
fn decls_come_from_the_project_file() {
    let dir = project(&format!("{BASE}[host]\ndecls = \"decls.json\"\n"));
    let out = yomi(&dir.path().join("game"), &["check"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1));
    assert!(err.contains("decls.json"), "{err}");
}

/// `slow` stopped first, and both waits are 2 steps at 10 steps a second.
const WAITS: &str = "use std::flow\nuse std::log\nlabel timer(s: float) {\n    @flow::wait(s)\n    @log::info(\"${s}\")\n}\nlabel start {\n    let slow = spawn timer(0.18)\n    let fast = spawn timer(0.13)\n    slow.join()\n    fast.join()\n}\n#[test]\nlabel first_to_end {\n    let slow = spawn timer(0.18)\n    let fast = spawn timer(0.13)\n    select {\n        slow.join() => {}\n        fast.join() => assert(false)\n    }\n}\n";

// @spec: pkg-flow.step-rate.tools project-file.steps-per-second
#[test]
fn waits_are_counted_in_the_steps_of_the_project() {
    for (time, order, code) in [
        ("[time]\nsteps-per-second = 10\n", ["0.18", "0.13"], 0),
        ("[time]\nsteps-per-second = 100\n", ["0.13", "0.18"], 1),
        ("", ["0.13", "0.18"], 1),
    ] {
        let dir = project(&format!("{BASE}{time}"));
        let game = dir.path().join("game");
        std::fs::write(game.join("src/main.yomi"), WAITS).unwrap();
        let out = text(&yomi(&game, &["run", "--auto"]).stdout);
        let logged: Vec<&str> = (out.lines())
            .filter_map(|l| l.strip_prefix("[log] INFO: "))
            .collect();
        assert_eq!(logged, order, "{time}{out}");
        let out = yomi(&game, &["test"]);
        assert_eq!(out.status.code(), Some(code), "{time}{}", text(&out.stdout));
    }
}

// @spec: project-lints.keys project-lints.meaning-unchanged
#[test]
fn lints_take_warning_codes_only_and_leave_the_program_as_it_is() {
    for key in ["type_mismatch", "no_such_code"] {
        let dir = project(&format!("{BASE}[lints]\n{key} = \"allow\"\n"));
        let out = yomi(&dir.path().join("game"), &["check"]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{key}: {err}");
        assert!(err.contains(key), "{key}: {err}");
    }

    let built = |lints: &str| {
        let dir = project(&format!("{BASE}{lints}"));
        let game = dir.path().join("game");
        let out = yomi(&game, &["build", "-o", "out.yomic"]);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        std::fs::read(game.join("out.yomic")).unwrap()
    };
    assert_eq!(
        built(""),
        built("[lints]\nunused_variable = \"allow\"\nunused_import = \"allow\"\n")
    );
}

/// A directory with the script `hello.yomi` and, below it, the project `my-story`, whose script and contract are broken
/// for any program that would read them.
fn beside_a_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let story = dir.path().join("my-story");
    std::fs::create_dir(&story).unwrap();
    std::fs::write(
        story.join("yomi.toml"),
        "[project]\nname = \"my_story\"\nversion = \"0.1.0\"\n[modules]\nentry = \"main.yomi\"\n",
    )
    .unwrap();
    std::fs::write(story.join("main.yomi"), "label start {   end }\n").unwrap();
    std::fs::write(
        story.join("main.contract.yomi"),
        "contract story for main {\n    invariant nope\n}\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("hello.yomi"), "label start {\n    end\n}\n").unwrap();
    dir
}

// @spec: cli-root.nested-projects
#[test]
fn a_project_below_the_search_directory_is_not_collected() {
    let dir = beside_a_project();
    for args in [&["check", "hello.yomi"][..], &["fmt", "--check", "."]] {
        let out = yomi(dir.path(), args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            text(&out.stderr)
        );
    }
    let out = yomi(dir.path(), &["verify", "hello.yomi"]);
    assert!(text(&out.stderr).contains("No contract files"));
    // Without its `yomi.toml` the directory is part of the program again
    std::fs::remove_file(dir.path().join("my-story/yomi.toml")).unwrap();
    let out = yomi(dir.path(), &["check", "hello.yomi"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("my-story::main"));
}

// @spec: cli-root.entry-kept
#[test]
fn the_directories_of_the_entry_file_are_collected_even_in_another_project() {
    let dir = beside_a_project();
    let top = dir.path().join("my-story");
    std::fs::rename(&top, dir.path().join("story")).unwrap();
    let args = ["--root", ".", "story/main.yomi"];
    let out = yomi(dir.path(), &[&["check"][..], &args].concat());
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = yomi(dir.path(), &[&["verify"][..], &args].concat());
    assert_ne!(out.status.code(), Some(0));
    assert!(
        text(&out.stderr).contains("story/main.contract.yomi"),
        "{}",
        text(&out.stderr)
    );
}

// @spec: project-file.search
#[test]
fn a_directory_given_as_a_path_uses_its_own_project() {
    let dir = beside_a_project();
    let out = yomi(dir.path(), &["fmt", "my-story"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let formatted = std::fs::read_to_string(dir.path().join("my-story/main.yomi")).unwrap();
    assert_eq!(formatted, "label start { end }\n");
}

#[test]
fn fmt_and_assign_ids_without_paths_take_the_module_root() {
    let dir = project(BASE);
    let game = dir.path().join("game");
    std::fs::write(game.join("outside.yomi"), "label start {   end }\n").unwrap();
    let out = yomi(&game, &["fmt", "--check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = yomi(&game, &["assign-ids", "--check"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("shop.script.yomi:2"));
    for command in ["fmt", "assign-ids"] {
        let out = yomi(dir.path(), &[command]);
        assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    }
}

/// The root package of a workspace does not take the scripts of its members, and every member is formatted with
/// `--workspace`, which takes no paths.
// @spec: workspace.no-paths
#[test]
fn a_workspace_root_and_its_members_are_separate() {
    let dir = beside_a_project();
    let root = dir.path();
    std::fs::write(
        root.join("yomi.toml"),
        "[project]\nname = \"top\"\nversion = \"0.1.0\"\n[workspace]\nmembers = [\"my-story\"]\n",
    )
    .unwrap();
    std::fs::write(root.join("my-story/main.yomi"), "label start { nope() }\n").unwrap();
    let out = yomi(root, &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = yomi(root, &["check", "--workspace"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text(&out.stderr).matches("nope").count(), 1);
    std::fs::write(root.join("my-story/main.yomi"), "label start {   end }\n").unwrap();
    let out = yomi(root, &["fmt", "--workspace", "."]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    let out = yomi(root, &["fmt", "--check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = yomi(root, &["fmt", "--check", "--workspace"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("my-story/main.yomi"));
}
