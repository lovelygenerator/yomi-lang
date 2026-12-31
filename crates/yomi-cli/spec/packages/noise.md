# パッケージ `noise`（yomi-std）

安定度：`experimental`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

なめらかに変わる乱れ（グラディエントノイズ）の値。スケッチの揺らぎ・地形・雲・手ぶれなどに使う。関数は、すべて、問い合わせ型コマンド（[host の 2.3](../host/02-registry.md#23-コマンドの種類)）を呼ぶパッケージのソース（[host の 3.1a](../host/03-packages.md#31a-パッケージのソース)）の `fn` で、乱数の系列を使わない。`use std::noise` のあと、`noise::perlin2(x, y)` のように呼ぶ。

- **定数式**：`noise` の関数は、定数式（`const` の右辺・`const fn` の本体。[language の 3.2](../language/03-items/02-constants.md)）では呼べない（`not_constant`）。`const`・モジュール変数の初期値には書けないので、ラベルや `fn` の中で求める。 <!-- rule: pkg-noise.const-expr -->

## 例

```yomi
use std::noise

fn sway(t: float) -> float {
    return noise::perlin(t * 0.5, seed: 7) * 12.0
}

fn height(x: int, y: int) -> float {
    return noise::fbm2(to_float(x) * 0.05, to_float(y) * 0.05, octaves: 5)
}
```

## 規則

- 値は −1 以上 1 以下で、型は座標と同じ（`float` か `fixed`）。格子点（座標がすべて整数）では 0。座標を少し動かすと、値も少しだけ変わる。 <!-- rule: pkg-noise.range -->
- 同じ引数なら、いつも同じ値になる（環境によらない）。状態を持たず、乱数の系列を進めない。違う模様が欲しいときは、`seed` を変える。 <!-- rule: pkg-noise.deterministic -->
- **補足**：座標の単位は格子の 1 目。細かく揺らしたいときは座標を大きく（`perlin(t * 4.0)`）、ゆっくり揺らしたいときは小さくする。
- **補足**：関数は、パッケージのソースの `fn` で、下の「トレイト `noise::Coord`」で `float` と `fixed` の座標に使える。型引数 `T` は座標で決まり、座標がすべて接尾辞のない数のリテラルなら `float`（既定の型。[language の 3.1](../language/03-items/01-functions.md)）。`lacunarity`・`gain` も同じ型。`fixed` の座標では、整数だけで計算する（下の「`fixed` の計算」）。Yomi の版をまたいでも同じ値になる（[host の 1.7](../host/01-execution/07-determinism.md#17-決定性)）。`float` と同じ形の模様だが、値はビット単位では一致しない。
- 状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。`RULES_VERSION` は 1。 <!-- rule: pkg-noise.stateless -->

## 関数

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `perlin<T: noise::Coord = float>(x: T, seed: int = 0)` | `T` | 1 次元のノイズ |
| `perlin2<T: noise::Coord = float>(x: T, y: T, seed: int = 0)` | `T` | 2 次元のノイズ |
| `perlin3<T: noise::Coord = float>(x: T, y: T, z: T, seed: int = 0)` | `T` | 3 次元のノイズ（2 次元の模様を時間 `z` で動かすときなど） |
| `fbm<T: noise::Coord = float>(x: T, octaves: int = 4, lacunarity: T = 2.0, gain: T = 0.5, seed: int = 0)` | `T` | 1 次元のノイズを `octaves` 回重ねたもの（下の「重ね合わせ」） |
| `fbm2<T: noise::Coord = float>(x: T, y: T, octaves: int = 4, lacunarity: T = 2.0, gain: T = 0.5, seed: int = 0)` | `T` | 2 次元のノイズを重ねたもの |
| `fbm3<T: noise::Coord = float>(x: T, y: T, z: T, octaves: int = 4, lacunarity: T = 2.0, gain: T = 0.5, seed: int = 0)` | `T` | 3 次元のノイズを重ねたもの |

## トレイト `noise::Coord`

関数の型引数の制約。パッケージのソースで宣言し、`float` と `fixed` に実装する（利用者の型には使わない）。

```yomi
trait Coord {
    fn noise1(x: Self, seed: int) -> Self
    fn noise2(x: Self, y: Self, seed: int) -> Self
    fn noise3(x: Self, y: Self, z: Self, seed: int) -> Self
    fn sum1(x: Self, octaves: int, lacunarity: Self, gain: Self, seed: int) -> Self
    fn sum2(x: Self, y: Self, octaves: int, lacunarity: Self, gain: Self, seed: int) -> Self
    fn sum3(x: Self, y: Self, z: Self, octaves: int, lacunarity: Self, gain: Self, seed: int) -> Self
}
```

## 計算

結果が環境によらず同じになるよう、計算の手順を定める。整数は 64 ビットの 2 の補数で、桁あふれは折り返す。

- **格子**：座標 `x` ごとに、`i = x.floor()`（`int` の範囲の外は、最も近い端の値）と `f = x - i`（0 以上 1 未満）を求める。 <!-- rule: pkg-noise.float.lattice -->
- **ハッシュ**：`mix(z)` は splitmix64 の仕上げ（`z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9`、`z = (z ^ (z >> 27)) * 0x94D049BB133111EB`、`z ^ (z >> 31)`。シフトは符号なし）。格子点 `(i, j, k)` のハッシュは、1 次元が `mix(mix(seed) ^ i)`、2 次元が `mix(mix(mix(seed) ^ i) ^ j)`、3 次元が `mix(mix(mix(mix(seed) ^ i) ^ j) ^ k)`。 <!-- rule: pkg-noise.float.hash -->
- **勾配**：ハッシュ `h` から、格子点の勾配を決める。
  - 1 次元：`(h >> 11) × 2^-53 × 2 − 1`（−1 以上 1 未満）。 <!-- rule: pkg-noise.float.gradient-1d -->
  - 2 次元：`h >> 61`（0〜7）番目の、長さ 1 の 8 方向（`(1, 0)` から反時計回りに 45° ずつ。斜めの成分は `0.7071067811865476`）。 <!-- rule: pkg-noise.float.gradient-2d -->
  - 3 次元：`(h >> 32) % 12` 番目の、立方体の辺の中点への 12 方向（`(1, 1, 0)`・`(-1, 1, 0)`・`(1, -1, 0)`・`(-1, -1, 0)`・`(1, 0, 1)`・`(-1, 0, 1)`・`(1, 0, -1)`・`(-1, 0, -1)`・`(0, 1, 1)`・`(0, -1, 1)`・`(0, 1, -1)`・`(0, -1, -1)` の順）。 <!-- rule: pkg-noise.float.gradient-3d -->
- **値**：点を囲む格子点ごとに、勾配と「格子点から点への差」の内積を求め、`fade(t) = t³(t(6t − 15) + 10)` で重みをつけて、軸の順（`x`、`y`、`z`）に線形補間する（Perlin の改良版と同じ）。最後に、1 次元は 2、2 次元は `1.4142135623730951`、3 次元は `0.816496580927726` を掛け、−1〜1 に収める。 <!-- rule: pkg-noise.float.value -->

## 重ね合わせ

`fbm` は、周波数を `lacunarity` 倍ずつ上げ、振幅を `gain` 倍ずつ下げながら、`octaves` 個のノイズを足し、振幅の和で割る（fractional Brownian motion）。

- `o` 番目（0 から）のノイズは、座標を `lacunarity` の `o` 乗倍し、種を `seed + o`（折り返す）にしたもの。振幅は `gain` の `o` 乗。 <!-- rule: pkg-noise.fbm.octave -->
- 結果は −1 以上 1 以下。`gain` が 0 なら、最初のノイズと同じ値。 <!-- rule: pkg-noise.fbm.range -->
- `octaves` は 1〜16。外れれば実行時エラー（`noise.bad_octaves`）。`lacunarity` は 0 より大きく、`gain` は 0 以上でなければならない（`noise.out_of_range`）。 <!-- rule: pkg-noise.fbm.octaves-limit -->
- 掛けた座標が有限でなくなったら、実行時エラー（`NonFiniteFloat`）。 <!-- rule: pkg-noise.fbm.non-finite -->
- `octaves` の数を、`run` の仕事の量に足す（[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限)）。 <!-- rule: pkg-noise.fbm.cost -->

## `fixed` の計算

`fixed` の座標では、上の「計算」「重ね合わせ」と同じ手順を、内部の整数（値の 65536 倍。[language の 4.1](../language/04-types/01-overview.md)）で行う。ハッシュは同じ。右シフトは算術シフト（負の数は −∞ の向きに丸める）。

- **格子**：座標の内部の整数 `X` から、`i = X >> 16`、`f = X & 0xFFFF`（0 以上 65536 未満）。 <!-- rule: pkg-noise.fixed.lattice -->
- **重み**：`fade(f) = f³ × (6f² − 15 × 65536 × f + 10 × 65536²) >> 64`（正確な値を切り下げた、65536 倍の値）。 <!-- rule: pkg-noise.fixed.fade -->
- **勾配**（65536 倍）：1 次元は `(h >> 47) − 65536`（−65536 以上 65536 未満）。2 次元は上と同じ 8 方向で、斜めの成分は `46341`。3 次元は上と同じ 12 方向で、成分は `±65536` か 0。 <!-- rule: pkg-noise.fixed.gradient -->
- **値**：格子点ごとの内積（勾配 × 差。2^32 倍の値）を、軸の順に `a + ((b − a) × w >> 16)`（`w` は重み）で補間する。最後に、1 次元は `× 2 >> 16`、2 次元は `× 92682 >> 32`、3 次元は `× 53509 >> 32` で 65536 倍の値にし、−65536〜65536 に収める。 <!-- rule: pkg-noise.fixed.value -->
- **重ね合わせ**：`o` 番目の周波数と振幅は、`lacunarity` と `gain` を `o` 回掛けたもの（`fixed` の `*` と同じく、1 回ごとに 0 の向きに丸める）。座標は周波数を掛けたもの（同じ丸め）。結果は、ノイズ（65536 倍）と振幅の積の和を振幅の和で割り、0 の向きに丸めたもの。掛けた座標・周波数・振幅が範囲外なら、実行時エラー（`fixed_overflow`）。`octaves`・`lacunarity`・`gain` の検査は `fbm` と同じ（`noise.out_of_range` の `value` は `fixed` の `${}` の書き方）。 <!-- rule: pkg-noise.fixed.fbm -->

## エラーコード

コードの扱いは、[math.md](math.md) の「エラーコード」と同じ。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `noise.bad_octaves` | `command`, `octaves` | `fbm` の `octaves` が 1〜16 の外 |
| `noise.out_of_range` | `command`, `arg`, `value` | `fbm` の `lacunarity` が 0 以下、または `gain` が負（`value` は文字列） |
