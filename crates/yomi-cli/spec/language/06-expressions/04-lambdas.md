## 6.4 関数の値とラムダ式

`fn` の名前は、`(` を付けずに書くと関数の値になる。ラムダ式（`|x| 式`）は、その場で関数の値を作る（Rust のクロージャと同じ書き方）。関数の値は引数で渡して `list` のメソッドなどに使える。セーブには、コードでなく名前（ラムダ式は書いた位置）と捕まえた値で入る。

```yomi
fn total_price(prices: list<int>, rate: int) -> int {
    let discounted = prices.map(|p| p * (100 - rate) / 100)
    let cheap = discounted.filter(|p| p < 50)
    let add = |a: int, b: int| -> int { a + b }
    cheap.fold(0, add)
}
```

### 関数の値

- **関数の値**：`fn` の名前を、`(` を付けずに書くと、その `fn` を指す関数の値になる（`apply(double, 3)`。ほかのモジュールの `fn` は `モジュール名::名前`）。型は `fn(引数の型, …) -> 戻り値の型`。既定値と名前つきの引数は、関数の値を通しては使えない（すべての引数を、順に渡す）。戻り値のない `fn` も値にでき、型は `fn(引数の型, …)`（`-> ()`）。書き換える引数を持つ `fn` も値にでき、型はその位置に `&mut` を付けた関数の型になる（下の「書き換える引数を持つ関数の値」）。 <!-- rule: fn-ref.name -->

### ラムダ式

- **ラムダ式**：`|x, y| 式`（引数なしは `|| 式`）は、本体の式の値を返す関数の値である。本体には、ブロックも書ける（下の「ラムダ式のブロック」）。引数の型は、注釈（`|x: int| x * 2`）か、渡す先の型（関数の型の変数・引数、[6.1](01-overview.md) のメソッドの引数）から決まる。決まらないときは、`cannot_infer_type`。本体の型が、渡す先の戻り値の型と違えば、`type_mismatch`。引数の数が違えば、`arg_count`。 <!-- rule: lambda.form -->
- **戻り値の型**：`|x: int| -> int { x * 2 }` と、引数の後ろに `-> 型` を書ける（Rust と同じ）。書くときは、本体をブロックにする（`|x| -> int x` は `unexpected_token`）。本体の型は、書いた型でなければならず（`type_mismatch`）、渡す先の戻り値の型とも同じでなければならない（違えば `type_mismatch`）。 <!-- rule: lambda.return-type -->
- **捕捉**：ラムダ式の本体は、外側のローカル変数（ラベルの `let`・引数、`fn` の引数とローカル変数、外側のラムダ式の引数）を使える。使った変数の値は、ラムダ式を評価したときに**写す**（値渡し）。そのあと外側の変数を変えても、関数の値は変わらない。本体から外側の変数へは書けない（値のブロックで代入すると `assign_in_lambda`。[6.1](01-overview.md)）。モジュール変数とホスト宣言の変数は、`fn` と同じく、呼ばれたときの値を読む。自分自身を名前で呼ぶことはできない（再帰には、`fn` を使う）。 <!-- rule: lambda.capture -->
- **ラムダ式のブロック**：`|x| { let y = x + 1; y * 2 }`（1 行。項目を `;` で区切る）、`|x| {` で行を終えて、次の行から `}` までを本体にする複数行。中身の規則は値のブロック（[6.1](01-overview.md)）と同じで、最後の式がラムダ式の値になる（最後が式でなければ `value_block_without_value`）。ただし、戻り値の型が `()` のとき（渡す先の戻り値の型が `()`、または決まっておらず本体から決まるとき）は、最後の式を省け、値は `()` になる。ブロックの `let` で宣言した変数と書き換える引数には代入できる（ほかの引数と捕捉した変数は `assign_in_lambda`）。ブロックの引数（`x =>`）は書けない（`unexpected_token`）。
  - ブロックの中の `return 式` は、ラムダ式から返る（外側の `fn`・ラベルからは返らない）。値の型は、渡す先の戻り値の型か、決まっていなければ本体の最後の式の型と同じでなければならない（`type_mismatch`）。 <!-- rule: lambda.return -->
  - `break`・`continue` は、ブロックの中のループにだけ効く。ラムダ式の外のループには届かない（`outside_loop`）。 <!-- rule: lambda.break-continue -->
- **ラムダ式の `?`**：ラムダ式の本体（ブロックでも、ブロックでない式でも）には `?`（[6.1](01-overview.md)）を書け、`None`・`Err(e)` をラムダ式から返す（外側の `fn`・ラベルからは返らない。Rust のクロージャと同じ）。戻り値の型（`-> 型`、渡す先の戻り値の型、決まっていなければ本体の型）が、`Option` の `?` では `Option`、`Result` の `?` では同じ `E` の `Result` でなければならない（違えば `question_return_type`。引数 `name` は `<lambda>`）。`Result` の `?` のエラーの型は、戻り値の型が決まっていれば `From` で変える（[12.6](../12-builtins/06-option-result.md)）。本体から決めるときは変換せず、違えば `question_no_from`。
  - 標準書式は、複数行のブロックの中を 1 段下げて整える（1 行のブロックは 1 行のまま）。 <!-- rule: lambda.fmt -->
- **ラムダ式の本体の制限**：本体は `fn` の本体と同じく、停止しない（停止点・`call`・コマンドの文を書けない）。本体の中の実行時エラーは、`<lambda>` という名前の `fn` の中のものとして報告する。 <!-- rule: lambda.no-stop -->

### 書き換える引数を持つ関数の値

```yomi
struct Pen {
    x: int,
    y: int,
}

fn twice(p: &mut Pen, step: fn(&mut Pen)) {
    step(&mut p)
    step(&mut p)
}

fn walk() -> int {
    let mut pen = Pen { x: 0, y: 0 }
    twice(&mut pen, |q: &mut Pen| {
        q.x += 3
    })
    let right = |q: &mut Pen| {
        q.y += 1
    }
    right(&mut pen)
    pen.x + pen.y
}
```

- **型**：関数の型の引数に `&mut` を付けると、その引数は書き換える引数になる（`fn(&mut Pen)`・`fn(&mut Pen, int) -> bool`。[3.1](../03-items/01-functions.md) の「書き換える引数」）。`&mut` は、関数の型の引数の型の前にだけ書ける（`fn(list<&mut Pen>)`・`fn() -> &mut Pen` は `unexpected_token`）。`fn(&mut Pen)` と `fn(Pen)` は違う型で、互いに渡せない（`type_mismatch`）。 <!-- rule: fn-mut.type -->
- **値**：書き換える引数を持つ `fn` と `&mut self` のメソッドの値（[3.7](../03-items/07-impl.md)）は、その位置に `&mut` を付けた型になる（`fn damage(h: &mut Hero, n: int)` の値は `fn(&mut Hero, int)`）。ラムダ式は、注釈（`|q: &mut Pen| …`）か、渡す先の関数の型から、書き換える引数を持つ。注釈と渡す先の型で `&mut` の有無が違えば `type_mismatch`。 <!-- rule: fn-mut.values -->
- **呼び出し**：書き換える引数の位置には、`&mut 場所` を渡す（`step(&mut pen)`）。渡さないと `mut_ref_required`、書き換える引数でない位置に `&mut` を書くと `unexpected_mut_ref`。渡せる場所・排他（`mut_ref_conflict`）・意味は、`fn` の書き換える引数と同じ（[3.1](../03-items/01-functions.md)）。本体の中の書き込みは、そのまま呼び出し元の場所に入る。 <!-- rule: fn-mut.call -->
- **本体**：ラムダ式の本体（関数のブロックを含む）は、書き換える引数に代入・更新でき、`&mut self` のメソッドを呼べる（`assign_in_lambda` にならない）。そのほかの引数と捕捉した変数は、これまでどおり書き換えられない（`assign_in_lambda`）。内側のラムダ式が書き換える引数を捕捉すると、値を写す（「捕捉」）。 <!-- rule: fn-mut.body -->
- **関数のブロック**：最初の引数が書き換える引数の関数の型に渡す関数のブロックは、受け手のあるブロックになる（[8.1](../08-block-args.md) の「受け手のあるブロック」）。 <!-- rule: fn-mut.block -->

### 呼び出しとセーブ

- **呼び出し**：関数の型の変数は、`名前(式, …)` で呼べる。同じモジュールに同じ名前の `fn` があれば、`fn` を呼ぶ（[12.8](../12-builtins/08-functions.md)）。関数の型の値になる式のあとに `(式, …)` を書くと、その関数を呼ぶ（`fs[0](1)`・`(f)(1)`・`make()(2)`。結合は、呼び出し・フィールド・添字と同じ後置）。`x.f(…)` はメソッド（とメソッド形式の呼び出し。[6.3](03-calls.md)）として読むので、フィールドの関数を呼ぶときは `(x.f)(…)` と書く。関数の型でない値を呼ぶと `not_callable`（引数 `type`）。引数の検査は関数の型の変数と同じで、既定値と名前つきの引数は使えない。呼び出しの深さ・仕事の量・合計メモリの上限は、`fn` と同じに数える。 <!-- rule: fn-ref.call -->

- **セーブとの関係**：関数の値は、名前のある `fn` なら、どの変数にも置ける。ラムダ式は、ラベルのローカル変数にだけ置ける。モジュールの変数に置ける値の表は [3.3](../03-items/03-module-variables.md)。この項の「関数の型を含む型」は、`list`・`map`・`Option` などの中と型引数に加えて、`struct` のフィールドと `enum` のバリアントの引数の型（型引数を入れたもの）に関数の型を含む型も指す（`struct Button<M> { on: fn() -> M }` の `Button<Msg>`）。`struct` のフィールドと `enum` の引数には、関数の型を書ける（`struct Slider<M> { on: fn(float) -> M }`）。REPL の最上位の `let` には、関数の型・反復子（`Iter<T>`。[6.6](06-ranges.md)）・流れとチャネルの手札（[11.4](../11-stops-fibers/04-fibers.md)）を含む型の値を置けない（`fn_not_saveable`。`what` は `repl`。[host/07-repl/](../../host/07-repl/README.md)）。ラベルのローカル変数（`let`・引数・`for` の変数・`match` の束縛）には、関数の値も反復子も手札も置け、停止点（`choice`・停止型のコマンド）・`call` をまたいで使える。セーブには、関数の値を、`fn` の名前、またはラムダを書いた位置と捕まえた値で入れ、ロードで今の台本から探す（コードは入れない。ラムダの本体を書き換えると見つからず、位置を失う。[host の 4.6](../../host/04-save/06-load.md) の「位置を失ったとき」）。手札は、流れ・チャネルの番号で入れる。反復子と、反復子を捕まえたラムダの値は入れず、ロードで、前の反復子を持たない停止点から入力を再生して作り直す（[host の 4.3](../../host/04-save/03-body.md)・[4.6](../../host/04-save/06-load.md)）。関数の型のローカル変数は、変数の一覧（[host/01-execution/](../../host/01-execution/README.md)）に出さない。 <!-- rule: fn-ref.save -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](../13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`assign_in_lambda`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ラムダ式の値のブロックで、引数（書き換える引数を除く）か捕捉した変数に代入・更新した |
| [`cannot_infer_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`fn_not_saveable`](../13-diagnostics/05-codes.md) | エラー | モジュールの変数・REPL の `let` に置けない値（ラムダ式・反復子など。[3.3](../03-items/03-module-variables.md) の「置ける値」） |
| [`mut_ref_conflict`](../13-diagnostics/05-codes.md) | エラー | 1 つの呼び出しで、重なる場所を `&mut` で 2 回渡した（`name` は場所の始まりの変数） |
| [`mut_ref_required`](../13-diagnostics/05-codes.md) | エラー | 書き換える引数（`&mut`）に、`&mut` を付けずに渡した（`name` は呼び出し先、`arg` は引数の名前か、名前がなければ 1 から数えた位置） |
| [`not_callable`](../13-diagnostics/05-codes.md) | エラー | 関数の型でない式の値を `(…)` で呼んだ |
| [`outside_loop`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ループ（`while`・`for`・`loop`）の外の `break` / `continue` |
| [`question_no_from`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `Result` の `?` のエラーの型を、戻り値のエラーの型に `From` で変えられない |
| [`question_return_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `?` を、戻り値の型が合わない `fn`・ラムダ式・ラベルの中に書いた（`Option` の `?` は戻り値が `Option`、`Result` の `?` は戻り値が `Result` のもの） |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unexpected_mut_ref`](../13-diagnostics/05-codes.md) | エラー | 書き換える引数でない引数に、`&mut` を付けて渡した |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`value_block_without_value`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 値のブロックの最後が式でも抜ける文でもない、または `if`・`match` の式のすべての分岐が抜ける |

### Rust との違い

- ラムダ式は、使った外側の変数の値を、評価したときに写す（Rust の `move` クロージャに近い）。捕捉した変数への代入はできない（`assign_in_lambda`）。
- 書き換える引数を持つ関数の型 `fn(&mut T)` は、Rust の `impl FnMut(&mut T)`・`fn(&mut T)` に当たる。呼ぶ側は `f(&mut x)` と書く（Rust と同じ）。生存期間は書かない。
- 関数の値は、セーブに名前と捕まえた値で入り、ロードで今の台本から探す。ラムダ式は、モジュールの変数に置けない（[3.3](../03-items/03-module-variables.md) の「置ける値」）。
