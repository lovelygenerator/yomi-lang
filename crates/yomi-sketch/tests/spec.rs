//! Checks that the specs (`spec/packages/gfx.md`, `frame.md`, `play.md`) match the registry and the error codes, and that their
//! script examples compile.
//!
//! The spec files are relative to the workspace root. If they are missing (such as a crate downloaded on its own), it
//! finishes without checking anything.

use std::collections::BTreeSet;
use std::path::PathBuf;
use yomi_core::Registry;

fn spec_text(package: &str) -> Option<String> {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "spec",
        "packages",
        &format!("{package}.md"),
    ]
    .iter()
    .collect();
    std::fs::read_to_string(path).ok()
}

fn registry() -> Registry {
    let mut r = Registry::new();
    yomi_sketch::register(&mut r).unwrap();
    r
}

/// The rows of the table whose first heading cell is `first`, as (first cell's backticked text, second cell's backticked
/// texts).
fn table(text: &str, section: &str) -> Vec<(String, Vec<String>)> {
    let mut in_section = section.is_empty();
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') {
            in_section = section.is_empty() || line.contains(section);
            continue;
        }
        if !in_section || !line.starts_with("| `") {
            continue;
        }
        let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
        let ticks = |c: &str| -> Vec<String> {
            c.split('`')
                .skip(1)
                .step_by(2)
                .map(str::to_string)
                .collect()
        };
        out.push((ticks(cells[0])[0].clone(), ticks(cells[1])));
    }
    out
}

#[test]
fn command_tables_match_the_registry() {
    let reg = registry();
    for package in ["gfx", "frame", "play"] {
        let Some(text) = spec_text(package) else {
            return;
        };
        let written: BTreeSet<String> = table(&text, "コマンド")
            .into_iter()
            .chain(table(&text, "# パッケージ"))
            .map(|(name, _)| name)
            .filter(|n| n.starts_with(&format!("{package}::")))
            .collect();
        let registered: BTreeSet<String> = reg
            .commands()
            .into_iter()
            .filter(|d| d.package.as_deref() == Some(package))
            .map(|d| d.name.clone())
            .collect();
        assert_eq!(written, registered, "{package}.md");
        for (name, params) in table(&text, "") {
            let Some(d) = reg.commands().into_iter().find(|d| d.name == name) else {
                continue;
            };
            let names: Vec<String> = params
                .iter()
                .filter_map(|p| p.split_once(": ").map(|(n, _)| n.to_string()))
                .collect();
            let declared: Vec<String> = d
                .params
                .iter()
                .map(|p| p.clone().unwrap_or_default())
                .collect();
            assert_eq!(names, declared, "{name}");
        }
    }
}

#[test]
fn error_code_tables_match_error_codes() {
    let mut written: Vec<(String, Vec<String>)> = Vec::new();
    for package in ["gfx", "frame", "play"] {
        let Some(text) = spec_text(package) else {
            return;
        };
        written.extend(table(&text, "エラーコード"));
    }
    let listed: Vec<(String, Vec<String>)> = yomi_sketch::error_codes()
        .iter()
        .map(|c| {
            (
                c.code.to_string(),
                c.args.iter().map(|a| a.to_string()).collect(),
            )
        })
        .collect();
    assert_eq!(written, listed);
}

#[test]
fn script_examples_compile() {
    let reg = registry();
    for package in ["gfx", "frame", "play"] {
        let Some(text) = spec_text(package) else {
            return;
        };
        let mut in_code = false;
        let mut code = String::new();
        let mut examples = Vec::new();
        for line in text.lines() {
            if line.starts_with("```") {
                if in_code && code.contains("use sketch::") {
                    examples.push(std::mem::take(&mut code));
                }
                code.clear();
                in_code = !in_code;
            } else if in_code {
                code.push_str(line);
                code.push('\n');
            }
        }
        assert!(!examples.is_empty(), "{package}.md");
        for src in examples {
            let src = if src.contains("label ") {
                src
            } else {
                format!("{src}\nlabel start {{\n  end\n}}\n")
            };
            if let Err(d) = compile_script(&src, "main", &reg) {
                panic!("{package}.md の例がコンパイルできない: {d:?}\n{src}");
            }
        }
    }
}

#[test]
fn readme_scripts_compile() {
    let reg = registry();
    for file in ["README.md", "README.ja.md"] {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        let src: String = text
            .split("```\n")
            .find(|block| block.starts_with("use sketch::gfx"))
            .unwrap_or_else(|| panic!("{file} に台本の例がない"))
            .to_string();
        if let Err(d) = compile_script(&src, "main", &reg) {
            panic!("{file} の例がコンパイルできない: {d:?}");
        }
    }
}

/// Test helper: compiles one script module, with the warnings.
fn compile_script_with_warnings(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<(yomi_core::Program, Vec<yomi_core::Diagnostic>), Vec<yomi_core::Diagnostic>> {
    yomi_core::compile(
        &[yomi_core::Source::new(
            yomi_core::SourceKind::Core,
            module,
            source,
        )],
        registry,
        &yomi_core::CompileOptions::default(),
    )
}

/// Test helper: compiles one script module.
fn compile_script(
    source: &str,
    module: &str,
    registry: &yomi_core::Registry,
) -> Result<yomi_core::Program, Vec<yomi_core::Diagnostic>> {
    compile_script_with_warnings(source, module, registry).map(|(p, _)| p)
}
