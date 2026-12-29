//! Checks the rules of the spec against the tests: a rule carries a name (`<!-- rule: let.infer.first-use -->` at the
//! end of its bullet), and the tests that check it carry the same name (`// @spec: let.infer.first-use`).
//!
//! - The names are well formed and no two rules share one.
//! - Every name a test carries is a rule of the spec.
//! - Every rule has a test, except those listed in `tests/spec_rules/untested.txt`; a listed rule that has a test must
//!   leave the list, so the list only shrinks.
//! - In the files listed in `tests/spec_rules/complete.txt`, every bullet of the rules has a name.
//!
//! The spec is the copy in this crate. The tests are those of the workspace (`../*/tests`, `../*/src`); without the
//! workspace (a crate taken from crates.io), the tests are not there and nothing is checked.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const MARK: &str = "<!-- rule: ";

fn files(dir: &Path, extensions: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.map(|e| e.unwrap().path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            files(&p, extensions, out);
        } else if p
            .extension()
            .is_some_and(|e| extensions.iter().any(|x| e == *x))
        {
            out.push(p);
        }
    }
}

/// Whether `name` is words of lower-case letters, digits and `-`, joined by `.` (two words or more).
fn well_formed(name: &str) -> bool {
    let words: Vec<&str> = name.split('.').collect();
    words.len() >= 2
        && words.iter().all(|w| {
            !w.is_empty()
                && !w.starts_with('-')
                && !w.ends_with('-')
                && w.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

/// The name at the end of a line of the spec, if the line carries one.
fn rule_name(line: &str) -> Option<&str> {
    let rest = &line[line.rfind(MARK)? + MARK.len()..];
    rest.trim_end().strip_suffix("-->").map(str::trim)
}

/// The indentation of a bullet line (`- …`), or `None` for other lines.
fn bullet_indent(line: &str) -> Option<usize> {
    let trimmed = line.trim_start();
    trimmed
        .starts_with("- ")
        .then(|| line.len() - trimmed.len())
}

/// Whether a bullet gives a reason, a way around, a comparison, examples, a duty of the host, something left out on
/// purpose or a note, not a rule (the bullets under it are not rules either).
fn is_note(line: &str) -> bool {
    let text = line.trim_start().trim_start_matches("- ");
    let title = text
        .strip_prefix("**")
        .and_then(|t| t.split_once("**"))
        .map_or("", |(title, _)| title);
    title == "理由"
        || title == "回避方法"
        || title == "ホストの責務"
        || title == "持たないもの"
        || title == "補足"
        || title.ends_with("との違い")
        || text.trim_end().ends_with("の例：")
}

/// The sections that hold no rules: the diagnostics, the differences from Rust and the related sections.
fn is_outside_rules(heading: &str) -> bool {
    let title = heading.trim_start_matches('#').trim();
    title == "診断" || title == "Rust との違い" || title == "関連"
}

struct Spec {
    /// Rule names with where they are written (`file:line`).
    rules: BTreeMap<String, String>,
    problems: Vec<String>,
}

fn read_spec(root: &Path, complete: &BTreeSet<String>) -> Spec {
    let mut spec = Spec {
        rules: BTreeMap::new(),
        problems: Vec::new(),
    };
    let mut paths = Vec::new();
    files(root, &["md"], &mut paths);
    let mut seen_complete = BTreeSet::new();
    for path in paths {
        let rel = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        // The English pages are a translation of a part, and carry no names
        if rel.starts_with("en/") {
            continue;
        }
        let must_name = complete.contains(&rel);
        if must_name {
            seen_complete.insert(rel.clone());
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        let mut in_code = false;
        let mut outside = false;
        // The indentation of the note the lines are under
        let mut note: Option<usize> = None;
        for (i, line) in lines.iter().enumerate() {
            let at = format!("{rel}:{}", i + 1);
            if line.trim_start().starts_with("```") {
                in_code = !in_code;
                continue;
            }
            if in_code {
                continue;
            }
            if line.starts_with('#') {
                outside = is_outside_rules(line);
                note = None;
                continue;
            }
            if let Some(indent) = bullet_indent(line) {
                if note.is_some_and(|n| indent <= n) {
                    note = None;
                }
                if note.is_none() && is_note(line) {
                    note = Some(indent);
                }
            }
            match rule_name(line) {
                Some(name) => {
                    if !well_formed(name) {
                        spec.problems
                            .push(format!("{at}: the rule name `{name}` is not well formed"));
                    }
                    if bullet_indent(line).is_none() {
                        spec.problems
                            .push(format!("{at}: the rule name `{name}` is not on a bullet"));
                    }
                    if let Some(first) = spec.rules.insert(name.to_string(), at.clone()) {
                        spec.problems.push(format!(
                            "{at}: the rule name `{name}` is already used at {first}"
                        ));
                    }
                }
                None if line.contains(MARK) => {
                    spec.problems.push(format!(
                        "{at}: a rule name must be the last thing on its line"
                    ));
                }
                None => {
                    let Some(indent) = bullet_indent(line) else {
                        continue;
                    };
                    // A bullet that only introduces the bullets under it needs no name of its own
                    let introduces = lines[i + 1..]
                        .iter()
                        .find(|l| !l.trim().is_empty())
                        .and_then(|l| bullet_indent(l))
                        .is_some_and(|next| next > indent);
                    if must_name && !outside && !introduces && note.is_none() {
                        spec.problems.push(format!(
                            "{at}: this rule has no name (the file is listed as complete)"
                        ));
                    }
                }
            }
        }
    }
    for rel in complete.difference(&seen_complete) {
        spec.problems
            .push(format!("complete.txt: there is no spec file `{rel}`"));
    }
    spec
}

/// The names the tests carry, each with one of the places that carries it.
fn names_in_tests(crates: &Path) -> BTreeMap<String, String> {
    let mut paths = Vec::new();
    let mut dirs: Vec<_> = std::fs::read_dir(crates)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    dirs.sort();
    for dir in dirs {
        files(&dir.join("tests"), &["rs", "yomi", "mjs"], &mut paths);
        files(&dir.join("src"), &["rs"], &mut paths);
    }
    let mut names = BTreeMap::new();
    for path in paths {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            let comment = line.trim_start();
            let Some(rest) = ["// @spec:", "//! @spec:"]
                .iter()
                .find_map(|p| comment.strip_prefix(p))
            else {
                continue;
            };
            for name in rest.split_whitespace() {
                names.entry(name.to_string()).or_insert_with(|| {
                    format!("{}:{}", path.strip_prefix(crates).unwrap().display(), i + 1)
                });
            }
        }
    }
    names
}

fn listed(path: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

#[test]
fn rules_and_tests_name_each_other() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let complete = listed(&here.join("tests/spec_rules/complete.txt"));
    let untested = listed(&here.join("tests/spec_rules/untested.txt"));
    let spec = read_spec(&here.join("spec"), &complete);
    let mut problems = spec.problems;

    let crates = here.parent().unwrap();
    if crates.join("yomi-core/tests").is_dir() {
        let tests = names_in_tests(crates);
        for (name, at) in &tests {
            if !spec.rules.contains_key(name) {
                problems.push(format!("{at}: the spec has no rule `{name}`"));
            }
        }
        for (name, at) in &spec.rules {
            match (tests.contains_key(name), untested.contains(name)) {
                (false, false) => problems.push(format!(
                    "{at}: no test carries `{name}` (add `// @spec: {name}` to the test that checks it)"
                )),
                (true, true) => problems.push(format!(
                    "untested.txt: `{name}` has a test now; take it off the list"
                )),
                _ => {}
            }
        }
        for name in &untested {
            if !spec.rules.contains_key(name) {
                problems.push(format!("untested.txt: the spec has no rule `{name}`"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn names_are_read_from_the_end_of_a_bullet() {
    assert_eq!(
        rule_name("- **決まる所**：最初の使い方で決まる。 <!-- rule: let.infer.first-use -->"),
        Some("let.infer.first-use")
    );
    assert_eq!(rule_name("- 規則 <!-- rule: a.b --> 続き"), None);
    assert_eq!(rule_name("- 規則"), None);
    assert!(well_formed("fiber.cancel.children"));
    for bad in [
        "let",
        "Let.infer",
        "let..infer",
        "let.-x",
        "let.infer_first",
    ] {
        assert!(!well_formed(bad), "{bad}");
    }
}
