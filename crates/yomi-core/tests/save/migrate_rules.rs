//! The rules of save migration (`spec/language/14-migrate.md`) that the other tests of `migrate` do not check.

use crate::util::{self, *};
use yomi_core::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Quote], |_| {})
}

fn fnv(body: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in body.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn frozen(version: u32, body: &str) -> String {
    format!("schema {version} hash \"{}\"\n{body}", fnv(body))
}

const BODY: &str = "label start {\n  one #a\n  two\n}\n";

/// Compiles the script `main` (and the core module `story::ch1`, if given) with the migrations and the frozen schemas.
fn compile(
    src: &str,
    chapter: Option<&str>,
    migrate: &str,
    schemas: &[(u32, &str)],
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let mut opts = CompileOptions::default()
        .module_kind("main", SourceKind::Script)
        .migrations(migrate);
    for (version, body) in schemas {
        opts = opts.frozen_schema(
            &format!("schema/v{version}.schema.yomi"),
            &frozen(*version, body),
        );
    }
    let main = format!("{src}{BODY}");
    let mut modules = vec![("main", main.as_str())];
    if let Some(c) = chapter {
        modules.push(("story::ch1", c));
    }
    compile_modules_with_options(&modules, &registry(), &opts)
}

fn error_codes_of(r: Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>>) -> Vec<DiagCode> {
    match r {
        Ok((_, w)) => panic!("no error ({w:?})"),
        Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code)
            .collect(),
    }
}

/// The save made at the first stop of the script.
fn saved(src: &str) -> Vec<u8> {
    let reg = registry();
    let prog = util::compile_ok(&format!("{src}{BODY}"), &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.save().unwrap()
}

const OLD: &str = "struct Item { id: str }\nsave var bag: list<Item> = [Item { id: \"a\" }, Item { id: \"b\" }]\nsave var best: Option<int> = Some(2)\nsave var name: str = \"n\"\nsave var pair: (int, str) = (1, \"x\")\nsave var tally: map<str, int> = map { \"k\": 3 }\n";

const OLD_SCHEMA: &str = "\nmodule main {\n    struct Item { id: str }\n    save var bag: list<main::Item>\n    save var best: Option<int>\n    save var name: str\n    save var pair: (int, str)\n    save var tally: map<str, int>\n}\n";

const NEW: &str = "struct Item { id: str, count: int }\nenum Tag { Empty, Named(str) }\nsave var bag: list<Item> = []\nsave var best: Option<float> = None\nsave var tag: Tag = Tag::Empty\nsave var pair: (str, int) = (\"\", 0)\nsave var tally: map<str, float> = map {}\n";

// @spec: migrate.lambda.allowed migrate.lambda.names migrate.types migrate.stmt.lines migrate.module
#[test]
fn convert_lambdas_build_values_of_every_kind_of_type() {
    let migrate = "migrate 2 {
    convert v1::main::bag: list<v1::main::Item> -> list<main::Item> =
        |xs| xs.map(|x: v1::main::Item| main::Item { id: x.id, count: xs.len() + 1 })
    convert v1::main::best: Option<int> -> main::best: Option<float> = |b| b.map(|n| to_float(n) / 2.0)
    convert v1::main::name: str -> main::tag: main::Tag = |s| if s == \"\" { main::Tag::Empty } else { main::Tag::Named(s + \"!\") }
    convert v1::main::pair: (int, str) -> main::pair: (str, int) = |p| (p.1, p.0 * 10)
    convert v1::main::tally: map<str, int> -> main::tally: map<str, float> = |m| map { \"size\": to_float(m.len()) }
}
";
    let (prog, warnings) =
        compile(NEW, None, migrate, &[(1, OLD_SCHEMA)]).unwrap_or_else(|d| panic!("{d:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let reg = registry();
    let (vm, report) = Vm::load(&prog, &reg, VmConfig::default(), &saved(OLD)).unwrap();
    assert_eq!(report.to_schema_version, 2);
    let shown = |name: &str| format!("{:?}", var(&vm, name));
    assert_eq!(
        shown("bag").matches("Int(3)").count(),
        2,
        "{}",
        shown("bag")
    );
    assert_eq!(shown("best"), "Option(Some(Float(1.0)))");
    assert!(
        shown("tag").contains("variant: \"Named\", args: [Str(\"n!\")]"),
        "{}",
        shown("tag")
    );
    assert_eq!(shown("pair"), "Tuple([Str(\"x\"), Int(10)])");
    assert_eq!(shown("tally"), "Map([(Str(\"size\"), Float(1.0))])");

    // The names in the body are of the new side: an `Item` there has the new field
    let old_shape = "migrate 2 {
    convert v1::main::bag: list<v1::main::Item> -> list<main::Item> = |xs| xs.map(|x| main::Item { id: x.id })
}
";
    let codes = error_codes_of(compile(NEW, None, old_shape, &[(1, OLD_SCHEMA)]));
    assert!(codes.contains(&DiagCode::MissingField), "{codes:?}");
}

const V1_BODY: &str = "\nmodule main {\n    struct Item { id: str }\n    save var gold: int\n    save var hp: int\n}\n\nmodule story::ch1 {\n    save var seen: bool\n}\n";
const V2_BODY: &str = "\nmodule main {\n    struct Item { id: str }\n    save var coins: int\n    save var hp: int\n}\n\nmodule story::ch1 {\n    save var seen: bool\n}\n";
const V3: &str = "struct Item { id: str }\nsave var coins: int = 0\nsave var health: int = 0\n";
const CHAPTER: &str = "pub save var met: bool = false\n";

fn three_versions(
    migrate2: &str,
    migrate3: &str,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let migrate = format!("migrate 2 {{\n{migrate2}}}\nmigrate 3 {{\n{migrate3}}}\n");
    compile(V3, Some(CHAPTER), &migrate, &[(1, V1_BODY), (2, V2_BODY)])
}

const M2: &str = "    rename v1::main::gold -> v2::main::coins\n";
const M3: &str =
    "    rename v2::main::hp -> main::health\n    rename v2::story::ch1::seen -> story::ch1::met\n";

// @spec: migrate.names.version-namespace migrate.names.bare-is-current migrate.names.allowed-prefixes migrate.variable-paths migrate.sides migrate.frozen-schema
#[test]
fn names_are_read_in_the_schema_of_their_side() {
    let (prog, warnings) = three_versions(M2, M3).unwrap_or_else(|d| panic!("{d:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(prog.schema_version(), 3);

    for (m2, m3) in [
        // The new side of a released version is its frozen schema, not the script
        ("    rename v1::main::gold -> main::coins\n", M3),
        // The old side of `migrate 3` is version 2 only
        (M2, "    rename v1::main::hp -> main::health\n"),
        (M2, "    rename main::hp -> main::health\n"),
        // The newest version has no namespace of its own
        (M2, "    rename v2::main::hp -> v3::main::health\n"),
        // A variable is named with the path of its module
        (M2, "    rename v2::hp -> main::health\n"),
        (M2, "    rename v2::main::hp -> health\n"),
    ] {
        let codes = error_codes_of(three_versions(m2, m3));
        assert!(
            codes.contains(&DiagCode::UnknownSchemaName),
            "{m2}{m3}: {codes:?}"
        );
    }
}

// @spec: migrate.file.no-other-items migrate.stmt.only-here
#[test]
fn the_words_of_migrations_are_ordinary_names_elsewhere() {
    for item in [
        "label start {\n}\n",
        "save var hp: int = 1\n",
        "struct Item { id: str }\n",
        "fn f() {}\n",
    ] {
        let migrate = format!("migrate 2 {{\n}}\n{item}");
        let codes = error_codes_of(compile(NEW, None, &migrate, &[(1, OLD_SCHEMA)]));
        assert!(
            codes.contains(&DiagCode::UnexpectedToken),
            "{item}: {codes:?}"
        );
    }
    let src = "save var migrate: int = 1\nsave var rename: int = 2\nsave var convert: int = 3\nsave var drop: int = 4\nsave var min_save_version: int = 5\nfn total() -> int {\n    migrate + rename + convert + drop + min_save_version\n}\nlabel start {\n  ${total()}\n}\n";
    let reg = registry();
    let prog = util::compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(util::run_all(&mut vm, 5), ["15", "<end>"]);
}

// @spec: migrate.version.migrate-required
#[test]
fn an_empty_block_can_be_written_on_one_line() {
    for block in [
        "migrate 2 {}",
        "migrate 2 { }  // nothing to do",
        "migrate 2 {\n}",
    ] {
        let migrate =
            format!("{block}\nmigrate 3 {{\n    rename v2::main::gold -> main::coins\n}}\n");
        let v2 = "\nmodule main {\n    save var gold: int\n}\n";
        let new = "save var coins: int = 0\n";
        let (prog, warnings) = compile(new, None, &migrate, &[(1, v2), (2, v2)])
            .unwrap_or_else(|d| panic!("{block}: {d:?}"));
        assert!(warnings.is_empty(), "{block}: {warnings:?}");
        assert_eq!(prog.schema_version(), 3, "{block}");
    }
    // Statements go on lines of their own
    let codes = error_codes_of(compile(
        NEW,
        None,
        "migrate 2 { drop v1::main::name }\n",
        &[(1, OLD_SCHEMA)],
    ));
    assert!(codes.contains(&DiagCode::UnexpectedToken), "{codes:?}");
}

// @spec: migrate.diag.schema-syntax
#[test]
fn a_syntax_error_in_a_frozen_schema_is_an_ordinary_syntax_diagnostic() {
    let broken = "\nmodule main {\n    save var hp int\n}\n";
    let r = compile(
        "save var hp: int = 1\n",
        None,
        "migrate 2 {\n}\n",
        &[(1, broken)],
    );
    let d = r.err().unwrap();
    let hit = d.iter().find(|d| d.code == DiagCode::UnexpectedToken);
    assert!(hit.is_some(), "{d:?}");
}

// @spec: migrate.warn.added-removed
#[test]
fn added_and_removed_variables_need_no_statement() {
    let old = "save var gone: int = 5\nsave var hp: int = 7\n";
    let schema = "\nmodule main {\n    save var gone: int\n    save var hp: int\n}\n";
    let new = "save var hp: int = 0\nsave var fresh: int = 9\n";
    let (prog, warnings) =
        compile(new, None, "migrate 2 {\n}\n", &[(1, schema)]).unwrap_or_else(|d| panic!("{d:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let reg = registry();
    let (vm, _) = Vm::load(&prog, &reg, VmConfig::default(), &saved(old)).unwrap();
    assert_eq!(var(&vm, "hp"), Value::Int(7));
    assert_eq!(var(&vm, "fresh"), Value::Int(9));
}

// @spec: migrate.convert-type.runtime-error
#[test]
fn a_local_value_that_cannot_be_converted_sends_the_position_to_the_start_of_the_label() {
    let script = |field: &str, init: &str| {
        format!(
            "struct Box {{ v: int{field} }}\nlabel start {{\n  let held = Box {{ v: 0{init} }}\n  one #a\n  ${{held.v}} #b\n}}\n"
        )
    };
    let reg = registry();
    let old = util::compile_ok(&script("", ""), &reg);
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();

    let schema = "\nmodule main {\n    struct Box { v: int }\n}\n";
    let opts = CompileOptions::default()
        .module_kind("main", SourceKind::Script)
        .migrations(
            "migrate 2 {\n    convert type v1::main::Box -> main::Box = |b| main::Box { v: 10 / b.v, n: 1 }\n}\n",
        )
        .frozen_schema("schema/v1.schema.yomi", &frozen(1, schema));
    let src = script(", n: int", ", n: 0");
    let (new, _) = compile_modules_with_options(&[("main", &src)], &reg, &opts)
        .unwrap_or_else(|d| panic!("{d:?}"));
    let cfg = VmConfig::default().load_policy(LoadPolicy::Lenient);
    let (mut vm, report) = Vm::load(&new, &reg, cfg, &bytes).unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::LabelStart);
    assert_eq!(util::run_all(&mut vm, 5)[0], "one");
}
