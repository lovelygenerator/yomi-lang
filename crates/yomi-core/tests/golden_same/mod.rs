//! The golden cases again, in surroundings that must not change what they do: next to modules and packages that declare
//! the same names, saved and loaded at every stop point, with their `use`s written from `crate::`, and checked with a
//! declaration file instead of the registry.
//!
//! A case passes when its output is the one it gives alone. Nothing here looks at how the compiler works, so these tests
//! hold whatever the inside becomes.

use super::*;

/// A top-level declaration of a script.
struct Item {
    word: &'static str,
    name: String,
}

const WORDS: [&str; 8] = [
    "struct", "enum", "trait", "type", "fn", "const", "var", "label",
];

/// The top-level declarations, read line by line (the cases write them from the first column).
fn items(source: &str) -> Vec<Item> {
    let mut out: Vec<Item> = Vec::new();
    for line in source.lines() {
        let mut found = None;
        let mut rest = line;
        while let Some((word, tail)) = rest.split_once(' ') {
            if let Some(w) = WORDS.iter().find(|w| **w == word) {
                found = Some((*w, tail));
                // `const fn`
                if *w == "const" && tail.starts_with("fn ") {
                    rest = tail;
                    continue;
                }
                break;
            }
            let modifier = matches!(word, "pub" | "save" | "persistent" | "crate)" | "super)")
                || word.starts_with("pub(");
            if !modifier {
                break;
            }
            rest = tail;
        }
        let Some((word, tail)) = found else { continue };
        let name: String = tail
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() && !out.iter().any(|i| i.name == name) {
            out.push(Item { word, name });
        }
    }
    out
}

/// A module that declares the same names as `source`, each as something else.
fn decoy(source: &str) -> String {
    let mut out = String::new();
    for Item { word, name } in items(source) {
        let line = match word {
            "struct" => format!("pub enum {name} {{ Decoy(str), Other }}"),
            "enum" | "type" => format!("pub struct {name} {{ pub decoy: str }}"),
            "trait" => format!("pub trait {name} {{ fn decoy(&self) -> str }}"),
            "fn" => format!("pub fn {name}() -> str {{ \"decoy\" }}"),
            "const" => format!("pub const {name}: str = \"decoy\""),
            "var" => format!("pub save var {name}: str = \"decoy\""),
            _ => format!("pub label {name} {{\n    end\n}}"),
        };
        out.push_str(&line);
        out.push('\n');
    }
    out
}

/// The output without the lines about the modules added.
fn without(output: &str, added: &[String]) -> String {
    output
        .lines()
        .filter(|l| {
            // The variables of the decoys
            !l.ends_with(" = \"decoy\"")
                && !added.iter().any(|m| {
                    l.starts_with(&format!("警告 {m}:")) || l.starts_with(&format!("{m}:"))
                })
        })
        .map(|l| format!("{l}\n"))
        .collect()
}

/// Compares every case with itself in other surroundings, and lists those that differ after `same` took out the words that
/// may differ.
fn compare_as(
    what: &str,
    same: impl Fn(String) -> String,
    change: impl Fn(&Case) -> Option<(Case, Vec<String>)>,
) {
    let (mut failures, mut n) = (String::new(), 0);
    for case in all_cases() {
        let Some((mut changed, added)) = change(&case) else {
            continue;
        };
        n += 1;
        // The names of modules are written even for a case of one module
        let mut alone = clone(&case);
        alone.multi = true;
        changed.multi = true;
        let expected = same(render(&alone));
        let actual = same(without(&render(&changed), &added));
        if expected != actual {
            writeln!(failures, "== {}\n{}", case.name, diff(&expected, &actual)).unwrap();
        }
    }
    println!("{what}: {n} cases");
    assert!(failures.is_empty(), "{what}\n{failures}");
}

fn compare(what: &str, change: impl Fn(&Case) -> Option<(Case, Vec<String>)>) {
    compare_as(what, |output| output, change);
}

fn clone(case: &Case) -> Case {
    Case {
        name: case.name.clone(),
        sources: case.sources.clone(),
        scripts: case.scripts.clone(),
        multi: case.multi,
        out_path: case.out_path.clone(),
        texts: case.texts.clone(),
        migrations: case.migrations.clone(),
        schemas: case.schemas.clone(),
        reload: case.reload,
        decls: case.decls.clone(),
    }
}

fn with_decoys(case: &Case, first: bool) -> Option<(Case, Vec<String>)> {
    let mut changed = clone(case);
    let mut added = Vec::new();
    for (name, source) in &case.sources {
        let decoy = decoy(source);
        if decoy.is_empty() {
            continue;
        }
        let name = format!("near::{name}");
        added.push(name.clone());
        let at = if first { 0 } else { changed.sources.len() };
        changed.sources.insert(at, (name, decoy));
    }
    // A name that only fits what the case declares (`fn Some`) makes no decoy
    let mut alone = clone(case);
    alone.sources = changed.sources.clone();
    alone.sources.retain(|(n, _)| added.contains(n));
    alone.migrations.clear();
    alone.schemas.clear();
    let fits = compile_case(&alone, &registry(&alone.sources)).is_ok();
    (!added.is_empty() && fits).then_some((changed, added))
}

#[test]
fn modules_with_the_same_names_change_nothing_when_added_last() {
    compare("decoys last", |c| with_decoys(c, false));
}

#[test]
fn modules_with_the_same_names_change_nothing_when_added_first() {
    // The example of a path in `module_not_imported` is the first module with the name
    let without_path = |output: String| {
        let shown = |l: &str| match l.find(" module_not_imported ") {
            Some(_) => l.split(" path=").next().unwrap().to_string(),
            None => l.to_string(),
        };
        output.lines().map(|l| shown(l) + "\n").collect()
    };
    compare_as("decoys first", without_path, |c| with_decoys(c, true));
}

#[test]
fn a_save_and_load_at_every_stop_point_changes_nothing() {
    compare("reload", |c| {
        // A rollback goes back with a snapshot of the VM, and a text table is set by the host after a load
        if c.texts.is_some() || header(&c.sources, "rollback").is_some() {
            return None;
        }
        let mut changed = clone(c);
        changed.reload = true;
        Some((changed, Vec::new()))
    });
}

/// Declarations of a package of another namespace with the name of each module, and types with the names of its types.
fn package_decls(case: &Case, imported: bool) -> Option<String> {
    let (mut packages, mut types) = (Vec::new(), Vec::new());
    for (module, source) in &case.sources {
        if module.contains("::") {
            continue;
        }
        let names: Vec<String> = items(source)
            .into_iter()
            .filter(|i| matches!(i.word, "struct" | "enum" | "type"))
            .map(|i| i.name)
            .collect();
        if names.is_empty() && !imported {
            continue;
        }
        packages.push(format!(
            r#"{{ "name": "{module}", "version": 1, "namespace": "near", "depends": [] }}"#
        ));
        for name in names {
            types.push(format!(
                r#"{{ "name": "{module}::{name}", "kind": "struct", "fields": [ {{ "name": "decoy", "type": "str" }} ] }}"#
            ));
        }
    }
    (!packages.is_empty()).then(|| {
        format!(
            r#"{{ "format": "yomi-decls", "version": 3, "packages": [ {} ], "types": [ {} ] }}"#,
            packages.join(", "),
            types.join(", ")
        )
    })
}

#[test]
fn a_package_with_the_name_and_the_types_of_a_module_changes_nothing() {
    // Messages name the module's types `crate::…` then, and so must `migrations`
    let without_crate = |output: String| output.replace("crate::", "");
    compare_as("package", without_crate, |c| {
        if c.name.contains("migrate") {
            return None;
        }
        let mut changed = clone(c);
        changed.decls = Some(package_decls(c, false)?);
        Some((changed, Vec::new()))
    });
}

/// The `use`s of the modules of the case, written from the top of the crate. Only what the cases that run do: a diagnostic
/// shows the path and its column.
#[test]
fn a_use_written_from_the_crate_changes_nothing() {
    let without_warnings = |output: String| {
        let kept = output.lines().filter(|l| !l.starts_with("警告 "));
        kept.map(|l| format!("{l}\n")).collect()
    };
    compare_as("crate", without_warnings, |c| {
        if !c.name.starts_with("run_") {
            return None;
        }
        let modules: BTreeSet<&str> = c
            .sources
            .iter()
            .map(|(n, _)| n.split("::").next().unwrap())
            .collect();
        let mut changed = clone(c);
        let mut any = false;
        for (_, source) in &mut changed.sources {
            let mut out = String::new();
            for line in source.split_inclusive('\n') {
                let at = line.find("use ").filter(|at| {
                    let head = line[..*at].trim();
                    let path: String = line[at + 4..]
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    (head.is_empty() || head.starts_with("pub")) && modules.contains(path.as_str())
                });
                match at {
                    Some(at) => {
                        any = true;
                        out.push_str(&line[..at + 4]);
                        out.push_str("crate::");
                        out.push_str(&line[at + 4..]);
                    }
                    None => out.push_str(line),
                }
            }
            *source = out;
        }
        any.then_some((changed, Vec::new()))
    });
}

#[test]
fn a_declaration_file_gives_the_diagnostics_of_the_registry() {
    let mut failures = String::new();
    for case in all_cases() {
        let reg = registry(&case.sources);
        let decls = Registry::from_decls(&reg.export_decls()).unwrap();
        let shown = |reg: &Registry| -> Vec<String> {
            let (Ok((_, all)) | Err(all)) = compile_case(&case, reg);
            all.iter().map(|d| show_diag(d, true)).collect()
        };
        let (a, b) = (shown(&reg), shown(&decls));
        if a != b {
            writeln!(
                failures,
                "== {}\n{}",
                case.name,
                diff(&a.join("\n"), &b.join("\n"))
            )
            .unwrap();
        }
    }
    assert!(failures.is_empty(), "{failures}");
}
