//! Scripts read and write through `store`, and the memory and SQLite stores give the same answers.

use yomi_core::{CompileOptions, Program, Registry, Source, Value, Vm, VmConfig, Yield, compile};
#[cfg(feature = "sqlite")]
use yomi_store::SqliteStore;
use yomi_store::{Cell, Condition, ErrorKind, MemoryStore, Record, Store, StoreConfig, StoreHost};

const SRC: &str = r#"use store

enum Role { Fighter, Mage }

struct Hero {
    id: int = 0,
    name: str,
    hp: int,
    alive: bool = true,
    role: Role = Role::Fighter,
    guild: Option<str> = None,
    tags: list<str> = [],
}

const HEROES: store::Table<Hero> = store::Table { name: "hero" }

label start {
    let ra = @store::insert(HEROES, Hero { name: "ミナ", hp: 10, tags: ["前衛"], .. })
    let rb = @store::insert(HEROES, Hero { name: "ロイ", hp: 4, role: Role::Mage, guild: Some("星"), .. })
    let rc = @store::insert(HEROES, Hero { id: 10, name: "サラ", hp: 7, alive: false, .. })
    let dup = @store::insert(HEROES, Hero { id: 10, name: "重複", hp: 1, .. })
    let (a, b, c) = (ra.unwrap_or(0), rb.unwrap_or(0), rc.unwrap_or(0))
    @ui::show("${a} ${b} ${c} ${dup.is_err()}")

    let strong: list<Hero> = @store::find(HEROES, filter: store::ge("hp", 5), order: [store::desc("hp")])
    @ui::show(strong.map(|h| h.name).join(","))
    let mages: list<Hero> = @store::find(HEROES, filter: store::and([store::eq("role", Role::Mage), store::not(store::is_none("guild"))]))
    @ui::show(mages.map(|h| "${h.name}:${h.guild.unwrap_or("-")}").join(","))
    let none_guild = @store::count(HEROES, store::is_none("guild"))
    let gone: list<Hero> = @store::find(HEROES, filter: store::or([store::eq("alive", false), store::contains("name", "ロ")]), limit: Some(1), offset: 1)
    @ui::show("${none_guild} ${gone.map(|h| h.name).join(",")}")

    let got: Option<Hero> = @store::get(HEROES, a)
    if let Some(h) = got {
        let renamed = Hero { name: "ミナ改", hp: h.hp + 1, ..h }
        let ok = @store::update(HEROES, renamed)
        @ui::show("${ok} ${h.tags.join("/")}")
    }
    let again: Option<Hero> = @store::get(HEROES, a)
    let missing: Option<Hero> = @store::get(HEROES, 99)
    @ui::show("${again.map(|h| h.name).unwrap_or("?")} ${missing.is_none()}")

    let removed = @store::delete_where(HEROES, store::one_of("id", [b, 10]))
    let left = @store::count(HEROES)
    let deleted = @store::delete(HEROES, a)
    @ui::show("${removed.unwrap_or(-1)} ${left} ${deleted.unwrap_or(false)}")
}
"#;

fn program() -> (Program, Registry) {
    let mut reg = Registry::new();
    yomi_store::register(&mut reg).unwrap();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    let (p, _) = compile(
        &[Source::core("main", SRC)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap_or_else(|e| panic!("{e:#?}"));
    (p, reg)
}

fn shown<S: Store>(store: S) -> Vec<String> {
    let (prog, reg) = program();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut host = StoreHost::new(store);
    let mut out = Vec::new();
    loop {
        let y = vm.run().unwrap();
        if let Some(input) = host.answer(&reg, &y) {
            vm.resume(input.unwrap()).unwrap();
            continue;
        }
        match y {
            Yield::Stop { args, .. } => {
                out.push(args[0].to_text());
                vm.resume(yomi_core::Input::Return(Value::Unit)).unwrap();
            }
            _ => break,
        }
    }
    out
}

#[cfg(feature = "sqlite")]
fn sqlite() -> SqliteStore {
    let mut s = SqliteStore::open_in_memory().unwrap();
    s.migrate(&[
        "CREATE TABLE hero (id INTEGER PRIMARY KEY, name TEXT NOT NULL, hp INTEGER NOT NULL, \
                 alive INTEGER NOT NULL, role TEXT NOT NULL, guild TEXT, tags TEXT NOT NULL)",
    ])
    .unwrap();
    s
}

const EXPECTED: &[&str] = &[
    "1 2 10 true",
    "ミナ,サラ",
    "ロイ:星",
    "2 サラ",
    "Ok(true) 前衛",
    "ミナ改 true",
    "2 1 true",
];

// @spec: pkg-store.stop-commands pkg-store.table.struct
#[test]
fn a_script_reads_and_writes_rows_in_memory() {
    assert_eq!(shown(MemoryStore::new()), EXPECTED);
}

#[cfg(feature = "sqlite")]
// @spec: pkg-store.store-trait
#[test]
fn sqlite_gives_the_same_answers_as_memory() {
    assert_eq!(shown(sqlite()), EXPECTED);
}

#[cfg(feature = "sqlite")]
#[test]
fn migrate_runs_only_new_steps() {
    let mut s = sqlite();
    s.migrate(&[
        "CREATE TABLE hero (id INTEGER PRIMARY KEY)",
        "CREATE TABLE item (id INTEGER PRIMARY KEY)",
    ])
    .unwrap();
    let v: i64 = s
        .connection()
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v, 2);
}

#[test]
fn a_read_only_store_refuses_writes() {
    let (prog, reg) = program();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let config = StoreConfig {
        read_only: true,
        ..StoreConfig::default()
    };
    let mut host = StoreHost::with_config(MemoryStore::new(), config);
    let y = vm.run().unwrap();
    let Some(Ok(yomi_core::Input::Return(Value::Result(r)))) = host.answer(&reg, &y) else {
        panic!()
    };
    let e = format!("{:?}", r.get().unwrap_err());
    assert!(e.contains("the store is read only"), "{e}");
}

#[cfg(feature = "sqlite")]
// @spec: pkg-store.failure
#[test]
fn writes_to_a_missing_table_fail_with_an_error() {
    let (prog, reg) = program();
    let mut host = StoreHost::new(sqlite());
    host.store_mut()
        .connection()
        .execute_batch("DROP TABLE hero")
        .unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let y = vm.run().unwrap();
    let Some(Ok(yomi_core::Input::Return(Value::Result(r)))) = host.answer(&reg, &y) else {
        panic!()
    };
    let e = format!("{:?}", r.get().unwrap_err());
    assert!(e.contains("no such table: hero"), "{e}");
}

const SHOP: &str = r#"use store

struct Hero { id: int = 0, name: str, hp: int, alive: bool = true, role: str = "", guild: Option<str> = None, tags: list<str> = [] }

const HEROES: store::Table<Hero> = store::Table { name: "hero" }

label start {
    let r = @store::apply([
        store::insert_op(HEROES, Hero { name: "ミナ", hp: 10, .. }),
        store::insert_op(HEROES, Hero { name: "ロイ", hp: 3, .. }),
    ])
    @ui::show("${r}")
    let ok = @store::apply([
        store::update_op(HEROES, Hero { id: 1, name: "ミナ", hp: 9, .. }),
        store::delete_op(HEROES, 2),
        store::delete_where_op(HEROES, store::lt("hp", 0)),
    ])
    @ui::show("${ok}")
    let bad = @store::apply([
        store::delete_op(HEROES, 1),
        store::insert_op(HEROES, Hero { id: 1, name: "重複", hp: 1, .. }),
        store::insert_op(HEROES, Hero { id: 1, name: "重複", hp: 1, .. }),
    ])
    let left: list<Hero> = @store::find(HEROES)
    @ui::show("${bad.is_err()} ${left.map(|h| "${h.name}${h.hp}").join(",")}")
}
"#;

fn shown_src<S: Store>(src: &str, store: S) -> Vec<String> {
    let mut reg = Registry::new();
    yomi_store::register(&mut reg).unwrap();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    let (prog, _) = compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap_or_else(|e| panic!("{e:#?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut host = StoreHost::new(store);
    let mut out = Vec::new();
    loop {
        let y = vm.run().unwrap();
        if let Some(input) = host.answer(&reg, &y) {
            vm.resume(input.unwrap()).unwrap();
            continue;
        }
        match y {
            Yield::Stop { args, .. } => {
                out.push(args[0].to_text());
                vm.resume(yomi_core::Input::Return(Value::Unit)).unwrap();
            }
            _ => break,
        }
    }
    out
}

const SHOP_EXPECTED: &[&str] = &["Ok([1, 2])", "Ok([1, 1, 0])", "true ミナ9"];

// @spec: pkg-store.ops.one-stop
#[test]
fn apply_writes_all_or_nothing_in_memory() {
    assert_eq!(shown_src(SHOP, MemoryStore::new()), SHOP_EXPECTED);
}

#[cfg(feature = "sqlite")]
#[test]
fn apply_writes_all_or_nothing_in_sqlite() {
    assert_eq!(shown_src(SHOP, sqlite()), SHOP_EXPECTED);
}

// @spec: pkg-store.table.primary-key
#[test]
fn a_table_of_a_type_without_id_is_a_compile_error() {
    let src = "use store\n\nstruct Note { text: str }\n\nconst NOTES: store::Table<Note> = store::Table { name: \"note\" }\nconst NUMBERS: store::Table<int> = store::Table { name: \"n\" }\n";
    let mut reg = Registry::new();
    yomi_store::register(&mut reg).unwrap();
    let diags = compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap_err();
    let found: Vec<(u32, String, String)> = diags
        .iter()
        .map(|d| {
            (
                d.line,
                d.code.as_str().to_string(),
                d.arg_str("reason").unwrap_or_default().to_string(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (5, "invalid_type_arg".into(), "missing_field".into()),
            (6, "invalid_type_arg".into(), "not_struct".into()),
        ]
    );
}

const ORM: &str = r#"use store

struct Hero { id: int = 0, name: str, hp: int, alive: bool = true, role: str = "", guild: Option<str> = None, tags: list<str> = [] }

const HEROES: store::Table<Hero> = store::Table { name: "hero" }

label start {
    let a = @store::insert(HEROES, Hero { name: "ミナ", hp: 10, role: "前衛", .. })
    let b = @store::insert(HEROES, Hero { name: "ロイ", hp: 4, role: "後衛", guild: Some("星"), .. })
    let c = @store::insert(HEROES, Hero { name: "サラ", hp: 7, role: "前衛", .. })
    let n = @store::update_where(HEROES, store::eq("role", "前衛"), [store::add("hp", 5), store::set("guild", Some("月"))])
    @ui::show("${n}")
    let total: int = @store::sum(HEROES, "hp")
    let empty: int = @store::sum(HEROES, "hp", store::eq("name", "誰"))
    let lo: Option<int> = @store::min(HEROES, "hp")
    let hi: Option<str> = @store::max(HEROES, "name")
    let avg = @store::avg(HEROES, "hp")
    let none = @store::avg(HEROES, "hp", store::eq("name", "誰"))
    @ui::show("${total} ${empty} ${lo} ${hi} ${avg} ${none}")
    let by: list<(str, int)> = @store::count_by(HEROES, "guild")
    @ui::show("${by}")
    let u1 = @store::upsert(HEROES, Hero { id: 2, name: "ロイ改", hp: 1, .. })
    let u2 = @store::upsert(HEROES, Hero { name: "新入り", hp: 2, .. })
    let u3 = @store::upsert(HEROES, Hero { id: 20, name: "二十", hp: 3, .. })
    let count = @store::count(HEROES)
    @ui::show("${u1} ${u2} ${u3} ${count}")
    let bad = @store::update_where(HEROES, store::all(), [store::set("id", 5)])
    let twice = @store::update_where(HEROES, store::all(), [store::add("hp", 1), store::add("hp", 1)])
    let r = @store::apply([
        store::update_where_op(HEROES, store::eq("id", 1), [store::add("hp", -100)]),
        store::upsert_op(HEROES, Hero { id: 2, name: "ロイ", hp: 4, .. }),
    ])
    let first: Option<Hero> = @store::get(HEROES, 1)
    let second: Option<Hero> = @store::get(HEROES, 2)
    @ui::show("${bad.is_err()} ${twice.is_err()} ${r} ${first.map(|h| h.hp)} ${second.map(|h| h.name)}")
}
"#;

const ORM_EXPECTED: &[&str] = &[
    "Ok(2)",
    "31 0 Some(4) Some(ロイ) Some(10.333333333333334) None",
    "[(星, 1), (月, 2)]",
    "Ok(2) Ok(4) Ok(20) 5",
    "true true Ok([1, 2]) Some(-85) Some(ロイ)",
];

// @spec: pkg-store.aggregate.type pkg-store.assigns.invalid pkg-store.aggregate.missing-values
#[test]
fn partial_updates_upserts_and_aggregates_in_memory() {
    assert_eq!(shown_src(ORM, MemoryStore::new()), ORM_EXPECTED);
}

#[cfg(feature = "sqlite")]
#[test]
fn partial_updates_upserts_and_aggregates_in_sqlite() {
    assert_eq!(shown_src(ORM, sqlite()), ORM_EXPECTED);
}

fn copies_go_back<S: Store>(mut store: S, mut other: S) {
    let row = |id: i64, name: &str| -> Record {
        vec![
            ("id".into(), Cell::Int(id)),
            ("name".into(), Cell::Text(name.into())),
            ("hp".into(), Cell::Float(1.5)),
            ("guild".into(), Cell::Null),
        ]
    };
    store.insert("t", row(1, "a")).unwrap();
    let before = store.snapshot().unwrap().unwrap();
    store.insert("t", row(2, "b")).unwrap();
    assert_eq!(store.count("t", &Condition::All).unwrap(), 2);
    store.restore(&before).unwrap();
    assert_eq!(store.get("t", 1).unwrap(), Some(row(1, "a")));
    assert_eq!(store.count("t", &Condition::All).unwrap(), 1);
    other.restore(&before).unwrap();
    assert_eq!(other.get("t", 1).unwrap(), Some(row(1, "a")));
    assert_eq!(other.snapshot().unwrap().unwrap(), before);
    assert_eq!(
        other.restore(b"not a copy").unwrap_err().kind,
        ErrorKind::Invalid
    );
}

#[test]
fn a_memory_store_goes_back_to_a_copy() {
    copies_go_back(MemoryStore::new(), MemoryStore::new());
}

#[cfg(feature = "sqlite")]
#[test]
fn a_sqlite_store_goes_back_to_a_copy() {
    let make = || {
        let mut s = SqliteStore::open_in_memory().unwrap();
        s.migrate(&["CREATE TABLE t (id INTEGER PRIMARY KEY, name TEXT NOT NULL, hp REAL NOT NULL, guild TEXT)"])
            .unwrap();
        s
    };
    copies_go_back(make(), SqliteStore::open_in_memory().unwrap());
}

const PARITY_SRC: &str = r#"use store

struct Item {
    id: int = 0,
    tag: Option<str> = None,
    rank: int,
    name: str,
}

const ITEMS: store::Table<Item> = store::Table { name: "item" }

label start {
    let _ = @store::insert(ITEMS, Item { id: 1, tag: None, rank: 2, name: "b" })
    let _ = @store::insert(ITEMS, Item { id: 2, tag: Some("x"), rank: 1, name: "a" })
    let _ = @store::insert(ITEMS, Item { id: 3, tag: Some("y"), rank: 2, name: "c" })
    let _ = @store::insert(ITEMS, Item { id: 4, tag: None, rank: 1, name: "d" })

    // Three-valued NULL logic: comparisons and NOT against NULL must not match NULL rows.
    let eq_x: list<Item> = @store::find(ITEMS, filter: store::eq("tag", "x"))
    let ne_x: list<Item> = @store::find(ITEMS, filter: store::ne("tag", "x"))
    let not_eq_x: list<Item> = @store::find(ITEMS, filter: store::not(store::eq("tag", "x")))
    let empty_tags: list<str> = []
    let one_of_empty: list<Item> = @store::find(ITEMS, filter: store::one_of("tag", empty_tags))
    let contains_x: list<Item> = @store::find(ITEMS, filter: store::contains("tag", "x"))
    let le_gt: list<Item> = @store::find(ITEMS, filter: store::and([store::le("rank", 2), store::gt("rank", 1)]))
    let ordered: list<Item> = @store::find(ITEMS, order: [store::asc("rank"), store::desc("name")])

    @ui::show("${eq_x.map(|i| i.id)}|${ne_x.map(|i| i.id)}|${not_eq_x.map(|i| i.id)}|${one_of_empty.len()}|${contains_x.map(|i| i.id)}|${le_gt.map(|i| i.id)}|${ordered.map(|i| i.id)}")
}
"#;

// @spec: pkg-store.table.cells
#[test]
fn a_char_comes_back_from_its_column() {
    let src = r#"
use store
struct Key { id: int, c: char, more: Option<char>, all: list<char> }
const KEYS: store::Table<Key> = store::Table { name: "key" }
label start {
    let new = Key { id: 1, c: '"', more: Some('é'), all: ['a', '1'] }
    let _ = @store::insert(KEYS, new)
    let _ = @store::insert(KEYS, Key { id: 2, c: 'z', more: None, all: [] })
    let back = @store::get(KEYS, 1)
    let all: list<Key> = @store::find(KEYS)
    @ui::show("${back == Some(new)} ${all.map(|k| k.c)} ${all.map(|k| k.more)}")
}
"#;
    let expected = ["true [\", z] [Some(é), None]"];
    assert_eq!(shown_src(src, MemoryStore::new()), expected);
    #[cfg(feature = "sqlite")]
    let mut sqlite = SqliteStore::open_in_memory().unwrap();
    #[cfg(feature = "sqlite")]
    sqlite
        .migrate(&["CREATE TABLE key (id INTEGER PRIMARY KEY, c TEXT, more TEXT, \"all\" TEXT)"])
        .unwrap();
    #[cfg(feature = "sqlite")]
    assert_eq!(shown_src(src, sqlite), expected);
}

// @spec: pkg-store.query.compare pkg-store.query.order
#[test]
fn null_logic_filters_and_multi_order_match_between_memory_and_sqlite() {
    let mem = shown_src(PARITY_SRC, MemoryStore::new());
    assert_eq!(mem, ["[2]|[3]|[3]|0|[2]|[1, 3]|[4, 2, 3, 1]"]);

    #[cfg(feature = "sqlite")]
    {
        let mut s = SqliteStore::open_in_memory().unwrap();
        s.migrate(&[
            "CREATE TABLE item (id INTEGER PRIMARY KEY, tag TEXT, rank INTEGER NOT NULL, name TEXT NOT NULL)",
        ])
        .unwrap();
        assert_eq!(shown_src(PARITY_SRC, s), mem);
    }
}

// @spec: pkg-store.ops.limit
#[test]
fn store_config_limits_table_allowlist_and_read_only_apply() {
    use yomi_store::TableSpec;

    let src = r#"use store
struct Row { id: int = 0, name: str }
const A: store::Table<Row> = store::Table { name: "a" }
const B: store::Table<Row> = store::Table { name: "b" }
label start {
    let _ = @store::insert(A, Row { name: "one", .. })
    let _ = @store::insert(A, Row { name: "two", .. })
    let _ = @store::insert(A, Row { name: "three", .. })
    let limited: list<Row> = @store::find(A, order: [store::asc("id")])
    let disallowed = @store::insert(B, Row { name: "nope", .. })
    let too_many = @store::apply([
        store::insert_op(A, Row { name: "x", .. }),
        store::insert_op(A, Row { name: "y", .. }),
        store::insert_op(A, Row { name: "z", .. }),
    ])
    @ui::show("${limited.len()} ${disallowed.is_err()} ${too_many.is_err()}")
    let big_id = @store::insert(A, Row { name: "01234567890123456789012345678901234567890123456789012345678901234567890123456789", .. })
    let _: Option<Row> = @store::get(A, big_id.unwrap_or(0))
}
"#;
    let mut reg = Registry::new();
    yomi_store::register(&mut reg).unwrap();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    let (prog, _) = compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();

    let cfg = StoreConfig {
        max_rows: 2,
        max_writes: 2,
        max_value_bytes: 64,
        tables: vec![TableSpec::any("a")],
        ..StoreConfig::default()
    };
    let mut host = StoreHost::with_config(MemoryStore::new(), cfg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    let mut saw_too_large = false;
    loop {
        let y = vm.run().unwrap();
        if let Some(res) = host.answer(&reg, &y) {
            match res {
                Ok(input) => {
                    vm.resume(input).unwrap();
                    continue;
                }
                Err(e) => {
                    assert_eq!(e.kind, ErrorKind::Invalid, "{e}");
                    assert!(e.message.contains("TooLarge"), "{e}");
                    saw_too_large = true;
                    break;
                }
            }
        }
        match y {
            Yield::Stop { args, .. } => {
                out.push(args[0].to_text());
                vm.resume(yomi_core::Input::Return(Value::Unit)).unwrap();
            }
            _ => break,
        }
    }
    assert_eq!(out, ["2 true true"]);
    assert!(saw_too_large);

    // `read_only` blocks `store::apply` as well.
    let ro_src = r#"use store
struct Row { id: int = 0, name: str }
const A: store::Table<Row> = store::Table { name: "a" }
label start {
    let r = @store::apply([store::insert_op(A, Row { name: "x", .. })])
    @ui::show("${r.is_err()}")
}
"#;
    let (prog, _) = compile(
        &[Source::core("main", ro_src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let mut host = StoreHost::with_config(
        MemoryStore::new(),
        StoreConfig {
            read_only: true,
            ..StoreConfig::default()
        },
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        let y = vm.run().unwrap();
        if let Some(input) = host.answer(&reg, &y) {
            vm.resume(input.unwrap()).unwrap();
            continue;
        }
        match y {
            Yield::Stop { args, .. } => {
                out.push(args[0].to_text());
                vm.resume(yomi_core::Input::Return(Value::Unit)).unwrap();
            }
            _ => break,
        }
    }
    assert_eq!(out, ["true"]);
}

// @spec: pkg-store.table.names
#[test]
fn runtime_error_codes_and_memory_corruption_cases() {
    let mut reg = Registry::new();
    yomi_store::register(&mut reg).unwrap();
    for (body, expected) in [
        ("let _ = store::eq(\"bad name!\", 1)", "store.invalid_name"),
        ("let _ = store::eq(\"x\", [1, 2])", "store.not_a_cell"),
        ("let _ = store::add(\"hp\", \"nope\")", "store.not_a_number"),
    ] {
        let src = format!("use store\nlabel start {{\n    {body}\n}}\n");
        let (prog, _) = compile(
            &[Source::core("main", &src)],
            &reg,
            &CompileOptions::default(),
        )
        .unwrap();
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        let err = vm.run().unwrap_err();
        let (code, _) = err.kind.command_error().expect("command error");
        assert_eq!(code, expected, "{body}");
    }

    // Corrupt MemoryStore binary payloads are rejected cleanly.
    let mut valid = MemoryStore::new();
    valid
        .insert(
            "t",
            vec![
                ("id".into(), Cell::Int(1)),
                ("s".into(), Cell::Text("ok".into())),
            ],
        )
        .unwrap();
    let bytes = valid.snapshot().unwrap().unwrap();
    // Truncated payload
    assert!(MemoryStore::from_bytes(&bytes[..bytes.len() - 1]).is_none());
    // Trailing extra bytes
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(MemoryStore::from_bytes(&trailing).is_none());
    // Bad header / huge count
    assert!(MemoryStore::from_bytes(b"YMST\x01\xff\xff\xff\xff").is_none());
}

#[cfg(feature = "sqlite")]
#[test]
fn sqlite_file_persistence_and_failed_migration_rollback() {
    let dir = std::env::temp_dir().join(format!("yomi_store_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("game.sqlite");

    {
        let mut s = SqliteStore::open(&db_path).unwrap();
        s.migrate(&["CREATE TABLE t (id INTEGER PRIMARY KEY, v TEXT NOT NULL)"])
            .unwrap();
        // A second migration with invalid SQL must fail and roll back without advancing user_version.
        assert!(
            s.migrate(&[
                "CREATE TABLE t (id INTEGER PRIMARY KEY, v TEXT NOT NULL)",
                "CREATE TABLE ok_table (id INTEGER PRIMARY KEY); THIS IS NOT SQL;",
            ])
            .is_err()
        );
        s.insert(
            "t",
            vec![
                ("id".into(), Cell::Int(1)),
                ("v".into(), Cell::Text("saved".into())),
            ],
        )
        .unwrap();
    }

    // Reopen from disk and verify persisted row and rolled-back table.
    {
        let mut s = SqliteStore::open(&db_path).unwrap();
        assert_eq!(
            s.get("t", 1).unwrap(),
            Some(vec![
                ("id".into(), Cell::Int(1)),
                ("v".into(), Cell::Text("saved".into())),
            ])
        );
        assert!(s.columns("ok_table").unwrap().unwrap().is_empty());
    }
    let _ = std::fs::remove_dir_all(&dir);
}

const RULES_HEAD: &str = "use store\n\nstruct Hero { id: int = 0, name: str, hp: int, guild: Option<str> = None }\n\nconst HEROES: store::Table<Hero> = store::Table { name: \"hero\" }\nconst BAD: store::Table<Hero> = store::Table { name: \"bad name\" }\n\n";

fn rules_program(body: &str) -> Result<(Program, Registry), Vec<String>> {
    let mut reg = Registry::new();
    yomi_store::register(&mut reg).unwrap();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    let src = format!("{RULES_HEAD}label start {{\n{body}}}\n");
    compile(
        &[Source::core("main", &src)],
        &reg,
        &CompileOptions::default(),
    )
    .map(|(p, _)| (p, reg))
    .map_err(|e| e.iter().map(|d| d.code.as_str().to_string()).collect())
}

/// What the script shows until it ends or fails, with the code of the failure last.
fn rules_shown(body: &str) -> Vec<String> {
    let (prog, reg) = rules_program(body).unwrap_or_else(|e| panic!("{e:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut host = StoreHost::new(MemoryStore::new());
    let mut out = Vec::new();
    loop {
        let y = match vm.run() {
            Ok(y) => y,
            Err(e) => {
                out.push(
                    e.kind
                        .command_error()
                        .map_or("error", |(c, _)| c)
                        .to_string(),
                );
                return out;
            }
        };
        match host.answer(&reg, &y) {
            Some(Ok(input)) => vm.resume(input).unwrap(),
            Some(Err(_)) => {
                out.push("failed to read".into());
                return out;
            }
            None => match y {
                Yield::Stop { args, .. } => {
                    out.push(args[0].to_text());
                    vm.resume(yomi_core::Input::Return(Value::Unit)).unwrap();
                }
                _ => return out,
            },
        }
    }
}

// @spec: pkg-store.table.names pkg-store.ops.built-as-rows pkg-store.ops.update-missing-row
#[test]
fn bad_table_names_fail_and_an_update_of_no_row_is_not_a_failure() {
    let failed = rules_shown(
        "    let r = @store::insert(BAD, Hero { name: \"ミナ\", hp: 1, .. })\n    @ui::show(\"${r}\")\n",
    );
    assert!(
        failed[0].starts_with("Err(Error { kind: ErrorKind::Invalid,"),
        "{failed:?}"
    );
    assert_eq!(
        rules_shown(
            "    @ui::show(\"前\")\n    let op = store::insert_op(BAD, Hero { name: \"ミナ\", hp: 1, .. })\n    @ui::show(\"後\")\n"
        ),
        ["前", "store.invalid_name"]
    );
    assert_eq!(
        rules_shown(
            "    let r = @store::apply([store::update_op(HEROES, Hero { id: 99, name: \"誰\", hp: 1, .. })])\n    @ui::show(\"${r}\")\n"
        ),
        ["Ok([0])"]
    );
}

// @spec: pkg-store.assigns.invalid pkg-store.aggregate.missing-values pkg-store.aggregate.type-mismatch
#[test]
fn empty_assigns_count_rows_and_aggregates_skip_missing_values() {
    let rows = "    let a = @store::insert(HEROES, Hero { name: \"ミナ\", hp: 10, .. })\n    let b = @store::insert(HEROES, Hero { name: \"ロイ\", hp: 4, guild: Some(\"星\"), .. })\n";
    assert_eq!(
        rules_shown(&format!(
            "{rows}    let n = @store::update_where(HEROES, store::all(), [])\n    let lo: Option<str> = @store::min(HEROES, \"guild\")\n    let none: Option<str> = @store::max(HEROES, \"guild\", store::eq(\"hp\", 10))\n    @ui::show(\"${{n}} ${{lo}} ${{none}}\")\n"
        )),
        ["Ok(2) Some(星) None"]
    );
    // a column of integers does not read as a string: the failure goes to the host
    assert_eq!(
        rules_shown(&format!(
            "{rows}    let lo: Option<str> = @store::min(HEROES, \"hp\")\n    @ui::show(\"${{lo}}\")\n"
        )),
        ["failed to read"]
    );
}

// @spec: pkg-store.generic-commands
#[test]
fn the_row_type_comes_from_the_table_and_an_undecided_type_is_an_error() {
    assert_eq!(
        rules_shown(
            "    let h = @store::get(HEROES, 1)\n    let name = h.map(|h| h.name)\n    @ui::show(\"${name}\")\n"
        ),
        ["None"]
    );
    assert_eq!(
        rules_program("    let total = @store::sum(HEROES, \"hp\")\n").unwrap_err(),
        ["cannot_infer_type"]
    );
}

// @spec: pkg-store.not-in-save
#[test]
fn writes_stay_when_the_script_goes_back_to_a_save() {
    let (prog, reg) = rules_program("    @ui::show(\"前\")\n    let id = @store::insert(HEROES, Hero { name: \"ミナ\", hp: 1, .. })\n    let n = @store::count(HEROES)\n    @ui::show(\"${n}\")\n")
        .unwrap_or_else(|e| panic!("{e:?}"));
    let mut host = StoreHost::new(MemoryStore::new());
    let mut counts = |vm: &mut Vm<'_>| loop {
        let y = vm.run().unwrap();
        match host.answer(&reg, &y) {
            Some(input) => vm.resume(input.unwrap()).unwrap(),
            None => match y {
                Yield::Stop { args, .. } => return args[0].to_text(),
                other => panic!("{other:?}"),
            },
        }
    };
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(counts(&mut vm), "前");
    let save = vm.save().unwrap();
    vm.resume(yomi_core::Input::Return(Value::Unit)).unwrap();
    assert_eq!(counts(&mut vm), "1");
    let (mut vm, _) = Vm::load(&prog, &reg, VmConfig::default(), &save).unwrap();
    vm.resume(yomi_core::Input::Return(Value::Unit)).unwrap();
    assert_eq!(counts(&mut vm), "2");
}
