//! Fields with allowed values (`spec/host/02-registry.md` 2.5).

#![cfg(feature = "json")]

use yomi_core::{DiagCode, Diagnostic, Program, Registry, RegistryError, Source};

const DECLS: &str = r#"{
  "format": "yomi-decls",
  "version": 3,
  "types": [
    { "name": "game::Table", "kind": "struct", "fields": [
      { "name": "name", "type": "str" },
      { "name": "size", "type": "int" }
    ] }
  ]
}"#;

fn registry() -> Registry {
    let mut r = Registry::from_decls(DECLS).unwrap();
    r.allowed_field_values("game::Table", "name").unwrap();
    r.allow_field_values("game::Table", "name", &["hero", "item"])
        .unwrap();
    r.field_value_doc("game::Table", "name", "hero", "The heroes.")
        .unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(&[Source::core("main", src)], reg, &Default::default())
}

fn codes(src: &str) -> Vec<(u32, DiagCode)> {
    match compile(src, &registry()) {
        Ok(_) => Vec::new(),
        Err(d) => d.iter().map(|d| (d.line, d.code)).collect(),
    }
}

// @spec: host-type.allowed-field-values
#[test]
fn literals_and_constants_must_be_allowed() {
    let src = "use game\nconst A: game::Table = game::Table { name: \"hero\", size: 1 }\nconst B: game::Table = game::Table { name: \"heros\", size: 1 }\nlabel start {\n    let c = game::Table { name: \"item\", size: 2 }\n    let d = game::Table { name: \"x\", size: 2 }\n    end\n}\n";
    assert_eq!(
        codes(src),
        [
            (3, DiagCode::ValueNotAllowed),
            (6, DiagCode::ValueNotAllowed)
        ]
    );
}

#[test]
fn other_expressions_and_assignments_are_checked() {
    let src = "use game\nlabel start {\n    let n = \"hero\"\n    let a = game::Table { name: n, size: 1 }\n    let mut b = game::Table { name: \"hero\", size: 1 }\n    b.name = \"item\"\n    b.name = \"nope\"\n    b.size += 3\n    b = game::Table { name: \"item\", ..b }\n    end\n}\n";
    assert_eq!(
        codes(src),
        [
            (4, DiagCode::LiteralRequired),
            (7, DiagCode::ValueNotAllowed),
        ]
    );
}

#[test]
fn only_str_fields_of_registered_structs_can_be_marked() {
    let mut r = registry();
    assert!(matches!(
        r.allowed_field_values("game::Table", "size"),
        Err(RegistryError::InvalidTypeDecl(_))
    ));
    assert!(matches!(
        r.allowed_field_values("game::Nope", "name"),
        Err(RegistryError::UnknownType { .. })
    ));
    assert!(matches!(
        r.field_value_doc("game::Table", "name", "nope", "x"),
        Err(RegistryError::InvalidTypeDecl(_))
    ));
}

// @spec: decls.field-allowed
#[test]
fn declarations_keep_the_allowed_values_of_fields() {
    let decls = registry().export_decls();
    let read = Registry::from_decls(&decls).unwrap();
    let set = read.allowed_field("game::Table", "name").unwrap();
    assert_eq!(set.keys().collect::<Vec<_>>(), ["hero", "item"]);
    assert_eq!(set["hero"].as_deref(), Some("The heroes."));
    assert_eq!(read.export_decls(), decls);
}

#[test]
fn a_value_near_an_allowed_one_is_suggested() {
    let near = |v: &str| {
        let src = format!(
            "use game\nlabel start {{\n    let a = game::Table {{ name: \"{v}\", size: 1 }}\n    end\n}}\n"
        );
        let d = compile(&src, &registry()).map(|_| ()).unwrap_err();
        let found = d[0].args.iter().find(|(k, _)| *k == "suggestions");
        found.map(|(_, v)| format!("{v:?}"))
    };
    assert_eq!(near("heros").as_deref(), Some("List([\"hero\"])"));
    assert_eq!(near("zzzzzzzz"), None);
}
