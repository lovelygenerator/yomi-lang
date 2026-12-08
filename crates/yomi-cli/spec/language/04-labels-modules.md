# 4. ラベルとモジュール

## 4.1 モジュール

- 1 つのファイル（`.yomi`・`.script.yomi`）が、1 つのモジュールである（1 章）。
- モジュールの名前（パス）は、探すディレクトリからの相対パスの、ファイル名の最初の `.` から後ろ（`.yomi`・`.script.yomi`）を除いたもので、区切りを `::` にする。`story/ch1.yomi` と `story/ch1.script.yomi` は、どちらも `story::ch1`、ルート直下の `main.yomi` は `main`。パスの各語は、識別子の規則（1.5）に従う（日本語も使える）。識別子にならない語、予約語（`label` `float` など）と同じ語は、エラー（`invalid_module_name`。ディレクトリの名前が識別子でなければ、その下のファイルがこのエラーになる）。名前は、NFC に直して扱う（ファイルシステムによって、ファイル名の正規化の形が違うため。1.5）。
- 同じ名前のモジュールが複数あれば、エラー（`duplicate_module`）。ファイルの種類（4.1a）が違っても、名前が同じならエラー（`intro.yomi` と `intro.script.yomi`）。ディレクトリが違えば、ファイル名が同じでも、別のモジュールである（`a/util.yomi` は `a::util`、`b/util.yomi` は `b::util`）。
- セーブ・差し替え表のキー・`seen` と `visited` の文字列・開始位置（4.7）には、パス全体を使う（`story::ch1::start`）。
- モジュールの最上位には、次のものを書ける。

```ebnf
module = { top_item } ;
top_item = use_decl | [ "private" ] decl ;
decl     = identity_decl | save_decl | persistent_decl | const_decl
         | enum_decl | struct_decl | fn_decl | label_decl ;
```

- `use` は、ほかの宣言より前に書く。後ろに書くとエラー（`import_not_first`）。

## 4.1a ファイルの種類

ファイル名の形で、ファイルの種類が決まる。

| ファイル名 | 種類 | 書けるもの |
| --- | --- | --- |
| `名前.yomi` | コア言語 | 台本の構文を除く、すべての文法 |
| `名前.script.yomi` | 台本（`script`） | コア言語の文法と、台本の構文 |
| `名前.migrations.yomi` | セーブの移行（`migrations`） | `min_save_version` と `migrate`（7.4）。モジュールではない |
| `schema/vN.schema.yomi` | 凍結スキーマ（`schema`） | 凍結したスキーマ（7.3）。モジュールではない |
| `名前.DSL名.yomi`（上のほかの名前） | なし | エラー（`unknown_dsl`。引数 `name` は DSL 名） |

- `.yomi` の前の `.` で区切った語を、DSL 名という。DSL は、ファイル名の形で選ぶ、コア言語の上の専用の構文である。今ある DSL は `script`（台本）・`migrations`（セーブの移行）・`schema`（凍結スキーマ）である。
- **台本の構文**は、素の行と引用行（dsl/script/01-lines.md の 1.2・1.3）、行末の安定 ID（1.9、2.7）、選択肢の `「文」`（5.5）である。
- コア言語のファイルに台本の構文を書くと、エラー（`script_syntax_in_core`。引数 `what` は `plain`・`quote`・`id`・`choice_text`）。台本の構文を使うファイルは、`名前.script.yomi` にする。
- コア言語と台本のモジュールは、互いに `use` できる。
- `migrations`・`schema` のファイルは、モジュールではなく、セーブの移行の入力である（7 章）。置き場所は 7.3・7.4 で定める。
- 旧い名前の `migrations.yomi`（探すディレクトリの直下）と `schema/vN.yomi` は、エラー（`legacy_migration_file`。引数 `path`）。それぞれ `名前.migrations.yomi`・`schema/vN.schema.yomi` に名前を変える。
- コアはファイルを読まないので、ホストは、ソースの文字列と一緒に種類を渡す（host/01-execution.md の 1.1a。渡さなければコア言語）。

## 4.2 use

```ebnf
use_decl    = "use" import_tree ;
import_tree = import_path [ "as" identifier ]
            | [ import_path "::" ] "{" import_tree { "," import_tree } [ "," ] "}" ;
import_path = identifier { "::" identifier } ;
```

- `use story::ch1` のように、ほかのモジュールを参照する。標準パッケージ（`yomi-std` の `audio` `flow` `image` `input` `math` `screen` `text`）は、`use std::audio` のように、名前空間 `std` を付けて `use` する。名前空間を持つパッケージ（`yomi-sketch` の `gfx`・`frame` など。host/03-packages.md の 3.1）は、`use sketch::gfx` のように、その名前空間を付けて `use` する。ホストが作るパッケージは、ふつう名前空間を持たず、`use ui` のように、名前だけで `use` する。
- `{ }` で、複数の名前を 1 行にまとめて書ける。パスの前半を共通にでき、入れ子にでき、末尾のカンマを許す（Rust の `use` と同じ形）。1 行に収める（複数行には分けられない）。`use story::{ch1, part::{a, b}}` は、`use story::ch1`・`use story::part::a`・`use story::part::b` と同じ。`{ }` が空のとき、`{ }` の入れ子が深すぎる（16 段を超える）ときは、構文エラー。
- `use` したモジュールは、パスの最後の 1 語で使う（`use story::ch1` のあとは `jump ch1::start`、`ch1::favor`）。`as` で別名を付けると、別名で使う（`use story::ch1 as c` のあとは `c::start`）。自分のモジュールの名前も、パスの最後の 1 語である（`story::ch1` の中では `ch1::n`）。
- 別名は、`a::util` と `b::util` のように、最後の 1 語が同じモジュールを両方 `use` するときに使える。パッケージ（標準パッケージを含む）には別名を付けられない（`package_alias`）。標準パッケージ・名前空間を持つパッケージは、`use std::audio` のあと `audio::play(…)`、`use sketch::gfx` のあと `gfx::circle(…)` と、名前だけで使う。
- パッケージとモジュールの名前（パス）が同じになったら、エラー（`duplicate_module`）。名前空間を持つパッケージは、`名前空間::名前` の全体が同じときだけ（`sketch/gfx.yomi` と `sketch::gfx`）。名前空間の語で始まる、ほかのモジュール（`sketch.yomi`・`sketch/util.yomi`）は使える。名前空間を持つパッケージ（標準パッケージを除く）の名前と同じ名前のモジュール（`frame.yomi` と `sketch::frame`）も使える（`use` のパスが違う）。両方を `use` すると、`duplicate_import`。ホストが宣言した変数・登録した型・コマンドの旧名（別名）の名前の前半（`ui::text_speed` の `ui`、`game::Chara` の `game`）も、パッケージと同じに、`use` する名前になる。
- `use` したものは、`@audio::play("bgm", "x")`、`text::len(s)`、`chapter2::start` のように、名前を付けて使う。
- `use` していないモジュールのラベル・変数・型は、使えない（`module_not_imported`。引数 `name` は、台本に書いた最後の 1 語）。存在しないモジュールの `use` は `unknown_module`（引数 `name` は `use` に書いたパス、近いパスがあれば `suggestions`）。
- 自分のモジュールの名前を付けた参照（`main::score`、`jump main::back`）は、`use` なしで書ける。
- `use` で使う名前（最後の 1 語か別名）が、すでに `use` した名前と重なると、エラー（`duplicate_import`。`as` で別名を付けられる）。自分のモジュールの名前と重なる（自分自身の `use` を除く）ときは、エラー（`duplicate_name`）。
- `use` したのに、台本のどこでも使っていない名前は、警告（`unused_import`。引数 `name` は `use` に書いたパス）。エラーがあるときは、使用の記録が途中で切れるので、出さない。
- `use` で使う名前と同じ名前の変数・ラベル・引数・`let` は、エラー（`duplicate_name`）。パッケージの名前と同じ名前でも、同じ（`use` の有無によらない）。
- `std` は、標準パッケージの名前空間なので、モジュールの名前（パスの最初の語）に使えない（`invalid_module_name`。`std/` ディレクトリの下のファイルも同じ）。標準パッケージを `std::` なしで `use` する（`use audio`）と、`unknown_module`（`suggestions` の先頭が `std::audio`）。名前空間を持つパッケージを名前空間なしで `use` したときも同じ（`use gfx` は、`suggestions` の先頭が `sketch::gfx`）。`std` 以外の名前空間は、モジュールの名前に使える（上）。
- `migrations`、`v` に数字が続く名前（`v2` など）、`schema` も、モジュールの名前（パスの最初の語）に使えない（`invalid_module_name`。7.3・7.4）。
- `use` で指定した名前が、モジュールにもパッケージにもなければ `unknown_module`（引数 `name`、近い名前があれば `suggestions`）。パッケージの名前を `use` せずに使うと `module_not_imported`。
- `use` したモジュールで宣言された identity は、名前だけで引用行に使える（2.3）。
- 循環する `use`（`ep1` が `ep2` を、`ep2` が `ep1` を `use` する）を許す。宣言（ラベル・identity・型・変数）は、すべてのモジュールを読み込んでから解決するので、読み込みの順序には依存しない。
- 旧い書き方の `import パス`（モジュールの最上位の行頭）は、エラー（`legacy_import`）。案内に従って `use` に直す。

## 4.2b 名前空間をたどる参照（`::`）

```ebnf
path = identifier { "::" identifier } ;
```

- パッケージ・モジュール・型の中の名前は、`::` でたどって書く。`.` は、値のフィールドとメソッド（メソッド形式の呼び出しを含む。3.2）にだけ使う。
  - パッケージの関数・コマンド：`text::len(s)`・`@audio::play("bgm")`
  - パッケージのソースのラベル・`fn`（host/03-packages.md の 3.1a）：`call log::span("支払い") {`
  - モジュールのラベル・変数・`fn`・定数・型：`jump ch1::start`・`ch1::favor`・`ch1::Item`
  - ホストが宣言した変数・登録した型：`ui::text_speed`・`game::Chara`
  - `enum` のバリアント：`Mood::Happy`・`Mood::Gold(10)`・`ch1::Mood::Happy`・`game::Mood::Angry(2)`・`Ordering::Less`（型から決まる位置では、名前だけでも書ける。3.2）
- パスの最初の語は、`use` した名前（最後の 1 語か別名）・自分のモジュールの名前・型の名前のどれか。
- 名前空間をたどる参照を `.` で書くと、エラー（`legacy_path_dot`。引数 `written` は書いた形、`suggestion` は `::` で書いた形）。値のフィールドとメソッドの `.` は、このエラーにならない。
- 名前を表示するところ（診断・LSP・REPL・デバッガ）も、`::` で書く。


## 4.3 ラベル

```ebnf
label_decl = "label" identifier [ "(" [ param { "," param } ] ")" [ "->" type ] ] [ yields ] block ;
yields     = "yields" [ "(" type { "," type } ")" ] ;                (* 4.5a *)
param      = identifier ":" type [ "=" expression ] ;   (* 既定値。3.5 *)
label_path = identifier [ "." identifier ] ;       (* ラベル または モジュール::ラベル *)
```

- ラベルは、台本の流れの単位である。ラベルの中には、引用行・素の行・コマンド・文を書ける。
- 引数と戻り値の型は、書くときは型注釈が必須（`fn` と同じ）。省略すると、引数なし・戻り値なし。引数の既定値と、`call` での名前つきの引数は、`fn` と同じ（3.5）。
- 引数または戻り値の型を持つラベルと、ブロックを受け取るラベル（4.5a）は、`call` でだけ呼べる。`jump` の対象にできない（4.4）。
- 戻り値の型を持つラベルの中では、`jump` を書けない（`jump_in_returning_label`）。`jump` 先のラベルは、戻り値を持たない呼び出し元へ戻ってしまうことがあり、戻り値の型が守れなくなるため。
- ラベルの中の `let` は、そのラベルの中だけで使えるローカル変数である。引数もローカル変数として扱う。
- ラベルの名前は、同じモジュールの中で一意でなければならない。`fn`・変数・identity・型と同じ名前は、エラー。
- モジュールの最上位の宣言（ラベル・`fn`・変数・型・identity）は、すべて、ほかのモジュールから見える（v0 では、公開を限る仕組みを持たない）。

## 4.4 遷移：`jump`

```ebnf
jump_stmt = "jump" label_path ;
```

- `jump` は、現在のラベルを離れて、対象のラベルの先頭へ移る。引数は渡さない。
- 現在のラベルのローカル変数（引数を含む）は、破棄される。
- コールスタック（`call` で積まれたもの）は変えない。`jump` した先で `return` すると、`call` した元へ戻る。
- 対象は、引数も戻り値の型も持たず、ブロックを受け取らない（4.5a）ラベルでなければならない。そうでないラベルへの `jump` は、エラー（`jump_to_callable_label`）。
- 別のモジュールのラベルは、`jump chapter2::start` と書く。そのモジュールを `use` していなければエラー。
- 遷移先のラベルで、前のラベルのローカル変数の名前を使うと、「未宣言」のエラーになる。診断には、「`jump` で破棄された変数かもしれない」というヒントを添える。

## 4.5 呼び出し：`call`

```ebnf
label_call      = "call" label_path "(" [ expression { "," expression } ] ")" [ label_block ] ;
label_block     = "{" [ loop_vars "=>" ] newline { statement } "}" ;      (* 4.5a *)
label_call_stmt = label_call ;                                 (* 戻り値は捨てる *)
```

- `call` は、対象のラベルを呼び、`return` かラベルの末尾で、呼び出しの次の位置へ戻る。
- 引数の数と型は、ラベルの宣言と合わなければエラー（`arg_count`・`type_mismatch`）。引数は、呼ばれたラベルのローカル変数になる。
- `call` は、次の 3 つの位置にだけ書ける。戻り値のないラベルの値を受け取るとエラー（`call_without_value`）。

```
let r = call chapter2::intro(favor)
r = call chapter2::intro(favor)
call chapter2::intro(favor)            // 戻り値を捨てる
```

- `call` は、式の途中には書けない（例：`1 + call f()` はエラー）。呼び出しの途中で停止点（引用行など）での停止が起きるため、セーブできる位置を単純にするための制限。エラー（`call_in_expression`）。
- `call` で積まれたフレーム（呼び出し元の位置とローカル変数）は、セーブに含まれる。
- 引数を持たないラベルも、`call` で呼べる。

## 4.5a ブロックを受け取るラベル

宣言に `yields` を書いたラベルは、呼び出し元から**ブロック**を受け取る。ラベルの中の `yield` 文が、呼び出し元のブロックを実行する。前後の処理を持つラベルで、呼び出し元の止まる処理を包むときに使う。

```ebnf
yield_stmt = "yield" [ "(" [ expression { "," expression } ] ")" ] ;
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
        案内人「夜になった」
    }
    call each_member(party) { m =>
        「${m.name}が来た」
    }
}
```

- **宣言**：`yields` は、引数の `)`（戻り値の型があれば、その後ろ）に書く。`yields(型, …)` は、ブロックへ渡す値の型。`yields` だけなら、値を渡さない。`yields` を書くラベルは、引数がなくても `()` を書く（`label frame() yields {`）。
- **`yield` 文**：ブロックを受け取るラベルの本体（`if`・`while`・`for`・`match`・`choice` の選択肢の中を含む）にだけ書ける。それ以外のラベルに書くとエラー（`yield_outside_yields_label`）。`fn`・ラムダ式・値のブロック・ブロック引数の中では、`not_allowed_in_fn`・`not_allowed_in_value_block`（引数 `what` は `yield`）。`yield(式, …)` の数と型は、`yields` と合わなければエラー（`arg_count`・`type_mismatch`）。`yield` は、呼び出し元のブロックを実行し、ブロックの終わりで、`yield` の次へ進む。何回でも（0 回でも）実行できる。ブロックは値を返さない（`yield` は式に書けない）。
- **呼び出し**：ブロックを受け取るラベルは、`call 名前(引数) {` で行を終え、次の行から `}` の行までをブロックとして呼ぶ（`let`・代入の右辺の `call` も同じ）。値を受け取るときは `{ 名前, … =>`（数は `yields` と同じで、違えば `arg_count`。型は `yields` の型。注釈は書けない）。ブロックを受け取るラベルをブロックなしで呼ぶとエラー（`missing_label_block`。引数 `name`）、ほかのラベルにブロックを書くとエラー（`unexpected_label_block`。引数 `name`）。ブロックは 1 行には書けない。
- **ブロックの中身**：ラベルの本体と同じ行の分類（2.1）で読む（素の行・引用行・停止点・`choice`・`call` などを書ける）。ブロックは呼び出し元のコードで、呼び出し元のラベルのローカル変数と引数を読み書きできる。ブロックの値の名前と、中の `let` は、ブロックの中だけで使える。`end` は書ける。`jump`・`return`、ブロックの外の `while`・`for` への `break`・`continue` は書けない（`not_allowed_in_label_block`。引数 `what` は `jump`・`return`・`break`・`continue`）。
- **停止点**：ブロックの中の停止点は、呼び出し元のラベルの停止点である。安定 ID・本文の差し替えのキー・既読（`seen`）・位置の指紋は、呼び出し元のラベルのものとして扱う（host/04-save/・host/05-texts.md）。同じラベルを何か所から呼んでも、本文の行は増えない。
- **入れ子と再帰**：ブロックの中で、ほかの（同じでもよい）ブロックを受け取るラベルを呼べる。ブロックを受け取るラベルの中から、`call` で自分を呼んでもよい。`yield` で実行されるのは、そのラベルを呼んだ `call` のブロックである。
- 呼び出しの深さ（`max_call_depth`）は、`call` と同じに数える。ブロックの実行は、深さを 1 つ増やす。

### return

```ebnf
return_stmt = "return" [ expression ] ;      (* 3.3 *)
```

- `return` は、`fn` と、ラベルの中で使える。`fn` の中の `return` は、`fn` の呼び出し元へ戻り、`fn` の戻り値の型について、ラベルと同じ検査をする（language/03-statements/ の 3.5）。
- ラベルに戻り値の型があれば、`return` は式を取らなければならず（`missing_return_value`）、型が合わなければエラー（`type_mismatch`）。戻り値の型がなければ、式を取らない（`unexpected_return_value`）。
- 呼び出し元がない（コールスタックが空）ときの `return`（値なし）は、実行時は `end` と同じに扱う。戻り値の型を持つラベルは `jump` の対象にできないので（4.4）、値つきの `return` が、呼び出し元なしで実行されることはない。

### end と、ラベルの末尾

```ebnf
end_stmt = "end" ;
```

- `end` は、台本全体を終わらせる文である。コールスタックに積まれたものがあっても、そこへは戻らず、VM は `Yield::End` を返す。
- ラベルの末尾（最後の文）まで進んだとき：
  - `call` で呼ばれていれば、呼び出し元へ戻る（`return` と同じ）。戻り値の型があるラベルは、末尾に達する前に必ず `return` しなければならない（そうでなければ、コンパイルエラー `missing_return`）。末尾に達しうるかは、`return`・`jump`・`end`・`break`・`continue` を終わりとみなして、文の流れから決める。`else` のある `if` は、どの枝も末尾に達しなければ達しない。`while true` は、`break` がなければ達しない。
  - 呼び出し元がない（コールスタックが空）なら、実行時は `end` と同じに扱う。
- コンパイル時、次のすべてに当てはまるラベルは、警告 `label_falls_through`（引数 `name`）にする（書き忘れの発見のため）。
  - 戻り値の型を持たない（持つ場合は `missing_return` が出る）。
  - どのラベルからも `call`・`jump` されていない（ほかのモジュールからのものも数える）。
  - 開始ラベルでない（下記）。
  - 末尾に達しうる（`jump`・`return`・`end` で終わらない）。
- 開始ラベルは、ホストが、コンパイルの設定（`CompileOptions::entry_labels`）に、`モジュール::ラベル` で渡す（モジュールが 1 つだけなら、ラベルの名前だけでもよい）。外から開始するラベルは、どこからも呼ばれないので、渡さないと、警告になる。渡す値は、`VmConfig::start`（4.7）と同じにする。
- `entry_labels` が空（指定なし）のときは、名前が `start` のラベルを、開始ラベルとして対象から外す（`VmConfig::start` の既定が `start` なので）。1 つでも渡したときは、渡したものだけを外す（`start` も、渡さなければ対象になる）。

## 4.6 変数の参照

- `save var` と `persistent var` は、宣言したモジュールの中では、名前だけで使える。
- ほかのモジュールの変数は、`chapter2::favor` のように、名前を付けて使える。代入もできる（`chapter2::favor += 10`）。
- ホストが宣言した変数は、`use パッケージ` のあとで、`パッケージ名::変数名` と書いて、読み書きできる（host/02-registry.md の 2.7）。`read_only` の変数への代入は、エラー（`assign_to_read_only`。引数 `name`）。
- 初期値は、定数式（language/03-statements/ の 3.4）に限る（モジュールの読み込み順に依存しないようにするため）。

## 4.7 開始位置

- 台本の開始ラベルは、ホストが指定する（`VmConfig::start`。host/01-execution.md の 1.9）。`モジュール::ラベル` と書く。モジュールが 1 つだけのときは、ラベルの名前だけでもよい。
- 開始ラベルが引数を持つときは、すべての引数に既定値がなければならない（既定値で始める）。既定値のない引数があれば、VM を作るときの実行時エラー（`arg_count`）、ブロックを受け取るラベル（4.5a）は `entry_not_callable`。引数を渡して始めるときは、ホストが `start_label` を使う（host/01-execution.md の 1.4b）。
- 名前が `start` のラベルが開始ラベル（コンパイルの設定の `entry_labels` にあるもの。`entry_labels` を渡さないときは、名前が `start` のラベル。host/01-execution.md）で、既定値のない引数を持つか、ブロックを受け取る（4.5a）なら、警告 `start_label_not_startable`（引数 `name`、`reason`：`arguments`・`yields`）。既定の開始ラベル（`start`）のまま VM を作ると、エラーになるため。ほかの名前のラベルは、ホストが `start_label` で引数を渡して始めることがあるので、警告しない。
- 安定 ID の名前空間は、「モジュール + ラベル + ID」。

## 4.8 公開範囲（`private`）

- モジュールの最上位の宣言は、既定で、ほかのモジュールから使える。宣言の前に `private` を書くと、そのモジュールの中だけで使える（`private fn helper() -> int {`・`private label 補助 {`・`private save var n: int = 0`・`private const MAX = 3`・`private struct Note { … }`・`private identity 影 = "影"`）。
- ほかのモジュールの台本から、非公開の宣言を使うと、エラー（`private_item`。引数 `name` は `モジュール名::名前`）。使うとは、名前を書くこと：ラベルへの `jump`・`call`、`fn` の呼び出しと関数の値、変数の読み書き、`const`、identity、型の名前（型注釈・struct のリテラル・バリアント・パターンの型名）。メソッド形式の呼び出し（3.2）では、非公開の `fn` は候補にならない。
- 非公開の型の値は、ほかのモジュールでも、受け取って、そのまま渡せる（型の名前を書かない限り。フィールドを読むことはできない：`private_item`）。
- `use` の前には書けない（`private_not_allowed`。引数 `what` は `use`）。ラベルの中には書けない（`declaration_not_allowed`）。
- `private` は、台本どうしの決まりである。ホスト（開始ラベル・`Vm` の API）・セーブ・REPL（host/07-repl/）からは、これまでどおり使える。

