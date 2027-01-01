//! Tests of the statements about types in `migrate` blocks (`convert type`, and `rename` and `drop` of fields and
//! variants).

use crate::util::{self, *};
use yomi_core::CompileOptions;
use yomi_core::Program;
use yomi_core::Sugar;
use yomi_core::*;
use yomi_core::{DiagCode, Diagnostic, Severity};

fn registry() -> Registry {
    ui_registry(&[Sugar::Choice], |_| {})
}

fn fnv(body: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in body.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

const OLD: &str = "struct Item { id: str, count: int }\nenum Mood { Happy, Sad(int) }";

const OLD_SCHEMA: &str = "\nmodule main {\n    struct Item { id: str, count: int }\n    enum Mood { Happy, Sad(int) }\n    save var bag: list<main::Item>\n    save var mood: main::Mood\n}\n";

fn script(decls: &str, item: &str, sad: &str) -> String {
    format!(
        "{decls}\nsave var bag: list<Item> = []\nsave var mood: Mood = Mood::Happy\nlabel start {{\n  let held = {item}\n  bag.push(held)\n  mood = {sad}\n  一 #a\n  ${{bag}} ${{held}} ${{mood}} #b\n}}\n"
    )
}

fn old_script() -> String {
    script(OLD, "Item { id: \"b\", count: 2 }", "Mood::Sad(3)")
}

fn compile(migrate: &str, src: &str) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let frozen = format!("schema 1 hash \"{}\"\n{OLD_SCHEMA}", fnv(OLD_SCHEMA));
    let opts = CompileOptions::default()
        .module_kind("main", yomi_core::SourceKind::Script)
        .migrations(migrate)
        .frozen_schema("schema/v1.schema.yomi", &frozen);
    compile_modules_with_options(&[("main", src)], &registry(), &opts)
}

fn codes(d: &[Diagnostic]) -> Vec<DiagCode> {
    d.iter().map(|d| d.code).collect()
}

fn saved() -> Vec<u8> {
    let reg = registry();
    let prog = util::compile_ok(&old_script(), &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.save().unwrap()
}

/// Loads the save made by the old script and runs to the end. Returns the output and the report.
fn load(migrate: &str, src: &str) -> (Vec<String>, LoadReport) {
    let reg = registry();
    let (prog, warnings) = compile(migrate, src).unwrap_or_else(|d| panic!("{d:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let (mut vm, report) = Vm::load(&prog, &reg, VmConfig::default(), &saved()).unwrap();
    (util::run_all(&mut vm, 50), report)
}

// @spec: migrate.convert-type.lambda
#[test]
fn convert_type_converts_values_in_variables_and_local_variables() {
    let new = script(
        "struct Item { id: str, amount: int }\nenum Mood { Happy, Sad(int) }",
        "Item { id: \"b\", amount: 2 }",
        "Mood::Sad(3)",
    );
    let (out, report) = load(
        "migrate 2 {\n    convert type v1::main::Item -> main::Item = |it| main::Item { id: it.id, amount: it.count * 10 }\n}\n",
        &new,
    );
    assert!(report.type_changed_vars.is_empty() && report.type_changed_locals.is_empty());
    assert_eq!(report.resolved_by, ResolvedBy::Id);
    assert_eq!(
        out[0],
        "[Item { id: b, amount: 20 }] Item { id: b, amount: 20 } Mood::Sad(3)"
    );
}

#[test]
fn a_save_made_after_a_migration_is_not_migrated_again() {
    let new = script(
        "struct Item { id: str, amount: int }\nenum Mood { Happy, Sad(int) }",
        "Item { id: \"b\", amount: 2 }",
        "Mood::Sad(3)",
    );
    let migrate = "migrate 2 {\n    convert type v1::main::Item -> main::Item = |it| main::Item { id: it.id, amount: it.count * 10 }\n}\n";
    let reg = registry();
    let (prog, _) = compile(migrate, &new).unwrap_or_else(|d| panic!("{d:?}"));
    let (vm, report) = Vm::load(&prog, &reg, VmConfig::default(), &saved()).unwrap();
    assert_eq!(
        (report.from_schema_version, report.to_schema_version),
        (1, 2)
    );
    let again = vm.save().unwrap();
    let (mut vm, report) = Vm::load(&prog, &reg, VmConfig::default(), &again).unwrap();
    assert_eq!(
        (report.from_schema_version, report.to_schema_version),
        (2, 2)
    );
    assert!(report.migrated_vars.is_empty() && report.type_changed_locals.is_empty());
    assert_eq!(report.resolved_by, ResolvedBy::Id);
    assert_eq!(
        util::run_all(&mut vm, 50)[0],
        "[Item { id: b, amount: 20 }] Item { id: b, amount: 20 } Mood::Sad(3)"
    );
}

// @spec: migrate.rename-field
#[test]
fn renamed_fields_and_variants_take_their_new_names() {
    let new = script(
        "struct Item { id: str, qty: int }\nenum Mood { Happy, Down(int) }",
        "Item { id: \"b\", qty: 2 }",
        "Mood::Down(3)",
    );
    let (out, report) = load(
        "migrate 2 {\n    rename v1::main::Item.count -> main::Item.qty\n    rename v1::main::Mood::Sad -> main::Mood::Down\n}\n",
        &new,
    );
    assert!(report.type_changed_vars.is_empty() && report.type_changed_locals.is_empty());
    assert_eq!(
        out[0],
        "[Item { id: b, qty: 2 }] Item { id: b, qty: 2 } Mood::Down(3)"
    );
}

// @spec: migrate.drop-field
#[test]
fn dropped_fields_are_left_out() {
    let new = script(
        "struct Item { id: str }\nenum Mood { Happy, Sad(int) }",
        "Item { id: \"b\" }",
        "Mood::Sad(3)",
    );
    let (out, report) = load("migrate 2 {\n    drop v1::main::Item.count\n}\n", &new);
    assert!(report.type_changed_vars.is_empty() && report.type_changed_locals.is_empty());
    assert_eq!(out[0], "[Item { id: b }] Item { id: b } Mood::Sad(3)");
}

// @spec: migrate.warn.type-changed
#[test]
fn type_changes_without_statements_are_warned() {
    let new = script(
        "struct Item { id: str, qty: int }\nenum Mood { Happy, Sad(int) }",
        "Item { id: \"b\", qty: 2 }",
        "Mood::Sad(3)",
    );
    let (_, warnings) = compile("migrate 2 {\n}\n", &new).unwrap();
    assert_eq!(codes(&warnings), [DiagCode::UnhandledTypeChange]);
    assert_eq!(warnings[0].severity, Severity::Warning);
}

// @spec: migrate.convert-type.exclusive
#[test]
fn wrong_statements_about_types_are_errors() {
    let items = |decls: &str| script(decls, "Item { id: \"b\", count: 2 }", "Mood::Sad(3)");
    let cases: &[(&str, &str, DiagCode)] = &[
        (
            "struct Item { id: str, count: str }\nenum Mood { Happy, Sad(int) }",
            "drop v1::main::Item.count",
            DiagCode::MissingFieldDefault,
        ),
        (
            "struct Item { id: str, count: str }\nenum Mood { Happy, Sad(int) }",
            "rename v1::main::Item.count -> main::Item.count",
            DiagCode::RenameTypeMismatch,
        ),
        (
            OLD,
            "rename v1::main::Item.nope -> main::Item.count",
            DiagCode::UnknownSchemaName,
        ),
        (
            OLD,
            "convert type v1::main::Item -> main::Item = |it| main::Item { id: it.id, count: it.count }\n    rename v1::main::Item.count -> main::Item.count",
            DiagCode::DuplicateMigrateTarget,
        ),
    ];
    for (decls, stmt, code) in cases {
        let migrate = format!("migrate 2 {{\n    {stmt}\n}}\n");
        let found = compile(&migrate, &items(decls)).map(|(_, w)| w);
        let errors = match found {
            Err(d) => d,
            Ok(w) => panic!("{stmt}: no error ({w:?})"),
        };
        assert!(codes(&errors).contains(code), "{stmt}: {errors:?}");
    }
}

const GENERIC_SCHEMA: &str = "\nmodule main {\n    struct Box<T> { v: T }\n    enum Tree { Leaf, Node(list<main::Tree>) }\n    save var a: main::Box<int>\n    save var b: main::Box<str>\n    save var t: main::Tree\n}\n";

const GENERIC_OLD: &str = "struct Box<T> { v: T }\nenum Tree { Leaf, Node(list<Tree>) }\nsave var a: Box<int> = Box { v: 1 }\nsave var b: Box<str> = Box { v: \"x\" }\nsave var t: Tree = Tree::Leaf\nlabel start {\n  一 #a\n  ${a.v} ${a.n} ${b.v} ${b.n} #b\n}\n";

const GENERIC_NEW: &str = "struct Box<T> { v: T, n: int }\nenum Tree { Leaf, Node(list<Tree>) }\nsave var a: Box<int> = Box { v: 0, n: 0 }\nsave var b: Box<str> = Box { v: \"\", n: 0 }\nsave var t: Tree = Tree::Leaf\nlabel start {\n  一 #a\n  ${a.v} ${a.n} ${b.v} ${b.n} #b\n}\n";

fn compile_generic(migrate: &str) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let frozen = format!(
        "schema 1 hash \"{}\"\n{GENERIC_SCHEMA}",
        fnv(GENERIC_SCHEMA)
    );
    let opts = CompileOptions::default()
        .module_kind("main", yomi_core::SourceKind::Script)
        .migrations(migrate)
        .frozen_schema("schema/v1.schema.yomi", &frozen);
    compile_modules_with_options(&[("main", GENERIC_NEW)], &registry(), &opts)
}

// @spec: migrate.convert-type.generic
#[test]
fn convert_type_of_a_generic_type_converts_values_of_its_type_arguments_only() {
    let reg = registry();
    let old = util::compile_ok(
        &GENERIC_OLD.replace(" ${a.n}", "").replace(" ${b.n}", ""),
        &reg,
    );
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let (new, _) = compile_generic(
        "migrate 2 {\n    convert type v1::main::Box<int> -> main::Box<int> = |x| main::Box { v: x.v, n: 1 }\n    convert type v1::main::Box<str> -> main::Box<str> = |x| main::Box { v: x.v, n: 2 }\n}\n",
    )
    .unwrap_or_else(|d| panic!("{d:?}"));
    let (mut vm, report) = Vm::load(&new, &reg, VmConfig::default(), &bytes).unwrap();
    assert!(report.type_changed_vars.is_empty(), "{report:?}");
    assert_eq!(util::run_all(&mut vm, 50), ["1 1 x 2", "<end>"]);
}

// @spec: migrate.convert-type.recursive
#[test]
fn convert_type_needs_type_arguments_and_a_type_that_does_not_hold_itself() {
    let cases: &[(&str, DiagCode)] = &[
        (
            "convert type v1::main::Box -> main::Box<int> = |x| main::Box { v: 0, n: 0 }",
            DiagCode::ConvertTypeNeedsArgs,
        ),
        (
            "convert type v1::main::Tree -> main::Tree = |x| main::Tree::Leaf",
            DiagCode::ConvertTypeRecursive,
        ),
    ];
    for (stmt, code) in cases {
        let errors = compile_generic(&format!("migrate 2 {{\n    {stmt}\n}}\n"))
            .err()
            .unwrap_or_else(|| panic!("{stmt}: no error"));
        assert!(codes(&errors).contains(code), "{stmt}: {errors:?}");
    }
}

#[test]
fn convert_type_of_a_generic_type_converts_local_variables_by_their_saved_types() {
    let reg = registry();
    let body = |line: &str| {
        format!(
            "struct Box<T> {{ v: T{} }}\nenum Tree {{ Leaf, Node(list<Tree>) }}\nsave var a: Box<int> = Box {{ v: 1{} }}\nsave var b: Box<str> = Box {{ v: \"x\"{} }}\nsave var t: Tree = Tree::Leaf\nlabel start {{\n  let held = Box {{ v: \"h\"{} }}\n  let num = Box {{ v: 5{} }}\n  一 #a\n  {line} #b\n}}\n",
            if line.contains(".n") { ", n: int" } else { "" },
            if line.contains(".n") { ", n: 0" } else { "" },
            if line.contains(".n") { ", n: 0" } else { "" },
            if line.contains(".n") { ", n: 0" } else { "" },
            if line.contains(".n") { ", n: 0" } else { "" },
        )
    };
    let old = util::compile_ok(&body("${held.v} ${num.v}"), &reg);
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let frozen = format!(
        "schema 1 hash \"{}\"\n{GENERIC_SCHEMA}",
        fnv(GENERIC_SCHEMA)
    );
    let opts = CompileOptions::default()
        .module_kind("main", yomi_core::SourceKind::Script)
        .migrations(
            "migrate 2 {\n    convert type v1::main::Box<int> -> main::Box<int> = |x| main::Box { v: x.v, n: 1 }\n    convert type v1::main::Box<str> -> main::Box<str> = |x| main::Box { v: x.v, n: 2 }\n}\n",
        )
        .frozen_schema("schema/v1.schema.yomi", &frozen);
    let src = body("${held.v} ${held.n} ${num.v} ${num.n}");
    let (new, _) = compile_modules_with_options(&[("main", &src)], &reg, &opts)
        .unwrap_or_else(|d| panic!("{d:?}"));
    let (mut vm, report) = Vm::load(&new, &reg, VmConfig::default(), &bytes).unwrap();
    assert!(report.type_changed_locals.is_empty(), "{report:?}");
    assert_eq!(report.resolved_by, ResolvedBy::Id);
    assert_eq!(util::run_all(&mut vm, 50), ["h 2 5 1", "<end>"]);
}

#[test]
fn convert_type_finds_the_values_inside_every_kind_of_value() {
    let vars = [
        ("map<int, main::Box<int>>", "map { 7: INT }"),
        ("map<int, main::Box<str>>", "map { 7: STR }"),
        ("Option<main::Box<int>>", "Some(INT)"),
        ("Result<main::Box<int>, main::Box<str>>", "Ok(INT)"),
        ("Result<main::Box<int>, main::Box<str>>", "Err(STR)"),
        (
            "(int, main::Box<str>, list<main::Box<int>>)",
            "(3, STR, [INT, INT])",
        ),
        ("main::Bag<int>", "Bag { first: INT, rest: [INT] }"),
        ("main::Slot", "Slot::One(INT)"),
        ("main::Slot", "Slot::Two { a: 1, b: STR }"),
        ("main::Slot", "Slot::Empty"),
        (
            "Option<main::Bag<str>>",
            "Some(Bag { first: STR, rest: [] })",
        ),
    ];
    let types = |field: &str| {
        format!(
            "struct Box<T> {{ v: T{field} }}\nstruct Bag<T> {{ first: Box<T>, rest: list<Box<T>> }}\nenum Slot {{ Empty, One(Box<int>), Two {{ a: int, b: Box<str> }} }}\n"
        )
    };
    let body = |new: bool| {
        let (field, int, text) = if new {
            (", n: int", "Box { v: 0, n: 0 }", "Box { v: \"\", n: 0 }")
        } else {
            ("", "Box { v: 5 }", "Box { v: \"x\" }")
        };
        let mut src = types(field);
        for (i, (ty, init)) in vars.iter().enumerate() {
            let init = init.replace("INT", int).replace("STR", text);
            src += &format!("save var v{i}: {} = {init}\n", ty.replace("main::", ""));
        }
        let shown: Vec<String> = (0..vars.len()).map(|i| format!("${{v{i}}}")).collect();
        src + &format!("label start {{\n  一 #a\n  {} #b\n}}\n", shown.join("|"))
    };
    let mut schema = String::from(
        "\nmodule main {\n    struct Box<T> { v: T }\n    struct Bag<T> { first: main::Box<T>, rest: list<main::Box<T>> }\n    enum Slot { Empty, One(main::Box<int>), Two { a: int, b: main::Box<str> } }\n",
    );
    for (i, (ty, _)) in vars.iter().enumerate() {
        schema += &format!("    save var v{i}: {ty}\n");
    }
    schema += "}\n";

    let reg = registry();
    let old = util::compile_ok(&body(false), &reg);
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let opts = CompileOptions::default()
        .module_kind("main", yomi_core::SourceKind::Script)
        .migrations(
            "migrate 2 {\n    convert type v1::main::Box<int> -> main::Box<int> = |x| main::Box { v: x.v, n: 1 }\n    convert type v1::main::Box<str> -> main::Box<str> = |x| main::Box { v: x.v, n: 2 }\n}\n",
        )
        .frozen_schema(
            "schema/v1.schema.yomi",
            &format!("schema 1 hash \"{}\"\n{schema}", fnv(&schema)),
        );
    let (new, warnings) = compile_modules_with_options(&[("main", &body(true))], &reg, &opts)
        .unwrap_or_else(|d| panic!("{d:?}"));
    assert!(warnings.is_empty(), "{warnings:?}");
    let (mut vm, report) = Vm::load(&new, &reg, VmConfig::default(), &bytes).unwrap();
    assert!(report.type_changed_vars.is_empty(), "{report:?}");
    let shown = util::run_all(&mut vm, 50).remove(0);
    let (int, text) = ("Box { v: 5, n: 1 }", "Box { v: x, n: 2 }");
    let want = [
        "map { 7: INT }",
        "map { 7: STR }",
        "Some(INT)",
        "Ok(INT)",
        "Err(STR)",
        "(3, STR, [INT, INT])",
        "Bag { first: INT, rest: [INT] }",
        "Slot::One(INT)",
        "Slot::Two { a: 1, b: STR }",
        "Slot::Empty",
        "Some(Bag { first: STR, rest: [] })",
    ]
    .map(|w| w.replace("INT", int).replace("STR", text));
    assert_eq!(shown.split('|').collect::<Vec<_>>(), want);
}

// @spec: migrate.convert-type.lambda migrate.independent
#[test]
fn values_of_a_type_are_converted_by_each_version_in_order() {
    let middle = "\nmodule main {\n    struct Item { id: str, amount: int }\n    enum Mood { Calm, Low(int) }\n    save var bag: list<main::Item>\n    save var mood: main::Mood\n}\n";
    let schema = |n: u32, body: &str| format!("schema {n} hash \"{}\"\n{body}", fnv(body));
    let migrate = "migrate 2 {
    convert type v1::main::Item -> v2::main::Item = |it| v2::main::Item { id: it.id, amount: it.count * 10 }
    convert type v1::main::Mood -> v2::main::Mood = |m| match m { v1::main::Mood::Sad(n) => v2::main::Mood::Low(n + 1), _ => v2::main::Mood::Calm }
}
migrate 3 {
    convert type v2::main::Item -> main::Item = |it| main::Item { id: it.id, total: it.amount + 1 }
    convert type v2::main::Mood -> main::Mood = |m| match m { v2::main::Mood::Low(n) => main::Mood::Bad(n * 2), _ => main::Mood::Good }
}
";
    let new = script(
        "struct Item { id: str, total: int }\nenum Mood { Good, Bad(int) }",
        "Item { id: \"b\", total: 2 }",
        "Mood::Bad(0)",
    )
    .replace("Mood::Happy", "Mood::Good");
    let opts = CompileOptions::default()
        .module_kind("main", yomi_core::SourceKind::Script)
        .migrations(migrate)
        .frozen_schema("schema/v1.schema.yomi", &schema(1, OLD_SCHEMA))
        .frozen_schema("schema/v2.schema.yomi", &schema(2, middle));
    let reg = registry();
    let (prog, _) = compile_modules_with_options(&[("main", &new)], &reg, &opts)
        .unwrap_or_else(|d| panic!("{d:?}"));
    let (mut vm, report) = Vm::load(&prog, &reg, VmConfig::default(), &saved()).unwrap();
    assert!(report.changed_types.is_empty(), "{report:?}");
    let want = "[Item { id: b, total: 21 }] Item { id: b, total: 21 } Mood::Bad(8)";
    assert_eq!(util::run_all(&mut vm, 50)[0], want);
    let back = Program::from_bytes(&prog.to_bytes(&reg).unwrap(), &reg).unwrap();
    let (mut vm, _) = Vm::load(&back, &reg, VmConfig::default(), &saved()).unwrap();
    assert_eq!(util::run_all(&mut vm, 50)[0], want);
}
