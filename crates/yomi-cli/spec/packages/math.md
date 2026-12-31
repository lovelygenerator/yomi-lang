# パッケージ `math`（yomi-std）

安定度：`stable`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

関数を持たない。`use std::math` は書けるが、使える名前はない（旧い関数は、下の「旧い関数」のとおり案内のエラーになる）。

円周率などの定数は、数の型の定数（`float::PI`・`fixed::PI` など。[language の 4.1](../language/04-types/01-overview.md)）で書く。絶対値・最小と最大・べき乗・平方根・三角関数などの計算は、数の型（`int`・`float`・`fixed`）の組み込みのメソッド（`x.abs()`・`x.sqrt()` など）で書く（[language の 6.1](../language/06-expressions/01-overview.md)「数の型のメソッド」）。

## 規則

- `math` の `RULES_VERSION`（[host の 3.1](../host/03-packages.md#31-パッケージ)）は 4。版が違うセーブを読むと、`LoadReport::changed_rules` に `math` が出る。 <!-- rule: pkg-math.rules-version -->
- 状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。 <!-- rule: pkg-math.stateless -->

## 旧い関数

次の関数は、数の型のメソッドと定数に置き換えた。台本で `math::名前(…)` と呼ぶと、エラー（`legacy_math_function`。引数 `name` は旧い名前、`suggestion` は新しい書き方）で、新しい書き方を案内する。メソッドの形（`x.abs_f()` など）で呼んだときも同じ（定数に置き換えた `pi`・`tau`・`pi_fx` を除く）。

| 旧い関数 | 新しい書き方 |
| --- | --- |
| `abs`・`abs_f`・`abs_fx` | `x.abs()` |
| `min`・`min_f`・`min_fx` | `a.min(b)` |
| `max`・`max_f`・`max_fx` | `a.max(b)` |
| `clamp`・`clamp_f`・`clamp_fx` | `x.clamp(lo, hi)` |
| `pow` | `base.pow(exp)` |
| `pow_f` | `base.powf(exp)` |
| `wrapping_add`・`wrapping_sub`・`wrapping_mul` | `a.wrapping_add(b)`・`a.wrapping_sub(b)`・`a.wrapping_mul(b)` |
| `floor`・`floor_fx` | `x.floor()` |
| `ceil`・`ceil_fx` | `x.ceil()` |
| `round`・`round_fx` | `x.round()` |
| `sqrt`・`sqrt_fx` | `x.sqrt()` |
| `hypot` | `x.hypot(y)` |
| `sin`・`sin_fx`・`cos`・`cos_fx` | `x.sin()` / `x.cos()` |
| `tan`・`asin`・`acos`・`atan` | `x.tan()`・`x.asin()`・`x.acos()`・`x.atan()` |
| `atan2`・`atan2_fx` | `y.atan2(x)` |
| `exp`・`ln` | `x.exp()`・`x.ln()` |
| `radians`・`degrees` | `x.to_radians()` / `x.to_degrees()` |
| `lerp_f`・`lerp_fx` | `a.lerp(b, t)` |
| `remap_f` | `x.remap(from_lo, from_hi, to_lo, to_hi)` |
| `pi` | `float::PI` |
| `tau` | `float::TAU` |
| `pi_fx` | `fixed::PI` |

## エラーコード

コマンドの実行時エラーは、コード（`パッケージ名.エラー名`）と、名前つきの引数を持つ（文面は持たない。表示は、ホストの責務）。VM の実行時エラーとしては、`command_failed`（[language の 13.8](../language/13-diagnostics/08-runtime-codes.md)）で、`VmErrorKind::CommandFailed { code, args }` からコードと引数を取り出せる。位置は VM が付け、状態は変わらない。引数の `command` は、コマンドの名前（`audio::play` など）、`arg` は引数の名前、小数の値は、文字列で渡す。

`math` 自身のコードはない。
