//! Schema versions and migrations of the packages a program is compiled with (`spec/language/14-migrate.md`).

use yomi_core::{
    CompileOptions, DiagCode, Diagnostic, LoadErrorKind, LoadPolicy, Program, Registry, Source,
    SourceKind, Value, Vm, VmConfig, Yield,
};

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

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("game::say").unwrap();
    r
}

const MAIN_V1: &str =
    "use kit::store\n\nlabel start {\n    store::coins = 5\n    @game::say(\"a\")\n}\n";
const MAIN_V2: &str = "use kit::store\n\nlabel start {\n    store::gold += 1\n    @game::say(\"${store::gold}\")\n}\n";
const STORE_V1: &str = "pub save var coins: int = 0\n";
const STORE_V2: &str = "pub save var gold: int = 0\n";
const KIT_V1: &str = "\nmodule kit::store {\n    save var coins: int\n}\n";

fn compile(
    store: &str,
    extra: &[(SourceKind, &str, String)],
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let mut sources = vec![
        Source::core("main", if store == STORE_V1 { MAIN_V1 } else { MAIN_V2 }),
        Source::core("kit::store", store),
    ];
    for (k, name, text) in extra {
        sources.push(Source::new(*k, *name, text.as_str()));
    }
    yomi_core::compile(
        &sources,
        &registry(),
        &CompileOptions::default().package("kit"),
    )
}

fn v2() -> Program {
    let kit_migrations =
        "migrate 2 {\n    rename v1::kit::store::coins -> kit::store::gold\n}\n".to_string();
    compile(
        STORE_V2,
        &[
            (
                SourceKind::Migrations,
                "kit::save.migrations.yomi",
                kit_migrations,
            ),
            (
                SourceKind::Schema,
                "kit::schema/v1.schema.yomi",
                frozen(1, KIT_V1),
            ),
        ],
    )
    .unwrap_or_else(|e| panic!("{e:?}"))
    .0
}

fn saved(prog: &Program) -> Vec<u8> {
    let reg = registry();
    let mut vm = Vm::new(prog, &reg, VmConfig::default().start("main::start")).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    vm.save().unwrap()
}

// @spec: migrate.package-scope migrate.deps.program-api
#[test]
fn a_package_has_its_own_schema_version() {
    let prog = v2();
    assert_eq!(prog.schema_version(), 1);
    assert_eq!(prog.package_schema_versions(), [("kit".to_string(), 2)]);
}

#[test]
fn a_package_migrates_its_own_variables_from_the_version_in_the_save() {
    let (v1, _) = compile(STORE_V1, &[]).unwrap();
    let bytes = saved(&v1);
    let v2 = v2();
    let reg = registry();
    // The renamed variable changes the text of the line of the stop point, so the position is found by a guess
    let cfg = VmConfig::default()
        .start("main::start")
        .load_policy(LoadPolicy::Lenient);
    let (vm, report) = Vm::load(&v2, &reg, cfg, &bytes).unwrap();
    let gold = vm
        .variables()
        .into_iter()
        .find(|v| v.module.as_deref() == Some("kit::store") && v.name == "gold")
        .map(|v| v.value);
    assert_eq!(gold, Some(Value::Int(5)));
    assert!(
        report.migrated_vars.iter().any(|v| v == "kit::store::gold"),
        "{report:?}"
    );
}

#[test]
fn persistent_data_reports_the_schema_versions_of_packages() {
    let (v1, _) = compile(STORE_V1, &[]).unwrap();
    let reg = registry();
    let cfg = || VmConfig::default().start("main::start");
    let bytes = Vm::new(&v1, &reg, cfg())
        .unwrap()
        .save_persistent()
        .unwrap();
    let v2 = v2();
    let mut vm = Vm::new(&v2, &reg, cfg()).unwrap();
    let report = vm.load_persistent(&bytes).unwrap();
    let versions = &report.package_schema_versions;
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].package, "kit");
    assert_eq!((versions[0].from, versions[0].to), (Some(1), 2));
}

// @spec: load.schema.policy-independent
#[test]
fn a_save_from_a_newer_package_version_is_refused() {
    let bytes = saved(&v2());
    let (v1, _) = compile(STORE_V1, &[]).unwrap();
    let reg = registry();
    let err = Vm::load(&v1, &reg, VmConfig::default().start("main::start"), &bytes).unwrap_err();
    assert_eq!(
        err.kind,
        LoadErrorKind::SaveFromNewerVersion {
            saved: 2,
            current: 1,
            package: Some("kit".to_string()),
        }
    );
}

// @spec: migrate.deps.prefix
#[test]
fn migrations_name_only_their_own_package() {
    let root = "migrate 2 {\n    rename v1::kit::store::coins -> kit::store::gold\n}\n".to_string();
    let errs = compile(
        STORE_V2,
        &[
            (SourceKind::Migrations, "save.migrations.yomi", root),
            (
                SourceKind::Schema,
                "schema/v1.schema.yomi",
                frozen(1, KIT_V1),
            ),
        ],
    )
    .unwrap_err();
    let codes: Vec<DiagCode> = errs.iter().map(|d| d.code).collect();
    assert!(codes.contains(&DiagCode::MigrateForeignPackage), "{errs:?}");
}

// @spec: migrate.package-scope migrate.convert-type.lambda
#[test]
fn a_package_and_the_scripts_convert_their_own_types_over_several_versions() {
    let src = |tag: &str, box_: &str| {
        [
            format!(
                "use kit::store\nstruct Pen {{ {tag}: int }}\nsave var pen: Pen = Pen {{ {tag}: 1 }}\n\nlabel start {{\n    @game::say(\"a\")\n    @game::say(\"${{pen}} ${{store::cup}}\")\n}}\n"
            ),
            format!(
                "pub struct Cup {{ pub {box_}: int }}\npub save var cup: Cup = Cup {{ {box_}: 2 }}\n"
            ),
        ]
    };
    let pen = |n: u32, f: &str| {
        let body = format!(
            "\nmodule main {{\n    struct Pen {{ {f}: int }}\n    save var pen: main::Pen\n}}\n"
        );
        (
            SourceKind::Schema,
            format!("schema/v{n}.schema.yomi"),
            frozen(n, &body),
        )
    };
    let cup = |n: u32, f: &str| {
        let body = format!(
            "\nmodule kit::store {{\n    struct Cup {{ {f}: int }}\n    save var cup: kit::store::Cup\n}}\n"
        );
        (
            SourceKind::Schema,
            format!("kit::schema/v{n}.schema.yomi"),
            frozen(n, &body),
        )
    };
    let steps = |path: &str, v: [&str; 3]| {
        format!(
            "migrate 2 {{\n    convert type v1::{path} -> v2::{path} = |p| v2::{path} {{ {1}: p.{0} + 10 }}\n}}\nmigrate 3 {{\n    convert type v2::{path} -> {path} = |p| {path} {{ {2}: p.{1} * 2 }}\n}}\n",
            v[0], v[1], v[2]
        )
    };
    let reg = registry();
    let build = |[main, store]: [String; 2], extra: Vec<(SourceKind, String, String)>| {
        let mut sources = vec![
            Source::core("main", main.as_str()),
            Source::core("kit::store", store.as_str()),
        ];
        sources.extend(
            extra
                .iter()
                .map(|(k, n, t)| Source::new(*k, n.as_str(), t.as_str())),
        );
        let opts = CompileOptions::default().package("kit");
        yomi_core::compile(&sources, &reg, &opts)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .0
    };
    let old = saved(&build(src("a", "x"), Vec::new()));
    let new = build(
        src("c", "z"),
        vec![
            (
                SourceKind::Migrations,
                "save.migrations.yomi".to_string(),
                steps("main::Pen", ["a", "b", "c"]),
            ),
            pen(1, "a"),
            pen(2, "b"),
            (
                SourceKind::Migrations,
                "kit::save.migrations.yomi".to_string(),
                steps("kit::store::Cup", ["x", "y", "z"]),
            ),
            cup(1, "x"),
            cup(2, "y"),
        ],
    );
    let cfg = VmConfig::default().start("main::start");
    let (vm, _) = Vm::load(&new, &reg, cfg, &old).unwrap();
    let shown: Vec<String> = vm.variables().iter().map(|v| v.value.to_string()).collect();
    assert_eq!(shown, ["Pen { c: 22 }", "Cup { z: 24 }"]);
}
