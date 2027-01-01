## 12.7 反復子（`Iter<T>`）

`Iter<T>` は、要素を順に作る反復子である。`xs.iter()` や範囲から作り、`map`・`filter` などを遅延でつなげ、`collect` などで値にする。Rust の `Iterator` と同じ名前のメソッドを持つ。セーブには入れられない。

```yomi
fn evens(limit: int) -> list<int> {
    (0..limit).filter(|n| n % 2 == 0).map(|n| n * n).collect()
}
```

`Iter<T>` は、`T` の要素を順に作る**手順の値**である（[4.1](../04-types/01-overview.md)）。値は、まだ作っていない残りの要素（の作り方）を表す。終わりの操作は、受け手の残りの先頭から要素を作る。

- **作り方**：`xs.iter()`（`list<T>` から `Iter<T>`）、`m.iter()`（`map<K, V>` から `Iter<(K, V)>`。挿入順）、範囲の `iter()`・`rev()` と、範囲に直接書いた反復子のメソッド。作るときに、元の `list`・`map` の値を写す（あとで元を変えても、反復子は変わらない）。 <!-- rule: iter.sources -->
- **遅延の操作**は、新しい `Iter` を返し、要素を作らない。**終わりの操作**が、要素を先頭から 1 つずつ作り、段をすべて通す。1 つの要素がすべての段を通ってから、次の要素を作る（`list` のメソッドの連鎖と違い、段をまたいだ順は規定する）。遅延の操作のうち `rev` だけは、呼んだ所で、それまでの段を通した要素をすべて集める（下の `rev`）。 <!-- rule: iter.lazy-and-terminal -->
- 関数を取る操作の関数は、ラムダ式の規則（[6.4](../06-expressions/04-lambdas.md)）に従い、停止しない。 <!-- rule: iter.fn-args -->
- **進める操作**：受け手が場所（変数・フィールド・添字。[5.1](../05-statements/01-overview.md) の `target`）のとき、`next`・`nth`・`find`・`position`・`any`・`all` は、使った最後の要素の後ろまで受け手を進める（書き換える組み込みのメソッド。[3.1](../03-items/01-functions.md) の「書き換える引数」。Rust で `&mut self` を取るものと同じ）。要素を使い切ったら、受け手は空になる。ほかの操作（遅延の操作と、`collect`・`count`・`fold`・`first`・`last` など）は、受け手を変えない。受け手が場所でないとき（`xs.iter().next()`）は、進めるものがないので、結果だけを返す。ラムダ式の本体では、捕まえた反復子を進められない（`assign_in_lambda`）。`fn` に渡して進めるときは、書き換える引数（`it: &mut Iter<int>`）にする。 <!-- rule: iter.advance -->
- **写し**：反復子の値の代入・引数・`list` への格納は、その時点の残りを写す（[4.1](../04-types/01-overview.md) の値セマンティクス）。あとで元を進めても、写しは変わらない（Rust の `clone` と同じ）。 <!-- rule: iter.copy -->

| 遅延の操作 | 関数の型・引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `it.map(f)` | `fn(T) -> U` | `Iter<U>` | 各要素に `f` を適用する |
| `it.filter(f)` | `fn(T) -> bool` | `Iter<T>` | `f` が真の要素だけ |
| `it.filter_map(f)` | `fn(T) -> Option<U>` | `Iter<U>` | `f` が `Some(y)` を返した要素の `y` |
| `it.flat_map(f)` | `fn(T) -> list<U>` か `fn(T) -> Iter<U>` | `Iter<U>` | 各要素の `f` の結果を順につなぐ |
| `it.take(n)` | `int` | `Iter<T>` | 先頭の `n` 個（`n` 個作ったら、元の段に次を求めない） |
| `it.skip(n)` | `int` | `Iter<T>` | 先頭の `n` 個を除いた残り |
| `it.take_while(f)` | `fn(T) -> bool` | `Iter<T>` | 先頭から、`f` が真のあいだ |
| `it.skip_while(f)` | `fn(T) -> bool` | `Iter<T>` | 先頭から `f` が真のあいだを除いた残り |
| `it.enumerate()` | なし | `Iter<(int, T)>` | 0 からの添字との組 |
| `it.zip(other)` | `Iter<U>`・`list<U>`・`Range`（`U` は `int`） | `Iter<(T, U)>` | 同じ位置の組（短いほうで終わる） |
| `it.chain(other)` | `Iter<T>`・`list<T>`・`Range`（`T` が `int` のとき） | `Iter<T>` | `it` のあとに `other` を続ける |
| `it.step_by(n)` | `int` | `Iter<T>` | 先頭から `n` 個おき（先頭を含む） |
| `it.rev()` | — | `Iter<T>` | 残りの要素を逆の順に（`xs.iter().rev()`・`s.chars().rev()`・`xs.iter().enumerate().rev()`）。どの反復子にも書ける |
| `it.scan(init, f)` | `fn(A, T) -> A` | `Iter<A>` | 要素ごとの途中の値（`list` の `scan` と同じ） |

| 終わりの操作 | 戻り値 | 意味 |
| --- | --- | --- |
| `it.collect()` | `list<T>`・`map<K, V>`・`str` | 要素を集める。求める型（型注釈・引数・代入先など。[4.1](../04-types/01-overview.md)）が `map<K, V>` で、`T` が `(K, V)` なら `map`（同じキーは、あとの値が最初の位置の値を更新する）。求める型が `str` で、`T` が `str` か `char` なら、要素をつないだ `str`（`s.chars().rev().collect()`。Rust の `String` に集めるのと同じ）。それ以外は `list<T>` |
| `it.count()` | `int` | 要素の数 |
| `it.sum()`・`it.product()` | `T` | 合計・積（`list` の `sum`・`product` と同じ） |
| `it.min()`・`it.max()` | `Option<T>` | 最小・最大（`T` は `Ord`。同値は `list` の `min`・`max` と同じ） |
| `it.min_by_key(f)`・`it.max_by_key(f)` | `Option<T>` | キーが最小・最大の要素（`list` の `min_by_key`・`max_by_key` と同じ） |
| `it.min_by(f)`・`it.max_by(f)` | `Option<T>` | 比べる関数で最小・最大の要素（`list` の `min_by`・`max_by` と同じ。旧い形も同じ） |
| `it.reduce(f)` | `Option<T>` | `list` の `reduce` と同じ |
| `it.fold(init, f)` | `A` | `list` の `fold` と同じ |
| `it.any(f)`・`it.all(f)` | `bool` | 結果が決まったら、残りを作らない |
| `it.find(f)` | `Option<T>` | `f` が真の最初の要素 |
| `it.position(f)` | `Option<int>` | `f` が真の最初の要素の位置 |
| `it.first()`・`it.last()` | `Option<T>` | 最初・最後の要素（受け手を進めない） |
| `it.next()` | `Option<T>` | 次の要素（終わりなら `None`）。進める操作で、1 つ進める |
| `it.nth(n)` | `Option<T>` | 0 から数えて `n` 番目の要素（`n: int`）。要素が `n` 個以下なら `None`。`n` 番目を作ったら、残りを作らない。進める操作で、`n` 番目の後ろまで進める |

- `rev` は、`it` の残りの要素をすべて集めてから逆に返す（`map`・`filter` などに渡した関数は、前から順に呼ぶ）。`r.rev()`（範囲）は `r.iter().rev()` と同じ。 <!-- rule: iter.rev -->
- `take`・`skip`・`nth` に負の数、`step_by` に 0 以下の数を渡すと、実行時エラー（`InvalidCount`。引数 `method`・`value`）。 <!-- rule: iter.negative-count -->
- 作る要素の 1 つごとに、仕事の量（[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）を数える。`collect` の結果は、値の大きさの上限で検査する。重ねられる手順（`map`・`chain` など）は、元の反復子を 1 段と数えて 64 段まで。超えると実行時エラー（`ValueTooDeep`）。理由と数え方は [host/01-execution/](../../host/01-execution/README.md) の [1.9](../../host/01-execution/09-limits.md)。 <!-- rule: iter.work -->
- **`for`**：`for x in 反復子`・`for i, x in 反復子`（`i` は 0 からの添字）で回せる。反復子は、ループを始める前に 1 度だけ評価し、その残りを写して回す（変数の反復子を書いても、その変数は進めない）。1 つずつ取り出しながら途中で止めるなら、`while let Some(x) = it.next() { … }` と書く。 <!-- rule: iter.for -->
- **文として書く**：`it.next()` だけの行は、呼び出しの文（[2.4](../02-lines.md#24--なしの呼び出しの文)）。 <!-- rule: iter.next-statement -->
- **セーブ**：反復子は途中の状態を持つので、セーブに入らない。反復子を持ったまま停止点をまたぐと、ロードは、前の反復子を持たない停止点から入力を再生して戻す（[host の 4.3](../../host/04-save/03-body.md)・[4.6](../../host/04-save/06-load.md)）。反復子を持ったまま、ループの中の停止点で止まると、回るたびに再生の入力が増えるので、警告（`iter_held_in_loop`。引数 `type`）を出す。`for x in xs.iter()` は `for x in xs` と書けば、反復子を持たない。 <!-- rule: iter.save -->
- **値としての扱い**：`Iter<T>` は、セーブに入れられず、モジュールの変数に置けない（`fn_not_saveable`。[3.3](../03-items/03-module-variables.md) の「置ける値」）。停止点・`call` をまたいで持て、反復子を回す `for` の本体に停止点を書ける（ロードは入力の再生で戻す。[host の 4.6](../../host/04-save/06-load.md)）。`==`・`!=` で比べられず、`map` のキーにできない。`${}` に書けない（`invalid_operation`。引数 `op` は `${}`）。`Iter { … }` のリテラルは書けない（`unknown_type`）。トレイトの `impl` も書けない（`invalid_impl_target`）。 <!-- rule: iter.as-value -->
- 利用者の型に組み込みのトレイト `Iterator` を実装すると、その値も `for` で回せ、上の `Iter` のメソッドを呼べる（[12.9](09-traits.md) の「組み込みのトレイト」）。 <!-- rule: iter.user-iterator -->
- 範囲（`Range`）は、`start`・`end` を持つ値で、反復子ではない。`next()` を持たず（`unknown_method`）、範囲に直接書いた `r.nth(n)`・`r.find(f)` などは、受け手が変数でも範囲を変えない。進めながら使うときは `let it = r.iter()` にする。 <!-- rule: iter.range-is-not-iter -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`assign_in_lambda`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ラムダ式の値のブロックで、引数（書き換える引数を除く）か捕捉した変数に代入・更新した |
| [`fn_not_saveable`](../13-diagnostics/05-codes.md) | エラー | モジュールの変数・REPL の `let` に置けない値（ラムダ式・反復子など。[3.3](../03-items/03-module-variables.md) の「置ける値」） |
| [`invalid_impl_target`](../13-diagnostics/05-codes.md) | エラー | `type`：実装できない型（`list`・`map`・`Option`・`Result`・`Iter`・関数の型・`dyn`）に `impl` を書いた |
| [`invalid_operation`](../13-diagnostics/06-codes-types-exprs.md) | エラー | この型には使えない演算 |
| [`iter_held_in_loop`](../13-diagnostics/06-codes-types-exprs.md) | 警告 | 反復子（`Iter`）を持つローカル変数を、ループの外で作った（またはループが回している）まま、ループの中の停止点のあとで使う |
| [`unknown_method`](../13-diagnostics/06-codes-types-exprs.md) | エラー | その型に無いメソッド |
| [`unknown_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 知らない型の名前（宣言されていないトレイトの名前、宣言の型引数でない `where` 句の名前も） |

### Rust との違い

- `Iter<T>` は 1 つの型で、反復子の種類ごとの型（`Map<I, F>` など）はない。`next`・`nth` などは受け手の場所を進める。
- `Iter<T>` はセーブに入れられない。
