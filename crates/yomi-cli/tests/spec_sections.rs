//! Checks the sections of the language spec against the compiler: every built-in method of the built-in types (the
//! table the compiler, completion and hover use) is written in its section of chapter 12 (chapter 11 for fibers and
//! channels, 6.6 for ranges), and the diagnostics table of each section agrees with the lists of chapter 13. Also checks
//! that every link of the whole spec leads to a file and a heading.

use std::path::Path;

/// The spec files that describe the methods of the type `ty`.
fn sections_of(ty: &str) -> &'static [&'static str] {
    match ty {
        "int" | "float" | "fixed" | "bool" => &["12-builtins/01-numbers.md"],
        "char" => &["12-builtins/02-char.md"],
        "str" => &["12-builtins/03-str.md"],
        "list" => &["12-builtins/04-list.md"],
        "map" => &["12-builtins/05-map.md"],
        "Option" | "Result" => &["12-builtins/06-option-result.md"],
        "Range" => &["06-expressions/06-ranges.md", "12-builtins/07-iter.md"],
        "Iter" => &["12-builtins/07-iter.md"],
        "Ordering" => &["12-builtins/09-traits.md"],
        "Fiber" => &["11-stops-fibers/04-fibers.md"],
        "Sender" | "Receiver" => &["11-stops-fibers/05-channels.md"],
        _ => panic!("no section for the type {ty}: add it to sections_of"),
    }
}

/// The words written inside code spans (`` `…` ``) of a Markdown text.
fn code_words(text: &str) -> std::collections::HashSet<String> {
    let mut words = std::collections::HashSet::new();
    for (i, span) in text.split('`').enumerate() {
        if i % 2 == 1 {
            for w in span.split(|c: char| !(c == '_' || c.is_alphanumeric())) {
                words.insert(w.to_string());
            }
        }
    }
    words
}

#[test]
fn every_builtin_method_is_written_in_the_spec() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("spec/language");
    let mut missing = Vec::new();
    for m in yomi_core::reference::builtin_methods() {
        // Hidden methods the compiler makes for itself
        if m.name.starts_with('$') {
            continue;
        }
        let files = sections_of(m.ty);
        let written = files.iter().any(|f| {
            let text = std::fs::read_to_string(root.join(f)).unwrap();
            code_words(&text).contains(m.name)
        });
        if !written {
            missing.push(format!("{}::{} ({})", m.ty, m.name, files.join(", ")));
        }
    }
    assert!(
        missing.is_empty(),
        "methods not written in the spec:\n{}",
        missing.join("\n")
    );
}

fn markdown_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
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

/// The code and the severity of a table row that starts with a code (`` | `name` | … ``), from the column `severity_at`.
fn code_row(line: &str, severity_at: usize) -> Option<(String, String)> {
    let cells: Vec<&str> = line
        .trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect();
    let first = cells.first()?;
    let start = first.find('`')? + 1;
    let len = first[start..].find('`')?;
    Some((
        first[start..start + len].to_string(),
        cells.get(severity_at)?.to_string(),
    ))
}

/// The code lists: chapter 13 of the language spec, and the code list of the script DSL.
fn is_code_list(root: &Path, f: &Path) -> bool {
    f.starts_with(root.join("language/13-diagnostics")) || f == root.join("dsl/script/05-codes.md")
}

#[test]
fn every_section_diagnostics_table_agrees_with_chapter_13() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("spec");
    let mut files = Vec::new();
    markdown_files(&root.join("language"), &mut files);
    markdown_files(&root.join("dsl/script"), &mut files);
    let mut listed = std::collections::HashMap::new();
    for f in files.iter().filter(|f| is_code_list(&root, f)) {
        for line in std::fs::read_to_string(f).unwrap().lines() {
            if line.starts_with("| `")
                && let Some((code, severity)) = code_row(line, 2)
            {
                listed.insert(code, severity);
            }
        }
    }
    let mut wrong = Vec::new();
    for f in files.iter().filter(|f| !is_code_list(&root, f)) {
        let text = std::fs::read_to_string(f).unwrap();
        let mut in_table = false;
        for line in text.lines() {
            if line.starts_with('#') {
                in_table = line == "### 診断";
                continue;
            }
            if !in_table || !line.starts_with("| [`") {
                continue;
            }
            let (code, severity) = code_row(line, 1).unwrap();
            match listed.get(&code) {
                Some(s) if *s == severity => {}
                Some(s) => wrong.push(format!("{}: {code} is {s} in the code list", f.display())),
                None => wrong.push(format!("{}: {code} is not in a code list", f.display())),
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The language spec describes only the core language: it does not mention or link to the script DSL (the script DSL
/// spec links to the core instead).
#[test]
fn language_spec_does_not_refer_to_the_script_dsl() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("spec/language");
    let mut files = Vec::new();
    markdown_files(&root, &mut files);
    let words = ["台本DSL", "dsl/", "引用行", "素の行", "安定 ID", "後述"];
    let mut found = Vec::new();
    for f in &files {
        for (i, line) in std::fs::read_to_string(f).unwrap().lines().enumerate() {
            for w in words.iter().filter(|w| line.contains(**w)) {
                found.push(format!("{}:{}: {w}", f.display(), i + 1));
            }
        }
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The text with its code blocks blanked, so that only real headings and links remain.
fn prose(text: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
        } else if !in_code {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// The anchors GitHub gives to the headings: lower case, punctuation removed, spaces to `-`, repeats numbered.
fn anchors(text: &str) -> std::collections::HashSet<String> {
    let mut seen = std::collections::HashMap::<String, usize>::new();
    let mut out = std::collections::HashSet::new();
    for line in prose(text).lines() {
        let title = line.trim_start_matches('#');
        if title.len() == line.len() || !title.starts_with(' ') {
            continue;
        }
        let mut plain = String::new();
        let mut rest = title.trim();
        // A link in a heading counts only by its label
        while let Some(at) = rest.find("](") {
            plain.push_str(&rest[..at]);
            rest = rest[at..].split_once(')').map_or("", |(_, after)| after);
        }
        plain.push_str(rest);
        let slug: String = plain
            .to_lowercase()
            .chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
            .map(|c| if c == ' ' { '-' } else { c })
            .collect();
        let count = seen.entry(slug.clone()).or_default();
        out.insert(if *count == 0 {
            slug
        } else {
            format!("{slug}-{count}")
        });
        *count += 1;
    }
    out
}

#[test]
fn every_link_of_the_spec_leads_to_a_file_and_a_heading() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("spec");
    let mut files = Vec::new();
    markdown_files(&root, &mut files);
    let mut headings = std::collections::HashMap::new();
    let mut broken = Vec::new();
    for f in &files {
        let text = prose(&std::fs::read_to_string(f).unwrap());
        for (i, line) in text.lines().enumerate() {
            // Outside the code spans: `fs[0](1)` is not a link
            let line: String = line.split('`').step_by(2).collect();
            for part in line.split("](").skip(1) {
                let target = part.split(')').next().unwrap();
                if target.starts_with("http") || target.contains(' ') {
                    continue;
                }
                let (path, anchor) = target.split_once('#').unwrap_or((target, ""));
                let to = if path.is_empty() {
                    f.clone()
                } else {
                    f.parent().unwrap().join(path)
                };
                let found = to.exists()
                    && (anchor.is_empty()
                        || headings
                            .entry(to.canonicalize().unwrap())
                            .or_insert_with(|| anchors(&std::fs::read_to_string(&to).unwrap()))
                            .contains(anchor));
                if !found {
                    broken.push(format!("{}:{}: {target}", f.display(), i + 1));
                }
            }
        }
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}
