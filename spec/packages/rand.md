# パッケージ `rand`（yomi-std）

安定度：`stable`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

乱数を使う部品：範囲の整数・小数・固定小数点・確率の判定・重みつきの抽選・重ならない抽選・正規分布・系列を選べる並べ替えと抽選と、鍵から決まった要素を選ぶ関数と、値として持つ生成器 `rand::Rng`。`key_index` のほかは乱数つき問い合わせ型コマンド（[host の 2.3](../host/02-registry.md#23-コマンドの種類)）か、それを呼ぶパッケージのソース（[host の 3.1a](../host/03-packages.md#31a-パッケージのソース)）の `fn` で、`key_index` は問い合わせ型コマンド。どれも式の中・`fn` の中で呼べる（組み込み関数の `random` と同じ）。`use std::rand` のあと、`rand::weighted(ws)` のように呼ぶ。

## 例

```yomi
use std::rand

const DROPS: list<str> = ["薬草", "鉄の剣", "金貨"]
const WEIGHTS: list<int> = [70, 25, 5]

fn drop_item() -> str {
    return DROPS[rand::weighted(WEIGHTS, stream: "drop")]
}

fn critical() -> bool {
    return rand::ratio(1, 16, stream: "battle")
}

fn spread() -> fixed {
    let x: fixed = rand::between(-1.5, 1.5, stream: "spawn")
    return x
}

fn dodge(rate: fixed) -> bool {
    return rand::chance(rate, stream: "battle")
}

fn deal() -> list<str> {
    let mut deck = ["剣", "盾", "薬草", "鍵"]
    @rand::shuffle(&mut deck, stream: "deck")
    return deck
}
```

## 規則

- 乱数を引く関数は、最後の引数 `stream: str = ""` で、使う乱数の系列を選ぶ。空文字列なら主の系列（組み込み関数の `random`・`xs.shuffle()` と同じ系列）、ほかは名前つきの系列（[host の 3.3](../host/03-packages.md#33-コマンドから見える状態)）。名前つきで渡せる（`rand::between(1, 6, stream: "drop")`）。 <!-- rule: pkg-rand.stream -->
- 系列の名前は 1〜64 バイト。外れれば実行時エラー（`InvalidRandomStream`）。系列の数は 64 まで（`TooManyRandomStreams`。[host の 1.5](../host/01-execution/05-errors.md)）。 <!-- rule: pkg-rand.stream-name -->
- 整数の範囲への割り当ては、組み込み関数の `random` と同じ（Lemire の方法。[language の 12.8](../language/12-builtins/08-functions.md)）。結果は環境によらず同じ。 <!-- rule: pkg-rand.int-range -->
- 引数が規則を破るときは、乱数を引かずに実行時エラーにする（系列の状態は進まない）。 <!-- rule: pkg-rand.no-draw-on-error -->
- `weighted`・`sample` は、`charge_by_size` の印を持ち、引数と結果の `list` の要素の数 ÷ 16 の合計を、`run` の仕事の量に足す（[host の 2.4](../host/02-registry.md#24-登録の書き方)）。`sample` は、引いた数 ÷ 4 も足す。 <!-- rule: pkg-rand.cost -->
- `between`・`weighted`・`unit`・`normal`・`shuffle`・`choose`・`pick_by_key` は、パッケージのソースの `fn`。`between` は、下の「トレイト `rand::Uniform`」で `int`・`float`・`fixed` に、`weighted` は「トレイト `rand::Weight`」で `int`・`float`・`fixed` の重みに、`unit`・`normal` は「トレイト `rand::Real`」で `float`・`fixed` に使える。`shuffle`・`choose`・`pick_by_key` は、`between`・`key_index` を呼ぶ。`stream` が空の `shuffle(&mut xs)`・`choose(xs)` は、組み込みの `xs.shuffle()`・`xs.choose()` と同じ乱数の引き方で、同じ結果になる。 <!-- rule: pkg-rand.generic -->
- 状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。`RULES_VERSION` は 1。 <!-- rule: pkg-rand.stateless -->

## 関数

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `between<T: rand::Uniform>(min: T, max: T, stream: str = "")` | `T` | `min` 以上 `max` 以下の値（両端を含む。`T` は `int`・`float`・`fixed`）。`min == max` はその値（乱数は 1 回引く）。`fixed` は、内部の整数（`to_bits`）の範囲から `int` と同じ引き方で 1 つ引く（`1/65536` の刻みで一様）。`float` は、`unit()` を 1 回引いて `min + (max - min) * unit()`（`max` は丸めでだけ出る）。`max - min` が有限でなければ `non_finite_float` |
| `chance(p: fixed, stream: str = "")` | `bool` | 確率 `p`（0〜1）で `true`。乱数を 1 回引き、上位 16 ビットが `p` の内部の整数より小さいとき `true`（`fixed` の `unit() < p` と同じ）。`chance(0.0)` は必ず `false`、`chance(1.0)` は必ず `true`。`p` が 0〜1 の外なら実行時エラー |
| `unit<T: rand::Real = float>(stream: str = "")` | `T` | `0` 以上 `1` 未満の数（`T` は `float` か `fixed`。呼び出しの位置の型で決まり、決まらなければ `float`。[language の 3.1](../language/03-items/01-functions.md)）。`float` は、乱数の上位 53 ビットを `2^-53` 倍した値（`random_float` と同じ）。`fixed` は、乱数の上位 16 ビットを小数部にした値 |
| `ratio(n: int, d: int, stream: str = "")` | `bool` | 確率 `n / d` で `true`。`between(0, d - 1)` の値が `n` より小さいとき `true` |
| `weighted<T: rand::Weight>(weights: list<T>, stream: str = "")` | `int` | 重みに比例して添字を 1 つ選ぶ（`T` は `int`・`float`・`fixed`。`fixed` は、内部の整数を `int` の重みとして使う。比は `fixed` の値の比と同じ）。`int`・`fixed`：重みの和を `W` として `r = between(0, W - 1)` を引き、先頭から重みを足していき、和が初めて `r` を超えた添字。`float`：先頭から順に足した和を `W` として `r = unit() * W`（乱数を 1 回引く）とし、先頭から重みを足していき、和が初めて `r` を超えた重みが正の添字（丸めでどれも超えなければ、最後の重みが正の添字）。足す順が決まっているので、すべての環境で同じ添字になる。重み 0 の添字は選ばれない |
| `sample(n: int, k: int, stream: str = "")` | `list<int>` | `0` 以上 `n` 未満の整数から、重ならない `k` 個を、引いた順に返す（Floyd の方法：`j` を `n - k` から `n - 1` まで進め、`t = between(0, j)` を引き、`t` を選び済みなら `j`、そうでなければ `t` を末尾に足す） |
| `normal<T: rand::Real = float>(mean: T = 0.0, sd: T = 1.0, stream: str = "")` | `T` | 平均 `mean`・標準偏差 `sd` の正規分布の数（`T` は `float` か `fixed`。`mean`・`sd` と位置の型で決まり、決まらなければ `float`）。`float` は Box–Muller の方法：`u1 = 1.0 - unit()`・`u2 = unit()` を順に引き、`mean + sd * sqrt(-2 ln u1) * cos(2π u2)`（計算は `float` のメソッドと同じソフトウェアの計算）。`sd` が負なら実行時エラー。結果が有限でなければ `non_finite_float`。`fixed` は、`mean`・`sd` を `to_float` で `float` にして同じ乱数の引き方・計算をし、結果に最も近い `fixed`（ちょうど中間は内部の整数が偶数の方。`to_fixed` と同じ）。`fixed` の範囲を超えれば `fixed_overflow` |
| `key_index(key: str, len: int)` | `int` | 文字列 `key` から決まる `0` 以上 `len` 未満の添字（乱数を引かない。同じ `key`・`len` なら、いつも同じ値）。`key` の UTF-8 のバイト列の FNV-1a（64 ビット）に splitmix64 の仕上げの混ぜ合わせをかけた値 `h` から、`(h × len) >> 64`（符号なし 128 ビットで計算）。`len` が 1 未満なら実行時エラー |
| `shuffle<T>(xs: &mut list<T>, stream: str = "")` | なし | `xs` の要素を並べ替える（Fisher–Yates：後ろの位置 `i` から 1 まで、`between(0, i)` の位置と入れ替える） |
| `choose<T>(xs: list<T>, stream: str = "")` | `Option<T>` | 要素を 1 つ選ぶ（`between(0, len - 1)` の位置）。空なら `None`（乱数を引かない） |
| `pick_by_key<T>(xs: list<T>, key: str)` | `Option<T>` | `key_index(key, len)` の位置の要素（乱数を引かない）。空なら `None` |

- `between` に小数のリテラルだけを渡すと、`T` は `float`（`rand::between(-1.5, 1.5)` は `float`）。`fixed` が欲しいときは、`let x: fixed = rand::between(-1.5, 1.5)` と、結果の型を書く。 <!-- rule: pkg-rand.between-float-literals -->
- `weighted` に空の `[]` を直接渡すと、要素の型が決まらない（`cannot_infer_type`）。型の決まった `list` を渡す。 <!-- rule: pkg-rand.weighted-empty -->
- `ratio(0, d)` は必ず `false`、`ratio(d, d)` は必ず `true`（どちらも乱数は 1 回引く）。 <!-- rule: pkg-rand.ratio-edges -->
- `sample` の `k` は 2^20 までである。 <!-- rule: pkg-rand.sample-limit -->
- `sample(n, n)` は、`0` 以上 `n` 未満の並べ替え。`sample(n, 0)` は空（乱数を引かない）。 <!-- rule: pkg-rand.sample-permutation -->
- `pick_by_key` は、同じ相手に毎回同じ台詞を選ぶときなどに使う（`rand::pick_by_key(LINES, "${npc.id}:greeting")`）。`xs` の長さが変わると、選ばれる要素も変わる。 <!-- rule: pkg-rand.pick-by-key -->

## 値として持つ生成器 `rand::Rng`

乱数の生成器を、値として状態の中に持つための型。引くメソッドは `&mut self` で、進むのはその値だけである。VM の乱数の系列は進まない。ゲームの規則を「状態を受け取って新しい状態を返す `fn`」で書くときに使う。

```yomi
use std::rand

struct Dice { rng: rand::Rng, total: int }

fn init(seed: int) -> Dice {
    return Dice { rng: rand::Rng::new(seed), total: 0 }
}

fn roll(mut s: Dice, sides: int) -> Dice {
    s.total += s.rng.between(1, sides)
    return s
}
```

| 関数・メソッド | 戻り値 | 意味 |
| --- | --- | --- |
| `rand::Rng::new(seed: int)` | `rand::Rng` | 種から作る。`VmConfig::seed` に同じ 64 ビットを渡した VM の主の系列と、同じ並びになる。`const fn` なので、`save var` の初期値にも書ける（`save var rng: rand::Rng = rand::Rng::new(1)`） |
| `rng.between(min, max)` `rng.unit()` `rng.normal(mean, sd)` `rng.chance(p)` `rng.ratio(n, d)` `rng.weighted(weights)` `rng.sample(n, k)` `rng.shuffle(&mut xs)` `rng.choose(xs)` | 同じ名前の関数と同じ | 上の「関数」の、`stream` を除いた引数・既定値・規則・エラーと同じ。同じ状態からは、同じ値を返し、同じ回数だけ引く |
| `rng.next_bits()` | `int` | 次の 64 ビットを、そのまま `int` に読み替えた値（負にもなる）。乱数を 1 回引く。`rng.next_bits().unsigned_rem(n)` は、Rust の `rng.next_u64() % n` と同じ |
| `rng.split()` | `rand::Rng` | 次の 64 ビットを引き、それを種にした生成器を返す（`rand::Rng::new` と同じ作り方）。元の生成器は 1 回進む |
| `rng.jump()` | なし | 自分を 2^128 回分進める（xoshiro256++ の標準の jump）。値を返さない |

- 値なので、代入・引数で渡すと写しになる。写しと元は、同じ並びを別々に引く。続きを引くには、同じ場所の値を使う（`fn` に渡すときは `&mut`）。 <!-- rule: pkg-rand.rng.value -->
- `==` で比べられる（状態が等しいとき `true`）。セーブ・スナップショット・`hash::of` に、ほかの値と同じに入る。 <!-- rule: pkg-rand.rng.eq-and-save -->
- `next_bits` は、`yomi_core::Rng::next_u64` の値を `i64` に読み替えたものと同じ。値の範囲を決めて引くときは `between` を使う（`unsigned_rem` の余りは、`n` が大きいと小さい値に偏る）。 <!-- rule: pkg-rand.rng.next-bits -->
- `jump` は、1 つの種から用途ごとの列を作るときに使う。写しを `i` 回 `jump` したものを `i` 本目の列にすると、列どうしは 2^128 回引くまで重ならない。ある列で引く回数が変わっても、ほかの列は変わらない。 <!-- rule: pkg-rand.rng.jump -->
- `jump` した列をさらに `jump` すると、元から 2 回 `jump` した列と同じになる。分けた先をさらに分けるときは `split` を使う。 <!-- rule: pkg-rand.rng.jump-twice -->
- フィールドは公開しない（`${}` は `Rng { .. }`）。台本からは、`new` と `split` でだけ作れる。 <!-- rule: pkg-rand.rng.private-fields -->
- Rust の側は `yomi_std::rand::Rng`。4 語の状態と、`TryFrom<[u64; 4]>`（すべて 0 なら `ZeroState`）・`From<Rng> for [u64; 4]` で変換する。`Rng::jump` も公開する。`yomi_core::Rng`（`from_seed`・`from_state`・`state`・`jump`）とは、`From<&yomi_core::Rng>`・`TryFrom<Rng>` で変換する。ホストが自分の生成器を持つときも、これで受け渡せる。 <!-- rule: pkg-rand.rng.rust -->
- **Rust との違い**：`rand` クレートで `StdRng` などを値で持ち、`&mut` で引くのと同じ形。Yomi では方式（xoshiro256++）と引き方を仕様に固定するので、環境によらず同じ値になる。

## トレイト `rand::Uniform`

`between` の型引数の制約。パッケージのソースで宣言し、`int`・`float`・`fixed` に実装する。

```
trait Uniform {
    fn uniform(min: Self, max: Self, stream: str) -> Self    // min 以上 max 以下の値
    fn uniform_from(rng: &mut rand::Rng, min: Self, max: Self) -> Self    // 値として持つ生成器から引く
}
```

- 自分の型に実装すると、`rand::between` と `rng.between` で使える（例：`int` の `between` から作る型）。 <!-- rule: pkg-rand.uniform-trait -->

## トレイト `rand::Real`

`unit`・`normal` の型引数の制約。パッケージのソースで宣言し、`float` と `fixed` に実装する。

```
trait Real {
    fn unit(stream: str) -> Self                          // 0 以上 1 未満の値
    fn gaussian(mean: Self, sd: Self, stream: str) -> Self    // 正規分布の値
    fn unit_from(rng: &mut rand::Rng) -> Self
    fn gaussian_from(rng: &mut rand::Rng, mean: Self, sd: Self) -> Self
}
```

## トレイト `rand::Weight`

`weighted` の型引数の制約。パッケージのソースで宣言し、`int`・`float`・`fixed` に実装する。

```
trait Weight {
    fn pick(weights: list<Self>, stream: str) -> int    // 重みに比例して選んだ添字
    fn pick_from(rng: &mut rand::Rng, weights: list<Self>) -> int
}
```

## エラーコード

コードの扱いは、[math.md](math.md) の「エラーコード」と同じ。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `rand.bounds_reversed` | `min`, `max` | `between` の `min` が `max` より大きい（`float`・`fixed` では、`min`・`max` は文字列） |
| `rand.invalid_len` | `len` | `key_index` の `len` が 1 未満 |
| `rand.negative_sd` | `sd` | `normal` の `sd` が負（`sd` は文字列） |
| `rand.invalid_probability` | `p` | `chance` の `p` が 0〜1 の外（`p` は文字列） |
| `rand.invalid_ratio` | `n`, `d` | `ratio` で `d <= 0`、`n < 0`、`n > d` のどれか |
| `rand.no_weight` | `len` | `weighted` の重みが空か、和が 0（`len` は重みの数） |
| `rand.negative_weight` | `index`, `weight` | `weighted` の重みに負の値がある（最初のもの。`fixed`・`float` の重みでは、`weight` は文字列） |
| `rand.weights_too_large` | `len` | `weighted` の重みの和が `int` の範囲を超える（`fixed` の重みでは、内部の整数の和。`float` の重みでは、和が有限の数でない） |
| `rand.invalid_sample` | `n`, `k` | `sample` で `n < 0`、`k < 0`、`k > n`、`k` が 2^20 を超える、のどれか |
| `rand.invalid_state` | なし | `rand::Rng` の状態がすべて 0（ホストが作った値か、壊れたセーブの値だけで起こる） |
