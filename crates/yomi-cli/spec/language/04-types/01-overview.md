## 4.1 型の一覧

Yomi の型は、Rust の型の小さな部分集合に、Yomi に固有の型（固定小数点の `fixed`・登場人物の `Identity`）を足したものである。型は静的に検査し、`let` などでは局所的に推論する。関数の引数と戻り値には型を書く。この節は型の一覧と書き方を定める。数の型は [4.2](02-numbers.md)、値の意味は [4.3](03-values.md)、型引数は [4.4](04-generics.md) で定める。

```yomi
pub struct Shop {
    pub name: str,
    pub level: int,
    pub rate: float,
    pub tax: fixed,
    pub open: bool,
    pub items: list<str>,
    pub stock: map<str, int>,
    pub owner: Option<str>,
    pub pos: (int, int),
}
```

| 型 | 内容 |
| --- | --- |
| `int`（`i64`） | 64 ビットの符号つき整数。Rust の `i64` と同じ |
| `float`（`f64`） | 64 ビットの浮動小数。Rust の `f64` と同じ（ただし有限の値だけ。下） |
| `fixed` | 固定小数点（64 ビットの符号つき整数の中で、小数部 16 ビット。値は 整数 ÷ 65536） |
| `bool` | `true` / `false` |
| `char` | Unicode のスカラー値（`'\0'`〜`'\u{D7FF}'` と `'\u{E000}'`〜`'\u{10FFFF}'`）。Rust の `char` と同じ。リテラルは `'a'`（[1.6](../01-lexical.md#16-リテラル)）。見た目の 1 文字（書記素クラスタ）ではない（[12.3](../12-builtins/03-str.md) の「str のメソッド」の `graphemes`） |
| `str` | UTF-8 の文字列 |
| `list<T>` | `T` の列 |
| `map<K, V>` | キーと値の対応 |
| `Option<T>` | `Some(x)` または `None`。null は持たない |
| `Result<T, E>` | `Ok(x)`（成功。`T`）または `Err(e)`（失敗。`E`）。`T`・`E` は何の型でもよい（[6.1](../06-expressions/01-overview.md)） |
| `Identity` | 組み込みの型。`{ id: str, name: str }`（[2.5](../02-lines.md#25-identity-の宣言)） |
| `()` | 単位型。要素なしのタプルで、値は `()` だけ。戻り値のない `fn`・ラベル・メソッド・コマンドの戻り値の型（下の「タプル」） |
| `(T,)`・`(T, U, …)` | タプル。0〜12 個の要素の組（下の「タプル」） |
| `fn(T, …) -> R` | 関数の値（`fn` への参照・ラムダ式。[6.4](../06-expressions/04-lambdas.md)）。セーブには、コードでなく `fn` の名前で入る |
| `Range` | 整数の範囲（`a..b`・`a..=b`）。組み込みの `struct` `{ start: int, end: int }`（[6.6](../06-expressions/06-ranges.md)） |
| `Iter<T>` | `T` の要素を順に作る反復子（[12.7](../12-builtins/07-iter.md)）。セーブに入れられない |
| enum / struct | 利用者が宣言する型 |

```ebnf
type = "int" | "i64" | "float" | "f64" | "fixed" | "bool" | "char" | "str"
     | "list" "<" type ">"
     | "map" "<" type "," type ">"
     | "Option" "<" type ">"
     | "Result" "<" type "," type ">"
     | "Range" | "Iter" "<" type ">"                     (* 6.6 *)
     | "(" type ")"                                     (* まとめ。`type` と同じ *)
     | "(" ")"                                          (* 単位型（要素なしのタプル） *)
     | "(" type "," [ type { "," type } [ "," ] ] ")"  (* タプル。要素は 1〜12 個。1 個は `,` が要る *)
     | "fn" "(" [ fn_type_param { "," fn_type_param } ] ")" [ "->" type ]   (* `->` を省くと `-> ()`（6.4） *)
     | "label" "(" [ type { "," type } ] ")" [ "->" type ]   (* ラベルを指す値（10.6）。`->` を省くと `-> ()` *)
     | "dyn" name_path [ "<" trait_arg { "," trait_arg } ">" ]   (* トレイトを実装した型の値。<型> はトレイトの型引数と関連型の型（3.6） *)
     | "impl" constraint { "+" constraint }       (* 引数の型だけ。名前のない型引数。constraint は 4.4 *)
     | "<" type "as" name_path [ "<" type { "," type } ">" ] ">" "::" any_name { "::" any_name }   (* 関連型（3.6） *)
     | "!"                                           (* 制御が戻らない。fn とラベルの戻り値の型だけ（3.1・10.3） *)
     | name_path [ "<" type { "," type } ">" ] ;   (* enum / struct の名前（型引数があればすべて書く。4.4）、型引数（4.4）、`Self`（トレイトと impl の中で、実装する型。3.6）、関連型 `Self::Item`・`T::Item`（3.6）。name_path は 9.4 *)
fn_type_param = [ "&" [ "mut" ] ] type ;   (* `&T` は `T` と同じ（3.1）。`&mut T` は書き換える引数（6.4） *)
```

### Rust の型の名前

- **`i64`・`f64`**：`int` は `i64`、`float` は `f64` である。型を書く位置には、どちらの名前も書け、同じ型を指す（`let n: i64 = 1` の `n` は `int`）。診断・`${}`・宣言ファイル・ホストの API は、`int`・`float` と書く。整形は、書いた名前を保つ。ほかの幅の数の型（`i32`・`u8` など）は持たない。 <!-- rule: type.i64-f64-names -->
- **`String`・`Vec`・`HashMap`**：`String` は `str`、`Vec<T>` は `list<T>`、`HashMap<K, V>` は `map<K, V>` の別の名前で、同じ型を指す（`i64` と同じ扱い。診断・`${}`・宣言ファイルは `str`・`list`・`map` と書く。整形は書いた名前を保つ）。`HashMap` も挿入の順を保つ（Rust の `HashMap` の順は決まらないので、その一つとして扱える）。同じ名前の型・別名をモジュールで宣言すると、そのモジュールではそちらを指す（[1.5](../01-lexical.md#15-予約語と名前の種類)）。
  - **値を作る関数**：`String::new()`（`""`）・`String::from(s)`（`s` と同じ `str`。`s` は `str`、違えば `type_mismatch`）・`Vec::new()`（`[]`）・`HashMap::new()`（`map {}`）。`Vec::new()`・`HashMap::new()` の要素の型は、`[]`・`map {}` と同じく位置の型から決める。 <!-- rule: type.rust-constructors -->

### 式の大きさ

- 1 つの式の項は 200 まで。超えるとエラー（`expr_too_long`。引数 `limit` は上限の数）。項は、部品をつないだり囲んだりするもの、つまり、演算子・呼び出し・`Some(…)`・メソッド・フィールド・添字・`?`・`::` のつく名前・括弧・`list`・`map`・`struct` のリテラル・`${}` のある文字列・ラムダ・ブロックを 1 つずつ数える。つながれる側の名前と、数や `${}` のない文字列などのリテラルは数えない（`a + b + c` は 2 項）。 <!-- rule: expr-size.terms -->
- `,` で並べる要素（`list`・`map` のリテラルの要素、struct のリテラルのフィールド、呼び出しの引数）は、要素ごとに数える。1 つの要素が使えるのは、200 から、その要素を囲む式がそこまでに使った項を引いた数で、隣の要素の項は数えない。要素の数に上限はない。 <!-- rule: expr-size.comma-items -->
- 連鎖（`a + b + …`・`x.f().g()…`）は、つながった全体を 1 つの式として数える。 <!-- rule: expr-size.chain -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](../13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`cannot_infer_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`cyclic_type_alias`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 型の別名が、ほかの別名を通して自分自身を指している |
| [`expr_too_long`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 式の項が多すぎる（連鎖が長すぎる） |
| [`fixed_literal_out_of_range`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `fixed` として読むリテラルが、`fixed` の範囲の外 |
| [`fixed_overflow`](../13-diagnostics/08-runtime-codes.md) | エラー | `fixed` の演算の結果が `fixed` の範囲に収まらない |
| [`int_literal_not_exact`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `float` として扱う整数リテラルの絶対値が 2^53 を超える（`float` で正確に表せない。[4.1](../04-types/01-overview.md)） |
| [`invalid_map_key`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `map` のキーにできない型 |
| [`invalid_tuple`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 要素が 13 個以上のタプル（型・式・パターン） |
| [`recursive_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 既定値を作るのに自分自身が要る型の宣言（`struct A { a: A }` など。`list`・`map`・`Option` を通す再帰と、`enum` の最初でないバリアントの再帰は許す） |
| [`repeated_tuple_index`](../13-diagnostics/06-codes-types-exprs.md) | 警告 | 1 つの本体の中で、同じ変数に `.番号` を 3 か所以上使った（3 か所目） |
| [`too_deep`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 式の入れ子が深すぎる |
| [`tuple_index_out_of_range`](../13-diagnostics/06-codes-types-exprs.md) | エラー | タプルの要素の番号が範囲の外 |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unknown_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 知らない型の名前（宣言されていないトレイトの名前、宣言の型引数でない `where` 句の名前も） |

### Rust との違い

- 数の型は `int`（`i64`）・`float`（有限の `f64`）・`fixed` だけ。`u8`・`i32`・`f32` などはない（付録 A）。
- 文字列は `str` だけで、`String` と `&str` の区別はない（`String` は別名）。`list<T>`・`map<K, V>` は `Vec<T>`・`HashMap<K, V>` の名前でも書ける。
- 参照の型・ライフタイムはない（付録 A）。
