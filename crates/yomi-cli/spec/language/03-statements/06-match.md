## 3.6 match

```ebnf
match_stmt = "match" expression "{" { match_arm } "}" ;
match_arm  = pattern [ "if" expression ] "=>" ( block | statement ) [ "," ] ;
pattern    = alt { "|" alt } ;
alt        = "_" | literal | identifier
           | "Some" "(" pattern ")" | "None"
           | identifier "(" pattern { "," pattern } ")"                  (* enum のバリアント、Ok・Err *)
           | [ type ] "{" field_pat { "," field_pat } [ "," ] "}"        (* struct *)
           | ( identifier | "_" ) ":" type_name                           (* 型のパターン（対象が dyn のとき。3.10） *)
           | "(" pattern "," pattern { "," pattern } [ "," ] ")" ;       (* タプル（3.1） *)
tuple_pat  = "(" bind_pat "," bind_pat { "," bind_pat } [ "," ] ")" ;  (* let・for・ラムダ式の分解：必ず合うもの *)
bind_pat   = identifier | "_" | tuple_pat ;
field_pat  = field_name [ ":" pattern | "as" identifier ] ;   (* 名前だけの形は、予約語を書けない *)
literal    = [ "-" ] int_literal | string_literal | bool_literal ;
```

- `match` は、文の位置では文、式の位置では式である（式は 3.2）。対象の式を評価し、上から順に、パターンが合い、条件（`if`）があれば条件も真になる、最初のアームの本体を実行する。ほかのアームは実行しない。文のアームの本体は、ブロックか、1 つの文（行末の `,` は省ける）。
- パターンは、入れ子にできる（`Some(Node(x, _))`・`Item(1, Some(n))`）。パターンの型は、その位置の型と同じでなければならない（`type_mismatch`）。
  - `_` は、何でも合い、束縛しない。
  - リテラル：`int`（`-` を付けられる）・`str`・`bool`。浮動小数のリテラルは、パターンにできない。
  - **名前だけ**のパターンは、その位置の型が、その名前のバリアントを持つ `enum` ならバリアント、そうでなければ**束縛**（何でも合い、値をその名前に入れる）。ただし、対象そのもの（いちばん外）の型が `enum` で、名前がバリアントでなければ、`unknown_variant`（打ち間違いが、何でも合う束縛にならないように。束縛するなら、対象の式をそのまま使う）。
  - `Some(パターン)`・`None`、`Ok(パターン)`・`Err(パターン)`（位置の型が `Result` のとき）、`バリアント(パターン, …)`（バリアントの名前だけを書く。型名は付けない。パターンの個数は、引数の数と同じ）。
  - **構造体のパターン**：`{ x, hp: 0, y as top }`・`Ball { … }`。フィールドの名前が予約語のときは、名前だけの形（`{ end }`。変数 `end` を作る）は書けず（`unexpected_token`）、`end: e`・`end as e` と書く。書かないフィールドは見ない。`名前` だけは同じ名前への束縛、`名前: パターン` は入れ子、`名前 as 別名` は別名への束縛。型名を書くなら、その位置の型と同じ（`type_mismatch`）。無いフィールドは `unknown_field`、同じフィールドを 2 回書くと `duplicate_field`。
  - **型のパターン**：`x: Item`・`_: int`。対象（いちばん外）の型が `dyn` のときだけ書ける（3.10）。値の実行時の型が、その型なら合い、値をその型として束縛する。
  - **タプルのパターン**：`(1, x)`・`(Some(a), _)`。要素の数は、タプルの要素の数と同じ（`type_mismatch`）。網羅性は、要素の組み合わせで調べる。
  - **いずれか**：`A | B`。どちらかが合えば合う。どの選択肢も、同じ名前を、同じ型で束縛しなければならない（`or_pattern_bindings`。引数 `name`）。
- 束縛した名前は、そのアームの条件と本体の中だけで使え、ほかの変数と同じ名前（`duplicate_name`）になってはならない。1 つのパターンの中でも重ならない（`|` の選択肢どうしを除く）。
- **条件つきのアーム**：`パターン if 条件 =>`。条件は `bool` の式（`condition_not_bool`）で、パターンが束縛した名前を使える。停止点を持たない。
- **網羅性の検査**：対象の型のすべての値が、条件のないどれかのアームに合わなければならない（条件つきのアームは数えない）。足りないとき、`match` の位置でエラー（`non_exhaustive_match`。引数 `missing` に、足りない値の形の例を、入れ子のパターンの書き方で（`Some(Node(_, _))`・`{ hp: _ }` は `_` に縮めて）並べる）。`bool` は `true` と `false`、`Option` は `Some` と `None`、`Result` は `Ok` と `Err`、enum はすべてのバリアント、struct はすべてのフィールドの組み合わせ。`int`・`str`・`dyn` は、`_` か束縛がなければ網羅しない。
- **到達しないアーム**：前の（条件のない）アームで、すでにすべて合っているアームと、`|` の選択肢は、警告（`unreachable_pattern`）。コンパイルは通る。1 つのアームには、警告 1 つ。
