//! Which cargo features are on by default and which turn others on (`spec/host/01-execution/11-no-std.md`,
//! `spec/host/18-compiled.md`): read from the manifest of the crate.

fn features() -> Vec<(String, Vec<String>)> {
    let manifest = include_str!("../../Cargo.toml");
    let body = manifest.split("[features]").nth(1).unwrap();
    let body = body.split("\n[").next().unwrap();
    body.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once(" = "))
        .map(|(name, list)| {
            let on = list
                .trim_matches(['[', ']'])
                .split(',')
                .map(|f| f.trim().trim_matches('"').to_string())
                .filter(|f| !f.is_empty())
                .collect();
            (name.to_string(), on)
        })
        .collect()
}

/// Whether feature `name` turns `wanted` on, directly or through another feature.
fn implies(all: &[(String, Vec<String>)], name: &str, wanted: &str) -> bool {
    let Some((_, on)) = all.iter().find(|(n, _)| n == name) else {
        return false;
    };
    on.iter().any(|f| f == wanted || implies(all, f, wanted))
}

// @spec: no-std.feature compiler-feature.where
#[test]
fn std_and_compiler_are_on_by_default() {
    let all = features();
    assert!(implies(&all, "default", "std"));
    assert!(implies(&all, "default", "compiler"));
}

// @spec: no-std.features compiler-feature.implied
#[test]
fn messages_turns_std_on_and_the_tools_turn_the_compiler_on() {
    let all = features();
    assert!(implies(&all, "messages", "std"));
    for tool in ["fmt", "editor", "repl", "dev"] {
        assert!(implies(&all, tool, "compiler"), "{tool}");
    }
    for free in ["compiler", "json"] {
        assert!(!implies(&all, free, "std"), "{free}");
    }
}

/// The lines of `src/lib.rs` from `pub use` of `module` to its `;`, with the line before them.
fn export(module: &str) -> (String, String) {
    let lib = include_str!("../../src/lib.rs");
    let at = lib.find(&format!("pub use {module}::")).unwrap();
    let end = at + lib[at..].find(';').unwrap();
    let before = lib[..at].trim_end().lines().last().unwrap_or_default();
    (before.to_string(), lib[at..end].to_string())
}

// @spec: compiler-feature.removed compiler-feature.kept reference-registry.feature
#[test]
fn the_compiler_feature_gates_the_compiler_only() {
    let (gate, names) = export("compile");
    assert_eq!(gate, "#[cfg(feature = \"compiler\")]");
    for name in [
        "compile",
        "ProgramCache",
        "CachedCompile",
        "CompileOptions",
        "Source",
        "SourceKind",
        "BlockModule",
        "FixedLiteral",
        "Inference",
        "LocalType",
        "VariantHint",
        "infer",
        "infer_local_types",
        "module_from_path",
    ] {
        let listed = names
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|n| n == name);
        assert!(listed, "{name}");
    }
    // The program, the VM and the saves are exported without a feature
    for (module, name) in [("program", "Program"), ("vm", "Vm"), ("vm", "SaveHeader")] {
        let (gate, names) = export(module);
        assert!(!gate.starts_with("#[cfg"), "{module}: {gate}");
        assert!(names.contains(name), "{name}");
    }
    // The module that holds `set_reference` exists only with `reference`
    let lib = include_str!("../../src/lib.rs");
    assert!(lib.contains("#[cfg(feature = \"reference\")]\npub mod reference;"));
    assert!(include_str!("../../src/reference.rs").contains("pub fn set_reference"));
}
