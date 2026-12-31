# パッケージ `geom`（yomi-std）

安定度：`stable`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

2 次元の `float` のベクトル・軸に沿った矩形・アフィン変換・曲線の計算と、その `fixed` 版（ベクトル・矩形・角度・アフィン変換の型。下の「固定小数点の型」）。関数は、すべて、問い合わせ型コマンド（`geom::Angle::random` だけは乱数つき問い合わせ型コマンド。[rand.md](rand.md)）。`use std::geom` のあと、`geom::len(a)` か、UFCS で `a.len()` のように呼ぶ。ベクトルの足し算などは、演算子（`a + b`・`v * 2.0`。下の「演算子」）で書く。

## 例

```yomi
use std::geom

fn chase(me: geom::Vec2, target: geom::Vec2, speed: float) -> geom::Vec2 {
    let dir = (target - me).normalize()
    return me + dir * speed
}
```

## 規則

- **定数式**：関数は、定数の問い合わせ型（[host の 2.4](../host/02-registry.md#24-登録の書き方)）で、`const` の右辺などの定数式と `const fn` の本体でも呼べる（[language の 3.2](../language/03-items/02-constants.md)）。 <!-- rule: pkg-geom.const-expr -->

- **補足**：`Vec2`・`Rect`・`Affine` の座標は `float`（`gfx` と同じ）。`int` の座標は `to_float` で変える。毎フレームの計算をすべての環境でビット単位で同じにしたいときは、`fixed` の型（`FxVec2`・`FxRect`・`Angle`・`FxAffine`）を使い、描く直前に `to_float` で `Vec2`・`Rect` に変える。
- 三角関数・平方根は、数の型のメソッド（[language の 6.1](../language/06-expressions/01-overview.md)）と同じ計算で求める。結果は環境によらず同じ。 <!-- rule: pkg-geom.number-methods -->
- 結果の `float` が有限でないとき（あふれ）は、実行時エラー（`NonFiniteFloat`。演算子も同じ）。 <!-- rule: pkg-geom.non-finite -->
- 矩形は、左上 `(x, y)` と大きさ `(w, h)` で表し、`x <= px < x + w`、`y <= py < y + h` の点を含む（右端・下端は含まない。隣り合う矩形は重ならない）。`w`・`h` が負の矩形を渡すと、実行時エラー（`geom.negative_size`）。`w` か `h` が 0 の矩形は、点を含まず、ほかの矩形とも重ならない。 <!-- rule: pkg-geom.rect -->
- 角度はラジアン。`y` が下向きの画面の座標では、正の角度は時計回りに見える（`gfx` と同じ）。 <!-- rule: pkg-geom.radians -->
- **持たないもの**：3 次元の型・計算は持たない（3 次元の計算は、描くエンジンの側で行う）。
- `geom::Vec2`・`geom::Rect` は、組み込みのトレイト `Lerp`（[language の 3.6](../language/03-items/06-traits.md)）を実装する（パッケージのソース。[host の 3.1a](../host/03-packages.md#31a-パッケージのソース)）。`a.lerp(b, x)` は成分ごとの `a + (b - a) * x`（`x` は 0〜1 に限らない。`Rect` の `w`・`h` が負になっても、補間ではエラーにしない）。`tween` で、点・矩形をそのまま動かせる。 <!-- rule: pkg-geom.lerp -->
- 状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。`RULES_VERSION` は 1。 <!-- rule: pkg-geom.stateless -->

## 型

| 型 | 種類 | 中身 |
| --- | --- | --- |
| `geom::Vec2` | `struct` | `x: float`, `y: float` |
| `geom::Rect` | `struct` | `x: float`, `y: float`, `w: float`, `h: float` |
| `geom::Affine` | `struct` | `a: float`, `b: float`, `c: float`, `d: float`, `tx: float`, `ty: float`（点 `(x, y)` を `(a·x + c·y + tx, b·x + d·y + ty)` へ移す。CSS の `matrix(a, b, c, d, tx, ty)` と同じ並び） |
| `geom::FxVec2` | `struct` | `x: fixed`, `y: fixed` |
| `geom::FxRect` | `struct` | `x: fixed`, `y: fixed`, `w: fixed`, `h: fixed` |
| `geom::Angle` | `struct` | 1 周を 65536 に分けた刻みの数（0〜65535）。フィールドは非公開で、関連関数で作る |
| `geom::FxAffine` | `struct` | `a: fixed`, `b: fixed`, `c: fixed`, `d: fixed`, `tx: fixed`, `ty: fixed`（`Affine` と同じ意味） |
| `geom::FxSpring` | `struct` | `stiffness: fixed`, `damping: fixed`（1 フレームごとに進めるばね。下の `geom::FxSpring`） |

## 関数

### ベクトル

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `dot(a: geom::Vec2, b: geom::Vec2)` | `float` | 内積 `a.x * b.x + a.y * b.y` |
| `cross(a: geom::Vec2, b: geom::Vec2)` | `float` | 外積の z 成分 `a.x * b.y - a.y * b.x` |
| `len(a: geom::Vec2)` | `float` | 長さ（`libm` の `hypot`） |
| `dist(a: geom::Vec2, b: geom::Vec2)` | `float` | `(b - a).len()` |
| `len_sq(a: geom::Vec2)` | `float` | 長さの 2 乗 `a.x * a.x + a.y * a.y`。平方根を使わずに距離を比べる |
| `dist_sq(a: geom::Vec2, b: geom::Vec2)` | `float` | `(b - a).len_sq()` |
| `move_towards(a: geom::Vec2, target: geom::Vec2, max_dist: float)` | `geom::Vec2` | `target` へ向かって、`max_dist` まで進んだ点。距離が `max_dist` 以下なら `target`。`max_dist` が 0 以下なら `a`（離れない） |
| `normalize(a: geom::Vec2)` | `geom::Vec2` | 長さ 1 にしたもの。長さが 0 なら `(0.0, 0.0)` |
| `rotate(a: geom::Vec2, angle: float)` | `geom::Vec2` | `angle` だけ回したもの（`(x cos − y sin, x sin + y cos)`） |
| `angle(a: geom::Vec2)` | `float` | `atan2(a.y, a.x)`（−π〜π。`(0, 0)` は 0.0） |

- 補間は `a.lerp(b, x)`（`Lerp` の実装。上の「規則」）。 <!-- rule: pkg-geom.vec2-lerp -->

### 角度

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `wrap_angle(a: float)` | `float` | `a` と同じ向きの、−π より大きく π 以下の角度 |
| `lerp_angle(a: float, b: float, x: float)` | `float` | `a` から `b` へ、短い向きに回る補間 `a + wrap_angle(b - a) * x`（`x` は 0〜1 に限らない。ちょうど反対向きなら、正の向きに回る。結果は `wrap_angle` しない） |

### 矩形

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `contains(r: geom::Rect, p: geom::Vec2)` | `bool` | `r` が点 `p` を含むか |
| `intersects(a: geom::Rect, b: geom::Rect)` | `bool` | 重なるか（`a.x < b.x + b.w && b.x < a.x + a.w`、`y` も同じ。大きさ 0 の矩形は重ならない） |
| `intersection(a: geom::Rect, b: geom::Rect)` | `Option<geom::Rect>` | 重なる部分。重ならなければ `None` |
| `union(a: geom::Rect, b: geom::Rect)` | `geom::Rect` | 両方を囲む最小の矩形（大きさ 0 の矩形も、その位置を含めて囲む） |
| `center(r: geom::Rect)` | `geom::Vec2` | 中心 `(x + w / 2, y + h / 2)` |

### アフィン変換

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `identity()` | `geom::Affine` | 何も変えない変換（`a = d = 1`、ほかは 0） |
| `translation(v: geom::Vec2)` | `geom::Affine` | `v` だけ動かす |
| `rotation(angle: float)` | `geom::Affine` | 原点を中心に `angle` だけ回す（`rotate` と同じ向き） |
| `scaling(s: geom::Vec2)` | `geom::Affine` | 原点を中心に、`x` を `s.x` 倍、`y` を `s.y` 倍にする（負なら裏返す） |
| `around(m: geom::Affine, pivot: geom::Vec2)` | `geom::Affine` | `m` を、原点でなく `pivot` を中心にかける（`translation(pivot) * m * translation(-pivot)`） |
| `apply(m: geom::Affine, p: geom::Vec2)` | `geom::Vec2` | 点 `p` を移す（移動を含む） |
| `apply_vector(m: geom::Affine, v: geom::Vec2)` | `geom::Vec2` | 向き・差 `v` を移す（移動を含まない：`(a·x + c·y, b·x + d·y)`） |
| `apply_rect(m: geom::Affine, r: geom::Rect)` | `geom::Rect` | `r` の 4 つの角を移し、それを囲む最小の矩形 |
| `determinant(m: geom::Affine)` | `float` | `a·d − b·c`（面積の倍率。負なら裏返る） |
| `invert(m: geom::Affine)` | `Option<geom::Affine>` | 逆の変換（`m * m.invert()?` が `identity()` になるもの）。`determinant` が `0.0` なら `None` |

- 合成は `*`（下の「演算子」）。`m1 * m2` は、`m2` をかけてから `m1` をかける変換（行列の積と同じ順。`(m1 * m2).apply(p)` は `m1.apply(m2.apply(p))`）。 <!-- rule: pkg-geom.affine-mul -->
- `Affine` は `Lerp` を実装しない（成分ごとの補間は、回転を正しく補間しないため）。動かすときは、位置・角度・拡大の値を別々にトゥイーンして、そのたびに作る。 <!-- rule: pkg-geom.affine-no-lerp -->

```yomi
use std::geom

// 画面の点を、回して拡大した物の上の点に直す（当たり判定など）
fn to_local(pos: geom::Vec2, angle: float, zoom: float, p: geom::Vec2) -> Option<geom::Vec2> {
    let m = geom::translation(pos) * geom::rotation(angle) * geom::scaling(geom::Vec2 { x: zoom, y: zoom })
    return Some(m.invert()?.apply(p))
}
```

### 曲線

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `bezier_at(p0: geom::Vec2, p1: geom::Vec2, p2: geom::Vec2, p3: geom::Vec2, t: float)` | `geom::Vec2` | 3 次ベジェ曲線の、パラメータ `t` の点（`(1−t)³p0 + 3(1−t)²t p1 + 3(1−t)t² p2 + t³p3`。`t` は 0〜1 に限らない） |
| `bezier_tangent(p0: geom::Vec2, p1: geom::Vec2, p2: geom::Vec2, p3: geom::Vec2, t: float)` | `geom::Vec2` | 同じ点の接線（`t` での微分。向きと速さ） |
| `spline_at(points: list<geom::Vec2>, t: float)` | `geom::Vec2` | `points` を順に通る Catmull-Rom のスプライン（一様。張りは 0.5）の、パラメータ `t` の点 |
| `spline_tangent(points: list<geom::Vec2>, t: float)` | `geom::Vec2` | 同じ点の接線（`t` での微分） |

- `spline_at`・`spline_tangent` の `t` は、0 で最初の点、1 で 2 番目の点、`len − 1` で最後の点（整数の部分で区間を選び、端数をその区間のパラメータにする）。`t` は 0〜`len − 1` に収めてから計算する。区間 `i` は、点 `i − 1`・`i`・`i + 1`・`i + 2` で決まる（端では、最初・最後の点を、もう 1 つあるものとして使う）。点が 2 つ未満なら実行時エラー（`geom.too_few_points`）。 <!-- rule: pkg-geom.spline.parameter -->
- **持たないもの**：長さに沿った等速の動き（弧長のパラメータ）は持たない。

### 固定小数点の型

`FxVec2`・`FxRect`・`Angle`・`FxAffine` は、`fixed`（[language の 4.1](../language/04-types/01-overview.md)）で計算する型。関数の多重定義がない（[language の 3.1](../language/03-items/01-functions.md)）ので、`Vec2` の関数と同じ名前の固有のメソッド（[language の 3.7](../language/03-items/07-impl.md)。パッケージのソースで書く）を持つ。`a.dot(b)` と書く（`geom::dot(a, b)` は `Vec2` だけ）。

- **決定論**：下の表で「整数」と書いたものは、`fixed` の内部の整数だけで計算する。結果は、環境によらずビット単位で同じ。「`libm`」と書いたものは、`float` の計算（`libm` と IEEE 754）を通す。結果は同じ版の Yomi なら環境によらず同じだが、正確な値に最も近いとは限らず、版をまたいで同じになるとは約束しない（[host の 1.7](../host/01-execution/07-determinism.md#17-決定性)）。 <!-- rule: pkg-geom.fixed.deterministic -->
- **丸め**：`*`・`/` と、内部で割る計算は、`fixed` の演算子と同じく 0 の向きに丸める。長さ（`len`・`dist`）は、正確な値以下で最も近い `fixed`。 <!-- rule: pkg-geom.fixed.rounding -->
- **あふれ**：結果が `fixed` の範囲を超えるときは、実行時エラー（`fixed_overflow`。演算子も同じ）。途中の計算は 128 ビットで行うので、途中ではあふれない。 <!-- rule: pkg-geom.fixed.overflow -->
- `FxRect` の矩形の規則（半開区間・負の大きさは `geom.negative_size`・大きさ 0）は、`Rect` と同じ。 <!-- rule: pkg-geom.fixed.rect -->
- `FxVec2`・`FxRect` は `Lerp` を実装する（`fixed` の `lerp` を成分ごとに。`x` は `float`）。`Lerp<fixed>` も実装する（`a.lerp(b, t)` の `t` が `fixed`。`fixed` の `lerp` を成分ごとに。`float` を通さない）。`Angle` の `Lerp` と `Lerp<fixed>` は下の `geom::Angle` の節。 <!-- rule: pkg-geom.fixed.lerp -->

#### `geom::FxVec2`

| 関数・メソッド | 戻り値 | 計算 | 意味 |
| --- | --- | --- | --- |
| `geom::FxVec2::ZERO` | `geom::FxVec2` | — | `(0.0, 0.0)`（関連定数） |
| `geom::FxVec2::from_float(v: geom::Vec2)` | `geom::FxVec2` | 整数 | 成分ごとに最も近い `fixed`（ちょうど中間は内部の整数が偶数の方）。`fixed` にできなければ `fixed_overflow` |
| `geom::FxVec2::from_angle(a: geom::Angle)` | `geom::FxVec2` | 整数 | `(a.cos(), a.sin())` |
| `a.to_float()` | `geom::Vec2` | 整数 | `float` にしたもの（誤差なし） |
| `a.dot(b: geom::FxVec2)` | `fixed` | 整数 | 内積。2 つの積を足してから 1 回だけ丸める |
| `a.cross(b: geom::FxVec2)` | `fixed` | 整数 | 外積の z 成分。`dot` と同じ丸め |
| `a.len()` | `fixed` | 整数 | 長さ |
| `a.len_sq()` | `fixed` | 整数 | 長さの 2 乗（`a.dot(a)`）。平方根を使わずに距離を比べる |
| `a.dist(b: geom::FxVec2)` | `fixed` | 整数 | `a` と `b` の距離。差は途中であふれない |
| `a.dist_sq(b: geom::FxVec2)` | `fixed` | 整数 | 距離の 2 乗 |
| `a.normalize()` | `geom::FxVec2` | 整数 | 各成分を `len()` で割ったもの。長さが 0 なら `(0.0, 0.0)`。長さは 1 よりわずかに大きいことがある |
| `a.rotate(angle: geom::Angle)` | `geom::FxVec2` | 整数 | `(x cos − y sin, x sin + y cos)`。`cos`・`sin` は `Angle` のもの。各成分の 2 つの積を足してから 1 回だけ丸める |
| `a.angle()` | `geom::Angle` | `libm` | 向き（`atan2` を最も近い刻みに。ちょうど中間は偶数の刻み）。`(0, 0)` は 0 の刻み |
| `a.move_towards(target: geom::FxVec2, max_dist: fixed)` | `geom::FxVec2` | 整数 | `target` へ向かって、`max_dist` まで進んだ点。距離が `max_dist` 以下なら `target`。`max_dist` が 0 以下なら `a` |

#### `geom::FxRect`

| 関数・メソッド | 戻り値 | 計算 | 意味 |
| --- | --- | --- | --- |
| `geom::FxRect::from_float(r: geom::Rect)` | `geom::FxRect` | 整数 | `FxVec2::from_float` と同じ丸め。大きさが負なら `geom.negative_size` |
| `r.to_float()` | `geom::Rect` | 整数 | `float` にしたもの（誤差なし） |
| `r.contains(p: geom::FxVec2)` | `bool` | 整数 | `Rect` の `contains` と同じ |
| `a.intersects(b: geom::FxRect)` | `bool` | 整数 | `Rect` の `intersects` と同じ |
| `a.intersection(b: geom::FxRect)` | `Option<geom::FxRect>` | 整数 | `Rect` の `intersection` と同じ |
| `a.union(b: geom::FxRect)` | `geom::FxRect` | 整数 | `Rect` の `union` と同じ |
| `r.center()` | `geom::FxVec2` | 整数 | `(x + w / 2, y + h / 2)`（`w / 2` は 0 の向きに丸める） |

- 右端 `x + w`・下端 `y + h` は、途中であふれない（`fixed` の範囲を超える矩形も比べられる）。 <!-- rule: pkg-geom.fixed.rect-edges -->

#### `geom::Angle`

1 周を 65536 に分けた刻みで向きを持つ（バイナリ角）。足し算・引き算は 1 周で折り返し、誤差が出ない。1 刻みはちょうど `360 / 65536` 度。

| 関数・メソッド | 戻り値 | 計算 | 意味 |
| --- | --- | --- | --- |
| `geom::Angle::from_steps(steps: int)` | `geom::Angle` | 整数 | `steps` 刻み（65536 で割った余り。負なら 1 周足す） |
| `geom::Angle::from_deg(deg: fixed)` | `geom::Angle` | 整数 | `deg` 度に最も近い刻み（ちょうど中間は 0 から遠い方）。1 周で折り返す |
| `geom::Angle::from_rad(rad: fixed)` | `geom::Angle` | `libm` | `rad` ラジアンに最も近い刻み（ちょうど中間は偶数の刻み）。1 周で折り返す |
| `geom::Angle::of(v: geom::FxVec2)` | `geom::Angle` | `libm` | `v.angle()` |
| `geom::Angle::random(stream: str = "")` | `geom::Angle` | 整数 | 一様な乱数の角度。乱数を 1 回引き、上位 16 ビットを刻みにする。`stream` は [rand.md](rand.md) と同じ（式の中・`fn` の中で呼べる） |
| `a.steps()` | `int` | 整数 | 刻みの数（0〜65535） |
| `a.to_deg()` | `fixed` | 整数 | 度（0 以上 360 未満。誤差なし） |
| `a.to_rad()` | `fixed` | `libm` | ラジアン（0 以上 2π 未満）に最も近い `fixed` |
| `a.sin()`・`a.cos()` | `fixed` | 整数 | 正確な値に最も近い `fixed`。65536 通りすべての入力を試験で確かめてあり、計算の作りを変えても結果は変わらない |
| `a.diff(b: geom::Angle)` | `fixed` | 整数 | `a` から `b` へ、短い向きに回る角度（度。−180 より大きく 180 以下。ちょうど反対向きなら 180） |
| `a.lerp(b: geom::Angle, x: float)` | `geom::Angle` | 整数 | `a` から `b` へ、短い向きに回る補間（`Lerp` の実装）。刻みの差 `d`（`diff` と同じ向き。ちょうど反対向きなら正の向き）から、`int` の `lerp`（`a.steps().lerp(a.steps() + d, x)`。最も近い整数、ちょうど中間は 0 から遠い方）で刻みを求め、1 周で折り返す。`x` は 0〜1 に限らない |
| `a.lerp(b: geom::Angle, t: fixed)` | `geom::Angle` | 整数 | 割合を `fixed` で受け取る補間（`Lerp<fixed>` の実装。`a.steps().lerp(a.steps() + d, t)` の刻み。`d` は上と同じ） |

- `sin`・`cos` は、yomi-std の feature `angle-table` を付けると、`libm` で計算する代わりに 4 分の 1 周の表（約 64 KB）から引く。値は同じ（試験で全部を比べる）。 <!-- rule: pkg-geom.fixed.angle-table -->
- 30 度のように刻みで表せない角度は、`from_deg` で最も近い刻みになる（`from_deg(30.0).to_deg()` は `29.9981689453125`）。 <!-- rule: pkg-geom.fixed.from-deg -->

#### `geom::FxAffine`

`Affine` の `fixed` 版。関数・メソッドの意味は、上の「アフィン変換」の同じ名前の関数と同じ。

| 関数・メソッド | 戻り値 | 計算 | 意味 |
| --- | --- | --- | --- |
| `geom::FxAffine::IDENTITY` | `geom::FxAffine` | — | 何も変えない変換（関連定数） |
| `geom::FxAffine::from_float(m: geom::Affine)` | `geom::FxAffine` | 整数 | 成分ごとに最も近い `fixed`（`FxVec2::from_float` と同じ丸め） |
| `geom::FxAffine::translation(v: geom::FxVec2)` | `geom::FxAffine` | 整数 | `v` だけ動かす |
| `geom::FxAffine::rotation(angle: geom::Angle)` | `geom::FxAffine` | 整数 | 原点を中心に `angle` だけ回す（`a = d = cos`、`b = sin`、`c = −sin`。`Angle` の `sin`・`cos`） |
| `geom::FxAffine::scaling(s: geom::FxVec2)` | `geom::FxAffine` | 整数 | 原点を中心に、`x` を `s.x` 倍、`y` を `s.y` 倍にする |
| `m.to_float()` | `geom::Affine` | 整数 | `float` にしたもの（誤差なし） |
| `m.around(pivot: geom::FxVec2)` | `geom::FxAffine` | 整数 | `translation(pivot) * m * translation(-pivot)` |
| `m.apply(p: geom::FxVec2)` | `geom::FxVec2` | 整数 | 点 `p` を移す。各成分の 2 つの積と移動を足してから 1 回だけ丸める |
| `m.apply_vector(v: geom::FxVec2)` | `geom::FxVec2` | 整数 | 向き・差 `v` を移す（移動を含まない） |
| `m.apply_rect(r: geom::FxRect)` | `geom::FxRect` | 整数 | 4 つの角を移し（`apply` と同じ丸め）、それを囲む最小の矩形 |
| `m.determinant()` | `fixed` | 整数 | `a·d − b·c`（2 つの積の差を 1 回だけ丸める） |
| `m.invert()` | `Option<geom::FxAffine>` | 整数 | 逆の変換。正確な `a·d − b·c` が 0 なら `None`。各成分は、余因子を正確な行列式で割り、1 回だけ 0 の向きに丸める（`m * m.invert()?` は `IDENTITY` に近いが、等しいとは限らない） |

- 合成 `m1 * m2`（下の「演算子」）は、各成分の積の和（`tx`・`ty` は移動も）を 1 回だけ丸める。 <!-- rule: pkg-geom.fixed.affine-mul -->

```yomi
use std::geom

fn step(p: geom::FxVec2, target: geom::FxVec2, speed: fixed) -> geom::FxVec2 {
    return p.move_towards(target, speed)
}

fn bullet(dir: geom::Angle, speed: fixed) -> geom::FxVec2 {
    return geom::FxVec2::from_angle(dir) * speed     // 速度のベクトル
}
```

#### `geom::FxSpring`

値を目標へ、ばねのように近づける。1 回の呼び出しで 1 フレームぶん進める（秒は受け取らない。決まった刻みで回す前提）。位置と速度は、呼び出す側が状態として持つ。

| 関数・メソッド | 戻り値 | 計算 | 意味 |
| --- | --- | --- | --- |
| `s.step(pos: fixed, vel: fixed, target: fixed)` | `(fixed, fixed)` | 整数 | 1 フレーム後の `(位置, 速度)`。`vel' = (vel + (target − pos) × stiffness) × (1 − damping)`、`pos' = pos + vel'`（`fixed` の演算子のとおり。`×` は 0 の向きに丸める） |
| `s.step_vec(pos: geom::FxVec2, vel: geom::FxVec2, target: geom::FxVec2)` | `(geom::FxVec2, geom::FxVec2)` | 整数 | `step` を成分ごとに |

- `stiffness` は目標へ引く強さ（大きいほど速く近づく）、`damping` は 1 フレームごとに速度から減らす割合（0 で減らさない、1 で毎フレーム止まる）。範囲は検査しない（式のとおりに計算する。0〜1 の外では振動が大きくなる）。範囲外の結果は `fixed_overflow`。 <!-- rule: pkg-geom.fixed.spring-stiffness -->
- **補足**：目標に十分近づいても止まらず、内部の整数の 1 つぶんの揺れが残ることがある。止めたいときは、差と速度が小さくなったら `target` に合わせる。

```yomi
use std::geom

const SPRING: geom::FxSpring = geom::FxSpring { stiffness: 0.2fx, damping: 0.3fx }

fn follow(pos: geom::FxVec2, vel: geom::FxVec2, target: geom::FxVec2) -> (geom::FxVec2, geom::FxVec2) {
    return SPRING.step_vec(pos, vel, target)
}
```

### 演算子

ホストが登録する演算子（[host の 2.4](../host/02-registry.md#24-登録の書き方)）。`use` は要らない。成分ごとに計算する。

| 式 | 左辺 | 右辺 | 結果 | 意味 |
| --- | --- | --- | --- | --- |
| `a + b` | `geom::Vec2` | `geom::Vec2` | `geom::Vec2` | 足し算 |
| `a - b` | `geom::Vec2` | `geom::Vec2` | `geom::Vec2` | 引き算 |
| `a * k`・`k * a` | `geom::Vec2`・`float` | `float`・`geom::Vec2` | `geom::Vec2` | 倍 |
| `a / k` | `geom::Vec2` | `float` | `geom::Vec2` | `1 / k` 倍。`k` が `0.0` なら `DivisionByZero` |
| `-a` | `geom::Vec2` | — | `geom::Vec2` | 向きを逆にする |
| `m1 * m2` | `geom::Affine` | `geom::Affine` | `geom::Affine` | 変換の合成（上の「アフィン変換」） |
| `a + b`・`a - b` | `geom::FxVec2` | `geom::FxVec2` | `geom::FxVec2` | 足し算・引き算（あふれは `fixed_overflow`） |
| `a * k`・`k * a` | `geom::FxVec2`・`fixed` | `fixed`・`geom::FxVec2` | `geom::FxVec2` | 倍（0 の向きに丸める） |
| `a / k` | `geom::FxVec2` | `fixed` | `geom::FxVec2` | 成分ごとに `k` で割る（0 の向きに丸める）。`k` が `0.0` なら `DivisionByZero` |
| `-a` | `geom::FxVec2` | — | `geom::FxVec2` | 向きを逆にする |
| `a + b`・`a - b` | `geom::Angle` | `geom::Angle` | `geom::Angle` | 回す・戻す（1 周で折り返す） |
| `-a` | `geom::Angle` | — | `geom::Angle` | 逆向きの角度（1 周から引く） |
| `a * k`・`k * a` | `geom::Angle`・`int` | `int`・`geom::Angle` | `geom::Angle` | `k` 回分回した角度（1 周で折り返す） |
| `a * k`・`k * a` | `geom::Angle`・`fixed` | `fixed`・`geom::Angle` | `geom::Angle` | 刻みの数を `k` 倍し、0 の向きに丸めた刻み（`fixed` の `*` と同じ丸め）。1 周で折り返す。`a * 0.5` の小数のリテラルは `fixed`（[language の 6.1](../language/06-expressions/01-overview.md)） |
| `a / k` | `geom::Angle` | `int` | `geom::Angle` | 刻みの数（0〜65535）を `k` で割り、0 の向きに丸めた刻み（`int` の `/` と同じ）。1 周で折り返す（`k` が負なら逆向き）。`k` が 0 なら `DivisionByZero` |
| `a / k` | `geom::Angle` | `fixed` | `geom::Angle` | 刻みの数を `k` で割り、0 の向きに丸めた刻み（`fixed` の `/` と同じ丸め）。1 周で折り返す。`k` が `0.0` なら `DivisionByZero` |
| `m1 * m2` | `geom::FxAffine` | `geom::FxAffine` | `geom::FxAffine` | 変換の合成（`m2` のあとに `m1`。上の `geom::FxAffine`） |

- `a += b`・`a -= b`・`a *= k`・`a /= k`・`m1 *= m2` も使える（[language の 6.1](../language/06-expressions/01-overview.md)）。 <!-- rule: pkg-geom.compound-assign -->

## エラーコード

コードの扱いは、[math.md](math.md) の「エラーコード」と同じ。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `geom.negative_size` | `command`, `w`, `h` | 矩形の `w` か `h` が負 |
| `geom.too_few_points` | `command`, `len` | スプラインの点が 2 つ未満 |
