//! Unit tests of reading `yomi.toml`: every key, unknown keys as warnings, wrong types as errors, and where errors are.

use std::path::{Path, PathBuf};

use yomi_core::{DiagCode, Diagnostic, Severity};

use super::{Level, find, parse};

const HEAD: &str = "[project]\nname = \"quest\"\nversion = \"0.1.0\"\n";

/// Reads `text`, adding the required `project.name` and `project.version` when it does not set them.
fn read(text: &str) -> (Option<super::Project>, Vec<super::Issue>) {
    let text = if text.contains("name = \"quest\"") {
        text.to_string()
    } else if text.contains("[project]\n") {
        text.replace("[project]\n", HEAD)
    } else {
        format!("{text}\n{HEAD}")
    };
    parse(Path::new("game/yomi.toml"), &text, "0.4.0")
}

fn codes(issues: &[super::Issue]) -> Vec<&'static str> {
    issues.iter().map(|i| i.code).collect()
}

#[test]
fn every_item_is_read_and_paths_are_joined_to_the_project_directory() {
    let (project, issues) = read(
        r#"
[project]
name = "quest"
version = "0.1.0"
yomi-version = "0.4"

[modules]
root = "src"
entry = "main.yomi"

[host]
decls = "target/decls.json"

[lints]
unused_variable = "allow"
unused_import = "deny"
"#,
    );
    assert!(issues.is_empty(), "{issues:?}");
    let p = project.unwrap();
    assert_eq!(p.name, "quest");
    assert_eq!(p.root, PathBuf::from("game/src"));
    assert_eq!(p.entry, Some(PathBuf::from("game/src/main.yomi")));
    assert_eq!(p.decls, Some(PathBuf::from("game/target/decls.json")));
    assert_eq!(p.lints.level(DiagCode::UnusedVariable), Level::Allow);
    assert_eq!(p.lints.level(DiagCode::UnusedImport), Level::Deny);
    assert_eq!(p.lints.level(DiagCode::UnreachablePattern), Level::Warn);
}

#[test]
fn an_empty_file_uses_the_project_directory_and_a_file_in_the_current_directory_gives_plain_paths()
{
    let (p, _) = read("");
    assert_eq!(p.unwrap().root, PathBuf::from("game"));
    let (p, _) = parse(
        Path::new("yomi.toml"),
        &format!("[modules]\nentry = \"main.yomi\"\n{HEAD}"),
        "0.4.0",
    );
    let p = p.unwrap();
    assert_eq!(p.root, PathBuf::from("."));
    assert_eq!(p.entry, Some(PathBuf::from("main.yomi")));
}

#[test]
fn unknown_keys_are_warnings_and_the_project_is_still_read() {
    let (project, issues) = read("[package]\nname = \"x\"\n[modules]\nmain = \"a.yomi\"\n");
    assert!(project.is_some());
    assert_eq!(codes(&issues), ["project_file_unknown_key"; 2]);
    assert!(issues.iter().all(|i| i.severity == Severity::Warning));
    assert_eq!(issues[1].args, [("key", "modules.main".to_string())]);
}

#[test]
fn the_edition_key_is_reserved_and_every_value_is_an_error() {
    let (project, issues) = read("[project]\nedition = \"2027\"\n");
    assert!(project.is_none());
    assert_eq!(codes(&issues), ["project_file_edition"]);
    assert_eq!(issues[0].args, [("value", "2027".to_string())]);
    let (_, issues) = read("[project]\nedition = 2027\n");
    assert_eq!(codes(&issues), ["project_file_type"]);
}

#[test]
fn the_top_of_a_drive_is_not_a_place_for_modules() {
    let (project, issues) = read("[modules]\nroot = \"/\"\n");
    assert!(project.is_none());
    assert_eq!(codes(&issues), ["project_file_root"]);
    assert_eq!(issues[0].args, [("value", "/".to_string())]);
    // The project directory itself may be there
    let text = format!("[modules]\nroot = \".\"\n{HEAD}");
    let (project, issues) = parse(Path::new("/yomi.toml"), &text, "0.4.0");
    assert!(project.is_some() && issues.is_empty(), "{issues:?}");
    assert!(super::is_drive_top(Path::new("/")));
    assert!(!super::is_drive_top(Path::new("")));
    assert!(!super::is_drive_top(Path::new("no/such/directory")));
}

#[test]
fn wrong_types_and_lint_codes_are_errors() {
    let (project, issues) = read(
        "modules = 1\n[host]\ndecls = 3\n[lints]\nunused_variable = \"forbid\"\nunknown_name = \"allow\"\n",
    );
    assert!(project.is_none());
    assert_eq!(
        codes(&issues),
        [
            "project_file_type",
            "project_file_type",
            "project_file_type",
            "project_file_lint_code"
        ]
    );
}

#[test]
fn the_steps_in_a_second_are_a_positive_integer() {
    let (project, issues) = read("[time]\nsteps-per-second = 60\n");
    assert_eq!(codes(&issues), Vec::<&str>::new());
    assert_eq!(project.unwrap().step_rate.unwrap().per_second(), 60);
    for wrong in ["0", "-1", "60.0", "\"60\"", "4294967296"] {
        let (project, issues) = read(&format!("[time]\nsteps-per-second = {wrong}\n"));
        assert!(project.is_none(), "{wrong}");
        assert_eq!(codes(&issues), ["project_file_type"], "{wrong}");
        assert_eq!(
            issues[0].args[1],
            ("expected", "positive integer".to_string())
        );
    }
}

#[test]
fn syntax_errors_have_a_place() {
    let text = "[modules]\nroot = \n";
    let (project, issues) = read(text);
    assert!(project.is_none());
    assert_eq!(codes(&issues), ["project_file_syntax"]);
    assert_eq!(issues[0].line_col(text).0, 2);
}

#[test]
fn yomi_version_is_compared_by_numbers() {
    for (required, ok) in [
        ("0.4", true),
        ("0.4.0", true),
        ("0.3.9", true),
        ("0.4.1", false),
        ("1.0", false),
    ] {
        let (project, issues) = read(&format!("[project]\nyomi-version = \"{required}\"\n"));
        assert_eq!(project.is_some(), ok, "{required}: {issues:?}");
    }
    let (_, issues) = read("[project]\nyomi-version = \"latest\"\n");
    assert_eq!(codes(&issues), ["project_file_version"]);
    assert_eq!(issues[0].args[1], ("current", String::new()));
}

/// The warnings of a script with an unused `use` (`unused_import`) and an unused variable (`unused_variable`).
fn compiled() -> Result<((), Vec<Diagnostic>), Vec<Diagnostic>> {
    let source = "use std::math\nlabel start {\n    let x = 1\n    end\n}\n";
    let sources = [yomi_core::Source::new(
        yomi_core::SourceKind::Core,
        "main",
        source,
    )];
    let options = yomi_core::CompileOptions::default().entry_label("main::start");
    let mut reg = yomi_core::Registry::new();
    yomi_std::register_all(&mut reg).unwrap();
    yomi_core::compile(&sources, &reg, &options).map(|(_, w)| ((), w))
}

#[test]
fn lints_drop_allowed_warnings_and_turn_denied_ones_into_errors() {
    let (_, warnings) = compiled().unwrap();
    let mut found: Vec<_> = warnings.iter().map(|d| d.code).collect();
    found.sort_by_key(|c| c.as_str());
    assert_eq!(found, [DiagCode::UnusedImport, DiagCode::UnusedVariable]);

    let (p, _) = read("[lints]\nunused_variable = \"allow\"\nunused_import = \"deny\"\n");
    let lints = p.unwrap().lints;
    let out = lints.apply(warnings, None);
    let severities: Vec<_> = out.iter().map(|d| (d.code, d.severity)).collect();
    assert_eq!(severities, [(DiagCode::UnusedImport, Severity::Error)]);
    assert!(lints.apply_result(compiled(), None).is_err());

    let (p, _) = read("[lints]\nunused_variable = \"allow\"\nunused_import = \"allow\"\n");
    assert!(
        p.unwrap()
            .lints
            .apply_result(compiled(), None)
            .is_ok_and(|(_, w)| w.is_empty())
    );
}

#[test]
fn find_walks_up_and_keeps_the_form_of_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let sub = dir.path().join("a/b");
    std::fs::create_dir_all(&sub).unwrap();
    assert_eq!(find(&sub), None);
    std::fs::write(dir.path().join("a/yomi.toml"), "").unwrap();
    assert_eq!(find(&sub), Some(dir.path().join("a/yomi.toml")));
}

#[test]
fn name_and_version_are_required_and_checked() {
    let (p, issues) = parse(Path::new("yomi.toml"), "", "0.4.0");
    assert!(p.is_none());
    assert_eq!(codes(&issues), ["project_file_missing_key"; 2]);
    for (name, version) in [
        ("Quest", "0.1.0"),
        ("my-game", "0.1.0"),
        ("std", "0.1.0"),
        ("v2", "0.1.0"),
        ("quest", "0.1"),
    ] {
        let text = format!("[project]\nname = \"{name}\"\nversion = \"{version}\"\n");
        let (p, issues) = parse(Path::new("yomi.toml"), &text, "0.4.0");
        assert!(p.is_none(), "{name} {version}");
        assert_eq!(codes(&issues), ["project_file_package"], "{name} {version}");
    }
}

#[test]
fn dependencies_are_read_with_their_sources() {
    use super::{DependencySource, GitRef};
    let (p, issues) = read(
        "[lib]\n[dependencies]\nui = { path = \"../ui\", version = \"0.2\" }\neasing = { git = \"https://example.com/e\", tag = \"v1\" }\nd = { git = \"u\", rev = \"ABCDEF0\" }\n",
    );
    assert!(issues.is_empty(), "{issues:?}");
    let p = p.unwrap();
    assert!(p.lib);
    let deps: Vec<_> = p
        .dependencies
        .iter()
        .map(|d| (d.name.as_str(), d.source.clone()))
        .collect();
    assert_eq!(
        deps,
        [
            (
                "d",
                DependencySource::Git {
                    url: "u".into(),
                    reference: GitRef::Rev("abcdef0".into())
                }
            ),
            (
                "easing",
                DependencySource::Git {
                    url: "https://example.com/e".into(),
                    reference: GitRef::Tag("v1".into())
                }
            ),
            ("ui", DependencySource::Path(PathBuf::from("game/../ui"))),
        ]
    );
    assert_eq!(
        p.dependencies[2].version.as_ref().unwrap().to_string(),
        "^0.2"
    );
}

#[test]
fn wrong_dependencies_are_errors() {
    for (entry, code) in [
        ("a = \"1.2\"", "dependency_registry_unsupported"),
        (
            "a = { version = \"1.2\" }",
            "dependency_registry_unsupported",
        ),
        ("a = { path = \"x\", git = \"y\" }", "dependency_source"),
        ("a = { git = \"y\" }", "dependency_source"),
        (
            "a = { git = \"y\", tag = \"t\", rev = \"abcdef0\" }",
            "dependency_source",
        ),
        ("a = { path = \"x\", tag = \"t\" }", "dependency_source"),
        (
            "a = { git = \"y\", rev = \"main\" }",
            "project_file_package",
        ),
        (
            "a = { path = \"x\", version = \"one\" }",
            "project_file_package",
        ),
        ("A = { path = \"x\" }", "project_file_package"),
        ("a = 1", "project_file_type"),
    ] {
        let (p, issues) = read(&format!("[dependencies]\n{entry}\n"));
        assert!(p.is_none(), "{entry}");
        assert_eq!(codes(&issues), [code], "{entry}");
    }
}
