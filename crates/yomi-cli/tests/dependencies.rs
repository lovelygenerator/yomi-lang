//! Dependencies on packages written in yomi and `yomi.lock` (section 6.23 of `spec/host/06-cli/`).

use std::path::Path;
use std::process::{Command, Output};

fn yomi(dir: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .current_dir(dir)
        .env("YOMI_CLI_LANG", "en")
        .env("YOMI_HOME", home)
        .output()
        .expect("yomi を起動できる")
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).expect("UTF-8")
}

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git を起動できる");
    assert!(out.status.success(), "git {args:?}: {}", text(&out.stderr));
    text(&out.stdout)
}

/// A git repository `easing` (a library, tag v1.2.0), a path library `ui_kit` that depends on it, and the project
/// `quest` that depends on `ui_kit`.
fn workspace() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        &root.join("easing/yomi.toml"),
        "[project]\nname = \"easing\"\nversion = \"1.2.0\"\n\n[lib]\n",
    );
    write(
        &root.join("easing/curve.yomi"),
        "pub fn linear(t: int) -> int {\n    return t\n}\n",
    );
    git(&root.join("easing"), &["init", "-q"]);
    git(&root.join("easing"), &["add", "-A"]);
    git(&root.join("easing"), &["commit", "-qm", "first"]);
    git(&root.join("easing"), &["tag", "v1.2.0"]);
    let url = root.join("easing").display().to_string().replace('\\', "/");
    write(
        &root.join("ui_kit/yomi.toml"),
        &format!(
            "[project]\nname = \"ui_kit\"\nversion = \"0.2.0\"\n\n[lib]\n\n[dependencies]\neasing = {{ git = \"{url}\", tag = \"v1.2.0\" }}\n"
        ),
    );
    write(
        &root.join("ui_kit/button.yomi"),
        "use easing::curve\nuse ui_kit::util\n\npub fn press() -> int {\n    return curve::linear(util::one())\n}\n",
    );
    write(
        &root.join("ui_kit/util.yomi"),
        "pub fn one() -> int {\n    let unused = 0\n    return 1\n}\n",
    );
    write(
        &root.join("quest/yomi.toml"),
        "[project]\nname = \"quest\"\nversion = \"0.1.0\"\n\n[modules]\nroot = \"src\"\nentry = \"main.script.yomi\"\n\n[dependencies]\nui_kit = { path = \"../ui_kit\" }\n",
    );
    write(
        &root.join("quest/src/main.script.yomi"),
        "use ui_kit::button\n\nlabel start {\n    let x = button::press()\n    押した: ${x}\n    end\n}\n",
    );
    dir
}

// @spec: dep-lock.packages dep-lock.source dep-git.system-git dep-git.cache dep-git.cli-fetches dep-modules.root dep-modules.one-program dep-modules.no-warnings
#[test]
fn run_uses_path_and_git_dependencies_and_writes_the_lock_file() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    let out = yomi(&quest, &home, &["run", "--auto"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(
        text(&out.stdout).contains("押した: 1"),
        "{}",
        text(&out.stdout)
    );
    // the warning in the dependency is not shown
    assert!(!err.contains("unused"), "{err}");
    let lock = std::fs::read_to_string(quest.join("yomi.lock")).unwrap();
    let commit = git(&dir.path().join("easing"), &["rev-parse", "HEAD"]);
    assert!(
        lock.contains(&format!("?tag=v1.2.0#{}\"", commit.trim())),
        "{lock}"
    );
    assert!(
        lock.contains("name = \"quest\"\nversion = \"0.1.0\"\ndependencies = [\"ui_kit\"]"),
        "{lock}"
    );
    assert!(
        lock.contains("name = \"ui_kit\"\nversion = \"0.2.0\"\ndependencies = [\"easing\"]"),
        "{lock}"
    );
}

// @spec: dep-lock.rewrite
#[test]
fn the_lock_file_keeps_the_commit_until_update() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    let easing = dir.path().join("easing");
    assert_eq!(yomi(&quest, &home, &["fetch"]).status.code(), Some(0));
    let first = std::fs::read_to_string(quest.join("yomi.lock")).unwrap();
    // move the tag to a new commit
    write(
        &easing.join("curve.yomi"),
        "pub fn linear(t: int) -> int {\n    return t + 1\n}\n",
    );
    git(&easing, &["commit", "-qam", "second"]);
    git(&easing, &["tag", "-f", "v1.2.0"]);
    let out = yomi(&quest, &home, &["run", "--auto", "--locked"]);
    assert!(
        text(&out.stdout).contains("押した: 1"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(quest.join("yomi.lock")).unwrap(),
        first
    );
    let out = yomi(&quest, &home, &["update"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = yomi(&quest, &home, &["run", "--auto"]);
    assert!(
        text(&out.stdout).contains("押した: 2"),
        "{}",
        text(&out.stderr)
    );
}

// @spec: cli-project.dependencies dep-lock.locked dep-lock.offline
#[test]
fn locked_fails_when_the_lock_file_must_change_and_offline_needs_the_cache() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    let out = yomi(&quest, &home, &["check", "--offline"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("'easing' is not available offline"),
        "{}",
        text(&out.stderr)
    );
    let out = yomi(&quest, &home, &["check", "--locked"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("--locked"),
        "{}",
        text(&out.stderr)
    );
    assert!(!quest.join("yomi.lock").exists());
    assert_eq!(yomi(&quest, &home, &["fetch"]).status.code(), Some(0));
    let out = yomi(&quest, &home, &["check", "--offline", "--locked"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
}

// @spec: dep-modules.declared-only dep-diag.shape
#[test]
fn a_package_must_declare_the_packages_it_uses() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    write(
        &quest.join("src/other.yomi"),
        "use {easing::curve, ui_kit::util}\n",
    );
    let out = yomi(&quest, &home, &["check"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(
        err.contains("src/other.yomi:1:6: error: 'other' uses the package 'easing', which its package does not depend on"),
        "{err}"
    );
    assert!(!err.contains("'ui_kit', which"), "{err}");
}

#[test]
fn pub_crate_is_seen_in_its_own_package_only() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    write(
        &dir.path().join("ui_kit/util.yomi"),
        "pub(crate) fn one() -> int {\n    return 1\n}\n",
    );
    // the library itself uses it
    let out = yomi(&dir.path().join("ui_kit"), &home, &["check", "button.yomi"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    write(
        &quest.join("src/other.yomi"),
        "use ui_kit::util\n\npub fn two() -> int {\n    return util::one() + 1\n}\n",
    );
    let out = yomi(&quest, &home, &["check"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(
        err.contains("src/other.yomi:4:12: error: 'ui_kit::util::one' is outside its visibility"),
        "{err}"
    );
}

// @spec: dep-modules.shadowed dep-diag.shape
#[test]
fn a_module_cannot_take_the_name_of_a_dependency() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    write(&quest.join("src/ui_kit/extra.yomi"), "");
    let out = yomi(&quest, &home, &["check"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("src/ui_kit/extra.yomi:1:1: error: the module 'ui_kit::extra' takes the name of the dependency 'ui_kit'"), "{err}");
}

// @spec: dep-modules.root-library dep-package.library
#[test]
fn a_library_names_its_own_modules_under_its_name() {
    let dir = workspace();
    let home = dir.path().join("home");
    let out = yomi(&dir.path().join("ui_kit"), &home, &["check", "button.yomi"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    // the library's own warnings are shown
    assert!(err.contains("util.yomi:2:9: warning:"), "{err}");
}

// @spec: dep-command.vendor
#[test]
fn vendor_writes_the_modules_of_the_dependencies() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    write(&quest.join("assets/ui_kit/stale.yomi"), "");
    let out = yomi(&quest, &home, &["vendor", "assets"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(quest.join("assets/ui_kit/button.yomi").is_file());
    assert!(quest.join("assets/easing/curve.yomi").is_file());
    assert!(!quest.join("assets/ui_kit/stale.yomi").exists());
}

// @spec: dep-table.key dep-table.path-or-git dep-table.version-only
#[test]
fn errors_in_dependencies_are_reported_at_their_entries() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    let toml = std::fs::read_to_string(quest.join("yomi.toml")).unwrap();
    let cases = [
        ("ui_kit = \"1.2\"", "reserved for a registry"),
        (
            "ui_kit = { path = \"../ui_kit\", version = \"0.3\" }",
            "version 0.2.0 does not match '^0.3'",
        ),
        (
            "ui_kit = { path = \"../none\" }",
            "'ui_kit': no yomi.toml in ../none",
        ),
        (
            "ui_kit = { git = \"x\" }",
            "write exactly one of path and git",
        ),
        (
            "ui_kit = { path = \"../easing\" }",
            "the package is named 'easing'",
        ),
        (
            "ui_kit = { path = \"../quest\" }",
            "the package is named 'quest'",
        ),
    ];
    for (line, expected) in cases {
        write(
            &quest.join("yomi.toml"),
            &toml.replace("ui_kit = { path = \"../ui_kit\" }", line),
        );
        let out = yomi(&quest, &home, &["check"]);
        let err = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{line}: {err}");
        assert!(err.contains("yomi.toml:10:1: error:"), "{line}: {err}");
        assert!(err.contains(expected), "{line}: {err}");
    }
}

// @spec: dep-package.library
#[test]
fn a_dependency_must_be_a_library() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    let ui = std::fs::read_to_string(dir.path().join("ui_kit/yomi.toml")).unwrap();
    write(
        &dir.path().join("ui_kit/yomi.toml"),
        &ui.replace("[lib]\n", ""),
    );
    let out = yomi(&quest, &home, &["check"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("the package has no [lib]"), "{err}");
}

// @spec: dep-command.needs-manifest
#[test]
fn commands_for_dependencies_need_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let out = yomi(dir.path(), &dir.path().join("home"), &["fetch"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("needs a project file"));
}

/// A git repository `kits` without a `yomi.toml` at its root (a Rust crate with the library under `yomi/`), and a project
/// `game` that depends on `easing` from it.
fn repository_with_a_library_inside() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("kits");
    write(&repo.join("Cargo.toml"), "[package]\nname = \"kits\"\n");
    write(
        &repo.join("yomi/easing/yomi.toml"),
        "[project]\nname = \"easing\"\nversion = \"1.0.0\"\n\n[lib]\n",
    );
    write(
        &repo.join("yomi/easing/curve.yomi"),
        "pub fn twice(t: int) -> int {\n    return t * 2\n}\n",
    );
    write(
        &repo.join("target/easing/yomi.toml"),
        "[project]\nname = \"easing\"\nversion = \"9.9.9\"\n\n[lib]\n",
    );
    git(&repo, &["init", "-q"]);
    git(&repo, &["add", "-A", "-f"]);
    git(&repo, &["commit", "-qm", "first"]);
    git(&repo, &["tag", "v1"]);
    let url = repo.display().to_string().replace('\\', "/");
    write(
        &dir.path().join("game/yomi.toml"),
        &format!(
            "[project]\nname = \"game\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"main.yomi\"\n\n[dependencies]\neasing = {{ git = \"{url}\", tag = \"v1\" }}\n"
        ),
    );
    write(
        &dir.path().join("game/main.yomi"),
        "use easing::curve\n\nlabel start {\n    let x = curve::twice(2)\n    end\n}\n",
    );
    dir
}

// @spec: dep-git.manifest
#[test]
fn a_git_dependency_is_found_by_its_name_inside_the_repository() {
    let dir = repository_with_a_library_inside();
    let home = dir.path().join("home");
    let out = yomi(&dir.path().join("game"), &home, &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let lock = std::fs::read_to_string(dir.path().join("game/yomi.lock")).unwrap();
    assert!(
        lock.contains("name = \"easing\"\nversion = \"1.0.0\""),
        "{lock}"
    );
}

#[test]
fn two_packages_with_the_same_name_in_a_repository_are_an_error() {
    let dir = repository_with_a_library_inside();
    let repo = dir.path().join("kits");
    write(
        &repo.join("old/yomi.toml"),
        "[project]\nname = \"easing\"\nversion = \"0.1.0\"\n\n[lib]\n",
    );
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "second"]);
    git(&repo, &["tag", "-f", "v1"]);
    let home = dir.path().join("home");
    let out = yomi(&dir.path().join("game"), &home, &["check"]);
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(
        err.contains(
            "'easing': more than one package with this name in the repository (old, yomi/easing)"
        ),
        "{err}"
    );
}

/// A workspace: a virtual root with the library `ui_kit` and the game `demo` (which uses `ui_kit` and, through
/// `[workspace.dependencies]`, the git library `easing` of `workspace()`).
fn virtual_workspace() -> tempfile::TempDir {
    let dir = workspace();
    let root = dir.path().join("ws");
    let url = dir
        .path()
        .join("easing")
        .display()
        .to_string()
        .replace('\\', "/");
    write(
        &root.join("yomi.toml"),
        &format!(
            "[workspace]\nmembers = [\"libs/*\", \"demo\"]\nexclude = [\"libs/old\"]\n\n[workspace.dependencies]\neasing = {{ git = \"{url}\", tag = \"v1.2.0\" }}\n"
        ),
    );
    write(
        &root.join("libs/ui_kit/yomi.toml"),
        "[project]\nname = \"ui_kit\"\nversion = \"0.3.0\"\n\n[lib]\n\n[modules]\nentry = \"button.yomi\"\n\n[dependencies]\neasing = { workspace = true }\n",
    );
    write(
        &root.join("libs/ui_kit/button.yomi"),
        "use easing::curve\n\npub fn press() -> int {\n    return curve::linear(2)\n}\n",
    );
    write(&root.join("libs/old/yomi.toml"), "not toml");
    write(
        &root.join("demo/yomi.toml"),
        "[project]\nname = \"demo\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"main.yomi\"\n\n[dependencies]\nui_kit = { path = \"../libs/ui_kit\" }\n",
    );
    write(
        &root.join("demo/main.yomi"),
        "use ui_kit::button\n\nlabel start {\n    let x = button::press()\n    end\n}\n",
    );
    dir
}

// @spec: workspace.lock workspace.dependencies workspace.root workspace.search
#[test]
fn a_workspace_has_one_lock_file_for_its_members() {
    let dir = virtual_workspace();
    let home = dir.path().join("home");
    let ws = dir.path().join("ws");
    let out = yomi(&ws.join("demo"), &home, &["run", "--auto"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(!ws.join("demo/yomi.lock").exists());
    let lock = std::fs::read_to_string(ws.join("yomi.lock")).unwrap();
    for entry in [
        "name = \"demo\"\nversion = \"0.1.0\"\ndependencies = [\"ui_kit\"]",
        "name = \"easing\"\nversion = \"1.2.0\"\nsource = ",
        "name = \"ui_kit\"\nversion = \"0.3.0\"\ndependencies = [\"easing\"]",
    ] {
        assert!(lock.contains(entry), "{lock}");
    }
    // the same lock file from the library's directory
    let out = yomi(&ws.join("libs/ui_kit"), &home, &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(ws.join("yomi.lock")).unwrap(), lock);
}

// @spec: workspace.target workspace.option workspace.outside-members workspace.per-member
#[test]
fn members_are_chosen_with_p_or_all_with_workspace() {
    let dir = virtual_workspace();
    let home = dir.path().join("home");
    let ws = dir.path().join("ws");
    let out = yomi(&ws, &home, &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = yomi(&ws, &home, &["run", "--auto"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("choose a member with -p"));
    let out = yomi(&ws, &home, &["run", "--auto", "-p", "demo"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = yomi(&ws, &home, &["check", "-p", "nothing"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out.stderr).contains("no member named 'nothing'"));
    let out = yomi(
        &ws.join("demo"),
        &home,
        &["build", "--workspace", "-o", "x"],
    );
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    write(
        &ws.join("demo/main.yomi"),
        "label start {\n    let x = nope\n}\n",
    );
    let out = yomi(&ws.join("demo"), &home, &["check", "--workspace"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
}

// @spec: workspace.search workspace.dependencies
#[test]
fn workspace_errors_are_reported() {
    let dir = virtual_workspace();
    let home = dir.path().join("home");
    let ws = dir.path().join("ws");
    write(
        &ws.join("stray/yomi.toml"),
        "[project]\nname = \"stray\"\nversion = \"0.1.0\"\n",
    );
    let out = yomi(&ws.join("stray"), &home, &["check"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("not in its members or exclude"),
        "{}",
        text(&out.stderr)
    );
    write(
        &ws.join("demo/yomi.toml"),
        "[project]\nname = \"demo\"\nversion = \"0.1.0\"\n\n[dependencies]\nzzz = { workspace = true }\n",
    );
    let out = yomi(&ws.join("demo"), &home, &["check", "main.yomi"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("[workspace.dependencies] has no 'zzz'"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn a_library_without_an_entry_file_is_checked_whole_and_its_test_is_skipped() {
    let dir = workspace();
    let home = dir.path().join("home");
    let ui_kit = dir.path().join("ui_kit");
    write(
        &ui_kit.join("menu.yomi"),
        "pub label open() {\n    let n = 1\n}\n",
    );
    let out = yomi(&ui_kit, &home, &["check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    // no warning for a label that nothing calls: a library is called from outside
    assert!(!text(&out.stderr).contains("open"), "{}", text(&out.stderr));
    let out = yomi(&ui_kit, &home, &["test"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("skipped the exploration"),
        "{}",
        text(&out.stdout)
    );
    let out = yomi(&ui_kit, &home, &["test", "--json"]);
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["skipped"], true);
    write(
        &ui_kit.join("menu.yomi"),
        "pub label open() {\n    let n = nope\n}\n",
    );
    let out = yomi(&ui_kit, &home, &["check"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    let out = yomi(&ui_kit, &home, &["test"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    let out = yomi(&ui_kit, &home, &["run"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
}

#[test]
fn dependency_cycles_conflicts_and_broken_lock_files_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let home = root.join("home");

    // Cycle: app -> a -> b -> a
    write(
        &root.join("a/yomi.toml"),
        "[project]\nname = \"a\"\nversion = \"0.1.0\"\n\n[lib]\n\n[dependencies]\nb = { path = \"../b\" }\n",
    );
    write(
        &root.join("a/m.yomi"),
        "pub fn f() -> int {\n    return 1\n}\n",
    );
    write(
        &root.join("b/yomi.toml"),
        "[project]\nname = \"b\"\nversion = \"0.1.0\"\n\n[lib]\n\n[dependencies]\na = { path = \"../a\" }\n",
    );
    write(
        &root.join("b/m.yomi"),
        "pub fn g() -> int {\n    return 2\n}\n",
    );
    write(
        &root.join("app/yomi.toml"),
        "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\na = { path = \"../a\" }\n",
    );
    write(&root.join("app/main.yomi"), "label start {\n    end\n}\n");

    let out = yomi(&root.join("app"), &home, &["check"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).to_lowercase().contains("cycle") || text(&out.stderr).contains("a"),
        "{}",
        text(&out.stderr)
    );

    // Conflict: same package name `shared` from two different paths.
    write(
        &root.join("s1/yomi.toml"),
        "[project]\nname = \"shared\"\nversion = \"0.1.0\"\n\n[lib]\n",
    );
    write(
        &root.join("s1/x.yomi"),
        "pub fn x() -> int {\n    return 1\n}\n",
    );
    write(
        &root.join("s2/yomi.toml"),
        "[project]\nname = \"shared\"\nversion = \"0.2.0\"\n\n[lib]\n",
    );
    write(
        &root.join("s2/x.yomi"),
        "pub fn x() -> int {\n    return 2\n}\n",
    );
    write(
        &root.join("p1/yomi.toml"),
        "[project]\nname = \"p1\"\nversion = \"0.1.0\"\n\n[lib]\n\n[dependencies]\nshared = { path = \"../s1\" }\n",
    );
    write(
        &root.join("p1/m.yomi"),
        "pub fn f() -> int {\n    return 1\n}\n",
    );
    write(
        &root.join("p2/yomi.toml"),
        "[project]\nname = \"p2\"\nversion = \"0.1.0\"\n\n[lib]\n\n[dependencies]\nshared = { path = \"../s2\" }\n",
    );
    write(
        &root.join("p2/m.yomi"),
        "pub fn g() -> int {\n    return 2\n}\n",
    );
    write(
        &root.join("conflict/yomi.toml"),
        "[project]\nname = \"conflict\"\nversion = \"0.1.0\"\n\n[dependencies]\np1 = { path = \"../p1\" }\np2 = { path = \"../p2\" }\n",
    );
    write(
        &root.join("conflict/main.yomi"),
        "label start {\n    end\n}\n",
    );

    let out = yomi(&root.join("conflict"), &home, &["check"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("shared"),
        "{}",
        text(&out.stderr)
    );

    // Malformed yomi.lock is rejected.
    write(
        &root.join("badlock/yomi.toml"),
        "[project]\nname = \"badlock\"\nversion = \"0.1.0\"\n\n[dependencies]\ns1 = { path = \"../s1\" }\n",
    );
    write(
        &root.join("badlock/main.yomi"),
        "label start {\n    end\n}\n",
    );
    write(&root.join("badlock/yomi.lock"), "not = [valid toml");
    let out = yomi(&root.join("badlock"), &home, &["check"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("yomi.lock"),
        "{}",
        text(&out.stderr)
    );
}

// @spec: dep-command.update dep-command.fetch
#[test]
fn selective_update_and_git_rev_dependencies_work() {
    let dir = workspace();
    let root = dir.path();
    let home = root.join("home");
    let quest = root.join("quest");
    let easing = root.join("easing");

    assert_eq!(yomi(&quest, &home, &["fetch"]).status.code(), Some(0));
    let first_sha = git(&easing, &["rev-parse", "HEAD"]).trim().to_string();

    // Update tag to a second commit, then selectively update `easing`.
    write(
        &easing.join("curve.yomi"),
        "pub fn linear(t: int) -> int {\n    return t + 10\n}\n",
    );
    git(&easing, &["commit", "-qam", "second"]);
    git(&easing, &["tag", "-f", "v1.2.0"]);

    let out = yomi(&quest, &home, &["update", "easing"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = yomi(&quest, &home, &["run", "--auto"]);
    assert!(
        text(&out.stdout).contains("押した: 11"),
        "{}",
        text(&out.stdout)
    );

    // A separate project pinned to the first commit via `rev = "..."` still sees the first commit.
    let url = easing.display().to_string().replace('\\', "/");
    write(
        &root.join("pinned/yomi.toml"),
        &format!(
            "[project]\nname = \"pinned\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"main.script.yomi\"\n\n[dependencies]\neasing = {{ git = \"{url}\", rev = \"{first_sha}\" }}\n"
        ),
    );
    write(
        &root.join("pinned/main.script.yomi"),
        "use easing::curve\nlabel start {\n    val: ${curve::linear(1)}\n    end\n}\n",
    );
    let out = yomi(&root.join("pinned"), &home, &["run", "--auto"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("val: 1"),
        "{}",
        text(&out.stdout)
    );
    let lock = std::fs::read_to_string(root.join("pinned/yomi.lock")).unwrap();
    assert!(
        lock.contains(&format!("?rev={first_sha}#{first_sha}")),
        "{lock}"
    );
}

// @spec: workspace.not-nested
#[test]
fn workspace_rejects_missing_member_and_nested_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let home = root.join("home");

    // Missing member path in `[workspace]`.
    write(
        &root.join("missing/yomi.toml"),
        "[workspace]\nmembers = [\"does_not_exist\"]\n",
    );
    let out = yomi(&root.join("missing"), &home, &["check"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("does_not_exist"),
        "{}",
        text(&out.stderr)
    );

    // Nested `[workspace]` inside another workspace.
    write(
        &root.join("outer/yomi.toml"),
        "[workspace]\nmembers = [\"inner\"]\n",
    );
    write(
        &root.join("outer/inner/yomi.toml"),
        "[workspace]\nmembers = [\"pkg\"]\n",
    );
    write(
        &root.join("outer/inner/pkg/yomi.toml"),
        "[project]\nname = \"pkg\"\nversion = \"0.1.0\"\n",
    );
    write(
        &root.join("outer/inner/pkg/main.yomi"),
        "label start {\n    end\n}\n",
    );
    let out = yomi(&root.join("outer"), &home, &["check"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
}

// @spec: workspace.option-position workspace.root-project workspace.fetch-update
#[test]
fn the_member_options_go_anywhere_and_a_root_with_a_project_is_a_member() {
    let dir = virtual_workspace();
    let home = dir.path().join("home");
    let ws = dir.path().join("ws");
    let out = yomi(&ws, &home, &["-p", "demo", "run", "--auto"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = yomi(&ws.join("demo"), &home, &["--workspace", "check"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));

    // `fetch` from one member writes the one lock file with every member
    std::fs::remove_file(ws.join("yomi.lock")).unwrap();
    let out = yomi(&ws.join("libs/ui_kit"), &home, &["fetch"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let lock = std::fs::read_to_string(ws.join("yomi.lock")).unwrap();
    assert!(lock.contains("name = \"demo\""), "{lock}");
    assert!(!ws.join("libs/ui_kit/yomi.lock").exists());

    // A virtual root takes `[workspace]` only
    let toml = std::fs::read_to_string(ws.join("yomi.toml")).unwrap();
    write(
        &ws.join("yomi.toml"),
        &format!("{toml}\n[lints]\nunused_variable = \"allow\"\n"),
    );
    let out = yomi(&ws, &home, &["check"]);
    assert!(
        text(&out.stderr).contains("unknown key 'lints'"),
        "{}",
        text(&out.stderr)
    );

    // With `[project]` the root is a member too
    write(
        &ws.join("yomi.toml"),
        &format!(
            "{toml}\n[project]\nname = \"hub\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"hub.yomi\"\n"
        ),
    );
    let out = yomi(&ws.join("demo"), &home, &["check", "-p", "hub"]);
    assert!(
        !text(&out.stderr).contains("no member named"),
        "{}",
        text(&out.stderr)
    );
    let out = yomi(&ws.join("demo"), &home, &["check", "-p", "hubs"]);
    assert!(text(&out.stderr).contains("no member named 'hubs'"));
}

// @spec: dep-lock.version dep-lock.option-position dep-git.read-only
#[test]
fn the_lock_options_go_anywhere_and_fmt_leaves_the_dependencies() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    assert_eq!(yomi(&quest, &home, &["fetch"]).status.code(), Some(0));
    let lock = std::fs::read_to_string(quest.join("yomi.lock")).unwrap();
    assert!(lock.contains("version = 1\n"), "{lock}");
    for args in [
        ["--locked", "--offline", "check"],
        ["check", "--locked", "--offline"],
    ] {
        let out = yomi(&quest, &home, &args);
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    }

    // `util.yomi` of the dependency is not formatted as `yomi fmt` would write it
    let util = dir.path().join("ui_kit/util.yomi");
    let loose = "pub fn one()->int{\n  let unused=0\n  return 1\n}\n";
    write(&util, loose);
    let out = yomi(&quest, &home, &["fmt", "src"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(&util).unwrap(), loose);

    write(
        &quest.join("yomi.lock"),
        &lock.replace("version = 1\n", "version = 9\n"),
    );
    let out = yomi(&quest, &home, &["check"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(
        text(&out.stderr).contains("yomi.lock"),
        "{}",
        text(&out.stderr)
    );
}

// @spec: dep-package.directory dep-package.name dep-package.version
#[test]
fn a_package_needs_a_name_and_a_version_of_the_allowed_forms() {
    let dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    write(&dir.path().join("main.yomi"), "label start {\n    end\n}\n");
    let check = |project: &str| {
        write(
            &dir.path().join("yomi.toml"),
            &format!("[project]\n{project}\n\n[modules]\nentry = \"main.yomi\"\n"),
        );
        let out = yomi(dir.path(), home.path(), &["check"]);
        (out.status.code(), text(&out.stderr))
    };
    for name in [
        "Kit",
        "9kit",
        "std",
        "present",
        "sketch",
        "migrations",
        "schema",
        "v2",
        "match",
    ] {
        let (code, err) = check(&format!("name = \"{name}\"\nversion = \"0.1.0\""));
        assert_eq!(code, Some(1), "{name}");
        assert!(
            err.contains(&format!("'{name}' is not a valid value of 'project.name'")),
            "{err}"
        );
    }
    let long = "a".repeat(65);
    assert_eq!(
        check(&format!("name = \"{long}\"\nversion = \"0.1.0\"")).0,
        Some(1)
    );
    let (_, err) = check("name = \"kit\"");
    assert!(err.contains("'project.version' is required"), "{err}");
    let (_, err) = check("version = \"0.1.0\"");
    assert!(err.contains("'project.name' is required"), "{err}");
    let (_, err) = check("name = \"kit\"\nversion = \"1.2\"");
    assert!(
        err.contains("'1.2' is not a valid value of 'project.version'"),
        "{err}"
    );
    for version in ["1.2.3", "0.3.0-beta.1"] {
        let (code, err) = check(&format!("name = \"kit_2\"\nversion = \"{version}\""));
        assert_eq!(code, Some(0), "{version}: {err}");
    }
    let ok = "a".repeat(64);
    assert_eq!(
        check(&format!("name = \"{ok}\"\nversion = \"0.1.0\"")).0,
        Some(0)
    );
}

// @spec: dep-diag.project-file
#[test]
fn wrong_types_and_unknown_keys_in_a_dependency_name_their_key() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    let toml = std::fs::read_to_string(quest.join("yomi.toml")).unwrap();
    for (line, key) in [
        (
            "ui_kit = { path = \"../ui_kit\", version = 3 }",
            "dependencies.ui_kit.version",
        ),
        (
            "ui_kit = { path = \"../ui_kit\", nope = \"x\" }",
            "dependencies.ui_kit.nope",
        ),
    ] {
        write(
            &quest.join("yomi.toml"),
            &toml.replace("ui_kit = { path = \"../ui_kit\" }", line),
        );
        let out = yomi(&quest, &home, &["check"]);
        let err = text(&out.stderr);
        // The wrong type is an error, and the unknown key a warning
        assert_eq!(
            out.status.code(),
            Some(i32::from(key.ends_with("version"))),
            "{line}: {err}"
        );
        assert!(err.contains(key), "{line}: {err}");
    }
}

// @spec: dep-package.script-only
#[test]
fn the_host_commands_of_a_dependency_are_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let (root, home) = (dir.path(), dir.path().join("home"));
    write(
        &root.join("kit/yomi.toml"),
        "[project]\nname = \"kit\"\nversion = \"0.1.0\"\n\n[lib]\n\n[host]\ndecls = \"host.json\"\n",
    );
    write(
        &root.join("kit/host.json"),
        r#"{
  "format": "yomi-decls",
  "version": 3,
  "commands": [
    { "name": "stage::bg", "kind": "stop", "params": [{ "name": "name", "type": "str" }], "returns": null }
  ]
}"#,
    );
    write(
        &root.join("kit/scene.yomi"),
        "pub label show() {\n    @stage::bg(\"forest\")\n}\n",
    );
    write(
        &root.join("quest/yomi.toml"),
        "[project]\nname = \"quest\"\nversion = \"0.1.0\"\n\n[modules]\nroot = \"src\"\nentry = \"main.script.yomi\"\n\n[dependencies]\nkit = { path = \"../kit\" }\n",
    );
    write(
        &root.join("quest/src/main.script.yomi"),
        "use kit::scene\n\nlabel start {\n    call scene::show()\n    end\n}\n",
    );
    // The library itself is checked with its own declarations
    let out = yomi(&root.join("kit"), &home, &["check", "scene.yomi"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    // ...but a project that depends on it does not get them
    let out = yomi(&root.join("quest"), &home, &["check"]);
    let err = text(&out.stderr) + &text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(
        err.contains("there is no fn or command named 'stage::bg'"),
        "{err}"
    );
}

// @spec: dep-modules.dialects
#[test]
fn the_dialect_of_a_dependency_converts_the_files_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let (root, home) = (dir.path(), dir.path().join("home"));
    write(
        &root.join("kit/yomi.toml"),
        "[project]\nname = \"kit\"\nversion = \"0.1.0\"\n\n[lib]\n\n[dialects]\nlist = \"list_dialect\"\n",
    );
    // `tea 3` is `pub const tea: int = 3`
    write(
        &root.join("kit/list_dialect.yomi"),
        "use dialect\n\npub fn lower(input: dialect::Input) -> dialect::Lowered {\n    let mut b = dialect::Builder::new()\n    for l in dialect::lines(input.src) {\n        let words = l.body.split(\" \")\n        if words.len() == 2 {\n            b.line(l.number, \"pub const ${words[0]}: int = ${words[1]}\")\n        } else {\n            b.problem(l.number, l.col, \"write `name price`\")\n        }\n    }\n    b.finish()\n}\n",
    );
    let quest = root.join("quest");
    let manifest = "[project]\nname = \"quest\"\nversion = \"0.1.0\"\n\n[modules]\nroot = \"src\"\nentry = \"main.script.yomi\"\n\n[dependencies]\nkit = { path = \"../kit\" }\n";
    write(&quest.join("yomi.toml"), manifest);
    write(&quest.join("src/prices.list.yomi"), "tea 3\n");
    write(
        &quest.join("src/main.script.yomi"),
        "use prices\n\nlabel start {\n    値段は ${prices::tea}\n    end\n}\n",
    );
    let out = yomi(&quest, &home, &["run"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("値段は 3"));
    // The same name in the project and in the dependency is an error
    write(
        &quest.join("yomi.toml"),
        &format!("{manifest}\n[dialects]\nlist = \"mine\"\n"),
    );
    let out = yomi(&quest, &home, &["check"]);
    let err = text(&out.stderr) + &text(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(
        err.contains("the dialect name 'list' is used by more than one package"),
        "{err}"
    );
}

/// A `git` URL that looks like an option of git is not read as one, so checking a project does not run a command it names.
#[test]
fn a_git_url_is_not_read_as_an_option() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let home = root.join("home");
    write(&root.join("quest/main.yomi"), "label start {\n    end\n}\n");
    for reference in ["tag = \"v1\"", "rev = \"0123456\""] {
        write(
            &root.join("quest/yomi.toml"),
            &format!(
                "[project]\nname = \"quest\"\nversion = \"0.1.0\"\n\n[dependencies]\neasing = {{ git = \"--upload-pack=echo ran > ../../../../ran;\", {reference} }}\n"
            ),
        );
        let out = yomi(&root.join("quest"), &home, &["check", "main.yomi"]);
        assert!(!out.status.success());
        let err = text(&out.stderr) + &text(&out.stdout);
        assert!(err.contains("easing"), "{err}");
        assert!(!err.contains("not found"), "a shell ran: {err}");
    }
}

// @spec: dep-lock.source
#[test]
fn a_lock_file_whose_commit_is_not_a_commit_is_refused_and_nothing_is_deleted() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    let kept = dir.path().join("kept/important.txt");
    write(&kept, "keep");
    let easing = dir.path().join("easing");
    // Names that git takes as commits, and that would be paths out of the cache
    git(&easing, &["branch", "a"]);
    assert_eq!(yomi(&quest, &home, &["fetch"]).status.code(), Some(0));
    let lock = std::fs::read_to_string(quest.join("yomi.lock")).unwrap();
    let commit = git(&easing, &["rev-parse", "HEAD"]).trim().to_string();
    for bad in [
        "a",
        "",
        "../../../../kept",
        &commit[..12],
        "あいうえおかきくけこ",
    ] {
        write(&quest.join("yomi.lock"), &lock.replace(&commit, bad));
        let out = yomi(&quest, &home, &["check"]);
        assert_eq!(out.status.code(), Some(1), "{bad}");
        let err = text(&out.stderr);
        assert!(
            err.contains("yomi.lock") && !err.contains("panicked"),
            "{bad}: {err}"
        );
    }
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), "keep");
}

// @spec: dep-lock.no-links
#[cfg(unix)]
#[test]
fn a_lock_file_that_is_a_link_is_replaced_and_not_written_through() {
    let dir = workspace();
    let home = dir.path().join("home");
    let quest = dir.path().join("quest");
    let outside = dir.path().join("outside");
    for before in [None, Some("mine")] {
        if let Some(t) = before {
            write(&outside, t);
        }
        let _ = std::fs::remove_file(quest.join("yomi.lock"));
        std::os::unix::fs::symlink(&outside, quest.join("yomi.lock")).unwrap();
        let _ = yomi(&quest, &home, &["update"]);
        assert_eq!(std::fs::read_to_string(&outside).ok().as_deref(), before);
    }
}

#[test]
fn a_hook_of_git_does_not_change_the_repository_that_dependencies_use() {
    let dir = workspace();
    let quest = dir.path().join("quest");
    let index = dir.path().join("index-of-the-project");
    write(&index, "not touched");
    let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .arg("check")
        .current_dir(&quest)
        .env("YOMI_CLI_LANG", "en")
        .env("YOMI_HOME", dir.path().join("home"))
        .env("GIT_DIR", quest.join(".git"))
        .env("GIT_INDEX_FILE", &index)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(std::fs::read_to_string(&index).unwrap(), "not touched");
}
