## 12.6 `Option` と `Result`

`Option<T>`（`Some(x)` か `None`）と `Result<T, E>`（`Ok(x)` か `Err(e)`）は、値がないこと・失敗を型で表す。メソッドと `?` は Rust と同じだが、`unwrap`・`expect` は持たない（[付録 A](../appendix-omitted.md)）。

```yomi
fn check_level(n: int) -> Result<int, str> {
    if n < 1 { Err("1 以上にする") } else { Ok(n) }
}

fn level_of(s: str) -> Option<int> {
    let n: int = s.parse().ok()?
    check_level(n).ok()
}

fn level_or_one(s: str) -> int {
    level_of(s).unwrap_or(1)
}
```

### Option のメソッドと `?`

`Option<T>` には、次のメソッドを足す（式の中で使える）。

| メソッド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `o.is_some()` / `o.is_none()` | なし | `bool` | 値があるか／ないか |
| `o.unwrap_or(d)` | `T` | `T` | 値があればその値、なければ `d`。`d` は、`o` の値の有無にかかわらず評価する |
| `o.or(p)` | `Option<T>` | `Option<T>` | 値があれば `o`、なければ `p`。`p` は、同じく先に評価する |
| `o.map(f)` | `fn(T) -> U` | `Option<U>` | 値があれば `Some(f(値))`、なければ `None` |
| `o.and_then(f)` | `fn(T) -> Option<U>` | `Option<U>` | 値があれば `f(値)`、なければ `None` |
| `o.filter(f)` | `fn(T) -> bool` | `Option<T>` | 値があって `f(値)` が真なら `o`、そうでなければ `None` |
| `o.ok_or(e)` | `E` | `Result<T, E>` | 値があれば `Ok(値)`、なければ `Err(e)`。`e` は、先に評価する |
| `o.unwrap_or_else(f)` | `fn() -> T` | `T` | 値があればその値、なければ `f()` |
| `o.unwrap_or_default()` | なし | `T` | 値があればその値、なければ `T` の既定の値（組み込みのトレイト `Default`。[3.6](../03-items/06-traits.md)）。`T` が `Default` を満たさなければ `constraint_not_met` |
| `o.or_else(f)` | `fn() -> Option<T>` | `Option<T>` | 値があれば `o`、なければ `f()` |
| `o.map_or(d, f)` | `U`, `fn(T) -> U` | `U` | 値があれば `f(値)`、なければ `d`。`d` は、先に評価する |
| `o.is_some_and(f)` | `fn(T) -> bool` | `bool` | 値があって `f(値)` が真なら `true`、そうでなければ `false` |
| `o.zip(p)` | `Option<U>` | `Option<(T, U)>` | 両方に値があれば `Some((値, 値))`、そうでなければ `None` |
| `o.xor(p)` | `Option<T>` | `Option<T>` | ちょうど一方にだけ値があれば、その `Option`。そうでなければ `None` |
| `o.take()` | なし | `Option<T>` | `o` の値を返し、`o` を `None` にする（書き換える受け手。下） |
| `o.replace(x)` | `T` | `Option<T>` | `o` の値を返し、`o` を `Some(x)` にする（書き換える受け手。下） |

- `f` は、関数の値の規則に従う（[6.4](../06-expressions/04-lambdas.md)。ラムダ式・`fn` の名前・関数の型の変数）。`f` を呼ぶのは、必要なときだけ（`unwrap_or_else`・`or_else` は値がないとき、ほかは値があるとき）で、1 回。 <!-- rule: option.fn-args -->
- 型の誤りは、`type_mismatch`（`unwrap_or`・`or` の引数と `map_or` の `d` の型、`f` の型）。ほかのメソッドの名前は、`unknown_method`。 <!-- rule: option.type-errors -->
- `take`・`replace` は、受け手を書き換える組み込みのメソッド（`&mut self`）で、受け手は代入できる場所（変数・フィールド・添字）。場所でない受け手（`f().take()`）は `unknown_method`。`replace` の `x` を先に評価し、場所の添字は 1 回だけ評価する。文として書くときは `@slot.item.take()`（[2.2](../02-lines.md#22-コマンド行)。`list` の `push` などと違い、行頭の `場所.take()` は文の行にならない。`str` の `replace`・`list` の `take` と見分けられないため）。 <!-- rule: option.take-replace -->

**`?`**：`e?` は、`e` が `Option<T>` のとき、`Some(v)` なら `v`（型は `T`）、`None` なら、囲んでいる `fn` から `None` を返す。`match e { Some(v) => v, None => return None }` と同じ意味で、`None` のとき、式の残りは評価しない。

- 使えるのは、**戻り値の型が `Option<U>`（`U` は何でもよい）の `fn` の本体**と、**戻り値の型が `Option<U>` のラベル**（[language の 10.1](../10-labels.md#101-ラベル)）の中だけ。戻り値の型が `Option`・`Result` でないラベルの中・`save var` などの初期値は、使えない（`question_outside_fn`）。ラムダ式の本体の中では、ラムダ式から返る（[6.4](../06-expressions/04-lambdas.md) の「ラムダ式の `?`」）。囲んでいる `fn`・ラベルの戻り値が `Option` でなければ、`question_return_type`（引数 `name` は `fn`・ラベルの名前）。ラベルでは、`None` のとき、`return None` と同じくラベルから戻る。 <!-- rule: option.question.where -->
- 停止型のコマンドの戻り値にも付けられる（`let h = @store::get(HEROES, id)?`・文の `@store::delete(HEROES, id)?`。[language の 2.3](../02-lines.md#23-コマンドの戻り値を受ける)）。 <!-- rule: option.question.stop-command -->
- `e` が `Option` でなければ、`type_mismatch`。 <!-- rule: option.question.type -->
- 結合は、呼び出し・フィールド・添字と同じ（`xs.find(f)?.name`、`m.get(k)?`）。 <!-- rule: option.question.binding -->
- 戻り値の型のないラベルの中では、`let` の `else`（[5.1](../05-statements/01-overview.md)）か、`match` で受ける。 <!-- rule: option.question.in-label -->

### Result と `?`

`Result<T, E>` は、成功の値 `Ok(x)`（型 `T`）か、失敗の値 `Err(e)`（型 `E`）を持つ。`T`・`E` は何の型でもよい（`str`・利用者の `enum` など）。

- **作り方**：`Ok(式)`・`Err(式)`。組み込み関数（[12.8](08-functions.md)）と同じに、名前の直後に `(` を書く。もう一方の型は、`None` と同じに、位置の型（変数の型注釈・代入先・引数・戻り値・`==` の反対側など）から決まる。決まらなければ `cannot_infer_type`。`Ok`・`Err`・`Result` は予約語ではない（[1.5](../01-lexical.md#15-予約語と名前の種類)）。 <!-- rule: result.construct -->
- **取り出し**：`match`・`if let`・`let … else` のパターン `Ok(p)`・`Err(p)`（[7.1](../07-patterns.md)）。 <!-- rule: result.take-out -->
- **メソッド**（式の中で使える）： <!-- rule: result.methods -->

| メソッド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `r.is_ok()` / `r.is_err()` | なし | `bool` | 成功か／失敗か |
| `r.unwrap_or(d)` | `T` | `T` | 成功ならその値、失敗なら `d`。`d` は先に評価する |
| `r.map(f)` | `fn(T) -> U` | `Result<U, E>` | 成功なら `Ok(f(値))`、失敗ならそのまま |
| `r.map_err(f)` | `fn(E) -> F` | `Result<T, F>` | 失敗なら `Err(f(値))`、成功ならそのまま |
| `r.and_then(f)` | `fn(T) -> Result<U, E>` | `Result<U, E>` | 成功なら `f(値)`、失敗ならそのまま |
| `r.ok()` | なし | `Option<T>` | 成功なら `Some(値)`、失敗なら `None` |
| `r.err()` | なし | `Option<E>` | 失敗なら `Some(値)`、成功なら `None` |
| `r.unwrap_or_else(f)` | `fn(E) -> T` | `T` | 成功ならその値、失敗なら `f(失敗の値)` |
| `r.unwrap_or_default()` | なし | `T` | 成功ならその値、失敗なら `T` の既定の値（`o.unwrap_or_default()` と同じ） |
| `r.is_ok_and(f)` | `fn(T) -> bool` | `bool` | 成功で `f(値)` が真なら `true`、そうでなければ `false` |

- `f` は、関数の値の規則に従い（[6.4](../06-expressions/04-lambdas.md)）、呼ぶのは必要なときだけで 1 回。型の誤りは `type_mismatch`、ほかのメソッドの名前は `unknown_method`。 <!-- rule: result.fn-args -->
- `and_then` に渡すラムダ式（関数のブロックを含む）の値の `Ok(x)` は、エラーの型を `r` の `E` とする（`r.and_then(|v| Ok(v + 1))`）。`if`・`match` の分岐の値も同じで、ほかの分岐の `Err(e)` の型は `Ok(x)` のある分岐から決まる。`Ok(x)` の分岐がなく `Err(e)` だけのときは `U` が決まらず、`cannot_infer_type`（ラムダ式に戻り値の型を書く）。 <!-- rule: result.and-then-error-type -->
- **`?`**：`e?` は、`e` が `Result<T, E>` のとき、`Ok(v)` なら `v`（型は `T`）、`Err(x)` なら、囲んでいる `fn` から `Err(x)` を返す。使えるのは、戻り値の型が `Result<U, F>` の `fn`・ラベルの本体の中だけ（場所の規則は `Option` の `?` と同じ。`question_outside_fn`）。`F` が `E` と違えば、`Err(x)` は `F::from(x)`（`impl From<E> for F` の `from`。[12.9](09-traits.md)）にして返す。`impl From<E> for F` がない（または、その `impl` が型引数を持つ）と `question_no_from`（引数 `from` は `E`、`to` は `F`）。戻り値の型を本体から決めるラムダ式（[6.4](../06-expressions/04-lambdas.md)）の `?` は変換せず、`E` が違えば `question_no_from`。`Option` に `?` を使えるのは戻り値が `Option` の `fn`、`Result` に使えるのは戻り値が `Result` の `fn` で、取り違えると `question_return_type`（`Option` と `Result` は、`?` で相互に変換しない。`ok()`・`ok_or(e)` で変える）。 <!-- rule: result.question -->
- `${}` の文字列は `Ok(x)`・`Err(e)`。`==`・`!=` は、`T` と `E` が比べられるとき。`map` のキーには、`Option` と同じ規則で使える。 <!-- rule: result.to-string-and-compare -->
- セーブ・永続データに入れられる（`T`・`E` が入れられる型のとき。[host/04-save/](../../host/04-save/README.md)）。 <!-- rule: result.save -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`cannot_infer_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`constraint_not_met`](../13-diagnostics/05-codes.md) | エラー | 型引数に入る型が、制約（`Eq`・`Ord`・`Key`・トレイト）を満たさない |
| [`question_no_from`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `Result` の `?` のエラーの型を、戻り値のエラーの型に `From` で変えられない |
| [`question_outside_fn`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `?` を、`Option`・`Result` を返す `fn`・ラベルの本体の外（戻り値の型のないラベル・初期値）に書いた |
| [`question_return_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `?` を、戻り値の型が合わない `fn`・ラムダ式・ラベルの中に書いた（`Option` の `?` は戻り値が `Option`、`Result` の `?` は戻り値が `Result` のもの） |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unknown_method`](../13-diagnostics/06-codes-types-exprs.md) | エラー | その型に無いメソッド |

### Rust との違い

- `unwrap()`・`expect(msg)` はない（`let … else`・`if let`・`match`・`?`・`unwrap_or` を使う。付録 A）。
