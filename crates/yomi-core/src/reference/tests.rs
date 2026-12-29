//! Unit tests of the reference texts: the order of languages, missing keys, and examples that must type check.

use super::*;

use crate::{Ctx, Kind, Package, PackageReg};

struct Shop;

#[derive(Clone, Debug, PartialEq, crate::YomiType)]
#[yomi(namespace = "shop")]
struct Item {
    pub name: String,
    pub price: i64,
}

impl Package for Shop {
    const NAME: &'static str = "shop";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Item>();
        reg.query("shop::price", |_: &Ctx<Shop>, name: String| {
            name.len() as i64
        })
        .param_names(&["name"]);
        reg.query("shop::legacy", |_: &Ctx<Shop>| 0i64)
            .doc("registered text");
        reg.source(
            "use shop\n\npub const LIMIT: int = 3\n\npub fn total(items: list<shop::Item>) -> int {\n    return 0\n}\n\nfn helper() -> int {\n    return 1\n}\n",
        );
    }
}

fn registry() -> Registry {
    let mut reg = Registry::new();
    reg.package::<Shop>().unwrap();
    reg.var::<i64>("shop::gold", Kind::Save, 0).unwrap();
    reg
}

const EN: &str = r#"
[commands."shop::price"]
doc = "The price of an item."
params.name = "The item name."
examples = ['''
let p = shop::price("potion")
''']

[commands."shop::legacy"]
doc = "Legacy."
examples = ["let n = shop::legacy()"]

[commands."shop::total"]
doc = "The total."
examples = ["let t = shop::total([])"]

[types."shop::Item"]
doc = "An item."
fields.name = "Name."
fields.price = "Price."

[consts."shop::LIMIT"]
doc = "The limit."

[vars."shop::gold"]
doc = "Gold."
"#;

const JA: &str = r#"
[commands."shop::price"]
doc = "品物の値段。"

[commands."shop::total"]
doc = "合計。"

[types."shop::Item"]
doc = "品物。"
fields.name = "名前。"

[consts."shop::LIMIT"]
doc = "上限。"

[vars."shop::gold"]
doc = "所持金。"
"#;

fn texts() -> ReferenceTexts {
    ReferenceTexts::new("shop", EN, JA)
}

// @spec: reference-api.fallback
#[test]
fn chosen_language_comes_first_then_registration_then_english() {
    let reg = registry();
    let mut r = Reference::new(Lang::Ja);
    r.add_package_texts(texts()).unwrap();
    let price = r.command(&reg, "shop::price").unwrap();
    assert_eq!(price.doc, "品物の値段。");
    assert_eq!(price.params["name"], "The item name.");
    assert_eq!(
        price.examples,
        vec!["let p = shop::price(\"potion\")\n".to_string()]
    );
    assert_eq!(
        r.command(&reg, "shop::legacy").unwrap().doc,
        "registered text"
    );
    let item = r.ty(&reg, "shop::Item").unwrap();
    assert_eq!(item.fields["name"], "名前。");
    assert_eq!(item.fields["price"], "Price.");
    assert_eq!(r.var(&reg, "shop::gold").unwrap().doc, "所持金。");
    assert_eq!(r.constant("shop::LIMIT").unwrap().doc, "上限。");
    assert!(r.command(&reg, "shop::nothing").is_none());

    let mut en = Reference::new(Lang::En);
    en.add_package_texts(texts()).unwrap();
    assert_eq!(en.command(&reg, "shop::legacy").unwrap().doc, "Legacy.");
}

// @spec: reference-api.new reference-file.errors reference-file.entries
#[test]
fn adding_the_same_key_twice_is_an_error_and_changes_nothing() {
    let mut r = Reference::new(Lang::Ja);
    r.add_package_texts(texts()).unwrap();
    let err = r.add_package_texts(texts()).unwrap_err();
    assert!(matches!(err, ReferenceError::DuplicateKey { .. }));
    let bad = ReferenceTexts::new("shop", "[commands.\"a::b\"]\ndoc = \"x\"\nwhat = 1\n", "");
    assert!(matches!(
        Reference::new(Lang::En).add_package_texts(bad),
        Err(ReferenceError::Syntax { lang: Lang::En, .. })
    ));
}

// @spec: reference-api.issue.missing-doc reference-api.issue.missing-example reference-api.issue.unknown-key reference-api.param-doc-optional reference-file.keys
#[test]
fn coverage_reports_missing_and_unknown_keys() {
    let reg = registry();
    let mut issues = check_coverage(&reg, &texts()).unwrap();
    issues.sort_by(|a, b| (a.lang.tag(), &a.key).cmp(&(b.lang.tag(), &b.key)));
    let got: Vec<(&str, &str, CoverageKind)> = issues
        .iter()
        .map(|i| (i.lang.tag(), i.key.as_str(), i.kind))
        .collect();
    assert_eq!(
        got,
        vec![
            ("ja", "commands.shop::legacy", CoverageKind::MissingDoc),
            (
                "ja",
                "types.shop::Item.fields.price",
                CoverageKind::MissingDoc
            ),
        ]
    );
    let extra = ReferenceTexts::new(
        "shop",
        "[commands.\"shop::gone\"]\ndoc = \"x\"\n[commands.\"shop::price\"]\ndoc = \"x\"\nparams.nope = \"y\"\n",
        "",
    );
    let issues = check_coverage(&reg, &extra).unwrap();
    assert!(issues.contains(&CoverageIssue {
        lang: Lang::En,
        key: "commands.shop::gone".into(),
        kind: CoverageKind::UnknownKey,
    }));
    assert!(issues.contains(&CoverageIssue {
        lang: Lang::En,
        key: "commands.shop::price.params.nope".into(),
        kind: CoverageKind::UnknownKey,
    }));
    assert!(issues.contains(&CoverageIssue {
        lang: Lang::En,
        key: "commands.shop::total".into(),
        kind: CoverageKind::MissingExample,
    }));
    assert!(!issues.iter().any(|i| i.key.contains("helper")));
}

// @spec: reference-example.check reference-example.compiled-as
#[test]
fn examples_are_type_checked_in_both_languages() {
    let reg = registry();
    assert_eq!(check_examples(&reg, &texts()).unwrap(), vec![]);
    let bad = ReferenceTexts::new(
        "shop",
        "[commands.\"shop::price\"]\ndoc = \"x\"\nexamples = [\"let p: str = shop::price(\\\"a\\\")\"]\n",
        "[commands.\"shop::price\"]\ndoc = \"x\"\nexamples = [\"use shop\\nlet p = shop::price(\\\"a\\\")\"]\n",
    );
    let issues = check_examples(&reg, &bad).unwrap();
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].lang, Lang::En);
    assert_eq!(issues[0].key, "commands.shop::price");
}

// @spec: reference-api.doc reference-registry.set reference-registry.get reference-registry.var-doc reference-registry.no-compile-effect
#[test]
fn a_registry_with_reference_texts_returns_descriptions_in_that_language() {
    let mut reg = registry();
    assert_eq!(
        command_doc(&reg, "shop::legacy").as_deref(),
        Some("registered text")
    );
    assert_eq!(command_doc(&reg, "shop::price"), None);
    let mut r = Reference::new(Lang::Ja);
    r.add_package_texts(texts()).unwrap();
    let revision = reg.revision();
    reg.set_reference(Some(r));
    assert_eq!(reg.revision(), revision);
    assert_eq!(
        command_doc(&reg, "shop::price").as_deref(),
        Some("品物の値段。")
    );
    assert_eq!(
        command_doc(&reg, "shop::legacy").as_deref(),
        Some("registered text")
    );
    assert_eq!(reg.type_doc("shop::Item"), Some("品物。"));
    assert_eq!(reg.var_doc("shop::gold"), Some("所持金。"));

    let mut en = Reference::new(Lang::En);
    en.add_package_texts(texts()).unwrap();
    reg.set_reference(Some(en));
    assert_eq!(
        command_doc(&reg, "shop::legacy").as_deref(),
        Some("Legacy.")
    );
    reg.set_reference(None);
    assert_eq!(reg.var_doc("shop::gold"), None);
}

fn command_doc(reg: &Registry, name: &str) -> Option<String> {
    reg.commands().into_iter().find(|c| c.name == name)?.doc
}

fn expected_core() -> Expected {
    let mut want = Expected::default();
    for m in builtin_methods() {
        want.items.insert(
            (Table::Methods, format!("{}::{}", m.ty, m.name)),
            Parts {
                needs_example: true,
                ..Parts::default()
            },
        );
    }
    want
}

// @spec: reference-builtin.complete reference-builtin.keys reference-builtin.list
#[test]
fn every_builtin_method_has_texts_and_an_english_example() {
    let issues = coverage(&expected_core(), &CORE_TEXTS).unwrap();
    assert!(issues.is_empty(), "{issues:#?}");
}

#[test]
fn builtin_method_examples_type_check() {
    let reg = Registry::new();
    let issues = check_examples(&reg, &CORE_TEXTS).unwrap();
    let shown: Vec<String> = issues
        .iter()
        .map(|i| {
            format!(
                "{} {}: {:?}",
                i.key,
                i.index,
                i.diagnostics
                    .iter()
                    .map(|d| format!("{} {:?}", d.code.as_str(), d.args))
                    .collect::<Vec<_>>()
            )
        })
        .collect();
    assert!(shown.is_empty(), "{shown:#?}");
}

// @spec: reference-example.per-language
#[test]
fn every_reference_describes_builtin_methods_in_its_language() {
    let ja = Reference::new(Lang::Ja);
    let push = ja.method("list", "push").unwrap();
    assert!(push.doc.contains("末尾"));
    assert!(
        !push.examples.is_empty(),
        "falls back to the English examples"
    );
    assert!(
        Reference::new(Lang::En)
            .method("list", "push")
            .unwrap()
            .doc
            .contains("end")
    );
    assert!(ja.method("list", "no_such_method").is_none());
}

// @spec: reference-file.tables reference-file.operator-keys reference-builtin.no-old-names
#[test]
fn a_file_has_its_six_tables_and_an_operator_is_keyed_by_its_types() {
    let texts = ReferenceTexts::new(
        "shop",
        "[operators.\"add(shop::Item, shop::Item)\"]\ndoc = \"Adds.\"\n[operators.\"neg(shop::Item)\"]\ndoc = \"Negates.\"\n[commands.\"shop::price\"]\ndoc = \"x\"\n[types.\"shop::Item\"]\ndoc = \"x\"\n[vars.\"shop::gold\"]\ndoc = \"x\"\n[consts.\"shop::LIMIT\"]\ndoc = \"x\"\n",
        "",
    );
    let mut r = Reference::new(Lang::En);
    r.add_package_texts(texts).unwrap();
    let reg = registry();
    let doc = |rhs| r.operator(&reg, "add", "shop::Item", rhs).map(|d| d.doc);
    assert_eq!(doc(Some("shop::Item")).as_deref(), Some("Adds."));
    assert_eq!(doc(Some("int")), None);
    assert_eq!(
        r.operator(&reg, "neg", "shop::Item", None)
            .map(|d| d.doc)
            .as_deref(),
        Some("Negates.")
    );
    // The table of built-in methods is in the texts of the core
    assert!(r.method("list", "push").is_some());
    let unknown = ReferenceTexts::new("shop", "[things.\"shop::x\"]\ndoc = \"x\"\n", "");
    assert!(matches!(
        Reference::new(Lang::En).add_package_texts(unknown),
        Err(ReferenceError::Syntax { .. })
    ));
    // A name that was replaced is not listed
    assert!(builtin_methods().any(|m| m.ty == "map" && m.name == "contains_key"));
    assert!(!builtin_methods().any(|m| m.ty == "map" && m.name == "has"));
}

#[cfg(feature = "editor")]
// @spec: reference-use.hover
#[test]
fn hover_shows_the_description_and_the_examples_of_the_reference() {
    use crate::tools::editor::{Pos, Workspace};
    let mut reg = registry();
    let mut en = Reference::new(Lang::En);
    en.add_package_texts(texts()).unwrap();
    reg.set_reference(Some(en));
    let mut ws = Workspace::new(reg);
    let src = "use shop\n\nfn worth(item: shop::Item) -> int {\n    return shop::price(item.name) + shop::total([item])\n}\n";
    ws.set_sources(&[crate::Source::core("main", src)]);
    assert!(ws.diagnostics().is_empty(), "{:?}", ws.diagnostics());
    // A command: the description, then the example as a code block
    let hover = ws.hover("main", Pos::new(4, 20)).expect("hover");
    let (doc, example) = (
        hover.find("The price of an item.").expect("doc"),
        hover
            .find("let p = shop::price(\"potion\")")
            .expect("example"),
    );
    assert!(
        doc < example && hover[doc..example].contains("```"),
        "{hover}"
    );
    // A registered type: its description and those of its fields
    let hover = ws.hover("main", Pos::new(3, 22)).expect("hover");
    assert!(
        hover.contains("An item.") && hover.contains("Name."),
        "{hover}"
    );
    // A fn of the package's source
    let hover = ws.hover("main", Pos::new(4, 45)).expect("hover");
    assert!(
        hover.contains("The total.") && hover.contains("let t = shop::total([])"),
        "{hover}"
    );
    let src = "use shop\n\nfn cap() -> int {\n    return shop::LIMIT\n}\n";
    ws.set_sources(&[crate::Source::core("main", src)]);
    let hover = ws.hover("main", Pos::new(4, 20)).expect("hover");
    assert!(
        hover.contains("const LIMIT") && hover.contains("The limit."),
        "{hover}"
    );
}
