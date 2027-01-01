## 5.3 代入と更新

代入文は、変数・フィールド・添字（`list` と `map`）に値を入れる。複合代入（`+=` など）と、`list`・`map`・`str` をその場で書き換えるメソッド（`push`・`insert` など）も、文として書ける。

```yomi
fn update() -> int {
    let mut bag = ["薬草"]
    bag.push("毒消し")
    let mut stock: map<str, int> = map {}
    stock["薬草"] = 3
    stock["薬草"] += 1
    stock["薬草"] + bag.len()
}
```

- 代入文は、行頭が識別子 + 代入演算子の行になる（[2.6](../02-lines.md#26-文の行)）。左辺（`target`）は、変数・フィールド・添字を連ねた場所（`xs[1]`・`c.hp`・`p.members[0].hp`）。複合代入（`+=` など）も同じ。場所の型に合った演算だけができる。 <!-- rule: assign.line -->
- **評価の順**：場所の添字・キーを左から 1 度だけ評価し、次に右辺を評価する。複合代入は、そのあとで場所の今の値を読む（`xs[next()] |= 1` は、`next()` を 1 度だけ呼び、同じ要素を読み書きする）。演算子のトレイトの実装（[3.6](../03-items/06-traits.md)）を使う型の複合代入だけは、右辺より先に場所の値を読む。 <!-- rule: assign.compound-once -->
- **map の更新**：`m[k] = v` は、キーが無ければ末尾に足し、あれば位置を変えずに値を替える。`m[k] += v` などの複合代入と、`m[k].f = v` のような入れ子の更新は、キーが無ければ実行時エラー（`KeyNotFound`）。受け手を書き換える `map` のメソッド（`insert`・`remove`・`clear`・`retain`）は、[12.5](../12-builtins/05-map.md#受け手を書き換えるメソッド) に書く。 <!-- rule: assign.map-update -->
- **リストを更新するメソッド**：`push`・`insert`・`remove`・`pop`・`sort` などの、受け手を書き換える `list` のメソッドの一覧と働きは [12.4](../12-builtins/04-list.md#受け手を書き換えるメソッド) に書く。これらと `map` の更新のメソッド（[12.5](../12-builtins/05-map.md#受け手を書き換えるメソッド)）は、受け手を書き換える組み込みのメソッド（`&mut self`。[3.1](../03-items/01-functions.md) の「書き換える引数」）である。文としては、行頭の `場所.メソッド(…)` の形（`@` は付けない）か、`@場所.メソッド(…)`（[2.2](../02-lines.md#22-コマンド行)）で書く。式の中でも使える（`let n = xs.pop()`・`f(xs.pop())`）。値を返さないもの（`push` など）を、値を受ける位置に書くと `call_without_value`（並べ替えの 6 つは `legacy_sort_value`。[3.1](../03-items/01-functions.md)）。受け手は、代入できる場所（変数・フィールド・添字）でなければならない（`mut_ref_not_place`）。 <!-- rule: assign.list-methods -->
- **文字列を更新するメソッド**：`str` の `push_str(x)`（末尾に足す。[6.1](../06-expressions/01-overview.md)）は、`list` を更新するメソッドと同じく、行頭の `場所.push_str(…)`（`@` は付けない）か `@場所.push_str(…)` で文として書ける（`log.push_str("${name}が来た\n")`）。 <!-- rule: assign.str-methods -->
- **値を返す更新のメソッド**：`pop()`・`list` の `remove(i)`・`map` の `insert(k, v)`・`remove(k)` は、値を返す。文として書けば値を捨てる。式のどこにでも書ける（`let last = xs.pop()`・`let Some(t) = queue.pop() else { end }`・`total += costs.remove(0)`・`while let Some(t) = queue.pop() {`）。 <!-- rule: assign.value-returning-methods -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`suspicious_assignment`](../13-diagnostics/05-codes.md) | 警告 | `x =+ 1`・`x =- 1` と書いた（`+=`・`-=` の打ち間違いに見える） |
| [`call_without_value`](../13-diagnostics/05-codes.md) | 警告 | 戻り値のないラベル・`fn`・メソッド・コマンドの値を受け取っている（受けた値は `()`） |
| [`legacy_sort_value`](../13-diagnostics/05-codes.md) | エラー | その場で並べ替える `sort` などの値を受けた（値を返す版は `new`） |
| [`mut_ref_not_place`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `&mut` のあとや、書き換える受け手（`&mut self`）の位置に、場所（変数・フィールド・添字・タプルの要素）でない式を書いた（`name` は呼び出し先） |

### Rust との違い

- `m[k] = v` は、キーが無ければ足す（Rust の `HashMap` は添字で書き換えられない）。
- **打ち間違いに見える代入**：`=` の直後に前置の `+`・`-` を書き、その後ろに空白がある代入（`x =+ 1`・`x =- 1`）は、`+1`・`-1` の代入として読むが、`+=`・`-=` の打ち間違いとみて、警告 `suspicious_assignment`（引数 `written`・`new`）を出す。`x = -1`・`x =-1` には出さない。
- 書き換えるメソッド（`push` など）は、行頭の `場所.メソッド(…)` の文でも書ける。
