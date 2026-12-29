//! Rules of loading (`spec/host/04-save/06-load.md`) that the other tests of saves do not check.

use crate::common::reseal;
use crate::util::{self, *};
use yomi_core::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Quote], |r| {
        r.stop::<(), i64>("game::ask").unwrap();
    })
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

const V1: &str = "save var hp: int = 7\nlabel start {\n  one #a\n  two\n}\n";
const V1_SCHEMA: &str = "\nmodule main {\n    save var hp: int\n}\n";
const V2: &str = "save var hp: float = 0.0\nlabel start {\n  one #a\n  two\n}\n";

fn v2(migrations: &str) -> Program {
    let opts = CompileOptions::default()
        .module_kind("main", SourceKind::Script)
        .migrations(migrations)
        .frozen_schema("schema/v1.schema.yomi", &frozen(1, V1_SCHEMA));
    compile_modules_with_options(&[("main", V2)], &registry(), &opts)
        .unwrap_or_else(|d| panic!("{d:?}"))
        .0
}

const CONVERT: &str =
    "migrate 2 {\n    convert v1::main::hp: int -> main::hp: float = |v| to_float(v)\n}\n";

/// The save made at the first stop.
fn saved(prog: &Program) -> Vec<u8> {
    let reg = registry();
    let mut vm = Vm::new(prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.save().unwrap()
}

// @spec: load.schema.policy-independent
#[test]
fn saves_outside_the_supported_versions_are_refused_under_both_policies() {
    let reg = registry();
    let v1 = util::compile_ok(V1, &reg);
    let too_old = v2(&format!("min_save_version 2\n{CONVERT}"));
    let newer = saved(&v2(CONVERT));
    for policy in [LoadPolicy::Strict, LoadPolicy::Lenient] {
        let cfg = VmConfig::default().load_policy(policy);
        let e = Vm::load(&too_old, &reg, cfg.clone(), &saved(&v1)).unwrap_err();
        assert_eq!(
            e.kind,
            LoadErrorKind::SaveVersionUnsupported {
                saved: 1,
                min: 2,
                package: None
            }
        );
        let e = Vm::load(&v1, &reg, cfg, &newer).unwrap_err();
        assert_eq!(
            e.kind,
            LoadErrorKind::SaveFromNewerVersion {
                saved: 2,
                current: 1,
                package: None
            }
        );
    }
}

// @spec: load.resave-schema
#[test]
fn a_save_made_after_a_migrating_load_has_the_current_schema() {
    let reg = registry();
    let old = saved(&util::compile_ok(V1, &reg));
    let before = old.clone();
    let new = v2(CONVERT);
    let (vm, report) = Vm::load(&new, &reg, VmConfig::default(), &old).unwrap();
    assert_eq!(
        (report.from_schema_version, report.to_schema_version),
        (1, 2)
    );
    assert_eq!(old, before);
    let again = vm.save().unwrap();
    let (vm, report) = Vm::load(&new, &reg, VmConfig::default(), &again).unwrap();
    assert_eq!(
        (report.from_schema_version, report.to_schema_version),
        (2, 2)
    );
    assert!(report.migrated_vars.is_empty());
    assert_eq!(var(&vm, "hp"), Value::Float(7.0));
}

// @spec: load.result-binding
#[test]
fn the_value_resumed_after_a_load_goes_into_the_variable_of_the_stop_point() {
    let reg = registry();
    let src = "save var total: int = 0\nlabel start {\n  let a = @game::ask()\n  total = @game::ask()\n  got ${a} ${total}\n}\n";
    let prog = util::compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let (mut vm, _) = Vm::load(&prog, &reg, VmConfig::default(), &vm.save().unwrap()).unwrap();
    vm.resume(Input::Return(Value::Int(5))).unwrap();
    vm.run().unwrap();
    let (mut vm, _) = Vm::load(&prog, &reg, VmConfig::default(), &vm.save().unwrap()).unwrap();
    vm.resume(Input::Return(Value::Int(6))).unwrap();
    assert_eq!(util::run_all(&mut vm, 5)[0], "got 5 6");

    // When the position is lost, the `let` runs again from the start of the label and takes the value anew
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Int(5))).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let changed = src.replace(
        "  let a = @game::ask()\n",
        "  let b = 1\n  let a = @game::ask()\n",
    );
    let changed = util::compile_ok(&changed.replace("got ${a}", "got ${a + b}"), &reg);
    let cfg = VmConfig::default().load_policy(LoadPolicy::Lenient);
    let (mut vm, report) = Vm::load(&changed, &reg, cfg, &bytes).unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::LabelStart);
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Int(8))).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Int(9))).unwrap();
    assert_eq!(util::run_all(&mut vm, 5)[0], "got 9 9");
}

// @spec: load.schema.shortcut
#[test]
fn a_matching_schema_hash_does_not_excuse_a_value_of_another_type() {
    let reg = registry();
    let ints = util::compile_ok("save var hp: int = 7\nlabel start {\n  one #a\n}\n", &reg);
    let texts = util::compile_ok(
        "save var hp: str = \"\"\nlabel start {\n  one #a\n}\n",
        &reg,
    );
    let bytes = saved(&ints);
    // The same program: the same result with the shortcut
    let (vm, report) = Vm::load(&ints, &reg, VmConfig::default(), &bytes).unwrap();
    assert!(report.type_changed_vars.is_empty());
    assert_eq!(var(&vm, "hp"), Value::Int(7));

    // The header and the schema table of `ints`, followed by the body of a save whose `hp` is a string
    let body_at = |b: &[u8]| 32 + u32::from_le_bytes(b[20..24].try_into().unwrap()) as usize;
    let other = saved(&texts);
    let mut mixed = bytes[..body_at(&bytes)].to_vec();
    mixed.extend_from_slice(&other[body_at(&other)..]);
    reseal(&mut mixed);
    let e = Vm::load(&ints, &reg, VmConfig::default(), &mixed).unwrap_err();
    assert_eq!(e.kind, LoadErrorKind::Corrupt);
}

fn choice_registry() -> Registry {
    ui_registry(&[Sugar::Quote, Sugar::Choice], |_| {})
}

fn lenient() -> VmConfig {
    VmConfig::default().load_policy(LoadPolicy::Lenient)
}

fn options(vm: &Vm<'_>) -> Vec<String> {
    match vm.current() {
        Some(Yield::Stop { args, .. }) => match &args[0] {
            Value::List(items) => items.iter().map(|v| v.to_text()).collect(),
            other => vec![other.to_text()],
        },
        other => panic!("{other:?}"),
    }
}

// @spec: position.choice
#[test]
fn a_choice_is_listed_again_from_the_saved_state_and_an_empty_list_restarts_the_label() {
    let reg = choice_registry();
    let src = "save var gold: int = 5\nlabel start {\n  gold += 1\n  choice {\n    「買う」 if gold > 3 => gold -= 3\n    「帰る」 => end\n  }\n}\n";
    let old = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    // The condition changed: the list is made again with the saved `gold` (6)
    let stricter = compile_script(
        &src.replace("「帰る」 =>", "「帰る」 if gold > 100 =>"),
        "main",
        &reg,
    )
    .unwrap();
    let (vm2, report) = Vm::load(&stricter, &reg, lenient(), &bytes).unwrap();
    assert_ne!(report.resolved_by, ResolvedBy::LabelStart);
    assert_eq!(options(&vm2).len(), 1);
    assert_eq!(var(&vm2, "gold"), Value::Int(6));
    // No option is left: back to the start of the label
    let none = compile_script(
        &src.replace("if gold > 3", "if gold > 100")
            .replace("「帰る」 =>", "「帰る」 if gold > 100 =>"),
        "main",
        &reg,
    )
    .unwrap();
    let (vm3, report) = Vm::load(&none, &reg, lenient(), &bytes).unwrap();
    assert_eq!(report.resolved_by, ResolvedBy::LabelStart);
    assert!(!vm3.is_stopped());
}

// @spec: load-error.label-missing match.deterministic
#[test]
fn a_save_in_a_label_that_is_gone_is_not_loaded_and_the_same_save_resolves_the_same() {
    let reg = registry();
    let src = "label start {\n  jump shop\n}\nlabel shop {\n  いらっしゃい\n  またどうぞ\n}\n";
    let old = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let gone = compile_script("label start {\n  閉店\n}\n", "main", &reg).unwrap();
    for cfg in [VmConfig::default(), lenient()] {
        let err = Vm::load(&gone, &reg, cfg, &bytes).err().unwrap();
        assert!(
            matches!(&err.kind, LoadErrorKind::LabelNotFound(l) if l == "shop"),
            "{err:?}"
        );
    }
    // The result depends only on the script and the save: other seeds and loads give the same position
    let edited = compile_script(&src.replace("またどうぞ", "またどうぞ！"), "main", &reg).unwrap();
    let results: Vec<(ResolvedBy, String)> = [1, 2, 3]
        .into_iter()
        .map(|seed| {
            let (vm, report) = Vm::load(&edited, &reg, lenient().seed(seed), &bytes).unwrap();
            (report.resolved_by, text_of(vm.current().unwrap()))
        })
        .collect();
    assert_eq!(results[0].1, "またどうぞ！");
    assert!(results.iter().all(|r| *r == results[0]), "{results:?}");
}

// @spec: rollback.compound-independent
#[test]
fn a_snapshot_keeps_the_compound_values_as_they_were() {
    let reg = registry();
    let src = "struct Bag { items: list<str> }\nsave var bag: Bag = Bag { items: [\"薬\"] }\nsave var seen: map<str, int> = map { \"a\": 1 }\nlabel start {\n  一\n  bag.items.push(\"鍵\")\n  seen.insert(\"b\", 2)\n  二\n}\n";
    let prog = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let snap = vm.snapshot().unwrap();
    let before = (var(&vm, "bag"), var(&vm, "seen"));
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    assert_ne!((var(&vm, "bag"), var(&vm, "seen")), before);
    vm.restore(&snap).unwrap();
    assert_eq!((var(&vm, "bag"), var(&vm, "seen")), before);
    // The same snapshot is used again after the values changed once more
    vm.resume(Input::Return(Value::Unit)).unwrap();
    vm.run().unwrap();
    vm.restore(&snap).unwrap();
    assert_eq!((var(&vm, "bag"), var(&vm, "seen")), before);
}

// @spec: adapt.size-limit
#[test]
fn a_load_checks_no_size_and_counts_the_total_with_the_fitted_values() {
    let reg = registry();
    let src = "struct Bag { n: int }\nsave var bag: Bag = Bag { n: 1 }\nsave var log: list<int> = []\nlabel start {\n  one #a\n  two #b\n  log.push(1)\n  three #c\n  bag.n = 2\n  four #d\n}\n";
    let old = compile_script(src, "main", &reg).unwrap();
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let long = "x".repeat(600);
    let grown = compile_script(
        &src.replace(
            "struct Bag { n: int }",
            &format!("struct Bag {{ n: int, note: str = \"{long}\" }}"),
        )
        .replace("Bag { n: 1 }", "Bag { n: 1, .. }"),
        "main",
        &reg,
    )
    .unwrap();
    let go = |cfg: VmConfig| {
        let (mut vm, _) = Vm::load(&grown, &reg, cfg, &bytes).unwrap();
        let mut out = Vec::new();
        for _ in 0..3 {
            vm.resume(Input::Return(Value::Unit)).unwrap();
            match vm.run() {
                Ok(y) => out.push(text_of(&y)),
                Err(e) => {
                    out.push(format!("{:?}", e.kind));
                    break;
                }
            }
        }
        out
    };
    // The load itself checks no size: the fitted value may be over the limit of one value
    assert_eq!(
        go(VmConfig::default().max_value_bytes(256)),
        ["two", "three", "four"]
    );
    // The total is counted again with the fitted values, and the next operation that adds to it fails
    assert_eq!(
        go(VmConfig::default().max_total_bytes(Some(256))),
        ["two", "MemoryLimitExceeded"]
    );
}

// @spec: type-decl.save-compat private-field.not-in-shape attr.non-exhaustive.save mut.not-saved
#[test]
fn a_save_follows_added_defaults_new_orders_and_marks_that_are_not_in_the_shape() {
    let reg = registry();
    let script = |types: &str, count: &str, shown: &str| {
        format!(
            "{types}\nsave var bag: Bag = Bag {{ n: 1, m: 2 }}\nsave var mood: Mood = Mood::Angry\nlabel start {{\n  {count}\n  bag.n = 5\n  one #a\n  {shown} #b\n}}\n"
        )
    };
    let old = util::compile_ok(
        &script(
            "struct Bag { n: int, m: int }\nenum Mood { Calm, Angry }",
            "let count = 2",
            "${bag.n} ${bag.m} ${count}",
        ),
        &reg,
    );
    let bytes = saved(&old);
    // Fields and variants in another order, a field with a default, `pub`, `#[non_exhaustive]` and `mut`
    let new = util::compile_ok(
        &script(
            "#[non_exhaustive]\npub struct Bag { pub m: int, extra: int = 9, pub n: int }\nenum Mood { Happy, Angry, Calm }",
            "let mut count = 2",
            "${bag.n} ${bag.m} ${count} ${bag.extra} ${mood == Mood::Angry}",
        )
        .replace("Bag { n: 1, m: 2 }", "Bag { n: 1, m: 2, .. }"),
        &reg,
    );
    let cfg = VmConfig::default().load_policy(LoadPolicy::Strict);
    let (mut vm, _) = Vm::load(&new, &reg, cfg.clone(), &bytes).unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "5 2 2 9 true");
    // A field that is gone needs a migration
    let gone = util::compile_ok(
        &script(
            "struct Bag { n: int }\nenum Mood { Calm, Angry }",
            "let count = 2",
            "${bag.n} ${count}",
        )
        .replace("Bag { n: 1, m: 2 }", "Bag { n: 1 }"),
        &reg,
    );
    assert!(Vm::load(&gone, &reg, cfg, &bytes).is_err());
}

// @spec: rand.in-stop-args
#[test]
fn a_random_number_in_the_argument_of_a_stop_is_the_same_after_a_load() {
    let reg = registry();
    let prog = util::compile_ok(
        "label start {\n  さいころ ${random(1, 1000000)} #a\n  つぎ ${random(1, 1000000)} #b\n}\n",
        &reg,
    );
    let cfg = VmConfig::default().seed(7);
    let mut vm = Vm::new(&prog, &reg, cfg.clone()).unwrap();
    let first = text_of(&vm.run().unwrap());
    let bytes = vm.save().unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    let second = text_of(&vm.run().unwrap());
    assert_ne!(first, second.replace("つぎ", "さいころ"));

    let (mut loaded, _) = Vm::load(&prog, &reg, cfg, &bytes).unwrap();
    assert_eq!(text_of(loaded.current().unwrap()), first);
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(text_of(&loaded.run().unwrap()), second);
}

// @spec: module.name-in-saved-keys
#[test]
fn a_nested_module_is_named_by_its_whole_path_in_keys_and_saves() {
    let reg = registry();
    let main = "use story::ch1\nlabel start {\n  call ch1::intro()\n}\n";
    let ch1 = "label intro {\n  はじめ #a\n  ${visited(\"story::ch1::intro\")} #b\n}\n";
    let prog = compile_script_modules(&[("main", main), ("story::ch1", ch1)], &reg)
        .unwrap_or_else(|d| panic!("{d:?}"));
    let cfg = VmConfig::default().start("story::ch1::intro");
    let mut vm = Vm::new(&prog, &reg, cfg.clone()).unwrap();
    vm.set_texts(Some(table(&[("story::ch1::intro#a", "Start")])))
        .unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "Start");
    let (mut loaded, _) = Vm::load(&prog, &reg, cfg, &vm.save().unwrap()).unwrap();
    loaded.resume(Input::Return(Value::Unit)).unwrap();
    assert_eq!(text_of(&loaded.run().unwrap()), "true");
}
