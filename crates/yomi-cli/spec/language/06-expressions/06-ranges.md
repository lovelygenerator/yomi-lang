## 6.6 範囲

範囲（`a..b`・`a..=b`）は、整数の区間を表す。`for` で数を順に受け取るほか、`list` と `str` の切り出し（`xs[a..b]`）と、`match` のパターンに使う。端を省いた範囲（`a..`・`..b`）は、切り出しとパターンだけに書ける。

```yomi
fn sum_to(n: int) -> int {
    let mut total = 0
    for i in 1..=n {
        total += i
    }
    total
}

fn head(xs: list<int>) -> list<int> {
    xs[..2]
}
```

構文は [6.1](01-overview.md) の `range_expr` である。

- `a..b` は、`a` 以上 `b` 未満の整数の範囲、`a..=b` は、`a` 以上 `b` 以下の範囲である。`a`・`b` は `int`（違えば `type_mismatch`）。左から評価する。 <!-- rule: range.bounds -->
- 範囲の値の型は、組み込みの `Range` である（[4.1](../04-types/01-overview.md)）。`a..=b` は、`a..(b + 1)` と同じ値になる（`b` が `int` の最大値なら、実行時エラー `IntegerOverflow`）。`a >= b` の範囲は空で、エラーにしない。 <!-- rule: range.type -->
- 範囲の演算子は、`||` より低く、結合しない（[6.1](01-overview.md) の優先順位）。`0..n + 1` は `0..(n + 1)`、`a..b..c` はエラー（`unexpected_token`）。メソッドを呼ぶときは `( )` で囲む（`(0..n).rev()`）。 <!-- rule: range.precedence -->
- **端のない範囲**（`a..`・`..b`・`..=b`・`..`）は、`list` の部分の添字（下の「`list` の部分」）と `str` の切り出し（[12.3](../12-builtins/03-str.md) の「str のメソッド」）と、`match` のパターン（下の「パターン」）にだけ書ける。ほかの位置はエラー（`open_range_not_allowed`）。値の型は持たない。行頭や `{ }` の中の `..式`（[8.1](../08-block-args.md) の集めるブロック）と struct の更新の `..base`・`..`（[3.4](../03-items/04-structs-enums.md)）は、範囲ではない。 <!-- rule: range.open-ended -->
- **値**：`Range` は、組み込みの `struct` `Range { start: int, end: int }`（`end` は含まない端）で、ほかの `struct` と同じ規則に従う（`r.start` の読み書き、`Range { start: 0, end: 3 }` のリテラル、値のセマンティクス、セーブ）。`==`・`!=` は `start` と `end` で比べる。制約 `Eq`・`Key` を満たし、`Ord` は満たさない。`${}` と REPL の表示では `0..3`（いつも含まない端の形）と書く。既定値は `0..0`。 <!-- rule: range.struct -->

| メソッド | 戻り値 | 意味 |
| --- | --- | --- |
| `r.contains(x)` | `bool` | `start <= x && x < end` |
| `r.len()` | `int` | 要素の数（空なら 0） |
| `r.is_empty()` | `bool` | 空か |
| `r.iter()` | `Iter<int>` | `start` から順に 1 ずつ増える反復子 |
| `r.rev()` | `Iter<int>` | `end - 1` から順に 1 ずつ減る反復子 |

- `r.step_by(n)` など、反復子のメソッド（下の表）は、範囲にも直接書ける。`r.iter().メソッド(…)` と同じ。 <!-- rule: range.iter-methods -->

**`for`**：`for i in 範囲 { … }` は、列を作らずに、`start` から `end - 1` までを順に `i` に入れる。範囲は、ループを始める前に 1 度だけ評価する。本体には停止点を書け、ループの途中でセーブ・ロードできる（[5.5](../05-statements/05-loops.md)）。`for i, x in 範囲` は書けない（`type_mismatch`）。

**`list` の部分**：`xs[a..b]` は、`xs` の `a` 番目から `b - 1` 番目までの新しい `list`（`list<T>`）。`a..=b` も書ける。`a > b`、または `b` が長さより大きいと、実行時エラー（`IndexOutOfRange`。引数 `index` は `b`（`a > b` のときは `a`）、`len`）。`a == b` は空の `list`。端のない形も書ける：`xs[a..]`（`a` 番目から最後まで）・`xs[..b]`・`xs[..=b]`・`xs[..]`（全部のコピー）。書かない端は、始めが 0、終わりが `xs.len()` で、範囲外の規則は同じ（`xs[a..]` は `a` が 0 未満か長さより大きいと `IndexOutOfRange`。引数 `index` は `a`）。代入の左辺（[5.3](../05-statements/03-assign.md) の `target`）には書けない（添字は `int` を求めるので `type_mismatch`）。 `str` にも同じ形で書け、バイトの位置で切る（[12.3](../12-builtins/03-str.md) の「str のメソッド」の「切り出し」。範囲の外と文字の途中は `str_index`）。

**パターン**：`match` のパターンに、`int` のリテラルの範囲 `1..=5`・`0..10`（`-` を付けたリテラルを含む）と、端のない範囲 `10..`（10 以上）・`..0`（0 未満）・`..=0`（0 以下）を書ける（[7.1](../07-patterns.md)）。値が範囲に入れば合う。空の範囲（`5..=1`・`3..3`）は、エラー（`empty_range_pattern`。引数 `start`・`end` は書いたリテラル）。網羅性の検査では、条件のないアームの `int` のリテラルと範囲のパターンが、`int` のすべての値を覆えば網羅する（`..0 | 0 | 1..`）。足りないときの `missing` は、覆われない区間を、範囲のパターンの書き方（1 つの値ならリテラル。`..0`・`5`・`6..=9`・`10..`）で並べる。前のアームが覆う区間に入るアームは、到達しない（`unreachable_pattern`）。

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`empty_range_pattern`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 合う値のない範囲のパターン（`5..=1`・`3..3`） |
| [`invalid_count`](../13-diagnostics/08-runtime-codes.md) | エラー | メソッドに、使えない数を渡した |
| [`iter_held_in_loop`](../13-diagnostics/06-codes-types-exprs.md) | 警告 | 反復子（`Iter`）を持つローカル変数を、ループの外で作った（またはループが回している）まま、ループの中の停止点のあとで使う |
| [`open_range_not_allowed`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 端のない範囲を、`list` の部分の添字・`str` の切り出し・パターンのほかに書いた |
| [`str_index`](../13-diagnostics/08-runtime-codes.md) | エラー | `str` の切り出し（`s[a..b]`）の端が、範囲の外か文字の途中 |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`unreachable_pattern`](../13-diagnostics/06-codes-types-exprs.md) | 警告 | `match` の、前のアームですべて合ってしまう（到達しない）アーム |

### Rust との違い

- 範囲は型 `Range`（`int` だけ）の値。端のない範囲（`a..`・`..b`）は、`list` の部分とパターンにだけ書ける。
- `str` の範囲の添字（`s[a..b]`）はバイトの位置で、文字の境目でなければ実行時エラー（Rust と同じ）。
