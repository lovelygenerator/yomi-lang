//! Tests of fitting saved `struct` and `enum` values to changed declarations on load.

use crate::util::{self, *};
use yomi_core::Program;
use yomi_core::Sugar;
use yomi_core::*;

fn registry() -> Registry {
    ui_registry(&[Sugar::Choice], |_| {})
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

fn script(decls: &str, rest: &str) -> String {
    format!(
        "{decls}\nsave var bag: list<Item> = []\nsave var mood: Mood = Mood::Happy\nlabel start {{\n  let held = Item {{ id: \"b\", count: 1{rest} }}\n  bag.push(Item {{ id: \"a\", count: 2{rest} }})\n  mood = Mood::Sad(3)\n  一 #a\n  ${{bag}} ${{held}} ${{mood}} #b\n}}\n"
    )
}

/// A script with the same variables that does not build the values (for declarations that cannot build them).
fn bare(decls: &str) -> String {
    format!(
        "{decls}\nsave var bag: list<Item> = []\nsave var mood: Mood = Mood::Happy\nlabel start {{\n  一 #a\n}}\n"
    )
}

const OLD: &str = "struct Item { id: str, count: int }\nenum Mood { Happy, Sad(int) }";

fn saved(src: &str) -> (Vec<u8>, Vec<u8>) {
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    (vm.save().unwrap(), vm.save_persistent().unwrap())
}

fn load(new: &str, bytes: &[u8]) -> Result<(Vec<String>, LoadReport), LoadError> {
    let reg = registry();
    let prog = compile_ok(new);
    let (mut vm, report) = Vm::load(&prog, &reg, VmConfig::default(), bytes)?;
    Ok((util::run_all(&mut vm, 50), report))
}

// @spec: adapt.struct.common-fields adapt.struct.added-fields adapt.enum.added-variants adapt.by-name
#[test]
fn added_fields_with_defaults_and_reordered_fields_and_variants_are_fitted() {
    let (bytes, _) = saved(&script(OLD, ""));
    let new = script(
        "struct Item { count: int, rarity: int = 7, id: str }\nenum Mood { Calm, Sad(int), Happy }",
        ", ..",
    );
    let (out, report) = load(&new, &bytes).unwrap();
    assert_eq!(report.adapted_types, ["main::Item", "main::Mood"]);
    assert!(report.changed_types.is_empty() && report.type_changed_vars.is_empty());
    assert!(report.type_changed_locals.is_empty());
    assert_eq!(report.resolved_by, ResolvedBy::Id);
    let line = &out[0];
    assert!(
        line.contains("count: 2") && line.contains("rarity: 7") && line.contains("id: a"),
        "{line}"
    );
    assert!(line.contains("id: b") && line.contains("Sad(3)"), "{line}");
}

// @spec: adapt.struct.removed-fields adapt.not-fitted
#[test]
fn removed_fields_and_fields_without_defaults_are_not_fitted() {
    let (bytes, _) = saved(&script(OLD, ""));
    for decls in [
        "struct Item { id: str }\nenum Mood { Happy, Sad(int) }",
        "struct Item { id: str, count: int, rarity: int }\nenum Mood { Happy, Sad(int) }",
        "struct Item { id: str, count: str }\nenum Mood { Happy, Sad(int) }",
    ] {
        let e = load(&bare(decls), &bytes).unwrap_err();
        assert!(
            matches!(e.kind, LoadErrorKind::SchemaMismatch(_)),
            "{decls}: {e:?}"
        );
    }
}

// @spec: adapt.enum.removed-variants adapt.enum.arguments adapt.not-fitted
#[test]
fn removed_variants_and_changed_arguments_are_not_fitted() {
    let (bytes, _) = saved(&script(OLD, ""));
    for decls in [
        "struct Item { id: str, count: int }\nenum Mood { Happy }",
        "struct Item { id: str, count: int }\nenum Mood { Happy, Sad(int, int) }",
        "struct Item { id: str, count: int }\nenum Mood { Happy, Sad { level: int } }",
    ] {
        let e = load(&bare(decls), &bytes).unwrap_err();
        assert!(
            matches!(e.kind, LoadErrorKind::SchemaMismatch(_)),
            "{decls}: {e:?}"
        );
    }
}

#[test]
fn a_type_holding_a_type_that_cannot_be_fitted_is_not_fitted() {
    let old = "struct In { a: int }\nstruct Out { i: In, n: int }\nsave var o: Out = Out { i: In { a: 1 }, n: 2 }\nlabel start {\n  一 #a\n}\n";
    let new = "struct In { a: str }\nstruct Out { n: int, i: In, m: int = 0 }\nsave var o: Out = Out { i: In { a: \"x\" }, n: 2, .. }\nlabel start {\n  一 #a\n}\n";
    let (bytes, _) = saved(old);
    let e = load(new, &bytes).unwrap_err();
    assert!(matches!(e.kind, LoadErrorKind::SchemaMismatch(_)), "{e:?}");
}

#[test]
fn named_fields_of_variants_with_defaults_are_fitted() {
    let old = "enum Ev { Hit { power: int }, Miss }\nsave var e: Ev = Ev::Miss\nlabel start {\n  e = Ev::Hit { power: 4 }\n  一 #a\n  ${e} #b\n}\n";
    let new = "enum Ev { Miss, Hit { crit: bool = true, power: int } }\nsave var e: Ev = Ev::Miss\nlabel start {\n  e = Ev::Hit { power: 4, .. }\n  一 #a\n  ${e} #b\n}\n";
    let (bytes, _) = saved(old);
    let (out, report) = load(new, &bytes).unwrap();
    assert_eq!(report.adapted_types, ["main::Ev"]);
    assert!(
        out[0].contains("crit: true") && out[0].contains("power: 4"),
        "{}",
        out[0]
    );
}

// @spec: adapt.scope persistent.type-changes
#[test]
fn persistent_values_are_fitted_too() {
    let old = "struct Best { score: int }\npersistent var best: Best = Best { score: 0 }\nlabel start {\n  best.score = 9\n  一 #a\n}\n";
    let new = "struct Best { name: str = \"-\", score: int }\npersistent var best: Best = Best { score: 0, .. }\nlabel start {\n  ${best} #a\n}\n";
    let (_, bytes) = saved(old);
    let reg = registry();
    let prog = compile_ok(new);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let report = vm.load_persistent(&bytes).unwrap();
    assert_eq!(report.adapted_types, ["main::Best"]);
    assert!(report.type_changed_vars.is_empty());
    let out = util::run_all(&mut vm, 10);
    assert!(
        out[0].contains("score: 9") && out[0].contains("name: -"),
        "{}",
        out[0]
    );
}

#[test]
fn a_type_whose_field_took_another_type_of_the_same_kind_is_not_fitted() {
    // `m` makes the type one to fit
    for (old, new) in [
        ("In", "Other"),
        ("list<In>", "list<Other>"),
        ("map<str, int>", "map<str, str>"),
        ("map<str, int>", "map<int, int>"),
        ("(int, int)", "(int, str)"),
        ("Result<int, str>", "Result<int, int>"),
    ] {
        let script = |ty: &str, extra: &str| {
            format!(
                "struct In {{ a: int }}\nstruct Other {{ a: int }}\nstruct Out {{ i: Option<{ty}>{extra} }}\nsave var o: Option<Out> = None\nlabel start {{\n  o = Some(Out {{ i: None, .. }})\n  一 #a\n}}\n"
            )
        };
        let (bytes, _) = saved(&script(old, ", k: int = 0"));
        let e = load(&script(new, ", k: int = 0, m: int = 0"), &bytes).unwrap_err();
        assert!(
            matches!(e.kind, LoadErrorKind::SchemaMismatch(_)),
            "{old} -> {new}: {e:?}"
        );
        load(&script(old, ", k: int = 0, m: int = 0"), &bytes).unwrap();
    }
}

#[test]
fn a_variable_that_holds_a_fitted_type_beside_a_changed_one_is_a_changed_variable() {
    let script = |ty: &str, extra: &str| {
        format!(
            "struct In {{ a: int{extra} }}\nsave var o: Option<{ty}> = None\nlabel start {{\n  一 #a\n}}\n"
        )
    };
    for (old, new) in [
        ("map<str, In>", "map<int, In>"),
        ("Result<In, int>", "Result<In, str>"),
        ("(In, int)", "(In, str)"),
    ] {
        let (bytes, _) = saved(&script(old, ""));
        let e = load(&script(new, ", b: int = 0"), &bytes).unwrap_err();
        assert!(
            matches!(e.kind, LoadErrorKind::SchemaMismatch(_)),
            "{old} -> {new}: {e:?}"
        );
        load(&script(old, ", b: int = 0"), &bytes).unwrap();
    }
}

fn hero_host() -> Registry {
    #[derive(YomiType, Clone)]
    #[yomi(namespace = "game")]
    struct Hero {
        pub hp: i64,
    }
    #[derive(YomiType, Clone)]
    #[yomi(namespace = "game")]
    struct Team {
        pub members: Vec<Hero>,
        pub lead: Option<Hero>,
    }
    struct Game;
    impl Package for Game {
        const NAME: &'static str = "game";
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(reg: &mut PackageReg<'_, Self>) {
            reg.ty::<Hero>();
            reg.ty::<Team>();
        }
    }
    let mut r = ui_registry(&[], |_| {});
    r.package::<Game>().unwrap();
    r
}

fn chara_host() -> Registry {
    #[derive(YomiType, Clone)]
    #[yomi(namespace = "game", alias = "game::Hero")]
    struct Chara {
        pub hp: i64,
    }
    #[derive(YomiType, Clone)]
    #[yomi(namespace = "game")]
    struct Team {
        pub members: Vec<Chara>,
        pub lead: Option<Chara>,
    }
    struct Game;
    impl Package for Game {
        const NAME: &'static str = "game";
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(reg: &mut PackageReg<'_, Self>) {
            reg.ty::<Chara>();
            reg.ty::<Team>();
        }
    }
    let mut r = ui_registry(&[], |_| {});
    r.package::<Game>().unwrap();
    r
}

fn chara_with_level_host() -> Registry {
    #[derive(YomiType, Clone)]
    #[yomi(namespace = "game", alias = "game::Hero")]
    struct Chara {
        pub hp: i64,
        pub level: i64,
    }
    #[derive(YomiType, Clone)]
    #[yomi(namespace = "game")]
    struct Team {
        pub members: Vec<Chara>,
        pub lead: Option<Chara>,
    }
    struct Game;
    impl Package for Game {
        const NAME: &'static str = "game";
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(reg: &mut PackageReg<'_, Self>) {
            reg.ty::<Chara>();
            reg.ty::<Team>();
        }
    }
    let mut r = ui_registry(&[], |_| {});
    r.package::<Game>().unwrap();
    r
}

fn chara_with_default_level_host() -> Registry {
    #[derive(YomiType, Clone)]
    #[yomi(namespace = "game", alias = "game::Hero")]
    struct Chara {
        pub hp: i64,
        #[yomi(default)]
        pub level: i64,
    }
    #[derive(YomiType, Clone)]
    #[yomi(namespace = "game")]
    struct Team {
        pub members: Vec<Chara>,
        pub lead: Option<Chara>,
    }
    struct Game;
    impl Package for Game {
        const NAME: &'static str = "game";
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(reg: &mut PackageReg<'_, Self>) {
            reg.ty::<Chara>();
            reg.ty::<Team>();
        }
    }
    let mut r = ui_registry(&[], |_| {});
    r.package::<Game>().unwrap();
    r
}

fn host_script(hero: &str, rest: &str) -> String {
    format!(
        "use game\nsave var team: game::Team = game::Team {{ members: [], lead: None }}\nsave var all: list<game::{hero}> = []\nsave var best: Option<game::{hero}> = None\nlabel start {{\n  let h = game::{hero} {{ hp: 4{rest} }}\n  team.members.push(h)\n  team.lead = Some(game::{hero} {{ hp: 5{rest} }})\n  all.push(game::{hero} {{ hp: 6{rest} }})\n  best = Some(game::{hero} {{ hp: 7{rest} }})\n  一 #a\n  ${{team}} ${{all}} ${{best}} ${{h}} #b\n}}\n"
    )
}

fn host_load(
    old: &Registry,
    new: &Registry,
    (hero, rest): (&str, &str),
    policy: LoadPolicy,
) -> Result<(Vec<String>, LoadReport), LoadError> {
    let prog = util::compile_ok(&host_script("Hero", ""), old);
    let mut vm = Vm::new(&prog, old, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let bytes = vm.save().unwrap();
    let prog = util::compile_ok(&host_script(hero, rest), new);
    let cfg = VmConfig::default().load_policy(policy);
    let (mut vm, report) = Vm::load(&prog, new, cfg, &bytes)?;
    Ok((util::run_all(&mut vm, 50), report))
}

// @spec: adapt.by-name
#[test]
fn a_renamed_host_type_inside_lists_options_and_other_types_is_read_under_its_new_name() {
    let (old, new) = (hero_host(), chara_host());
    let (out, report) = host_load(&old, &new, ("Chara", ""), LoadPolicy::Strict).unwrap();
    assert!(report.changed_types.is_empty(), "{report:?}");
    assert!(report.type_changed_vars.is_empty() && report.type_changed_locals.is_empty());
    assert_eq!(report.resolved_by, ResolvedBy::Id);
    assert_eq!(
        out[0],
        "Team { members: [Chara { hp: 4 }], lead: Some(Chara { hp: 5 }) } \
         [Chara { hp: 6 }] Some(Chara { hp: 7 }) Chara { hp: 4 }"
    );

    let new = chara_with_default_level_host();
    let (out, report) = host_load(&old, &new, ("Chara", ", .."), LoadPolicy::Strict).unwrap();
    assert_eq!(report.adapted_types, ["game::Chara", "game::Team"]);
    assert!(report.changed_types.is_empty(), "{report:?}");
    assert_eq!(
        out[0],
        "Team { members: [Chara { hp: 4, level: 0 }], lead: Some(Chara { hp: 5, level: 0 }) } \
         [Chara { hp: 6, level: 0 }] Some(Chara { hp: 7, level: 0 }) Chara { hp: 4, level: 0 }"
    );
}

// @spec: adapt.not-fitted
#[test]
fn a_type_holding_a_renamed_host_type_that_cannot_be_fitted_is_changed_too() {
    let (old, new) = (hero_host(), chara_with_level_host());
    let now = ("Chara", ", level: 1");
    let e = host_load(&old, &new, now, LoadPolicy::Strict).unwrap_err();
    assert!(matches!(e.kind, LoadErrorKind::SchemaMismatch(_)), "{e:?}");
    let (_, report) = host_load(&old, &new, now, LoadPolicy::Lenient).unwrap();
    assert_eq!(report.changed_types, ["game::Chara", "game::Team"]);
    assert_eq!(
        report.type_changed_vars,
        ["main::team", "main::all", "main::best"]
    );
    assert_eq!(report.type_changed_locals, ["main::start::h"]);
    assert_eq!(report.resolved_by, ResolvedBy::LabelStart);
}

// @spec: adapt.struct.common-fields adapt.struct.added-fields
#[test]
fn a_dyn_value_in_a_fitted_struct_moves_with_its_field() {
    let script = |fields: &str, rest: &str| {
        format!(
            "trait Named {{ fn name(self) -> str }}\nstruct Cat {{ n: int }}\nimpl Named for Cat {{ fn name(self) -> str {{ return \"cat${{self.n}}\" }} }}\nstruct Cage {{ {fields} }}\nsave var cages: list<Cage> = []\nlabel start {{\n  let c: dyn Named = Cat {{ n: 1 }}\n  let d: dyn Named = Cat {{ n: 2 }}\n  cages.push(Cage {{ it: c, tag: \"a\"{rest} }})\n  cages.push(Cage {{ it: d, tag: \"b\"{rest} }})\n  一 #a\n  ${{cages[0].tag}} ${{cages[0].it.name()}} ${{cages[1].tag}} ${{cages[1].it.name()}} #b\n}}\n"
        )
    };
    let (bytes, _) = saved(&script("it: dyn Named, tag: str", ""));
    let new = script("tag: str, size: int = 3, it: dyn Named", ", ..");
    let (out, report) = load(&new, &bytes).unwrap();
    assert_eq!(report.adapted_types, ["main::Cage"]);
    assert_eq!(out[0], "a cat1 b cat2");
}

// @spec: adapt.struct.added-fields
#[test]
fn a_struct_that_had_no_fields_takes_the_defaults_of_the_new_ones() {
    let src = |fields: &str, value: &str| {
        format!(
            "struct Item {{ {fields} }}\nenum Mood {{ Happy }}\nsave var bag: list<Item> = []\nlabel start {{\n  bag.push({value})\n  一 #a\n  ${{bag}} #b\n}}\n"
        )
    };
    let (bytes, _) = saved(&src("", "Item {}"));
    let (out, report) = load(&src("rarity: int = 7", "Item { rarity: 1 }"), &bytes).unwrap();
    assert_eq!(report.adapted_types, ["main::Item"], "{report:?}");
    assert!(out[0].contains("rarity: 7"), "{out:?}");
}
