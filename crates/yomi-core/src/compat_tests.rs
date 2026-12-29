//! Compatibility baseline of compiled programs: what saves and text tables depend on (stop points with their kinds, stable
//! IDs, fingerprints and bodies, the derived keys, `Program::bodies` and the lines that can have stable IDs) must not
//! change when the compiler is restructured. Every case of `tests/golden` is compiled, and a digest of that table per case
//! is compared with `tests/compat/stops.txt` (`BLESS=1` writes it). If the golden directory is missing (a packaged
//! crate), nothing is checked.

use crate::prelude::*;

use core::fmt::Write as _;
use std::path::{Path, PathBuf};

#[path = "../tests/common/mod.rs"]
pub(crate) mod common;

use crate::compile::compile_modules_with_options;
use crate::program::fnv1a;
use crate::{CompileOptions, Program, Registry, SourceKind, Sugar};

struct Case {
    name: String,
    sources: Vec<(String, String)>,
    scripts: Vec<String>,
    migrations: Option<String>,
    schemas: Vec<(String, String)>,
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

/// `name.script.yomi` is `(name, Script)`, `name.yomi` is `(name, Core)`.
fn split(file: &str) -> (String, SourceKind) {
    let stem = file.strip_suffix(".yomi").unwrap_or(file);
    match stem.strip_suffix(".script") {
        Some(b) => (b.to_string(), SourceKind::Script),
        None => (stem.to_string(), SourceKind::Core),
    }
}

fn cases() -> Vec<Case> {
    let Ok(groups) = std::fs::read_dir(golden_dir()) else {
        return Vec::new();
    };
    // The cases are grouped in directories by chapter (`tests/golden/<chapter>/<case>`)
    let entries: Vec<PathBuf> = groups
        .flat_map(|g| std::fs::read_dir(g.unwrap().path()).unwrap())
        .map(|e| e.unwrap().path())
        .collect();
    let mut out = Vec::new();
    for p in entries {
        let file = p.file_name().unwrap().to_string_lossy().into_owned();
        if p.is_dir() {
            let mut sources = Vec::new();
            let mut scripts = Vec::new();
            let mut files: Vec<PathBuf> = std::fs::read_dir(&p)
                .unwrap()
                .map(|e| e.unwrap().path())
                .filter(|f| f.extension().is_some_and(|x| x == "yomi"))
                .collect();
            files.sort();
            let mut migrations = None;
            for f in files {
                let fname = f.file_name().unwrap().to_string_lossy().into_owned();
                let src = std::fs::read_to_string(&f).unwrap();
                if fname == "migrations.yomi" {
                    migrations = Some(src);
                    continue;
                }
                let (stem, kind) = split(&fname);
                let name = src
                    .lines()
                    .next()
                    .and_then(|l| l.strip_prefix("// @module: "))
                    .map_or(stem, |n| n.trim().to_string());
                if kind == SourceKind::Script {
                    scripts.push(name.clone());
                }
                sources.push((name, src));
            }
            let mut schemas: Vec<(String, String)> = std::fs::read_dir(p.join("schema"))
                .into_iter()
                .flatten()
                .map(|e| e.unwrap().path())
                .map(|f| {
                    let n = f.file_name().unwrap().to_string_lossy().into_owned();
                    (format!("schema/{n}"), std::fs::read_to_string(&f).unwrap())
                })
                .collect();
            schemas.sort();
            out.push(Case {
                name: file,
                sources,
                scripts,
                migrations,
                schemas,
            });
        } else if file.ends_with(".yomi") {
            let (name, kind) = split(&file);
            out.push(Case {
                name,
                sources: vec![("main".to_string(), std::fs::read_to_string(&p).unwrap())],
                scripts: if kind == SourceKind::Script {
                    vec!["main".to_string()]
                } else {
                    Vec::new()
                },
                migrations: None,
                schemas: Vec::new(),
            });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn header<'a>(sources: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let prefix = format!("// @{name}:");
    sources
        .iter()
        .find_map(|(_, src)| {
            src.lines()
                .take_while(|l| l.starts_with("// @"))
                .find_map(|l| l.strip_prefix(prefix.as_str()))
        })
        .map(str::trim)
}

/// The same registry as `tests/golden.rs`.
fn registry(sources: &[(String, String)]) -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(Option<crate::Identity>, String), ()>("ui::say_as")
        .unwrap();
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
        .unwrap();
    r.stop::<(String, i64), ()>("game::give").unwrap();
    r.stop::<(i64,), i64>("game::roll").unwrap();
    r.stop::<(String,), String>("game::ask").unwrap();
    r.stop::<(String,), bool>("game::yes").unwrap();
    r.stop::<(), ()>("game::pause").unwrap();
    r.alias("game::old_give", "game::give").unwrap();
    r.param_names("game::give", &["item", "count"]).unwrap();
    r.param_defaults("game::give", &[("count", crate::Value::Int(1))])
        .unwrap();
    if let Some(names) = header(sources, "packages") {
        let names: Vec<&str> = names.split_whitespace().collect();
        common::register_test_packages(&mut r, &names);
    }
    match header(sources, "registry") {
        Some("none") => {}
        Some("ignore") => {
            r.bind(Sugar::Plain, "ui::say").unwrap();
            r.ignore(Sugar::Quote).unwrap();
            r.ignore(Sugar::Choice).unwrap();
        }
        Some("no-quote") => {
            r.bind(Sugar::Plain, "ui::say").unwrap();
            r.bind(Sugar::Choice, "ui::choose").unwrap();
        }
        Some("no-choice") => {
            r.bind(Sugar::Plain, "ui::say").unwrap();
            r.bind(Sugar::Quote, "ui::say_as").unwrap();
        }
        _ => {
            r.bind(Sugar::Plain, "ui::say").unwrap();
            r.bind(Sugar::Quote, "ui::say_as").unwrap();
            r.bind(Sugar::Choice, "ui::choose").unwrap();
        }
    }
    r
}

fn compile(case: &Case) -> Option<Program> {
    let reg = registry(&case.sources);
    let sources: Vec<(&str, &str)> = case
        .sources
        .iter()
        .map(|(n, s)| (n.as_str(), s.as_str()))
        .collect();
    let mut options = CompileOptions::default()
        .require_text_ids(header(&case.sources, "require-text-ids").is_some());
    if let Some(m) = &case.migrations {
        options = options.migrations(m);
    }
    for (p, s) in &case.schemas {
        options = options.frozen_schema_file(p, s);
    }
    for m in &case.scripts {
        options = options.source_kind(m, SourceKind::Script);
    }
    compile_modules_with_options(&sources, &reg, &options)
        .ok()
        .map(|(p, _)| p)
}

/// The table that saves and text tables depend on.
fn table(p: &Program) -> String {
    let mut out = String::new();
    for (li, l) in p.labels.iter().enumerate() {
        writeln!(out, "label {}.{}", p.modules[l.module as usize], l.name).unwrap();
        for (si, st) in l.stops.iter().enumerate() {
            writeln!(
                out,
                "  stop {:?} id={:?} hash={:016x} nth={} at={}:{} binds={} text={:?} text_arg={:?} map={:?} key={:?}",
                st.kind,
                st.id,
                st.hash,
                st.nth,
                st.line,
                st.col,
                st.binds,
                st.text,
                st.text_arg,
                st.map,
                p.derived_key(li, si, 0),
            )
            .unwrap();
            if let Some(c) = &st.choice {
                for (oi, o) in c.options.iter().enumerate() {
                    writeln!(
                        out,
                        "    option id={:?} line={} translatable={} text={:?} map={:?} key={:?}",
                        o.id,
                        o.line,
                        o.translatable,
                        o.text,
                        o.map,
                        p.derived_key(li, si, oi),
                    )
                    .unwrap();
                }
            }
        }
    }
    writeln!(out, "id_sites {:?}", p.id_sites).unwrap();
    writeln!(out, "bodies {:?}", p.bodies()).unwrap();
    writeln!(out, "identities {:?}", p.identities()).unwrap();
    writeln!(out, "command_calls {:?}", p.command_calls()).unwrap();
    out
}

#[test]
fn compiled_tables_match_the_compatibility_baseline() {
    let cases = cases();
    if cases.is_empty() {
        return;
    }
    let mut got = String::new();
    for case in &cases {
        let digest = match compile(case) {
            Some(p) => format!("{:016x}", fnv1a(&[table(&p).as_bytes()])),
            None => "compile-error".to_string(),
        };
        writeln!(got, "{digest} {}", case.name).unwrap();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compat/stops.txt");
    if std::env::var_os("BLESS").is_some_and(|v| v != "0" && !v.is_empty()) {
        std::fs::write(&path, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default();
    let changed: Vec<&str> = got
        .lines()
        .zip(want.lines().chain(core::iter::repeat("")))
        .filter(|(g, w)| g != w)
        .map(|(g, _)| g)
        .collect();
    if !changed.is_empty() {
        let first = changed[0].split_once(' ').map(|(_, n)| n).unwrap_or("");
        let detail = cases
            .iter()
            .find(|c| c.name == first)
            .and_then(compile)
            .map(|p| table(&p))
            .unwrap_or_default();
        panic!(
            "{} cases changed (first: {first}):\n{}\n--- table of {first}:\n{detail}",
            changed.len(),
            changed.join("\n")
        );
    }
    assert_eq!(got.lines().count(), want.lines().count());
}
