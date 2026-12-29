//! Parameters with allowed values (`spec/host/02-registry.md` 2.4).

use yomi_core::{
    Ctx, DiagArg, DiagCode, Diagnostic, Package, PackageReg, Program, Registry, RegistryError,
    Source, Value,
};

struct Quest;
impl Package for Quest {
    const NAME: &'static str = "quest";
    type State = Vec<String>;
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect(
            "quest::mark",
            |ctx: &mut Ctx<Quest>, name: String, n: i64| {
                ctx.state_mut().push(format!("{name} {n}"));
            },
        )
        .param_names(&["name", "n"])
        .allowed_values("name");
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.package::<Quest>().unwrap();
    r.allow_values("quest::mark", "name", &["accepted", "cleared"])
        .unwrap();
    r
}

fn compile(src: &str, reg: &Registry) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(&[Source::core("main", src)], reg, &Default::default())
}

fn script(arg: &str) -> String {
    format!("use quest\nlabel start {{\n    @quest::mark({arg}, 1)\n}}\n")
}

#[test]
fn an_allowed_literal_compiles() {
    let reg = registry();
    assert!(compile(&script("\"accepted\""), &reg).is_ok());
}

// @spec: command-reg.allowed-values
#[test]
fn a_value_not_allowed_is_an_error_with_suggestions() {
    let reg = registry();
    let errs = compile(&script("\"acepted\""), &reg).unwrap_err();
    assert_eq!(errs[0].code, DiagCode::ValueNotAllowed);
    let suggestions = errs[0]
        .args
        .iter()
        .find(|(k, _)| *k == "suggestions")
        .map(|(_, v)| v.clone());
    assert_eq!(
        suggestions,
        Some(DiagArg::List(vec!["accepted".to_string()]))
    );
}

#[test]
fn a_non_literal_is_an_error() {
    let reg = registry();
    let errs = compile(
        "use quest\nlabel start {\n    let n = \"accepted\"\n    @quest::mark(n, 1)\n}\n",
        &reg,
    )
    .unwrap_err();
    assert_eq!(errs[0].code, DiagCode::LiteralRequired);
    let errs = compile(&script("\"acc${1}\""), &reg).unwrap_err();
    assert_eq!(errs[0].code, DiagCode::LiteralRequired);
}

#[test]
fn a_marked_parameter_without_values_allows_nothing() {
    let mut r = Registry::new();
    r.package::<Quest>().unwrap();
    let errs = compile(&script("\"accepted\""), &r).unwrap_err();
    assert_eq!(errs[0].code, DiagCode::ValueNotAllowed);
}

#[test]
fn only_str_parameters_without_defaults_can_be_marked() {
    let mut r = registry();
    assert!(matches!(
        r.allowed_values("quest::mark", "n"),
        Err(RegistryError::InvalidParams(_))
    ));
    assert!(matches!(
        r.allowed_values("quest::nope", "name"),
        Err(RegistryError::UnknownCommand(_))
    ));
    assert!(matches!(
        r.allow_values("quest::mark", "n", &["x"]),
        Err(RegistryError::InvalidParams(_))
    ));
    assert!(matches!(
        r.allow_values("quest::mark", "name", &[""]),
        Err(RegistryError::InvalidParams(_))
    ));
    assert!(matches!(
        r.param_defaults("quest::mark", &[("name", Value::Str("accepted".into()))]),
        Err(RegistryError::InvalidParams(_))
    ));
}

#[cfg(feature = "json")]
// @spec: decls.param-allowed
#[test]
fn declarations_keep_the_allowed_values() {
    let reg = registry();
    let json = reg.export_decls();
    assert!(json.contains("\"allowed\": ["), "{json}");
    let back = Registry::from_decls(&json).unwrap();
    assert_eq!(back.export_decls(), json);
    let mark = back
        .commands()
        .into_iter()
        .find(|c| c.name == "quest::mark")
        .unwrap();
    let values: Vec<&String> = mark.allowed[0].as_ref().unwrap().keys().collect();
    assert_eq!(values, ["accepted", "cleared"]);
    assert_eq!(mark.allowed[1], None);
    assert!(compile(&script("\"cleared\""), &back).is_ok());
    let errs = compile(&script("\"lost\""), &back).unwrap_err();
    assert_eq!(errs[0].code, DiagCode::ValueNotAllowed);
}

struct Tagged;
impl Package for Tagged {
    const NAME: &'static str = "tag";
    type State = ();
    type Persistent = ();
    type Cues = ();
    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.effect(
            "tag::put",
            |_: &mut Ctx<Tagged>, _name: String, _tags: yomi_core::YomiMap<String, i64>| {},
        )
        .param_names(&["name", "tags"])
        .defaults(&[(
            "tags",
            yomi_core::IntoValue::into_value(yomi_core::YomiMap::<String, i64>(Vec::new())),
        )])
        .allowed_values("name")
        .allowed_keys("tags", "name");
    }
}

fn tagged() -> Registry {
    let mut r = Registry::new();
    r.package::<Tagged>().unwrap();
    r.allow_values("tag::put", "name", &["quest", "shop"])
        .unwrap();
    r.allow_keys("tag::put", "tags", "quest", &["region", "level"])
        .unwrap();
    r
}

fn put(args: &str) -> String {
    format!("use tag\nlabel start {{\n    let mut n = 1\n    @tag::put({args})\n}}\n")
}

// @spec: command-reg.allowed-keys
#[test]
fn allowed_keys_depend_on_the_value() {
    let reg = tagged();
    for ok in [
        "\"quest\", map { \"region\": n, \"level\": 2 }",
        "\"quest\"",
        "\"shop\", map {}",
        "\"quest\", tags: map { \"level\": 1 }",
    ] {
        assert!(compile(&put(ok), &reg).is_ok(), "{ok}");
    }
    let errs = compile(&put("\"quest\", map { \"regoin\": 1 }"), &reg).unwrap_err();
    assert_eq!(errs[0].code, DiagCode::KeyNotAllowed);
    assert!(
        errs[0]
            .args
            .contains(&("suggestions", DiagArg::List(vec!["region".to_string()])))
    );
    let errs = compile(&put("\"shop\", map { \"region\": 1 }"), &reg).unwrap_err();
    assert_eq!(errs[0].code, DiagCode::KeyNotAllowed);
}

#[test]
fn keyed_maps_must_be_literals_with_literal_keys() {
    let reg = tagged();
    let errs = compile(
        "use tag\nlabel start {\n    let m = map { \"region\": 1 }\n    @tag::put(\"quest\", m)\n}\n",
        &reg,
    )
    .unwrap_err();
    assert_eq!(errs[0].code, DiagCode::LiteralRequired);
    let errs = compile(&put("\"quest\", map { \"re${n}\": 1 }"), &reg).unwrap_err();
    assert_eq!(errs[0].code, DiagCode::LiteralRequired);
    // A value that is not allowed reports only that
    let errs = compile(&put("\"inn\", map { \"region\": 1 }"), &reg).unwrap_err();
    assert_eq!(
        errs.iter().map(|d| d.code).collect::<Vec<_>>(),
        [DiagCode::ValueNotAllowed]
    );
}

#[test]
fn allowed_keys_are_checked_when_registered() {
    let mut r = tagged();
    let bad = |e: Result<(), RegistryError>| matches!(e, Err(RegistryError::InvalidParams(_)));
    assert!(bad(r.allowed_keys("tag::put", "tags", "name")));
    assert!(bad(r.allowed_keys("tag::put", "name", "name")));
    assert!(bad(r.allow_keys("tag::put", "tags", "inn", &["a"])));
    assert!(bad(r.allow_keys("tag::put", "tags", "quest", &[""])));
    assert!(bad(r.allow_keys("tag::put", "name", "quest", &["a"])));
    let mut q = registry();
    assert!(bad(q.allowed_keys("quest::mark", "n", "name")));
}

#[cfg(feature = "json")]
// @spec: decls.param-allowed-keys
#[test]
fn declarations_keep_the_allowed_keys() {
    let reg = tagged();
    let json = reg.export_decls();
    assert!(json.contains("\"allowed_keys\": {"), "{json}");
    let back = Registry::from_decls(&json).unwrap();
    assert_eq!(back.export_decls(), json);
    let put_decl = back
        .commands()
        .into_iter()
        .find(|c| c.name == "tag::put")
        .unwrap();
    let marked = put_decl.allowed_keys[1].clone().unwrap();
    assert_eq!(marked.by, 0);
    assert_eq!(
        marked.keys["quest"].keys().collect::<Vec<_>>(),
        ["level", "region"]
    );
    assert!(!marked.keys.contains_key("shop"));
    let errs = compile(&put("\"quest\", map { \"zone\": 1 }"), &back).unwrap_err();
    assert_eq!(errs[0].code, DiagCode::KeyNotAllowed);
}

#[cfg(feature = "json")]
// @spec: decls.param-allowed-docs
#[test]
fn descriptions_of_values_and_keys_are_kept_in_declarations() {
    let mut reg = tagged();
    reg.value_doc("tag::put", "name", "quest", "クエストの印")
        .unwrap();
    reg.value_doc("tag::put", "name", "quest", "クエストの**印**")
        .unwrap();
    reg.key_doc("tag::put", "tags", "quest", "region", "地域")
        .unwrap();
    let bad = |e: Result<(), RegistryError>| matches!(e, Err(RegistryError::InvalidParams(_)));
    assert!(bad(reg.value_doc("tag::put", "name", "inn", "x")));
    assert!(bad(reg.key_doc("tag::put", "tags", "shop", "region", "x")));
    assert!(bad(reg.key_doc("tag::put", "tags", "quest", "zone", "x")));
    let json = reg.export_decls();
    assert!(json.contains("\"allowed_docs\": {"), "{json}");
    assert!(json.contains("\"docs\": {"), "{json}");
    let back = Registry::from_decls(&json).unwrap();
    assert_eq!(back.export_decls(), json);
    let put_decl = back
        .commands()
        .into_iter()
        .find(|c| c.name == "tag::put")
        .unwrap();
    let values = put_decl.allowed[0].as_ref().unwrap();
    assert_eq!(values["quest"].as_deref(), Some("クエストの**印**"));
    assert_eq!(values["shop"], None);
    let keys = &put_decl.allowed_keys[1].as_ref().unwrap().keys["quest"];
    assert_eq!(keys["region"].as_deref(), Some("地域"));
    assert_eq!(keys["level"], None);
}
