# yomi-store

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-store/README.md) | 日本語

Yomi の台本から、表の行を台本の struct として取得・検索・保存するパッケージです。行をどこに置くかは、ホストが選びます。

```
use store

struct Hero { id: int = 0, name: str, hp: int, guild: Option<str> = None }

const HEROES: store::Table<Hero> = store::Table { name: "hero" }

label start {
    let r = @store::insert(HEROES, Hero { name: "ミナ", hp: 10, .. })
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
        Some(input) => vm.resume(input?)?,     // store のコマンドの停止
        None => { /* ほかの停止型のコマンド、または終わり */ }
    }
}
```

- 台本は SQL を書きません。行は、フィールドを列とする struct で、主キーは `id: int`（0 なら保存先が番号を振ります）。数・`bool`・`str`・それらの `Option`・引数のない列挙子は、そのまま列になり、ほかの値は JSON で保存します。
- 条件（`store::eq`・`store::ge`・`store::is_none`・`store::one_of`・`store::contains`・`store::and`・`store::or`・`store::not`）と並び（`store::asc`・`store::desc`）は問い合わせ型です。読み書きは台本を止め、`StoreHost` が答えます。
- 表は `store::Table<T>` の定数で書きます。行の型（`id: int` を持つ struct）は、台本のコンパイルで確かめます。
- 行を別の場所に置くには、trait `Store` を実装します。`MemoryStore` と、feature `sqlite`（既定で有効）の `SqliteStore` を同梱し、どちらも同じ結果を返します。どちらも Web（wasm32-unknown-unknown）で動きます。`Store::snapshot`・`Store::restore` で中身を写せるので、テストの分岐ごとに別の中身を持てます。
- 行はセーブに入らず、ロールバックでも戻りません（`persistent var` と同じ）。
- 書き込みの失敗は `Err(store::Error)` で台本に返り、読み出しの失敗は `Err` でホストに返ります。
- `@store::apply` は、複数の書き込み（`store::insert_op`・`store::update_op` など）を、すべて行うか、どれも行わないかで行います。
- `@store::update_where` は条件に当たる行の列を変え（`store::set`・`store::add`）、`@store::upsert` は行を置き換えるか足し、`@store::sum`・`@store::min`・`@store::max`・`@store::avg`・`@store::count_by` は列を集計します。
- `schema` モジュールは、struct から `CREATE TABLE` を作り、表と比べます。`TableSpec::typed` で表と struct を対応づけます。
- `yomi` コマンド（`yomi run`・`repl`・`debug`・`dap`）は、`store` に自分で答えます（既定は空のメモリ。`--store` か `yomi.toml` の `[store]` で SQLite のファイル。`[store.tables]` で表と struct を対応づけると実行の前に確かめ、`yomi store schema` が表を合わせる SQL を書きます）。SQLite を使うホストの例は `cargo run -p yomi-store --example shop` です。

仕様の全体は `spec/packages/store.md` にあります。

## ライセンス

MIT OR Apache-2.0
