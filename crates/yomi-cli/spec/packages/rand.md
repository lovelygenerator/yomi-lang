# パッケージ `rand`（yomi-std）

乱数を使う部品：範囲の整数・確率の判定・重みつきの抽選・重ならない抽選。すべて、乱数つき問い合わせ型コマンド（host/02-registry.md の 2.3）で、式の中・`fn` の中で呼べる（組み込み関数の `random` と同じ）。`use std::rand` のあと、`rand::weighted(ws)` のように呼ぶ。

## 規則

- どの関数も、最後の引数 `stream: str = ""` で、使う乱数の系列を選ぶ。空文字列なら主の系列（組み込み関数の `random`・`xs.shuffle()` と同じ系列）、ほかは名前つきの系列（host/03-packages.md の 3.3）。名前つきで渡せる（`rand::between(1, 6, stream: "drop")`）。
- 系列の名前は 1〜64 バイト。外れれば実行時エラー（`InvalidRandomStream`）。系列の数は 64 まで（`TooManyRandomStreams`。host/01-execution.md の 1.5）。
- 整数の範囲への割り当ては、組み込み関数の `random` と同じ（Lemire の方法。language/03-statements/ の 3.8）。結果は環境によらず同じ。
- 引数が規則を破るときは、乱数を引かずに実行時エラーにする（系列の状態は進まない）。
- `weighted`・`sample` は、`charge_by_size` の印を持ち、引数と結果の `list` の要素の数 ÷ 16 の合計を、`run` の仕事の量に足す（host/02-registry.md の 2.4）。
- 状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。`RULES_VERSION` は 1。

## 関数

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `between(min: int, max: int, stream: str = "")` | `int` | `min` 以上 `max` 以下の整数（両端を含む）。`min == max` はその値（乱数は 1 回引く） |
| `unit(stream: str = "")` | `float` | `0.0` 以上 `1.0` 未満の小数（乱数の上位 53 ビットを `2^-53` 倍した値。`random_float` と同じ） |
| `unit_fx(stream: str = "")` | `fixed` | `0` 以上 `1` 未満の固定小数点（乱数の上位 16 ビットを小数部にした値） |
| `ratio(n: int, d: int, stream: str = "")` | `bool` | 確率 `n / d` で `true`。`between(0, d - 1)` の値が `n` より小さいとき `true` |
| `weighted(weights: list<int>, stream: str = "")` | `int` | 重みに比例して添字を 1 つ選ぶ。重みの和を `W` として `r = between(0, W - 1)` を引き、先頭から重みを足していき、和が初めて `r` を超えた添字。重み 0 の添字は選ばれない |
| `sample(n: int, k: int, stream: str = "")` | `list<int>` | `0` 以上 `n` 未満の整数から、重ならない `k` 個を、引いた順に返す（Floyd の方法：`j` を `n - k` から `n - 1` まで進め、`t = between(0, j)` を引き、`t` を選び済みなら `j`、そうでなければ `t` を末尾に足す） |

- `ratio(0, d)` は必ず `false`、`ratio(d, d)` は必ず `true`（どちらも乱数は 1 回引く）。
- `sample(n, n)` は、`0` 以上 `n` 未満の並べ替え。`sample(n, 0)` は空（乱数を引かない）。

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
```

## エラーコード

コードの扱いは、math.md の「エラーコード」と同じ。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `rand.bounds_reversed` | `min`, `max` | `between` の `min` が `max` より大きい |
| `rand.invalid_ratio` | `n`, `d` | `ratio` で `d <= 0`、`n < 0`、`n > d` のどれか |
| `rand.no_weight` | `len` | `weighted` の重みが空か、和が 0（`len` は重みの数） |
| `rand.negative_weight` | `index`, `weight` | `weighted` の重みに負の値がある（最初のもの） |
| `rand.weights_too_large` | `len` | `weighted` の重みの和が `int` の範囲を超える |
| `rand.invalid_sample` | `n`, `k` | `sample` で `n < 0`、`k < 0`、`k > n` のどれか |
