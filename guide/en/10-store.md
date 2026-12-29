# 10 Storing data

The `store` package reads and writes the `struct`s of a script as rows of tables. Scripts write no SQL: they call `@store::get`, `@store::find`, `@store::insert` and the like, as with a repository. Where the rows are kept (SQLite, memory or a store of your own) is up to the host. The example is a script where a hero buys items at a shop ([`crates/yomi-store/examples/shop.script.yomi`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-store/examples/shop.script.yomi)).

```yomi script
use store

struct Hero { id: int = 0, name: str, gold: int }
struct Item { id: int = 0, owner: int, name: str }

const HEROES: store::Table<Hero> = store::Table { name: "hero" }
const ITEMS: store::Table<Item> = store::Table { name: "item" }

label start {
    let made = @store::insert(HEROES, Hero { name: "ミナ", gold: 100, .. })
    let id = made.unwrap_or(0)
    call buy(id, "薬草", 30)
    call buy(id, "鉄の剣", 90)
    let items: list<Item> = @store::find(ITEMS, filter: store::eq("owner", id), order: [store::asc("name")])
    ${items.map(|i| i.name).join("・")}を持っている。
    end
}

label buy(hero_id: int, name: str, price: int) {
    let found: Option<Hero> = @store::get(HEROES, hero_id)
    let Some(hero) = found else {
        勇者がいない。
        return
    }
    if hero.gold < price {
        ${name}を買うお金がない（所持金 ${hero.gold}）。
        return
    }
    let paid = Hero { gold: hero.gold - price, ..hero }
    let done = @store::apply([
        store::update_op(HEROES, paid),
        store::insert_op(ITEMS, Item { owner: hero.id, name: name, .. }),
    ])
    match done {
        Ok(_) => {
            ${name}を買った（残り ${paid.gold}）。
        }
        Err(e) => {
            買えなかった：${e.message}
        }
    }
}
```

## Rows and tables

- A row is a `struct` with the field `id: int`; its fields are the columns. When a row with `id` 0 is added, the store gives it a new `id` (the return value of `@store::insert`).
- A table is written as a constant of `store::Table<Hero>` (`const HEROES: store::Table<Hero> = store::Table { name: "hero" }`). `name` is the name of the table and `<Hero>` the type of its rows. The type that is read comes from the table, so `@store::get(HEROES, id)` returns `Option<Hero>`.
- A row type without `id: int`, or one that is not a `struct`, is a compile error (`invalid_type_arg`) before anything runs.
- Columns hold `int`, `float`, `str`, `bool`, `enum`s whose variants carry no data, and `Option`s of them. Other types (`list`, `struct` and so on) are kept as JSON strings.

## Reading and writing

| Command | Returns | Meaning |
| --- | --- | --- |
| `@store::get(table, id)` | `Option<T>` | The row with `id` |
| `@store::find(table, filter:, order:, limit:, offset:)` | `list<T>` | The rows that match (the arguments are named, and all can be left out) |
| `@store::count(table, filter)` | `int` | The number of rows that match |
| `@store::insert(table, value)` | `Result<int, store::Error>` | Adds a row |
| `@store::update(table, value)` | `Result<bool, store::Error>` | Replaces the row with the same `id` |
| `@store::delete(table, id)`, `@store::delete_where(table, filter)` | `Result<…, store::Error>` | Removes rows |

- Conditions are made with `store::eq("owner", id)`, `store::ge("gold", 10)`, `store::contains("name", "剣")`, `store::is_none("guild")` and the like, and joined with `store::and([…])`, `store::or([…])` and `store::not(…)`. Orders are `store::asc("name")` and `store::desc("gold")`.
- A failed write (such as a duplicate `id`) comes back to the script as `Err`. A failed read (such as a missing table) cannot be handled by the script, so the host gets it.
- In a label that returns a `Result` or an `Option`, put `?` after a call to hand a failure straight back.

```yomi script
use store

struct Hero { id: int = 0, name: str, gold: int }

const HEROES: store::Table<Hero> = store::Table { name: "hero" }

label rename(id: int, name: str) -> Result<bool, store::Error> {
    let done = @store::update_where(HEROES, store::eq("id", id), [store::set("name", name)])?
    return Ok(done > 0)
}
```

## Writing together

Taking the money and adding the item should both happen, or neither. `@store::apply` does the writes made with `store::update_op`, `store::insert_op`, `store::delete_op` and `store::delete_where_op` in order, and when one fails, it does none of them.

## Changing columns and summing up

You can change only some columns of the rows a filter matches, without reading them and writing them back. Aggregates are done by the store too, without reading the rows.

```yomi script
use store

struct Hero { id: int = 0, name: str, gold: int }
struct Item { id: int = 0, owner: int, name: str }

const HEROES: store::Table<Hero> = store::Table { name: "hero" }
const ITEMS: store::Table<Item> = store::Table { name: "item" }

label start {
    let helped = @store::update_where(HEROES, store::lt("gold", 10), [store::add("gold", 50)])
    let id = @store::upsert(HEROES, Hero { id: 7, name: "Roy", gold: 0 })
    let total: int = @store::sum(HEROES, "gold")
    let richest: Option<int> = @store::max(HEROES, "gold")
    let by_name: list<(str, int)> = @store::count_by(ITEMS, "name")
    ${helped} ${id} ${total} ${richest} ${by_name}
    end
}
```

- `store::set(field, value)` puts a value, and `store::add(field, delta)` adds to a number. `@store::update_where` returns the number of rows it changed, and `@store::upsert` the `id` of the row (it replaces the row with the same `id`, or adds one). Both go in `@store::apply` as `store::update_where_op` and `store::upsert_op`.
- The aggregates are `@store::sum`, `@store::min`, `@store::max`, `@store::avg` and `@store::count_by`. The filter can be left out. The type of the value comes from where it goes, as in `let total: int`.
- There is no reading across tables (join). Collect the `id`s of one table and search with `store::one_of("owner", ids)`.

## Trying it with `yomi`

`yomi run`, `yomi repl`, `yomi debug` and `yomi dap` answer the stop points of `store` themselves. By default the store is an empty memory that is gone when the run ends. To keep the rows, pass an SQLite file with `--store`, or write it in `yomi.toml`.

```toml
[store]
path = "save/world.sqlite"
migrations = ["store/001_init.sql"]
```

The SQL of `migrations` runs in order, only the files not run yet (the file records how many ran in `PRAGMA user_version`). Create the tables there.

With the tables and their `struct`s in `[store.tables]`, the script can use only those tables, and before running, `yomi` checks that the columns of each table fit its `struct`. `store::Table { name: "…" }` can then name only those tables too (a typo is a compile error), and the editor completes the names.

```toml
[store.tables]
hero = "main::Hero"
item = "main::Item"
```

After adding a field to a `struct`, run `yomi store schema`. It compares the structs with the tables that `migrations` make, and writes the `CREATE TABLE` of missing tables and the `ALTER TABLE … ADD COLUMN` of missing columns; make it the next file of `migrations` (a file that already ran does not run again, even if you change it).

```sh
yomi store schema > store/002_add_title.sql
```

Differences SQL cannot fix, such as a column of another type, are reported as errors.

`yomi test` answers the stop points of `store` as it walks the branches. The store is the SQLite file of `[store]` copied into memory (empty if there is none), and each branch has its own copy, so a row added on one choice is not seen on the paths of the other choices. The file is never written. The `play` tools of MCP also keep a copy of the store for each state.

## Answering in Rust

The host adds `store` to the registry and wraps the store in a `StoreHost` ([`crates/yomi-store/examples/shop.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-store/examples/shop.rs), `cargo run -p yomi-store --example shop`).

```rust
let mut store = SqliteStore::open_in_memory()?;
store.migrate(MIGRATIONS)?;
let mut host = StoreHost::new(store);
```

At each stop point, ask `StoreHost::answer` first. At a stop point of `store`, it returns the answer (an `Input`).

```rust
let y = vm.run()?;
// A stop at a command of `store`: the store answers it
if let Some(answer) = host.answer(&reg, &y) {
    vm.resume(answer?)?;
    continue;
}
```

- To keep rows somewhere else (a server's API, files and so on), implement the `Store` trait. A store knows only tables, rows of cells and trees of conditions; `StoreHost` converts the script's types. `MemoryStore` is handy for tests.
- `StoreConfig` sets the most rows read at once, read-only access and the tables that can be used.
- Rows are not part of saves and do not go back on a rollback (like `persistent var`, they are state outside the script).
- `Store::snapshot` copies what a store holds into bytes, and `Store::restore` puts it back (to try each branch on its own).

## On the Web

`yomi-wasm` answers the stop points of `store` with SQLite in memory (`next` does not stop at them). Make the tables with `program.storeMigrate([...])`, keep the bytes of `program.storeExport()` in IndexedDB or the like, and bring them back next time with `program.storeImport(bytes)`.

The full rules are in the specification, `spec/packages/store.md`.
