//! Checks that the modules of `yomi-core` do not depend on each other in a cycle, except for the groups listed in
//! `ALLOWED`. It reads `crate::…` paths in `src` (code under `#[cfg(test)]` and comments are skipped).
//! A unit is a top-level module, or the child of a module listed in `GROUPS` (such as `host::registry`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Groups of modules that use each other on purpose.
/// `compile` hands dialect files to `dialect` (lowering by the converters), which compiles them with `compile`.
const ALLOWED: &[&[&str]] = &[
    &["host::package", "host::registry"],
    &["compile", "dialect"],
];

/// Top-level modules that only group other modules; their children are checked as separate units.
const GROUPS: &[&str] = &["base", "host", "tooling"];

fn unit_of(segments: &[&str]) -> Option<String> {
    let first = *segments.first()?;
    if matches!(first, "lib" | "tests") {
        return None;
    }
    match segments.get(1) {
        Some(second) if GROUPS.contains(&first) => Some(format!("{first}::{second}")),
        _ => Some(first.to_string()),
    }
}

fn unit_of_file(rel: &Path) -> Option<String> {
    let segments: Vec<&str> = rel
        .components()
        .filter_map(|c| c.as_os_str().to_str())
        .map(|c| c.strip_suffix(".rs").unwrap_or(c))
        .collect();
    unit_of(&segments)
}

fn is_test_file(rel: &Path) -> bool {
    rel.components()
        .any(|c| c.as_os_str() == "tests" || c.as_os_str() == "tests.rs")
}

fn collect(dir: &Path, base: &Path, out: &mut Vec<(String, String)>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let rel = path.strip_prefix(base).unwrap();
        if path.is_dir() {
            if !is_test_file(rel) {
                collect(&path, base, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs")
            && !is_test_file(rel)
            && let Some(top) = unit_of_file(rel)
        {
            out.push((top, fs::read_to_string(&path).unwrap()));
        }
    }
}

/// The text of a file without comments and without an inline `#[cfg(test)] mod … {` block (which runs to the end).
fn code_of(source: &str) -> String {
    let lines: Vec<&str> = source.lines().collect();
    let mut code = String::new();
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        if t == "#[cfg(test)]"
            && lines
                .get(i + 1)
                .is_some_and(|n| n.trim_start().starts_with("mod ") && n.trim_end().ends_with('{'))
        {
            break;
        }
        if !t.starts_with("//") {
            code.push_str(line);
            code.push('\n');
        }
    }
    code
}

/// The leading segments (up to two) of each path after `crate::`: `crate::a::b::c` gives `[a, b]`, and each
/// item of `crate::{a, b::c}` gives its first segment.
fn crate_targets(code: &str) -> BTreeSet<Vec<String>> {
    fn ident(s: &str) -> String {
        s.chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect()
    }
    let mut found = BTreeSet::new();
    let mut rest = code;
    while let Some(at) = rest.find("crate::") {
        rest = &rest[at + "crate::".len()..];
        if let Some(group) = rest.strip_prefix('{') {
            let mut depth = 1;
            let mut item_start = true;
            let mut word = String::new();
            for c in group.chars() {
                if c.is_alphanumeric() || c == '_' {
                    if item_start {
                        word.push(c);
                    }
                    continue;
                }
                if item_start && !word.is_empty() {
                    found.insert(vec![std::mem::take(&mut word)]);
                }
                item_start = false;
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    ',' if depth == 1 => item_start = true,
                    _ => {}
                }
            }
        } else {
            let first = ident(rest);
            if first.is_empty() {
                continue;
            }
            let mut path = vec![first.clone()];
            if let Some(after) = rest[first.len()..].strip_prefix("::") {
                let second = ident(after);
                if !second.is_empty() {
                    path.push(second);
                }
            }
            found.insert(path);
        }
    }
    found
}

fn cycles(edges: &BTreeMap<String, BTreeSet<String>>) -> Vec<Vec<String>> {
    struct State<'a> {
        edges: &'a BTreeMap<String, BTreeSet<String>>,
        index: BTreeMap<String, usize>,
        low: BTreeMap<String, usize>,
        stack: Vec<String>,
        on_stack: BTreeSet<String>,
        found: Vec<Vec<String>>,
    }
    fn visit(s: &mut State, v: &str) {
        let n = s.index.len();
        s.index.insert(v.to_string(), n);
        s.low.insert(v.to_string(), n);
        s.stack.push(v.to_string());
        s.on_stack.insert(v.to_string());
        let next: Vec<String> = s.edges.get(v).into_iter().flatten().cloned().collect();
        for w in next {
            if !s.index.contains_key(&w) {
                visit(s, &w);
                let low = s.low[v].min(s.low[&w]);
                s.low.insert(v.to_string(), low);
            } else if s.on_stack.contains(&w) {
                let low = s.low[v].min(s.index[&w]);
                s.low.insert(v.to_string(), low);
            }
        }
        if s.low[v] == s.index[v] {
            let mut group = Vec::new();
            loop {
                let w = s.stack.pop().unwrap();
                s.on_stack.remove(&w);
                group.push(w.clone());
                if w == v {
                    break;
                }
            }
            if group.len() > 1 {
                group.sort();
                s.found.push(group);
            }
        }
    }
    let mut s = State {
        edges,
        index: BTreeMap::new(),
        low: BTreeMap::new(),
        stack: Vec::new(),
        on_stack: BTreeSet::new(),
        found: Vec::new(),
    };
    for v in edges.keys() {
        if !s.index.contains_key(v) {
            visit(&mut s, v);
        }
    }
    s.found.sort();
    s.found
}

#[test]
fn modules_do_not_depend_on_each_other_in_a_cycle() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect(&src, &src, &mut files);
    let modules: BTreeSet<String> = files.iter().map(|(m, _)| m.clone()).collect();
    let mut edges: BTreeMap<String, BTreeSet<String>> = modules
        .iter()
        .map(|m| (m.clone(), BTreeSet::new()))
        .collect();
    for (module, source) in &files {
        for path in crate_targets(&code_of(source)) {
            let segments: Vec<&str> = path.iter().map(String::as_str).collect();
            let Some(target) = unit_of(&segments)
                .filter(|u| modules.contains(u))
                .or_else(|| unit_of(&segments[..1]))
            else {
                continue;
            };
            if &target != module && modules.contains(&target) {
                edges.get_mut(module).unwrap().insert(target);
            }
        }
    }
    let allowed: Vec<Vec<String>> = ALLOWED
        .iter()
        .map(|g| {
            let mut g: Vec<String> = g.iter().map(|s| s.to_string()).collect();
            g.sort();
            g
        })
        .collect();
    let unexpected: Vec<Vec<String>> = cycles(&edges)
        .into_iter()
        .filter(|c| !allowed.contains(c))
        .collect();
    assert!(
        unexpected.is_empty(),
        "modules that depend on each other in a cycle: {unexpected:?}"
    );
}
