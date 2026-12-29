# 10 データを保存する

`store` パッケージは、台本の `struct` を表の行として読み書きします。台本は SQL を書かず、リポジトリのように `@store::get`・`@store::find`・`@store::insert` などを呼びます。行をどこに置くか（SQLite・メモリ・自分の保存先）は、ホストが決めます。例は、勇者が店で品物を買う台本です（[`crates/yomi-store/examples/shop.script.yomi`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-store/examples/shop.script.yomi)）。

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

## 行と表

- 行は、`id: int` のフィールドを持つ `struct` です。フィールドが列になります。`id` が 0 の行を足すと、保存先が新しい `id` を振ります（`@store::insert` の戻り値）。
- 表は `store::Table<Hero>` の定数で書きます（`const HEROES: store::Table<Hero> = store::Table { name: "hero" }`）。`name` が表の名前で、`<Hero>` が行の型です。読む型は表から決まるので、`@store::get(HEROES, id)` は `Option<Hero>` を返します。
- 行の型に `id: int` がない・`struct` でないと、実行する前にコンパイルのエラー（`invalid_type_arg`）になります。
- 列に入るのは `int`・`float`・`str`・`bool`・中身のない `enum`・それらの `Option` です。ほかの型（`list`・`struct` など）は JSON の文字列で入ります。

## 読む・書く

| コマンド | 戻り値 | 意味 |
| --- | --- | --- |
| `@store::get(table, id)` | `Option<T>` | `id` の行 |
| `@store::find(table, filter:, order:, limit:, offset:)` | `list<T>` | 条件に当たる行（引数は名前つきで、すべて省ける） |
| `@store::count(table, filter)` | `int` | 条件に当たる行の数 |
| `@store::insert(table, value)` | `Result<int, store::Error>` | 行を足す |
| `@store::update(table, value)` | `Result<bool, store::Error>` | 同じ `id` の行を置き換える |
| `@store::delete(table, id)`・`@store::delete_where(table, filter)` | `Result<…, store::Error>` | 行を消す |

- 条件は `store::eq("owner", id)`・`store::ge("gold", 10)`・`store::contains("name", "剣")`・`store::is_none("guild")` などで作り、`store::and([…])`・`store::or([…])`・`store::not(…)` でつなぎます。並びは `store::asc("name")`・`store::desc("gold")` です。
- 書き込みの失敗（同じ `id` など）は `Err` で台本に返ります。読み出しの失敗（表がないなど）は、台本では扱えないので、ホストが受け取ります。
- 戻り値が `Result`・`Option` のラベルでは、呼び出しに `?` を付けて、失敗をそのまま返せます。

```yomi script
use store

struct Hero { id: int = 0, name: str, gold: int }

const HEROES: store::Table<Hero> = store::Table { name: "hero" }

label rename(id: int, name: str) -> Result<bool, store::Error> {
    let done = @store::update_where(HEROES, store::eq("id", id), [store::set("name", name)])?
    return Ok(done > 0)
}
```

## まとめて書く

お金を減らすことと品物を足すことは、両方とも行うか、どちらも行わないかにしたいものです。`@store::apply` は、`store::update_op`・`store::insert_op`・`store::delete_op`・`store::delete_where_op` で作った書き込みを順に行い、1 つでも失敗すれば、どれも行いません。

## 列だけを変える・集める

行を読んで書き戻さずに、条件に当たる行の列だけを変えられます。集計も、行を読まずに保存先で行います。

```yomi script
use store

struct Hero { id: int = 0, name: str, gold: int }
struct Item { id: int = 0, owner: int, name: str }

const HEROES: store::Table<Hero> = store::Table { name: "hero" }
const ITEMS: store::Table<Item> = store::Table { name: "item" }

label start {
    let helped = @store::update_where(HEROES, store::lt("gold", 10), [store::add("gold", 50)])
    let id = @store::upsert(HEROES, Hero { id: 7, name: "ロイ", gold: 0 })
    let total: int = @store::sum(HEROES, "gold")
    let richest: Option<int> = @store::max(HEROES, "gold")
    let by_name: list<(str, int)> = @store::count_by(ITEMS, "name")
    ${helped} ${id} ${total} ${richest} ${by_name}
    end
}
```

- `store::set(列, 値)` は値を入れ、`store::add(列, 差)` は数を足します。`@store::update_where` は変えた行の数を、`@store::upsert` は行の `id` を返します（同じ `id` の行があれば置き換え、なければ足します）。どちらも `store::update_where_op`・`store::upsert_op` で `@store::apply` に入れられます。
- 集計は `@store::sum`・`@store::min`・`@store::max`・`@store::avg`・`@store::count_by` です。条件は省けます。集計の値の型は、`let total: int` のように置き場所の型で決めます。
- 表をまたぐ読み方（join）はありません。片方の表の `id` を集めて、`store::one_of("owner", ids)` で探します。

## `yomi` で試す

`yomi run`・`yomi repl`・`yomi debug`・`yomi dap` は、`store` の停止点に自分で答えます。既定は空のメモリで、実行が終わると消えます。行を残すには、SQLite のファイルを `--store` で渡すか、`yomi.toml` に書きます。

```toml
[store]
path = "save/world.sqlite"
migrations = ["store/001_init.sql"]
```

`migrations` の SQL は、まだ行っていないものだけを順に行います（ファイルの `PRAGMA user_version` に、行った数を記録します）。表は、ここで作ります。

表と `struct` の対応を `[store.tables]` に書くと、台本が使える表はそれだけになり、実行の前に、表の列が `struct` に合うかを確かめます。`store::Table { name: "…" }` にも、ここに書いた表の名前しか書けなくなり（打ち間違いはコンパイルのエラー）、エディタが表の名前を補完します。

```toml
[store.tables]
hero = "main::Hero"
item = "main::Item"
```

`struct` にフィールドを足したら、`yomi store schema` を実行します。`migrations` を行ってできる表と比べて、足りない表の `CREATE TABLE` と列の `ALTER TABLE … ADD COLUMN` を書くので、次の `migrations` のファイルにします（すでに行ったファイルは、書き換えても行われません）。

```sh
yomi store schema > store/002_add_title.sql
```

列の型が違うなど、SQL で直せない違いは、エラーとして知らせます。

`yomi test` は、`store` の停止点に答えながら分岐をたどります。保存先は `[store]` の SQLite のファイルをメモリに写したもの（なければ空）で、分岐ごとに別の写しを持つので、ある選択肢で足した行は、ほかの選択肢の経路には見えません。ファイルには書きません。MCP の `play` も、状態ごとに保存先の写しを持ちます。

## Rust で答える

ホストは、登録表に `store` を足し、保存先を `StoreHost` に包みます（[`crates/yomi-store/examples/shop.rs`](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-store/examples/shop.rs)、`cargo run -p yomi-store --example shop`）。

```rust
let mut store = SqliteStore::open_in_memory()?;
store.migrate(MIGRATIONS)?;
let mut host = StoreHost::new(store);
```

停止点ごとに、まず `StoreHost::answer` に聞きます。`store` の停止点なら、答え（`Input`）が返ります。

```rust
let y = vm.run()?;
// A stop at a command of `store`: the store answers it
if let Some(answer) = host.answer(&reg, &y) {
    vm.resume(answer?)?;
    continue;
}
```

- 行をほかの場所（サーバーの API・ファイルなど）に置くには、`Store` トレイトを実装します。保存先が知るのは表とセルの行と条件の木だけで、台本の型は `StoreHost` が変換します。`MemoryStore` は、テストに使えます。
- `StoreConfig` で、読み出す行の数の上限・読み出しだけ・使える表を決められます。
- 行はセーブに入らず、ロールバックでも戻りません（`persistent var` と同じく、台本の外の状態です）。
- 保存先の中身は、`Store::snapshot` でバイト列に写し、`Store::restore` で戻せます（分岐ごとに試すとき）。

## Web で使う

`yomi-wasm` は、メモリの SQLite で `store` の停止点に答えます（`next` は止まりません）。表は `program.storeMigrate([...])` で作り、中身は `program.storeExport()` のバイト列を IndexedDB などに残して、次に `program.storeImport(bytes)` で戻します。

決まりの全体は、仕様書の `spec/packages/store.md` にあります。
