# 10. ラベルと流れ

## 10.1 ラベル

ラベルは、台本の流れの単位である。`fn` と違い、ラベルの中には停止点（`choice`・停止型コマンド）を書け、`call` で呼んで戻れる。セーブは、止まったラベルの位置とローカル変数を持つ。Rust にはない、Yomi に固有のものである。

```yomi
use std::log

save var gold: int = 0

label start {
    @log::info("ようこそ")
    call shop(10)
    call farewell()
}

label shop(price: int) {
    gold -= price
    return
}

label farewell {
    @log::info("またどうぞ")
    end
}
```

```ebnf
label_decl = "label" identifier [ "(" [ label_param { "," label_param } [ "," ] ] ")" [ "->" type ] [ yields ] ] block ;   (* `( )` を省くと、戻り値の型と yields も書けない *)
yields     = "yields" [ "(" [ type { "," type } ] ")" ] ;                (* 10.4 *)
label_param = ( [ "mut" ] identifier | "_" ) ":" [ "&" ] type [ "=" expression ] ;   (* 既定値は 3.1。mut は 5.2。`&` は 3.1 の「読むだけの参照の形」 *)
label_path = name_path ;  (* ラベル または モジュール::ラベル。name_path は 9.4 *)
```

- **補足**：ラベルは、台本の流れの単位である。ラベルの中には、停止型のコマンドと文を書ける。
- 引数と戻り値の型は、書くときは型注釈が必須（`fn` と同じ）。省略すると、引数なし・戻り値なし。引数の既定値と、`call` での名前つきの引数、引数を複数の行に書く形は、`fn` と同じ（[3.1](03-items/01-functions.md)）。 <!-- rule: label.signature -->
- **1 行の本体**：本体は、`{` と `}` を同じ行に書き、中に文を `;` で区切って書ける（`label leave { @log::info("またどうぞ"); end }`）。書ける文と規則は、1 行の文のブロック（[5.1](05-statements/01-overview.md)）と同じ。`fn` と違い、末尾の式はない（値は `return` で返す）。標準書式は 1 行のまま出す。 <!-- rule: label.one-line-body -->
- **補足**：ラベルの扱いを道具とホストに伝える属性（`#[history(local)]`・`#[explore(skip)]`）は、[3.12](03-items/12-label-attributes.md)。
- ラベルは `call` で呼ぶ（[10.2](10-labels.md#102-呼び出しcall)）。 <!-- rule: label.called-with-call -->
- ラベルの中の `let` は、そのラベルの中だけで使えるローカル変数である。引数もローカル変数として扱う。 <!-- rule: label.locals -->
- ラベルの名前は、同じモジュールの中で一意でなければならない。`fn`・変数・identity・型と同じ名前は、エラー。 <!-- rule: label.unique-name -->
- ラベルは、既定で非公開で、`pub` を付けるとほかのモジュールから `call` できる（[9.5](09-modules/05-visibility.md)）。 <!-- rule: label.private-default -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`declaration_not_allowed`](13-diagnostics/07-codes-modules.md) | エラー | ラベルの中に書けない宣言（`save var`・`persistent var`・`label` など）、型引数を持つ `impl` の関連定数 |
| [`statement_outside_label`](13-diagnostics/07-codes-modules.md) | エラー | ラベルの外の文 |

### Rust との違い

- Rust に同じものはない（止まる・保存できる処理の単位。Yomi に固有）。

## 10.2 呼び出し：`call`

`call` は、ラベルを呼び、`return` か末尾で呼び出しの次へ戻る。引数を渡し、戻り値を受け取れる。

```ebnf
label_call      = "call" target call_args [ "?" | label_block ] ;   (* target は 5.1。宣言されたラベルか、ラベルの値を持つ場所（10.6）。call_args は 6.1。`&mut` の引数は渡せない *)
label_block     = "{" [ block_params "=>" ] { statement } "}" ;      (* 10.3。block_params は 8.1 *)
label_call_stmt = label_call ;                                 (* 戻り値は捨てる *)
```

- `call` は、対象のラベルを呼び、`return` かラベルの末尾で、呼び出しの次の位置へ戻る。 <!-- rule: call.returns-to-next -->
- 引数の数と型は、ラベルの宣言と合わなければエラー（`arg_count`・`arg_type_mismatch`）。引数は、呼ばれたラベルのローカル変数になる。 <!-- rule: call.args -->
- `call` は、[2.3](02-lines.md#23-コマンドの戻り値を受ける) の「止まりうる呼び出しの位置」に書ける。後ろの `?` は、`@` の呼び出しの `?` と同じ（`None`・`Err` ならラベルから戻る）。戻り値のないラベルの値を受け取ると警告（`call_without_value`。受けた値は `()`）。 <!-- rule: call.stop-capable -->

```
let r = call chapter2::intro(favor)
r = call chapter2::intro(favor)
call chapter2::intro(favor)            // 戻り値を捨てる
let item = call load_item(id)?         // None なら、このラベルから None で戻る
return call buy(item)
if let Some(r) = call find(id) { … }
```

- `call` は、式の途中には書けない（例：`1 + call f()` はエラー）。呼び出しの途中で停止点（停止型のコマンドなど）での停止が起きるため、セーブできる位置を単純にするための制限。エラー（`call_in_expression`）。 <!-- rule: call.not-in-expr -->
- `call` で積まれたフレーム（呼び出し元の位置とローカル変数）は、セーブに含まれる。 <!-- rule: call.frames-saved -->
- 引数を持たないラベルも、`call` で呼べる。 <!-- rule: call.no-args -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`arg_type_mismatch`](13-diagnostics/05-codes.md) | エラー | 呼び出しの引数の型が合わない |
| [`call_in_expression`](13-diagnostics/07-codes-modules.md) | エラー | 式の途中の `call` |
| [`call_without_value`](13-diagnostics/05-codes.md) | 警告 | 戻り値のないラベル・`fn`・メソッド・コマンドの値を受け取っている（受けた値は `()`） |
| [`label_falls_through`](13-diagnostics/07-codes-modules.md) | 警告 | どこからも `call` されず、開始ラベルでもないラベルが、末尾へ達しうる |
| [`missing_return`](13-diagnostics/05-codes.md) | エラー | 戻り値の型があるラベル・`fn` が、`return`（`fn` では末尾の式も）で返さずに末尾へ達しうる |
| [`missing_return_value`](13-diagnostics/05-codes.md) | エラー | 戻り値の型があるラベル・`fn` の、値のない `return` |
| [`unexpected_return_value`](13-diagnostics/05-codes.md) | エラー | 戻り値の型がないラベル・`fn` の、値のある `return` |
| [`unknown_label`](13-diagnostics/07-codes-modules.md) | エラー | 存在しないラベル（`call`・`spawn` などの行き先） |

### Rust との違い

- Rust に同じものはない。`fn` と違い、呼ばれたラベルの中で止まれる。

## 10.3 ブロックを受け取るラベル

`yields` を付けたラベルは、`call` の後ろのブロックを受け取り、本体の `yield` でそのブロックを実行する。ブロックの中にも停止点を書ける。

宣言に `yields` を書いたラベルは、呼び出し元から**ブロック**を受け取る。ラベルの中の `yield` 文が、呼び出し元のブロックを実行する。前後の処理を持つラベルで、呼び出し元の止まる処理を包むときに使う。

```ebnf
yield_stmt = "yield" [ call_args ] ;   (* call_args は 6.1。名前つきの引数は書けない *)
```

```
label with_fade(color: str) yields {
    @screen::fade_out(color)
    yield
    @screen::fade_in(color)
}

label each_member(xs: list<Chara>) yields(Chara) {
    for m in xs {
        yield(m)
    }
}

label start {
    call with_fade("black") {
        @log::info("夜になった")
    }
    call each_member(party) { m =>
        @log::info("${m.name}が来た")
    }
}
```

- **宣言**：`yields` は、引数の `)`（戻り値の型があれば、その後ろ）に書く。`yields(型, …)` は、ブロックへ渡す値の型。`yields` だけなら、値を渡さない。`yields` を書くラベルは、引数がなくても `()` を書く（`label frame() yields {`）。 <!-- rule: yields.decl -->
- **`yield` 文**：ブロックを受け取るラベルの本体（`if`・`while`・`for`・`match`・`choice` の選択肢の中を含む）にだけ書ける。それ以外のラベルに書くとエラー（`yield_outside_yields_label`）。`fn`・ラムダ式・値のブロック・ブロック引数の中では、`not_allowed_in_fn`・`not_allowed_in_value_block`（引数 `what` は `yield`）。`yield(式, …)` の数と型は、`yields` と合わなければエラー（`arg_count`・`arg_type_mismatch`。`name` は `yield`）。`yield` は、呼び出し元のブロックを実行し、ブロックの終わりで、`yield` の次へ進む。何回でも（0 回でも）実行できる。ブロックは値を返さない（`yield` は式に書けない）。 <!-- rule: yields.yield-stmt -->
- **呼び出し**：ブロックを受け取るラベルは、`call 名前(引数) {` で行を終え、次の行から `}` の行までをブロックとして呼ぶ（`let`・代入の右辺の `call` も同じ）。値を受け取るときは `{ 名前, … =>`（数は `yields` と同じで、違えば `arg_count`。型は `yields` の型。注釈は書けない）。ブロックを受け取るラベルをブロックなしで呼ぶとエラー（`missing_label_block`。引数 `name`）、ほかのラベルにブロックを書くとエラー（`unexpected_label_block`。引数 `name`）。ブロックは 1 行には書けない。 <!-- rule: yields.call -->
- **ブロックの中身**：ラベルの本体と同じ行の分類（[2.1](02-lines.md#21-判定の順序)）で読む（停止点・`choice`・`call` などを書ける）。ブロックは呼び出し元のコードで、呼び出し元のラベルのローカル変数と引数を読み書きできる。ブロックの値の名前と、中の `let` は、ブロックの中だけで使える。`end` は書ける。`return`、ブロックの外の `while`・`for` への `break`・`continue` は書けない（`not_allowed_in_label_block`。引数 `what` は `return`・`break`・`continue`）。 <!-- rule: yields.block-body -->
- **停止点**：ブロックの中の停止点は、呼び出し元のラベルの停止点である。位置の指紋は、呼び出し元のラベルのものとして扱う（[host/04-save/](../host/04-save/README.md)）。同じラベルを何か所から呼んでも、停止点は増えない。 <!-- rule: yields.stops -->
- **入れ子と再帰**：ブロックの中で、ほかの（同じでもよい）ブロックを受け取るラベルを呼べる。ブロックを受け取るラベルの中から、`call` で自分を呼んでもよい。`yield` で実行されるのは、そのラベルを呼んだ `call` のブロックである。 <!-- rule: yields.nested -->
- 呼び出しの深さ（`max_call_depth`）は、`call` と同じに数える。ブロックの実行は、深さを 1 つ増やす。 <!-- rule: yields.depth -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`arg_type_mismatch`](13-diagnostics/05-codes.md) | エラー | 呼び出しの引数の型が合わない |
| [`missing_label_block`](13-diagnostics/07-codes-modules.md) | エラー | ブロックを受け取るラベルを、ブロックなしで呼んだ |
| [`not_allowed_in_fn`](13-diagnostics/05-codes.md) | エラー | `fn` の本体に書けない文（`choice`・`call`・`spawn`・`join`・`recv`・`end`・`yield`・副作用型か停止型のコマンド。[3.1](03-items/01-functions.md)・[11.4](11-stops-fibers/04-fibers.md)） |
| [`not_allowed_in_label_block`](13-diagnostics/07-codes-modules.md) | エラー | `call` のブロックの中に `return`・`yield`・外への `break`・`continue`・`defer` を書いた |
| [`not_allowed_in_value_block`](13-diagnostics/06-codes-types-exprs.md) | エラー | 値のブロックに、停止点になる文・`spawn`・`join`・`recv`・`defer` を書いた |
| [`unexpected_label_block`](13-diagnostics/07-codes-modules.md) | エラー | ブロックを受け取らないラベルの `call` に、ブロックを書いた |
| [`yield_outside_yields_label`](13-diagnostics/07-codes-modules.md) | エラー | ブロックを受け取らないラベルに `yield` を書いた |

### Rust との違い

- Rust に同じものはない（`yield` でブロックの本体を呼ぶ。Ruby のブロックに近い）。

## 10.4 `return` と `end`

`return` は、呼び出し元へ戻る。`end` は、台本全体を終わらせる。ラベルの末尾まで進んだときは、呼ばれていれば戻り、呼び出し元がなければ終わる。

### return

構文は [5.1](05-statements/01-overview.md) の `return_stmt` である。

- `return` は、`fn` と、ラベルの中で使える。`fn` の中の `return` は、`fn` の呼び出し元へ戻り、`fn` の戻り値の型について、ラベルと同じ検査をする（[language の 3.1](03-items/01-functions.md)）。 <!-- rule: label-return.where -->
- ラベルに戻り値の型があれば、`return` は式を取らなければならず（`missing_return_value`）、型が合わなければエラー（`type_mismatch`）。戻り値の型がなければ、式を取らない（`unexpected_return_value`）。 <!-- rule: label-return.value -->
- 呼び出し元がない（コールスタックが空）ときの `return`（値なし）は、実行時は `end` と同じに扱う。戻り値の型を持つラベルは `call` でしか入れず、ロードも呼び出し元のないままそのラベルを始め直さない（[host の 4.6](../host/04-save/06-load.md) の「位置を失ったとき」）ので、値つきの `return` が、呼び出し元なしで実行されることはない。 <!-- rule: label-return.empty-stack -->

### end と、ラベルの末尾

```ebnf
end_stmt = "end" ;
```

- `end` は、台本全体を終わらせる文である。コールスタックに積まれたものがあっても、そこへは戻らず、VM は `Yield::End` を返す。 <!-- rule: end.ends-script -->
- ラベルの末尾（最後の文）まで進んだとき：
  - `call` で呼ばれていれば、呼び出し元へ戻る（`return` と同じ）。戻り値の型があるラベルは、末尾に達する前に必ず `return` しなければならない（そうでなければ、コンパイルエラー `missing_return`）。末尾に達しうるかは、`return`・`end`・`break`・`continue` と、文として書いた戻らない呼び出し（`todo()`・戻り値の型が `!` の `fn` とラベルの呼び出し。[3.1](03-items/01-functions.md)）を終わりとみなして、文の流れから決める。`else` のある `if` は、どの枝も末尾に達しなければ達しない。`while true` は、`break` がなければ達しない。 <!-- rule: label-end.called -->
  - 呼び出し元がない（コールスタックが空）なら、実行時は `end` と同じに扱う。 <!-- rule: label-end.empty-stack -->
- 戻り値の型に `!` と書いたラベル（`label over() -> ! { … end }`）は、呼び出し元へ戻らない。`fn` と同じく、末尾に達しうるか `return` があれば `never_returns`（[3.1](03-items/01-functions.md)）。`call over()` は、文として、抜けるものとして数える。 <!-- rule: label-end.never -->
- コンパイル時、次のすべてに当てはまるラベルは、警告 `label_falls_through`（引数 `name`）にする（書き忘れの発見のため）。
  - 戻り値の型を持たない（持つ場合は `missing_return` か `never_returns` が出る）。 <!-- rule: fall-through.no-return-type -->
  - どのラベルからも `call` されていない（ほかのモジュールからのものも数える）。 <!-- rule: fall-through.not-called -->
  - 開始ラベルでない（下記）。 <!-- rule: fall-through.not-entry -->
  - テスト（`#[test]`。[3.11](03-items/11-tests.md)）でない。 <!-- rule: fall-through.not-test -->
  - 末尾に達しうる（`return`・`end` で終わらない）。 <!-- rule: fall-through.reaches-end -->
- 開始ラベルは、ホストが、コンパイルの設定（`CompileOptions::entry_labels`）に、`モジュール::ラベル` で渡す（モジュールが 1 つだけなら、ラベルの名前だけでもよい）。外から開始するラベルは、どこからも呼ばれないので、渡さないと、警告になる。渡す値は、`VmConfig::start`（[10.5](10-labels.md#105-開始位置)）と同じにする。 <!-- rule: entry.entry-labels -->
- `entry_labels` が空（指定なし）のときは、名前が `start` のラベルを、開始ラベルとして対象から外す（`VmConfig::start` の既定が `start` なので）。1 つでも渡したときは、渡したものだけを外す（`start` も、渡さなければ対象になる）。 <!-- rule: entry.default-start -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`label_falls_through`](13-diagnostics/07-codes-modules.md) | 警告 | どこからも `call` されず、開始ラベルでもないラベルが、末尾へ達しうる |
| [`missing_return`](13-diagnostics/05-codes.md) | エラー | 戻り値の型があるラベル・`fn` が、`return`（`fn` では末尾の式も）で返さずに末尾へ達しうる |
| [`missing_return_value`](13-diagnostics/05-codes.md) | エラー | 戻り値の型があるラベル・`fn` の、値のない `return` |
| [`never_returns`](13-diagnostics/05-codes.md) | エラー | 戻り値の型が `!` の `fn`・ラベルに、`return` があるか、末尾に達しうる |
| [`type_mismatch`](13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unexpected_return_value`](13-diagnostics/05-codes.md) | エラー | 戻り値の型がないラベル・`fn` の、値のある `return` |

### Rust との違い

- `end` は Yomi に固有（台本の実行を終える）。

## 10.5 開始位置

台本は、ホストが指定した開始ラベルから始まる。

- 台本の開始ラベルは、ホストが指定する（`VmConfig::start`。[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限)）。`モジュール::ラベル` と書く。モジュールが 1 つだけのときは、ラベルの名前だけでもよい。 <!-- rule: entry.host-start -->
- 開始ラベルが引数を持つときは、すべての引数に既定値がなければならない（既定値で始める）。既定値のない引数があれば、VM を作るときの実行時エラー（`arg_count`）、ブロックを受け取るラベル（[10.3](10-labels.md#103-ブロックを受け取るラベル)）は `entry_not_callable`。引数を渡して始めるときは、ホストが `start_label` を使う（[host の 1.4b](../host/01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）。 <!-- rule: entry.args-defaults -->
- 名前が `start` のラベルが開始ラベル（コンパイルの設定の `entry_labels` にあるもの。`entry_labels` を渡さないときは、名前が `start` のラベル。[host/01-execution/](../host/01-execution/README.md)）で、既定値のない引数を持つか、ブロックを受け取る（[10.3](10-labels.md#103-ブロックを受け取るラベル)）なら、警告 `start_label_not_startable`（引数 `name`、`reason`：`arguments`・`yields`）。既定の開始ラベル（`start`）のまま VM を作ると、エラーになるため。ほかの名前のラベルは、ホストが `start_label` で引数を渡して始めることがあるので、警告しない。 <!-- rule: entry.start-name -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`entry_not_callable`](13-diagnostics/08-runtime-codes.md) | エラー | そのラベル・`fn` は、ホストから始められない・呼べない |
| [`start_label_not_startable`](13-diagnostics/07-codes-modules.md) | 警告 | 開始ラベルである `start` という名前のラベルが、既定値のない引数を持つ（`reason` は `arguments`）か、ブロックを受け取る（`yields`） |

### Rust との違い

- Rust の `main` に当たる。ホストが開始のラベルを選ぶ。

## 10.6 ラベルの値

ラベルの名前は、値として変数・フィールド・引数・`list` などに入れられる。人物ごとの会話・クエストごとの進行のように、どのラベルを動かすかをデータの側に持てる。

```yomi
struct Npc { name: str, talk: label(int) }

label elder(favor: int) {
    @ui::say("よく来た。${favor} 回目じゃな")
    return
}

label smith(favor: int) {
    @ui::say("いらっしゃい")
    return
}

const NPCS: list<Npc> = [
    Npc { name: "長老", talk: elder },
    Npc { name: "鍛冶屋", talk: smith },
]

save var next: Option<label(int)> = None

label start {
    for npc in NPCS {
        call npc.talk(3)
    }
    next = Some(elder)
    if let Some(talk) = next {
        call talk(4)
    }
    end
}
```

- **型**：`label(引数の型, …) -> 戻り値の型`（[4.1](04-types/01-overview.md)）。`-> 型` を省くと、戻り値のないラベル（`-> ()`）。`fn(…)` とは違う型で、互いに渡せない（`type_mismatch`）。 <!-- rule: label-value.type -->
- **値**：ラベルの名前を、`(` を付けずに書くと、そのラベルの値になる（`elder`・`talk::elder`）。同じ名前の変数・`const`・`fn` があれば、そちらを指す。`pub` のないラベルは、ほかのモジュールから値にできない（呼び出しと同じ）。 <!-- rule: label-value.value -->
- 値にできるのは、ブロックを受け取らないラベル（[10.3](10-labels.md#103-ブロックを受け取るラベル)）。受け取るラベルはエラー（`label_not_value`。引数 `name`）。引数の既定値は、値の型に残らない。 <!-- rule: label-value.no-block-labels -->
- **呼び出し**：`call 場所(引数)` と `spawn 場所(引数)`（[11.4](11-stops-fibers/04-fibers.md)）。場所は、ラベルの型の変数・`const` と、そのフィールド・要素（`call npc.talk(3)`・`call steps[i]()`・`call talk::NPCS[0].talk(1)`）。
  - 同じモジュールに同じ名前のラベルがあれば、ラベルを呼ぶ。 <!-- rule: label-value.call.label-first -->
  - 引数は、位置で、すべて書く（数が違えば `arg_count`、型が違えば `arg_type_mismatch`、名前つきの引数は `unknown_argument`）。ブロックは渡せない（`unexpected_label_block`）。 <!-- rule: label-value.call.args -->
  - 場所の値がラベルの型でなければ、エラー（`type_mismatch`）。場所の式は、引数より先に計算する。 <!-- rule: label-value.call.type -->
- `fn` の中では、値を読む・渡す・返すことはできるが、`call`・`spawn` はできない（`not_allowed_in_fn`）。 <!-- rule: label-value.in-fn -->
- **置ける場所**：名前のある `fn` の値と同じで、`save var`・`persistent var`・`const` にも置ける（[3.3](03-items/03-module-variables.md)）。セーブには `モジュール::ラベル` の名前で入る。ロードで、その名前のラベルがない・型が合わないときの扱いも、`fn` の値と同じ（[host の 4.3](../host/04-save/03-body.md)）。 <!-- rule: label-value.where -->
- `==`・`!=`・`map` のキーには使えない。`${}` に埋め込むと `<label>`（[4.3](04-types/03-values.md)）。 <!-- rule: label-value.no-compare -->
- 値にしたラベルは、呼ばれているものとして数える（`label_falls_through` の警告を出さない）。ラベルの遷移の一覧（[host の 13.9](../host/13-source-map.md#139-ラベルの遷移の一覧programlabel_transitions)）では、値の呼び出しの行き先を、値として使われていて型が同じラベルのすべてとする。 <!-- rule: label-value.counts-as-called -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`arg_type_mismatch`](13-diagnostics/05-codes.md) | エラー | 呼び出しの引数の型が合わない |
| [`label_not_value`](13-diagnostics/07-codes-modules.md) | エラー | ブロックを受け取るラベルを値として使った |
| [`not_allowed_in_fn`](13-diagnostics/05-codes.md) | エラー | `fn` の中の `call`・`spawn` など |
| [`type_mismatch`](13-diagnostics/05-codes.md) | エラー | 型が合わない |

### Rust との違い

- Rust に同じものはない。`fn` ポインタに当たるが、指す先が途中で止まれるので、型を分けて `call`・`spawn` で呼ぶ。
- その場で書くラベル（止まるラムダ式）はない。型引数・メソッド・トレイトでラベルを扱うこともできない。
