## 5.2 変数の宣言（`let`）

`let` は、ローカル変数を宣言する。Rust と同じく、既定では書き換えられず、書き換える変数には `mut` を付ける。同じ名前の `let` で前の変数を隠せる（シャドーイング）。`let … else` とタプル・構造体の分解も書ける。

```yomi
struct Hero { name: str, hp: int }

fn describe(h: Hero, bonus: Option<int>) -> str {
    let Some(extra) = bonus else {
        return h.name
    }
    let { name, hp } = h
    let hp = hp + extra
    "${name}（HP ${hp}）"
}
```

### `let` と分解

- `let` で宣言した変数は、同じブロックの中で使える。型注釈は省略でき、右辺から推論する。右辺だけで決まらないとき（空の `[]`・`None` など）は、後の行の使い方から決まる（下の「後の使い方で決まる型」）。 <!-- rule: let.scope -->
- `let` の変数は、書き換えられない。書き換える変数は `let mut` で宣言する（下の「書き換えられる名前（`mut`）」）。 <!-- rule: let.immutable -->

- **`let … else`**：`let Some(x) = 式 else { … }`・`let バリアント(a, b) = 式 else { … }` は、式の値がパターンに合えば、束縛した名前を、同じブロックの残りで使える（ふつうの `let` と同じ。ラベルの中ではラベルのローカル変数）。合わなければ、`else` のブロックを実行する。`else` のブロックは、**かならず抜けなければならない**：どの経路も、`return`・`end`・`break`・`continue`・戻らない呼び出し（`todo()` と、戻り値の型が `!` の関数。[3.1](../03-items/01-functions.md)）のどれかで終わる（判定は `missing_return` と同じ。[10.2](../10-labels.md#102-呼び出しcall)）。抜けない経路があれば、`let_else_not_diverging`。パターンは [7.1](../07-patterns.md) のもの（入れ子・構造体のパターン・`|` を含む）で、外側は `Some(…)`・`バリアント(…)`・タプルのパターン・構造体のパターン（型名つきか `{` で始まるもの）と、それらの `|` だけを書ける。外側が名前だけ・`_`・リテラル・範囲・`None`・`[…]`（list のパターン）・`名前 @ …` のものは書けない（`match` か `if let` を使う。`Some([x, ..])` のように中には書ける）。型の注釈は書けない。右辺には、`let` と同じく、全体が `@` の呼び出しであるものも書ける（[2.3](../02-lines.md#23-コマンドの戻り値を受ける)）。束縛した名前の重なりは、`match` と同じ（`duplicate_name`）。`else` のブロックは、複数行にも、同じ行で閉じる 1 行のブロック（`let Some(v) = o else { return 0 }`。[5.1](01-overview.md) の「1 行の文のブロック」と同じ規則）にも書ける。行末の `else {` は、その前が式の `if` の枝（最後の `else` の枝でないもの）を閉じる `}` なら、式の `if` の `else` と読み、`let … else` とは読まない（`let w = if c { 1 } else {` から複数行に続く式の `if`）。 <!-- rule: let.else -->
- **構造体の分解**：`let { a, b as c } = 式` は、右辺の `struct` の値から、書いたフィールドを取り出して、変数にする（`a` は同じ名前の変数 `a` へ、`b as c` は変数 `c` へ）。書かないフィールドは受けない。`名前: _` と末尾の `..`（`let { input, .. } = t`）も書けて、書かないのと同じ（Rust の書き方。`yomi fmt` は消す）。`let 型 { … } = 式`（`let Ball { x } = b`・`let frame::Tick { dt } = …`）と型名を書くと、右辺の型と同じでなければならない（`type_mismatch`）。束縛した名前は、ふつうの `let` と同じ（同じブロックの残りで使える。REPL の最上位では REPL の変数）。構造体はいつも合うので、`else` は持たない。右辺には、`let` と同じく、全体が `@` の呼び出しであるものも書ける（[2.3](../02-lines.md#23-コマンドの戻り値を受ける)。`let { dt, input } = @frame::next(shapes)`）。入れ子の分解と、合わない場合があるパターン（`{ hp: 0 }` など）は書けない（`refutable_pattern`。`let … else` か `match` を使う）。1 行に収める。右辺が `struct` でなければ `destructure_not_struct`（引数 `type`）、ないフィールドは `unknown_field`、同じフィールドを 2 回書くと `duplicate_field`、名前の重なりは `duplicate_name`。 <!-- rule: let.destructure.struct -->
- **分解の中に書けるもの**：`else` のない構造体の分解のフィールドの位置と、タプルの分解の要素の位置に、ほかのパターン（構造体の分解・リテラルなど）を書くと、`refutable_pattern`（引数 `reason` は `nested`）。中の値をさらに分解するときは、`match` か `let … else` で書く。 <!-- rule: let.destructure.nested -->
- `let` で、コマンドの戻り値として `list`・`map`・`Option`・`Identity` を受けられる（[2.3](../02-lines.md#23-コマンドの戻り値を受ける)）。 <!-- rule: let.command-result -->
- `let` と `=` の右辺は、式のほかに、全体が止まりうる呼び出し（`@f()`・`call f()`・`join`・`recv`）であるものを書ける。戻り値を受ける（[2.3](../02-lines.md#23-コマンドの戻り値を受ける)）。式の途中の `@` は、`invalid_command_use`。 <!-- rule: let.stop-call-rhs -->

### 後の使い方で決まる型

型注釈のない `let` で、右辺が空の `[]`・空の `map {}`・`None`・型引数の決まらない `fn` の呼び出しのとき、変数の型は、同じ本体の後の使い方から決まる。

```yomi
struct Foe { name: str, hp: int }

fn names_over(foes: list<Foe>, limit: int) -> list<str> {
    let mut names = []
    for f in foes {
        if f.hp > limit {
            names.push(f.name)  // ここで list<str> に決まる
        }
    }
    names
}
```

- **決まる所**：書いた順で、足りない型が分かる最初の使い方で決まる。`if`・ループ・ラムダ式の中の使い方も、書いた順に数える。型が分かる使い方は、次のとおり。 <!-- rule: let.infer.first-use -->
  - 変数への代入（`best = Some(f)`）と、添字への代入（`counts["a"] = 1`） <!-- rule: let.infer.by-assign -->
  - 要素・キー・値を引数に取るメソッド（`xs.push(v)`・`m.insert(k, v)`・`xs.contains(v)` など） <!-- rule: let.infer.by-method -->
  - 型の決まった位置に置くこと（引数・`return`・本体の最後の式・フィールド・型注釈のある `let` の右辺） <!-- rule: let.infer.by-typed-position -->
  - `==`・`!=` の反対側の値 <!-- rule: let.infer.by-compare -->
- 一部だけ分かるとき（要素の型の一部など）は、残りを、その後の使い方で決める。 <!-- rule: let.infer.partial -->
- **数のリテラル**は、`int`（小数点があれば `float`）として数える（`xs.push(1)` で `list<int>`）。 <!-- rule: let.infer.literal -->
- **決まったあと**は、その型を `let` に書いたのと同じである。合わない使い方は、使った所の `type_mismatch`。`map` のキーにできない型に決まれば、`invalid_map_key`。セーブに入る変数の形も、型を書いたときと同じ。 <!-- rule: let.infer.after -->
- **決まる前の使い方**：中の型が要らない使い方（`len()`・`is_empty()`・`best == None`・別の `let` に写すことなど）は書ける。写した先の型も、一緒に決まる。中の値を取り出して使う（`xs[0].name`、`if let Some(b) = best` の `b.hp`）など、中の型が要る使い方は、使った所の `cannot_infer_type`。 <!-- rule: let.infer.before -->
- **最後まで決まらないとき**は、`let` の右辺の `cannot_infer_type`。 <!-- rule: let.infer.never -->
- **型引数の決まらない呼び出し**（`let mut s = Stack::new()`）は、制約のない型引数だけを、後の使い方で決める。制約のある型引数（`T: Default` など）は、呼び出しだけで決まらなければ `cannot_infer_type`。パッケージのコマンドと組み込み関数（`channel()` など）の型も、後の使い方では決まらない。 <!-- rule: let.infer.type-args -->
- **対象でないもの**：分解する `let` と `let … else`、空の値を中に持つ式（`Some([])`・`([], 0)`）、REPL の一番外の `let`、`const`・`save var`・`persistent var`、フィールド・引数・戻り値。型が決まらなければ、型を書く。 <!-- rule: let.infer.excluded -->

### 書き換えられる名前（`mut`）

`let`・引数・ループの変数・パターンで束縛した名前は、**書き換えられない**。書き換える名前は、束縛する名前の前に `mut` を書く。

```
let hp = 10
let mut gold = 0
gold += hp                    // よい
hp -= 1                       // assign_to_immutable

fn grow(mut n: int) -> int {
    n += 1                    // 引数の写しを書き換える（呼び出し元は変わらない）
    return n
}
```

- **書ける位置**：`let mut x`、構造体の分解の `let { mut hp, name as mut n } = c`（[5.1](01-overview.md)）、引数（`fn`・メソッド・トレイトの関数・ラベル・ラムダ式。`fn f(mut n: int)`・`label shop(mut gold: int)`・`|mut acc| …`）、`mut self`（[3.6](../03-items/06-traits.md)・[3.7](../03-items/07-impl.md)。`self` の写しを書き換える。呼び出し元は変わらない）、ループの変数（`for mut x in xs`・`for i, mut x in xs`・`xs.each { mut x =>`）、パターンの束縛（[7.1](../07-patterns.md)。`let (mut a, b) = t`・`Some(mut n) =>`・`mut n @ 1..=9`）。 <!-- rule: mut.positions -->
- **書き換え**：代入・複合代入・フィールドと添字への代入、受け手を書き換えるメソッド（`push` などの組み込みのもの・`&mut self` のメソッド・反復子を進める `next` など。`@` の形を含む）、`&mut x` で渡すこと（[3.1](../03-items/01-functions.md)）。`mut` のない名前を書き換えると、エラー `assign_to_immutable`（引数 `name`、宣言の位置 `decl_line`・`decl_col`）。 <!-- rule: mut.writes -->
- **使わない `mut`**：`mut` を付けたのに書き換えない名前は、警告 `unused_mut`（引数 `name`）。コンパイルエラーのある台本では出さない（エラーになった書き換えは、書き換えとして数えないため）。 <!-- rule: mut.unused -->
- `yomi fix`（[host の 6.25](../../host/06-cli/25-fix.md)）と LSP のクイックフィックス（[13.14](../13-diagnostics/14-list-consistency.md)）は、`assign_to_immutable` の宣言に `mut` を足し（`&` を書いた引数と `for` の `in` の後ろの `&` は、`&mut` にする）、`unused_mut` の `mut` を消す。 <!-- rule: mut.fix -->
- **変わらないもの**：`save var`・`persistent var`・ホストの変数は、`mut` なしで書き換えられる（`fn` からは書けない。[3.1](../03-items/01-functions.md)）。`const` は書き換えられない（`assign_to_const`）。ラムダ式は、捕まえた外の変数を書き換えられない（`assign_in_lambda`。[3.1](../03-items/01-functions.md)）。ラムダ式の `mut` の引数は書き換えられる。 <!-- rule: mut.not-needed -->
- REPL（[host/07-repl/](../../host/07-repl/README.md)）の入力の最上位の `let` は、`mut` なしで書き換えられる（入力を重ねて試すため）。 <!-- rule: mut.repl -->
- `mut` は、コンパイルのときだけの情報で、セーブの形と位置には入らない。 <!-- rule: mut.not-saved -->
- 宣言だけをして、後で 1 度だけ代入する形（`let x;`）は持たない（[付録 A](../appendix-omitted.md)）。 <!-- rule: let.no-deferred-init -->

- 場所から写した `mut` の名前に書き、後で読まないと、警告 `lost_update`（[5.4](04-conditions.md) の「写しへの書き込みの警告」）。 <!-- rule: mut.lost-update -->

### シャドーイング

ローカル変数は、同じ名前の `let` で隠せる（シャドーイング。Rust と同じ）。隠した後は、その名前は新しい変数を指し、型は違ってよい（`let hp = "${hp}"`）。

```
let gold = 10
let gold = gold * 2          // 前の gold を読んでから隠す
if bonus {
    let gold = "${gold} G"   // 内側のブロックだけ str
    ${gold}
}
```

- **隠せるもの**：見えているローカル変数（外側のブロックのものを含む）・ラベルと `fn` の引数・ループの変数・パターンで束縛した名前。同じブロックの `let` のやり直し（`let a = 1` の後の `let a = 2`）も書ける。`let`・ループの変数・`match`・`if let`・`let … else`・構造体の分解のどれで束縛しても同じ。 <!-- rule: shadow.allowed -->
- **隠せないもの**：モジュール変数（`save var`・`persistent var`）・ホストの変数・REPL の変数・`use` で取り込んだ名前・`const` と同じ名前の `let`・引数は、エラー（`duplicate_name`）。同じラベル・`fn` の引数どうし、1 つのパターン（`|` の選択肢どうしを除く）・1 つの構造体の分解・`for k, v` の 2 つの名前の中の同じ名前も `duplicate_name`。 <!-- rule: shadow.not-allowed -->
- **理由**：Rust も、モジュールの変数（`static`）を引数・`let` で隠すことを許さない。保存する変数を、同じ名前の引数やローカル変数で隠すと、保存する値を読み書きしたつもりで、別の値を使う誤りに気づけないため。ローカル変数どうしは、Rust の普通の書き方として隠せる。
- 隠した変数を読まないまま隠すと、隠された変数に `unused_variable`（警告）。 <!-- rule: shadow.unused -->
- ラムダ式・関数のブロックの引数（`|g|`・`{ g => … }`）は、外の同じ名前を、上の「隠せないもの」の名前（モジュール変数・`const`・`use` で取り込んだ名前など）も含めて隠す。引数をタプルに分解して受ける名前（`|(a, b)|`）は、パターンで束縛した名前なので、「隠せないもの」と同じ名前にできない。ラベルの名前は変数と別の表に入るので、同じ名前でもよい。 <!-- rule: shadow.lambda-and-labels -->
- **回避方法**（モジュール変数と同じ名前を使いたいとき）：
  - 引数・ローカル変数を、別の名前にする（`fn heal(amount: int)`・`let next_hp = …`）。
  - モジュール変数を、モジュール名から書く（`main::hp`）と、どの変数を使うかが明らかになる（`fn` の中は読むだけ。書けるのはラベルの中）。

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`assign_in_lambda`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ラムダ式の値のブロックで、引数（書き換える引数を除く）か捕捉した変数に代入・更新した |
| [`assign_to_const`](../13-diagnostics/05-codes.md) | エラー | `const` に代入・更新した |
| [`assign_to_immutable`](../13-diagnostics/05-codes.md) | エラー | `mut` のない名前（`let`・引数・ループの変数・パターンの束縛）を書き換えた |
| [`cannot_infer_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`destructure_not_struct`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `let { … } = 式` の右辺が `struct` でない |
| [`duplicate_field`](../13-diagnostics/05-codes.md) | エラー | 同じフィールドの名前が重なっている（`struct`・バリアントの宣言、struct・バリアントのリテラル、構造体のパターンと分解） |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`invalid_command_use`](../13-diagnostics/05-codes.md) | エラー | 呼び出しの種類に合わない使い方 |
| [`invalid_map_key`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `map` のキーにできない型 |
| [`let_else_not_diverging`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `let … else` の `else` に、抜けない経路がある |
| [`lost_update`](../13-diagnostics/05-codes.md) | 警告 | 場所から写した名前への、後で読まれない書き込み |
| [`missing_return`](../13-diagnostics/05-codes.md) | エラー | 戻り値の型があるラベル・`fn` が、`return`（`fn` では末尾の式も）で返さずに末尾へ達しうる |
| [`refutable_pattern`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `else` のない分解に、合わない場合があるパターンを書いた（`no_match`）、または、名前と `_` だけを書ける所に、ほかのパターンを書いた（`nested`） |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unknown_field`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `struct`・バリアントに無いフィールド（読み出し・代入・リテラル・パターン。[6.1](../06-expressions/01-overview.md)、[6.2](../06-expressions/02-literals.md)） |
| [`unused_mut`](../13-diagnostics/05-codes.md) | 警告 | `mut` を付けた名前を、書き換えていない（コンパイルエラーがあるときは出さない） |
| [`unused_variable`](../13-diagnostics/07-codes-modules.md) | 警告 | `let` で宣言したローカル変数を、読んでいない |

### Rust との違い

- 初期値のない `let x;` は書けない（付録 A）。
- 後の使い方で決まる型は、Rust が本体全体の使い方から解くのに対し、書いた順で最初に分かる使い方で決まる。Rust では後ろの `i64` に合わせて決まる数のリテラルも、Yomi では `int` に決まる。`Some([])` のように、空の値を中に持つ式の型は決まらない。
- 構造体の分解で、書かないフィールドに `..` は要らない（書いてもよい）。フィールドの位置に書けるのは、名前・`as` の別名・`_` だけで、入れ子の分解は書けない。
- モジュール変数・定数と同じ名前のローカル変数は宣言できない（`duplicate_name`。Rust も `static` を `let` で隠せない）。ローカル変数どうしの隠しは Rust と同じ。
