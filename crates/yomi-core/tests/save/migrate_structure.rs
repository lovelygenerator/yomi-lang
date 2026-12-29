//! Structural checks of `migrations` and frozen schema files from the public API.
#![cfg(feature = "dev")]

use yomi_core::{
    CompileOptions, DiagCode, Diagnostic, Program, Registry, Severity, Source, SourceKind,
};

/// The inputs of save migration given together with the script `main`.
#[derive(Default)]
struct Inputs {
    migrations: Option<String>,
    schemas: Vec<(String, String)>,
}

impl Inputs {
    fn migrations(mut self, text: &str) -> Self {
        self.migrations = Some(text.to_string());
        self
    }

    fn frozen_schema_file(mut self, path: &str, text: &str) -> Self {
        self.schemas.push((path.to_string(), text.to_string()));
        self
    }

    fn compile(&self, script: &str) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
        let mut sources = vec![Source::core("main", script)];
        if let Some(m) = &self.migrations {
            sources.push(Source::new(
                SourceKind::Migrations,
                "save.migrations.yomi",
                m,
            ));
        }
        for (path, text) in &self.schemas {
            sources.push(Source::new(SourceKind::Schema, path.as_str(), text));
        }
        yomi_core::compile(&sources, &Registry::new(), &CompileOptions::default())
    }
}

fn fnv(body: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in body.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// A frozen schema file with a correct hash.
fn frozen(version: u32, body: &str) -> String {
    format!("schema {version} hash \"{}\"\n{body}", fnv(body))
}

const SCRIPT: &str = "save var hp: int = 1\nlabel start {\n  hp = 2\n}\n";
const BODY: &str = "\nmodule main {\n    save var hp: int\n}\n";

fn run(src: &str, inputs: &Inputs) -> Result<(u32, u32), Vec<DiagCode>> {
    match inputs.compile(src) {
        Ok((p, _)) => Ok((p.schema_version(), p.min_save_version())),
        Err(d) => Err(d
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code)
            .collect()),
    }
}

// @spec: migrate.schema-version
#[test]
fn no_migrations_means_version_one() {
    assert_eq!(run(SCRIPT, &Inputs::default()), Ok((1, 1)));
}

// @spec: migrate.schema-version migrate.version.number migrate.deps.program-api migrate.version.old-removable
#[test]
fn version_is_the_largest_migrate_and_min_is_read() {
    let opts = Inputs::default()
        .migrations("min_save_version 2\nmigrate 3 {\n}\n")
        .frozen_schema_file("schema/v2.schema.yomi", &frozen(2, BODY));
    assert_eq!(run(SCRIPT, &opts), Ok((3, 2)));
}

// @spec: migrate.version.number
#[test]
fn migrate_versions_are_checked() {
    let opts = Inputs::default().migrations("migrate 1 {\n}\n");
    assert_eq!(
        run(SCRIPT, &opts),
        Err(vec![DiagCode::InvalidMigrateVersion])
    );
    let opts = Inputs::default()
        .migrations("migrate 2 {\n}\nmigrate 2 {\n}\n")
        .frozen_schema_file("schema/v1.schema.yomi", &frozen(1, BODY));
    assert_eq!(run(SCRIPT, &opts), Err(vec![DiagCode::DuplicateMigrate]));
}

// @spec: migrate.version.min-save-version
#[test]
fn min_save_version_is_checked() {
    let opts = Inputs::default().migrations("min_save_version 5\n");
    assert_eq!(
        run(SCRIPT, &opts),
        Err(vec![DiagCode::InvalidMinSaveVersion])
    );
    let opts = Inputs::default().migrations("min_save_version 0\n");
    assert_eq!(
        run(SCRIPT, &opts),
        Err(vec![DiagCode::InvalidMinSaveVersion])
    );
}

// @spec: migrate.version.schema-required migrate.version.migrate-required
#[test]
fn missing_frozen_schema_and_migrate_are_errors() {
    // version 3, min 1: needs v1 and v2 frozen, migrate 2 and 3
    let opts = Inputs::default().migrations("migrate 3 {\n}\n");
    assert_eq!(
        run(SCRIPT, &opts),
        Err(vec![
            DiagCode::MissingFrozenSchema,
            DiagCode::MissingFrozenSchema,
            DiagCode::MissingMigrate,
        ])
    );
}

// @spec: migrate.deps.schema-name frozen-schema.file-name frozen-schema.location
#[test]
fn frozen_schema_files_are_checked() {
    let placed = Inputs::default().frozen_schema_file("schema/v1.schema.yomi", &frozen(1, BODY));
    assert_eq!(run(SCRIPT, &placed), Ok((1, 1)));
    let old_name = Inputs::default().frozen_schema_file("schema/v1.yomi", &frozen(1, BODY));
    assert_eq!(
        run(SCRIPT, &old_name),
        Err(vec![DiagCode::LegacyMigrationFile])
    );
    let elsewhere =
        Inputs::default().frozen_schema_file("data/schema/v1.schema.yomi", &frozen(1, BODY));
    assert_eq!(
        run(SCRIPT, &elsewhere),
        Err(vec![DiagCode::InvalidSchemaFile])
    );
    let bad_name = Inputs::default().frozen_schema_file("schema/x.yomi", &frozen(1, BODY));
    assert_eq!(
        run(SCRIPT, &bad_name),
        Err(vec![DiagCode::InvalidSchemaFile])
    );
    let leading_zero =
        Inputs::default().frozen_schema_file("schema/v01.schema.yomi", &frozen(1, BODY));
    assert_eq!(
        run(SCRIPT, &leading_zero),
        Err(vec![DiagCode::InvalidSchemaFile])
    );
    let mismatch = Inputs::default().frozen_schema_file("schema/v2.schema.yomi", &frozen(3, BODY));
    assert_eq!(
        run(SCRIPT, &mismatch),
        Err(vec![DiagCode::InvalidSchemaFile])
    );
    let no_header = Inputs::default().frozen_schema_file("schema/v1.schema.yomi", BODY);
    assert_eq!(
        run(SCRIPT, &no_header),
        Err(vec![DiagCode::InvalidSchemaFile])
    );
}

// @spec: frozen-schema.hash frozen-schema.not-hand-edited
#[test]
fn frozen_schema_hash_is_verified() {
    let tampered = frozen(1, BODY).replace("save var hp: int", "save var hp: str");
    let opts = Inputs::default().frozen_schema_file("schema/v1.schema.yomi", &tampered);
    assert_eq!(run(SCRIPT, &opts), Err(vec![DiagCode::SchemaHashMismatch]));
}

fn module_named(name: &str) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(
        &[Source::core(name, SCRIPT)],
        &Registry::new(),
        &CompileOptions::default(),
    )
}

// @spec: migrate.file.reserved-names frozen-schema.location
#[test]
fn reserved_module_names_are_rejected() {
    for name in ["schema", "migrations", "v2", "schema::a"] {
        let r = module_named(name);
        let codes: Vec<_> = r.err().unwrap().iter().map(|d| d.code).collect();
        assert!(codes.contains(&DiagCode::InvalidModuleName), "{name}");
    }
    // `v2x` and `version` are ordinary names
    for name in ["v2x", "version", "v"] {
        assert!(module_named(name).is_ok(), "{name}");
    }
}

const SCRIPT2: &str = "save var hp: float = 1.0\nsave var n: int = 0\nlabel start {\n  n = 1\n}\n";
const FROZEN1: &str = "\nmodule main {\n    save var hp: int\n    save var n: int\n}\n";

fn convert(lambda: &str) -> Inputs {
    Inputs::default()
        .migrations(&format!(
            "migrate 2 {{\n    convert v1::main::hp: int -> main::hp: float = {lambda}\n}}\n"
        ))
        .frozen_schema_file("schema/v1.schema.yomi", &frozen(1, FROZEN1))
}

// @spec: migrate.type-check frozen-schema.module-path
#[test]
fn convert_expressions_are_compiled_and_type_checked() {
    assert_eq!(run(SCRIPT2, &convert("|v| to_float(v) * 2.0")), Ok((2, 1)));
    assert_eq!(
        run(SCRIPT2, &convert("|v| \"x\"")),
        Err(vec![DiagCode::TypeMismatch])
    );
    let two = run(SCRIPT2, &convert("|a, b| to_float(a)")).unwrap_err();
    assert!(two.contains(&DiagCode::ArgCount), "{two:?}");
}

// @spec: migrate.lambda.not-allowed
#[test]
fn convert_expressions_cannot_use_scripts_state() {
    for (lambda, what) in [
        ("|v| to_float(v + main::n)", "variable"),
        ("|v| to_float(v) + random_float()", "random"),
    ] {
        let r = convert(lambda).compile(SCRIPT2);
        let d = r.err().unwrap();
        let hit = d.iter().find(|d| d.code == DiagCode::MigrateImpureExpr);
        let hit = hit.unwrap_or_else(|| panic!("{lambda}: {d:?}"));
        assert!(
            hit.args
                .iter()
                .any(|(k, v)| *k == "what" && format!("{v:?}").contains(what)),
            "{lambda}: {hit:?}"
        );
    }
}

#[test]
fn extract_schema_rejects_mismatched_save_and_persistent_versions() {
    use yomi_core::tools::schema::{ExtractError, extract_schema};
    use yomi_core::{Vm, VmConfig};

    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say").unwrap();

    // Schema v1 save
    let src_v1 = "save var hp: int = 1\npersistent var seen_v: int = 1\nlabel start {\n  @ui::say(\"hi\")\n}\n";
    let (prog_v1, _) = yomi_core::compile(
        &[Source::core("main", src_v1)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let mut vm1 = Vm::new(&prog_v1, &reg, VmConfig::default()).unwrap();
    vm1.run().unwrap();
    let save_v1 = vm1.save().unwrap();

    // Schema v2 persistent data
    let body_v1 = "\nmodule main {\n    save var hp: int\n    persistent var seen_v: int\n}\n";
    let (prog_v2, _) = yomi_core::compile(
        &[
            Source::core("main", src_v1),
            Source::new(
                SourceKind::Migrations,
                "save.migrations.yomi",
                "migrate 2 {\n}\n",
            ),
            Source::new(
                SourceKind::Schema,
                "schema/v1.schema.yomi",
                &frozen(1, body_v1),
            ),
        ],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let mut vm2 = Vm::new(&prog_v2, &reg, VmConfig::default()).unwrap();
    vm2.run().unwrap();
    let pers_v2 = vm2.save_persistent().unwrap();

    assert_eq!(
        extract_schema(Some(&save_v1), Some(&pers_v2)),
        Err(ExtractError::VersionsDiffer {
            save: 1,
            persistent: 2,
        })
    );
}

#[cfg(feature = "fmt")]
// @spec: fmt.migrations.statements
#[test]
fn statements_about_types_are_formatted() {
    let messy = "migrate 2 {\n  drop   v1::main::Item.old\n    rename v1::main::Item.hp   ->  main::Item.health\n rename v1::main::Mood::Sad -> main::Mood::Blue\n    convert type v1::main::Quest -> main::Quest =\n        |q| main::Quest { id: q.id }\n}\n";
    let tidy = "migrate 2 {\n    drop v1::main::Item.old\n    rename v1::main::Item.hp -> main::Item.health\n    rename v1::main::Mood::Sad -> main::Mood::Blue\n    convert type v1::main::Quest -> main::Quest =\n        |q| main::Quest { id: q.id }\n}\n";
    let sources = [Source::new(
        SourceKind::Migrations,
        "save.migrations.yomi",
        messy,
    )];
    let out = yomi_core::tools::format::format_source(&sources, "save.migrations.yomi").unwrap();
    assert_eq!(out, tidy);
}
