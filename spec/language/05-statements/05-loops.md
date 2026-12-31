## 5.5 ループ

ループは `for`・`while`・`loop` の 3 つ。`for` は `list`・`map`・範囲・反復子の要素を順に受け取る。`break`・`continue` と、ループのラベル（`'名前:`）で抜け方を選べる。Rust と同じ書き方である。

```yomi
save var gold: int = 0

label pick_up(chests: list<list<int>>) {
    'outer: for row in chests {
        for coins in row {
            if coins < 0 {
                break 'outer
            }
            gold += coins
        }
    }
    let mut tries = 0
    while tries < 3 {
        tries += 1
    }
    return
}
```

### `for`

- `for x in 式 { … }` は、`list<T>` の要素を、先頭から順に `x`（`T` 型）に入れて、本体を繰り返す。回すのは、ループを始めたときの**コピー**で、本体で元のリストを変えても、回数と要素は変わらない。`x` は本体の中のローカル変数で、本体の外からは見えない。式が `list`・`map`・`Range`・`Iter<T>`（[6.6](../06-expressions/06-ranges.md)）でなければ、`type_mismatch`。`map<K, V>` は、挿入順に `(K, V)` の組を回す（`m.entries()` と同じ組を、ループを始めたときに作る。Rust と同じく `for (k, v) in m`・`for (k, v) in &m` と書ける。[3.1](../03-items/01-functions.md) の「読むだけの参照の形」）。`break`・`continue`・`return` は、`while` と同じ。ループの途中でもセーブ・ロードでき、続きから回る（[host の 4.6](../../host/04-save/06-load.md)）。 <!-- rule: for.list -->
- ループの変数の位置（変数 1 つの `x`、2 つの `i, x` の `x`、`k, v` の `v`）には、タプルのパターン（[7.1](../07-patterns.md) の `tuple_pat`）を書ける。`for (a, b) in ps` は、要素 `(A, B)` を `a`・`b` に分けて回す（`for i, (a, b) in ps`・`for k, (a, b) in m` も同じ）。添字 `i`・キー `k` の位置には書けない（`unexpected_token`）。かっこなしの `for k, v in m` は、`map` のキーと値の 2 変数で、タプルの分解ではない（`for (k, v) in m` と同じに回る）。 <!-- rule: for.tuple-pattern -->
- `for i, x in 式 { … }` は、`list<T>` を、添字 `i`（`int`。0 から）と要素 `x`（`T`）で回す。`for k, v in 式 { … }` は、`map<K, V>` を、挿入順に、キー `k`（`K`）と値 `v`（`V`）で回す。どちらも、回すのはループを始めたときのコピーで、変数 1 つの `for` と同じ規則に従う（本体での変更は反復に影響しない、セーブ・ロードできる）。2 つの名前が同じなら、`duplicate_name`。`list`・`map` 以外なら、`type_mismatch`。 <!-- rule: for.index -->
- ループの変数（`for` と `each`。変数 1 つでも 2 つでも）の名前 `_` は、**捨てる名前**で、値を受け取らない。何度書いてもよく（`for _, _ in m`）、本体からは参照できない（`unknown_name`）。キーだけを回すときは `for k, _ in m`、値だけなら `for _, v in m` と書く（`m.keys()` と違い、一覧を作らない）。 <!-- rule: for.discard -->
- **書き換えて回す**：`for x in &mut 場所` は、写しではなく場所そのものを回し、`x` への書き込みは元の要素に入る。`list<T>` は `for x in &mut xs`・`for i, x in &mut xs`、`map<K, V>` は `for (k, v) in &mut m`・`for k, v in &mut m`（キーは読むだけ）。要素のタプルは分解できる（`for (a, b) in &mut ps`）。ほかの型は `type_mismatch`。本体では止まれず、回している場所をほかの名前から書き換えられない（[5.4](04-conditions.md) の「先頭の `&mut 場所`」）。 <!-- rule: for.mut -->
- 範囲（`for i in a..b`）と反復子（`for x in xs.iter().filter(f)`）を回す規則は [6.6](../06-expressions/06-ranges.md)。 <!-- rule: for.range-and-iter -->
- `for i in range(a, b) { … }`（変数 1 つ。`range` は非推奨。[12.8](../12-builtins/08-functions.md)）は、列を作らずに、`a` から `b - 1` までの整数を順に `i` に入れる。`a`・`b` は、ループを始める前に 1 度だけ、書いた順に評価する。列を作らないので、列の大きさの検査（`max_value_bytes`）は行わない（繰り返しの回数は、仕事の量の上限 `max_cost_per_run` で抑えられる）。 <!-- rule: for.range-fn -->
- `式.each { x => … }` は、`for x in 式 { … }` と同じ（`for` の糖衣）。`式.each { k, v => … }` は、`for k, v in 式 { … }` と同じ。`{ x =>` で行を終え、本体を次の行から書く。本体には、`for` の本体と同じく、`choice` などの停止点を書ける（ラムダ式ではないので、[6.4](../06-expressions/04-lambdas.md) の制限を受けない）。`each` は、この位置でだけ意味を持つ語で、予約語ではない（[1.5](../01-lexical.md#15-予約語と名前の種類)）。 <!-- rule: for.each -->

### `while` と `loop`

- `while` は、条件を評価し、真のあいだ、本体を繰り返す。条件は、繰り返しのたびに評価する（最初から偽なら、本体は 1 度も実行しない）。本体の `let` は、1 回の繰り返しの中のローカル変数で、本体の外からは見えない。 <!-- rule: while.eval -->
- `loop { … }` は、本体を `break`（か `return`・`end`）で抜けるまで繰り返す。本体の `let` は、`while` と同じく 1 回の繰り返しの中のローカル変数。本体には停止点を書け、ループの途中でセーブ・ロードできる。値を受ける位置に書いた `loop` は式で、`break 値` で値を返す（[6.5](../06-expressions/05-control.md) の「式の loop」）。文の `loop`・`while`・`for` は値を持って抜けられない（`invalid_break_value`）。 <!-- rule: loop.repeat -->
- `break` は、一番内側のループを抜ける。`continue` は、一番内側のループの条件の評価（`for` では次の要素、`loop` では本体の先頭）へ戻る。`break` / `continue` は、`while`・`for`・`loop` の中だけで使える。ループの外ではエラー（`outside_loop`。引数 `what`）。 <!-- rule: loop.break-continue -->

### ループのラベル

- **ループのラベル**：`'名前:` を `while`・`for`・`loop` の前に付けると（`'outer: for x in xs {`）、`break '名前`・`continue '名前` で、そのループを抜ける・次の繰り返しへ進む（間のループもすべて抜ける）。台本の `label`（[10.1](../10-labels.md#101-ラベル)）とは別のもの。
  - ラベルの名前は、そのループの本体の中だけで見える。囲むループにない名前は、エラー（`unknown_loop_label`。引数 `name`、`suggestions`）。囲むループと同じ名前を付けると `duplicate_name`。ラムダ式・`fn` の本体からは、外のループのラベルを指せない（`unknown_loop_label`）。 <!-- rule: loop-label.scope -->
  - `each`（`for` の糖衣）にはラベルを付けられない（`unexpected_token`）。 <!-- rule: loop-label.not-on-each -->
- 1 回の `run` の仕事の量（命令と、大きさに応じた加算）には、上限がある（`while` の繰り返しも数える。[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）。終わらないループは、実行時エラー（`CostLimitExceeded`）で止まる。 <!-- rule: loop.work-limit -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`invalid_break_value`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 値を持って抜けられないループを `break 値` で抜けた、式の `loop` を値なしの `break` で抜けた、または式の `loop` を抜ける `break` がない |
| [`lost_update`](../13-diagnostics/05-codes.md) | 警告 | 場所から写した名前への、後で読まれない書き込み |
| [`mut_ref_conflict`](../13-diagnostics/05-codes.md) | エラー | 先頭の `&mut` の場所と重なる場所を、本体で書き換えた（`what` は `head`） |
| [`outside_loop`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ループ（`while`・`for`・`loop`）の外の `break` / `continue` |
| [`stop_in_mut_head`](../13-diagnostics/05-codes.md) | エラー | 先頭に `&mut 場所` を書いた文の本体で止まる |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`unknown_loop_label`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `break '名前`・`continue '名前` のラベルが、囲むループにない |
| [`unknown_name`](../13-diagnostics/05-codes.md) | エラー | 宣言されていない変数の名前 |

### Rust との違い

- `for i, x in xs`・`for k, v in m` のように、括弧なしで 2 つの名前を書ける（添字と要素・キーと値）。`for (k, v) in m` も書ける。
- 回すのはループを始めたときの写しで、本体で元の列を変えても回り方は変わらない（`&mut 場所` を回すときを除く）。
- `for x in &mut xs` の本体は、`*x += 1` ではなく `x += 1` と書く。
