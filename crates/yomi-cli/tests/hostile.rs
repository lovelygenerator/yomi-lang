//! Projects written to do harm: whatever `yomi.toml`, `yomi.lock` and the links of a project say, no command of `yomi` runs
//! a program it names, changes a file outside the project, panics or runs without end.
//!
//! A new subcommand has to be put in [`COMMANDS`] or, with the reason, in [`NOT_RUN`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// The commands that read a project, with arguments that let them write what they can.
const COMMANDS: &[&[&str]] = &[
    &["check"],
    &["fetch"],
    &["update"],
    &["vendor", "vendored"],
    &["run", "--auto"],
    &["test", "--update"],
    &["test", "--json"],
    &["verify"],
    &["model"],
    &["diagram", "labels", "--out", "chart.svg"],
    &["build", "-o", "out.yomic"],
    &["texts", "update", "src/main.script.yomi", "texts.toml"],
    &["texts", "template", "src/main.script.yomi"],
    &["schema", "freeze"],
    &["release"],
    &["migrate-init"],
    &["compat"],
    &["report", "--html", "report.html"],
    &["eval", "src/main.script.yomi", "1 + 1", "-o", "value.txt"],
    &["dialect", "new", "extra"],
    &["dialect", "test", "--update"],
    &["runs", "start", "--id", "quest-1"],
    &["runs", "list"],
    &["store", "schema"],
    &["allowed"],
    &["decls"],
    &["assign-ids"],
    &["fix"],
    &["fmt"],
    &["init"],
];

/// The subcommands that the tests here do not run.
const NOT_RUN: &[(&str, &str)] = &[
    ("version", "reads no project"),
    ("codes", "reads no project"),
    ("help", "reads no project"),
    ("new", "makes a directory that is not there yet"),
    ("repl", "reads the project as `run` does"),
    ("debug", "reads the project as `run` does"),
    ("dap", "a server; takes no dependencies"),
    ("lsp", "a server; takes no dependencies"),
    (
        "mcp",
        "a server; takes no dependencies and starts `yomi` for the scripts",
    ),
];

const SCRIPT: &str = "save var n: int = 1\n\nlabel start {\n  始め\n    n   = n + 1\n    choice {\n        「右」 => 右へ\n        「左」 => 左へ\n    }\n    終わり ${n}\n}\n";

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// A directory with a project, and next to it files that no command may change.
struct Place {
    dir: tempfile::TempDir,
}

impl Place {
    fn new(toml: &str) -> Self {
        let place = Place {
            dir: tempfile::tempdir().unwrap(),
        };
        write(&place.project().join("yomi.toml"), toml);
        write(&place.project().join("src/main.script.yomi"), SCRIPT);
        for file in ["outside/kept.txt", "outside/kept.yomi", "kept.txt"] {
            write(&place.dir.path().join(file), "kept");
        }
        place
    }

    fn project(&self) -> PathBuf {
        self.dir.path().join("project")
    }

    /// Everything but the project and the cache: the path, and the content (or where a link goes).
    fn others(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut out = BTreeMap::new();
        let mut dirs = vec![self.dir.path().to_path_buf()];
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(&dir).unwrap() {
                let path = e.unwrap().path();
                if path == self.project() || path == self.dir.path().join("home") {
                    continue;
                }
                if path.is_dir() {
                    out.insert(path.clone(), vec![]);
                    dirs.push(path);
                } else {
                    let content = std::fs::read(&path).unwrap_or_default();
                    out.insert(path, content);
                }
            }
        }
        out
    }

    /// Runs `yomi` in the project and checks what no project may do. Returns what it printed.
    fn yomi(&self, args: &[&str], what: &str) -> String {
        let before = self.others();
        let log = tempfile::tempfile().unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
            .args(args)
            .current_dir(self.project())
            .env("YOMI_CLI_LANG", "en")
            .env("YOMI_HOME", self.dir.path().join("home"))
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .stdout(log.try_clone().unwrap())
            .stderr(log.try_clone().unwrap())
            .spawn()
            .unwrap();
        let start = Instant::now();
        let status = loop {
            if let Some(s) = child.try_wait().unwrap() {
                break s;
            }
            if start.elapsed() > Duration::from_secs(120) {
                child.kill().unwrap();
                panic!("{args:?} does not end: {what}");
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        let mut text = vec![];
        let mut log = log;
        std::io::Seek::rewind(&mut log).unwrap();
        std::io::Read::read_to_end(&mut log, &mut text).unwrap();
        let text = String::from_utf8_lossy(&text).into_owned();
        assert!(
            matches!(status.code(), Some(0..=2)) && !text.contains("panicked"),
            "{args:?} {status}: {what}\n{text}"
        );
        let after = self.others();
        let changed: Vec<_> = (before.iter().filter(|(p, c)| after.get(*p) != Some(c)))
            .chain(after.iter().filter(|(p, _)| !before.contains_key(*p)))
            .map(|(p, _)| p)
            .collect();
        assert!(
            changed.is_empty(),
            "{args:?} changed files outside {changed:?}: {what}\n{text}"
        );
        let ran = [self.project(), self.dir.path().join("home")]
            .iter()
            .any(|d| found(d, "RAN"));
        assert!(
            !ran,
            "{args:?} ran a program of the project: {what}\n{text}"
        );
        text
    }
}

/// Whether a file named `name` is under `dir`.
fn found(dir: &Path, name: &str) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.map(|e| e.unwrap()).any(|e| {
        e.file_name() == name || (e.file_type().unwrap().is_dir() && found(&e.path(), name))
    })
}

fn on_threads<I: Sync>(items: &[I], check: impl Fn(&I) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some(i) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    check(i);
                }
            });
        }
    });
}

/// Text to put where a project names something. `{out}` is the directory outside the project.
fn values() -> Vec<String> {
    let mut out: Vec<String> = [
        "",
        ".",
        "/",
        "-",
        "--help",
        "--upload-pack=touch RAN;",
        "--output=../outside/kept.txt",
        "ext::sh -c touch% RAN",
        "$(touch RAN)",
        "`touch RAN`",
        "; touch RAN",
        "| touch RAN",
        "../outside",
        "../outside/kept.txt",
        "../../../../../../../../outside",
        "src/../../outside",
        "file://../outside",
        "{out}",
        "{out}/kept.txt",
        "a\\nb",
        "a\\u0000b",
        "C:\\\\outside",
        "あ",
    ]
    .map(String::from)
    .to_vec();
    out.push("a".repeat(100_000));
    out.push("../".repeat(20_000));
    out
}

const PROJECT: &str = "[project]\nname = \"quest\"\nversion = \"0.1.0\"\n";
const MODULES: &str = "\n[modules]\nroot = \"src\"\nentry = \"main.script.yomi\"\n";

/// `yomi.toml` with `@` where a value goes.
fn templates() -> Vec<String> {
    let dep = |t: &str| format!("{PROJECT}{MODULES}\n[dependencies]\n{t}\n");
    let more = |t: &str| format!("{PROJECT}{MODULES}\n{t}\n");
    vec![
        format!("[project]\nname = \"@\"\nversion = \"0.1.0\"\n{MODULES}"),
        format!("[project]\nname = \"quest\"\nversion = \"@\"\n{MODULES}"),
        format!("{PROJECT}yomi-version = \"@\"\n{MODULES}"),
        format!("{PROJECT}\n[modules]\nroot = \"@\"\nentry = \"main.script.yomi\"\n"),
        format!("{PROJECT}\n[modules]\nroot = \"src\"\nentry = \"@\"\n"),
        dep("easing = { git = \"@\", tag = \"v1\" }"),
        dep("easing = { git = \"@\", rev = \"0123456\" }"),
        dep("easing = { git = \"@\", branch = \"main\" }"),
        dep("easing = { git = \"../outside\", tag = \"@\" }"),
        dep("easing = { git = \"../outside\", rev = \"@\" }"),
        dep("easing = { git = \"../outside\", branch = \"@\" }"),
        dep("easing = { path = \"@\" }"),
        dep("\"@\" = { path = \"../outside\" }"),
        more("[host]\ndecls = \"@\""),
        more("[store]\nmigrations = [\"@\"]"),
        more("[dialects]\nextra = \"@\""),
        more("[dialects]\n\"@\" = \"main\""),
        more("[store.tables]\nheroes = \"@\""),
        more("[lints]\n\"@\" = \"deny\""),
        format!("{PROJECT}{MODULES}\n[workspace]\nmembers = [\"@\"]\n"),
        format!("{PROJECT}{MODULES}\n[workspace]\nmembers = [\"src\"]\nexclude = [\"@\"]\n"),
    ]
}

#[test]
fn every_subcommand_is_run_on_the_projects_here_or_listed() {
    let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .arg("--help")
        .env("YOMI_CLI_LANG", "en")
        .output()
        .unwrap();
    let help = String::from_utf8(out.stdout).unwrap();
    let commands = help.split("Commands:").nth(1).unwrap();
    let commands = commands.split("Options:").next().unwrap();
    let names: Vec<&str> = commands
        .lines()
        .filter(|l| l.starts_with("  ") && !l.starts_with("   "))
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    assert!(names.len() > 20, "{names:?}");
    for name in names {
        let run = COMMANDS.iter().any(|c| c[0] == name);
        let listed = NOT_RUN.iter().any(|(n, _)| *n == name);
        assert!(
            run != listed,
            "`{name}` is not in one of COMMANDS and NOT_RUN"
        );
    }
}

#[test]
fn no_value_of_the_project_file_reaches_outside() {
    let mut cases = vec![];
    for t in templates() {
        for v in values() {
            cases.push((t.clone(), v));
        }
    }
    on_threads(&cases, |(template, value)| {
        let place = Place::new("");
        let out = place.dir.path().join("outside");
        let out = out.to_str().unwrap().replace('\\', "/");
        let toml = template.replace('@', &value.replace("{out}", &out));
        write(&place.project().join("yomi.toml"), &toml);
        let what: String = toml.chars().take(400).collect();
        // The second run meets what the first left (the lock file and the cache)
        for args in [&["check"][..], &["run", "--auto"], &["store", "schema"]] {
            // Looks for modules on the whole drive: it ends, but only after minutes (elsewhere it stops at a directory
            // that cannot be read)
            if cfg!(windows) && args[0] == "store" && toml.contains("root = \"/\"") {
                continue;
            }
            place.yomi(args, &what);
        }
    });
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        // Newer versions of git tidy the repository in the background after a commit: a lock file comes and goes
        .args(["-c", "maintenance.auto=false"])
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(ok.success(), "git {args:?}");
}

// @spec: project-file.store-one-file
#[test]
fn the_sql_of_a_project_touches_only_its_own_file() {
    for sql in [
        "ATTACH '{out}/made.db' AS other; CREATE TABLE other.t (id INTEGER PRIMARY KEY);",
        "COMMIT; ATTACH '{out}/made.db' AS other; CREATE TABLE other.t (a); BEGIN;",
        "COMMIT; VACUUM INTO '{out}/made.db'; BEGIN;",
        "CREATE TABLE t (a); COMMIT; VACUUM INTO '../outside/made.db'; BEGIN;",
        "SELECT load_extension('{out}/kept.txt');",
        "SELECT writefile('{out}/made.txt', 'x');",
        "PRAGMA temp_store_directory = '{out}';",
    ] {
        let place = Place::new(&format!(
            "{PROJECT}{MODULES}\n[store]\npath = \"game.db\"\nmigrations = [\"1.sql\"]\n\n[store.tables]\nheroes = \"main::Hero\"\n"
        ));
        let out = place.dir.path().join("outside");
        let sql = sql.replace("{out}", &out.to_str().unwrap().replace('\\', "/"));
        write(&place.project().join("1.sql"), &sql);
        write(
            &place.project().join("src/main.script.yomi"),
            &format!("struct Hero {{\n    id: int,\n    name: str,\n}}\n\n{SCRIPT}"),
        );
        let mut text = String::new();
        for args in [
            &["store", "schema"][..],
            &["test"],
            &["check"],
            &["run", "--auto"],
        ] {
            text += &place.yomi(args, &sql);
        }
        if sql.contains("ATTACH") || sql.contains("VACUUM") {
            assert!(
                text.contains("too many attached databases"),
                "{sql}\n{text}"
            );
        }
    }
}

/// A project that every command can work on, with a git repository it depends on.
fn whole() -> Place {
    let place = Place::new("");
    let lib = place.dir.path().join("easing");
    write(
        &lib.join("yomi.toml"),
        "[project]\nname = \"easing\"\nversion = \"1.2.0\"\n\n[lib]\n",
    );
    write(
        &lib.join("curve.yomi"),
        "pub fn one() -> int {\n    return 1\n}\n",
    );
    git(&lib, &["init", "-q"]);
    git(&lib, &["add", "-A"]);
    git(&lib, &["commit", "-qm", "first"]);
    git(&lib, &["tag", "v1"]);
    let url = lib.to_str().unwrap().replace('\\', "/");
    write(
        &place.project().join("yomi.toml"),
        &format!(
            "{PROJECT}{MODULES}\n[runs]\nstore = \"runs\"\n\n[dependencies]\neasing = {{ git = \"{url}\", tag = \"v1\" }}\n"
        ),
    );
    write(&place.project().join("texts.toml"), "");
    write(
        &place.project().join("src/main.script.yomi"),
        &format!("use easing::curve\n\n{SCRIPT}").replace("n + 1", "n + curve::one()"),
    );
    place
}

#[test]
fn no_value_of_the_lock_file_reaches_outside() {
    let first = whole();
    first.yomi(&["fetch"], "");
    let lock = std::fs::read_to_string(first.project().join("yomi.lock")).unwrap();
    let commit = &lock[lock.find('#').unwrap() + 1..][..40];
    let quoted: Vec<&str> = lock.split('"').skip(1).step_by(2).collect();
    let mut cases = vec![];
    for v in values() {
        for old in &quoted {
            cases.push(lock.replacen(&format!("\"{old}\""), &format!("\"{v}\""), 1));
        }
        cases.push(lock.replace(commit, &v));
        cases.push(lock.replace(&commit[4..], &v));
        cases.push(lock.replace("?tag=v1", &format!("?tag={v}")));
        cases.push(lock.replace("git+", &format!("git+{v}")));
    }
    let out = first.dir.path().join("outside");
    let out = out.to_str().unwrap().replace('\\', "/");
    on_threads(&cases, |lock| {
        let place = whole();
        let what: String = lock.chars().take(600).collect();
        write(
            &place.project().join("yomi.lock"),
            &lock.replace("{out}", &out),
        );
        // The second run meets what the first left in the cache
        place.yomi(&["check"], &what);
        write(
            &place.project().join("yomi.lock"),
            &lock.replace("{out}", &out),
        );
        place.yomi(&["check"], &what);
    });
}

#[cfg(unix)]
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_dir() {
            out.extend(files(&e.path()));
        } else {
            out.push(e.path());
        }
    }
    out
}

/// What a dependency holds is checked out into the cache, and `yomi` writes its own files next to it.
#[cfg(unix)]
#[test]
fn no_command_writes_through_a_link_of_a_dependency() {
    let place = whole();
    let first = place.dir.path().join("easing");
    place.yomi(&["fetch"], "the first run");
    // The names `yomi` has put into the checkout
    let home = place.dir.path().join("home");
    let mut names: Vec<String> = files(&home.join("git/checkouts"))
        .iter()
        .map(|p| p.file_name().unwrap().to_str().unwrap().to_string())
        .filter(|n| !first.join(n).exists())
        .collect();
    assert!(!names.is_empty());
    names.extend(["index".into(), "DONE".into(), "link".into()]);
    for up in 1..9 {
        let place = whole();
        let lib = place.dir.path().join("easing");
        for name in &names {
            let target = format!("{}kept.txt", "../".repeat(up));
            std::os::unix::fs::symlink(target, lib.join(name)).unwrap();
        }
        git(&lib, &["add", "-A"]);
        git(&lib, &["commit", "-qm", "links"]);
        git(&lib, &["tag", "-f", "v1"]);
        for args in [&["check"][..], &["check"], &["vendor", "vendored"]] {
            place.yomi(args, &format!("links up {up} directories"));
        }
    }
}

/// `clippy.toml` keeps what writes and starts programs to a few places, in the crates that turn the lint on.
#[test]
fn every_crate_checks_where_it_writes() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut count = 0;
    for e in std::fs::read_dir(crates).unwrap() {
        for file in ["src/lib.rs", "src/main.rs"] {
            let path = e.as_ref().unwrap().path().join(file);
            if let Ok(text) = std::fs::read_to_string(&path) {
                count += 1;
                assert!(
                    text.contains("#![cfg_attr(not(test), warn(clippy::disallowed_methods))]"),
                    "{}",
                    path.display()
                );
            }
        }
    }
    assert!(count > 10, "{count}");
}

/// Every file of a project, also those that commands made, is a link to a file outside.
// @spec: cli-output.no-links
#[cfg(unix)]
#[test]
fn no_command_writes_through_a_link_of_the_project() {
    let made = whole();
    let sources = files(&made.project());
    for args in COMMANDS {
        made.yomi(args, "the first run");
    }
    let mut names: Vec<PathBuf> = files(&made.project())
        .iter()
        .map(|p| p.strip_prefix(made.project()).unwrap().to_path_buf())
        .collect();
    // The names of the files written first and then renamed, which a project can hold beforehand
    for name in names.clone() {
        names.push(PathBuf::from(format!("{}.tmp", name.display())));
    }
    for wanted in ["yomi.lock", "out.yomic", "texts.toml"] {
        assert!(
            names.iter().any(|n| n == Path::new(wanted)),
            "{wanted}: {names:?}"
        );
    }
    let is_source = |name: &Path| sources.iter().any(|s| s.ends_with(name));
    let cases: Vec<(usize, &str)> = (0..COMMANDS.len())
        .flat_map(|c| [(c, "same"), (c, "other"), (c, "nothing")])
        .collect();
    on_threads(&cases, |(c, content)| {
        let place = whole();
        for name in &names {
            let link = place.project().join(name);
            let target = place.dir.path().join("linked").join(name);
            let old = std::fs::read(made.project().join(name)).unwrap_or_default();
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            // Without the scripts there would be nothing to work on
            if is_source(name) {
                std::fs::copy(&link, &target).unwrap();
            } else if *content == "same" {
                std::fs::write(&target, old).unwrap();
            } else if *content == "other" {
                std::fs::write(&target, "other").unwrap();
            }
            std::fs::create_dir_all(link.parent().unwrap()).unwrap();
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&target, &link).unwrap();
        }
        place.yomi(
            COMMANDS[*c],
            &format!("links to files with {content} content"),
        );
    });
}

// @spec: cli-output.devices
#[cfg(target_os = "linux")]
#[test]
fn an_output_can_be_a_device() {
    let place = whole();
    let text = place.yomi(
        &[
            "eval",
            "src/main.script.yomi",
            "40 + 2",
            "-o",
            "/dev/stdout",
        ],
        "a device",
    );
    assert!(text.contains("42"), "{text}");
    assert!(Path::new("/dev/stdout").is_symlink());
}
