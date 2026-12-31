## 12.4 `list` のリテラルとメソッド

`list<T>` は、Rust の `Vec<T>` に当たる列である。`[a, b]` で作り、`xs[i]` で読む。メソッドは Rust の `Vec` とスライス・反復子に合わせる（`map`・`filter`・`sort`・`push` など）。

```yomi
fn summary(scores: list<int>) -> str {
    let passed = scores.filter(|s| s >= 60)
    let best = scores.iter().max().unwrap_or(0)
    let mut sorted = scores.clone()
    sorted.sort()
    "${passed.len()} 人合格、最高 ${best}、${sorted}"
}
```

### リテラルと添字

- リストのリテラルは `[a, b]`。要素の型はそろっていなければならない（`type_mismatch`）。`xs[i]` は、`i` 番目（0 から）の要素。範囲外は、実行時エラー（`IndexOutOfRange`。引数 `index`・`len`）。 <!-- rule: list.literal -->
- `xs.len()`（`int`）・`xs.is_empty()`（`bool`）・`xs.contains(x)`（`bool`）は、式の中で使える。関数を受け取るメソッド（`map`・`filter`・`any`・`all`・`find`・`count`・`fold`・`reduce`・`scan`・`sorted_by`・`min_by`・`max_by`・`sorted_by_key`・`min_by_key`・`max_by_key`）と、並べ替え・集計・切り出しなどの関数を取らないメソッド（`sorted`・`reversed`・`sum` など）も、式の中で使える（[12.4](04-list.md) の「list のメソッド」）。`xs.join(sep)`（`str`）は、`list<str>` の要素を `sep` でつなぐ（空の列は `""`。要素が `str` でなければ `unsupported_element_type`）。`xs.choose()`（`Option<T>`）は、要素を 1 つ乱数で選ぶ（空なら `None`。[12.8](08-functions.md) の PRNG の主の系列を使い、`random(0, xs.len() - 1)` と同じ割り当てで添字を選ぶ。空のときは乱数を引かない）。式の中・`fn` の中で使える。列を変えるメソッド（`push`・`insert`・`remove`・`clear`・`shuffle`・`extend`・`retain`・`truncate`・`swap`・`pop`・`sort`・`sort_unstable`・`sort_by`・`sort_by_key`・`reverse`・`dedup`）は、受け手を書き換える組み込みのメソッド（`&mut self`。[3.1](../03-items/01-functions.md) の「書き換える引数」）で、受け手は場所でなければならない（[5.1](../05-statements/01-overview.md)）。式の中でも使える。型に無いメソッドは、組み込みになく、可視の関数にも無いとき `unknown_method`（関数をメソッドの形で呼ぶ規則は、次の「メソッド形式の呼び出し」）。`str` の組み込みのメソッドは、下の「str のメソッド」。組版に寄った操作（`pad_left`・`slice`・数の書式など）は `text` パッケージ（[packages/text.md](../../packages/text.md)）のコマンドで、`use std::text` のあとはメソッドの形でも呼べる。`Option` の組み込みのメソッドは、「Option のメソッドと `?`」。 <!-- rule: list.len-empty-contains -->

### 関数を受け取るメソッド

- **list のメソッド**：`xs` が `list<T>` のとき、次のメソッドを式の中で使える。関数は、要素を先頭から順に受け取る。`map` と `filter` は、新しい `list` を返す（元は変わらない）。 <!-- rule: list.methods -->

| メソッド | 関数の型 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `xs.map(f)` | `fn(T) -> U` | `list<U>` | 各要素に `f` を適用した列 |
| `xs.filter(f)` | `fn(T) -> bool` | `list<T>` | `f` が真の要素だけの列 |
| `xs.any(f)` | `fn(T) -> bool` | `bool` | `f` が真の要素があるか（見つかったら、残りを調べない。空なら偽） |
| `xs.all(f)` | `fn(T) -> bool` | `bool` | すべての要素で `f` が真か（偽が見つかったら、残りを調べない。空なら真） |
| `xs.find(f)` | `fn(T) -> bool` | `Option<T>` | `f` が真の最初の要素 |
| `xs.count(f)` | `fn(T) -> bool` | `int` | `f` が真の要素の数 |
| `xs.fold(init, f)` | `fn(A, T) -> A` | `A` | `init` から始めて、`f(途中の値, 要素)` を順に適用した値（`A` は `init` の型） |
| `xs.sorted_by_key(f)` | `fn(T) -> K` | `list<T>` | `f` が返すキーの昇順に並べた列（安定。キーが等しい要素は元の順） |
| `xs.min_by_key(f)` | `fn(T) -> K` | `Option<T>` | キーが最小の要素（等しいときは先頭に近いほう。空なら `None`） |
| `xs.max_by_key(f)` | `fn(T) -> K` | `Option<T>` | キーが最大の要素（等しいときは末尾に近いほう。空なら `None`） |
| `xs.sorted_by(f)` | `fn(T, T) -> Ordering` | `list<T>` | `f(a, b)` が `Less` なら `a` を前に置いて並べた列（安定。`Equal` の要素は元の順） |
| `xs.min_by(f)` | `fn(T, T) -> Ordering` | `Option<T>` | `f` で比べて最小の要素（等しいときは先頭に近いほう。空なら `None`） |
| `xs.max_by(f)` | `fn(T, T) -> Ordering` | `Option<T>` | `f` で比べて最大の要素（等しいときは末尾に近いほう。空なら `None`） |
| `xs.reduce(f)` | `fn(T, T) -> T` | `Option<T>` | 先頭の要素から始めて、`f(途中の値, 要素)` を 2 つ目の要素から順に適用した値の `Some`（空なら `None`） |
| `xs.scan(init, f)` | `fn(A, T) -> A` | `list<A>` | `init` から始めて、要素ごとに `f(途中の値, 要素)` を適用した途中の値の列（長さは元と同じ。`init` は含めない。`[1, 2, 3].scan(0, \|a, x\| a + x)` は `[1, 3, 6]`） |
| `xs.position(f)` | `fn(T) -> bool` | `Option<int>` | `f` が真の最初の要素の添字（見つかったら、残りを調べない） |
| `xs.partition(f)` | `fn(T) -> bool` | `(list<T>, list<T>)` | `f` が真の要素の列と、偽の要素の列（どちらも元の順） |
| `xs.flat_map(f)` | `fn(T) -> list<U>` | `list<U>` | 各要素に `f` を適用した列を、順につないだ列 |
| `xs.filter_map(f)` | `fn(T) -> Option<U>` | `list<U>` | `f` が `Some(y)` を返した要素の `y` の列 |
| `xs.take_while(f)` | `fn(T) -> bool` | `list<T>` | 先頭から、`f` が真のあいだの要素の列（偽になったら、残りを調べない） |
| `xs.skip_while(f)` | `fn(T) -> bool` | `list<T>` | 先頭から `f` が真のあいだの要素を除いた残り（偽になったあとの要素には `f` を呼ばない） |
| `xs.group_by(f)` | `fn(T) -> K` | `map<K, list<T>>` | `f` が返すキーごとの要素の列（キーは最初に現れた順、列の中は元の順）。`K` は `Key` を満たす型 |

- **連鎖の評価の順**：`map`・`filter`・`flat_map`・`filter_map`・`take_while`・`skip_while` を続けた連鎖（`xs.map(f).filter(g).fold(0, h)` など）で、段をまたいだ関数の呼ばれる順は**未規定**である（要素ごとに全段を通すことがある）。1 つの段の中では、要素を先頭から順に受け取る。段をまたいだ順に結果が依存する書き方（実行時エラーのどれが先に報告されるか、乱数を引くコマンドの呼び出しの順など）は避ける。連鎖の途中の `list` は、観測できない。 <!-- rule: list.chain-order -->

### 関数を取らないメソッド

- **関数を取らないメソッド**：次のメソッドは、新しい値を返す（元の列は変えない）。 <!-- rule: list.non-fn-methods -->

| メソッド | 戻り値 | 意味 |
| --- | --- | --- |
| `xs.sorted()` | `list<T>` | 要素の昇順（安定）。`T` は `Ord` を満たす型 |
| `xs.reversed()` | `list<T>` | 逆順 |
| `xs.sum()` | `T` | 合計。`T` は `int`・`float`・`fixed`。空なら `0`・`0.0`・`0.0` |
| `xs.product()` | `T` | 積。`T` は `int`・`float`・`fixed`。空なら `1`・`1.0`・`1.0` |
| `xs.min()`・`xs.max()` | `Option<T>` | 最小・最大の要素（等しいときは、`min` は先頭に近いほう、`max` は末尾に近いほう。Rust と同じ。空なら `None`）。`T` は `Ord` を満たす型 |
| `xs.first()`・`xs.last()` | `Option<T>` | 先頭・末尾の要素（空なら `None`） |
| `xs.get(i)` | `Option<T>` | `i` 番目の要素（`i` が負か長さ以上なら `None`） |
| `xs.get(r)` | `Option<list<T>>` | 範囲 `r`（`a..b`・`a..=b`・`a..`・`..b`・`..`）の要素の `Some`。範囲が外れれば `None`（切り出し `xs[r]` のエラーの代わり。Rust と同じ） |
| `xs.enumerate()` | `list<(int, T)>` | 添字と要素の組の列 |
| `xs.zip(ys)` | `list<(T, U)>` | 同じ位置の要素の組の列（`ys` は `list<U>`。長さは短いほうに合わせる） |
| `ps.unzip()` | `(list<A>, list<B>)` | 組の列 `list<(A, B)>` を、1 つ目の列と 2 つ目の列に分ける。要素が 2 つの組の列だけ |
| `xs.take(n)` | `list<T>` | 先頭の `n` 個（`n` が長さ以上なら全体） |
| `xs.skip(n)` | `list<T>` | 先頭の `n` 個を除いた残り（`n` が長さ以上なら空） |
| `xs.chunks(n)` | `list<list<T>>` | 先頭から `n` 個ずつに分けた列（最後の 1 つは `n` 個より少ないことがある。空なら空） |
| `xs.windows(n)` | `list<list<T>>` | 長さ `n` の連続した部分の列（`n` が長さより大きければ空） |
| `xs.flatten()` | `list<T>` | `list<list<T>>` の中の列を順につないだ列。`list<Option<T>>` では `Some` の中身の列 |
| `xs.unique()` | `list<T>` | 重複を除いた列（同じ値は最初のものを残す）。`T` は `Key` を満たす型 |
| `xs.rotate_left(n)`・`xs.rotate_right(n)` | `list<T>` | 先頭の `n` 個を末尾へ・末尾の `n` 個を先頭へ回した列（Rust と違い、`reversed` と同じく新しい列を返す）。`n` が負か長さより大きければ `invalid_count` |
| `xs.concat()` | `list<T>`・`str` | `list<list<T>>` の中の列を順につないだ列（`flatten` と同じ）。`list<str>` では要素をつないだ `str`（`join("")` と同じ） |
| `xs.split_at(i)` | `(list<T>, list<T>)` | `i` 番目より前の要素の列と、残りの列。`i` が負か長さより大きければ `IndexOutOfRange` |
| `xs.binary_search(x)` | `Result<int, int>` | 昇順に並んだ列で、`x` と等しい要素の位置の `Ok`（複数あればどれか）、なければ並びを保って `x` を入れる位置の `Err`。`T` は `Ord` を満たす型。並んでいない列の結果は未規定（実行時エラーにはならない） |
| `xs.collect()` | `list<T>`・`map<K, V>`・`str` | `Iter` の `collect` と同じ（[6.6](../06-expressions/06-ranges.md)）。同じ列、位置の型が `map` なら組の列から作った `map`、`str` なら要素をつないだ `str`（`m.keys().collect()`・`s.split(",").collect()` のため） |

- `take`・`skip` の `n` が負、`rotate_left`・`rotate_right` の `n` が負か長さより大きい、`chunks`・`windows` の `n` が 0 以下なら、実行時エラー（`invalid_count`。引数 `method` はメソッドの名前、`value` は渡された数）。 <!-- rule: list.negative-count -->
- 要素の型がメソッドに合わない（`sum`・`product` に数でない列、`unzip` に要素が 2 つの組でない列、`flatten` に `list`・`Option` でない列、制約を満たさない型）ときは、`unsupported_element_type`（引数 `method`・`type`）。 <!-- rule: list.element-type-mismatch -->
- 文字列の列をつなぐのは、組み込みのメソッド `parts.join(", ")`（[6.1](../06-expressions/01-overview.md)）。`text` パッケージの `join` も残る（[packages/text.md](../../packages/text.md)）。 <!-- rule: list.join -->

### 受け手を書き換えるメソッド

次のメソッドは、受け手の `list` を書き換える（`&mut self`）。文としての書き方・受け手の条件・値を受ける位置に書いたときの診断は [5.3](../05-statements/03-assign.md) の「リストを更新するメソッド」。差し込んだ・足したあとの値の大きさは、`push` と同じに検査する（`ValueTooLarge`、合計メモリの上限）。

```yomi
fn demo() -> int {
    let mut xs = [3, 1, 2]
    xs.push(4)
    xs.insert(0, 9)
    xs.sort()
    let last = xs.pop()
    xs.retain(|x| x > 1)
    xs.len() + last.unwrap_or(0)
}
```

| メソッド | 戻り値 | 働き |
| --- | --- | --- |
| `xs.push(x)` | なし | 末尾に足す |
| `xs.insert(i, x)` | なし | `i` 番目に差し込み、元の `i` 番目以降を 1 つ後ろへずらす。`0 <= i <= len` で、`i == len` は `push` と同じ。範囲外は `IndexOutOfRange`。引数は `int` と要素の型（違うと `type_mismatch`） |
| `xs.remove(i)` | `T` | `i` 番目を取り除き、後ろを詰め、取り除いた要素を返す。範囲外は `IndexOutOfRange` |
| `xs.pop()` | `Option<T>` | 末尾を取り除き、`Some(要素)` を返す。空なら何もせず `None` |
| `xs.clear()` | なし | 空にする |
| `xs.shuffle()` | なし | 要素を、コアの乱数で並べ替える（Fisher–Yates：後ろの位置 `i` から順に、`random(0, i)` の位置と入れ替える） |
| `xs.extend(ys)` | なし | `ys`（同じ型の `list`）の要素を順に末尾に足す |
| `xs.retain(f)` | なし | `f: fn(T) -> bool` が真の要素だけを残す。要素を先頭から 1 回ずつ渡す |
| `xs.truncate(n)` | なし | 先頭の `n` 個だけを残す。`n` が長さ以上なら何もしない。負は `invalid_count` |
| `xs.swap(i, j)` | なし | `i` 番目と `j` 番目を入れ替える。範囲外は `IndexOutOfRange` |
| `xs.sort()` / `xs.sort_unstable()` | なし | 昇順に並べ替える（どちらも安定） |
| `xs.sort_by(f)` | なし | `f: fn(T, T) -> Ordering` の順に並べ替える |
| `xs.sort_by_key(f)` | なし | `f: fn(T) -> K` のキーの昇順に並べ替える |
| `xs.reverse()` | なし | 逆順にする |
| `xs.dedup()` | なし | 隣り合う同じ値を 1 つにする（`T` は `Eq`） |
| `xs.swap_remove(i)` | `T` | `i` 番目を取り除いて返し、末尾の要素をその位置へ移す。範囲外は `IndexOutOfRange` |
| `xs.drain(範囲)` | `list<T>` | 範囲の要素を取り除き、その列を返す。範囲は `a..b`・`a..=b` と、端を省いた `..`・`a..`・`..b`・`..=b`。端が長さより大きい・始まりが終わりより大きいときは `IndexOutOfRange` |
| `hs.join_next()` | `Option<Result<U, JoinError>>` | `list<Fiber<U>>` の流れのうち最初に終わったものを待ち、取り除いて結果を返す。空なら `None`。書ける位置は [11.4](../11-stops-fibers/04-fibers.md) |
| `xs.split_off(i)` | `list<T>` | `i` 番目から末尾までを取り除き、その列を返す。`i` が長さより大きければ `IndexOutOfRange` |

### 並べ替え

- **比べる関数**：`sorted_by`・`sort_by`・`min_by`・`max_by` の関数は、2 つの要素を受け取り、`Ordering`（[3.6](../03-items/06-traits.md)）を返す。降順は `|a, b| b.hp.cmp(a.hp)`、複数のキーは `|a, b| a.rank.cmp(b.rank).then(a.name.cmp(b.name))`（`cmp` は [6.1](../06-expressions/01-overview.md)、`then` は [3.6](../03-items/06-traits.md)）。比べ方に一貫性が無い関数（推移的でないなど）を渡したときの順は未規定（実行時エラーにはならない）。 <!-- rule: list.sort.compare-fn -->
- **旧い形**：`sorted_by`・`min_by`・`max_by` に引数 1 つの関数（キーを返す関数）を渡すと、`sorted_by_key`・`min_by_key`・`max_by_key` と同じに動き、警告（`deprecated_builtin`。引数 `name` は書いた名前、`new` は `*_by_key` の名前）を出す。引数の数は、ラムダ式は書いた引数の数、関数の値は型の引数の数で見る。このとき `max_by` の同値は、`max_by_key` と同じく末尾に近いほう。 <!-- rule: list.sort.legacy-key-fn -->
- **キーと要素の型**：`sorted_by_key`・`sort_by_key`・`min_by_key`・`max_by_key` のキー `K`（と、`sorted`・`sort`・`min`・`max` の要素 `T`）は、`Ord` を満たす型（[3.1](../03-items/01-functions.md) の制約）。`int`・`float`・`fixed` は数の大きさ、`str` は文字コード（Unicode スカラ値）の順、`bool` は `false` が先、タプルは要素を前から比べる。`Ord` を満たさない型（`list` など）は `unsupported_element_type`（引数 `method`・`type`）。`sum`・`product` は `int`・`float`・`fixed` の列だけ（ほかは同じ診断）。降順にするときは、比べる関数で逆に比べる（`xs.sorted_by(|a, b| b.hp.cmp(a.hp))`。キーが等しい要素は元の順のまま）か、`reversed` を続ける（`xs.sorted_by_key(f).reversed()`。キーが等しい要素の順も逆になる）。 <!-- rule: list.sort.key-type -->
- **新しい列とその場の並べ替え**：`sorted`・`sorted_by`・`sorted_by_key`・`reversed` は、新しい `list` を返し、元の列は変えない。その場で並べ替えるのは、受け手を書き換えるメソッド `sort`・`sort_unstable`・`sort_by`・`sort_by_key`・`reverse`・`dedup`（[受け手を書き換えるメソッド](#受け手を書き換えるメソッド)）。`sum`・`product` の途中の値が `int` の範囲を超えると `integer_overflow`、`float` が有限でなくなると `non_finite_float`、`fixed` の範囲を超えると `fixed_overflow`（実行時エラー。`+` と同じ）。キー関数は、要素ごとに先頭から 1 回ずつ呼ぶ（`min_by`・`max_by` も、すべての要素を呼ぶ）。 <!-- rule: list.sort.new-vs-in-place -->
- **値を受けた並べ替え**：`sort`・`sort_unstable`・`sort_by`・`sort_by_key`・`reverse`・`dedup` を、値を受ける位置に書くと（`let ys = xs.sort()`）、エラー `legacy_sort_value`（引数 `method` は書いた名前、`new` は値を返す版の名前。`dedup` は `dedup`）。`yomi fix` と LSP のクイックフィックスは、同じ名前に代入する `xs = xs.sort()` を `xs.sort()` に、それ以外は名前を値を返す版に書き換える（`xs.sorted()`。`dedup` は直さない）。 <!-- rule: list.sort.on-value -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`deprecated_builtin`](../13-diagnostics/07-codes-modules.md) | 警告 | 警告 |
| [`fixed_overflow`](../13-diagnostics/08-runtime-codes.md) | エラー | `fixed` の演算の結果が `fixed` の範囲に収まらない |
| [`integer_overflow`](../13-diagnostics/08-runtime-codes.md) | エラー | 整数がオーバーフローした |
| [`invalid_count`](../13-diagnostics/08-runtime-codes.md) | エラー | メソッドに、使えない数を渡した |
| [`legacy_sort_value`](../13-diagnostics/05-codes.md) | エラー | その場で並べ替える `sort` などの値を受けた（値を返す版は `new`） |
| [`non_finite_float`](../13-diagnostics/08-runtime-codes.md) | エラー | `float` の演算の結果が `NaN` か `±∞` になった |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unknown_method`](../13-diagnostics/06-codes-types-exprs.md) | エラー | その型に無いメソッド |
| [`unsupported_element_type`](../13-diagnostics/05-codes.md) | エラー | 要素の型（キーを返す関数では、キーの型）がメソッドに合わない |

### Rust との違い

- `rotate_left`・`rotate_right` などは新しい列を返す。`sorted`・`reversed` のように値を返す版がある。
- `sort_unstable` も安定に並べる。`unwrap`・`expect` はない（付録 A）。
