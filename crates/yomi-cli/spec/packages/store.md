# パッケージ `store`（yomi-store）

安定度：`experimental`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

台本から、保存先（SQLite・メモリ・ホストが用意したもの）の表の行を、台本の `struct` として読み書きする。

`yomi-std` の標準パッケージではない。台本では `use store` と書く。ホストは `yomi_store::register` で登録し、停止型のコマンドに `StoreHost` で答える。

## 例

```
use store

struct Hero { id: int = 0, name: str, hp: int, guild: Option<str> = None }

const HEROES: store::Table<Hero> = store::Table { name: "hero" }

label start {
    let r = @store::insert(HEROES, Hero { name: "ミナ", hp: 10, .. })
    let strong = @store::find(HEROES, filter: store::and([store::ge("hp", 8), store::is_none("guild")]), order: [store::desc("hp")], limit: Some(5))
    let one = @store::get(HEROES, r.unwrap_or(0))
    let left = @store::count(HEROES)
    let total: int = @store::sum(HEROES, "hp")
}

label rename(id: int) -> Result<bool, store::Error> {
    let done = @store::update(HEROES, Hero { id: id, name: "ロイ", hp: 10, .. })?
    @store::delete_where(HEROES, store::lt("hp", 1))?
    return Ok(done)
}
```

## 規則

- **補足**：台本は、表ごとの取得・保存・条件検索（リポジトリ）だけを使い、SQL を書かない。台本の書き方は、保存先によらず同じ。
- 保存先は、Rust の trait `Store` で差し替える（下の「ホスト（Rust）」）。`yomi-store` は、`MemoryStore`（メモリ）と、feature `sqlite`（既定で有効）の `SqliteStore` を持つ。 <!-- rule: pkg-store.store-trait -->
- 読み書きは、停止型のコマンドである（台本は止まり、ホストが保存先に問い合わせて、`resume` で値を返す）。そのため、`fn` の中では呼べない。条件と並びを作るコマンドは、問い合わせ型で、`fn` の中でも呼べる。 <!-- rule: pkg-store.stop-commands -->
- **保存先は、セーブに入らない**。パッケージは状態スライスを持たない（`State = ()`）。保存先は、`persistent var` と同じく、すべてのセーブで共有する外の世界として扱う。停止点を戻しても（ロールバック）、書き込みは残る。巻き戻したい値は、`save var` に置く。 <!-- rule: pkg-store.not-in-save -->
- **補足**：停止型なので、読んだ値は、ホストが返した入力である（`input::text` と同じ）。リプレイ・golden テスト・分岐の探索では、保存先を `MemoryStore` にして、毎回同じ中身から始めれば、同じ結果になる。分岐ごとに保存先を分けるには、写し（`Store::snapshot`・`restore`。下の「ホスト（Rust）」）を使う。
- **持たないもの**：1 つの停止点は、1 つの読み書き。停止点をまたぐトランザクションは持たない（セーブで途中が切れるため）。

## 型

| 型 | 種類 | 中身 |
| --- | --- | --- |
| `store::Table<T>` | `struct` | 表。`name: str`（表の名前）。`T` は行の型で、値には入らない（型の検査だけに使う） |
| `store::Filter` | `struct` | 行の条件。中身は非公開（下のコマンドで作る） |
| `store::Order` | `struct` | 1 つの列による並び。中身は非公開（`store::asc`・`store::desc` で作る） |
| `store::Error` | `struct` | `kind: store::ErrorKind`, `message: str`（保存先の説明。文面は決めない） |
| `store::ErrorKind` | `enum` | `Conflict`（同じ一意の値の行がある）・`Invalid`（保存できない値・表の名前の誤り・`id: int` のない型・読むだけの保存先）・`Unavailable`（保存先に届かない） |
| `store::Write` | `struct` | 値として作った書き込み。中身は非公開（`store::insert_op` などで作る） |
| `store::WriteOp` | `enum` | `store::Write` の書き込み（パッケージの中で使う） |
| `store::Assign` | `struct` | 1 つの列の変え方。中身は非公開（`store::set`・`store::add` で作る） |
| `store::AssignOp` | `enum` | `store::Assign` の変え方（パッケージの中で使う） |
| `store::Cell` | `enum` | `Null`・`Int(int)`・`Float(float)`・`Text(str)`（パッケージの中で使う） |
| `store::Cmp` | `enum` | `Eq`・`Ne`・`Lt`・`Le`・`Gt`・`Ge`（パッケージの中で使う） |
| `store::FilterOp` | `enum` | `store::Filter` の手順（パッケージの中で使う） |

## コマンド

条件と並び（問い合わせ型）：

| コマンド | 種類 | 引数 | 意味 |
| --- | --- | --- | --- |
| `store::all` | 問い合わせ | なし | どの行にも当たる条件 |
| `store::eq` | 問い合わせ | `field: str`, `value: T` | 列が `value` と等しい。`T` は `Serializable`。`value` は、数・`bool`・`str`・それらの `Option`・引数のない列挙子（ほかは実行時エラー `store.not_a_cell`） |
| `store::ne` | 問い合わせ | `field: str`, `value: T` | 等しくない |
| `store::lt` | 問い合わせ | `field: str`, `value: T` | より小さい |
| `store::le` | 問い合わせ | `field: str`, `value: T` | 以下 |
| `store::gt` | 問い合わせ | `field: str`, `value: T` | より大きい |
| `store::ge` | 問い合わせ | `field: str`, `value: T` | 以上 |
| `store::is_none` | 問い合わせ | `field: str` | 列に値がない |
| `store::one_of` | 問い合わせ | `field: str`, `values: list<T>` | 列が `values` のどれかと等しい（空なら、どの行にも当たらない） |
| `store::contains` | 問い合わせ | `field: str`, `part: str` | 文字列の列が `part` を含む（大小を区別する） |
| `store::and` | 問い合わせ | `filters: list<store::Filter>` | すべてに当たる（空なら、すべての行） |
| `store::or` | 問い合わせ | `filters: list<store::Filter>` | どれかに当たる（空なら、どの行にも当たらない） |
| `store::not` | 問い合わせ | `filter: store::Filter` | 当たらない |
| `store::asc` | 問い合わせ | `field: str` | 列の昇順 |
| `store::desc` | 問い合わせ | `field: str` | 列の降順 |

- 比べ方：数は値で（`int` と `float` も比べる）、文字列はバイトの順で比べる。値のない列は、どの比べ方（`eq`・`ne` を含む）にも当たらず、`not` を付けても当たらない（SQL と同じ 3 値の論理）。値のない列を探すときは、`store::is_none` を使う。 <!-- rule: pkg-store.query.compare -->
- 並び：昇順では、値のない列が先、次に数、次に文字列。並びの列がすべて等しい行は、`id` の昇順。 <!-- rule: pkg-store.query.order -->

読み書き（停止型）：

| コマンド | 種類 | 引数 | 意味 |
| --- | --- | --- | --- |
| `store::get` | 停止 | `table: store::Table<T>`, `id: int` | `id` の行を `Option<T>` で返す |
| `store::find` | 停止 | `table: store::Table<T>`, `filter: store::Filter = store::all()`, `order: list<store::Order> = []`, `limit: Option<int> = None`, `offset: int = 0` | 条件に当たる行を、並びの順に、`offset` 件を飛ばして、多くて `limit` 件（とホストの上限）、`list<T>` で返す |
| `store::count` | 停止 | `table: store::Table<T>`, `filter: store::Filter = store::all()` | 条件に当たる行の数（`int`） |
| `store::insert` | 停止 | `table: store::Table<T>`, `value: T` | 行を足す。`id` が 0 なら、保存先が、表のどの `id` より大きい番号を振る。`Result<int, store::Error>` で、振った（または渡した）`id` を返す。同じ `id` があれば `Conflict` |
| `store::update` | 停止 | `table: store::Table<T>`, `value: T` | 同じ `id` の行を置き換える。`Result<bool, store::Error>`。行がなければ `Ok(false)` |
| `store::delete` | 停止 | `table: store::Table<T>`, `id: int` | 行を消す。`Result<bool, store::Error>`。行がなければ `Ok(false)` |
| `store::delete_where` | 停止 | `table: store::Table<T>`, `filter: store::Filter` | 条件に当たる行を消し、`Result<int, store::Error>` で消した数を返す |

まとめて書く：

| コマンド | 種類 | 引数 | 意味 |
| --- | --- | --- | --- |
| `store::insert_op` | 問い合わせ | `table: store::Table<T>`, `value: T` | 行を足す書き込み（`store::Write`）。`T` は `Serializable` |
| `store::update_op` | 問い合わせ | `table: store::Table<T>`, `value: T` | 同じ `id` の行を置き換える書き込み |
| `store::delete_op` | 問い合わせ | `table: store::Table<T>`, `id: int` | 行を消す書き込み |
| `store::delete_where_op` | 問い合わせ | `table: store::Table<T>`, `filter: store::Filter` | 条件に当たる行を消す書き込み |
| `store::apply` | 停止 | `writes: list<store::Write>` | 順に行い、`Result<list<int>, store::Error>` を返す。結果は書き込みごとに、足した `id`・置き換えた数（0 か 1）・消した数。1 つでも失敗すれば、どれも行わず `Err` |

- `insert_op`・`update_op` は、作るときに値を行に直す。`id: int` を持つ `struct` でなければ、その場で実行時エラー `store.no_id`。表の名前の誤りも、その場で `store.invalid_name`。 <!-- rule: pkg-store.ops.built-as-rows -->
- `update_op` で行がないのは失敗ではない（結果が 0）。 <!-- rule: pkg-store.ops.update-missing-row -->
- 1 回の `apply` の書き込みの数は、ホストの上限（`StoreConfig::max_writes`。既定 1000）まで。超えれば `Err(Invalid)`。 <!-- rule: pkg-store.ops.limit -->
- 書き込みを値にするので、停止点は 1 つのまま。停止点をまたぐトランザクションは持たない。 <!-- rule: pkg-store.ops.one-stop -->

部分更新と upsert：

| コマンド | 種類 | 引数 | 意味 |
| --- | --- | --- | --- |
| `store::set` | 問い合わせ | `field: str`, `value: T` | 列に `value` を入れる変え方（`store::Assign`）。`T` は `Serializable`。値は `eq` と同じ（ほかは `store.not_a_cell`） |
| `store::add` | 問い合わせ | `field: str`, `delta: T` | 列に `delta` を足す変え方。`T` は `Ord`。`int`・`float` でなければ実行時エラー `store.not_a_number`。値のない列は、値のないまま |
| `store::update_where` | 停止 | `table: store::Table<T>`, `filter: store::Filter`, `assigns: list<store::Assign>` | 条件に当たる行の列を変え、`Result<int, store::Error>` で変えた行の数を返す |
| `store::upsert` | 停止 | `table: store::Table<T>`, `value: T` | 同じ `id` の行があれば置き換え、なければ足す。`Result<int, store::Error>` で `id` を返す（0 なら新しく振った番号） |
| `store::update_where_op` | 問い合わせ | `table: store::Table<T>`, `filter: store::Filter`, `assigns: list<store::Assign>` | `update_where` の書き込み（`apply` の結果は、変えた行の数） |
| `store::upsert_op` | 問い合わせ | `table: store::Table<T>`, `value: T` | `upsert` の書き込み（`apply` の結果は `id`） |

- `assigns` で `id` を変える・同じ列を 2 回変えるのは `Err(Invalid)`。`assigns` が空なら、何も変えず、条件に当たる行の数を返す。 <!-- rule: pkg-store.assigns.invalid -->

集計（停止型）：

| コマンド | 種類 | 引数 | 意味 |
| --- | --- | --- | --- |
| `store::sum` | 停止 | `table: store::Table<U>`, `field: str`, `filter: store::Filter = store::all()` | 列の合計を `T`（`int` か `float`。制約 `Ord`）で返す。行がなければ 0 |
| `store::min` | 停止 | `table: store::Table<U>`, `field: str`, `filter: store::Filter = store::all()` | 列の最小を `Option<T>`（制約 `Ord`）で返す。並びは `asc` と同じ |
| `store::max` | 停止 | `table: store::Table<U>`, `field: str`, `filter: store::Filter = store::all()` | 列の最大を `Option<T>` で返す |
| `store::avg` | 停止 | `table: store::Table<T>`, `field: str`, `filter: store::Filter = store::all()` | 列の平均を `Option<float>` で返す |
| `store::count_by` | 停止 | `table: store::Table<U>`, `field: str`, `filter: store::Filter = store::all()` | 列の値ごとの行の数を `list<(T, int)>`（制約 `Key`）で、値の昇順に返す（`group by`） |

- `sum`・`min`・`max`・`count_by` の `T` は列の型で、呼び出しの位置で求められる型から決める（`let total: int = @store::sum(HEROES, "hp")`）。`U` は行の型で、`table` から決める。 <!-- rule: pkg-store.aggregate.type -->
- 値のない列は、どの集計でも除く。値がひとつもなければ、`sum` は 0、`min`・`max`・`avg` は `None`。 <!-- rule: pkg-store.aggregate.missing-values -->
- 型が合わない（`sum` の `T` が数でない、列の値が `T` に読めない）・`int` の合計があふれるのは、読み出しの失敗（ホストへ）。 <!-- rule: pkg-store.aggregate.type-mismatch -->

- 表を受けるコマンドは、型引数 `T`（制約 `Serializable`）を持つ（[host の 2.4c](../host/02-registry.md#24c-型引数を持つ停止型)）。`T` は `table` の型から決まる（`get`・`find` の戻り値の型も `T` による）。`T` が決まらなければ `cannot_infer_type`。 <!-- rule: pkg-store.generic-commands -->
- **失敗**：書き込み（`insert`・`update`・`delete`・`delete_where`・`update_where`・`upsert`・`apply`）の失敗は、`Err(store::Error)` で台本に返る（一意の制約など、遊びの中で起きうるため）。読み出し（`get`・`find`・`count` と集計）の失敗（表がない・保存先に届かない・列が型に合わない）は、台本に返らず、`StoreHost::answer` がホストに `Err` を返す（台本の誤りか、ホストの準備の誤りなので）。VM は止まったままで、ホストが続け方を決める。 <!-- rule: pkg-store.failure -->

## 表と型の対応

- 1 つの表は、台本の `struct` 1 つと対応する。行の列は、`struct` のフィールドと名前で対応する。 <!-- rule: pkg-store.table.struct -->
- **補足**：台本は、表を `store::Table<T>`（表の名前と行の型 `T`）で表し、定数に置く：

```
const HEROES: store::Table<Hero> = store::Table { name: "hero" }
```

- 主キーは、`id: int` のフィールド。`store::Table<T>` の `T` は、型引数を持たない、`id: int` を持つ `struct` でなければならない。外れればコンパイル時のエラー `invalid_type_arg`（[language の 13.5](../language/13-diagnostics/05-codes.md)）。`T` が型引数（`fn` の型引数など）のままのときは検査できないので、実行時に、書き込みは `Err`（`Invalid`）、読み出しはホストへの `Err`（上の「失敗」）。`yomi` コマンドでは、`[store.tables]` に書いた型の抜けも、`yomi check` と LSP が先に知らせる（[host の 6.22.5](../host/06-cli/22-project.md#6225-誤り)）。`[store.tables]` があれば、`name` にはそこに書いた表の名前だけを書ける（`value_not_allowed`。LSP が補完する。ホストは `Registry::allowed_field_values` で同じことができる。[host の 2.5](../host/02-registry.md#25-rust-の型と-yomi-の型の対応)）。 <!-- rule: pkg-store.table.primary-key -->
- 列の値（**セル**）と型の対応： <!-- rule: pkg-store.table.cells -->

| Yomi の型 | セル | SQLite の列 |
| --- | --- | --- |
| `int` | 整数 | `INTEGER` |
| `float` | 浮動小数点数 | `REAL` |
| `bool` | 整数（0 か 1） | `INTEGER` |
| `str` | 文字列 | `TEXT` |
| `Option<T>`（T が上の型か、引数のない `enum`） | 値がない（`NULL`）か、T のセル | 同じ（`NULL` を許す） |
| 引数のない列挙子だけの値 | 文字列（列挙子の名前） | `TEXT` |
| それ以外（`list`・`map`・`struct`・引数のある列挙子・`fixed`・`char`・タプル） | 文字列（`json::to_string` と同じ形の JSON） | `TEXT` |

- 読むとき、表にない列のフィールドは、既定値（[language の 3.4](../language/03-items/04-structs-enums.md)）があればそれ、`Option` なら `None`、ほかは失敗。`struct` にない列は無視する。値のないセル（`NULL`）は、`Option` でないフィールドでは、ない列と同じに扱う。読み方は、`json::from_str`（[packages/json.md](json.md)）と同じ規則による。 <!-- rule: pkg-store.table.missing-column -->
- **ホストの責務**：表の作り方（作成・変更）は、ホストの責務。台本からは作らない（`SqliteStore::migrate`）。`struct` から表の定義を作る・ずれを確かめるには、`schema` モジュール（下の「ホスト（Rust）」）を使う。`yomi` コマンドでは、`yomi.toml` の `[store.tables]` に表と型を書くと、`yomi store schema` が SQL を書き出し、実行の前にずれを確かめる（[host/06-cli/24-store.md](../host/06-cli/24-store.md)）。
- 表・列の名前は、`[A-Za-z_][A-Za-z0-9_]*`。外れた列の名前を条件・並びに渡すと、実行時エラー `store.invalid_name`。外れた表の名前は、失敗（`Invalid`）。 <!-- rule: pkg-store.table.names -->

## ホスト（Rust）

| 項目 | 意味 |
| --- | --- |
| `register(reg)` | パッケージ `store` を登録する |
| `trait Store` | 保存先。`get`・`find`・`count`・`insert`・`update`・`delete`・`delete_where` を持ち、セル（`Cell`）の行（`Record = Vec<(String, Cell)>`）だけを扱う（台本の型を知らない）。条件は木の形の `Condition`、探し方は `Query { filter, order, limit, offset }` で受ける。失敗は `store::Error` と同じ `Error` |
| `Store::update_where`・`upsert`・`aggregate`・`count_by` | 部分更新（`&[AssignOp]`。`AssignOp::Set`・`Add`）・upsert・集計（`Aggregate::{Sum, Min, Max, Avg}`。`Cell` を返す。行がなければ `Cell::Null`）・グループごとの数（`Vec<(Cell, i64)>`。値のないセルは数えない。並びは「並び」の規則）。既定の実装（`find`・`update`・`insert` を使う）を持つので、実装しなくてもよい。`MemoryStore`・`SqliteStore` は自前で行う（SQLite は 1 つの文） |
| `Store::columns(table)` | 表の列（`Vec<StoredColumn>`。名前・型の親和性・`NULL` を許すか・主キーか・`DEFAULT` を持つか）。表がなければ空。列を持たない保存先は `None`（既定。表の検査をしない） |
| `Store::apply(&[Change])` | 書き込み（`Change::Insert`・`Update`・`Delete`・`DeleteWhere`・`UpdateWhere`・`Upsert`。`#[non_exhaustive]`）を順に、すべて行うか、どれも行わないかで行う（保存先が保証する）。`apply_one(store, change)` は、1 つの書き込みを 1 行ずつのメソッドで行う（トランザクション・写しで全体を守る実装のため）。`MemoryStore` は写しに行って入れ替え、`SqliteStore` は 1 つのトランザクションで行う |
| `StoreHost::new(store)`・`with_config(store, config)` | 停止型のコマンドに答える。`answer(&registry, &yield)` は、`store` の停止なら `Some(Result<Input, Error>)`、ほかの停止なら `None`。`answer_stop(&registry, command, &args, type_arg)` は、停止を部分で受ける同じもの（REPL の `ReplYield::Stop` など）。`handles(&registry, &yield)` は、`store` の停止か |
| `Store::snapshot()`・`restore(&bytes)` | 保存先の中身の写し（`Option<Vec<u8>>`。写せない保存先は `None`（既定））と、写しへの置き換え（既定は `Err(Invalid)`）。分岐の探索で、分岐ごとに保存先を分けるため。`MemoryStore` は自前のバイト列、`SqliteStore` は SQLite のファイルのバイト列（`sqlite3_serialize`）。`restore` は、ほかの保存先の写しを受けると `Err(Invalid)` |
| `impl Store for Box<S>` | 箱に入れた保存先（`Box<dyn Store + Send>` など）も保存先。実行のときに保存先を選ぶホストのため |
| `StoreConfig` | `max_rows`（`find` の件数の上限。既定 1000）・`max_writes`（`apply` の書き込みの数の上限。既定 1000）・`read_only`（書き込みを `Invalid` にする）・`tables`（使ってよい表。`Vec<TableSpec>`。空なら制限なし。`TableSpec::any(name)` はどの型でも、`TableSpec::typed(name, "main::Hero")` はその `struct` だけを読み書きでき、最初に使うときに `Store::columns` で列が型に合うかを確かめる。合わなければ `Invalid`）・`max_value_bytes`（返す値の大きさの上限。既定 1 MiB。`VmConfig::max_value_bytes` に合わせる） |
| `MemoryStore` | メモリに持つ。表は、最初の行を足したときにできる。行のない表を読むと、行は返らない。比べ方・並びは `SqliteStore` と同じ |
| `SqliteStore::open(path)`・`open_in_memory()`・`from_connection(conn)` | SQLite に持つ（feature `sqlite`。rusqlite）。Web（wasm32-unknown-unknown）でも使える（ファイルは持てないので `open_in_memory`。残すには `snapshot` のバイト列をホストが保存する）。表は `id INTEGER PRIMARY KEY` を持つ。`connection()` で接続を借りる |
| `SqliteStore::migrate(&[sql])` | 表を作る・変える。`PRAGMA user_version` の次の手順から、手順ごとにトランザクションで流し、`user_version` を進める |
| `schema::columns(types, name)`・`create_table(table, &columns)`・`diff(table, &want, have)` | 型の宣言（`Program::types()`）の `struct` から、行の型になれない理由（`row_type_problem` → `Option<RowTypeProblem>`。`NotFound`・`NotStruct`・`Generic`・`NoId`）・列（`Column`）・`CREATE TABLE` の文・保存先の列との違い（`SchemaDiff`：足す SQL の `statements`、足すものの名前の `missing`、直せない違いの `problems`）を作る。列の型は [host/06-cli/24-store.md](../host/06-cli/24-store.md) の表のとおり |

- **ホストの責務**：非同期の保存先：`Store` は同期である。非同期のホスト（`yomi-runs` など）は、停止の知らせを受けたまま VM を休ませ、自分の処理の結果で `resume` する（`Yield::Stop` の `args` と `type_arg` から、自分で行を読み書きする）。
- **補足**：`yomi` コマンド：`run`・`repl`・`debug`・`dap` は、`store` の停止点に自分で答える（既定は空のメモリ、`--store` か `yomi.toml` の `[store]` で SQLite。[host/06-cli/03-run.md](../host/06-cli/03-run.md) の「保存先」）。`yomi.toml` の `[store.tables]` で使える表と型を決め、実行の前に表を確かめる。`test` は、分岐ごとに保存先の写しを持って答える（`[store]` の SQLite のファイルから始め、ファイルには書かない。[host/06-cli/17-test.md](../host/06-cli/17-test.md)）。MCP の `play` も、状態ごとに写しを持つ（[host/06-cli/11-mcp.md](../host/06-cli/11-mcp.md)）。
- **補足**：仕事の量：停止型なので、保存先の時間は数えない（ホストの責務）。返す値は、値の大きさの上限の検査を受ける。条件を作るコマンドは数えない。
- **補足**：`yomi-store` は `std` が要る。Web（wasm32-unknown-unknown）では、`MemoryStore` も `SqliteStore` も使える。`yomi-wasm` は、`SqliteStore` のメモリの DB で答える（[host/16-wasm.md](../host/16-wasm.md)）。

## エラーコード

| コード | 引数 | 意味 |
| --- | --- | --- |
| `store.invalid_name` | `name` | 列の名前が `[A-Za-z_][A-Za-z0-9_]*` でない |
| `store.no_id` | `type` | 書き込みの値が、`id: int` を持つ `struct` でない（`T` が型引数のままで、コンパイル時に確かめられなかったとき） |
| `store.not_a_cell` | `type` | 条件の値が、列と比べられる型でない |
| `store.not_a_number` | `type` | `store::add` の値が `int`・`float` でない |
