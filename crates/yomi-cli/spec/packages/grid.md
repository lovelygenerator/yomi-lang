# パッケージ `grid`（yomi-std）

安定度：`experimental`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

マス目の盤面（タイルマップ）の上の探索：最短経路・距離の表・同じ値でつながった範囲・直線上のマス・視線。マスの数に比例する探索を、台本のループの代わりにパッケージの中で行う。すべて、問い合わせ型コマンド（副作用・乱数・状態の変更なし）。`use std::grid` のあと、`grid::path(g, from, to)` のように呼ぶ。

## 例

```yomi
use std::grid

const MAP = grid::Grid {
    width: 4,
    height: 3,
    cells: [
        1, 1, 1, 1,
        1, 0, 0, 1,
        1, 1, 3, 1,
    ],
}

fn next_step(from: grid::Point, to: grid::Point) -> Option<grid::Point> {
    let route = grid::path(MAP, from, to)?
    if route.len() < 2 {
        return None
    }
    return Some(route[1])
}
```

## 規則

- 盤面は `grid::Grid`。マス `(x, y)`（`0 <= x < width`、`0 <= y < height`）の値は `cells[y * width + x]`。 <!-- rule: pkg-grid.board -->
- マスの値は、`0` が通れないマス（壁）、`1` 以上が通れるマスで、値はそのマスに入るときの費用である。 <!-- rule: pkg-grid.cell-values -->
- 盤面を受け取る関数は、はじめに盤面を確かめる（`get`・`set` は形だけを確かめ、ほかのマスの値は確かめない）。`width`・`height` が 1 以上で、`cells` の長さが `width * height` でなければ、実行時エラー（`grid.bad_shape`）。負の値のマスがあれば、`grid.negative_cell`（最初のもの）。 <!-- rule: pkg-grid.board-checked -->
- 盤面を受け取る関数の点（`from`・`to`・`start` など）が盤面の外なら、`grid.out_of_range`（最初のもの）。 <!-- rule: pkg-grid.points-checked -->
- **隣のマス**：縦横の 4 つを、上 `(0, -1)`・右 `(1, 0)`・下 `(0, 1)`・左 `(-1, 0)` の順に調べる。`diagonal` が真のときは、続けて斜めの 4 つを、右上 `(1, -1)`・右下 `(1, 1)`・左下 `(-1, 1)`・左上 `(-1, -1)` の順に調べる。盤面の外のマスは隣にしない。 <!-- rule: pkg-grid.neighbors -->
- **移動**（`path`・`distances`）：通れるマスにだけ入れる。費用は、入るマスの値（斜めも同じ）。斜めの移動は、そのマスと縦・横に並ぶ 2 つのマスがどちらも通れるときだけできる（壁の角をかすめて抜けない）。出発点のマスの値は問わない（壁の上からも出られる）。 <!-- rule: pkg-grid.movement -->
- 結果は入力だけで決まる（同じ費用の経路が複数あるときにどれを返すかも、下の手順で決まる）。 <!-- rule: pkg-grid.deterministic -->
- コストは、`charge_by_size` の印を持ち、引数と結果の `list` の要素の数 ÷ 16 の合計を、`run` の仕事の量に足す（[host の 2.4](../host/02-registry.md#24-登録の書き方)）。`path`・`distances`・`region` は、さらに、探索で取り出したマスの数 ÷ 16 を足す。 <!-- rule: pkg-grid.cost -->
- 状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。`RULES_VERSION` は 1。 <!-- rule: pkg-grid.stateless -->

## 型

| 型 | 種類 | 中身 |
| --- | --- | --- |
| `grid::Grid` | `struct` | `width: int`, `height: int`, `cells: list<int>`（マスの値。行ごとに、上の行から） |
| `grid::Point` | `struct` | `x: int`, `y: int` |

## 関数

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `new(width: int, height: int, fill: int = 1)` | `grid::Grid` | すべてのマスが `fill` の盤面。`width`・`height` が 1 以上でなければ `grid.bad_shape`（`len` は `-1`）、マスの数が 2^20 を超えれば `grid.too_large`、`fill` が負なら `grid.negative_cell`（`x`・`y` は 0） |
| `get(g: grid::Grid, p: grid::Point)` | `int` | マス `p` の値 |
| `set(g: &mut grid::Grid, p: grid::Point, value: int)` | なし | 盤面 `g` のマス `p` を `value` にする（書き換える引数。[language の 3.1](../language/03-items/01-functions.md)）。`value` が負なら `grid.negative_cell`（`g` は変わらない） |
| `path(g: grid::Grid, from: grid::Point, to: grid::Point, diagonal: bool = false)` | `Option<list<grid::Point>>` | `from` から `to` までの費用の合計が最小の経路（`from` と `to` を含む）。行けなければ `None`。`from == to` なら `Some([from])`。`to` が壁なら `None` |
| `distances(g: grid::Grid, froms: list<grid::Point>, diagonal: bool = false)` | `list<int>` | 各マスへの、`froms` のどれかからの費用の合計の最小（長さは `width * height`、並びは `cells` と同じ）。`froms` のマスは `0`、行けないマスは `-1`。`froms` が空なら、すべて `-1` |
| `region(g: grid::Grid, start: grid::Point, diagonal: bool = false)` | `list<grid::Point>` | `start` と同じ値のマスのうち、同じ値のマスを隣へたどって着けるもの（`start` を含む）。添字（`y * width + x`）の昇順 |
| `line(a: grid::Point, b: grid::Point)` | `list<grid::Point>` | `a` から `b` までの直線上のマス（両端を含む。下の手順） |
| `visible(g: grid::Grid, a: grid::Point, b: grid::Point)` | `bool` | `line(a, b)` の両端を除くマスが、すべて通れるか（隣どうしなら `true`） |

### `path` の手順

A* で探す。

- 見積もり `h` は、`to` までの縦横の差の和（`diagonal` が真なら、縦横の差の大きいほう）。マスの費用は 1 以上なので、見積もりは実際の費用を超えない。 <!-- rule: pkg-grid.path.heuristic -->
- 候補は、`f = g + h`（`g` は出発点からの費用）の小さい順に取り出す。`f` が同じなら `h` の小さいほう、それも同じならマスの添字の小さいほう。一度取り出したマスは、もう取り出さない。`to` を取り出したら終わる。 <!-- rule: pkg-grid.path.candidates -->
- 取り出したマスの隣を「隣のマス」の順に調べ、これまでより `g` が**小さく**なるときだけ、そのマスの `g` と、どのマスから来たかを書き換えて、候補に入れる（同じ `g` では書き換えない）。 <!-- rule: pkg-grid.path.neighbors -->
- 経路は、`to` から来たマスをたどって作り、`from` から `to` の順に並べる。 <!-- rule: pkg-grid.path.result -->

### `distances` の手順

`froms` のマスを費用 0 として、費用の小さい順にマスを確定していく（ダイクストラ法）。`froms` に同じマスが重なっていてもよい。値は経路の選び方によらない。費用の合計が `int` の最大値を超えるマスは、`int` の最大値にする（`path` の費用の比べは、あふれずに正確に行う）。

### `line` の手順

Bresenham の方法で、`a` から 1 マスずつ進む。

- `dx = |b.x - a.x|`、`dy = -|b.y - a.y|`、`sx`・`sy` は `b` への向き（`1` か `-1`）、`err = dx + dy` とする。 <!-- rule: pkg-grid.line.setup -->
- 今の点を足す。`b` に着いたら終わる。`e2 = 2 * err` とし、`e2 >= dy` なら `err += dy`・`x += sx`、`e2 <= dx` なら `err += dx`・`y += sy` として、くり返す。 <!-- rule: pkg-grid.line.step -->
- 結果の長さは `max(|dx|, |dy|) + 1`。`1048576`（2^20）を超えるときは、実行時エラー（`grid.line_too_long`）。座標の差が `int` の範囲を超えるときも同じ。 <!-- rule: pkg-grid.line.length -->
- **補足**：`line(b, a)` は、`line(a, b)` を逆に並べたものと一致するとは限らない。
- 盤面を受け取らないので、座標は盤面の範囲に限らない。 <!-- rule: pkg-grid.line.unbounded -->

- `get`・`set` は、メソッドの形で `g.get(p)`・`@g.set(p, 0)` とも書ける（`set` は戻り値がないので、文として `@` を付けるか、`@grid::set(&mut g, p, 0)` と書く。[language の 2.2](../language/02-lines.md#22-コマンド行)）。どちらも、盤面を Rust の値に直して受け渡す（`set` は書き戻す）ので、仕事は盤面の大きさに比例する（コストも盤面の大きさで数える）。ループの中でたくさんのマスを読み書きするときは、`g.cells[p.y * g.width + p.x]` と書くほうが軽い。 <!-- rule: pkg-grid.get-set -->

## エラーコード

コードの扱いは、[math.md](math.md) の「エラーコード」と同じ。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `grid.bad_shape` | `command`, `width`, `height`, `len` | `width`・`height` が 1 以上でないか、`cells` の長さ（`len`）が `width * height` でない |
| `grid.negative_cell` | `command`, `x`, `y`, `value` | 値が負のマスがある（最初のもの） |
| `grid.out_of_range` | `command`, `x`, `y` | 点が盤面の外 |
| `grid.too_large` | `command`, `width`, `height` | `new` のマスの数が 2^20 を超える |
| `grid.line_too_long` | `command`, `len` | `line`・`visible` の直線のマスの数が 2^20 を超える（`len` は数えたマスの数。`int` に収まらなければ `-1`） |
