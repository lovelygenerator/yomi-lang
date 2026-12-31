//! Checks the code in the guide (`guide/*.md` and the English translation `guide/en/*.md`) so that it cannot drift from the implementation.
//!
//! - A `yomi` block is a complete core language file, and a `yomi script` block a complete script file
//!   (`main.script.yomi`); `yomi check` accepts it without warnings.
//! - A `rust` block is a verbatim excerpt of a host example (`crates/yomi-std/examples/approval.rs`,
//!   `crates/yomi-runs/examples/approval_runs.rs`, or
//!   `crates/yomi-bevy/examples/bouncing.rs` for the sketch chapter, `crates/yomi-store/examples/shop.rs` for the store
//!   chapter, or `crates/yomi-std/examples/cancel_fiber.rs` for the deadlock chapter, or
//!   `examples/embedded/src/main.rs` for the microcontroller chapter); indentation and blank lines at the ends are ignored.
//! - A link to another chapter (relative to the chapter's directory) points at a file that exists.
//! - Every `yomi-… = "…"` dependency written in the guide, the repository's README and the crates' READMEs names the
//!   version of that crate (see [`documented_dependency_versions_match_the_workspace`]).
//!
//! If `guide/` is missing (such as when only the package is extracted), it finishes without checking anything.

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The chapters of the guide and of its English translation (`guide/en/`): (name relative to `guide/`, text).
fn chapters() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for sub in ["", "en/"] {
        let Ok(dir) = std::fs::read_dir(root().join("guide").join(sub)) else {
            continue;
        };
        out.extend(
            dir.map(|e| e.unwrap().path())
                .filter(|p| p.extension().is_some_and(|x| x == "md"))
                .map(|p| {
                    let name = p.file_name().unwrap().to_string_lossy();
                    (format!("{sub}{name}"), std::fs::read_to_string(&p).unwrap())
                }),
        );
    }
    out.sort();
    out
}

/// The fenced blocks of a chapter: (language, body).
fn blocks(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut open: Option<(String, Vec<&str>)> = None;
    for line in text.lines() {
        match (&mut open, line.strip_prefix("```")) {
            (None, Some(lang)) => open = Some((lang.trim().to_string(), Vec::new())),
            (Some(_), Some("")) => {
                let (lang, body) = open.take().unwrap();
                out.push((lang, body.join("\n")));
            }
            (Some((_, body)), _) => body.push(line),
            _ => {}
        }
    }
    assert!(open.is_none(), "a code block is not closed");
    out
}

fn normalized(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text.lines().map(|l| l.trim().to_string()).collect();
    while lines.first().is_some_and(String::is_empty) {
        lines.remove(0);
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

/// The one-page chapters are short enough to give whole to an AI, formatted, and run to the end; the example of the
/// playground is the same script.
#[test]
fn the_one_page_script_is_short_formatted_and_runs() {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in chapters() {
        if !name.ends_with("00-one-page.md") {
            continue;
        }
        assert!(text.len() <= 4096, "{name}: {} bytes", text.len());
        let [(_, script)] = &blocks(&text)[..] else {
            panic!("{name}: one block");
        };
        let script = format!("{script}\n");
        let file = dir.path().join("main.yomi");
        std::fs::write(&file, &script).unwrap();
        for args in [
            &["fmt", "--check"][..],
            &["test"],
            &["run", "--auto", "--seed", "1"],
        ] {
            let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
                .args(args)
                .arg(&file)
                .env("YOMI_CLI_LANG", "en")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            use std::io::Write;
            // The answers: buy, and the defaults of the inputs
            let _ = child.stdin.take().unwrap().write_all(b"1\n\n\ny\n");
            let out = child.wait_with_output().unwrap();
            assert!(
                out.status.success(),
                "{name} {args:?}: {}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
        }
        let example = root().join("playground/src/examples/one_page.yomi");
        if !name.starts_with("en/")
            && let Ok(example) = std::fs::read_to_string(example)
        {
            assert!(example == script, "{name} と playground の例が違う");
        }
    }
}

#[test]
fn yomi_blocks_pass_check() {
    let dir = tempfile::tempdir().unwrap();
    for (c, (name, text)) in chapters().into_iter().enumerate() {
        for (i, (lang, body)) in blocks(&text).iter().enumerate() {
            let file_name = match lang.as_str() {
                "yomi" => "main.yomi",
                "yomi script" => "main.script.yomi",
                _ => continue,
            };
            // One directory per block, with the entry file named `main` (its `start` label is the start label)
            let sub = dir.path().join(format!("ch{c}b{i}"));
            std::fs::create_dir(&sub).unwrap();
            let file = sub.join(file_name);
            std::fs::write(&file, body).unwrap();
            let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
                .args(["check", file.to_str().unwrap()])
                .env("YOMI_CLI_LANG", "en")
                .output()
                .unwrap();
            assert!(
                out.status.success() && out.stderr.is_empty(),
                "{name}: block {} does not pass `yomi check` cleanly:\n{}",
                i + 1,
                String::from_utf8_lossy(&out.stderr)
            );
        }
    }
}

#[test]
fn rust_blocks_are_excerpts_of_the_host_example() {
    let chapters = chapters();
    if chapters.is_empty() {
        return;
    }
    let sources: Vec<Vec<String>> = [
        "crates/yomi-std/examples/approval.rs",
        "crates/yomi-runs/examples/approval_runs.rs",
        "crates/yomi-bevy/examples/bouncing.rs",
        "crates/yomi-store/examples/shop.rs",
        "crates/yomi-std/examples/cancel_fiber.rs",
        "examples/embedded/src/main.rs",
    ]
    .iter()
    .map(|p| normalized(&std::fs::read_to_string(root().join(p)).unwrap()))
    .collect();
    for (name, text) in chapters {
        for (i, (lang, body)) in blocks(&text).iter().enumerate() {
            if lang != "rust" {
                continue;
            }
            let want = normalized(body);
            assert!(!want.is_empty(), "{name}: block {} is empty", i + 1);
            assert!(
                sources
                    .iter()
                    .any(|s| s.windows(want.len()).any(|w| w == want.as_slice())),
                "{name}: rust block {} is not an excerpt of a host example:\n{body}",
                i + 1
            );
        }
    }
}

#[test]
fn links_between_chapters_exist() {
    for (name, text) in chapters() {
        for part in text.split("](").skip(1) {
            let target = part.split(')').next().unwrap();
            if target.starts_with("http") || target.starts_with('#') {
                continue;
            }
            let file = target.split('#').next().unwrap();
            let base = root().join("guide").join(&name);
            assert!(
                base.parent().unwrap().join(file).exists(),
                "{name}: link target {target} does not exist"
            );
        }
    }
}

/// The version a document should give for the workspace's crates: `major.minor` of a release, or the whole version
/// of a pre-release (`1.0.0-rc.1`), which a requirement such as `"1.0"` would not select.
fn requirement_for(version: &str) -> String {
    if version.contains('-') {
        return version.to_string();
    }
    let mut parts = version.split('.');
    format!("{}.{}", parts.next().unwrap(), parts.next().unwrap())
}

/// `major.minor.patch` and whether it is a release, for ordering requirements (`"0.5"` is `0.5.0`).
fn version_key(v: &str) -> (u64, u64, u64, bool) {
    let (core, pre) = v.split_once('-').map_or((v, None), |(c, p)| (c, Some(p)));
    let mut n = core.split('.').map(|x| x.parse::<u64>().unwrap_or(0));
    (
        n.next().unwrap_or(0),
        n.next().unwrap_or(0),
        n.next().unwrap_or(0),
        pre.is_none(),
    )
}

/// The documents that tell users which version to depend on: the guide, the README shown on the repository's front
/// page (`tools/public/` where it is kept before it is copied there) and the crates' READMEs.
fn version_documents() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = chapters()
        .into_iter()
        .map(|(name, _)| root().join("guide").join(name))
        .collect();
    let public = root().join("tools/public");
    let readme_dir = if public.is_dir() { public } else { root() };
    let crates = std::fs::read_dir(root().join("crates"))
        .unwrap()
        .map(|e| e.unwrap().path());
    for dir in std::iter::once(readme_dir).chain(crates) {
        for e in std::fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if name.starts_with("README") && name.ends_with(".md") {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// The `yomi-…` dependencies of a document: (line number, crate, version requirement).
fn yomi_dependencies(text: &str) -> Vec<(usize, String, String)> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let Some((name, rest)) = line.trim().split_once('=') else {
            continue;
        };
        let name = name.trim();
        if !name.starts_with("yomi-") || name.contains(char::is_whitespace) {
            continue;
        }
        let rest = rest.trim();
        let quoted = if rest.starts_with('{') {
            rest.split_once("version")
                .and_then(|(_, v)| v.trim_start().strip_prefix('='))
                .map(str::trim_start)
        } else {
            Some(rest)
        };
        let Some(req) = quoted
            .and_then(|q| q.strip_prefix('"'))
            .and_then(|q| q.split('"').next())
        else {
            continue;
        };
        out.push((i + 1, name.to_string(), req.to_string()));
    }
    out
}

/// The crates released together with one version (the root `Cargo.toml`'s `[workspace.package] version`), whose changes
/// are listed in the root `CHANGELOG.md`. Every other crate has its own version and its own `CHANGELOG.md`.
const CORE_GROUP: [&str; 3] = ["yomi-core", "yomi-derive", "yomi-std"];

/// The first `version = "…"` line of a manifest, after the line `section` when given.
fn manifest_version(path: &Path, section: Option<&str>) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    if let Some(section) = section {
        lines.by_ref().find(|l| l.trim() == section)?;
    }
    lines
        .take_while(|l| section.is_none() || !l.starts_with('['))
        .find_map(|l| l.trim().strip_prefix("version = \""))
        .and_then(|v| v.split('"').next())
        .map(str::to_string)
}

/// A crate's version and its changelog.
fn crate_release(name: &str) -> Option<(String, PathBuf)> {
    if CORE_GROUP.contains(&name) {
        let version = manifest_version(&root().join("Cargo.toml"), Some("[workspace.package]"))?;
        return Some((version, root().join("CHANGELOG.md")));
    }
    let dir = root().join("crates").join(name);
    let version = manifest_version(&dir.join("Cargo.toml"), None)?;
    Some((version, dir.join("CHANGELOG.md")))
}

/// The documented dependency versions agree with each other and with each crate's version (the core group's version
/// for `yomi-core`, `yomi-derive` and `yomi-std`). While the crate's changelog has `## Unreleased` as its newest
/// section, they may name a later version instead: the one being prepared, which the documents are written for before
/// the release. Once the version is raised and the section is named after it, they have to be that version.
#[test]
fn documented_dependency_versions_match_the_workspace() {
    if !root().join("guide").is_dir() || !root().join("CHANGELOG.md").is_file() {
        return;
    }
    let mut found: Vec<(String, usize, String, String)> = Vec::new();
    for path in version_documents() {
        let text = std::fs::read_to_string(&path).unwrap();
        let shown = path
            .strip_prefix(root())
            .unwrap_or(&path)
            .display()
            .to_string();
        for (line, name, req) in yomi_dependencies(&text) {
            found.push((shown.clone(), line, name, req));
        }
    }
    assert!(!found.is_empty(), "no documented yomi dependencies found");
    for (file, line, name, req) in &found {
        let first = found.iter().find(|f| &f.2 == name).unwrap();
        assert_eq!(
            req, &first.3,
            "{file}:{line}: {name} = \"{req}\" differs from {}:{} (\"{}\")",
            first.0, first.1, first.3
        );
        let (version, changelog) = crate_release(name)
            .unwrap_or_else(|| panic!("{file}:{line}: no version found for {name}"));
        let current = requirement_for(&version);
        let unreleased = std::fs::read_to_string(&changelog)
            .unwrap_or_default()
            .lines()
            .find(|l| l.starts_with("## "))
            .is_some_and(|l| l.trim() == "## Unreleased");
        if unreleased {
            assert!(
                version_key(req) >= version_key(&current),
                "{file}:{line}: {name} = \"{req}\" is older than its version {version}"
            );
        } else {
            assert_eq!(
                req, &current,
                "{file}:{line}: {name} = \"{req}\", but its version is {version}"
            );
        }
    }
}
