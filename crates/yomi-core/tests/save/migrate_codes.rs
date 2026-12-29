//! Tests of `rename fn` and `rename label` in `migrate` blocks.

use crate::util::{self, *};
use yomi_core::CompileOptions;
use yomi_core::Program;
use yomi_core::Sugar;
use yomi_core::*;
use yomi_core::{DiagCode, Diagnostic};

fn registry() -> Registry {
    ui_registry(&[Sugar::Quote, Sugar::Choice], |_| {})
}

fn schema(version: u32) -> String {
    const VARS: &str = "\nmodule main {\n    save var f: fn(int) -> int\n    save var fs: list<fn(int) -> int>\n    save var scene: label(int)\n    persistent var g: fn(int) -> int\n}\n";
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in VARS.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("schema {version} hash \"{h:016x}\"\n{VARS}")
}

/// The same script with the names given to `heal`, `Pen::hit`, `maker`, `start`, `town`, `side` and `shop`.
fn script(names: [&str; 7]) -> String {
    let src = "struct Pen { n: int }
trait Tool { fn use_on(self, k: int) -> int }
impl Tool for Pen { fn use_on(self, k: int) -> int { return self.n - k } }
impl Pen { fn HIT(k: int) -> int { return k * 7 } }
save var f: fn(int) -> int = HEAL
save var fs: list<fn(int) -> int> = [HEAL, Pen::HIT]
save var scene: label(int) = TOWN
persistent var g: fn(int) -> int = Pen::HIT

fn HEAL(n: int) -> int { return n + 10 }
fn MAKER(k: int) -> fn(int) -> int { return |n: int| n * k }

label START {
  let local = HEAL
  let made = MAKER(3)
  let here = |n: int| n - 1
  let side = spawn SIDE(2)
  call scene(1)
  let _ = join side
  @ui::say(\"${f(1)} ${fs[1](1)} ${g(1)} ${local(2)} ${made(2)} ${here(2)} ${visited(SHOP)} ${seen(\"main::SHOP#shop\")}\")
  end
}
label SIDE(n: int) {
  @ui::say(\"side ${n}\") #side
  return
}
label SHOP {
  @ui::say(\"shop\") #shop
  return
}
label TOWN(n: int) {
  call SHOP()
  loop {
    choice {
      \"a\" once #once => { @ui::say(\"a\") #a }
      \"b\" => { break }
    }
  }
  @ui::say(\"town ${n}\") #town
  return
}
";
    let olds = ["HEAL", "HIT", "MAKER", "START", "TOWN", "SIDE", "SHOP"];
    olds.iter()
        .zip(names)
        .fold(src.to_string(), |s, (old, new)| s.replace(old, new))
}

const OLD: [&str; 7] = ["heal", "hit", "maker", "start", "town", "side", "shop"];

const NEW: [&str; 7] = [
    "recover", "strike", "times", "begin", "village", "shade", "store",
];

const MIGRATE: &str = "migrate 2 {
    rename fn v1::main::heal -> main::recover
    rename fn v1::main::Pen::hit -> main::Pen::strike
    rename fn v1::main::maker -> main::times
    rename label v1::main::start -> main::begin
    rename label v1::main::town -> main::village
    rename label v1::main::side -> main::shade
    rename label v1::main::shop -> main::store
}
";

fn compile(
    migrate: &str,
    frozen: u32,
    src: &str,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let mut opts = CompileOptions::default()
        .module_kind("main", yomi_core::SourceKind::Script)
        .migrations(migrate);
    for v in 1..=frozen {
        opts = opts.frozen_schema(&format!("schema/v{v}.schema.yomi"), &schema(v));
    }
    compile_modules_with_options(&[("main", src)], &registry(), &opts)
}

fn config(start: &str) -> VmConfig {
    VmConfig::default().start(&format!("main::{start}"))
}

/// Runs the old script for `steps` stop points (choosing the first option), then saves.
fn saved(steps: usize) -> (Vec<u8>, Vec<u8>, Vec<String>) {
    let reg = registry();
    let prog = util::compile_ok(&script(OLD), &reg);
    let mut vm = Vm::new(&prog, &reg, config("start")).unwrap();
    for i in 0..steps {
        if i > 0 {
            util::resume(&mut vm);
        }
        vm.run().unwrap();
    }
    let (save, persistent) = (vm.save().unwrap(), vm.save_persistent().unwrap());
    util::resume(&mut vm);
    (save, persistent, util::run_all(&mut vm, 50))
}

fn check(prog: &Program, names: [&str; 7]) {
    let reg = registry();
    for steps in 1..=5 {
        let (save, persistent, rest) = saved(steps);
        let rest: Vec<String> = rest;
        // The renamed names change the text of the lines, so the positions are found by guesses
        let cfg = config(names[3])
            .persistent_data(persistent)
            .load_policy(LoadPolicy::Lenient);
        let (mut vm, report) = Vm::load(prog, &reg, cfg, &save).unwrap();
        assert_ne!(
            report.resolved_by,
            ResolvedBy::LabelStart,
            "{steps}: {report:?}"
        );
        assert!(report.type_changed_vars.is_empty(), "{steps}: {report:?}");
        assert!(vm.is_stopped(), "{steps}");
        assert!(
            vm.history().iter().all(|r| {
                let l = r.label.strip_prefix("main::").unwrap();
                names.contains(&l)
            }),
            "{steps}"
        );
        util::resume(&mut vm);
        assert_eq!(util::run_all(&mut vm, 50), rest, "{steps}");
    }
}

// @spec: migrate.rename-fn migrate.rename-label
#[test]
fn renamed_fns_and_labels_keep_the_position_and_the_values() {
    let (prog, warnings) = compile(MIGRATE, 1, &script(NEW)).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    check(&prog, NEW);
}

#[test]
fn renames_of_several_versions_are_followed_in_order() {
    // `heal` and `maker` swap their names on the way, and `town` goes through a name that `side` takes later
    let migrate = "migrate 2 {
    rename fn v1::main::heal -> v2::main::maker
    rename fn v1::main::maker -> v2::main::heal
    rename label v1::main::town -> v2::main::plaza
}
migrate 3 {
    rename fn v2::main::maker -> main::recover
    rename label v2::main::plaza -> main::village
    rename label v2::main::side -> main::plaza
}
";
    let names = [
        "recover", "hit", "heal", "start", "village", "plaza", "shop",
    ];
    let (prog, warnings) = compile(migrate, 2, &script(names)).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    check(&prog, names);
}

// @spec: migrate.rename-fn.old-name migrate.rename-fn.same-signature
#[test]
fn wrong_renames_of_fns_and_labels_are_errors() {
    let codes = |stmts: &str| -> Vec<(DiagCode, u32, u32)> {
        let migrate = format!("migrate 2 {{\n{stmts}\n}}\n");
        match compile(&migrate, 1, &script(OLD)) {
            Ok(_) => Vec::new(),
            Err(d) => d.iter().map(|d| (d.code, d.line, d.col)).collect(),
        }
    };
    assert_eq!(codes("rename fn v1::main::old -> main::heal"), []);
    assert_eq!(
        codes("rename fn v1::main::heal -> main::heel"),
        [(DiagCode::UnknownFunction, 2, 29)]
    );
    // A label is not a `fn`
    assert_eq!(
        codes("rename fn v1::main::x -> main::town"),
        [(DiagCode::UnknownFunction, 2, 26)]
    );
    assert_eq!(
        codes("rename label v1::main::x -> main::heal"),
        [(DiagCode::UnknownLabel, 2, 29)]
    );
    assert_eq!(
        codes("rename fn main::heal -> main::heal"),
        [(DiagCode::UnknownSchemaName, 2, 11)]
    );
    assert_eq!(
        codes("rename fn v1::main::x -> v2::main::heal"),
        [(DiagCode::UnknownSchemaName, 2, 26)]
    );
    assert_eq!(
        codes("rename fn v1::main::x -> main::heal\nrename fn v1::main::x -> main::maker"),
        [(DiagCode::DuplicateMigrateTarget, 3, 11)]
    );
    assert_eq!(
        codes("rename label v1::main::x -> main::town\nrename label v1::main::y -> main::town"),
        [(DiagCode::DuplicateMigrateTarget, 3, 29)]
    );
    assert_eq!(
        codes("rename fn v1::main::x.y -> main::heal"),
        [(DiagCode::LegacyPathDot, 2, 11)]
    );
}
