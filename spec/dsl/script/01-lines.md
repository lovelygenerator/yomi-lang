# 1. 台本DSLの行

台本DSL（`名前.script.yomi`。[language の 9.2](../../language/09-modules/02-file-kinds.md)）は、コア言語の行（[language の 2 章](../../language/02-lines.md)）に加えて、引用行・素の行・安定 ID・本文と、ラベルの遷移 `jump` を持つ。この章は、台本DSLだけが持つ構文と、台本DSLのファイルでコア言語の構文の読み方が変わる所を定める。コア言語のファイルにこれらを書くと、エラー（`script_syntax_in_core`）。

## 1.1 行の判定

台本DSLのファイルの行は、[language の 2.1](../../language/02-lines.md#21-判定の順序) の表の ①〜③ のとおりに判定する（③a は当てはめない）。①〜③に当てはまらない行は、次の順に判定する。

| 順 | 条件 | 分類 |
| --- | --- | --- |
| ④ | 行頭が、使える identity の名前（[language の 2.5](../../language/02-lines.md#25-identity-の宣言)）で、そのすぐ後ろが `「`、または空白を 0 個以上挟んで `"` | identity つきの引用行（[1.2](#12-引用行)） |
| ⑤ | 行頭が `「` で、対応する `」` で行が終わる。または、行頭が `"` で、対応する `"` で行が終わる（後ろに、空白・安定 ID・コメントだけがあってもよい） | identity なしの引用行（[1.2](#12-引用行)） |
| ⑥ | それ以外 | 素の行（[1.3](#13-素の行)） |

```ebnf
script_statement = statement [ stable_id ]       (* statement は language の 5.1。安定 ID は停止型のコマンドの行だけ。`call` の ID は 1.4 *)
                 | quote_line | plain_line       (* 台本DSLのファイルのラベル・ブロックの中の行 *)
                 | jump_stmt ;                    (* 1.7 *)
```

- ④の `「` の「すぐ後ろ」には、空白を挟まない。`"` との間には、半角スペース・タブを挟んでよい（`guide "Hi"`）。 <!-- rule: script-line.quote-adjacent -->
- ③a（`@` なしの呼び出しの文）は、台本DSLのファイルには当てはめない。その形の行（`f(x)`・`it.next()`）は素の行である。ただし、受け手を書き換える組み込みのメソッドの文（`xs.push(x)`。[language の 5.3](../../language/05-statements/03-assign.md)）は、文として読む。呼び出しの文は `@` を付けて書く（`@f(x)`・`@assert(x > 0)`）。 <!-- rule: script-line.bare-call -->
- 全角スペースだけの行は、空行ではなく、本文の一部（字下げ。[1.5](#15-本文)）として素の行になる（停止点になる）。 <!-- rule: script-line.fullwidth-space-line -->
- 行頭が `\` の行は、[1.5](#15-本文) の「行頭の `\`」による。 <!-- rule: script-line.leading-backslash -->
- **補足**：`choice { }` の中の選択肢の行は、この表ではなく、選択肢の文法で読む（[1.6](#16-コア言語の構文の台本dslでの違い)）。選択肢の行は `」` で終わらないため、⑤では判定できないからである。

### 診断

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`script_syntax_in_core`](../../language/13-diagnostics/07-codes-modules.md) | エラー | コア言語のファイルに、台本DSLの構文を書いた（`what` は `plain`・`quote`・`id`・`choice_text`・`jump`・`once`） |

## 1.2 引用行

引用行は、話し手（identity）と台詞を書く行である（`案内人「おはよう」`・`guide "Good morning."`）。

```ebnf
quote_line    = [ identity_name ] quoted_text [ stable_id ] ;
identity_name = name_path ;            (* 使える identity の名前、または モジュール::名前 *)
quoted_text   = "「" { body_char | body_escape | interpolation } "」"
              | '"' { body_char | body_escape | interpolation } '"' ;
```

- 本文は、`「…」` と `"…"` の 2 つの形で書ける（`案内人「おはよう」`・`guide "Good morning."`）。2 つは、本文の区切りと、渡す本文（[2.4](02-sugar.md#24-本文)）だけが違い、ほかの規則（`${式}`・本文のエスケープ・複数行・安定 ID・`」` や `"` の後ろの文字）は同じである。 <!-- rule: script-quote.two-forms -->
- `「` と `」` は、入れ子を数えて対応づける。`\「` と `\」` は数えない。 <!-- rule: script-quote.bracket-nesting -->
- `"` は入れ子を数えず、開きの `"` の後ろで最初の `"` を閉じとする。`\"` と、`${式}` の中（式の中の文字列リテラル）の `"` は数えない。`"` の中の `「` `」` は、ただの文字である。 <!-- rule: script-quote.double-quote -->
- 引用行は、集めるブロック（[language の 8.1](../../language/08-block-args.md)）の中にも書ける（[1.6](#16-コア言語の構文の台本dslでの違い)）。 <!-- rule: script-quote.in-collect-block -->
- 引用行と素の行は止まるので、先頭に `&mut 場所` を書いた `for`・`if let`・`while let`・`match` の本体（[language の 5.4](../../language/05-statements/04-conditions.md)）には書けない（`stop_in_mut_head`。引数 `what` は、素の行が `plain`、引用行が `quote`）。 <!-- rule: script-quote.no-mut-ref -->
- 対応する `」`（`"` の形では閉じの `"`。以下同じ）は、同じ行でも、後の行でもよい（複数行の引用行）。複数行の引用行は、`「` から対応する `」` までを 1 つとする。続けて読む行は、最初の行を除いて 256 行までとする。中の括弧は数えない（[language の 2.7](../../language/02-lines.md#27-式の継続複数行の式) の対象ではない）。 <!-- rule: script-quote.closing -->
- 複数行の引用行では、ソース上の改行と、その直後の行頭の空白（半角スペース・タブ）を取り除く。表示上の改行は、本文の `[br]` で書く（本文には `\n` のような改行のエスケープがない。[1.5](#15-本文)）。 <!-- rule: script-quote.multi-line -->
- 引用行の `」` の後ろには、空白と安定 ID と、行末のコメント（`// …`）だけを書ける。安定 ID は、最後の行の末尾に書く。コメントは、`」` か安定 ID の後ろに書く（`案内人「おはよう」 #hello  // あいさつ`）。 <!-- rule: script-quote.after-close -->
- identity つきの引用行で、対応する `」` が見つからないときは、エラー（`unterminated_quote`）。identity なしの `「` で始まる行は、対応する `」` が見つからなければ、素の行として扱う。 <!-- rule: script-quote.unclosed -->
- **identity つきの引用行で、`」` の後ろに、安定 ID とコメントのほかの文字が続く行は、エラー**（`text_after_quote`。例：`案内人「おはよう」と言った。`）。診断では、直し方のヒントを示す（identity を宣言しない名前にする、後ろの文字を引用行に含める、など）。 <!-- rule: script-quote.trailing-text -->
- identity つきの引用行で、`」` の後ろの `#…` が安定 ID の形（[1.4](#14-安定-id)）に読めないとき（例：`案内人「い」 #A`・`案内人「い」 #`）も、`invalid_stable_id` ではなく、同じ `text_after_quote` になる。 <!-- rule: script-quote.bad-id -->
- identity なしの引用行（⑤）で、`」` の後ろに、安定 ID とコメントのほかの文字が続く行は、素の行として扱う（素の行の途中の `//` は本文。例：`「…」と案内人が言った。`・`"Hi," she said.`）。行の全体が `"…"` の素の行を書くときは、行頭に `\` を付ける（`\"Run!"`。[1.5](#15-本文)）。 <!-- rule: script-quote.no-identity-trailing -->
- 本文は、Yomi が解釈しない。文字列として、束縛されたコマンドに渡す（[2.4](02-sugar.md#24-本文)）。 <!-- rule: script-quote.body-opaque -->

### 話し手（identity）

- 使える identity（[language の 2.5](../../language/02-lines.md#25-identity-の宣言)）は、名前だけで話し手に書ける（`案内人「おはよう」`）。④の判定に使う。 <!-- rule: script-identity.usable -->
- 同じ名前の identity が、複数の `use` 先にあって曖昧なときは、エラー（`ambiguous_identity`）。診断のヒントで、`モジュール::名前` の形（`chapter1::案内人「おはよう」`）を示す。この形は、曖昧でないときも書ける。 <!-- rule: script-identity.ambiguous -->
- 同じモジュールで宣言した identity は、`use` 先の同じ名前の identity より優先する（曖昧にならない）。 <!-- rule: script-identity.own-first -->
- `use` 先の identity の名前が、自分のモジュールの変数・ラベルの名前と同じでも、エラーにしない。identity として読まれるのは、行頭が `名前「`（または `名前 "`）の形のときだけ。 <!-- rule: script-identity.name-clash -->
- 再公開した identity（`pub use cast::{門番, 案内}`。[language の 9.5](../../language/09-modules/05-visibility.md)）も、`use` したモジュールで、名前だけで話し手になる。 <!-- rule: script-identity.re-exported -->
- `use` の書き方と場所は、話し手の読み方を変えない。`crate::`・`super::`・`self::` で始まるパス、`as` の別名（`use game::cast as c` の `c::門番「…」`）、再公開したモジュール（`facade` の `pub use game::cast` を使う `use facade::cast`）でも、話し手になる。本体の中の `use` のものは、その `use` より後の行で話し手になる。 <!-- rule: script-identity.use-forms -->
- 表示名は、差し替え表で、引用行の `Identity` の `name` だけ訳せる（[host の 5.2a](../../host/05-texts.md#52a-identity-の表示名とコマンドの訳せる引数)）。 <!-- rule: script-identity.display-name -->
- 話し手に書くことも、identity を使うことに数える。`use` した名前を話し手にだけ書いても `unused_import` にならず（[language の 9.3](../../language/09-modules/03-use.md)）、非公開の identity を話し手に書くと `private_item`（[language の 9.5](../../language/09-modules/05-visibility.md)）。 <!-- rule: script-identity.counts-as-use -->

### 診断

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`ambiguous_identity`](../../language/13-diagnostics/05-codes.md) | エラー | 複数の `use` 先に、同じ名前の identity がある |
| [`text_after_quote`](05-codes.md) | エラー | identity つきの引用行で、`」` の後ろに、空白と安定 ID 以外の文字が続く |
| [`unterminated_quote`](05-codes.md) | エラー | identity つきの引用行・選択肢の文の `「` が、`」` で閉じていない |

## 1.3 素の行

素の行は、話し手のない地の文を書く行である。接頭辞は持たない。

```ebnf
plain_line = plain_text [ stable_id ] ;
plain_text = ? 1.1 の④⑤に当たらない行の、行末の安定 ID とコメントを除いた本文 ? ;
```

- ⑥に当てはまった行は、素の行とする。 <!-- rule: script-plain.fallback -->
- 未宣言の名前の後に `「`（または空白と `"`）が続く行（例：`門番「おはよう」`・`Bob "Hi"`）は、素の行である。 <!-- rule: script-plain.undeclared-speaker -->
- 未宣言の名前が、宣言済みの identity に近い綴りのときは、警告（typo 警告。`identity_typo`）を出す。綴りの近さの基準は、[language の 13.4](../../language/13-diagnostics/04-suggestions.md) で定める。 <!-- rule: script-plain.near-identity -->
- 素の行の行末にも、安定 ID を付けられる（[1.4](#14-安定-id)）。多言語化の差し替えのキーになる（[host/05-texts.md](../../host/05-texts.md)）。 <!-- rule: script-plain.stable-id -->
- **代入文と読まれる行**：名前 + 代入演算子の形で始まる行（例：`朝 = 昼のはじまり`）は、文の行（[language の 2.6](../../language/02-lines.md#26-文の行)）として読まれる。素の行にするには、`=` を `\=` と書く（`朝 \= 昼のはじまり`）。全角の `＝`（`U+FF1D`）は代入演算子ではないので、そのまま書ける。行頭が予約語などで始まる素の行は、行頭に `\` を付けて書く（[1.5](#15-本文)）。 <!-- rule: script-plain.assignment-like -->
- 行頭が `true`・`false`・`Self` の行は、ラベルの中では文として読めず、`unexpected_token`（`fn` の本体・ブロック引数の中では式の行。[language の 2.6](../../language/02-lines.md#26-文の行)）。複数行の値のブロックの最後の項目の行は、値の式として読む（`let x = if c {` … `true` … `}`）。 <!-- rule: script-plain.literal-head -->
- **`@` の付け忘れ**：素の行の全体（行末の安定 ID を除く）が、`名前(…)`・`パス::名前(…)` の形で、その名前が、その場で呼べる `fn`（[language の 3.1](../../language/03-items/01-functions.md)）か、副作用型・停止型のコマンド（[language の 2.2](../../language/02-lines.md#22-コマンド行)）か、文として呼ぶ組み込み関数（`assert`・`assert_eq`・`assert_ne`・`todo`。[language の 12.8](../../language/12-builtins/08-functions.md)）に当たるときは、`@` の付け忘れとみて、警告 `possible_missing_at`（引数 `name`）を出す（`fn` の本体の中の素の行も同じ。`not_allowed_in_fn` と一緒に出す）。本文として書くときは、行頭に `\` を付ける（[1.5](#15-本文)）と、警告は出ない。 <!-- rule: script-plain.missing-at -->
- **打ち間違えた文**：素の行（行末の安定 ID を除く）が次のどちらかの形のときは、打ち間違えた文とみて、警告 `possible_mistyped_statement`（引数 `name` は行頭の語、`suggestions` は近い予約語）を出す。行は素の行のままで、本文として表示される。本文として書くときは、行頭に `\` を付ける（[1.5](#15-本文)）と、警告は出ない。
  - 行頭が、その場で読める変数か定数の名前で、空白を除いた次の文字が演算子の記号（`+` `-` `*` `/` `%` `=` `<` `>` `!` `&` `|` `^`）である（`gold + = 1`・`n ++`）。 <!-- rule: script-plain.variable-head -->
  - 行頭の語が、予約語ではない ASCII の語で、文の予約語（[language の 1.5](../../language/01-lexical.md)）に綴りが近いか（基準は [language の 13.4](../../language/13-diagnostics/04-suggestions.md)）、隣り合う 2 文字を入れ替えると文の予約語になり、行がその語だけであるか、次の語が、その場で読める変数・定数か、このモジュールの `fn`・ラベルの名前である（`retrun`・`retrun gold`・`jmup shop`・`edn`）。 <!-- rule: script-plain.ascii-word-head -->
- ラベルの中の、Rust だけの書き方に見える行（`println!("…")`・`#[…]`・`unsafe {`）も素の行である。`fn` の本体の中では `rust_only_syntax`（[language の付録 A](../../language/appendix-omitted.md)）。 <!-- rule: script-plain.rust-like -->
- `.` で始まる行も素の行である。行頭の `.` で前の行の式を続けられる（[language の 2.7](../../language/02-lines.md#27-式の継続複数行の式)）のは、`fn` の本体の中だけ。 <!-- rule: script-plain.leading-dot -->
- 前置の待ちの形の行（`join h`・`recv rx`）は素の行である（英語の本文 `join us` と見分けられないため）。文では `h.join()`・`rx.recv()` と書く。`let x = join h` のような右辺と、`match join h {` のような対象には書ける（[language の 11.4](../../language/11-stops-fibers/04-fibers.md)）。 <!-- rule: script-plain.prefix-wait -->
- ほかの言語の書き方に見える行（`await h`・`val x = 1`・`def f(…) {`）も素の行である（`var x = 1` のように予約語で始まる行は、素の行にならない。[1.5](#15-本文)）。`fn` の本体の中では `foreign_syntax`（[language の付録 A](../../language/appendix-omitted.md)）。 <!-- rule: script-plain.other-language -->
- `it.next()` だけの行（[language の 12.7](../../language/12-builtins/07-iter.md)）も素の行になる。値を捨てて進めるときは、`@it.next()` か `let _ = it.next()` と書く。 <!-- rule: script-plain.iter-next -->

### 診断

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`identity_typo`](05-codes.md) | 警告 | 未宣言の名前の後ろに `「` が続く素の行で、近い綴りの identity がある |
| [`possible_mistyped_statement`](05-codes.md) | 警告 | 素の行が、打ち間違えた文（変数 + 演算子、予約語に近い語）に見える |
| [`possible_missing_at`](05-codes.md) | 警告 | 台本DSLのファイルの素の行（`fn` の中も）が、`@` を付け忘れた呼び出し（`名前(…)`）に見える |
| [`unexpected_token`](../../language/13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |

## 1.4 安定 ID

安定 ID（`#名前`）は、停止点になる行と `call` に付ける名前である。本文の差し替え（多言語化）のキーと、台本を書き換えたあとのセーブの位置の解決に使う。

```ebnf
stable_id = "#" id_char { id_char } ;      (* 1〜32 文字 *)
script_select_arm = [ "let" pattern "=" ] select_command [ stable_id ] [ "if" expression ] "=>" ( block | script_statement ) [ "," ] ;
script_label_call = "call" target call_args ( [ "?" ] [ stable_id ] | [ stable_id ] label_block ) ;   (* 台本DSLのファイルの label_call（language の 10.2） *)
id_char   = "a" … "z" | "0" … "9" | "_" ;
```

- 長さは 1 文字以上 32 文字以下とする。 <!-- rule: stable-id.length -->
- 同じラベルの中で一意でなければならない。重複はエラー（`duplicate_stable_id`）。 <!-- rule: stable-id.unique -->
- 本文の途中の `#` は、本文の一部である。素の行・引用行の行末が、空白 + 安定 ID の形のときは、安定 ID として読む。本文の末尾に `#` と英数字を置きたいときは、`\#` と書く（[1.5](#15-本文)）。 <!-- rule: stable-id.hash-in-body -->
- 安定 ID の形に読めない `#…`（大文字・`#` だけ・`#` の後ろの空白など）は、identity つきの引用行の `」` の後ろでは `text_after_quote`（[1.2](#12-引用行)。例：`案内人「い」 #A`）、選択肢の文・`@` のコマンドの行の末尾・`call` の後ろでは `invalid_stable_id` になる。 <!-- rule: stable-id.malformed -->

### 付けられる行と、付ける位置

安定 ID を付けられる行は、次の 6 種類である。どれも、行の中の決まった位置に `#id` を書く。ツール（`yomi assign-ids`。[host の 5.10](../../host/05-texts.md#510-安定-id-の自動付与assign-ids)）は、ID のないこれらの行に、同じ位置へ自動の ID を書き足す。

| 行 | ID を書く位置 | 例 |
| --- | --- | --- |
| 素の行（[1.3](#13-素の行)） | 本文の終わり（行末の空白の前） | `おはよう #a3f9k2` |
| 引用行（[1.2](#12-引用行)） | 閉じの `」`・`"` の直後（複数行の引用行は、最後の物理行） | `案内人「おはよう」 #b8x2m1`・`guide "Hi" #c4k9p0` |
| 選択肢の文（[1.6](#16-コア言語の構文の台本dslでの違い)） | `=>` の直前（`once`・`if` の後ろ） | `「はい」 if ok #yes => …`・`"Yes" #yes => …` |
| 停止型コマンドの行（[language の 2.2](../../language/02-lines.md#22-コマンド行)・[language の 2.3](../../language/02-lines.md#23-コマンドの戻り値を受ける)） | 呼び出しの `)` の直後。`?` があればその後ろ（複数行の呼び出しは、最後の `)` の直後。[language の 2.7](../../language/02-lines.md#27-式の継続複数行の式)） | `@flow::wait(1.5) #pause`、`let n = @input::text("名前", "", 8) #name` |
| `select` の停止型コマンドの腕（[language の 11.6](../../language/11-stops-fibers/06-select.md)） | 呼び出しの `)` の直後（`if`・`=>` の前） | `@flow::wait(5.0) #timeout => …` |
| `call`（[language の 10.2](../../language/10-labels.md#102-呼び出しcall)） | 呼び出しの `)` の直後。`?` があればその後ろ。ブロックを渡すときは `{` の前 | `call shop(30) #buy`、`let item = call load_item(id)? #load`、`call each_member(party) #members { m =>` |

- `select` の腕の ID は、`select` を書いたラベルの停止点の ID である。ID を付けた腕は、引数の式を書き換えても、ロードのとき同じ腕として続く。 <!-- rule: stable-id.select-arm -->
- `call` の ID は、`call` を書けるどの位置（文・`let` と `=` の右辺・`return` の値・`match` などの対象）でも書ける。呼び出した先で止まっているセーブが、呼び出し元のどの `call` へ戻るかを決める名前で（[host の 4.4](../../host/04-save/04-position.md)）、ID を付けた `call` は、引数や呼び出し先の書き方を直しても、ロードのとき同じ呼び出しとして続く。停止点ではないので、本文の差し替えのキー・既読（`seen`）・`once` には使わない。同じラベルの停止点の ID と、重なってはならない（`duplicate_stable_id`）。 <!-- rule: stable-id.call -->
- `spawn` には付けられない（下の「`jump` などの文」と同じ）。 <!-- rule: stable-id.not-on-spawn -->
- 副作用型のコマンドの行に付けると、`stable_id_not_allowed`（`reason` は `effect`。`fn` を呼ぶ行は `fn`）。 <!-- rule: stable-id.not-on-effects -->
- `once` を付けた選択肢には、ID が要る（ないと `once_without_id`。[1.6](#16-コア言語の構文の台本dslでの違い)）。この欠落だけが原因のコンパイルエラーなら、ツールが、ほかの行と同じ位置（`=>` の直前）へ ID を書き足して直せる。 <!-- rule: stable-id.once-needs-id -->
- `choice { }` の文そのもの・`jump` などの文には、付けられない（付けると `unexpected_token`）。 <!-- rule: stable-id.not-on-statements -->
- 自動の ID は、`#` と小文字英数字（`a`〜`z`・`0`〜`9`）6 文字。同じラベルの中で一意で、すでに書かれている ID と重ならない（同じ ID を別のラベルで使うことはある）。 <!-- rule: stable-id.auto-form -->
- 安定 ID の名前空間は、「モジュール + ラベル + ID」。 <!-- rule: stable-id.namespace -->
- ブロックを受け取るラベル（[language の 10.3](../../language/10-labels.md#103-ブロックを受け取るラベル)）の `call` のブロックの中の行の安定 ID・本文の差し替えのキー・既読（`seen`。4 章）は、呼び出し元のラベルのものとして扱う。同じラベルを何か所から呼んでも、本文の行は増えない。 <!-- rule: stable-id.block-labels -->
- **ID を必須にする**：ホストがコンパイルの設定 `require_text_ids` を有効にしたとき（[host の 5.5](../../host/05-texts.md#55-id-の必須化)）、安定 ID のない素の行・引用行・本文として読む選択肢の文と、訳せる引数を文字列リテラルで書いた `@` のコマンドの行は、エラー（`missing_text_id`。引数 `kind` は `plain`・`quote`・`choice`・`command`）。 <!-- rule: stable-id.required -->
- 位置のハッシュ（[host の 4.4](../../host/04-save/04-position.md)）は、台本の書き方から、書式の違い（空白など）を除いて作り、ID の有無に依存しない。ID を付けても、旧いセーブは、同じ停止点に戻る。 <!-- rule: stable-id.position-hash -->

### 診断

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`duplicate_stable_id`](05-codes.md) | エラー | 安定 ID が、同じラベルの中で重なっている |
| [`invalid_stable_id`](05-codes.md) | エラー | 安定 ID の形が正しくない |
| [`stable_id_not_allowed`](05-codes.md) | エラー | 安定 ID を付けられない行に付いている |
| [`text_after_quote`](05-codes.md) | エラー | identity つきの引用行で、`」` の後ろに、空白と安定 ID 以外の文字が続く |

## 1.5 本文

本文は、引用行・素の行・本文として読む選択肢の文の、表示する文字列である。コードとは別の字句の規則で読む。

```ebnf
body_char   = ? 改行・"\\"・"${" の始まりと、区切り（「」・閉じの "）以外の文字 ? ;
body_escape = "\\" ( "「" | "」" | '"' | "$" | "\\" | "=" | "#" ) ;
```

### 空白とコメント

- 本文の中の全角スペース（`U+3000`）は、本文の一部として残す（コードの中ではエラー。[language の 1.2](../../language/01-lexical.md#12-空白)）。行頭の全角スペース（字下げ）も本文に残し、行頭の半角スペースとタブだけをインデントとして無視する。 <!-- rule: script-text.fullwidth-space -->
- 本文の行では、**行頭**の `//` がコメントである。本文の途中の `//` は、本文の一部とする（例：`https://` を含む素の行）。選択肢と、`match`・`select` の腕の `=>` の後ろに書いた本文の行も同じである（`0 => 詳しくは https://example.com`）。引用行では、閉じの `」`（`"…"` の形では閉じの `"`）と安定 ID の後ろの `//` も、コメントである（[1.2](#12-引用行)）。 <!-- rule: script-text.line-head-comment -->
- 台本DSLのファイルでは、**行頭**（インデントの後ろ）の `/*` だけがブロックコメントの始まりである。本文の途中の `/*` は、本文の一部とする（`//` と同じ）。 <!-- rule: script-text.block-comment -->
- 本文の行の中の文字列リテラル（`${式}` の中）は、行をまたげない。 <!-- rule: script-text.string-in-interpolation -->
- 本文と安定 ID は、Unicode の正規化（[language の 1.4](../../language/01-lexical.md#14-識別子)）をしない。本文の `${式}` の中の識別子は、コードと同じく NFC に直す（位置のハッシュの入力も NFC の形）。 <!-- rule: script-text.normalization -->

### エスケープ

本文の中では、`\` で次の 7 つを書く。

| 書き方 | 意味 |
| --- | --- |
| `\「` | 文字の `「` |
| `\」` | 文字の `」` |
| `\"` | 文字の `"`（`"…"` の引用行の中で、閉じと読ませないために使う） |
| `\$` | 文字の `$` |
| `\\` | 文字の `\` |
| `\=` | 文字の `=`（行頭の「名前 + `=`」を代入文と読ませないために使う。[1.3](#13-素の行)） |
| `\#` | 文字の `#`（行末の安定 ID と読ませないために使う。[1.4](#14-安定-id)） |

- これ以外の `\` の組み合わせは、エラー（`invalid_escape`）。 <!-- rule: script-escape.invalid -->
- **本文には、改行・タブのエスケープがない**（`\n`・`\t` は `invalid_escape`）。文字列リテラル（[language の 1.6](../../language/01-lexical.md#16-リテラル)）とは違う。表示上の改行は、本文に `[br]` などの装飾のマークアップで書き、表示するホスト・パッケージが改行にする。選択肢の文に文字列リテラルの `\n` を使うときは、式（`"…"` 1 つだけでない式）で書く（[1.6](#16-コア言語の構文の台本dslでの違い)。差し替えの対象にならない）。 <!-- rule: script-escape.no-newline-tab -->
- **行頭の `\`**：行頭が `\` で、次の文字が上の 7 つのどれでもない行は、素の行である。この `\` は本文に残さない（例：`\in the room` は、本文 `in the room` の素の行。行頭が予約語・`@` などの行を、素の行として書くために使う）。行頭の `\` に 7 つのどれかが続く行は、素の行で、7 つの規則に従う（`\"Run!"` は、本文 `"Run!"` の素の行）。 <!-- rule: script-escape.leading-backslash -->
- `[tag]` などの装飾のマークアップは、Yomi は解釈しない。そのまま文字列として、束縛されたコマンドに渡す（[2.4](02-sugar.md#24-本文)。ホストが扱う）。 <!-- rule: script-escape.markup-opaque -->
- 本文の中の `${式}` は、変数の埋め込みとして扱う（文字列リテラルと同じ。値の文字列にし方は [language の 12.9](../../language/12-builtins/09-traits.md) の `Display`）。`$` の直後が `{` でないときの `$` は、そのまま文字の `$`（例：`$100`）。`${` を文字にしたいときは `\${` と書く。 <!-- rule: script-escape.interpolation -->

### 診断

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`invalid_escape`](../../language/13-diagnostics/05-codes.md) | エラー | 使えないエスケープ |

## 1.6 コア言語の構文の、台本DSLでの違い

台本DSLのファイルでは、次のコア言語の構文の読み方・既定が変わる。

### 選択肢の文

```ebnf
script_choice_option = ( quoted_text | expression ) [ "once" ] [ "if" expression ] [ stable_id ] "=>" ( block | script_statement ) ;
```

- 台本DSLのファイルの `choice { }`（[language の 11.1](../../language/11-stops-fibers/01-choice.md)）は、選択肢の文を `「…」` で書ける（`「依頼を受ける」 #accept => …`）。選択肢の文を並べた `list<str>` と、同じ並びの安定 ID の `list<Option<str>>` を、束縛されたコマンドに渡す（[2.2](02-sugar.md#22-糖衣の種類と引数の形)）。`「…」` は、書かれた `「` `」` を含めて、そのまま渡す。 <!-- rule: script-choice.sugar -->
- 選択肢の文が `"…"` 1 つだけ（閉じの `"` の後ろが、空白を挟んだ `once`・`if`・安定 ID、または `=>`）のときは、`「…」` と同じ本文として読む（`"依頼を受ける" #accept => …`）。`"` は区切りで、本文に含めずに渡す（引用行と同じ）。本文の規則（`${式}`・本文のエスケープ。`\n` は書けない）に従い、本文の差し替えの対象になる。`"…"` は同じ行で閉じる（複数行にできない）。それ以外の形（`"a" + x`・`f("a")`）は、式である。 <!-- rule: script-choice.single-string -->
- **本文として読む選択肢の文（`「…」`・`"…"` 1 つ）には、`\n`・`\t` を書けない**（`invalid_escape`。[1.5](#15-本文)）。表示上の改行は `[br]` と書き（`「依頼を受ける[br]（報酬 100）」`）、表示するホストが改行にする。差し替え表の訳文も同じ。文字列リテラルの `\n` を使うときは、式で書く（`("依頼を受ける\n（報酬 100）") => …`）。式の選択肢は、差し替えの対象にならない。翻訳する選択肢は、`「…」` か `"…"` 1 つで書く。 <!-- rule: script-choice.text-options -->
- **`once`**：選択肢に `once` を付けると、一度選ばれたら、以降は渡す一覧に含めない。選ばれたかどうかは、セーブの中の状態（ラベルと安定 ID の組の集合）に持つ（永続データには持たない）。ロールバックで、元に戻る。 <!-- rule: script-choice.once -->
- `once` を付けるには、安定 ID が必要。ないときは、コンパイルエラー（`once_without_id`）。コア言語のファイルの `once` は `script_syntax_in_core`（`what` は `once`。[language の 11.1](../../language/11-stops-fibers/01-choice.md)）。 <!-- rule: script-choice.once-needs-id -->
- `once` と `if` は、両方付けられる（`once if 条件`）。両方を満たすときだけ、一覧に含める。すべての選択肢が一覧に含まれないとき（`if` が偽か、`once` が選び済み）は、実行時エラー（`NoChoiceAvailable`）。 <!-- rule: script-choice.once-if -->
- `once` は、`choice { }` の中の選択肢の文法だけで意味を持つ。予約語にはしない（ほかの位置では識別子。[language の 1.5](../../language/01-lexical.md#15-予約語と名前の種類)）。 <!-- rule: script-choice.once-only-here -->
- 選択肢の安定 ID は、束縛されたコマンドへ `ids` として渡され、`once` の状態と `seen`（4 章）の鍵になる。 <!-- rule: script-choice.ids -->
- 式で書いた選択肢の文は、本文の差し替え（[host/05-texts.md](../../host/05-texts.md)）の対象にしない。 <!-- rule: script-choice.expr-not-replaced -->
- 選択肢の本体を 1 行のブロック `{ 文; 文 }` に書くときは、素の行も書ける。 <!-- rule: script-choice.one-line-body -->

```yomi
identity 案内人 = "案内人"
save var gold: int = 50

label start {
    案内人「何を買う？」
    choice {
        「薬草（10 G）」 if gold >= 10 #herb => {
            gold -= 10
            案内人「まいど」
        }
        「やめておく」 once #leave => 案内人「またどうぞ」
    }
    end
}
```

### ラベルの公開

- 台本DSLのファイルのラベルは、`pub` を付けなくても公開である（ほかの台本の `jump`・`call` とホストが開始する先になるため。[language の 9.5](../../language/09-modules/05-visibility.md)）。`pub label` と書いてもよい。ラベル以外の宣言（変数・`fn`・型・identity など）は、`pub` を付けなければ非公開。 <!-- rule: script-label.pub-default -->

### ブロック引数の中の引用行

- 集めるブロック（[language の 8.1](../../language/08-block-args.md)）の中（`if` などの本体の中も含む）に、引用行（`名前「…」`・`「…」`・`名前 "…"`）を書ける。行頭が `"` の行は、文字列の式として読む（identity なしの `"…"` の引用行は、集めるブロックの中では書けない）。引用行は停止点の文で、値を集めない。書ける位置は、[language の 8.1](../../language/08-block-args.md) の「停止点」と同じ規則による。素の行は書けない（式の行と見分けられない。書くと、式として読んだ結果の診断になる）。 <!-- rule: script-block.collect -->
- 行頭の `名前 {`・`パス::名前 {` は素の行なので、ブロック引数の呼び出しを文として書くときは `@名前 { … }`。集めるブロック・関数のブロックの中の行は分類しないので、そのまま書ける。 <!-- rule: script-block.name-brace -->

### 停止点としての本文の行

- 素の行・引用行は、停止型のコマンドの行と同じ停止点である（[language の 11 章](../../language/11-stops-fibers/README.md)）。ラベルの本体と、その中の `if`・`while`・`for`・`each`・`match`・`choice` の本体（1 行の文のブロック `{ 文; 文 }` も。[language の 5.1](../../language/05-statements/01-overview.md)）に書ける。 <!-- rule: script-stop.like-stop-command -->
- 停止点を書けない場所には書けない：`fn` の本体（`not_allowed_in_fn`。[language の 3.1](../../language/03-items/01-functions.md)）、値のブロック（`not_allowed_in_value_block`。[language の 6.5](../../language/06-expressions/05-control.md)）、`defer` の本体（`not_allowed_in_defer`。[language の 5.6](../../language/05-statements/06-defer.md)）。引数 `what` は、素の行が `plain`、引用行が `quote`。 <!-- rule: script-stop.where-not -->
- ファイバーは、本文の行でも切り替わる（[language の 11.4](../../language/11-stops-fibers/04-fibers.md)）。 <!-- rule: script-stop.fibers -->
- 行末の `;`（[language の 5.1](../../language/05-statements/01-overview.md)）は、本文の行では本文の一部である。 <!-- rule: script-stop.semicolon -->
- 式の継続（[language の 2.7](../../language/02-lines.md#27-式の継続複数行の式)）は、本文の行には当てはめない。台本DSLのファイルでは、続きは、最初の行を除いて 256 行までで、超えるとエラー（`unclosed_bracket`。宣言が始まる行では終わらない）。ラベルの宣言の引数は、Yomi 本体のファイルと同じで、行の数に上限はなく、宣言が始まる行で終わる。 <!-- rule: script-stop.continuation -->

### パターンのバリアント

- パターンの `enum` のバリアント（[language の 7 章](../../language/07-patterns.md)）は、名前だけ（`Move { x, y: 0 }`）が標準の形で、警告（`unqualified_variant_pattern`）を出さない。 <!-- rule: script-pattern.variants -->

### 診断

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`invalid_escape`](../../language/13-diagnostics/05-codes.md) | エラー | 使えないエスケープ |
| [`once_without_id`](05-codes.md) | エラー | `once` を付けた選択肢に、安定 ID がない（`yomi assign-ids` が、ID を書き足して直せる。[host の 5.10](../../host/05-texts.md#510-安定-id-の自動付与assign-ids)） |

## 1.7 遷移：`jump`

`jump` は、今のラベルを離れて、ほかのラベルの先頭へ移る。戻らないので、ローカル変数は捨てる。台本DSLのファイルでだけ書ける（コア言語のファイルでは `script_syntax_in_core`。`what` は `jump`）。

```ebnf
jump_stmt = "jump" label_path ;   (* label_path は language の 10.1 *)
```

```yomi
label start {
    「ようこそ」
    jump farewell
}

label farewell {
    「またどうぞ」
    end
}
```

- `jump` は、現在のラベルを離れて、対象のラベルの先頭へ移る。引数は渡さない。 <!-- rule: jump.leaves-label -->
- 現在のラベルのローカル変数（引数を含む）は、破棄される。 <!-- rule: jump.locals-dropped -->
- コールスタック（`call` で積まれたもの）は変えない。`jump` した先で `return` すると、`call` した元へ戻る。 <!-- rule: jump.call-stack-kept -->
- 対象は、引数も戻り値の型も持たず、ブロックを受け取らない（[language の 10.3](../../language/10-labels.md#103-ブロックを受け取るラベル)）ラベルでなければならない。そうでないラベルへの `jump` は、エラー（`jump_to_callable_label`）。 <!-- rule: jump.target-shape -->
- 戻り値の型を持つラベルの中では、`jump` を書けない（`jump_in_returning_label`）。`jump` 先のラベルは、戻り値を持たない呼び出し元へ戻ってしまうことがあり、戻り値の型が守れなくなるため。 <!-- rule: jump.not-in-returning-label -->
- 別のモジュールのラベルは、`jump chapter2::start` と書く。そのモジュールを `use` していなければエラー。ほかのモジュールの非公開のラベルへは `jump` できない（`private_item`。台本DSLのファイルのラベルは `pub` なしで公開。[1.6](#16-コア言語の構文の台本dslでの違い)）。 <!-- rule: jump.other-module -->
- 遷移先のラベルで、前のラベルのローカル変数の名前を使うと、「未宣言」のエラー（`unknown_name`）になる。このラベルへ `jump` するラベルの、その `jump` の位置で見える変数に同じ名前のものがあれば、診断の引数 `jumped_from` にそのラベルの名前を入れ、文面に「`jump` で破棄されている」ことを添える。 <!-- rule: jump.no-old-locals -->
- 式の `if`・`match` の分岐では、抜ける文として、値の代わりに書ける（`None => jump farewell`。[language の 6.5](../../language/06-expressions/05-control.md)）。 <!-- rule: jump.diverging-arm -->
- **書けない場所**：`fn` の本体（`not_allowed_in_fn`）、`call` のブロックの中（`not_allowed_in_label_block`）、`defer` の本体（`not_allowed_in_defer`）。引数 `what` は `jump`。集めるブロックの中には、停止点と同じ位置（[language の 8.1](../../language/08-block-args.md)）に書ける（ほかの位置では `stop_in_block_argument`）。 <!-- rule: jump.where-not -->
- `jump` は、抜ける文として数える（`defer` が動く。末尾に達するかの判定・`label_falls_through` の「どこからも呼ばれない」の判定にも数える。[language の 10.4](../../language/10-labels.md#104-return-と-end)）。ラベルに入ったこと（`visited`）にも数える。 <!-- rule: jump.runs-defers -->
- ループの中の `jump` は、ループを抜けて、別のラベルへ移る（[language の 5.5](../../language/05-statements/05-loops.md)）。ファイバーの流れの中の `jump` は、その流れの中で移る（[language の 11.4](../../language/11-stops-fibers/04-fibers.md)）。`let … else` の `else` のブロックは、`jump` で抜けてもよい（[language の 5.2](../../language/05-statements/02-let.md)）。 <!-- rule: jump.in-loop -->
- ホストからの遷移（`Vm::jump_label`。[host/01-execution/](../../host/01-execution/README.md)）は、この文とは別の API で、コア言語のファイルのラベルにも使える。 <!-- rule: jump.host -->

### 診断

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`jump_in_returning_label`](05-codes.md) | エラー | 戻り値の型を持つラベルの中の `jump` |
| [`jump_to_callable_label`](05-codes.md) | エラー | 引数・戻り値の型を持つラベル、またはブロックを受け取るラベルへの `jump` |
| [`script_syntax_in_core`](../../language/13-diagnostics/07-codes-modules.md) | エラー | コア言語のファイルに、台本DSLの構文を書いた（`what` は `plain`・`quote`・`id`・`choice_text`・`jump`・`once`） |
| [`unknown_label`](../../language/13-diagnostics/07-codes-modules.md) | エラー | 存在しないラベル（`jump`・`call`・`spawn` の行き先） |

## 1.8 コア言語のファイルへの埋め込み

コア言語のファイルに、名前を省いたブロックの埋め込み（[language の 3.8](../../language/03-items/08-embed.md)）`script { … }` を書くと、その中身を台本DSLの項目として読む。中身は、`名前.script.yomi` のファイルに書いたのと同じ構文で読み、埋め込んだファイルのモジュールの項目になる。

```
identity 案内人 = "案内人"

script {
    label start {
        案内人「ようこそ」
        choice {
            「話を聞く」 #listen => 案内人「この先に村がある」
            「立ち去る」 #leave => end
        }
        jump farewell
    }

    label farewell {
        「またどうぞ」
    }
}

fn greeting() -> str {
    "ようこそ"
}
```

### 読み方

- 中身の行は、台本DSLのファイルの行として読む。台本DSLの行（[1.1](#11-行の判定)〜[1.5](#15-本文)）・選択肢の文・`once`・ラベルの公開・パターンのバリアント（[1.6](#16-コア言語の構文の台本dslでの違い)）・`jump`（[1.7](#17-遷移jump)）が、台本DSLのファイルと同じく使える。コア言語のファイルの規則の `script_syntax_in_core`（[language の 9.2](../../language/09-modules/02-file-kinds.md)）は、中身には当てはめない。 <!-- rule: script-embed.lines -->
- 中身の宣言は、`script` の行の位置に書いた宣言として、埋め込んだファイルのモジュールの項目になる（ほかの項目と同じ名前は `duplicate_name`。`use` の位置の規則（[language の 9.1](../../language/09-modules/01-modules.md)）も、その位置に書いたものとして当てはまる）。 <!-- rule: script-embed.declarations -->
- 中身のブロックコメントは、台本DSLのファイルと同じく、行頭（字下げの後ろ）の `/*` でだけ始まる（[1.5](#15-本文)）。中身の外の行は、コア言語のファイルの規則で読む。 <!-- rule: script-embed.block-comments -->
- 中身の字下げは、読み方を変えない（行の判定は字下げによらない）。位置（診断・エディタの問い合わせ・停止点）は、ファイルの行と桁のまま。 <!-- rule: script-embed.indent -->
- 中身の停止点の安定 ID・本文の差し替え（[host/05-texts.md](../../host/05-texts.md)）・`seen`（4 章）は、台本DSLのファイルの停止点と同じく扱う。モジュールは、埋め込んだファイルのモジュール。 <!-- rule: script-embed.stops -->
- 名前を省いた埋め込みは、feature `unstable-dialect` によらず使える（方言を使わないため）。 <!-- rule: script-embed.no-feature-needed -->

### 書けない所

- 埋め込みの中身と、台本DSLのファイルには、ブロックの埋め込み（`script 方言の名前 {`・`script {`）を書けない（`embed_not_allowed`）。中身は、同じ規則の終わりの行（[language の 3.8](../../language/03-items/08-embed.md)）まで読まない。 <!-- rule: script-embed.no-nesting -->
- ラベル・`fn` などの本体の中は、コア言語のファイルと同じく `declaration_not_allowed`。 <!-- rule: script-embed.bodies -->

### 整形

- 中身は、台本DSLのファイルと同じ規則で整え（行の種類は、埋め込んだファイルのモジュールの `identity` の名前で見分ける）、`script` の行から 1 段深くして書く（書き方は [language の 15.14](../../language/15-format.md#1514-ブロックの埋め込み)）。中身の構文エラーは、ファイルの構文エラーと同じく、ファイルを整形しない。 <!-- rule: script-embed.format -->

```
identity 案内人 = "案内人"

script {
  label start {
  案内人「ようこそ」
  }
}
```

は、次のように整形する。

```
identity 案内人 = "案内人"

script {
    label start {
        案内人「ようこそ」
    }
}
```

### 診断

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`declaration_not_allowed`](../../language/13-diagnostics/07-codes-modules.md) | エラー | ラベルの中に書けない宣言（`save var`・`persistent var`・`label` など）、型引数を持つ `impl` の関連定数 |
| [`embed_not_allowed`](05-codes.md) | エラー | ブロックの埋め込みを、埋め込みの中身か、台本DSLのファイルに書いた |
