## 12.8 組み込み関数

組み込み関数は、`use` なしで、`@` を付けずに式の中で呼べる関数である（数の変換 `to_int`・`to_float`・`to_fixed`、乱数 `random`、チャネル `channel`、検査 `assert` など）。

```yomi
fn mix(a: int, b: float) -> float {
    to_float(a) + b
}

fn pick(xs: list<str>) -> str {
    xs[random(0, xs.len() - 1)]
}
```

コアは、台本から呼べる、組み込み関数を持つ。`@` を付けずに、式の中で呼ぶ。

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `random(最小: int, 最大: int)` | `int` | 最小以上、最大以下の整数を返す（両端を含む） |
| `random_float()` | `float` | `0.0` 以上 `1.0` 未満の小数を返す |
| `visited(ラベル)` | `bool` | そのラベルに入ったことがあるか。ラベルの名前かラベルの値を渡す（文字列は非推奨。[11.3](../11-stops-fibers/03-seen.md)） |
| `to_int(x: float)` / `to_int(x: fixed)` | `int` | 0 に向かって切り捨てる。`float` の範囲外は実行時エラー |
| `to_int(c: char)` | `int` | 文字のコードポイント（`to_int('A')` は `65`。Rust の `c as i64`）。逆は `char::from_u32` |
| `to_int(e: enum)` | `int` | 引数とフィールドを持たないバリアントだけの `enum` の値の判別値（[3.4](../03-items/04-structs-enums.md)） |
| `assert(cond: bool)` / `assert(cond: bool, message: str)` | `()` | `cond` が `false` なら実行時エラー（`assertion_failed`）。下の「`assert`・`assert_eq`・`assert_ne`」 |
| `assert_eq(left: T, right: T)` / `assert_eq(left: T, right: T, message: str)` | `()` | `left == right` でなければ実行時エラー（`assertion_failed`） |
| `assert_ne(left: T, right: T)` / `assert_ne(left: T, right: T, message: str)` | `()` | `left != right` でなければ実行時エラー（`assertion_failed`） |
| `variant_name(e: enum)` | `str` | 値のバリアントの、宣言に書いた名前（`variant_name(Mood::Gold(3))` は `"Gold"`）。下の「`variant_name`」 |
| `to_float(x: int)` / `to_float(x: fixed)` | `float` | 最も近い `float` に丸める |
| `to_fixed(x: int)` / `to_fixed(x: float)` | `fixed` | `int` はそのまま、`float` は最も近い値（同じ近さなら偶数）に丸める。範囲外は実行時エラー（`FixedOutOfRange`） |
| `Ok(x: T)` / `Err(e: E)` | `Result<T, E>` | 成功・失敗の値（[12.6](06-option-result.md) の「Result と `?`」）。もう一方の型は位置の型から決める |
| `collect(items: list<T>)` | `list<T>` | `items` をそのまま返す。集めるブロック（[8.1](../08-block-args.md)）で任意の型の値を集めるために使う（`let xs = collect() { a; b }`）。`T` は、位置の型か、集めた式の型から決める |
| `channel()` / `channel(capacity: int)` | `(Sender<T>, Receiver<T>)` | 流れの間で値を渡すチャネルを作り、送る側と受ける側の手札を返す（[11.5](../11-stops-fibers/05-channels.md) の「チャネル」）。`T` は位置の型から決める（`let (tx, rx): (Sender<str>, Receiver<str>) = channel()`）。決まらなければ `cannot_infer_type` |
| `broadcast()` / `broadcast(capacity: int)` | `(Sender<T>, Receiver<T>)` | 非推奨（警告 `deprecated_syntax`）。1 対多の配信チャネルを作り、送る側と最初の購読者の手札を返す（[11.5](../11-stops-fibers/05-channels.md)）。`T` は位置の型から決める |
| `todo()` / `todo(理由: str)` | 位置の型 | まだ書いていない場所の印。実行すると実行時エラー（`not_implemented`）。下の「`todo`」 |
| `range(a: int, b: int)` | `list<int>` | `a` 以上 `b` 未満の整数の列（`a >= b` なら空）。`for` の変数 1 つで回すときは、列を作らない（[5.1](../05-statements/01-overview.md)）。列を作る前に、大きさを `max_value_bytes` で検査する。**非推奨**：呼ぶと警告（`deprecated_builtin`。引数 `name` は `range`、`new` は `a..b`）。範囲 `a..b`（[6.6](../06-expressions/06-ranges.md)）を使う |

- `to_int`・`to_float`・`to_fixed` は、引数の型で、上の表のどれかになる（ほかの型は `arg_type_mismatch`。引数かフィールドを持つバリアントがある `enum` も同じ）。`fixed` の位置の引数に書いた整数リテラル（`to_fixed(1)`）は `int` として読む。 <!-- rule: builtin.conversions -->
- `random`・`random_float` と、リストのメソッド `shuffle()`（[5.1](../05-statements/01-overview.md)）・`choose()`（[6.1](../06-expressions/01-overview.md)）は、コアの PRNG の主の系列を使う（名前つきの系列は、パッケージから使う。[host の 3.3](../../host/03-packages.md#33-コマンドから見える状態)、[packages/rand.md](../../packages/rand.md)）。PRNG の状態は、セーブに含め、ロールバックで元に戻る（[host の 4.3](../../host/04-save/03-body.md)）。`random_float` は、乱数の上位 53 ビットを、`2^-53` 倍した値を返す。 <!-- rule: rand.deterministic -->
- `random` の `最小 > 最大` は、実行時エラー（`InvalidRandomRange`）。`最小 == 最大` は、その値を返す。`random` は、式の中で呼ぶ（`let n = random(1, 6)`、`"${random(1, 6)}"`）。 <!-- rule: rand.invalid-range -->
- PRNG は、xoshiro256++（状態は `u64` が 4 つ）で、種（`VmConfig::seed`）から、splitmix64 で状態を作る。範囲の整数への割り当ては、Lemire の方法（乱数の上位 64 ビットと範囲の幅の積を使い、偏りが出る下位は、棄却して引き直す）で行う。環境によらず、同じ値を返す。アルゴリズムと割り当て方を変えるときは、セーブの形式の版数を上げる。 <!-- rule: rand.prng -->
- 停止点の引数の中で乱数を引いてもよい。セーブは、引数を求め始めたときの乱数の状態を持ち、ロードで引数を作り直すと、保存したときと同じ値になる（[host の 4.3](../../host/04-save/03-body.md)）。 <!-- rule: rand.in-stop-args -->
- 組み込み関数と同じ名前の、変数・`fn`・コマンドは、宣言できる。宣言したほうが、組み込み関数より優先する（影にする）。変数か `fn` を宣言して影にしたときは、警告（`shadowed_builtin`。引数 `name`）を出す。この警告は、この表のすべての名前にかかる。同じモジュールの `fn` と同じ名前のローカル変数があっても、`名前(…)` の呼び出しは `fn` を呼ぶ（変数は、`(` なしで書く）。関数の型の変数は、`名前(…)` で呼べる（[3.1](../03-items/01-functions.md)）。 <!-- rule: builtin.shadowable -->
- 呼び出しは、名前の直後に `(` を書く（`to_int(x)`。`to_int (x)` ではない）。引数の数と型は、静的に検査する。未宣言の関数の名前は、`unknown_function`（近い綴りの候補は、組み込み関数と、同じモジュールの `fn` の名前から選ぶ。[3.1](../03-items/01-functions.md)、[13.4](../13-diagnostics/04-suggestions.md)）。 <!-- rule: builtin.call-paren -->
- **`@` を付けた文**：`assert`・`assert_eq`・`assert_ne`・`todo` は、`@` を付けて文として書ける（`@assert(x > 0)`）。`@` なしと同じ意味で、標準書式は `@` を外す。値を受ける位置と式の途中に `@` で書くと `invalid_command_use`（`reason` は `mid_expr`）。ほかの組み込み関数は `@` で呼べない（`unknown_command`）。 <!-- rule: assert.at-statement -->
- **`todo`**：型は、その位置で求められる型（型注釈・`fn` の戻り値・ほかのアームの型など。`let n: int = if b { 1 } else { todo() }`）。求められる型がない位置では `()`。文として 1 行に書ける（`todo()`）。引数は、なしか `str` 1 つ（ほかの型は `arg_type_mismatch`、2 つ以上は `arg_count`、名前付きの引数はとらない）。実行すると、実行時エラー `not_implemented`（[13.8](../13-diagnostics/08-runtime-codes.md)。引数 `message` は渡した文）で止まる。定数の式には書けない（`not_constant`）。文として 1 行に書いた `todo()` は、戻り値の型が `!` の関数の呼び出し（[3.1](../03-items/01-functions.md)）と同じく、抜けるものとして数える（`let … else` の `else` に書ける。`missing_return` にならない）。`todo` という名前の宣言で隠したときは、組み込みの `todo` ではないので数えない。 <!-- rule: assert.todo -->
- **`assert`・`assert_eq`・`assert_ne`**：値を確かめる（Rust の `assert!`・`assert_eq!`・`assert_ne!`）。テスト（[3.11](../03-items/11-tests.md)）の中でも外でも使え、いつも検査する。
  - `assert` の `cond` は `bool`（ほかは `arg_type_mismatch`）。`assert_eq`・`assert_ne` の 2 つの値は、`==` と同じ規則で型を決めて検査する（右の値の型は左から決まる。`==` を書けない型・違う型は `invalid_operation`・`type_mismatch`。[6.1](../06-expressions/01-overview.md)）。`message` は `str`（ほかは `arg_type_mismatch`）。引数の数が違えば `arg_count`。名前つきの引数はとらない（`unknown_argument`）。 <!-- rule: assert.arg-types -->
  - 引数は左から評価する。`message` は、検査が通らなかったときだけ評価する。 <!-- rule: assert.eval-order -->
  - 通らなければ、実行時エラー `assertion_failed`（[13.8](../13-diagnostics/08-runtime-codes.md)）。引数 `condition` は書いた式のソース（`assert` は `cond` の式、`assert_eq(a, b)` は `a == b`、`assert_ne(a, b)` は `a != b`。式は書いたとおりの文字列で、前後の空白を除き、改行と次の行の字下げは空白 1 つにする）。`left`・`right` は、`assert_eq`・`assert_ne` の 2 つの値を、REPL の表示（[host の 7.2.4](../../host/07-repl/02-input-kinds.md#724-値の表示形)。`str` は `"` で囲む）と同じ形で表したもの。`message` は渡したときだけ。 <!-- rule: assert.failure -->
  - 戻り値は `()`。文として 1 行に書ける。定数の式には書けない（`not_constant`）。組み込み関数なので、同じ名前の宣言で隠せる（隠したときは組み込みの `assert` ではない）。 <!-- rule: assert.unit -->
- **`variant_name`**：どの `enum` にも使える（引数かフィールドを持つバリアントがある `enum`、ホストが登録した `enum` も。ホストの `enum` は、登録した名前）。引数・フィールドは含めない。`Display`（[3.6](../03-items/06-traits.md)）の実装の有無に関係なく、宣言の名前を返す。`enum` でない値は `arg_type_mismatch`、引数が 1 つでなければ `arg_count`（名前付きの引数はとらない）。`to_int(e)` と同じく、定数の式には書けない。 <!-- rule: builtin.variant-name -->
- `to_int(x)` は、`x` を 0 に向かって切り捨てる（`to_int(-2.9)` は `-2`）。`-9223372036854775808.0` 以上 `9223372036854775808.0` 未満でなければ、実行時エラー（`FloatOutOfRange`）。`to_float(n)` は、IEEE 754 の最も近い値（同じ近さなら偶数）に丸める。 <!-- rule: builtin.to-int -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](../13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`arg_type_mismatch`](../13-diagnostics/05-codes.md) | エラー | 呼び出しの引数の型が合わない |
| [`assertion_failed`](../13-diagnostics/08-runtime-codes.md) | エラー | `assert`・`assert_eq`・`assert_ne` の検査が通らなかった |
| [`cannot_infer_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`deprecated_builtin`](../13-diagnostics/07-codes-modules.md) | 警告 | 警告 |
| [`fixed_out_of_range`](../13-diagnostics/08-runtime-codes.md) | エラー | `to_fixed` の結果が `fixed` の範囲に収まらない |
| [`float_out_of_range`](../13-diagnostics/08-runtime-codes.md) | エラー | `to_int` の結果が `int` の範囲に収まらない |
| [`invalid_command_use`](../13-diagnostics/05-codes.md) | エラー | 値を受ける位置・式の途中に、`@` を付けて組み込み関数を書いた |
| [`invalid_random_range`](../13-diagnostics/08-runtime-codes.md) | エラー | `random(最小, 最大)` の最小が最大より大きい |
| [`missing_return`](../13-diagnostics/05-codes.md) | エラー | 戻り値の型があるラベル・`fn` が、`return`（`fn` では末尾の式も）で返さずに末尾へ達しうる |
| [`not_constant`](../13-diagnostics/05-codes.md) | エラー | 定数式でない初期値・`const` の右辺・引数の既定値 |
| [`not_implemented`](../13-diagnostics/08-runtime-codes.md) | エラー | `todo()` を実行した |
| [`shadowed_builtin`](../13-diagnostics/07-codes-modules.md) | 警告 | 組み込み関数と同じ名前の変数 |
| [`unknown_command`](../13-diagnostics/05-codes.md) | エラー | 文として呼ぶもの以外の組み込み関数を `@` で呼んだ |
| [`unknown_function`](../13-diagnostics/05-codes.md) | エラー | 宣言されていない関数（`fn`・組み込み関数）の呼び出し |

### Rust との違い

- `random`・`visited`・`to_int` などは Yomi に固有の組み込み関数。
- `assert`・`assert_eq`・`assert_ne`・`todo` は、Rust ではマクロ（`assert!` など）。Yomi にはマクロがないので、`!` を付けない組み込み関数にした。失敗は panic ではなく実行時エラーで、`message` は書式の文字列ではなく `str`（`"${x}"` で値を埋め込む）。
