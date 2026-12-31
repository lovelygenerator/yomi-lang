# パッケージ `color`（yomi-std）

安定度：`stable`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

色（RGBA）と、色の行列（4×5）、色の集合（パレット・グラデーション）を、値として作って読む。関数は、すべて、副作用・乱数・状態の変更がない。`use std::color` のあと、`color::rgb(1.0, 0.5, 0.0)` のように呼ぶ。メソッドの形（[language の 6.3](../language/06-expressions/03-calls.md)）でつないで書ける（`c.with_alpha(0.5).to_hex()`）。

## 例

```
use std::color

fn sky(t: float) -> color::Color {
    let g = color::gradient([
        (0.0, color::hex("#0b1d51")),
        (0.5, color::hex("#ff8c42")),
        (1.0, color::hex("#87ceeb")),
    ], space: color::Space::Oklab)
    return g.sample(t)
}

fn filter(t: float) -> color::Matrix {
    return color::identity().lerp(color::sepia() * color::contrast(1.2), t)
}
```

## 規則

- 色は sRGB の赤・緑・青と不透明度で、成分は `float`（0.0〜1.0）。不透明度は、乗算済みでない（色の成分に掛けていない）値である。 <!-- rule: pkg-color.srgb -->
- 色を作る関数は、成分が範囲の外なら実行時エラー（`color.out_of_range`）。補間・行列の結果は、成分ごとに 0.0〜1.0 に収める（行き過ぎるイージングでも、色として正しい値になる）。結果が有限でなければ `NonFiniteFloat`（[language の 6.1](../language/06-expressions/01-overview.md)）。 <!-- rule: pkg-color.out-of-range -->
- 角度は、ラジアン（`geom` と同じ）。 <!-- rule: pkg-color.radians -->
- `float` の結果は、環境によらず同じである（累乗・立方根は `math` と同じソフトウェアの計算で求める）。 <!-- rule: pkg-color.deterministic -->
- 色空間を選べる関数は、`color::Space` を受け取る。`Srgb` は保存した成分のまま、`LinearSrgb` は光の強さに比例する値（sRGB の伝達関数を外した値）、`Oklab` は見た目の差がそろう空間（Björn Ottosson の OKLab）で計算し、結果を sRGB に戻す。不透明度は、どの空間でもそのまま線形に補間する。 <!-- rule: pkg-color.space -->
- **補足**：型と、組み立ての関数はパッケージのソース（[host の 3.1a](../host/03-packages.md#31a-パッケージのソース)）にあり、計算は Rust のコマンドで行う。状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。

- **定数式**：`color::tints`・`color::shades`・`color::ramp`（個数を引数で受ける）と、パッケージの中だけで使う補間の関数を除くコマンドは、定数の問い合わせ型（[host の 2.3](../host/02-registry.md#23-コマンドの種類)・[2.4](../host/02-registry.md#24-登録の書き方)）で、`const` の右辺などの定数式と `const fn` の本体でも呼べる（[language の 3.3](../language/03-items/03-module-variables.md)・[language の 3.1](../language/03-items/01-functions.md)）。演算子（行列の `*`）とメソッドの形の呼び出しは、定数式には書けない（`color::apply(m, c)` のように関数の形で書く）。`color::WHITE`・`color::BLACK`・`color::TRANSPARENT` も定数式で読める。 <!-- rule: pkg-color.const-expr -->

```
use std::color

const BRAND = color::hex("#3366ff")
const BRAND_SOFT = color::mix(BRAND, color::WHITE, 0.6)
const ON_BRAND = color::WHITE
```

## 型

| 型 | 種類 | 中身 |
| --- | --- | --- |
| `color::Color` | `struct` | `r: float`, `g: float`, `b: float`, `a: float` |
| `color::Row` | `struct` | `r: float`, `g: float`, `b: float`, `a: float`, `k: float`（行列の 1 行。出力の成分 = `r × 赤 + g × 緑 + b × 青 + a × 不透明度 + k`） |
| `color::Matrix` | `struct` | `r: color::Row`, `g: color::Row`, `b: color::Row`, `a: color::Row`（4×5 の色の行列。各行が出力の 1 成分） |
| `color::Space` | `enum` | `Srgb`・`LinearSrgb`・`Oklab` |
| `color::Palette` | `struct` | `entries: list<(str, color::Color)>`（非公開）（名前つきの色の並び） |
| `color::Gradient` | `struct` | `stops: list<(float, color::Color)>`, `space: color::Space`（どちらも非公開）（位置つきの色の並び。位置は小さい順） |

- `color::Color`・`color::Matrix` は、組み込みのトレイト `Lerp`（[language の 3.6](../language/03-items/06-traits.md)）を実装する。どちらも成分ごとの線形補間（`Color` は `Srgb` の `mix` と同じで、結果を 0.0〜1.0 に収める。`Matrix` は 20 個の値をそのまま補間し、収めない）。`tween::Track<color::Color>` で動かせる。 <!-- rule: pkg-color.lerp -->
- `color::Palette`・`color::Gradient` のフィールドは非公開（[language の 3.4](../language/03-items/04-structs-enums.md)）。作るのは `palette`・`gradient` だけで、読むのは下の関数と、固有のメソッド `p.iter()`（`Iter<(str, color::Color)>`。並びの順）・`g.iter()`（`Iter<(float, color::Color)>`。位置の順）・`g.space()`（`color::Space`）。`${}` は `Palette { .. }`・`Gradient { .. }`。 <!-- rule: pkg-color.private-fields -->
- `color::Matrix` は、`*` で合成する（`m1 * m2` は、`m2` をかけてから `m1` をかける。`geom::Affine` と同じ）。 <!-- rule: pkg-color.matrix-mul -->
- 定数：`color::WHITE`（`rgb(1, 1, 1)`）・`color::BLACK`（`rgb(0, 0, 0)`）・`color::TRANSPARENT`（`rgba(0, 0, 0, 0)`）。 <!-- rule: pkg-color.constants -->

## 色

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `rgb(r: float, g: float, b: float)` | `color::Color` | 不透明度 1.0 の色 |
| `rgba(r: float, g: float, b: float, a: float)` | `color::Color` | 色 |
| `rgb255(r: int, g: int, b: int)` | `color::Color` | 0〜255 の整数から、不透明度 1.0 の色（各成分を 255 で割る） |
| `rgba255(r: int, g: int, b: int, a: int)` | `color::Color` | 0〜255 の整数から、色 |
| `gray(v: float)` | `color::Color` | 灰色（`rgb(v, v, v)`） |
| `hex(code: str)` | `color::Color` | `#RRGGBB` または `#RRGGBBAA`（16 進。大文字・小文字を問わない）から、色。形が違えば `color.invalid_hex` |
| `hsv(h: float, s: float, v: float)` | `color::Color` | 色相（ラジアン）・彩度・明度から、不透明度 1.0 の色。`h` は 2π で割った余り（0 以上 2π 未満）にしてから使う |
| `with_alpha(c: color::Color, a: float)` | `color::Color` | 不透明度だけを替えた色 |
| `mix(a: color::Color, b: color::Color, x: float, space: color::Space = Srgb)` | `color::Color` | 色空間 `space` での線形補間（`Srgb` なら `a.lerp(b, x)` と同じ） |
| `luminance(c: color::Color)` | `float` | 相対輝度（`LinearSrgb` の `0.2126 × 赤 + 0.7152 × 緑 + 0.0722 × 青`） |
| `to_rgba255(c: color::Color)` | `list<int>` | 0〜255 の整数 4 つ。各成分は、255 倍して四捨五入する（半分は 0 から遠いほう） |
| `to_hex(c: color::Color)` | `str` | `#rrggbbaa`（小文字）。丸め方は `to_rgba255` と同じ |
| `to_hsv(c: color::Color)` | `(float, float, float)` | 色相（ラジアン。0 以上 2π 未満。灰色なら 0）・彩度・明度 |

## 色の行列

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `identity()` | `color::Matrix` | 何も変えない行列 |
| `apply(m: color::Matrix, c: color::Color)` | `color::Color` | 色に行列をかける（結果は 0.0〜1.0 に収める） |
| `grayscale(amount: float = 1.0)` | `color::Matrix` | 輝度による白黒。`amount` は 0.0〜1.0（0 で元のまま） |
| `sepia(amount: float = 1.0)` | `color::Matrix` | セピア。`amount` は 0.0〜1.0 |
| `saturate(k: float)` | `color::Matrix` | 彩度を `k` 倍（0 で白黒、1 で元のまま。0 以上） |
| `hue_rotate(angle: float)` | `color::Matrix` | 色相を `angle` ラジアン回す |
| `invert(amount: float = 1.0)` | `color::Matrix` | 反転。`amount` は 0.0〜1.0 |
| `brightness(k: float)` | `color::Matrix` | 明るさを `k` 倍（0 以上） |
| `contrast(k: float)` | `color::Matrix` | コントラストを `k` 倍（0 で灰色、1 で元のまま。0 以上） |
| `opacity(k: float)` | `color::Matrix` | 不透明度を `k` 倍（0.0〜1.0） |

- 行列の値は、W3C の Filter Effects Module Level 1 の同じ名前のフィルターと同じ（`grayscale`・`sepia`・`saturate`・`hue-rotate` は `feColorMatrix`、`invert`・`brightness`・`contrast`・`opacity` は `feComponentTransfer` を行列で表したもの）。行列は、乗算済みでない色にかける。 <!-- rule: pkg-color.matrix-values -->
- 引数が範囲の外なら、実行時エラー（`color.out_of_range`）。 <!-- rule: pkg-color.matrix-out-of-range -->

## パレット

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `palette(entries: list<(str, color::Color)> = [])` | `color::Palette` | パレット。同じ名前が 2 つあれば `color.duplicate_name` |
| `get(p: color::Palette, name: str)` | `Option<color::Color>` | 名前 `name` の色 |
| `at(p: color::Palette, i: int)` | `Option<color::Color>` | `i` 番目（0 から）の色 |
| `len(p: color::Palette)` | `int` | 色の数 |
| `nearest(p: color::Palette, c: color::Color)` | `Option<int>` | `c` にいちばん近い色の番号（`Oklab` での距離。不透明度は数えない。同じ距離なら番号の小さいほう。空なら `None`） |

## 配色

色相を回して、配色の色の並びを作る。色相は HSV の色相（`hsv`・`to_hsv` と同じ）で、彩度・明度・不透明度は元の色のまま。

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `rotate_hue(c: color::Color, angle: float)` | `color::Color` | 色相を `angle` ラジアン回した色 |
| `complementary(c: color::Color)` | `list<color::Color>` | 補色：`c`、色相を π 回した色 |
| `analogous(c: color::Color, angle: float = 0.5235987755982989)` | `list<color::Color>` | 類似色（`angle` の既定は π/6）：色相を −`angle` 回した色、`c`、`angle` 回した色 |
| `triadic(c: color::Color)` | `list<color::Color>` | 三角配色：`c`、色相を 2π/3・4π/3 回した色 |
| `split_complementary(c: color::Color, angle: float = 0.5235987755982989)` | `list<color::Color>` | 分裂補色（`angle` の既定は π/6）：`c`、色相を π − `angle`・π + `angle` 回した色 |
| `tetradic(c: color::Color)` | `list<color::Color>` | 四角配色：`c`、色相を π/2・π・3π/2 回した色 |
| `tints(c: color::Color, n: int)` | `list<color::Color>` | `c` から白へ向かう `n` 色（`i` 番目は `mix(c, 白, i ÷ n, space: Oklab)`。不透明度は `c` のまま。白は含まない）。1 未満か 2^20 を超える数は `color.bad_count` |
| `shades(c: color::Color, n: int)` | `list<color::Color>` | `c` から黒へ向かう `n` 色（`tints` と同じ。黒は含まない） |

## グラデーション

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `gradient(stops: list<(float, color::Color)>, space: color::Space = Srgb)` | `color::Gradient` | グラデーション。空なら `color.empty_gradient`、位置が小さい順でなければ `color.unordered_stops`（同じ位置は許す：そこで色が切り替わる） |
| `sample(g: color::Gradient, x: float)` | `color::Color` | 位置 `x` の色。最初の位置より前は最初の色、最後の位置より後は最後の色。それ以外は、`x` を含む 2 つの位置の間を `space` で補間する（同じ位置が並ぶときは、後のもの） |
| `ramp(g: color::Gradient, n: int)` | `list<color::Color>` | 最初の位置から最後の位置までを等間隔に `n` 色（2 以上。両端を含む）取る。2 未満か 2^20 を超える数は `color.bad_count` |

## `gfx` からの移し替え（yomi-sketch）

| 旧い書き方 | 新しい書き方 |
| --- | --- |
| `gfx::Color` | `color::Color`（`gfx` の図形・線・塗りの色もこの型） |
| `gfx::rgb`・`rgba`・`rgb255`・`rgba255`・`gray`・`hex`・`with_alpha`・`to_rgba255`・`to_hex` | `color::` の同じ名前 |
| `gfx::hsv`（色相は度） | `color::hsv`（色相はラジアン。度の値は `h.to_radians()` で渡す） |
| `gfx::lerp_color` | `Lerp` のメソッド `a.lerp(b, t)` |
| `gfx.color_out_of_range`・`gfx.invalid_hex` | `color.out_of_range`・`color.invalid_hex` |

## ホスト（Rust）

- 型は `yomi_std::color::{Color, Matrix, Row, Space, Palette, Gradient}`（`serde` で保存できる）。台本と同じ計算のメソッド（`Color::mix`・`Matrix::apply`・`Gradient::sample` など）を持ち、VM を動かさずに使える。 <!-- rule: pkg-color.rust.types -->
- `Palette`・`Gradient` は、中身を公開しない。作るのは `Palette::new`・`Gradient::new`（不変条件を破れば `SetError`。`serde` で読むときも同じに確かめる）で、読むのは `get`・`at`・`len`・`iter`・`stops` などのメソッドと、`Palette` の `Index`（番号・名前）・`IntoIterator`。 <!-- rule: pkg-color.rust.opaque -->
- `yomi_std::tween::Lerp` を実装する（[tween.md](tween.md) の「ホスト（Rust）」）。 <!-- rule: pkg-color.rust.lerp -->

## エラーコード

| コード | 引数 | 意味 |
| --- | --- | --- |
| `color.out_of_range` | `command`, `arg`, `value` | 成分・引数が範囲の外 |
| `color.invalid_hex` | `code` | `hex` の文字列の形が違う |
| `color.duplicate_name` | `name` | `palette` に同じ名前が 2 つある |
| `color.empty_gradient` | `command` | `gradient` の位置が 1 つもない |
| `color.unordered_stops` | `command`, `index` | `gradient` の位置が小さい順でない |
| `color.bad_count` | `command`, `n` | `ramp` の数が 2 未満、`tints`・`shades` の数が 1 未満、またはどれかの数が 2^20 を超える |
