## 4.2 数の型と型の決まり方

数の型は、`int`（`i64`）・`float`（`f64`。有限の値だけ）・`fixed`（固定小数点）の 3 つである。型の間の暗黙の変換はせず、変換は組み込み関数（`to_int`・`to_float`・`to_fixed`）で書く。整数のリテラルは、`float`・`fixed` が求められる位置では、その型の値として読む。

```yomi
fn speed(base: int, rate: float) -> float {
    to_float(base) * rate + 1
}

fn steps(n: int) -> fixed {
    0.25fx * to_fixed(n)
}
```

### 型の検査と変換

- 型は静的に検査する。局所的な型推論を行い、関数のシグネチャには型注釈が必須である（[3.1](../03-items/01-functions.md)）。 <!-- rule: number-type.static -->
- `int` と `float` の暗黙の変換はしない。変換は、組み込み関数 `to_int`・`to_float`（[12.8](../12-builtins/08-functions.md)）で書く。`int` と `float` を混ぜた演算・代入・比較は、型の不一致（`type_mismatch`）。 <!-- rule: number-type.no-implicit-conversion -->
- ただし、**`float` が求められる位置に書いた整数リテラル**（単項の `-` を付けたもの（`-5`）を含む）は、`float` のリテラルとして扱う。変数・式の値は変換しない（`let n = 10` の `n` は `int` で、`float` には `to_float(n)` で渡す）。`float` が求められる位置は、次のとおり。
  - `fn`・コマンド・ラベルの `call` の `float` の引数（名前つきの引数と、引数の既定値を含む） <!-- rule: int-as-float.args -->
  - 型注釈が `float` の `let`、`float` の変数（`save var`・`persistent var` の初期値を含む）・フィールド・添字への代入と複合代入（`x += 1`） <!-- rule: int-as-float.let-and-variables -->
  - `float` を返す `fn` の `return` <!-- rule: int-as-float.return -->
  - `struct` のリテラルの `float` のフィールド、`enum` のバリアントの `float` の引数 <!-- rule: int-as-float.fields -->
  - 求められる型が `list<float>`・`map<K, float>`・`Option<float>` のときの要素・値（`let xs: list<float> = [1, 2.5]`） <!-- rule: int-as-float.elements -->
  - 算術（`+` `-` `*` `/`）と比べ（`<` `<=` `>` `>=` `==` `!=`）で、もう一方の辺が `float` の式のとき（`x * 2`・`10 < x`）。両辺が整数リテラルなら、`int` のまま（`1 + 2` は `int`） <!-- rule: int-as-float.operators -->

### `fixed`

- **`fixed`**：値は、`-2^47` 以上 `2^47` 未満の、1/65536 刻みの数（内部は `i64` の整数 ÷ 65536）。`int`・`float` との暗黙の変換はしない（混ぜると `type_mismatch`）。変換は、組み込み関数 `to_fixed`・`to_int`・`to_float`（[12.8](../12-builtins/08-functions.md)）で書く。
  - **リテラル**：`fixed` が求められる位置（上の `float` の位置の一覧の `float` を `fixed` に読み替えた位置）に書いた整数・小数のリテラル（単項の `-` を付けたものを含む）は、`fixed` の値として扱う。小数は、最も近い値に丸める（同じ近さなら、内部の整数が偶数のほう）。範囲外は、エラー（`fixed_literal_out_of_range`。引数 `value` は書いたリテラル）。`fixed` が求められない位置の小数のリテラルは `float`、整数のリテラルは `int`。接尾辞 `fx` を付けたリテラル（`1.5fx`・`-2fx`。[1.6](../01-lexical.md#16-リテラル)）は、位置によらず `fixed` で、丸めと範囲は同じ（`let v = 1.5fx` の `v` は `fixed`）。 <!-- rule: fixed.literal -->
  - **演算**：`+`・`-`・単項の `-`・`*`・`/`・`%`、比べ（`<` `<=` `>` `>=` `==` `!=`）。`*` は内部の整数の積を 65536 で割り、`/` は内部の整数を 65536 倍してから割り、どちらも 0 の方へ切り捨てる（途中の計算は桁あふれしない）。`%` は、内部の整数の剰余（`int` の `%` と同じ符号の規則）。結果が範囲外なら実行時エラー（`FixedOverflow`）、0 で割ると `DivisionByZero`。 <!-- rule: fixed.operators -->
  - `fixed` は、`map` のキーにでき（値が正確なため）、制約 `Eq`・`Ord`・`Key`（[3.1](../03-items/01-functions.md)）を満たし、並べ替えのキーにできる。`fixed` は予約語ではない（型の位置でだけ意味を持つ。[1.5](../01-lexical.md#15-予約語と名前の種類)）。 <!-- rule: fixed.key-and-constraints -->

### 型が決まらない位置

- 求められる型が決まらない位置（型注釈のない `let`・`${}` の中・メソッドの形の呼び出しの左辺（[6.1](../06-expressions/01-overview.md)）など）の整数リテラルは、`int` である。 <!-- rule: int-as-float.not-without-type -->
- 二項演算（算術・比べ・`==` `!=`）の左辺が、位置の型だけで型が決まる式（`None`・空の `[]`・型引数が引数で決まらない呼び出し（`rand::unit()`）など。[4.4](04-generics.md) の「型引数」）で、右辺がそうでも数のリテラルでもないときは、先に右辺の型を決め、`==` `!=` ならその型を、算術・比べなら右辺が `float`・`fixed` のときその型を、左辺の位置の型にする（`rand::unit() < 0.5fx` の `rand::unit()` は `fixed`、`None == Some(2)` の `None` は `Option<int>`）。 <!-- rule: int-as-float.left-operand -->
- `float` として扱う整数リテラルの絶対値が 2^53 を超えるときは、`float` で正確に表せないので、エラー（`int_literal_not_exact`。引数 `value` は書いた整数）。 <!-- rule: int-as-float.precision -->
- `float` は有限の値だけを持つ。`NaN` と `±∞` は値として現れず、`-0.0` も持たない（`0.0` にそろえる。[6.1](../06-expressions/01-overview.md)）。 <!-- rule: float.finite -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`fixed_literal_out_of_range`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `fixed` として読むリテラルが、`fixed` の範囲の外 |
| [`int_literal_not_exact`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `float` として扱う整数リテラルの絶対値が 2^53 を超える（`float` で正確に表せない。[4.1](../04-types/01-overview.md)） |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |

### Rust との違い

- 数の型の間の暗黙の変換はない（Rust と同じ）。整数のリテラルは、`float`・`fixed` の位置では、その型の値として読む（`let x: float = 1`）。
- `float` は有限の値だけで、`inf`・`NaN` を作る計算は実行時エラー。
