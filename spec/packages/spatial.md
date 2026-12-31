# パッケージ `spatial`（yomi-std）

安定度：`experimental`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

平面の上の点の集まりから、近い点・距離が一定以下の組・重なる円の組を探す。点の数の 2 乗になりやすい探索を、台本のループの代わりにパッケージの中で行う。すべて、問い合わせ型コマンド（副作用・乱数・状態の変更なし）。`use std::spatial` のあと、`spatial::pairs_within(xs, ys, 100)` のように呼ぶ。

## 例

```yomi
use std::spatial

struct Body { x: int, y: int, r: int }

fn hits(bodies: list<Body>) -> list<spatial::Pair> {
    let xs = bodies.map(|b| b.x)
    let ys = bodies.map(|b| b.y)
    let rs = bodies.map(|b| b.r)
    return spatial::overlaps(xs, ys, rs)
}
```

## 規則

- 点は、座標の `list<T>` 2 本（`xs`・`ys`）で渡す。座標・半径・大きさの型 `T` は `int` か `fixed`（1 回の呼び出しの中ではそろえる。下の「トレイト `spatial::Coord`」）。`i` 番目の点は `(xs[i], ys[i])` で、点は添字で表す。`xs` と `ys`（`overlaps` では `rs` も、`rect_overlaps` では `ws`・`hs` も）の長さが違うときは、実行時エラー（`spatial.length_mismatch`）。 <!-- rule: pkg-spatial.points -->
- 距離は、2 点の座標の差の 2 乗の和（ユークリッド距離の 2 乗）を、半径などの 2 乗と比べて決める。比べは正確に行い、座標や半径がどれほど大きくても、あふれによる実行時エラーにはならない。`fixed` は内部の整数（`to_bits`）で比べる（どの値も 65536 倍なので、大小と等しさは変わらず、結果は `fixed` の値で正確に比べたものと同じ）。 <!-- rule: pkg-spatial.distance -->
- 半径（`r`、`rs` の要素）が負のときは、実行時エラー（`spatial.negative_radius`）。 <!-- rule: pkg-spatial.negative-radius -->
- 矩形は、左上 `(x, y)` と大きさ `(w, h)` で表し、`x <= px < x + w`、`y <= py < y + h` の点を含む（右端・下端は含まない。[packages/geom.md](geom.md) と同じ）。大きさ（`w`・`h`、`ws`・`hs` の要素）が負のときは、実行時エラー（`spatial.negative_size`）。大きさ 0 の矩形は、点を含まず、ほかの矩形とも重ならない。端の計算は正確に行い、あふれによる実行時エラーにはならない。 <!-- rule: pkg-spatial.rect -->
- 結果の順序は、入力だけで決まる（中の作り方によらない）。組は `a < b` で、`(a, b)` の昇順。添字の `list` は昇順。 <!-- rule: pkg-spatial.deterministic-order -->
- コストは、`charge_by_size` の印を持ち、引数と結果の `list` の要素の数 ÷ 16 の合計を、`run` の仕事の量に足す（[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限)、[host の 2.4](../host/02-registry.md#24-登録の書き方)）。組を求める関数（`pairs_within`・`overlaps`・`rect_overlaps`）は、比べた回数 ÷ 16 も足す。点が 1 か所に集まると、比べる回数も組の数も、点の数の 2 乗で増えるので、コストか、値の大きさの上限（`ValueTooLarge`）で止まる。 <!-- rule: pkg-spatial.cost -->
- 状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。`RULES_VERSION` は 1。 <!-- rule: pkg-spatial.stateless -->

## 型

| 型 | 種類 | 中身 |
| --- | --- | --- |
| `spatial::Pair` | `struct` | `a: int`, `b: int`（点の添字の組。`a < b`） |

## 関数

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `pairs_within<T: spatial::Coord>(xs: list<T>, ys: list<T>, r: T)` | `list<spatial::Pair>` | 距離が `r` 以下の点の組すべて |
| `overlaps<T: spatial::Coord>(xs: list<T>, ys: list<T>, rs: list<T>)` | `list<spatial::Pair>` | 点 `i` を中心に半径 `rs[i]` の円を置き、重なる円の組すべて（距離が `rs[a] + rs[b]` より小さい。接するだけの組は含まない） |
| `within<T: spatial::Coord>(xs: list<T>, ys: list<T>, x: T, y: T, r: T)` | `list<int>` | 点 `(x, y)` からの距離が `r` 以下の点の添字 |
| `in_rect<T: spatial::Coord>(xs: list<T>, ys: list<T>, x: T, y: T, w: T, h: T)` | `list<int>` | 矩形 `(x, y, w, h)` が含む点の添字 |
| `rect_overlaps<T: spatial::Coord>(xs: list<T>, ys: list<T>, ws: list<T>, hs: list<T>)` | `list<spatial::Pair>` | `i` 番目の矩形を `(xs[i], ys[i], ws[i], hs[i])` として、重なる矩形の組すべて（辺が接するだけの組は含まない） |
| `nearest<T: spatial::Coord>(xs: list<T>, ys: list<T>, x: T, y: T, r: T)` | `Option<int>` | 点 `(x, y)` からの距離が `r` 以下の点のうち、最も近い点の添字（同じ距離なら添字の小さいほう）。ないときは `None` |

## トレイト `spatial::Coord`

関数の型引数の制約。パッケージのソースで宣言し、`int` と `fixed` に実装する。関数は、`T` の実装のメソッドを呼ぶ。

```
trait Coord {
    fn pairs_within(xs: list<Self>, ys: list<Self>, r: Self) -> list<spatial::Pair>
    // overlaps・within・in_rect・rect_overlaps・nearest も同じ形
}
```

- 自分の型に実装すると、`spatial` の関数で使える（`int`・`fixed` の関数を呼んで作る）。 <!-- rule: pkg-spatial.coord-trait -->

## エラーコード

コードの扱いは、[math.md](math.md) の「エラーコード」と同じ。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `spatial.length_mismatch` | `command`, `xs`, `ys`, `rs`, `ws`, `hs` | 座標・半径・大きさの `list` の長さが違う（`rs` は `overlaps`、`ws`・`hs` は `rect_overlaps` のときだけ。ほかは空文字列） |
| `spatial.negative_radius` | `command`, `r` | 半径が負（`r` はその値。`fixed` は `${}` の書き方の文字列） |
| `spatial.negative_size` | `command`, `w`, `h` | 矩形の大きさが負（最初のもの。`fixed` は `${}` の書き方の文字列） |
