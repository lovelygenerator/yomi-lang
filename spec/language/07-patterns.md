# 7. パターン

## 7.1 `match` とパターン

パターンは、値の形を調べて、合えば中の値を名前に束縛する。`match`・`if let`・`let … else`・条件の `let`（`while` を含む）に書け、タプルのパターンは `let`・`for`・ラムダ式の引数にも書ける。Rust と同じく、`match` はすべての値を網羅しなければならない。

```yomi
enum Reward {
    Gold(int),
    Item { name: str, count: int },
    Nothing,
}

fn describe(r: Reward) -> str {
    match r {
        Reward::Gold(n) if n >= 100 => "大金 ${n} G",
        Reward::Gold(n) => "${n} G",
        Reward::Item { name, count: 1 } => name,
        Reward::Item { name, count } => "${name} ×${count}",
        Reward::Nothing => "なし",
    }
}
```

```ebnf
match_stmt = "match" ( expression | stop_call | mut_head ) "{" { match_arm } "}" ;
match_arm  = pattern [ "if" expression ] "=>" ( block | statement ) [ "," ] ;
pattern    = alt { "|" alt } ;
alt        = "_" | literal | range_pat | identifier
           | "Some" "(" pattern ")" | "None"
           | ( pat_path | "Self" ) "(" pattern { "," pattern } ")"     (* enum のバリアント、Ok・Err、タプル構造体 *)
           | pat_path                                                 (* 引数のない enum のバリアント *)
           | [ pat_path | "Self" ] "{" [ field_pats ] "}"             (* struct と、名前つきのフィールドを持つ enum のバリアント（3.4）。フィールドのない struct は `{}` *)
           | ( identifier | "_" ) ":" type_name                           (* 型のパターン（対象が dyn のとき。3.6） *)
           | "(" pattern ")"                                          (* まとめ *)
           | "(" ")"                                                  (* 単位の値（4.1） *)
           | "(" pattern "," [ pattern { "," pattern } [ "," ] ] ")"   (* タプル（4.3）。1 個は `,` が要る *)
           | "[" [ list_elem { "," list_elem } [ "," ] ] "]"          (* list。`..` は 1 つまで *)
           | identifier "@" alt                                       (* 束縛 *)
           | "mut" identifier [ "@" alt ] ;                           (* 書き換えられる束縛。5.2 *)
pat_path   = ( identifier | ( "self" | "Self" ) "::" any_name ) { "::" any_name } ;   (* `Rank::Rare`・`ch1::Rank::Rare`・`self::Rank::Rare`・`Self::Rare`。型引数は書けない *)
list_elem  = pattern | [ identifier "@" ] ".." ;
tuple_pat  = "(" ")" | "(" bind_pat "," [ bind_pat { "," bind_pat } [ "," ] ] ")" ;  (* let・for・ラムダ式の分解：必ず合うもの *)
bind_pat   = [ "mut" ] identifier | "_" | tuple_pat | tuple_struct_pat ;
tuple_struct_pat = ( pat_path | "Self" ) "(" bind_pat { "," bind_pat } ")" ;   (* タプル構造体の分解（3.4） *)
field_pats = field_pat { "," field_pat } [ "," [ ".." ] ] | ".." ;   (* 末尾の `..` は書かないのと同じ *)
field_pat  = any_name [ ":" pattern | "as" [ "mut" ] identifier ] | "mut" identifier ;   (* 名前だけの形は、予約語を書けない *)
literal    = [ "-" ] int_literal | char_literal | string_literal | bool_literal ;
range_pat  = range_end ( ".." | "..=" ) range_end | range_end ".." | ( ".." | "..=" ) range_end ;   (* 範囲のパターン（6.6） *)
range_end  = int_lit | char_literal ;   (* 両端は同じ型 *)
int_lit    = [ "-" ] int_literal ;
```

### パターンの書き方

- `match` は、文の位置では文、式の位置では式である（式は [6.1](06-expressions/01-overview.md)）。対象の式を評価し、上から順に、パターンが合い、条件（`if`）があれば条件も真になる、最初のアームの本体を実行する。ほかのアームは実行しない。文のアームの本体は、ブロックか、1 つの文（行末の `,` は省ける）。 <!-- rule: match-stmt.statement-or-expr -->
- **1 行の `match` の文**：アームが同じ行で閉じる `match`（`match o { Some(v) => v, None => 0 }`）は、文の位置にも書ける（Rust と同じ）。アームは `,` で区切り、最後の `,` は省ける。各アームの本体は、1 行のブロック（[5.1](05-statements/01-overview.md) の「1 行の文のブロック」）か 1 つの文。`fn` の本体の最後の行なら、各アームの最後の文が値になる（複数行の形と同じ）。閉じる `}` の後ろには、`;` のほかは書けない（`unexpected_token`）。 <!-- rule: match-stmt.one-line -->
- パターンは、入れ子にできる（`Some(Node(x, _))`・`Item(1, Some(n))`）。パターンの型は、その位置の型と同じでなければならない（`type_mismatch`）。
  - `_` は、何でも合い、束縛しない。 <!-- rule: pattern.wildcard -->
  - リテラル：`int`（`-` を付けられる）・`char`・`str`・`bool`。浮動小数のリテラルは、パターンにできない。 <!-- rule: pattern.literal -->
  - **範囲**：`1..=5`・`0..10`・`10..`・`..0`・`..=0`（`int` のリテラル）と、`'a'..='z'`・`'0'..='9'`（`char` のリテラル。コードポイントの順）。両端は同じ型で、`int` と `char` を混ぜると `type_mismatch`。値が範囲に入れば合う（[6.6](06-expressions/06-ranges.md)）。 <!-- rule: pattern.range -->
  - **名前だけ**のパターンは、その位置の型が、その名前のバリアントを持つ `enum` ならバリアント、その名前のフィールドのない struct（[3.4](03-items/04-structs-enums.md)）ならその値（いつも合う）、そうでなければ**束縛**（何でも合い、値をその名前に入れる）。ただし、対象そのもの（いちばん外）の型が `enum` で、名前がバリアントでなければ、`unknown_variant`（打ち間違いが、何でも合う束縛にならないように。束縛するなら、対象の式をそのまま使う）。 <!-- rule: pattern.bare-name -->
  - `Some(パターン)`・`None`、`Ok(パターン)`・`Err(パターン)`（位置の型が `Result` のとき）、`バリアント(パターン, …)`（パターンの個数は、引数の数と同じ）。 <!-- rule: pattern.option-result -->
  - **型名つきのバリアント**：`Rank::Common`・`Rank::Rare(n)`・`Msg::Move { x }`。ほかのモジュールの型は `モジュール名::型::バリアント`（値と同じ書き方。[3.4](03-items/04-structs-enums.md)）。型引数は書かない（`Tree::Leaf`）。書いた型は、その位置の型と同じでなければならない（`type_mismatch`）。その型にそのバリアントがないとき、型が `enum` でないときは `unknown_variant`。型名つきの形は、いつもバリアントで、束縛にはならない。`Some`・`None`・`Ok`・`Err` には型名を付けない。 <!-- rule: pattern.typed-variant -->
  - **`Self`**：型に書いた `impl`（トレイトの `impl` を含む）の中では、型の名前の代わりに `Self` を書ける。バリアントは `Self::Common`・`Self::Rare(n)`・`Self::Move { x }`、構造体は `Self { x, .. }`、タプル構造体は `Self(a, b)`。型の名前で書いた形と同じ意味で、名前だけで書いたときの警告（下）は出ない。`Self` だけのパターンは書けない（`unexpected_token`）。`impl` の外と、トレイトの既定の実装の中では、型が決まっていないので `unknown_type`。 <!-- rule: pattern.self -->
  - **標準の形**：パターンの `enum` のバリアントは型名つきで書く。名前だけで書くと警告（`unqualified_variant_pattern`。引数 `name` はバリアント、`type` はその場所で型注釈に書くときの型の書き方、`expected` は型名つきの書き方）。`yomi fix` とエディタのクイックフィックスが、型名つきに直す（[host/06-cli/](../host/06-cli/README.md)）。`use 型::*`・`use 型::バリアント`（[9.3](09-modules/03-use.md)）でバリアントを持ち込んだモジュールでは、そのバリアントを名前だけで書いても警告しない。整形（[15.1](15-format.md#151-原則)）は、どちらの形も書き換えない。 <!-- rule: pattern.standard-form -->
  - **構造体のパターン**：`{ x, hp: 0, y as top }`・`Ball { … }`。フィールドの名前が予約語のときは、名前だけの形（`{ end }`。変数 `end` を作る）は書けず（`unexpected_token`）、`end: e`・`end as e` と書く。書かないフィールドは見ない。`名前` だけは同じ名前への束縛、`名前: パターン` は入れ子、`名前 as 別名` は別名への束縛。末尾の `..`（`{ x, .. }`・`Ball { .. }`）は書いても書かなくても同じ（Rust の書き方。`yomi fmt` は消す）。型名を書くなら、その位置の型と同じ（`type_mismatch`）。無いフィールドは `unknown_field`、同じフィールドを 2 回書くと `duplicate_field`。
    - ほかのモジュールの型の非公開のフィールド（[3.4](03-items/04-structs-enums.md)）は、パターンで名指せない（`private_field`）。書かないフィールドと同じに、見ない。 <!-- rule: pattern.private-fields -->
  - **名前つきのフィールドを持つバリアント**（[3.4](03-items/04-structs-enums.md)）：`Msg::Move { x }`・`Move { x, y: 0 }`。位置の型がそのバリアントを持つ `enum` のときに書ける。フィールドの書き方と、書かないフィールドを見ないことは、構造体のパターンと同じ。型名を書くなら、その位置の型と同じ（`type_mismatch`）。無いバリアントは `unknown_variant`。名前のないバリアントを `{ … }` で書くと、名前つきのバリアントを `( )` や名前だけで書くと、`brace_kind_mismatch`。網羅性は、ほかのバリアントと同じに、フィールドの組み合わせで調べ、足りない値は `Msg::Move { x: 0 }`・`Msg::Move {}` の形で示す。 <!-- rule: pattern.named-variant -->
  - **型のパターン**：`x: Item`・`_: int`。対象（いちばん外）の型が `dyn` のときだけ書ける（[3.6](03-items/06-traits.md)）。値の実行時の型が、その型なら合い、値をその型として束縛する。 <!-- rule: pattern.type -->
  - **タプルのパターン**：`(1, x)`・`(Some(a), _)`・`(x,)`・`()`（`()` はいつも合う）。要素の数は、タプルの要素の数と同じ（`type_mismatch`）。網羅性は、要素の組み合わせで調べる。 <!-- rule: pattern.tuple -->
  - **list のパターン**：`[]`・`[a, b]`・`[first, ..]`・`[.., last]`・`[a, .., z]`・`[first, rest @ ..]`。位置の型が `list<T>` のときだけ書ける（ほかは `type_mismatch`）。`..` のないパターンは、要素の数が同じ list に合う。`..` を 1 つ含むパターンは、要素の数が `..` 以外の個数以上の list に合い、前のパターンを先頭から、後ろのパターンを末尾から当てる。`..` を 2 つ以上書くと `unexpected_token`。`名前 @ ..` は、残りの要素を `list<T>` として束縛する（写し）。網羅性は、要素の数（決まった数と「n 個以上」）で調べ、足りない値は `[]`・`[_, _, ..]` の形で示す。 <!-- rule: pattern.list -->
  - **束縛**：`名前 @ パターン`（`n @ 1..=5`・`whole @ Some(inner)`・`x @ (A | B)`）。右のパターンが合えば合い、値全体を名前に束縛する。右のパターンの中の束縛も使える。`_ @ …` と予約語の名前は書けない（`unexpected_token`）。 <!-- rule: pattern.at-binding -->
  - **いずれか**：`A | B`。どちらかが合えば合う。どの選択肢も、同じ名前を、同じ型で束縛しなければならない（`or_pattern_bindings`。引数 `name`）。 <!-- rule: pattern.or -->
- 束縛した名前は、そのアームの条件と本体の中だけで使える。同じ名前のローカル変数は隠す（[5.2](05-statements/02-let.md) の「シャドーイング」）が、モジュール変数などと同じ名前は `duplicate_name`。1 つのパターンの中でも重ならない（`|` の選択肢どうしを除く。`duplicate_name`）。 <!-- rule: pattern.binding-scope -->

- **中身を書き換える `match`**：文の `match` の対象に `&mut 場所` を書くと、パターンで束縛した名前は中身の写しではなく、場所になる（`match &mut st { St::Run(n) => { n += 1 } … }`。[5.4](05-statements/04-conditions.md) の「先頭の `&mut 場所`」）。 <!-- rule: pattern.mut-match -->

### アームの条件と網羅性

- **条件つきのアーム**：`パターン if 条件 =>`。条件は `bool` の式（`condition_not_bool`）で、パターンが束縛した名前を使える。停止点を持たない。 <!-- rule: pattern.guard -->
- **網羅性の検査**：対象の型のすべての値が、条件のないどれかのアームに合わなければならない（条件つきのアームは数えない）。足りないとき、`match` の位置でエラー（`non_exhaustive_match`。引数 `missing` に、足りない値の形の例を、入れ子のパターンの書き方で（`Some(Node(_, _))`・`{ hp: _ }` は `_` に縮めて）並べる。引数 `arms` は、同じ値を、その場所に書くパターンの形で並べる：バリアントの型名は、標準の形（上）に従い、型注釈に書くときの型の書き方で付ける。エディタのクイックフィックスと `yomi fix` が、本体を `todo()`（[12.8](12-builtins/08-functions.md)）にしたアームを足すのに使う（[host の 6.12](../host/06-cli/12-lsp.md)・[6.25](../host/06-cli/25-fix.md)））。`bool` は `true` と `false`、`Option` は `Some` と `None`、`Result` は `Ok` と `Err`、enum はすべてのバリアント、struct はすべてのフィールドの組み合わせ。`int` は、リテラルと範囲のパターンが、すべての値を覆えば網羅する（[6.6](06-expressions/06-ranges.md)）。`char` も同じで、サロゲート（`'\u{D800}'`〜`'\u{DFFF}'`）は値でないので数えない（`'\0'..='\u{D7FF}' | '\u{E000}'..='\u{10FFFF}'` で網羅する）。足りない値は、`'{'..='\u{10ffff}'` のように文字リテラルで示す。`str`・`dyn` は、`_` か束縛がなければ網羅しない。ほかのクレートの `#[non_exhaustive]` の `enum`（[3.9](03-items/09-attributes.md)）も、`_` か束縛がなければ網羅しない（足りない値は `_`）。 <!-- rule: pattern.exhaustive -->
- **到達しないアーム**：前の（条件のない）アームで、すでにすべて合っているアームと、`|` の選択肢は、警告（`unreachable_pattern`）。コンパイルは通る。1 つのアームには、警告 1 つ。 <!-- rule: pattern.unreachable-arm -->
- **エラーのあるアーム**：構文エラーで読めないアームがある `match` と、パターンの検査でエラーになったアームがある `match` では、網羅性の検査（`non_exhaustive_match`）をしない。エラーになったアームは、到達しないアームの検査（`unreachable_pattern`）でも数えない（そのエラーだけを出す）。 <!-- rule: pattern.broken-arm -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`brace_kind_mismatch`](13-diagnostics/06-codes-types-exprs.md) | エラー | `名前 { … }` の中身が、名前の指すものと合わない（型なら struct のリテラル、それ以外ならブロック引数） |
| [`condition_not_bool`](13-diagnostics/06-codes-types-exprs.md) | エラー | 条件式（`if`・`while` の条件、`match` のアームの `if`）が `bool` でない |
| [`duplicate_field`](13-diagnostics/05-codes.md) | エラー | 同じフィールドの名前が重なっている（`struct`・バリアントの宣言、struct・バリアントのリテラル、構造体のパターンと分解） |
| [`duplicate_name`](13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](05-statements/02-let.md) の「シャドーイング」） |
| [`dyn_pattern_type`](13-diagnostics/06-codes-types-exprs.md) | エラー | 型のパターンを、型が `dyn` の対象のいちばん外のほかに書いた |
| [`mut_ref_conflict`](13-diagnostics/05-codes.md) | エラー | 先頭の `&mut` の場所と重なる場所を、本体で書き換えた（`what` は `head`） |
| [`non_exhaustive_match`](13-diagnostics/06-codes-types-exprs.md) | エラー | `match` が、すべての値を網羅していない |
| [`or_pattern_bindings`](13-diagnostics/06-codes-types-exprs.md) | エラー | ` |
| [`path_after_value`](13-diagnostics/06-codes-types-exprs.md) | エラー | 型でない値の後ろに `::名前` を書いた（`a::b::c` の `a::b` が型でない） |
| [`private_field`](13-diagnostics/05-codes.md) | エラー | 使えないところから、struct の非公開の（`pub` のない、または `pub(…)` の）フィールドを使った（読む・書く・リテラル・パターン・`..式`） |
| [`stop_in_mut_head`](13-diagnostics/05-codes.md) | エラー | 先頭に `&mut 場所` を書いた文の本体で止まる |
| [`type_mismatch`](13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unexpected_token`](13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`unknown_field`](13-diagnostics/06-codes-types-exprs.md) | エラー | `struct`・バリアントに無いフィールド（読み出し・代入・リテラル・パターン。[6.1](06-expressions/01-overview.md)、[6.2](06-expressions/02-literals.md)） |
| [`unknown_variant`](13-diagnostics/06-codes-types-exprs.md) | エラー | `enum` に無いバリアント |
| [`unqualified_variant_pattern`](13-diagnostics/06-codes-types-exprs.md) | 警告 | Yomi 本体のファイルのパターンで、`enum` のバリアントを型名なしで書いた（`expected` は型名つきの書き方） |
| [`unreachable_pattern`](13-diagnostics/06-codes-types-exprs.md) | 警告 | `match` の、前のアームですべて合ってしまう（到達しない）アーム |

### Rust との違い

- Rust と同じく網羅しなければならない。`int` の網羅は範囲のパターンで調べる。
- `ref`・`ref mut`・`&` のパターンはない（参照の型がないため）。
- 構造体のパターンで、書かないフィールドに `..` は要らない（書いてもよい）。
