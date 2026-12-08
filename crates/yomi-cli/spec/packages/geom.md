# パッケージ `geom`（yomi-std）

2 次元の `float` のベクトルと、軸に沿った矩形の計算。すべて、問い合わせ型コマンド。`use std::geom` のあと、`geom::len(a)` か、UFCS で `a.len()` のように呼ぶ。ベクトルの足し算などは、演算子（`a + b`・`v * 2.0`。下の「演算子」）で書く。

## 規則

- 座標は `float`（`gfx` と同じ）。`int` の座標は `to_float` で変える。
- 三角関数・平方根は、数の型のメソッド（language/03-statements/ の 3.2）と同じ計算で求める。結果は環境によらず同じ。
- 結果の `float` が有限でないとき（あふれ）は、実行時エラー（`NonFiniteFloat`。演算子も同じ）。
- 矩形は、左上 `(x, y)` と大きさ `(w, h)` で表し、`x <= px < x + w`、`y <= py < y + h` の点を含む（右端・下端は含まない。隣り合う矩形は重ならない）。`w`・`h` が負の矩形を渡すと、実行時エラー（`geom.negative_size`）。`w` か `h` が 0 の矩形は、点を含まず、ほかの矩形とも重ならない。
- 角度はラジアン。`y` が下向きの画面の座標では、正の角度は時計回りに見える（`gfx` と同じ）。
- 状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。`RULES_VERSION` は 1。

## 型

| 型 | 種類 | 中身 |
| --- | --- | --- |
| `geom::Vec2` | `struct` | `x: float`, `y: float` |
| `geom::Rect` | `struct` | `x: float`, `y: float`, `w: float`, `h: float` |

## 関数

### ベクトル

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `dot(a: geom::Vec2, b: geom::Vec2)` | `float` | 内積 `a.x * b.x + a.y * b.y` |
| `cross(a: geom::Vec2, b: geom::Vec2)` | `float` | 外積の z 成分 `a.x * b.y - a.y * b.x` |
| `len(a: geom::Vec2)` | `float` | 長さ（`libm` の `hypot`） |
| `dist(a: geom::Vec2, b: geom::Vec2)` | `float` | `(b - a).len()` |
| `normalize(a: geom::Vec2)` | `geom::Vec2` | 長さ 1 にしたもの。長さが 0 なら `(0.0, 0.0)` |
| `lerp(a: geom::Vec2, b: geom::Vec2, t: float)` | `geom::Vec2` | `a + (b - a) * t`（`t` は 0〜1 に限らない） |
| `rotate(a: geom::Vec2, angle: float)` | `geom::Vec2` | `angle` だけ回したもの（`(x cos − y sin, x sin + y cos)`） |
| `angle(a: geom::Vec2)` | `float` | `atan2(a.y, a.x)`（−π〜π。`(0, 0)` は 0.0） |

### 矩形

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `contains(r: geom::Rect, p: geom::Vec2)` | `bool` | `r` が点 `p` を含むか |
| `intersects(a: geom::Rect, b: geom::Rect)` | `bool` | 重なるか（`a.x < b.x + b.w && b.x < a.x + a.w`、`y` も同じ。大きさ 0 の矩形は重ならない） |
| `intersection(a: geom::Rect, b: geom::Rect)` | `Option<geom::Rect>` | 重なる部分。重ならなければ `None` |
| `union(a: geom::Rect, b: geom::Rect)` | `geom::Rect` | 両方を囲む最小の矩形（大きさ 0 の矩形も、その位置を含めて囲む） |
| `center(r: geom::Rect)` | `geom::Vec2` | 中心 `(x + w / 2, y + h / 2)` |

### 演算子

ホストが登録する演算子（host/02-registry.md の 2.4）。`use` は要らない。成分ごとに計算する。

| 式 | 左辺 | 右辺 | 結果 | 意味 |
| --- | --- | --- | --- | --- |
| `a + b` | `geom::Vec2` | `geom::Vec2` | `geom::Vec2` | 足し算 |
| `a - b` | `geom::Vec2` | `geom::Vec2` | `geom::Vec2` | 引き算 |
| `a * k`・`k * a` | `geom::Vec2`・`float` | `float`・`geom::Vec2` | `geom::Vec2` | 倍 |
| `a / k` | `geom::Vec2` | `float` | `geom::Vec2` | `1 / k` 倍。`k` が `0.0` なら `DivisionByZero` |
| `-a` | `geom::Vec2` | — | `geom::Vec2` | 向きを逆にする |

- `a += b`・`a -= b`・`a *= k`・`a /= k` も使える（language/03-statements/ の 3.2）。

## 例

```yomi
use std::geom

fn chase(me: geom::Vec2, target: geom::Vec2, speed: float) -> geom::Vec2 {
    let dir = (target - me).normalize()
    return me + dir * speed
}
```

## エラーコード

コードの扱いは、math.md の「エラーコード」と同じ。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `geom.negative_size` | `command`, `w`, `h` | 矩形の `w` か `h` が負 |
