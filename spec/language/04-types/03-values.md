## 4.3 値と複合の型

`list`・`map`・`struct`・`enum` などの値は、代入・引数・戻り値で写される（値の意味。Rust で毎回 `clone()` したのと同じ）。参照を共有しないので、写した先を書き換えても元は変わらない。この節は、値の意味・空の値の型・型と値の入れ子の上限・`map` のキー・タプルを定める。

```yomi
fn copied() -> int {
    let a = [1, 2]
    let mut b = a
    b.push(3)
    a.len()
}
```

### 値の意味

- `list<T>`・`map<K, V>`・`Option<T>` と、利用者が宣言した `struct`・`enum` は、**値**である。変数への代入・引数・戻り値・フィールドへの代入は、中身ごとのコピーで、コピーしたあとの更新は元に影響しない。`==` と `!=` は、同じ型どうしを、中身で比べる（`list` は要素の順に、`map` は同じキーが同じ値を持つか（挿入順は見ない）、`struct` はすべてのフィールド、`enum` はバリアントと引数、`Identity` は `id` と `name`）。`<` などの大小の比較は、`impl Ord` した型だけが持つ（[6.1](../06-expressions/01-overview.md)、[3.6](../03-items/06-traits.md)）。 <!-- rule: value.semantics -->
- 空の `[]` と `None` は、型を持たない。変数の型注釈・代入先・フィールドの型・コマンドとラベルの引数の型・`==` `!=` の反対側の型・同じ `list` のリテラルのほかの要素の型（[4.4](04-generics.md) の「型引数」）から決まるときだけ書ける。型注釈のない `let` の右辺に書いたときは、後の行の使い方からも決まる（[5.2](../05-statements/02-let.md) の「後の使い方で決まる型」）。決まらないときは、エラー（`cannot_infer_type`）。 <!-- rule: value.empty-needs-type -->
- ホストが登録した `struct`・`enum`（[host の 2.5](../../host/02-registry.md#25-rust-の型と-yomi-の型の対応)）も、同じ規則で使える。型の名前は `名前空間::型名`（`use 名前空間` して、`game::Chara { … }`・`game::Mood::Angry(2)`・型注釈 `game::Chara`）で、モジュールの型と名前がぶつかることはない。 <!-- rule: value.host-types -->
- `struct` と `enum` は、モジュールの最上位にだけ宣言できる（[3.4](../03-items/04-structs-enums.md)）。型の名前は、モジュールの名前を付けた `モジュール::型名` で区別する（ほかのモジュールの型は、`モジュール名::型名` と書く）。同じモジュールの中で、型の名前は、変数・ラベルの名前と重ならない。重なるとエラー（`duplicate_name`）。 <!-- rule: value.decl-top-level -->

### 再帰型と入れ子の上限

- 型は、自分自身を（ほかの型を通して相互にも）含んでよい（**再帰型**。`enum Tree { Leaf, Node(list<Tree>) }`）。ただし、**既定値が作れる**こと：`struct` は全部のフィールドの既定値、`enum` は最初のバリアントの引数の既定値を作り、`list`・`map`・`Option` は中身によらず空・`None` になり、`Result<T, E>` は `Ok`（`T` の既定値）になる。この手順が自分自身に戻る型（`struct A { a: A }`、最初のバリアントが自分自身を直に持つ `enum E { Node(E), Leaf }`）は、エラー（`recursive_type`）。 <!-- rule: value.recursive-types -->
- 型の入れ子（`list<list<…>>` と、フィールドや引数に入る型）は 32 段までで、超えるとエラー（`type_too_deep`）。型の名前をたどって数え、たどっている途中の型に戻ったところで止める（再帰の部分は 1 段と数える）。1 か所にそのまま書ける入れ子は、式と同じ 24 段までで、超えるとエラー（`too_deep`）。 <!-- rule: value.type-nesting -->
- 型の大きさは 256 個まで（`list<(int, str)>` は、`list`・タプル・`int`・`str` の 4 個）。別名と型引数は、入れたあとの形で数え、フィールドの型は数えない。式の型にも同じ上限がある。型引数を入れたフィールドの型が上限を超える型も、宣言できない。超えると、エラー（`type_too_large`）。いちばん大きいタプルを要素にした、いちばん大きいタプル（157 個）が入るように決めた数である。 <!-- rule: value.type-size -->
- `struct`・`enum` の既定値の大きさは、値 4,096 個まで。`struct` は 1 + フィールドの既定値の個数の合計、`enum` は 1 + 最初のバリアントの引数の既定値の個数の合計で、`list`・`map`・`Option`・数・文字列などは 1 個と数える。超える型の宣言は、エラー（`type_too_large`）。 <!-- rule: value.default-size -->
- **値の入れ子**は 64 段まで（スカラーは 1 段、`list`・`map`・`Option`・`struct`・`enum`・関数の値は、中の最も深い値 + 1 段）。再帰型・関数の値（捕捉した値を持つ）を含む型の値を作る・要素を足す・フィールドや要素へ代入するときに検査し、超えると実行時エラー（`ValueTooDeep`。名前は `value_too_deep`、引数 `limit`）。代入と追加は、入れる場所までの段数を足して数える。ホストから入る値も同じ上限を持つ（[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）。 <!-- rule: value.nesting -->

### `map` のキー・関数の型・ラベルの型・`Identity`

- `map<K, V>` のキー `K` にできる型は、`int`・`fixed`・`str`・`bool`・`char`・`Identity` と、要素がすべてキーにできるタプル（`()` を含む）と、フィールド（または値に付く型）がすべてキーにできる型の enum・struct。`float`・`list`・`map`・`Option` と、それを含む型は、キーにできない。`impl Eq` で比べ方を決めた型（[3.6](../03-items/06-traits.md)）と、それを含む型も、キーにできない（どれもエラー `invalid_map_key`。引数 `type` はキーの型の名前）。再帰型は、たどっている途中の型を「キーにできる」とみなして、ほかの部分で決める。型の宣言があとに書かれていても検査する。 <!-- rule: value.map-keys -->
- 関数の型 `fn(T, …) -> R` の `-> R` を省くと、`-> ()`（戻り値のない関数。標準書式は省いた形）。引数の型の前に `&mut` を書くと、その引数は書き換える引数になる（`fn(&mut Pen)`。`fn(Pen)` とは違う型。[6.4](../06-expressions/04-lambdas.md) の「書き換える引数を持つ関数の値」）。関数の値は、`==` と `!=` で比べられない（`invalid_operation`）。`map` のキーにできない。モジュールの変数に置ける値は [3.3](../03-items/03-module-variables.md)。関数の型を含む型（`list<fn(int) -> int>`、関数の型のフィールドを持つ `struct` など）は、`==`・`!=`・`map` のキー・制約 `Eq`・`Serializable` にも使えない。 <!-- rule: value.fn-type -->
- ラベルの型 `label(T, …) -> R` は、ラベルを指す値の型（[10.6](../10-labels.md#106-ラベルの値)）。`-> R` を省くと `-> ()`。`fn(T, …) -> R` とは違う型で、互いに渡せない。`&mut` の引数は書けない。`==`・`!=`・`map` のキーに使えず、`to_string()` を持たないのは、関数の型と同じ。`${}` に埋め込むと `<label>`（[6.2](../06-expressions/02-literals.md)）。 <!-- rule: value.label-type -->
- `Identity` は、変数・フィールド・引数などの型の注釈に書ける（`let who: Identity = 案内人`）。`.id`（`str`）と `.name`（`str`）で読め、`==` と `!=` で比べられる。 <!-- rule: value.identity-type -->

### タプル

- **タプル**：`(int, str)` は、要素の型が `int`・`str` の組で、値は `(1, "a")` と書く。名前のない `struct` に当たる値で、値のセマンティクス・セーブ・入れ子の規則は `struct` と同じ。
  - 要素は 0〜12 個。要素 1 つは `(x,)`・`(int,)` と `,` を付ける（`(x)` はかっこでくくった式）。13 個以上は `invalid_tuple`（引数 `len`）。 <!-- rule: tuple.arity -->
  - **単位型 `()`**：要素なしのタプル `()` は、戻り値のない `fn`・ラベル・メソッド・コマンドの戻り値と同じ型で、値は `()` の 1 つだけ（Rust と同じ）。`-> ()` と書いてよい（標準書式は省く）。`Result<(), E>`・`Option<()>`・`list<()>` なども書け、ほかのタプルと同じく比べ・キー・セーブに使える（`()` どうしはいつも等しい）。戻り値が `()` の呼び出しの値を受けると、警告（`call_without_value`）。 <!-- rule: tuple.unit -->
  - **要素の取り出し**：`p.0`・`p.1` は、0 番目・1 番目の要素。番号は、`.` のすぐ後ろの、0 か、0 で始まらない数字の並びだけ（変数・式で指せない。`p.01`・`p._0` は書けない）。範囲の外は、エラー（`tuple_index_out_of_range`。引数 `index`・`len`）。`p.0.1` は、`(p.0).1` と読む（小数 `0.1` と読まない）。 <!-- rule: tuple.index -->
  - **要素への代入**：`p.0 = 値`・`p.1 += 1`・`ps[i].0 = 値` は、`struct` のフィールドへの代入と同じ規則（場所・型・値のセマンティクス）。 <!-- rule: tuple.assign -->
  - **同じ変数への取り出しの警告**：1 つの本体（ラベル・`fn`・ラムダ式。入れ子のラムダ式は別の本体）の中で、同じ変数（ローカル変数・引数・モジュールの変数）に直接付けた `.番号`（番号は問わない。代入の左辺を含む）が 3 か所以上あれば、3 か所目に警告（`repeated_tuple_index`。引数 `name`）。分解（`let (a, b) = p`）か `struct` を勧める。コンパイルは通る。 <!-- rule: tuple.same-variable-warning -->
  - **比べ・キー**：要素がすべて `Eq` を満たせば `==`・`!=` で比べられる。要素がすべて `Ord` を満たせば、制約 `Ord` を満たし、並べ替え（`sort`・`min_by_key` などのキー）で、要素を前から順に比べる（辞書順。[3.1](../03-items/01-functions.md) の制約 `Eq`・`Ord`）。制約 `Ord` を満たすタプルは、比べる演算子（`<` など）でも、同じ辞書順で比べられる（[6.1](../06-expressions/01-overview.md)）。要素がすべてキーにできれば、`map` のキーにできる（制約 `Key`）。 <!-- rule: tuple.compare-and-key -->
  - **分解**：`let (a, b) = 式`（`_` で捨てる。入れ子の `let ((a, b), c) = …` も書ける）、`match` のパターン `(パターン, …)`（[7.1](../07-patterns.md)）、`for (a, b) in xs`（タプルの `list` を回す。[5.1](../05-statements/01-overview.md)）、ラムダ式の引数 `|(a, b)| …`（[3.1](../03-items/01-functions.md)）。分解の要素の数は、タプルの要素の数と同じでなければならない（`type_mismatch`）。 <!-- rule: tuple.destructure -->
  - **表示**：`${}` では `(1, a)`（`list` と同じく、中の `str` は引用符を付けない）、REPL・デバッガの表示では `(1, "a")`。JSON（[host/02-registry.md](../../host/02-registry.md) の `Value::to_json`）では配列。 <!-- rule: tuple.to-string -->
  - 既定値は、要素の既定値の組。値の入れ子の段は、`struct` と同じに数える。 <!-- rule: tuple.default-and-nesting -->

### `map` の反復の順序

- map の反復の順序は、**挿入順**とする。既存のキーへの代入は、位置を変えない。キーを削除してから入れ直したら、末尾になる。セーブ・ロードでも順序は変わらない。キーの検索・更新・追加は、要素の数に比例しない時間で済む（キーの索引を持つ。索引はセーブしない）。キーの削除も、均すと要素の数に比例しない時間で済む。 <!-- rule: value.map-order -->

### 値の大きさ

- `list`・`map`・`struct`・`enum` の値の大きさ（入れ子の中身を含む）は、`max_value_bytes`（[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）で数える。超えるときは、実行時エラー（`ValueTooLarge`）。 <!-- rule: value.size-limit -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`call_without_value`](../13-diagnostics/05-codes.md) | 警告 | 戻り値のないラベル・`fn`・メソッド・コマンドの値を受け取っている（受けた値は `()`） |
| [`cannot_infer_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`invalid_map_key`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `map` のキーにできない型 |
| [`invalid_operation`](../13-diagnostics/06-codes-types-exprs.md) | エラー | この型には使えない演算 |
| [`invalid_tuple`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 要素が 13 個以上のタプル（型・式・パターン） |
| [`recursive_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 既定値を作るのに自分自身が要る型の宣言（`struct A { a: A }` など。`list`・`map`・`Option` を通す再帰と、`enum` の最初でないバリアントの再帰は許す） |
| [`repeated_tuple_index`](../13-diagnostics/06-codes-types-exprs.md) | 警告 | 1 つの本体の中で、同じ変数に `.番号` を 3 か所以上使った（3 か所目） |
| [`tuple_index_out_of_range`](../13-diagnostics/06-codes-types-exprs.md) | エラー | タプルの要素の番号が範囲の外 |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`type_too_deep`](../13-diagnostics/05-codes.md) | エラー | 型の入れ子が深すぎる |
| [`type_too_large`](../13-diagnostics/05-codes.md) | エラー | 型、または型の既定値が大きすぎる |
| [`value_too_deep`](../13-diagnostics/08-runtime-codes.md) | エラー | 値の入れ子が上限（64 段）を超えた |

### Rust との違い

- 値は代入・引数で写す（Rust で毎回 `clone()` したのと同じ）。所有権の移動・借用はない。
- `map` は挿入の順を保つ（Rust の `HashMap` の順は決まらない）。
