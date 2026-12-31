//! Checks that every example written in a `yomi` code block of the spec passes `yomi check` without errors. The
//! examples of the language and of the packages are checked as core language files (neither uses the script DSL), and
//! those of the script DSL as script DSL files.

use std::path::{Path, PathBuf};
use std::process::Command;

fn markdown_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            markdown_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "md") {
            out.push(p);
        }
    }
}

/// The `yomi` code blocks of a Markdown text, with the line each starts on.
fn yomi_blocks(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut current: Option<(usize, String)> = None;
    for (no, line) in text.lines().enumerate() {
        let t = line.trim_start();
        match &mut current {
            Some(_) if t.starts_with("```") => out.extend(current.take()),
            Some((_, code)) => {
                code.push_str(line);
                code.push('\n');
            }
            None if t == "```yomi" => current = Some((no + 1, String::new())),
            None => {}
        }
    }
    out
}

#[test]
fn spec_examples_pass_check() {
    let spec = Path::new(env!("CARGO_MANIFEST_DIR")).join("spec");
    if !spec.is_dir() {
        return;
    }
    let mut checked = 0;
    let mut failures = Vec::new();
    for (part, name) in [
        ("language", "example.yomi"),
        ("dsl/script", "example.script.yomi"),
        ("packages", "example.yomi"),
    ] {
        let root = spec.join(part);
        let mut files = Vec::new();
        markdown_files(&root, &mut files);
        checked += check_files(&root, &files, name, &mut failures);
    }
    assert!(checked > 0, "no examples found under {}", spec.display());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Checks the examples of `files` as files named `name`; returns how many were checked.
fn check_files(
    root: &Path,
    files: &[std::path::PathBuf],
    name: &str,
    failures: &mut Vec<String>,
) -> usize {
    let mut checked = 0;
    for file in files {
        let text = std::fs::read_to_string(file).unwrap();
        for (line, code) in yomi_blocks(&text) {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(name);
            std::fs::write(&path, &code).unwrap();
            let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
                .arg("check")
                .arg(&path)
                .output()
                .unwrap();
            checked += 1;
            if !out.status.success() {
                failures.push(format!(
                    "{}:{line}\n{}{}",
                    file.strip_prefix(root).unwrap().display(),
                    String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
        }
    }
    checked
}
