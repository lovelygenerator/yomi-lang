//! Reads a project with a path dependency through the public API: what is collected, what is written, and the warnings of
//! the dependency.

use std::path::Path;

use yomi_core::Severity;
use yomi_resolver::{deps, modules, project};

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// The project `quest` and the library `kit` it depends on, each with an unused variable.
fn quest() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        &root.join("kit/yomi.toml"),
        "[project]\nname = \"kit\"\nversion = \"0.1.0\"\n\n[lib]\n",
    );
    write(
        &root.join("kit/util.yomi"),
        "pub fn one() -> int {\n    let unused = 0\n    return 1\n}\n",
    );
    write(
        &root.join("quest/yomi.toml"),
        "[project]\nname = \"quest\"\nversion = \"0.1.0\"\n\n[dependencies]\nkit = { path = \"../kit\" }\n",
    );
    write(
        &root.join("quest/main.yomi"),
        "use kit::util\n\nlabel start {\n    let unused = util::one()\n    end\n}\n",
    );
    dir
}

fn load(dir: &Path) -> project::Project {
    let file = project::find(&dir.join("quest")).unwrap();
    let (project, issues, _) = project::load(&file);
    assert!(issues.is_empty(), "{issues:?}");
    project.unwrap()
}

// @spec: resolver-api.writes
#[test]
fn only_a_resolve_that_may_write_makes_the_lock_file() {
    let dir = quest();
    let project = load(dir.path());
    let lock = dir.path().join("quest/yomi.lock");
    deps::resolve(&project, &deps::Options::for_tools()).unwrap();
    assert!(!lock.exists());
    deps::resolve(&project, &deps::Options::default()).unwrap();
    assert!(lock.is_file());
}

// @spec: resolver-api.collect-root-only resolver-api.dependency-warnings
#[test]
fn dependencies_are_added_by_extend_and_their_warnings_are_dropped() {
    let dir = quest();
    let project = load(dir.path());
    let loaded = deps::resolve(&project, &deps::Options::for_tools()).unwrap();

    let (mut files, entry) = modules::collect(&dir.path().join("quest/main.yomi"), None).unwrap();
    let names = |files: &[modules::SourceFile]| -> Vec<String> {
        files.iter().map(|f| f.module.clone()).collect()
    };
    assert_eq!(names(&files), ["main"]);
    loaded.extend(&mut files).unwrap();
    assert_eq!(names(&files), ["main", "kit::util"]);

    let options = project::with_packages(project::options_with(&loaded.dialects), &loaded)
        .entry_label(&modules::start_label(&files, entry, None));
    let compile = || {
        yomi_core::compile(
            &modules::sources(&files),
            &yomi_core::Registry::new(),
            &options,
        )
    };
    let modules_of = |deps| -> Vec<String> {
        let (_, warnings) = project.lints.apply_result(compile(), deps).unwrap();
        assert!(warnings.iter().all(|d| d.severity == Severity::Warning));
        warnings.into_iter().map(|d| d.module).collect()
    };
    assert_eq!(modules_of(None), ["main", "kit::util"]);
    assert_eq!(modules_of(Some(&loaded)), ["main"]);
}
