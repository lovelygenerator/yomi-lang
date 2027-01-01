# 8. ブロック引数

## 8.1 ブロック引数

ブロック引数は、呼び出しの `)` の後ろ（引数がなければ名前の後ろ）に `{ … }` を続けて、ブロックを引数として渡す書き方である（Kotlin の末尾のラムダに当たる。Rust にはない）。受ける引数の型によって、関数の値になるか（関数のブロック）、行の値を集めた `list` になるか（集めるブロック）が決まる。

```yomi
struct Menu {
    items: list<str>,
}

fn menu(items: list<str>) -> Menu {
    Menu { items }
}

fn shop() -> Menu {
    let names = ["薬草", "毒消し"]
    let doubled = names.map { n => "${n}（2 個）" }
    menu(doubled)
}
```

呼び出しの `( )` の後ろに `{ … }` を書くと、その中身が**最後の引数**になる。これを**ブロック引数**という。最後の引数の型によって、2 つの意味を持つ。

- 型が `list<T>` のとき：**集めるブロック**。ブロックの中で値が `T` になる式の行を、上から順に集めた `list<T>` を渡す。 <!-- rule: block-arg.collect-kind -->
- 型が関数の型（`fn(…) -> R`）のとき：**関数のブロック**。ブロックを、文を書けるラムダ式として渡す。 <!-- rule: block-arg.fn-kind -->

```ebnf
block_arg  = "{" [ block_params "=>" ] { block_item sep } [ block_item [ sep ] ] "}" ;   (* 呼び出しの後ろ（6.1 の postfix、2.2 の command_call）。sep は 1.1 *)
block_params = ( identifier | "_" ) { "," ( identifier | "_" ) } ;   (* 関数のブロックの引数。タプルの分解と `mut` は書けない *)
block_item = statement | expression | spread ;
spread     = ".." expression ;   (* 集めるブロックだけ *)
```

```
fn windmill(t: float) -> gfx::Shape {
    return gfx::place(160, 100) {
        rect(-4, 0, 8, 120, fill(hex("#c8a46e")))
        gfx::rotate(t * 1.5) {
            for k in 0..3 {
                gfx::rotate(to_float(k) * float::TAU / 3) {
                    blade(80)
                }
            }
        }
    }
}

let total = prices.fold(0) { sum, p => sum + p }
```

### 共通の規則

- **`( )` の省略**：ほかに引数がない呼び出しは、`( )` を省いて `名前 { … }`・`パス::名前 { … }`・`受け手.メソッド { … }`・`@名前 { … }` と書ける。意味は `名前() { … }` と同じ。
  - `名前 {`・`パス::名前 {` は、struct のリテラル（[6.2](06-expressions/02-literals.md)）と同じ形なので、中身の形と名前の指すもので決める。中身が空、`..` で始まる、または名前に `:`・`,`・`}` が続く形で始まり、括弧の外に `;`・`=>` がなければ、まず struct のリテラルとして読む。それ以外（`f { a; b }`・`f { x => … }`・`f { g(1) }`、行ごとに読む複数行のブロック）は、ブロック引数として読む。そのうえで、名前が型（struct・ホストが登録した型）を指せば struct のリテラル、`fn`・コマンド・関数の型の変数（集めるブロックの中で省いた名前を含む）を指せばブロック引数の呼び出しにする。どちらにも読める `f {}`・`f { x }`・`f { ..xs }`・`T {`（改行）`x`（改行）`y`（改行）`}` は、名前の指すもので決まる。 <!-- rule: block-arg.name-brace -->
  - 中身が、名前の指すものと合わないとき（呼び出しに `{ a: 1 }`・`{ ..}`、struct のリテラルに `{ x =>` や名前・`..式` でない項目）は `brace_kind_mismatch`（引数 `name` は名前、`expected` は `struct` か `block`）。パスの名前（`m::f`）が型でも呼べるものでもなければ、struct のリテラルとして扱う（`unknown_type` など）。 <!-- rule: block-arg.body-mismatch -->
  - 複数行に書くとき、`名前 {` で行が終わり、続く行（括弧の外）に `名前: 値`・`,` で終わる行・`..` だけの行があれば struct のリテラル、なければブロック引数として行ごとに読む。 <!-- rule: block-arg.multi-line-reading -->
  - `受け手.名前 {` は、いつもブロック引数の呼び出し。ただし `.each {` は `for` の糖衣（[5.1](05-statements/01-overview.md)）。 <!-- rule: block-arg.receiver-brace -->
  - 頭（下）の中では、`( )` を省いた形は書けない（`{` は本体の始まりと読む。struct のリテラルと同じ）。頭の中では `名前() { … }` の形で書く。 <!-- rule: block-arg.not-in-head-without-parens -->
  - 行の分類（[2.1](02-lines.md#21-判定の順序) の ③a）：行頭の `名前 {`・`パス::名前 {` を `@` なしの呼び出しの文として読む。 <!-- rule: block-arg.line-kind -->
- 引数がなく `( )` を書くときは `f() { … }`。`fn`・ホストのコマンド（式の中で呼べる問い合わせ型と、`@` の副作用型・停止型）・メソッドの形の呼び出し（[6.1](06-expressions/01-overview.md)）・関数を受け取る組み込みのメソッド（`xs.map() { x => x * 2 }`）・関数の型の値の呼び出しに書ける。ラベルの `call` には書けない。 <!-- rule: block-arg.empty-parens -->
- ブロックは、呼び出し先の**最後の引数**に入る（既定値があってもよい）。その引数を `( )` の中でも渡すと `duplicate_argument`。最後の引数の型が `list<T>` でも関数の型でもなければ `block_argument_type`（引数 `name` は呼び出し先、`type` は引数の型）。 <!-- rule: block-arg.last-parameter -->
- `if`・`while`・`for`・`match` の条件・対象の式と、`if let`・`let … else` の右辺（以下、**頭**）の中では、ブロック引数の `{` と、それに対応する `}` が同じ行にあり、その `}` のすぐ後ろ（空白を挟んでよい）に本体の `{`（`let … else` では `else`）が続くときだけ、そのまま書ける（`if xs.any() { x => x > 0 } {`・`if ok && xs.any() { x => x > 0 } {`）。それ以外の位置（`if xs.filter() { … }.len() > 0 {` など）では、呼び出しを `( )` で囲む。`{` で行が終わるとき（複数行のブロック引数）は、本体の始まりと読む。複数行のブロック引数を頭に書くときは、呼び出しを `( )` で囲む（struct のリテラルと同じ。[6.2](06-expressions/02-literals.md)）。`let … else` の右辺に `( )` なしで複数行のブロック引数を書くと `block_argument_in_head`（`else` の位置が決まらない）。 <!-- rule: block-arg.head -->
- `{` は、[2.7](02-lines.md#27-式の継続複数行の式) の括弧として数える。行をまたいで書けて、中の改行は項目の区切りとして残る。中の行は、[2.1](02-lines.md#21-判定の順序) の分類をしない（値のブロックと同じ。[6.1](06-expressions/01-overview.md)）。項目は、文（[5.1](05-statements/01-overview.md)）か式で、行頭が予約語・`}`・`@`・代入文の始まり（[2.6](02-lines.md#26-文の行)）・変数を更新するメソッドの文（[5.3](05-statements/03-assign.md)）の行は文、それ以外の行は式として読む。ただし、行頭が `if`・`match` で、`{` で行が終わらない行（1 行の式の `if`・`match`）は式として読む。 <!-- rule: block-arg.bracket -->
- `{ a, b =>` の引数の並びは、関数のブロックだけに書ける。集めるブロックに書くと `block_params_not_allowed`（引数 `name`）。 <!-- rule: block-arg.params-only-for-fn -->
- 呼び出しの評価の順は変わらない。`( )` の中の引数を左から順に評価し、最後にブロック引数を評価する。メソッドの形では、受け手を最初に評価する。 <!-- rule: block-arg.eval-order -->

### 集めるブロック

- 項目のうち式の行の値を、上から順に集める。`if`・`while`・`for`・`match` の本体の中の式の行も、その文が実行されたときに集める（集めるのは、いちばん内側の集めるブロック）。式の行の値の型が `T` でなければ `type_mismatch`。 <!-- rule: collect-block.items -->
- `..式` の行は、`list<T>` の式の要素を、すべて順に集める（`..extra`）。式の型が `list<T>` でなければ `type_mismatch`。`..` の行は、集めるブロックの中（`if` などの本体の中も含む）だけに書ける。関数のブロック・値のブロックの中では `spread_outside_collect`。 <!-- rule: collect-block.spread -->
- 型引数を持つ呼び出し先（`fn wrap<T>(items: list<T>)`）では、`T` を、呼び出しの位置の型とほかの引数で決まらなければ、集めた式の型から、上から順に決める（[4.4](04-types/04-generics.md) の「型引数」）。位置の型だけで型が決まる式の行（`None`・型引数が引数で決まらない呼び出しなど）は、それまでに決まった `T` を位置の型として使い、まだ決まっていなければ `cannot_infer_type`。式の行が 1 つもなく決まらなくても `cannot_infer_type`。 <!-- rule: collect-block.generic -->
- ブロックの中の `let` は、そのブロックの中だけで使える。ブロックの外のローカル変数に代入できる（ラムダ式ではない）。`return`・`break`・`continue`・`?` は、その場所で書けるなら書け、ブロックの評価を抜ける（集めた値は捨てる）。 <!-- rule: collect-block.let-scope -->
- **名前の省略**：`T` を定義したモジュール・パッケージ（`gfx::Shape` なら `gfx`）を `use` していれば、ブロックの中で、そのモジュールの関数（`fn` と、式の中で呼べるコマンド）と `const` を、`モジュール名::` を付けずに書ける。名前は、ローカル変数、自分のモジュールの名前、組み込み関数（[12.8](12-builtins/08-functions.md)）、`T` のモジュールの名前の順に探す（自分のモジュールに同じ名前があれば、そちらを使う）。省略が効くのは、いちばん内側の集めるブロックの `T` のモジュールだけで、外側の集めるブロックのモジュールの名前は、`モジュール名::` を付けて書く。中に書いた関数のブロック・ラムダ式・値のブロックの中でも、同じ規則で省略できる。`T` が型引数のままのとき、`int` などの組み込みの型・`list` などのとき、`T` のモジュールが自分のモジュールのときは、省略は効かない。自分のモジュールと同じ名前のパッケージ（`gfx.yomi` の中の `sketch::gfx`。[9.3](09-modules/03-use.md)）の型は、自分のモジュールの型ではないので、省略が効く。 <!-- rule: collect-block.short-names -->
  - パッケージの型を集めるブロックでは、パッケージの名前だけを省略できる。パッケージと同じ名前のモジュールを、別名を付けて `use` していても（`use sketch::gfx` と `use gfx as mine`）、モジュールの名前は省略できない。省略した名前が、パッケージとそのモジュールの両方にあるときは、エラー（`ambiguous_name`。`candidates` は `gfx::dot`・`mine::dot`）。 <!-- rule: collect-block.short-names.package-beside-module -->
- **停止点**：ラベル（[10 章](10-labels.md)）の中の集めるブロックには、停止点になる文（停止型のコマンド・`choice`・ラベルの `call`）と `end` を書ける（呼び出し元のコードとして実行する。`each` と同じ。[5.1](05-statements/01-overview.md)）。ただし、その呼び出しが、次のどれかの位置にあるときに限る：`let`（構造体の分解の `let { … } =` も。`let … else` は除く）・代入の右辺の式の全体、`@` の文（`command_call`）、外側の集めるブロックの式の行の全体（それぞれ、呼び出しの後ろに `.`・`[ ]`・`?` が続いてもよい）。ほかの位置（演算子の項・ほかの呼び出しの引数・`${}` の中など）では `stop_in_block_argument`（引数 `what` は `not_allowed_in_fn` と同じ名前）。`fn`・ラムダ式・値のブロックの中では、その規則（[6.1](06-expressions/01-overview.md)・[6.4](06-expressions/04-lambdas.md)）がかかる。ブロックの中で止まったセーブは、続きから集める（集めている途中の `list` は、ローカル変数としてセーブに入る）。 <!-- rule: collect-block.stops -->
- 1 行に書くとき（`{` と `}` が同じ行）は、項目を `;` で区切る（`gfx::rotate(a) { blade(80); blade(40) }`）。書けるのは、式と `let` だけ。 <!-- rule: collect-block.one-line -->

### 関数のブロック

- 最後の引数の型が `fn(A1, …) -> R` のとき、ブロックは、引数 `A1, …` を受け取り、`R` を返す関数の値になる。引数の並びは `{ a, b =>`（引数がなければ書かない）で、数が違えば `arg_count`（最初の引数が書き換える引数のときは、下の「受け手のあるブロック」）。引数の型は、渡す先の型から決まる（注釈は書けない）。書き換える引数（`&mut`）は、ラムダ式の書き換える引数と同じに読み書きできる（[6.4](06-expressions/04-lambdas.md) の「書き換える引数を持つ関数の値」）。 <!-- rule: fn-block.params -->
- 中身は値のブロック（[6.1](06-expressions/01-overview.md)）と同じ：0 個以上の文のあとに、値になる式を 1 つ書く。最後の項目が式でなければ `value_block_without_value`。ただし、最後の項目が `if` の文で `else` があるとき、または `match` の文のとき、どの分かれ道（`else if`・`else`・すべての腕）の本体の最後の項目も式の行か抜ける文（[6.5](06-expressions/05-control.md)）で、式の行が 1 つ以上あれば、その文を式の `if`・`match`（[6.1](06-expressions/01-overview.md)）として扱い、その値を返す（分かれ道の中の最後の項目に、さらに同じ規則がかかる）。分かれ道の値の型は、式の `if`・`match` と同じ規則で揃える。最後でない式の行は `unused_block_value`。`R` が `()` のときは、ラムダ式のブロックと同じく最後の式を省け、値は `()` になる。 <!-- rule: fn-block.body -->
- ラムダ式の規則（[6.4](06-expressions/04-lambdas.md)）がそのままかかる：捕捉は値渡し、書き換える引数でない引数と捕捉した変数に代入できない（`assign_in_lambda`）、停止しない（`not_allowed_in_fn`。`fn` の本体と同じ）、セーブに入る場所に置けない（`fn_not_saveable`）。 <!-- rule: fn-block.lambda-rules -->
- 1 行に書くときは、値のブロックと同じく、`let` と値の式だけを `;` で区切って書く（`xs.fold(0) { acc, x => acc + x }`）。 <!-- rule: fn-block.one-line -->

### 受け手のあるブロック

```yomi
struct Pen {
    x: int,
    y: int,
}

impl Pen {
    fn line_to(&mut self, x: int, y: int) {
        self.x = x
        self.y = y
    }

    fn far(self) -> bool {
        self.x + self.y > 10
    }
}

fn path(start: int, draw: fn(&mut Pen)) -> Pen {
    let mut pen = Pen { x: start, y: start }
    draw(&mut pen)
    pen
}

fn trip() -> int {
    let a = path(0) {
        line_to(10, 0)
        if !far() {
            line_to(10, 5)
        }
    }
    let b = path(1) { pen =>
        line_to(pen.x + 2, pen.y)
        pen.y = 7
    }
    a.x + b.y
}
```

- **受け手**：最後の引数の型の最初の引数が書き換える引数（`fn(&mut T, A2, …) -> R`）のとき、関数のブロックは**受け手のあるブロック**になり、その引数を**受け手**という（Kotlin の受け手のある関数リテラル `T.() -> R` に当たる）。 <!-- rule: receiver-block.receiver -->
- **引数の並び**：すべての引数に名前を付ける（`{ pen, n =>`。最初の名前が受け手）か、受け手を除いた引数にだけ名前を付ける（`{ n =>`。受け手だけを取る型では `=>` を書かない）。受け手に名前を付けないときは、受け手を名前で書けない（メソッドを名前なしで呼ぶだけ）。数がどちらとも違えば `arg_count`。 <!-- rule: receiver-block.params -->
- **名前なしのメソッド**：ブロックの中で、パスのない呼び出し `名前(式, …)`（`@名前(式, …)` の文も）は、`名前` を次の順に探す：ローカル変数（ブロックの引数・`let`・捕捉できる外側の変数）、受け手の型 `T` のメソッド、自分のモジュールの名前、組み込み関数（[12.8](12-builtins/08-functions.md)）、集めるブロックの型のモジュールの名前（上の「名前の省略」）。`T` のメソッドとして見つかると、`受け手.名前(式, …)` と書いたのと同じ呼び出しになる（`&mut self` のメソッドも呼べる。[6.1](06-expressions/01-overview.md)）。`T` のメソッドは、`T` の固有の `impl` の `self` を取る `fn`（[3.7](03-items/07-impl.md)）と、`T` が実装した、使えるトレイトのメソッド（[3.6](03-items/06-traits.md)）である。組み込みの型の組み込みのメソッド（`list` の `push` など）は、名前なしでは探さない。 <!-- rule: receiver-block.bare-methods -->
- **フィールド**：受け手のフィールドは、名前だけでは読めない。受け手に名前を付けて `pen.x` と書く。 <!-- rule: receiver-block.fields -->
- **行の呼び出し**：受け手のメソッドの名前なしの呼び出しを行に書くと、メソッドの文（`受け手.名前(…)` の文。[5.3](05-statements/03-assign.md)）として扱い、値を集めない（`unused_block_value` にならない）。`R` が `()` のときは、最後の行も文として扱う。式の位置（`let`・条件・引数など）では、メソッドの値になる。 <!-- rule: receiver-block.line-call -->
- **入れ子**：名前なしで探すのは、いちばん内側の受け手のあるブロックの受け手だけである（外側の受け手のメソッドは、外側の受け手に名前を付けて呼ぶ）。受け手のあるブロックの中に書いた、ほかのラムダ式・関数のブロック・値のブロック・集めるブロックの中でも、同じ受け手を探す。ラムダ式と関数のブロックは、受け手を値で捕捉するので、その中では `&mut self` のメソッドを名前なしで呼べない（`assign_in_lambda`。名前のない受け手の引数 `name` は `<receiver>`）。 <!-- rule: receiver-block.nested -->
- 受け手のあるブロックは関数のブロックなので、停止点を持てない（上の規則）。セーブの形式は変わらない。 <!-- rule: receiver-block.no-stop -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`assign_in_lambda`](13-diagnostics/06-codes-types-exprs.md) | エラー | ラムダ式の値のブロックで、引数（書き換える引数を除く）か捕捉した変数に代入・更新した |
| [`block_argument_in_head`](13-diagnostics/06-codes-types-exprs.md) | エラー | `let … else` の右辺に、`( )` で囲まずに複数行のブロック引数を書いた（`name` は呼び出し先） |
| [`block_argument_type`](13-diagnostics/06-codes-types-exprs.md) | エラー | ブロック引数を、最後の引数が `list` でも関数の型でもない呼び出しに書いた |
| [`block_params_not_allowed`](13-diagnostics/06-codes-types-exprs.md) | エラー | 集めるブロックに、引数の並び（`{ a =>`）を書いた |
| [`brace_kind_mismatch`](13-diagnostics/06-codes-types-exprs.md) | エラー | `名前 { … }` の中身が、名前の指すものと合わない（型なら struct のリテラル、それ以外ならブロック引数） |
| [`cannot_infer_type`](13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`duplicate_argument`](13-diagnostics/05-codes.md) | エラー | 同じ引数を 2 度渡している |
| [`fn_not_saveable`](13-diagnostics/05-codes.md) | エラー | モジュールの変数・REPL の `let` に置けない値（ラムダ式・反復子など。[3.3](03-items/03-module-variables.md) の「置ける値」） |
| [`not_allowed_in_fn`](13-diagnostics/05-codes.md) | エラー | `fn` の本体に書けない文（`choice`・`call`・`spawn`・`join`・`recv`・`end`・`yield`・副作用型か停止型のコマンド。[3.1](03-items/01-functions.md)・[11.4](11-stops-fibers/04-fibers.md)） |
| [`not_allowed_in_value_block`](13-diagnostics/06-codes-types-exprs.md) | エラー | 値のブロックに、停止点になる文・`spawn`・`join`・`recv`・`defer` を書いた |
| [`spread_outside_collect`](13-diagnostics/06-codes-types-exprs.md) | エラー | 関数のブロック・値のブロックに `..` の行を書いた（`..` の行は、集めるブロックの中だけ） |
| [`stop_in_block_argument`](13-diagnostics/06-codes-types-exprs.md) | エラー | 停止点になる文を含む集めるブロックを、`let`・代入の右辺の全体・`@` の文・外側の集めるブロックの式の行の全体でない位置に書いた |
| [`type_mismatch`](13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unknown_type`](13-diagnostics/06-codes-types-exprs.md) | エラー | 知らない型の名前（宣言されていないトレイトの名前、宣言の型引数でない `where` 句の名前も） |
| [`unused_block_value`](13-diagnostics/06-codes-types-exprs.md) | エラー | 関数のブロック・`fn` の本体・ブロック式で、最後でない項目に式を書いた（末尾の式でない式の行。[3.1](03-items/01-functions.md)） |
| [`value_block_without_value`](13-diagnostics/06-codes-types-exprs.md) | エラー | 値のブロックの最後が式でも抜ける文でもない、または `if`・`match` の式のすべての分岐が抜ける |

### Rust との違い

- Rust に同じものはない（Kotlin の末尾ラムダに当たる）。集めるブロックは、行ごとの値を `list` に集める（Yomi に固有）。
- 受け手のあるブロックは、Kotlin の受け手のある関数リテラル（`T.() -> R`）に当たる。型は Rust の形（`fn(&mut T)`）で書き、受け手は `this` ではなく、名前を付けるときはブロックの引数で付ける。名前なしで探すのはメソッドだけで、いちばん内側の受け手だけである（Kotlin の `@DslMarker` を付けたときに近い）。
