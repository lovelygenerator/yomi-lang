## 6.5 制御の式

`if`・`match`・`loop`・ブロック（`{ … }`）は、値を返す式として書ける。Rust と同じく、ブロックの最後の式が値になり、`loop` は `break 値` で値を返す。

```yomi
fn rank(score: int) -> str {
    let grade = match score {
        90.. => "S",
        70..90 => "A",
        _ => "B",
    }
    let mut n = 0
    let doubled = loop {
        n += 1
        if n >= 3 { break n * 2 }
    }
    let note = if doubled > 4 { "多い" } else { "少ない" }
    "${grade} ${note}"
}
```

### 式の if と match

式の位置（`let`・代入の右辺、`return`、引数、リテラルの要素、ラムダ式の本体、`${}` など）に、`if` と `match` を書ける。行頭の `if`・`match` は、文である（[2.1](../02-lines.md#21-判定の順序) の③、[5.1](../05-statements/01-overview.md)、[7.1](../07-patterns.md)）。

```
let label = if hp <= 0 { "倒れた" } else { "元気" }
let speed = match dir {
    North | South => 1.0,
    Item(n, _) if n > 3 => {
        let base = to_float(n)
        base * 0.5
    }
    _ => 0.5,
}
let target = match find_target(foes) {
    Some(t) => t,
    None => return 0,
}
```

- 式の `if` は、`else` が必須（`else if` を続けられる）。`else` がなければ `if_without_else`。`if let パターン = 式 { … } else { … }` も、式に書ける（パターンは [7.1](../07-patterns.md)）。 <!-- rule: if-expr.else-required -->
- 分岐の中身は、**値のブロック** `{ 文 … 式 }`：0 個以上の文のあとに、値になる式か、抜ける文（下）を 1 つ書く。文の区切りは、改行か `;`。最後がどちらでもなければ、`value_block_without_value`。値のブロックの値は、最後の式の値。 <!-- rule: value-block.form -->
- **抜ける分岐**：分岐の最後と、式の `match` のアームの `=>` のあとに、式の代わりに**抜ける文**（`return`・`break`・`continue`・`end`、ラベルを移る文）を書ける。書ける場所と意味は、文として書くときと同じ（ループの外の `break` は `outside_loop`、`fn` の中の `end` は `not_allowed_in_fn` など）。抜ける分岐は値を持たず、型をそろえる検査に入らない。式の途中の値は捨てる。すべての分岐が抜けるときは、値がないので `value_block_without_value`（位置は `if`・`match`）。分岐でない式の位置（引数・演算の項・リテラルの要素など）には書けない（`unexpected_token`）。 <!-- rule: value-block.diverging-arm -->
- 値のブロックには、その場所に書ける文のうち、停止点にならない文を書ける。`choice`・停止型のコマンド・ラベルの `call` は書けない（`not_allowed_in_value_block`。引数 `what` は、`not_allowed_in_fn` と同じ名前）。`fn`・ラムダ式の中では、その規則（[6.4](04-lambdas.md)）も重ねてかかる。`return`・`break`・`continue`・`end`・`?` は、その場所で書けるなら書け、式の評価を抜ける。値のブロックの中の行は、[2.1](../02-lines.md#21-判定の順序) の分類をしない。値のブロックの `let` は、そのブロックの中だけで使える。 <!-- rule: value-block.statements -->
- 式の `match` のアームは、`パターン [if 条件] => 式` か `パターン [if 条件] => { 値のブロック }`（式の代わりに抜ける文も書ける）。アームの区切りは、改行か `,`。パターン・条件・網羅性は、文の `match` と同じ（[7.1](../07-patterns.md)）。 <!-- rule: match-expr.arm -->
- すべての分岐の値の型が、そろっていなければならない（`type_mismatch`）。`float` が求められる位置の整数リテラル（[4.1](../04-types/01-overview.md)）・空の `[]`・`None` の型は、式の置かれた位置と、ほかの分岐から決める。値が位置の型だけで型が決まる式（`None`・空の `[]`・型引数が引数で決まらない呼び出し（`rand::unit()`・`id(None)`）とバリアント（`Tree::Leaf`）など。[4.4](../04-types/04-generics.md) の「型引数」）の分岐は、書いた順によらず、ほかの分岐のあとに型を決め、ほかの分岐の型を位置の型にする（`if c { rand::unit() } else { 0.5fx }` の `rand::unit()` は `fixed`）。 <!-- rule: value-block.same-type -->
- 条件・対象の式の中には、struct のリテラルをそのまま書けない（[6.2](02-literals.md)。`( )` で囲む）。 <!-- rule: value-block.no-struct-literal-in-head -->
- 値のブロックの `{` は、[2.7](../02-lines.md#27-式の継続複数行の式) の括弧として数える。行をまたいで書けて、中の改行は文の区切りとして残る。 <!-- rule: value-block.bracket -->
- **1 行の値のブロック**（`{` と `}` が同じ行）に書ける文は、`let` と、最後の抜ける文だけ（`{ let n = 1; n + 1 }`・`{ return 0 }`）。ほかの文を書くときは、複数行にする。 <!-- rule: value-block.one-line -->
- **複数行の値のブロック**は、`{` で行を終える（`if 条件 {`・`} else {`・`パターン => {`）。閉じの `}` は行頭に書き、そのあとに `else …`・`,`・式の続きを書ける。中の各行は、ブロックの中と同じく文として読み、最後の項目（最も外側の段で始まる最後の行）を、値の式か抜ける文として読む。最後の項目がほかの文（代入など）なら `value_block_without_value`。最後の項目の行は、`let …;` を前に置いてもよい（1 行の値のブロックと同じ）。 <!-- rule: value-block.multi-line -->
- 式の `match` を複数行で書くときは、`match 式 {` で行を終え、アームを 1 行ずつ（`,` で区切って 1 行に並べてもよい）書く。 <!-- rule: match-expr.multi-line -->
- **ラムダ式の値のブロック**では、ラムダ式の引数（書き換える引数を除く）と、捕捉した変数（[6.4](04-lambdas.md)）に代入できない（`assign_in_lambda`。引数 `name`。メソッドの文・複合代入も同じ）。値のブロックの `let` で宣言した変数には代入できる。 <!-- rule: value-block.lambda -->
- REPL の入力（[host の 7.5](../../host/07-repl/05-multiline.md)）でも、台本のファイルと同じに、複数行の値のブロックを書ける。 <!-- rule: value-block.repl -->

### 式の loop

式の位置（式の `if`・`match` と同じ位置）に `loop` を書ける。`break 値` で抜けると、その値が式の値になる。行頭の `loop` は文である（[5.1](../05-statements/01-overview.md)）。

```
let first_free = loop {
    if slots[i] == "" { break i }
    i += 1
}
let hit = 'search: loop {
    for e in enemies {
        if e.hp > 0 { break 'search Some(e.name) }
    }
    break None
}
```

- 本体は `loop {` で行を終え、次の行から文を書く（1 行には書けない。`unexpected_token`）。ループのラベル（`'名前: loop {`）を付けられる。 <!-- rule: loop-expr.body-lines -->
- 本体は文のブロックで、値のブロックと同じく停止点を書けない（`not_allowed_in_value_block`）。最後の行は値にならない。 <!-- rule: loop-expr.no-stop -->
- 式の `loop` の値は、それを抜けた `break 値`（ラベルつきは `break 'ラベル 値`）の値。すべての `break 値` の型がそろわなければ `type_mismatch`（整数リテラル・`[]`・`None` の型は、置かれた位置とほかの `break 値` から決める）。 <!-- rule: loop-expr.value -->
- 次はエラー（`invalid_break_value`。引数 `reason`）：`while`・`for` を値を持って抜ける（`while`・`for`）、文の `loop` を値を持って抜ける（`stmt`）、式の `loop` を値なしの `break` で抜ける（`missing`）、式の `loop` に、それを抜ける `break` が 1 つもない（`none`）。 <!-- rule: loop-expr.invalid-break-value -->
- 整形は、式の `loop` を含む文を、書いたまま保つ。 <!-- rule: loop-expr.fmt -->

### ブロック式

式の位置に書いた `{` で始まるブロックは、値のブロックで、最後の行（1 行なら最後の項目）の式の値になる（Rust と同じ）。

```
let gold = {
    let base = level * 10
    base + bonus
}
let n = { let a = 2; a * 3 }
```

- 本体は、ラムダ式のブロックの本体（[6.4](04-lambdas.md)）と同じに読む：複数行なら `{` で行を終えて次の行から 1 行に 1 項目、1 行なら項目を `;` で区切る。最後の項目が式でなければ `value_block_without_value`、最後でない項目に式を書くと `unused_block_value`。停止点は書けない（`not_allowed_in_value_block`）。 <!-- rule: block-expr.body -->
- 式の位置は、`=`（比べる演算子でない）・`return`・`break` のあとに書いた `{` と、式の中（`(`・`,` のあとなど）の `{` 。`map {`・構造体のリテラル（`T {`）・ブロック引数（`f(…) {`・`f {`）は、`{` の前の字句で見分ける（[8.1](../08-block-args.md)）。行頭の `{` は文にならない。 <!-- rule: block-expr.position -->

### ラベルつきのブロック

`'名前: {` で始まるブロックは、式の位置に書く値のブロックで、中の `break '名前 値` でその値を持って抜ける（Rust と同じ）。最後の行が式なら、そこまで来たときの値になる。

```
let found = 'search: {
    for e in enemies {
        if e.hp == 0 {
            break 'search Some(e.name)
        }
    }
    None
}
```

- 本体は `'名前: {` で行を終え、次の行から文を書く（1 行には書けない）。最後の行（と、最後の `if`・`match` のすべての分岐の最後の行）は、`fn` の末尾の式（[3.1](../03-items/01-functions.md)）と同じに値になる。値を返さずに最後まで来たときと、値なしの `break '名前` で抜けたときの値は `()`。 <!-- rule: labeled-block.body-lines -->
- 本体の中から、ほかのブロックやループを抜けるのは `break 'ラベル` で書く。ラベルのない `break`・`continue` と、このブロックのラベルの `continue` を、ブロックの中（中のループの本体を除く）に書くと `unlabeled_break_in_block`（引数 `what` は `break`・`continue`）。 <!-- rule: labeled-block.break -->
- 停止点は書けない（式の `loop` と同じ）。値の型は、`break '名前 値` と最後の行の値でそろえる（`type_mismatch`）。 <!-- rule: labeled-block.no-stop -->
- 行頭の `'名前: {` は、`fn` の本体では式の行（末尾なら値）。 <!-- rule: labeled-block.line-head -->
- 整形は、ラベルつきのブロックを含む文を、書いたまま保つ。 <!-- rule: labeled-block.fmt -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`assign_in_lambda`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ラムダ式の値のブロックで、引数（書き換える引数を除く）か捕捉した変数に代入・更新した |
| [`if_without_else`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 式の `if` に `else` がない |
| [`invalid_break_value`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 値を持って抜けられないループを `break 値` で抜けた、式の `loop` を値なしの `break` で抜けた、または式の `loop` を抜ける `break` がない |
| [`not_allowed_in_fn`](../13-diagnostics/05-codes.md) | エラー | `fn` の本体に書けない文（`choice`・`call`・`spawn`・`join`・`recv`・`end`・`yield`・副作用型か停止型のコマンド。[3.1](../03-items/01-functions.md)・[11.4](../11-stops-fibers/04-fibers.md)） |
| [`not_allowed_in_value_block`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 値のブロックに、停止点になる文・`spawn`・`join`・`recv`・`defer` を書いた |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`unlabeled_break_in_block`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ラベルつきのブロックの中に、ラベルのない `break`・`continue`、またはそのブロックのラベルの `continue` を書いた（`what` は `break`・`continue`） |
| [`unused_block_value`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 関数のブロック・`fn` の本体・ブロック式で、最後でない項目に式を書いた（末尾の式でない式の行。[3.1](../03-items/01-functions.md)） |
| [`value_block_without_value`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 値のブロックの最後が式でも抜ける文でもない、または `if`・`match` の式のすべての分岐が抜ける |

### Rust との違い

- Rust と同じ（ブロックの最後の式・`loop` の `break 値`・ラベルつきのブロック・抜ける分岐）。抜ける文は分岐にだけ書け、Rust のように `!` 型の式としてどこにでも書けるわけではない。値を使う `if` に `else` がなければエラー（`if_without_else`）。
