//! Tables made from a `struct`, and the check that a store's table fits the type.

use yomi_core::{CompileOptions, Program, Registry, Source, compile};
#[cfg(feature = "sqlite")]
use yomi_core::{Vm, VmConfig};
use yomi_store::schema::{self, Affinity, ColumnKind, RowTypeProblem, StoredColumn};
#[cfg(feature = "sqlite")]
use yomi_store::{SqliteStore, Store, StoreConfig, StoreHost, TableSpec};

const SRC: &str = r#"use store

enum Role { Fighter, Mage }
enum Tagged { WithPayload(int), Empty }
struct Extra { x: int }
struct Boxed<T> { id: int = 0, item: T }
struct NoId { name: str }

struct Hero { id: int = 0, name: str, hp: int, rate: float = 1.0, active: bool = true, role: Role = Role::Fighter, guild: Option<str> = None, tags: list<str> = [] }
struct Complex { id: int = 0, meta: map<str, int>, nested: Extra, tagged: Tagged }

const HEROES: store::Table<Hero> = store::Table { name: "hero" }

label start {
    let h: Option<Hero> = @store::get(HEROES, 1)
}
"#;

fn program() -> (Program, Registry) {
    let mut reg = Registry::new();
    yomi_store::register(&mut reg).unwrap();
    let (p, _) = compile(
        &[Source::core("main", SRC)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    (p, reg)
}

// @spec: pkg-store.table.cells cli-store.column-types
#[test]
fn columns_follow_the_fields() {
    let (p, _) = program();
    let cols = schema::columns(p.types(), "main::Hero").unwrap();
    let kinds: Vec<(&str, ColumnKind, bool)> = cols
        .iter()
        .map(|c| (c.name.as_str(), c.kind, c.nullable))
        .collect();
    assert_eq!(
        kinds,
        [
            ("id", ColumnKind::Integer, false),
            ("name", ColumnKind::Text, false),
            ("hp", ColumnKind::Integer, false),
            ("rate", ColumnKind::Real, false),
            ("active", ColumnKind::Integer, false),
            ("role", ColumnKind::Text, false),
            ("guild", ColumnKind::Text, true),
            ("tags", ColumnKind::Text, false),
        ]
    );
    assert_eq!(
        schema::create_table("hero", &cols),
        "CREATE TABLE \"hero\" (\n  \"id\" INTEGER PRIMARY KEY,\n  \"name\" TEXT NOT NULL,\n  \"hp\" INTEGER NOT NULL,\n  \"rate\" REAL NOT NULL,\n  \"active\" INTEGER NOT NULL,\n  \"role\" TEXT NOT NULL,\n  \"guild\" TEXT,\n  \"tags\" TEXT NOT NULL\n);"
    );
    assert!(schema::columns(p.types(), "main::Role").is_err());
}

// @spec: cli-store.affinity
#[test]
fn affinity_row_type_problems_and_diff_work_without_sqlite() {
    assert_eq!(Affinity::of_declared("INTEGER"), Affinity::Integer);
    assert_eq!(Affinity::of_declared("VARCHAR(32)"), Affinity::Text);
    assert_eq!(Affinity::of_declared("CLOB"), Affinity::Text);
    assert_eq!(Affinity::of_declared("DOUBLE PRECISION"), Affinity::Real);
    assert_eq!(Affinity::of_declared("FLOAT"), Affinity::Real);
    assert_eq!(Affinity::of_declared("NUMERIC"), Affinity::Numeric);
    assert_eq!(Affinity::of_declared("BLOB"), Affinity::Any);
    assert_eq!(Affinity::of_declared(""), Affinity::Any);

    let (p, _) = program();
    assert_eq!(
        schema::row_type_problem(p.types(), "main::Missing"),
        Some(RowTypeProblem::NotFound)
    );
    assert_eq!(
        schema::row_type_problem(p.types(), "main::Role"),
        Some(RowTypeProblem::NotStruct)
    );
    assert_eq!(
        schema::row_type_problem(p.types(), "main::Boxed"),
        Some(RowTypeProblem::Generic)
    );
    assert_eq!(
        schema::row_type_problem(p.types(), "main::NoId"),
        Some(RowTypeProblem::NoId)
    );
    assert_eq!(schema::row_type_problem(p.types(), "main::Hero"), None);

    // Nullable missing column adds without DEFAULT; unfillable nested struct/tagged enum report problems; non-PK id reports problem.
    let complex_cols = schema::columns(p.types(), "main::Complex").unwrap();
    let bad_have = vec![StoredColumn {
        name: "id".into(),
        affinity: Affinity::Text,
        nullable: false,
        key: false,
        has_default: false,
    }];
    let d = schema::diff("complex", &complex_cols, Some(&bad_have));
    assert!(d.problems.len() >= 2, "{:?}", d.problems);

    let hero_cols = schema::columns(p.types(), "main::Hero").unwrap();
    let col = |name: &str, affinity: Affinity, key: bool| StoredColumn {
        name: name.into(),
        affinity,
        nullable: false,
        key,
        has_default: false,
    };
    let no_guild = vec![
        col("id", Affinity::Integer, true),
        col("name", Affinity::Text, false),
        col("hp", Affinity::Integer, false),
        col("rate", Affinity::Real, false),
        col("active", Affinity::Integer, false),
        col("role", Affinity::Text, false),
        col("tags", Affinity::Text, false),
    ];
    let d = schema::diff("hero", &hero_cols, Some(&no_guild));
    assert_eq!(
        d.statements,
        ["ALTER TABLE \"hero\" ADD COLUMN \"guild\" TEXT;"]
    );
    assert!(d.problems.is_empty(), "{:?}", d.problems);
}

#[cfg(feature = "sqlite")]
// @spec: cli-store.not-null-default
#[test]
fn diff_adds_missing_columns_and_reports_what_it_cannot_fix() {
    let (p, _) = program();
    let cols = schema::columns(p.types(), "main::Hero").unwrap();
    let mut s = SqliteStore::open_in_memory().unwrap();
    s.migrate(&["CREATE TABLE hero (id INTEGER PRIMARY KEY, name TEXT NOT NULL, hp TEXT NOT NULL, guild TEXT NOT NULL, old INTEGER NOT NULL)"])
        .unwrap();
    let have = s.columns("hero").unwrap().unwrap();
    let d = schema::diff("hero", &cols, Some(&have));
    assert_eq!(
        d.statements,
        [
            "ALTER TABLE \"hero\" ADD COLUMN \"rate\" REAL NOT NULL DEFAULT 0.0;",
            "ALTER TABLE \"hero\" ADD COLUMN \"active\" INTEGER NOT NULL DEFAULT 0;",
            "ALTER TABLE \"hero\" ADD COLUMN \"role\" TEXT NOT NULL DEFAULT 'Fighter';",
            "ALTER TABLE \"hero\" ADD COLUMN \"tags\" TEXT NOT NULL DEFAULT '[]';",
        ]
    );
    assert_eq!(d.problems.len(), 3, "{:?}", d.problems);
    let missing = s.columns("item").unwrap().unwrap();
    assert!(schema::diff("item", &cols, Some(&missing)).statements[0].starts_with("CREATE TABLE"));
    let mut fresh = SqliteStore::open_in_memory().unwrap();
    fresh
        .migrate(&[schema::create_table("hero", &cols).as_str()])
        .unwrap();
    let have = fresh.columns("hero").unwrap().unwrap();
    assert!(schema::diff("hero", &cols, Some(&have)).is_empty());
}

#[cfg(feature = "sqlite")]
// @spec: pkg-store.table.missing-column
#[test]
fn a_typed_table_is_checked_before_the_first_read() {
    let (p, reg) = program();
    let mut s = SqliteStore::open_in_memory().unwrap();
    s.migrate(&["CREATE TABLE hero (id INTEGER PRIMARY KEY, name TEXT NOT NULL)"])
        .unwrap();
    let config = StoreConfig {
        tables: vec![TableSpec::typed("hero", "main::Hero")],
        ..StoreConfig::default()
    };
    let mut host = StoreHost::with_config(s, config);
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let y = vm.run().unwrap();
    let e = host.answer(&reg, &y).unwrap().unwrap_err();
    assert!(e.message.contains("hp"), "{e}");
}
