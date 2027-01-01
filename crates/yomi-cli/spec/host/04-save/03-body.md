## 4.3 本体

```rust
struct SaveBody {
    position: Position,                     // 4.4
    vars: Vec<SavedValue>,                  // 変数の値（スキーマ表の変数表の順。下の「スキーマ表」）
    slices: Vec<SavedSlice>,                // パッケージの状態スライス
    locals: Vec<SavedLocal>,                // いまのラベルのローカル変数（スロット、名前、保存したときの型、値）
    frames: Vec<FrameBody>,                 // コールスタック
    visited: Vec<(Name, Name)>,             // 入ったラベル（モジュール、ラベル）
    once_done: Vec<(Name, Name, Name)>,     // 選ばれた once の選択肢（モジュール、ラベル、安定 ID）
    rng: [u64; 4],                          // 乱数の状態（主の系列）
    history: Vec<StopRecord>,               // 停止点の履歴
    prints: Vec<LabelPrint>,                // 位置の解決に使う、いまのラベルの停止点の指紋（4.4）
    rules: Vec<(Name, u32)>,                // パッケージの規則の版（パッケージ名、`Package::RULES_VERSION`）
    blocks: Vec<BlockEntry>,                // `call` のブロックを実行している所（添字、ブロックを持つフレームの添字）
    idle: bool,                             // 待機中のセーブ
    host_entry: bool,                       // 停止点が、ホストが始めたラベル（`start_label`）の中か
    rng_seed: u64,                          // 名前つきの乱数の系列を作る種
    rng_streams: Vec<(Name, [u64; 4])>,     // 名前つきの乱数の系列（名前の昇順）
    replay: Option<ReplayBody>,             // 反復子を持ったまま止まっているときの、再生の記録（下の「再生の記録」）
    fibers: FibersBody,                     // ファイバーとチャネル（下の「ファイバー」）
    shown: Option<Shown>,                   // 停止点が見せていたもの（下の「停止点が見せていたもの」）。待機中は None
}
```

- `position`：保存した停止点（[4.4](04-position.md)）。 <!-- rule: save.field.position -->
- `vars`：保存する変数の値。スキーマ表の変数表（下の「スキーマ表」）の項目ごとに 1 つ、同じ順に並べる（名前は持たない。数が変数表と合わなければ、壊れているとみなす）。変数表は、`save var`（モジュールの宣言の順）と、ホストが宣言した `Kind::Save` の変数（[2.7](../02-registry.md#27-変数の宣言)。登録の順）である。**`persistent var` と `Kind::Persistent` の変数は入れない**（[4.5](05-persistent.md)）。値は、`int`・`float`・`fixed`（内部の `i64`）・`bool`・`char`（Unicode のスカラー値）・`str` と、複合値（`list`・`map`・`Option`・`Result`・`struct`・`enum`・タプル。入れ子を含む。ホストが登録した `struct`・`enum` も）。複合値は、後置の節の列（先に中身、後ろに親）として保存し、ロードは、再帰せずに（明示のスタックで）読む。入れ子の深さは 64 までで、超える・節の数が合わない値は、壊れているとみなす。移植性の規則に従う（整数は `i64`、`float` は有限の値だけ）。値の節の形は、下の「値の節」のとおり。 <!-- rule: save.field.vars -->
- `slices`：パッケージの状態スライス（[3.2](../03-packages.md#32-状態スライス)）。`SavedSlice { name, version, bytes }` の並びで、`name` はパッケージ名、`version` は保存したときの `Package::VERSION`、`bytes` は `State` を `postcard` で直列化したもの。登録の順に並べる。`State` が `()` のパッケージは、入れない。 <!-- rule: save.field.slices -->
- `locals`・フレームのローカル変数：関数の値は、関数の名前と捕まえた値で入れる（下の「関数の値」）。反復子（`Iter<T>`）を含む型の変数と、反復子を捕まえたラムダの値は、値を入れない（ロードでは既定の値。型の変化も調べない）。停止点より後でそれを使う（停止点で生きている）ときは、`replay` で戻す（下の「再生の記録」）。 <!-- rule: save.field.locals -->
- `frames`：コールスタックの各フレーム（底が最初の呼び出し元）。フレームは、呼び出し元のラベル（モジュール・ラベル）、呼び出し行の位置（[4.4](04-position.md) の `id`・`hash`・`ordinal`。`id` は `call` に書いた安定 ID（[台本DSL の 1.4](../../dsl/script/01-lines.md#14-安定-id)）で、書いていない `call` と、`yield` の行（[language の 10.3](../../language/10-labels.md#103-ブロックを受け取るラベル)）は持たない）、そのラベルのすべての `call` 行と `yield` 行の `hash` の列（`calls`。台本の順）、ローカル変数、そのラベルに入ったときの最後の流れの番号（`from`。下の「ファイバー」）を持つ。`hash` の入力は、下の「ハッシュの入力」のとおり。 <!-- rule: save.field.frames -->
- `blocks`：`call` のブロック（[language の 10.3](../../language/10-labels.md#103-ブロックを受け取るラベル)）を実行している所の並び。`entry` は `frames` の添字（現在の位置は `frames` の長さ）、`owner` は、そのブロックを書いた `call` のフレーム（ブロックを持つラベルのフレーム）の添字。ブロックを実行している所は、ラベルが `owner` と同じで、ローカル変数を持たない（`locals` は空。持ち主のものを使う）。ブロックを実行している所のすぐ下は `yield` の行のフレーム、その下は、持ち主か、同じ持ち主のブロックを実行している所でなければならない（そうでなければ壊れているとみなす）。 <!-- rule: save.field.blocks -->
- `visited`・`once_done`：台本の `visited()` と、選択肢の `once`（[language の 11.3](../../language/11-stops-fibers/03-seen.md)、[台本DSL の 1.6](../../dsl/script/01-lines.md#16-コア言語の構文の台本dslでの違い)）のための状態。`visited` は入ったラベルの集合、`once_done` は選ばれた `once` の選択肢の集合である。ロールバックで、元に戻る。ロードでは、停止点の引数を作り直す前に復元する。台本から消えたラベルのものは、捨てる。 <!-- rule: save.field.visited-once -->
- `rng`：乱数（[language の 12.8](../../language/12-builtins/08-functions.md)）の状態（`u64` が 4 つ）。保存するのは、**いまの停止点の引数を求め始めたときの状態**である。ロードは、停止点の引数を作り直す（[4.6](06-load.md)）。そのとき `${random(…)}` のように、引数の中で乱数を引く台本でも、保存したときと同じ値になり、作り直したあとの乱数の状態が、保存したときと同じになる。0 だけの状態は、壊れているとみなす。 <!-- rule: save.field.rng -->
- `rng_seed`：名前つきの乱数の系列を作るときの種（保存した VM の `VmConfig::seed`）。ロードした VM は、ロードのあとに初めて使う系列も、この種から作る（ロードする VM の `seed` によらない）。 <!-- rule: save.field.rng-seed -->
- `rng_streams`：名前つきの乱数の系列（[3.3](../03-packages.md#33-コマンドから見える状態)）の状態。名前の昇順に並べる。作られた系列だけを入れる。`rng` と同じく、いまの停止点の引数を求め始めたときの状態を保存する。名前が 1〜64 バイトでない・名前が重なる・65 個以上・0 だけの状態は、壊れているとみなす。 <!-- rule: save.field.rng-streams -->
- `history`：通過した停止点の記録（下）。新しい `history_limit` 件まで。ロールバック用のスナップショットは含めない。 <!-- rule: save.field.history -->
- `idle`：待機中（[1.4b](../01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）に保存したセーブなら真。真のとき、`position` は空の位置（モジュール・ラベル・`id` が空、`hash` と `ordinal` が 0）、`locals`・`frames`・`prints`・`blocks` は空で、ロードは位置の解決（[4.4](04-position.md)）をせずに、VM を待機中にする。`fibers` は、番号の続き（`last`・`seq`・`last_channel`）だけを持つ。 <!-- rule: save.field.idle -->
- `host_entry`：保存した停止点が、ホストが `start_label`（[1.4b](../01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）で始めたラベル（とその `call` の先）の中なら真。ロードした VM は、そのラベルの末尾で `Yield::Returned` を返す。 <!-- rule: save.field.host-entry -->
- `prints`：位置の解決（[4.4](04-position.md)）に使う指紋。保存した停止点のラベル 1 つ分の `LabelPrint`（ラベルの停止点を台本の順に並べた列）。コールスタックのフレームの呼び出しの位置は、フレームごとの `calls`（上）で解決する（[4.4](04-position.md)）。 <!-- rule: save.field.prints -->
- `rules`：登録されていた全パッケージの、規則の版（[3.1](../03-packages.md#31-パッケージ) の `RULES_VERSION`）。登録の順。状態を持たないパッケージも入れる。ロードで、今の値と比べる（[4.6](06-load.md)）。 <!-- rule: save.field.rules -->
- セーブの本体の形式の版数は 41。`persistent var` と通過済みの停止点と永続スライスは、含まない。 <!-- rule: save.format-version -->

### 記録

本体・スキーマ表・永続データの `struct` は、**記録**として書く。欄の個数を先に書くので、欄を末尾に足しても、前のセーブを読める。

例：欄が 2 つの記録 `{ name: "a", count: 1 }` は、`02`（個数）・`01 61`（`name`）・`01`（`count`）の 4 バイト。あとの版で 3 つ目の欄を足しても、この 4 バイトは読めて、3 つ目は既定値になる。

- 記録は、欄の個数（`uvarint`）と、宣言の順に並べた欄で書く。列（`Vec`）の要素の記録も、それぞれが個数を持つ。 <!-- rule: record.layout -->
- 個数が足りない記録は、足りない欄を既定値にする。既定値は、[4.2](02-structure.md) の「追補の一覧」に書いたもの。 <!-- rule: record.missing-fields -->
- その形式の版数の追補 0 からある欄が足りない記録は、壊れているとみなす（`Corrupt`）。 <!-- rule: record.base-fields -->
- 個数が、知っている欄の数より多い記録は、壊れているとみなす（`Corrupt`）。新しい Yomi のセーブは、その前に追補の番号で断る（[4.2](02-structure.md)）。 <!-- rule: record.too-many-fields -->
- 列挙（値の節・`SelectWait`・`SavedEnd`・`TypeDef`）は、番号と中身で書き、個数を持たない。タプルと配列は、要素だけを並べる。 <!-- rule: record.enums-and-tuples -->
- 同じ形式の版数の中では、欄は記録の末尾にだけ、種類は列挙の末尾にだけ足す。欄と種類を消さず、順と型を変えず、タプルと列挙の種類の中身に要素を足さない。これで表せない変更は、形式の版数を上げて行う（[4.2](02-structure.md) の「互換」）。 <!-- rule: record.append-only -->

次の記録は、本体のあちこちで使う。

```rust
struct SavedLocal {              // ローカル変数
    slot: u32,                   // スロット
    name: Name,
    ty: TypeId,                  // 保存したときの型
    value: SavedValue,
    held: u8,                    // 値が入っていたか（0：分からない、1：入っていた、2：入っていなかった）
}

struct BlockEntry {              // `call` のブロックを実行している所
    entry: u32,                  // `frames` の添字（現在の位置は `frames` の長さ）
    owner: u32,                  // ブロックを持つフレームの添字
}
```

- `held` は、その流れが止まっている（待っている・呼び出しから戻る）所で、変数に値が入っていたかを表す。宣言がそこより前にあり、有効範囲の中にあれば 1、なければ 2。0 は、この欄のないセーブ（追補 0）だけにある。 <!-- rule: save.locals.held -->

### スキーマ

スキーマの版（ヘッダ。[4.2](02-structure.md)）とスキーマ表を合わせて、保存したときの変数の**スキーマ**と呼ぶ。セーブだけで、保存したときの変数の名前と型と、型の宣言の形が分かる（台本がなくても）。

- **スキーマの版**：パッケージ（ルートのパッケージと、依存のパッケージのそれぞれ）ごとの連番（`u32`）。パッケージの現在の版は、そのパッケージの `migrations` モジュールの `migrate N`（[language/14-migrate.md](../../language/14-migrate.md)）のうち、最大の `N`。`migrate` が 1 つもなければ 1。ルートのパッケージの版はヘッダ（[4.2](02-structure.md)）に、ほかのパッケージの版はスキーマ表の `packages` に持つ。コアは、版を `Program` から読めるようにする（`Program::schema_version()`・`Program::package_schema_versions()`）。 <!-- rule: schema.version -->
- 版は、`migrate` を適用する順序と、サポートの下限（`min_save_version`）を決める。版が同じでも、宣言が変わっていれば、ロードで検出する（[4.6](06-load.md)）。 <!-- rule: schema.version-use -->
- ラベルのローカル変数とコールスタックのフレームは、変数表に含めない（位置の解決で扱う。[4.4](04-position.md)）。その値の `struct`・`enum` の型は、型表にある（型表はプログラムのすべての宣言を持つ。下）。 <!-- rule: schema.no-locals -->
- スキーマ表は、フィールドの既定値・ホストの型の別名を持たない。ロードは、それらを今の台本と登録表（と凍結スキーマ）から得て、値を今の形に合わせる（[4.6](06-load.md) の「型の形の合わせ方」）。 <!-- rule: schema.no-defaults -->

### スキーマ表

スキーマ表は、次の型を `postcard` で直列化したバイト列である（`struct` は、上の「記録」）。`postcard` は、`u32` と、列の要素の数・文字列のバイト数を、符号なしの LEB128（以下 `uvarint`）で書き、`u8` を 1 バイトで、`enum` を `uvarint` の番号と中身で書く。

```rust
struct SchemaTable {
    strings: Vec<String>,     // 文字列表（StrId はこの添字）
    types: Vec<TypeDef>,      // 型表（TypeId の 16 以上）
    vars: Vec<VarDef>,        // 変数表（宣言の順。ペイロードの `vars` の値の順）
    packages: Vec<(String, u32)>, // ルートのほかのパッケージの名前とスキーマの版（名前の昇順。名前は空でなく、重ならない）
}

type StrId = u32;             // 文字列表の添字。0 は空文字列
type TypeId = u32;            // 0〜15：組み込みの型、16 以上：型表の添字 + 16

struct VarDef {
    path: StrId,              // モジュールのパス（`game::shop`）。ホストの変数はパッケージ名
    name: StrId,              // 変数の名前
    ty: TypeId,               // 変数の型
    flags: u8,                // ビット 0：ホストが宣言した変数。ほかのビットは 0
}

enum TypeDef {
    Struct {                  // 0：`struct` の宣言
        path: StrId,          // モジュールのパス。ホストが登録した型はパッケージ名
        name: StrId,
        flags: u8,            // ビット 0：ホストが登録した型。ほかのビットは 0
        params: Vec<ParamDef>,
        fields: Vec<FieldDef>,          // 宣言の順
    },
    Enum {                    // 1：`enum` の宣言
        path: StrId,
        name: StrId,
        flags: u8,
        params: Vec<ParamDef>,
        variants: Vec<VariantDef>,      // 宣言の順
    },
    List(TypeId),             // 2：`list<T>`
    Map(TypeId, TypeId),      // 3：`map<K, V>`
    Option(TypeId),           // 4：`Option<T>`
    Result(TypeId, TypeId),   // 5：`Result<T, E>`
    Tuple(Vec<TypeId>),       // 6：タプル（1〜12 要素）
    Apply {                   // 7：型引数を持つ宣言に、型引数を与えた型（`game::Pair<int, str>`）
        decl: TypeId,         // `Struct`・`Enum` の項目
        args: Vec<TypeId>,    // 宣言の書いた型引数と同じ数（型引数の関連型は数えない。型引数から決まる）
    },
    Param(u32),               // 8：囲む宣言の型引数（`params` の添字）
    Dyn {                     // 9：`dyn モジュール::トレイト`
        path: StrId,
        name: StrId,
    },
    Fn {                      // 10：関数の型
        params: Vec<TypeId>,
        ret: TypeId,
    },
    Handle {                  // 11：手札の型
        kind: u8,             // 0：`Iter`、1：`Fiber`、2：`Sender`、3：`Receiver`
        elem: TypeId,
    },
    Label {                   // 12：ラベルの型
        params: Vec<TypeId>,
        ret: TypeId,
    },
}

struct ParamDef {
    name: StrId,              // 型引数の名前。型引数の関連型（`B::Item`）は、書いた型引数のあとに `::` を含む名前で並べる
    bounds: Vec<(StrId, StrId)>,        // 制約のトレイト（モジュールのパス・名前）。書いた順
}

struct FieldDef {
    name: StrId,              // フィールドの名前。タプルの形のバリアントの引数は 0（空文字列）
    ty: TypeId,
}

struct VariantDef {
    name: StrId,
    shape: u8,                // 0：引数なし、1：タプルの形 `V(T, U)`、2：名前つきのフィールド `V { a: T }`
    fields: Vec<FieldDef>,    // 引数・フィールド（宣言の順）。引数なしなら空
}
```

**組み込みの型の `TypeId`**：

| `TypeId` | 型 |
| --- | --- |
| 0 | `()` |
| 1 | `int` |
| 2 | `float` |
| 3 | `fixed` |
| 4 | `bool` |
| 5 | `char` |
| 6 | `str` |
| 7 | `Identity` |
| 8〜15 | 空き（現れれば、壊れているとみなす） |

**中身**：

- 文字列表の 0 番は、いつも空文字列。名前は空にならないので、0 を「名前なし」に使える（タプルの形のバリアントの引数）。 <!-- rule: schema-table.empty-string -->
- 型表は、プログラムのすべての `struct`・`enum` の宣言（台本で宣言した型と、登録表に登録した型。[2.5](../02-registry.md#25-rust-の型と-yomi-の型の対応)）と、それらのフィールド・バリアントの引数と変数表の型に現れる複合型（2〜11）を持つ。セーブの型表は、プログラムのすべてのラベルのローカル変数の型に現れる複合型も持つ（`locals` の型が指すため。保存するローカル変数の型だけでなくすべてを入れ、同じプログラムからは同じスキーマ表にする）。型表に書けない型（型引数を含む型など。台本のラベルのローカル変数には現れない）のローカル変数は、型を `()`（`TypeId` 0）として入れ、ロードでは型の分からない値として扱う。関数の型の書き換える引数（`fn(&mut T)`。[language の 6.4](../../language/06-expressions/04-lambdas.md)）は、型表では `&mut` を除いた型（`fn(T)` と同じ `Fn` の項目）で書き、ロードで型を比べるときも、今の型の `&mut` を除いて比べる（形式は変わらない）。保存する変数からたどれない型も入れる（ローカル変数・`dyn` の値・関数の値の捕まえた値の中の `struct`・`enum` の値も、型表を指すため）。 <!-- rule: schema-table.types -->
- 変数表は、セーブでは `save var`（プログラムのモジュール変数の宣言の順）と、ホストが宣言した `Kind::Save` の変数（登録の順）。永続データ（[4.5](05-persistent.md)）では、`persistent var` と `Kind::Persistent` の変数。変数の種類（save・persistent）は持たない（マジックで決まる）。 <!-- rule: schema-table.vars -->

**並べ方**（同じプログラムからは、同じバイト列になるように）：

1. 型表の先頭に、`struct`・`enum` の宣言を、プログラムの型の宣言の順に置く。
2. 続けて、宣言の項目を順にたどり（フィールド・バリアントの引数を宣言の順に）、次に変数表の項目の型を順にたどり、セーブでは最後にプログラムのラベルの順・各ラベルのローカル変数の順（スロットの順）にその型をたどって、初めて現れた複合型を、中の型を先にして（後置の順で）足す。同じ複合型は 1 つにまとめる。
3. 文字列表は、0 番の空文字列のあとに、型表の項目を順に、次に変数表の項目を順に読んで（各項目の欄の順に）、初めて現れた文字列を足す。

**ハッシュ**：ヘッダのスキーマのハッシュ（[4.2](02-structure.md)）は、スキーマ表のバイト列の FNV-1a 64 ビットである。コアは、今のプログラムのスキーマ表のハッシュを `Program::save_schema_hash()`・`Program::persistent_schema_hash()` で返す。同じプログラム（同じ台本と登録表）なら、同じ値になる。保存しない型の宣言の変更でも、値は変わる。

**整合**（合わなければ、`LoadError`（`Corrupt`））：

- `postcard` で読め、スキーマ表の長さ（[4.2](02-structure.md)）をちょうど使い切る。文字列は UTF-8。 <!-- rule: schema-table.check.postcard -->
- 文字列表の 0 番が空文字列で、同じ文字列が 2 つない。`StrId`・`TypeId` が範囲にある（`TypeId` の 8〜15 は現れない）。 <!-- rule: schema-table.check.strings -->
- `name`（変数・型・トレイト・型引数・フィールド・バリアント）が空でない（タプルの形のバリアントの引数の名前は 0）。`path` は、モジュールに属さない組み込みの宣言（`Ordering`・`Range` など）と組み込みのトレイトの制約では空（0）になる。`flags` と `kind`・`shape` に、決めていない値がない。 <!-- rule: schema-table.check.names -->
- 同じパスと名前の宣言・変数が 2 つない。例外として、ホストの宣言（`flags` が 1）と台本の宣言が 1 つずつ同じ名前のときは、台本の宣言のパスに `crate::` を付けて読む（0.5.1 までが書いたセーブ。[4.6](06-load.md)）。1 つの宣言の中で、フィールド・バリアント・型引数の名前が重ならない。 <!-- rule: schema-table.check.duplicates -->
- `Apply` の `decl` が、型引数を持つ `Struct`・`Enum` を指し、`args` の数が書いた型引数（名前に `::` を含まないもの）の数と同じ。`Param` は、宣言の項目の中にだけ現れ、その宣言の型引数（型引数の関連型を含む）の数より小さい。 <!-- rule: schema-table.check.apply -->
- 複合型（2〜12）の項目が指す `TypeId` は、組み込みの型、宣言の項目、または自分より前の複合型の項目（宣言をまたがない再帰はない）。変数表の型は `Param` を含まない。 <!-- rule: schema-table.check.type-ids -->
- 入れ子の深さ（`MAX_TYPE_DEPTH`。再帰する部分は 1 回と数える）を超えない。 <!-- rule: schema-table.check.depth -->

**型の書き方**（報告と診断の文字列）：`LoadReport`・`SchemaDiff`（[4.6](06-load.md)）・`yomi schema extract`（[6.14](../06-cli/14-schema.md)）は、型を次の文字列で書く。`int`・`float`・`fixed`・`bool`・`char`・`str`・`()`・`Identity`、`list<T>`・`map<K, V>`・`Option<T>`・`Result<T, E>`、タプル `(T, U)`（要素 1 つは `(T,)`）。`struct`・`enum` は、`モジュール名::型名`（ホストが登録した型は `パッケージ名::型名`）。型引数を持つ型は、`モジュール名::型名<int, str>`。`dyn` は `dyn モジュール名::トレイト名`。`,` のあとに空白を 1 つ置き、ほかの空白は置かない。

### 値の節

`vars` などの値（`SavedValue`）は、後置の節の列である。`struct`・`enum` の節は、名前の文字列を持たず、型表を指す。

- `struct` の値：`Struct { ty }`。`ty` は型表の `Struct` の項目の `TypeId`（型引数を持つ型でも、宣言の項目。`Apply` ではない）。前の、宣言のフィールドの数の値が、フィールドを宣言の順に並べたもの。 <!-- rule: saved-value.struct -->
- `enum` の値：`Enum { ty, variant }`。`ty` は型表の `Enum` の項目、`variant` はその `variants` の添字。前の、そのバリアントの引数・フィールドの数の値が、引数（名前つきのフィールドなら、宣言の順のフィールド）である。 <!-- rule: saved-value.enum -->
- `dyn` の値：メソッドの表を持たない `dyn` の値は、元の型の値のまま入る。メソッドの表を持つ値は `Dyn` の節で、前の 2 つの値が、元の値と、表の関数の値の `list`（下の「関数の値」）である。 <!-- rule: saved-value.dyn -->
- 文字列の値・関数の値の名前（`FnRef` の `key`）は、文字列のまま持つ。 <!-- rule: saved-value.others -->
- 節が指す `TypeId` が型表の `Struct`・`Enum` の項目でない、`variant` が範囲にない、前の値の数が合わない値は、壊れているとみなす。 <!-- rule: saved-value.broken -->
- ロードは、値を、保存した型表の宣言の形で読む。今の台本の宣言と違えば、[4.6](06-load.md) の「型の形の合わせ方」で、今の形に合わせる。 <!-- rule: saved-value.read-in-saved-shape -->
- ロードで、`dyn` の値の型が、いまの台本でそのトレイトを実装していなければ、その変数は型が変わった変数と同じく `LoadPolicy` に従う（[4.6](06-load.md)）。 <!-- rule: saved-value.dyn-lost-impl -->

### 再生の記録

```rust
struct ReplayBody {
    checkpoint: SaveBody,        // チェックポイントの状態（`replay` は None）。`entry` があれば、待機中のセーブの形（`idle` が真）
    entry: Option<EntryBody>,    // チェックポイントが、ホストがラベルを始めた所のとき
    inputs: Vec<InputBody>,      // チェックポイントの後の入力（古い順）
    truncated: bool,             // 入力が `replay_limit` を超えて、捨てた（`inputs` は空）
}

struct EntryBody {
    module: Name,                // 始めたラベル
    label: Name,
    args: Vec<SavedValue>,       // ラベルの引数
    host_entry: bool,            // ホストが `start_label`・`jump_label` で始めたか（新しい VM の `run` なら偽）
}

struct InputBody {
    fiber: u32,                           // 再開した流れの番号
    ran: bool,                            // 前の入力（またはチェックポイント）のあとに `run` したか
    hash: u64,                            // 再開した停止点の `hash`（4.4）
    ret: SavedValue,                      // 再開の値（`()` を含む）
    host_vars: Vec<(Name, SavedValue)>,   // 止まっている間に `set_var` で書いたホストの変数（書いた順）
}
```

反復子（`Iter<T>`）は、途中の状態を持つので、セーブに入らない（[language の 12.7](../../language/12-builtins/07-iter.md)・[language の 6.6](../../language/06-expressions/06-ranges.md)）。反復子を捕まえたラムダの値も同じ。そのため、それを持ったまま止まっている停止点のセーブは、その前の「チェックポイント」の状態と、そこからの入力を持ち、ロードはチェックポイントから台本を実行し直して戻す（**再生**。[4.6](06-load.md)）。

- **反復子を持たない停止点**：停止点の引数を求め始める所で、反復子を含む型のラベルのローカル変数が、その後で使われない（生きていない）停止点。コールスタックのどのフレームの呼び出しの行（`call`）でも同じであるもの。流れが複数あるときは、ほかのすべての流れも、反復子を持たない停止点・`join`・`recv`・まだ動いていない状態であるもの。コンパイラが、停止点と `call` の行ごとに決める。加えて、反復子を捕まえたラムダが台本にあるときは、VM が、ローカル変数の関数の値がすべて名前で入れられるかを調べる。 <!-- rule: replay.iterator-free-stop -->
- **チェックポイント**：VM は、反復子を持たない停止点で再開するたびに、その停止点（再開する前の状態）をチェックポイントにし、入力を空にする。ホストがラベルを始めたとき（新しい VM の最初の `run`・`start_label`・`jump_label`。[1.4b](../01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）も、始める直前の状態をチェックポイントにする（そのラベルの引数に反復子を含む型があるときは、しない）。 <!-- rule: replay.checkpoint -->
- **入力**：チェックポイントより後で `resume` が成功するたびに、`InputBody` を 1 件足す（チェックポイントの停止点の再開も含む。`no_history` の停止点も足す）。件数が `VmConfig::replay_limit`（既定 10000）を超えたら、入力を捨てて `truncated` を真にする。次のチェックポイントで、また記録する。 <!-- rule: replay.inputs -->
- 反復子を持たない停止点で止まっているときのセーブは、`replay` が `None`。反復子を停止点をまたいで使わない台本では、いつも `None` になる。そういう台本のときだけ、VM は、反復子を持たない停止点を再開するたびに、スナップショット（[1.8](../01-execution/08-save.md)）と同じ写しを持つ。 <!-- rule: replay.none-without-iterators -->
- チェックポイントと入力は、スナップショットにも入り、ロールバック（[4.7](07-rollback.md)）で戻る。 <!-- rule: replay.in-snapshots -->
- `ret` と `host_vars`、`entry` の `args` の値の形・壊れているとみなす条件は、`vars` と同じ。 <!-- rule: replay.value-shape -->
- 反復子を持ったまま、ループの中の停止点で止まり続ける台本では、回るたびに入力が 1 件増える。コンパイラは、その停止点に警告 `iter_held_in_loop` を出す（[language/13-diagnostics/](../../language/13-diagnostics/README.md)）。 <!-- rule: replay.growing-inputs -->

### 関数の値

ラベルのローカル変数（とその中）の関数の値は、コードを入れずに、関数の**名前**と、捕まえた値で入れる（値の節 `FnRef { key, n }`。捕まえた値は、その前の `n` 個の値）。

- 名前は、台本の `fn` なら `モジュール::名前`、ラムダなら書いた所の `モジュール::ラベル#ハッシュ:番号`。ラベルは、ラムダを囲むラベルか `fn`（ラムダの中のラムダも、外側のもの）。ハッシュは、ラムダの引数（名前と書いた型）と本体の標準書式（[language の 15.13](../../language/15-format.md#1513-式の標準書式)）から作る FNV-1a の 64 ビット（16 進 16 桁）。番号は、同じラベルで同じハッシュのラムダのうち、前にいくつあるか（0 から）。 <!-- rule: fn-value.name -->
- ロードは、今の台本から、同じ名前の関数を探す。名前の同じ関数が 1 つで、捕まえる値の数と型が合えば、その関数の値にする。見つからない（ラムダの書き方を変えた・消した）、2 つ以上ある、捕まえた値が合わないときは、位置をラベルの先頭へ戻す（`LabelStart`。[4.4](04-position.md)）。 <!-- rule: fn-value.lookup -->
- 空白などの書式だけの違いでは、名前は変わらない。本体の式を変えると、別の関数として扱う。 <!-- rule: fn-value.format-insensitive -->
- 反復子を捕まえたラムダの値は、名前で入れない（上の「再生の記録」）。 <!-- rule: fn-value.iterator-lambda -->
- `save var`・`persistent var` の関数の値（名前のある `fn` だけ。[language の 3.3](../../language/03-items/03-module-variables.md)）も、同じ形で入れる。名前の関数がない・型が合わないときは、その変数を、型の変わった変数と同じに扱う（[4.6](06-load.md)）。 <!-- rule: fn-value.module-vars -->
- ラベルの値（[language の 10.6](../../language/10-labels.md#106-ラベルの値)）は、値の節 `LabelRef(名前)` で、`モジュール::ラベル` の名前だけを入れる。ロードは、今の台本のその名前のラベルにする。ない・型が合わないときの扱いは、関数の値と同じ。 <!-- rule: fn-value.labels -->
- メソッドの表を持つ `dyn` の値（[language の 3.6](../../language/03-items/06-traits.md) の「`dyn` の値とメソッドの表」）は、`Dyn` の節（前の 2 つの値が、元の値と、表の関数の値の `list`。上の「値の節」）で入れる。`save var`・`persistent var` の中でも同じ。表の関数の値の名前は、`<assoc>#型:トレイト/メソッド`（型引数を持つ `fn` の中で作ったものは、その前に `モジュール::ラベル` を付け、後ろに `:番号`）。ロードで見つからなければ、ローカル変数はほかの関数の値と同じく位置をラベルの先頭へ戻し、変数は型が変わった変数と同じく `LoadPolicy` に従う。 <!-- rule: fn-value.dyn -->

### 停止点が見せていたもの

```rust
struct Shown {
    args: Vec<SavedValue>,                // 停止点の引数。差し替え表で置き換える前のもの
    values: Vec<Vec<String>>,             // `${式}` の値（履歴の記録の `values` と同じ並び）
    options: Vec<u32>,                    // `choice` のとき、一覧に入れた選択肢の番号（書いた順の 0 から）。ほかは空
}
```

- 停止点で止まっている流れごとに持つ。ロードは、停止点の引数をここから戻す（[4.6](06-load.md) の「停止点の引数を戻す」）。 <!-- rule: save.field.shown -->
- **補足**：`args` に関数の値があるときは、「関数の値」と同じ形で入れる。名前のない関数の値を含む引数は `()` として入れるので、ロードでは作り直す。

### ファイバー

```rust
struct FibersBody {
    cur: u32,                             // `position` の流れの番号（本流は 0）
    cur_root: Option<RootBody>,           // `position` の流れを始めたラベルと引数（本流は None）
    cur_seq: u64,                         // `position` の流れが止まった通し番号
    flows: Vec<FlowBody>,                 // ほかの生きている流れ（番号の順）
    ends: Vec<EndedFiber>,                // 終わった流れの終わり方。手札をどこかの流れかモジュール変数が持つものだけ
    last: u32,                            // 最後に始めた流れの番号（次は 1 を足した番号）
    seq: u64,                             // 最後の停止の通し番号
    rng_now: Option<([u64; 4], Vec<(Name, [u64; 4])>)>, // 引数を求め始めたときから動いたときの、今の乱数の状態（主の系列と、名前つきの系列）
    waited: Vec<Waited>,                  // ホストが記録した、停止点の待った時間（流れの番号・止まった通し番号・時間。host/01-execution/ の 1.4）
    channels: Vec<ChannelBody>,           // チャネル（番号の順）。手札をどこかの流れ・チャネルの中の値・モジュール変数が持つものだけ
    last_channel: u32,                    // 最後に作ったチャネルの番号
    cur_scopes: Vec<Vec<u32>>,            // `position` の流れの `scope` に属する子ファイバーの番号
    cur_origin: Option<Origin>,           // `position` の流れを始めた流れ（`FlowBody` の `origin` と同じ形）
    cur_from: u32,                        // `position` の流れが今のラベルに入ったときの `last`
}

enum SavedEnd {
    Returned(SavedValue),                 // 戻り値
    Cancelled,                            // 取り消した
    Failed(Name),                         // 実行時エラーで終わった（エラーのコード）
}

struct EndedFiber {
    fiber: u32,                           // 終わった流れの番号
    end: SavedEnd,
}

struct Waited {
    fiber: u32,
    seq: u64,                             // 止まった通し番号
    time: Duration,
}

struct Origin {
    parent: u32,                          // この流れを始めた流れの番号
    via: u32,                             // その流れが始めた流れの番号
    spawner: u32,                         // もとの始めた流れの番号
}

struct ChannelBody {
    id: u32,                              // チャネルの番号（1 から、作った順）
    queue: Vec<SavedValue>,               // まだ受け取られていない値（古い順。関数の値は「関数の値」と同じ形）
    closed: bool,                         // 閉じたか
    capacity: Option<u32>,                // 容量つきチャネルの上限（無制限は None）
    broadcast: bool,                      // ブロードキャストチャネルか
    subscribers: Vec<u32>,                // ブロードキャストの購読者チャネル番号
    elem_ty: TypeId,                      // 要素の型（ホストからの送信の型検査用）。型表に書けない型は 0
    lagged: u64,                          // ブロードキャスト満杯で破棄された累計件数
}

struct RootBody {
    module: Name,                         // 流れを始めたラベル
    label: Name,
    args: Vec<SavedValue>,                // その引数（関数の値は「関数の値」と同じ形）
}

enum SelectWait {
    Join(u32),                            // `join` で待っている相手の番号
    Recv(u32),                            // `recv` で待っているチャネルの番号
    Send(u32, SavedValue),                // `send` で待っているチャネルの番号と送る値
    Disabled,                             // ガード条件が偽で無効化された腕
    Command(u32),                         // 停止型コマンドの腕の流れの番号
    JoinNext(Vec<u32>),                   // `join_next` で待っている一覧の流れの番号（`select` の外の `join_next` も、この 1 つだけを持つ）
}

struct FlowBody {
    id: u32,                              // 流れの番号
    root: Option<RootBody>,               // 始めたラベルと引数（本流は None）
    joining: Option<u32>,                 // `join` で待っている相手の番号
    receiving: Option<u32>,               // `recv` で待っているチャネルの番号
    sending: Option<(u32, SavedValue)>,   // `send` で待っているチャネルの番号と送る値
    selecting: Vec<SelectWait>,           // `select`・`join_next` で待っている対象の一覧（`joining`・`receiving`・`sending` が None でこれが空なら停止点で止まっている）
    scopes: Vec<Vec<u32>>,                // その流れの `scope` に属する子ファイバーの番号
    position: Position,                   // 停止点の位置（4.4）、または `join`・`recv`・`send`・`select` の位置（`call` の行と同じく、`calls` の中で探す）
    locals: Vec<SavedLocal>,              // ラベルのローカル変数（`locals` と同じ形）
    frames: Vec<FrameBody>,               // コールスタック（`frames` と同じ形）
    blocks: Vec<BlockEntry>,              // `blocks` と同じ形
    prints: Vec<LabelPrint>,              // 停止点で止まっているときの、ラベルの停止点の指紋
    calls: Vec<u64>,                      // ラベルのすべての `call`・`yield`・`join`・`recv`・`send`・`select` の行の `hash`
    rng: [u64; 4],                        // その流れの停止点の引数を求め始めたときの乱数の状態
    rng_streams: Vec<(Name, [u64; 4])>,
    seq: u64,                             // 止まった通し番号（待っている停止点の順）
    origin: Option<Origin>,               // この流れを始めた流れの番号と、その流れが始めた流れの番号と、もとの始めた流れの番号（本流は None）
    from: u32,                            // 今のラベルに入ったときの `last`
    shown: Option<Shown>,                 // その流れの停止点が見せていたもの。停止点で止まっていなければ None
}
```

- 流れ（[language の 11.4](../../language/11-stops-fibers/04-fibers.md)）が `spawn` を使わない台本では、`flows`・`ends` は空、`cur` は 0。 <!-- rule: saved-flows.saved -->
- `position`・`locals`・`frames`・`blocks`・`prints`・`rng`・`rng_streams` は、`position` の流れ（`run` が最後に返した停止点の流れ）のもの。ほかの流れは `flows` に入れる。動ける流れがあるとき（`resume_fiber` のあと、`run` の前）は、セーブできない（`not_stopped`）。 <!-- rule: saved-flows.fields -->
- `origin` の `via` は、ふつうはこの流れ自身の番号。始めた流れが終わると、`origin` の `parent` と `via` は、その終わった流れのものに替わる（ロードで、もう一度始まる流れを見分けるため。[4.6](06-load.md)）。`spawner` は替わらず、`Fiber::parent()` が返す。その流れの終わり方は、手札を持つ変数がなくても `ends` に入れる。 <!-- rule: saved-flows.origin -->
- 値の中の手札（`Fiber<T>`）は、流れの番号で入れる。チャネルの手札（`Sender<T>`・`Receiver<T>`）は、チャネルの番号と送る側か受ける側かで入れる。 <!-- rule: saved-flows.handles -->
- チャネルの `elem_ty` は、型表の型を指す。型表に書けない型は 0（`()`）として入れ、ロードでは型の分からないチャネルとして扱う（ローカル変数と同じ）。 <!-- rule: saved-flows.elem-type -->
- `waited` は、いま停止点で止まっている流れの記録だけを入れる（再開した停止点の記録は入れない）。ロードで、止まった通し番号が同じ停止点に戻った流れだけが、その記録を持つ。 <!-- rule: saved-flows.waited -->
- `rng`・`rng_streams` は、`position` の流れの停止点の引数を求め始めたときの状態で、今の状態は `rng_now` に入れる（ロードが最後に戻す）。`rng_now` は、ほかの流れがあるとき、`position` の流れが本流でないとき、今の状態が `rng`・`rng_streams` と違うとき（終わった流れが後で乱数を引いたときも）に入れ、それ以外は `None`。 <!-- rule: saved-flows.rng -->

### 履歴の記録

```rust
struct StopRecord {
    label: Arc<str>,             // 停止点を置いたラベル（"モジュール::ラベル"）
    kind: StopKind,              // 停止点の種類（Command・Plain・Quote・Choice。`@` のコマンドか、糖衣か）
    hash: u64,                   // 停止点の `hash`（4.4）。`label` と合わせて、台本から停止点を探す
    ordinal: u32,                // 記録したときの、ラベルの中の停止点の序数（同じ `hash` が複数あるときの目安）
    key: Option<Arc<str>>,       // "モジュール::ラベル#id"（安定 ID のない停止点・選択は None）
    command: Arc<str>,           // 止まったコマンドの名前（登録表の名前）
    args: Arc<[Value]>,          // 停止の知らせの引数（差し替え前の、原文の評価結果）
    values: Arc<[Vec<String>]>,  // 本文ごとの、`${式}` の評価済みの値
    ret: Option<Value>,          // 再開に渡された戻り値（再開前と、戻り値が `()` のときは None）
    fiber: FiberId,              // 止まった流れ（本流は FiberId::MAIN）
}
```

- 履歴は、停止点に達するたびに、1 件ずつ記録する（停止型コマンドの `@` の呼び出しも含む）。`vm.history()` が、古い順に返す（`StopHistory`。記録と、記録の並びは、ロールバックのスナップショットと共有し、読んでも写さない。`len`・`is_empty`・`iter`（古い順）・`newest_first`（新しい順）・`last`・`get(i)`・`[i]`（0 が最も古い）・`to_vec` で読む。`get`・`[i]` は新しい方から 16 件のまとまりごとに飛ばしてたどる。`iter`（`for r in history` も）は `StopHistoryIter` を返し、前からも後ろからも読め、記録の一覧は作らず、16 件ごとに 1 つの参照だけを持つ。`last`・`newest_first` は、新しい方から順に読む）。 <!-- rule: history.record -->
- **補足**：`label`・`key`・`command` は、同じラベル・停止点・コマンドの記録どうしで共有する（停止点ごとに文字列を作らない）。`args`・`values` は、止まっている停止点（`vm.current()` の元）と共有する。セーブの形は、文字列と並びのまま。
- 履歴は、**原文と評価済みの値**を持つ。差し替え後の訳文は持たない。言語を切り替えても、履歴を、今の言語で引き直せる（[5.6](../05-texts.md#56-履歴を今の言語で引く)）。 <!-- rule: history.source-and-values -->
- `values` は、停止点の引数を求めるときに、評価した順に並ぶ本文ごとの、`${式}` の値（文字列にした値）の並びである。素の行・引用行は、本文が 1 つ。選択は、一覧に含めた選択肢ごとに 1 つ。停止型コマンドの呼び出しは、文字列リテラルの引数ごとに 1 つ（`${式}` がなければ空）。入れ子の文字列リテラルは、数えない。 <!-- rule: history.values -->
- `ret` は、ホストが `resume(Input::Return(値))` で渡した値である。台本が受けていない停止点でも、残る。選択では、渡した一覧の番号（`int`）。まだ再開していない停止点（セーブした停止点を含む）と、戻り値が `()` の停止点は、`None`。セーブに入り、ロールバックで戻る（ロードした停止点を再開すると、その記録の `ret` が入る）。 <!-- rule: history.ret -->
- 履歴に残さない停止型コマンド（[2.4](../02-registry.md#24-登録の書き方) の `no_history`）の停止点も、止まっている間は、記録が履歴の最後にある（セーブ・ロード・`pending_stop` は、ほかの停止点と同じ）。再開したとき（`resume` が成功したとき）に、その記録を取り除く。取り除いた記録は、件数の上限に数えない。 <!-- rule: history.no-history -->
- `#[history(local)]` のラベル（language の [3.12](../../language/03-items/12-label-attributes.md)）の中で通った停止点の記録は、そのラベルを抜けたときに取り除く。どのラベルの中のものかは、セーブの記録の `local`（流れの番号 `fiber` と、コールスタックの深さ `depth` の記録。ほかの停止点は `None`）に持ち、ロードしたあとも同じに取り除く。`StopRecord` には出さない。 <!-- rule: history.local -->
- 件数の上限は、`VmConfig::history_limit`（既定 200）。超えた分は、`#[history(local)]` のラベルの中の記録があれば、その古いものから、なければ全体の古いものから捨てる。いま止まった停止点の記録は残す。0 なら、記録しない。 <!-- rule: history.limit -->
- ロードは、保存した履歴のうち、新しい `history_limit` 件だけを残す。ロードで作り直した最後の停止点の引数が、保存したときと違うとき（`persistent var` や `seen` が変わっていたとき）は、最後の記録の `args` と `values` も、作り直した値にそろえる。 <!-- rule: history.load-limit -->
- 履歴の `args`（と `ret`）は、セーブの値と同じ形（複合値を含む。入れ子は 64 段まで）で保存する。 <!-- rule: history.args-shape -->
- `vm.render(&StopRecord) -> Vec<Value>`（今の差し替え表で、本文を作り直した引数を返す）と、`vm.history_text(&StopRecord) -> Option<String>` は、[5.6](../05-texts.md#56-履歴を今の言語で引く) で定める。履歴は `label` と `kind` を持つので、ロードしたあとの履歴でも、選択を含めて、今の言語で引ける。 <!-- rule: history.render -->
