## 12.1 数の型のメソッドと定数

`int`・`float`・`fixed` は、Rust の `i64`・`f64` と同じ名前のメソッド（`abs`・`min`・`max`・`clamp`・`round`・`checked_add` など）と、定数（`int::MAX` など）を持つ。`use` は要らない。

```yomi
fn stats(hp: int, rate: float, step: fixed) -> str {
    let clamped = hp.clamp(0, 100)
    let rounded = (rate * 1.5).round()
    let next = step * 2
    "${clamped} ${rounded} ${next} ${int::MAX}"
}
```

`int`・`float`・`fixed` は、次の組み込みのメソッドを持つ。`use` は要らない。式の中と `fn` の中で使える（定数式には書けない。[3.2](../03-items/02-constants.md)）。

- 関数の多重定義はない（同じ名前の `fn` は `duplicate_name`。[3.1](../03-items/01-functions.md)）。型によって働きが同じものは、型によらず同じ名前のメソッドにする。 <!-- rule: num.no-overloading -->
- 戻り値の型は、表に書いたもののほかは、受け手と同じ型。受け手と同じ型の引数は、暗黙の変換をしない（`int` を `float` のメソッドに渡すと `type_mismatch`）。`float`・`fixed` の位置の整数リテラルは、[4.1](../04-types/01-overview.md) のとおり、その型のリテラルとして読む（`x.max(0)`・`x.clamp(0, 1)`）。 <!-- rule: num.return-type -->
- 受け手が整数リテラルなら `int`、小数のリテラルなら `float`（[4.1](../04-types/01-overview.md)。`2.abs()`・`1.5.floor()`）。単項の `-` は呼び出しより優先順位が低いので、`-2.abs()` は `-(2.abs())`（Rust と同じ）。 <!-- rule: num.literal-receiver -->
- `float` の計算（`powf`・`sqrt`・`hypot`・三角関数・逆三角関数・`exp`・`ln`）は、環境（OS・CPU）によらず同じ値になるよう、どの環境でも同じソフトウェアの計算で求める。`fixed` のメソッドのうち、表の「`fixed` の計算」が「`libm`」のもの（`sin`・`cos`・`atan2`・`powf`・`powi`・`tan`・`asin`・`acos`・`atan`・`exp`・`ln`・`log2`・`log10`・`log`・`cbrt`・`to_radians`・`to_degrees`）は、引数を `float` にして `float` と同じ計算をし、結果を最も近い `fixed`（同じ近さなら内部の整数が偶数のほう）に丸める。結果が数にならないか `fixed` の範囲の外（`ln` の 0 以下、`asin` の -1〜1 の外を含む）なら `fixed_overflow`。その結果は、同じ版の Yomi なら環境によらず同じだが、版をまたいで同じになるとは約束しない（[host の 1.7](../../host/01-execution/07-determinism.md#17-決定性)）。「整数」のもの（`hypot`・`remap`・`checked_*` など）は、内部の整数だけで計算する（`float` を通さない）。結果は、版や環境によらずビット単位で同じ。`lerp` の割合 `x` は `float` の値をそのまま正確に使う（`x` を `float` の計算で求めたなら、その値は `float` の約束に従う）。「—」は `fixed` の受け手を持たないもの。 <!-- rule: num.float-determinism -->

| メソッド | 受け手 | 戻り値 | `fixed` の計算 | 意味 |
| --- | --- | --- | --- | --- |
| `x.abs()` | `int`・`float`・`fixed` | 同じ型 | 整数 | 絶対値。`int` の最小値は `integer_overflow`、`fixed` の最小値は `fixed_overflow` |
| `x.min(y)` / `x.max(y)` | `int`・`float`・`fixed` | 同じ型 | 整数 | 小さいほう・大きいほう |
| `x.cmp(y)` | `int`・`float`・`fixed` | `Ordering` | 整数 | `x` と `y` を比べる（[3.6](../03-items/06-traits.md)。`<` と同じ順）。`str`・`bool`・`char`・タプルも同じメソッドを持つ（`str` は文字コードの順、`bool` は `false` が先、`char` はコードポイントの順、タプルは要素を前から） |
| `x.clamp(lo, hi)` | `int`・`float`・`fixed` | 同じ型 | 整数 | `lo` 以上 `hi` 以下に収める。`lo > hi` は実行時エラー（`invalid_clamp_range`。引数 `lo`・`hi` は `${}` の書き方の文字列） |
| `x.pow(exp: int)` | `int`・`fixed` | 同じ型 | 整数 | べき乗（`0.pow(0)` は `1`）。`exp < 0` は実行時エラー（`negative_exponent`。引数 `exp`）、結果が範囲外なら `integer_overflow`・`fixed_overflow`。`fixed` は、`exp` の 2 進の上の桁から順に `v = v * v`、その桁が 1 なら `v = v * x` と計算する（`v` は 1 から。`*` は `fixed` の `*` で、1 回ごとに 0 の向きに丸める。途中の掛け算が範囲を超えたら範囲外） |
| `x.wrapping_add(y)` / `x.wrapping_sub(y)` / `x.wrapping_mul(y)` | `int`・`fixed` | 同じ型 | 整数 | 足し算・引き算・掛け算。範囲を超えたら、64 ビットの 2 の補数で折り返す（実行時エラーにしない）。`fixed` は内部の整数を折り返す（`wrapping_mul` は `*` と同じく 0 の方へ切り捨てた積の下位 64 ビット） |
| `x.checked_add(y)` / `x.checked_sub(y)` / `x.checked_mul(y)` | `int`・`fixed` | `Option<同じ型>` | 整数 | 足し算・引き算・掛け算。範囲を超えたら `None`（実行時エラーにしない） |
| `x.checked_div(y)` / `x.checked_rem(y)` | `int`・`fixed` | `Option<同じ型>` | 整数 | `/`・`%` と同じ。`y` が 0 か、範囲を超える（`int` の最小値を `-1` で割るなど）なら `None` |
| `x.checked_pow(exp: int)` | `int`・`fixed` | `Option<同じ型>` | 整数 | `pow` と同じ。範囲を超えたら `None`。`exp < 0` は `pow` と同じく `negative_exponent` |
| `x.saturating_add(y)` / `x.saturating_sub(y)` / `x.saturating_mul(y)` | `int`・`fixed` | 同じ型 | 整数 | 足し算・引き算・掛け算。範囲を超えたら、その型の最大値か最小値で止める（`fixed` の `saturating_mul` は `*` と同じく 0 の方へ切り捨てる） |
| `x.saturating_pow(exp: int)` | `int`・`fixed` | 同じ型 | 整数 | `pow` と同じ。範囲を超えたら、最大値か最小値で止める（`x` が負で `exp` が奇数なら最小値、ほかは最大値）。`exp < 0` は `negative_exponent` |
| `x.div_euclid(y)` / `x.rem_euclid(y)` | `int`・`fixed` | 同じ型 | 整数 | ユークリッドの割り算と余り。余りは常に 0 以上 `y.abs()` 未満（`(-7).rem_euclid(3)` は `2`、`(-7).div_euclid(3)` は `-3`）。`x == y * x.div_euclid(y) + x.rem_euclid(y)`。`fixed` の `div_euclid` は整数の値（`-7.5` を `2.0` で割ると `-4.0`）、`rem_euclid` は正確な値。`y` が 0 なら `division_by_zero`、範囲を超えたら `integer_overflow`・`fixed_overflow` |
| `x.signum()` | `int`・`fixed` | 同じ型 | 整数 | 負なら `-1`、0 なら `0`、正なら `1` |
| `x.move_towards(target, max_delta)` | `int`・`float`・`fixed` | 同じ型 | 整数 | `target` へ向かって、`max_delta` まで進んだ値（引数は受け手と同じ型）。差が `max_delta` 以下なら `target`、`max_delta` が 0 以下なら `x`。結果は `x` と `target` の間なので、範囲を超えない。`float` は足し算・引き算・比べだけで計算する |
| `x.count_ones()` | `int` | `int` | — | 1 のビットの数（64 ビットの 2 の補数で数える。`(-1).count_ones()` は `64`） |
| `x.leading_zeros()` / `x.trailing_zeros()` | `int` | `int` | — | 上の桁から・下の桁から続く 0 のビットの数（`0` は `64`） |
| `x.rotate_left(n: int)` / `x.rotate_right(n: int)` | `int` | `int` | — | 64 ビットの回転。`n` が 64 以上なら 64 で割った余りだけ回す。負は実行時エラー（`invalid_shift`。引数 `amount`） |
| `x.wrapping_shl(n: int)` / `x.wrapping_shr(n: int)` | `int` | `int` | — | `<<`・`>>` と同じだが、量は下位 6 ビット（64 で割った余り。負の数も 2 の補数の下位 6 ビット）だけを使う（実行時エラーにしない） |
| `x.unsigned_shr(n: int)` | `int` | `int` | — | 符号を考えない右シフト（上の桁に 0 を入れる。`(-1).unsigned_shr(60)` は `15`）。`n` が 0〜63 の外なら `invalid_shift` |
| `x.unsigned_rem(n: int)` | `int` | `int` | — | `x` を符号なしの 64 ビットの数とみなし、`n` で割った余り（0 以上 `n` 未満。`(-1).unsigned_rem(10)` は `5`）。`n` が 0 なら `division_by_zero`、負なら `negative_divisor`（引数 `n`） |
| `x.floor()` / `x.ceil()` / `x.round()` | `float`・`fixed` | `int` | 整数 | 切り下げ・切り上げ・四捨五入（`round` の半分は 0 から遠いほうへ。`2.5.round()` は `3`、`(-2.5).round()` は `-3`）。`float` の結果が `int` の範囲（[12.8](08-functions.md) の `to_int` と同じ）の外なら `float_out_of_range` |
| `x.trunc()` | `float`・`fixed` | `int` | 整数 | 0 に向かって切り捨てる（`(-2.5).trunc()` は `-2`。`to_int` と同じ値）。範囲外は `floor` と同じ |
| `x.fract()` | `float`・`fixed` | 同じ型 | 整数 | 小数部 `x - x.trunc()`（符号は `x` と同じ。`(-2.5).fract()` は `-0.5`）。`float` の範囲の外の値でも、そのまま求める |
| `x.sqrt()` | `float`・`fixed` | 同じ型 | 整数 | 平方根（`fixed` は、正確な値を切り下げたもの）。負の数は実行時エラー（`negative_sqrt`。引数 `x` は `${}` の書き方の文字列） |
| `x.sin()` / `x.cos()` | `float`・`fixed` | 同じ型 | `libm` | 三角関数（ラジアン） |
| `y.atan2(x)` | `float`・`fixed` | 同じ型 | `libm` | 点 (x, y) の角度（ラジアン、-π 以上 π 以下。受け手が `y`。Rust と同じ） |
| `a.lerp(b, x: float)` | `int`・`float`・`fixed` | 同じ型 | 整数 | 線形補間 `a + (b - a) * x`（組み込みのトレイト `Lerp`（`Lerp<float>`）の実装。[3.6](../03-items/06-traits.md)。`x` の範囲は問わない）。`float` は `float` の計算のまま。`int`・`fixed` は、正確な値を、最も近い値に丸める（半分は 0 から遠いほうへ。`round` と同じ）。`x` が有限でなければ `non_finite_float`、結果が範囲外なら `non_finite_float`・`integer_overflow`・`fixed_overflow` |
| `a.lerp(b, t: fixed)` | `int`・`fixed` | 同じ型 | 整数 | 割合を `fixed` で受け取る線形補間（組み込みのトレイト `Lerp<fixed>` の実装。[3.6](../03-items/06-traits.md)）。`a + (b - a) * t` の正確な値を、最も近い値に丸める（半分は 0 から遠いほうへ）。`float` を通さない。結果が範囲外なら `integer_overflow`・`fixed_overflow`。どちらの `lerp` かは `t` の型で選ぶ（接尾辞のない数のリテラルは `float`。[3.6](../03-items/06-traits.md)） |
| `x.powf(exp)` | `float`・`fixed` | 同じ型 | `libm` | べき乗（`exp` は受け手と同じ型）。`fixed` は `float` で計算し、最も近い `fixed` に丸める。結果が有限でなければ `non_finite_float`（`fixed` は、結果が数でないか範囲外なら `fixed_overflow`） |
| `x.powi(n: int)` | `float`・`fixed` | 同じ型 | `libm` | 整数 `n` 乗（`powf` と同じ計算）。結果が有限でなければ `non_finite_float` |
| `x.tan()` | `float`・`fixed` | 同じ型 | `libm` | 正接 |
| `x.asin()` / `x.acos()` | `float`・`fixed` | 同じ型 | `libm` | 逆正弦・逆余弦。-1 以上 1 以下の外は `non_finite_float` |
| `x.atan()` | `float`・`fixed` | 同じ型 | `libm` | 逆正接 |
| `x.exp()` / `x.ln()` | `float`・`fixed` | 同じ型 | `libm` | e の x 乗・自然対数。結果が有限でないとき（`ln` の 0 以下を含む）は `non_finite_float` |
| `x.log2()` / `x.log10()` | `float`・`fixed` | 同じ型 | `libm` | 2 と 10 を底にする対数。0 以下は `non_finite_float` |
| `x.log(base)` | `float`・`fixed` | 同じ型 | `libm` | `base` を底にする対数（`x.ln() / base.ln()`）。結果が有限でないとき（`x` か `base` が 0 以下、`base` が 1）は `non_finite_float` |
| `x.cbrt()` | `float`・`fixed` | 同じ型 | `libm` | 立方根（負の数も求める。`(-8.0).cbrt()` は `-2.0`） |
| `x.hypot(y)` | `float`・`fixed` | 同じ型 | 整数 | 原点から点 (x, y) までの距離。`fixed` は内部の整数で正確な値を求めて切り下げる（`sqrt` と同じ。`(x * x + y * y).sqrt()` と違い、小さい値の 2 乗が刻みに切り捨てられず、大きい値の 2 乗もあふれない）。結果が範囲外なら `fixed_overflow` |
| `x.to_radians()` / `x.to_degrees()` | `float`・`fixed` | 同じ型 | `libm` | 度をラジアンに・ラジアンを度にする |
| `x.to_bits()` | `fixed` | `int` | 整数 | 内部の整数（値の 65536 倍。[1.6](../01-lexical.md#16-リテラル)）。`fixed::from_bits(n: int)` は逆に、内部の整数が `n` の `fixed` を作る |
| `x.round_to_bits(n: int)` | `fixed` | `fixed` | 整数 | 小数部 `n` ビットの刻み（2^-n）に丸める（半分は 0 から遠いほうへ。`round` と同じ）。`n` が 16 以上ならそのまま。`n` が負なら `invalid_shift`、結果が範囲外なら `fixed_overflow` |
| `x.remap(from_lo, from_hi, to_lo, to_hi)` | `float`・`fixed` | 同じ型 | 整数 | `x` を、`from_lo`〜`from_hi` の範囲から `to_lo`〜`to_hi` の範囲へ写す。`fixed` は正確に計算し、`to_lo` からの差を 0 の方へ切り捨てる。結果が範囲外なら `fixed_overflow`。`from_lo == from_hi` は実行時エラー（`empty_remap_range`。引数 `from` は `${}` の書き方の文字列） |

- `float` の `signum` は持たない。Rust の `f64::signum` は `0.0` に `1.0` を返し（`-0.0` を区別するため）、`-0.0` を持たない Yomi では `int`・`fixed` の `signum` と食い違うため。`float` は `x.min(0.0)` などの比べで書く。 <!-- rule: num.no-float-signum -->
- 円周率などの定数は、`float::PI`・`fixed::PI` など（[4.1](../04-types/01-overview.md)）か、`std::f64::consts::PI` など（[4.1](../04-types/01-overview.md)）。パッケージ `math` の旧い関数 `math::pi()` などは、エラーで新しい書き方を案内する（[packages/math.md](../../packages/math.md)）。 <!-- rule: num.pi-constants -->
- 受け手の型にないメソッドは、ほかのメソッドと同じく、可視の関数を探し（上の「メソッド形式の呼び出し」の解決の順）、なければ `unknown_method`。 <!-- rule: num.fallback-to-fn -->

### 定数

- **数の型の定数**：`i64::MAX`・`i64::MIN`（`int::MAX` なども）、`f64::MAX`・`f64::MIN`・`f64::MIN_POSITIVE`・`f64::EPSILON`（`float::` も）、`fixed::MAX`・`fixed::MIN`・`fixed::EPSILON`（`fixed` の最小の刻み `1/65536`）、数学の定数 `PI`・`TAU`・`E`・`FRAC_PI_2`・`FRAC_PI_4`・`SQRT_2`・`LN_2` を `float::PI`・`f64::PI`・`fixed::PI` のように書ける（`float` は Rust の `f64::consts` の同じ名前の定数、`fixed` は真の値に最も近い `fixed`）。値は Rust の同じ名前の定数と同じ（`fixed` は [1.6](../01-lexical.md#16-リテラル) の内部の整数の最大・最小）。`f64::NAN`・`f64::INFINITY` は持たない（`float` は有限の値だけ）。定数式（[3.2](../03-items/02-constants.md)）に書ける。 <!-- rule: num.type-constants -->
- **`std::f64::consts`**：`std::f64::consts::PI` のように、Rust の `f64::consts` の定数（`PI`・`TAU`・`E`・`SQRT_2`・`FRAC_1_SQRT_2`・`LN_2`・`LN_10`・`LOG2_E`・`LOG10_E`・`LOG2_10`・`LOG10_2`・`FRAC_PI_2`・`FRAC_PI_3`・`FRAC_PI_4`・`FRAC_PI_6`・`FRAC_PI_8`・`FRAC_1_PI`・`FRAC_2_PI`・`FRAC_2_SQRT_PI`。型は `float`）を書ける。`use std::f64::consts` のあとは `consts::PI`、`use std::f64::consts::PI` のあとは `PI` と書ける（使わなければ `unused_import`。ない名前は `unknown_module`）。定数式に書ける。 <!-- rule: num.f64-consts -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`division_by_zero`](../13-diagnostics/08-runtime-codes.md) | エラー | 0 で割った（`int` でも `float` でも） |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`empty_remap_range`](../13-diagnostics/08-runtime-codes.md) | エラー | `x.remap(…)` の `from_lo` と `from_hi` が等しい |
| [`fixed_overflow`](../13-diagnostics/08-runtime-codes.md) | エラー | `fixed` の演算の結果が `fixed` の範囲に収まらない |
| [`float_out_of_range`](../13-diagnostics/08-runtime-codes.md) | エラー | `to_int` の結果が `int` の範囲に収まらない |
| [`integer_overflow`](../13-diagnostics/08-runtime-codes.md) | エラー | 整数がオーバーフローした |
| [`invalid_clamp_range`](../13-diagnostics/08-runtime-codes.md) | エラー | `x.clamp(lo, hi)` の `lo` が `hi` より大きい |
| [`invalid_shift`](../13-diagnostics/08-runtime-codes.md) | エラー | シフトの量が 0〜63 の外（`<<`・`>>`・`unsigned_shr`）か、回転の量が負（`rotate_left`・`rotate_right`） |
| [`negative_divisor`](../13-diagnostics/08-runtime-codes.md) | エラー | `x.unsigned_rem(n)` の `n` が負 |
| [`negative_exponent`](../13-diagnostics/08-runtime-codes.md) | エラー | `x.pow(exp)` の `exp` が負 |
| [`negative_sqrt`](../13-diagnostics/08-runtime-codes.md) | エラー | 負の数の `sqrt` |
| [`non_finite_float`](../13-diagnostics/08-runtime-codes.md) | エラー | `float` の演算の結果が `NaN` か `±∞` になった |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unknown_method`](../13-diagnostics/06-codes-types-exprs.md) | エラー | その型に無いメソッド |
| [`unknown_module`](../13-diagnostics/07-codes-modules.md) | エラー | 存在しないモジュールの `use`・参照 |
| [`unused_import`](../13-diagnostics/07-codes-modules.md) | 警告 | `use` したのに、使っていない（`name` は `use` に書いたパス） |

### Rust との違い

- `float` は有限の値だけで、`inf`・`NaN` を作る計算は実行時エラー。`-0.0` はない。
- 整数のあふれは実行時エラー（`wrapping_*`・`checked_*`・`saturating_*` は Rust と同じ）。
