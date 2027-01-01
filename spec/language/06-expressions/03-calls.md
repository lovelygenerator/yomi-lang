## 6.3 呼び出し

呼び出しは `名前(引数, …)` と書く。第 1 引数を前に出したメソッドの形（`x.f(…)`）でも、`fn` を呼べる（Kotlin の拡張関数に近い）。`infix fn` は `左 名前 右` の形（中置）で呼べる。

```yomi
fn clamp_hp(hp: int, max: int) -> int {
    hp.min(max).max(0)
}

infix fn times(s: str, n: int) -> str {
    s.repeat(n)
}

fn demo() -> str {
    let hp = clamp_hp(120, max: 100)
    let line = "=" times 3
    "${line} ${hp.clamp_hp(50)}"
}
```

### メソッド形式の呼び出し

`x.f(引数, …)` は、組み込みのメソッドのほかに、**関数を、第 1 引数を前に出した形で呼ぶ書き方**として読める。式の中だけの書き方で、`x.f(a, b)` は `f(x, a, b)` と同じ意味になる（受け手 `x` を先に評価し、引数を左から順に評価する）。

- **解決の順**：`a.b(…)` の `a` が、変数でもフィールドの読み出しでもなく、モジュール・パッケージの名前なら、従来どおり、そのモジュールの関数の呼び出し（`text::pad_left(s, 3)`。[3.1](../03-items/01-functions.md)）。そうでなければ、`a` の型 `T` を静的に決めて、次の順に探す。 <!-- rule: method-call.resolve-order -->
  1. `T` の組み込みのメソッド（`list`・`map`・`Option`・`Result`、数の型、`Range`・`Iter`（[6.6](06-ranges.md)）。[6.1](01-overview.md)）。あれば、それが勝つ。同じ名前の関数があっても、組み込みを使う（診断にしない）。
  2. `T` の固有のメソッド（[3.7](../03-items/07-impl.md)）。あれば、それが勝つ。同じ名前のトレイトのメソッド・関数があっても、固有のメソッドを使う（診断にしない）。
  3. 可視の関数のうち、名前が `b` で、第 1 引数の型が `T` と同じもの。型は完全に同じでなければならない（暗黙の変換はしない）。あわせて、可視のトレイト（自分のモジュールのものと、`use` したモジュールのもの）のうち、`T` が実装しているもの（`T` が型引数なら制約のトレイト、`dyn` ならそのトレイト）の、名前が `b` のメソッド（[3.6](../03-items/06-traits.md)）。関数とトレイトのメソッドは同じ順位で、合わせて 2 つ以上なら `ambiguous_method`。
- **可視の関数**：自分のモジュールの `fn` と、`use` したモジュールの `fn`（[9.3](../09-modules/03-use.md) で、`モジュール名::名前(…)` と書けるもの）。`use` したパッケージのコマンドのうち、式の中で呼べるもの（問い合わせ型。[6.1](01-overview.md)）。副作用型・停止型のコマンドは、メソッドの形では呼べない（`@` を付けて文として呼ぶ。[2.2](../02-lines.md#22-コマンド行)）。`use` していないモジュール・パッケージの関数は、メソッドの形でも見えない（`unknown_method`）。メソッドの形での解決も、その `use` を使ったものとして数える（`unused_import` の判定。[9.3](../09-modules/03-use.md)）。 <!-- rule: method-call.visible-fns -->
- 解決した関数が複数あれば、`ambiguous_method`（引数 `name`・`candidates`。候補は `モジュール名::名前` の一覧）。受け手の型が `T` でない関数は、候補にならない。1 つの宣言は、いくつもの `use`（`use m` と `use m::名前`、`pub use` での再公開など）から届いても、1 つの候補として数える。 <!-- rule: method-call.ambiguous -->
- **引数**：受け手のあとの引数は、通常の呼び出しと同じ規則に従う（既定値・名前つきの引数。[3.1](../03-items/01-functions.md)）。受け手は第 1 引数なので、名前つきでは渡せない。組み込みのメソッドには、従来どおり、名前つきの引数を渡せない。 <!-- rule: method-call.args -->
- **書き換える受け手**：解決した関数・メソッドの第 1 引数（`self`）が書き換える引数（`&mut T`・`&mut self`。[3.1](../03-items/01-functions.md)）なら、受け手を `&mut` で渡す（`hero.damage(3)` は `damage(&mut hero, 3)` と同じ）。受け手に `&mut` は書かない。受け手は場所（[5.1](../05-statements/01-overview.md) の `target`）でなければならない（`mut_ref_not_place`）。 <!-- rule: method-call.mut-receiver -->
- **文として書くとき**：メソッドの形の呼び出しを文として書くときは、`受け手.名前(…)`（[2.4](../02-lines.md#24--なしの呼び出しの文)）か `@受け手.名前(…)`（[2.2](../02-lines.md#22-コマンド行)）と書く。戻り値は捨てる。 <!-- rule: method-call.statement -->
- **補足**：例：`use std::text` のあと、`name.trim().pad_left(8)` は `text::pad_left(name.trim(), 8)` と同じ（`trim` は str の組み込みのメソッド）。ラムダ式を取る関数も、通常の呼び出しと同じ規則で、引数の型からラムダ式の引数の型が決まる（[6.4](04-lambdas.md)）。
- 式の標準書式（[15.13](../15-format.md#1513-式の標準書式)）は、書かれた形のまま出す（メソッドの形と、通常の呼び出しの形を、相互に書き換えない）。 <!-- rule: method-call.fmt -->

### 中置の呼び出し

`infix fn`（[3.1](../03-items/01-functions.md)）と、ホストが中置にした問い合わせ型のコマンド（[host の 2.4](../../host/02-registry.md#24-登録の書き方)）は、`左 名前 右` の形で呼べる（`a dot b`）。`名前(左, 右)` と同じ意味で、左、右の順に評価する。

- **名前**：識別子（`::` を付けない）。予約語と文脈つきの語（[1.5](../01-lexical.md#15-予約語と名前の種類)）は書けない。 <!-- rule: infix-call.name -->
- **解決**：名前は、`名前(左, 右)` と書いたときと同じ規則で探す（[3.1](../03-items/01-functions.md)。自分のモジュールの `fn`、集めるブロックの中では、いちばん内側の集めるブロックの `T` のモジュールの関数も。[8.1](../08-block-args.md) の「名前の省略」）。`use モジュール::*`・`use パッケージ::*`（[9.3](../09-modules/03-use.md) の「use … ::*」）で持ち込んだ名前も、同じに探す。名前だけで持ち込んでいないほかのモジュール・パッケージの関数は、集めるブロックの名前の省略が効く位置でなければ、中置では呼べない（中置の名前には `::` を付けられないため）。見つかった関数に中置の印がなければ `not_infix`（引数 `name`）、見つからなければ `unknown_function`。引数の型は、ふつうの呼び出しと同じに検査する。組み込みのメソッド（`list`・`map`・`Option`・`Result`・数の型）と組み込み関数（[12.8](../12-builtins/08-functions.md)）は、中置では呼べない。 <!-- rule: infix-call.resolve -->
- **右の式**：第 2 引数の型を求められる型として読む（`float` の位置の整数リテラルは `float`。[4.1](../04-types/01-overview.md)）。型が違えば `arg_type_mismatch`（`名前(左, 右)` と同じ）。 <!-- rule: infix-call.right -->
- 定数式（[3.2](../03-items/02-constants.md)）には書けない（`not_constant`）。標準書式（[15.13](../15-format.md#1513-式の標準書式)）は `左 名前 右` のまま（呼び出しの形に書き換えない）。 <!-- rule: infix-call.not-constant -->
- 優先順位は、算術・ビット演算子（`|` まで）より低く、比べる演算子より高い。左結合（`a dot b dot c` は `(a dot b) dot c`、`a + b dot c` は `(a + b) dot c`、`a dot b < 1` は `(a dot b) < 1`）。 <!-- rule: infix-call.precedence -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`ambiguous_method`](../13-diagnostics/06-codes-types-exprs.md) | エラー | メソッドの形で呼べる可視の関数・トレイトのメソッドが複数ある |
| [`arg_type_mismatch`](../13-diagnostics/05-codes.md) | エラー | 呼び出しの引数の型が合わない |
| [`mut_ref_not_place`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `&mut` のあとや、書き換える受け手（`&mut self`）の位置に、場所（変数・フィールド・添字・タプルの要素）でない式を書いた（`name` は呼び出し先） |
| [`not_constant`](../13-diagnostics/05-codes.md) | エラー | 定数式でない初期値・`const` の右辺・引数の既定値 |
| [`not_infix`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 中置の印のない関数を、`左 名前 右` の形で呼んだ |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unknown_function`](../13-diagnostics/05-codes.md) | エラー | 宣言されていない関数（`fn`・組み込み関数）の呼び出し |
| [`unknown_method`](../13-diagnostics/06-codes-types-exprs.md) | エラー | その型に無いメソッド |
| [`unused_import`](../13-diagnostics/07-codes-modules.md) | 警告 | `use` したのに、使っていない（`name` は `use` に書いたパス） |

### Rust との違い

- 名前つきの引数（`f(x: 1)`）と、省いた引数の既定値がある。
- `fn` を、第 1 引数を受け手にしたメソッドの形（`xs.first()`）でも呼べる。
- コマンドの呼び出し（`@名前(…)`）は Yomi に固有。
