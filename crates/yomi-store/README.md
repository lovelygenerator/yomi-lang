# yomi-store

English | [日本語](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-store/README.ja.md)

A store for Yomi scripts: scripts get, find and save rows of a table as their structs, and the host chooses where the rows are kept.

```
use store

struct Hero { id: int = 0, name: str, hp: int, guild: Option<str> = None }

const HEROES: store::Table<Hero> = store::Table { name: "hero" }

label start {
    let r = @store::insert(HEROES, Hero { name: "Mina", hp: 10, .. })
    let strong = @store::find(HEROES, filter: store::ge("hp", 8), order: [store::desc("hp")], limit: Some(5))
    let one = @store::get(HEROES, 1)
}
```

```rust
use yomi_store::{SqliteStore, StoreHost};

yomi_store::register(&mut registry)?;
let mut db = SqliteStore::open("world.sqlite")?;
db.migrate(&["CREATE TABLE hero (id INTEGER PRIMARY KEY, name TEXT NOT NULL, hp INTEGER NOT NULL, guild TEXT)"])?;
let mut host = StoreHost::new(db);
loop {
    let y = vm.run()?;
    match host.answer(&registry, &y) {
        Some(input) => vm.resume(input?)?,     // a stop at a command of `store`
        None => { /* the host's other stop commands, or the end */ }
    }
}
```

- Scripts write no SQL. A row is a struct whose fields are the columns, with `id: int` as the key (0 asks the store for a new one). Numbers, `bool`, `str`, `Option`s of them and variants without arguments are columns as they are; other values are kept as JSON.
- Conditions (`store::eq`, `store::ge`, `store::is_none`, `store::one_of`, `store::contains`, `store::and`, `store::or`, `store::not`) and orders (`store::asc`, `store::desc`) are queries; reading and writing stop the script, and `StoreHost` answers.
- A table is a constant of `store::Table<T>`; the type of its rows is checked when the script is compiled (a struct with `id: int`).
- Implement the `Store` trait to keep rows elsewhere. `MemoryStore` and, with the feature `sqlite` (on by default), `SqliteStore` are included, and they give the same answers. Both work on the Web (wasm32-unknown-unknown). `Store::snapshot` and `Store::restore` copy what a store holds, so each branch of a test can have its own.
- The rows are not part of saves and do not go back on a rollback, like `persistent var`.
- Failed writes come back to the script as `Err(store::Error)`; failed reads come back to the host as `Err`.
- `@store::apply` does several writes (`store::insert_op`, `store::update_op`, …) all together or not at all.
- `@store::update_where` changes columns of the rows a filter matches (`store::set`, `store::add`), `@store::upsert` replaces or adds a row, and `@store::sum`, `@store::min`, `@store::max`, `@store::avg` and `@store::count_by` sum up a column.
- The module `schema` makes the `CREATE TABLE` of a struct and compares a table with it; `TableSpec::typed` ties a table to a struct.
- The `yomi` command answers `store` itself (`yomi run`, `repl`, `debug`, `dap`): with an empty memory, or with an SQLite file given by `--store` or by `[store]` in `yomi.toml`; `[store.tables]` ties tables to structs, checked before running, and `yomi store schema` writes the SQL that makes the tables fit. The example `cargo run -p yomi-store --example shop` is a host with SQLite.

The whole specification is `spec/packages/store.md`.

## License

MIT OR Apache-2.0
