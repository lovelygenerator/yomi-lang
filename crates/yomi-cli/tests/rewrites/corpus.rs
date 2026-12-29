//! The scripts the checks start from: every `.yomi` of the repository, every example of the spec and the guide, and the
//! scripts written as string literals in the Rust tests.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use yomi_core::Source;

/// One script, read alone as the module `main`.
#[derive(Clone)]
pub struct Sample {
    pub name: String,
    pub script: bool,
    pub text: String,
}

impl Sample {
    pub fn source(&self) -> Source<'_> {
        source(self.script, &self.text)
    }

    pub fn with(&self, text: String) -> Sample {
        Sample {
            text,
            ..self.clone()
        }
    }
}

pub fn source(script: bool, text: &str) -> Source<'_> {
    if script {
        Source::script("main", text)
    } else {
        Source::core("main", text)
    }
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        if p.is_dir() && !p.is_symlink() {
            if !["target", "node_modules", "dist"].contains(&&*name) && !name.starts_with('.') {
                files(&p, out);
            }
        } else if [".yomi", ".md", ".rs"].iter().any(|e| name.ends_with(e)) {
            out.push(p);
        }
    }
}

/// Whether the file is in the script DSL, from its name; `None` for the files that are not scripts (contracts, dialects,
/// migrations and frozen schemas).
fn is_script(name: &str) -> Option<bool> {
    let stem = name.strip_suffix(".yomi")?;
    match stem.split_once('.') {
        None => Some(false),
        Some((_, "script")) => Some(true),
        _ => None,
    }
}

/// The `yomi` code blocks of a Markdown text.
fn blocks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        match &mut current {
            Some(_) if line.trim_start().starts_with("```") => out.extend(current.take()),
            Some(code) => {
                code.push_str(line);
                code.push('\n');
            }
            None if line.trim() == "```yomi" => current = Some(String::new()),
            None => {}
        }
    }
    out
}

/// The string literals of a Rust source that hold a whole `label` or `fn`.
fn literals(rust: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = rust;
    while let Some(i) = rest.find('"') {
        let hashes = rest[..i].len() - rest[..i].trim_end_matches('#').len();
        let raw = rest[..i - hashes].ends_with('r');
        // `'"'` and `b'"'`
        let char_literal = rest[..i].ends_with('\'') && rest[i..].starts_with("\"'");
        rest = &rest[i + 1..];
        if char_literal {
            continue;
        }
        let text = if raw {
            let close = format!("\"{}", "#".repeat(hashes));
            let Some(end) = rest.find(&close) else { break };
            let text = rest[..end].to_string();
            rest = &rest[end + close.len()..];
            text
        } else {
            unescaped(&mut rest)
        };
        if text.contains("}\n") && ["label ", "fn "].iter().any(|w| text.contains(w)) {
            out.push(text);
        }
    }
    out
}

/// Reads an escaped string literal after its `"`, up to its end.
fn unescaped(rest: &mut &str) -> String {
    let mut out = String::new();
    let mut chars = rest.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('\n') => chars = chars.as_str().trim_start().chars(),
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    *rest = chars.as_str();
    out
}

/// Every script of the repository, each text once. Directories that are not there (in a published crate) are passed over.
pub fn all() -> Vec<Sample> {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = here.join("../..");
    let mut found = Vec::new();
    for dir in ["crates", "examples", "games", "libs", "playground", "guide"] {
        files(&root.join(dir), &mut found);
    }
    if !root.join("crates").is_dir() {
        files(here, &mut found);
    }
    let mut out = Vec::new();
    for path in found {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let shown = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .display()
            .to_string();
        if name.ends_with(".md") {
            let script = shown.contains("dsl/script");
            for (i, text) in blocks(&text).into_iter().enumerate() {
                out.push(Sample {
                    name: format!("{shown}#{i}"),
                    script,
                    text,
                });
            }
        } else if name.ends_with(".rs") {
            for (i, text) in literals(&text).into_iter().enumerate() {
                out.push(Sample {
                    name: format!("{shown}#{i}"),
                    script: false,
                    text,
                });
            }
        } else if let Some(script) = is_script(&name) {
            out.push(Sample {
                name: shown,
                script,
                text,
            });
        }
    }
    let mut seen = HashSet::new();
    out.retain(|s| seen.insert((s.script, s.text.clone())));
    out
}
