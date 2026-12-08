## 3.7 enum と struct

```ebnf
enum_decl   = [ "private" ] "enum" identifier [ type_params ] "{" variant { "," variant } [ "," ] "}" ;
variant     = identifier [ "(" type { "," type } ")" ] ;
struct_decl = [ "private" ] "struct" identifier [ type_params ] "{" field { "," field } [ "," ] "}" ;
field       = field_name ":" type ;   (* field_name は 3.7 の「struct の値」。予約語も使える *)
```

- `enum` と `struct` の宣言は、モジュールの最上位にだけ書ける。宣言は、`{ }` の中で複数の行にまたがってよい。型は、宣言より前でも後ろでも使える。ラベルの中に書くと、`declaration_not_allowed`。
- 同じ名前の型は、同じモジュールの中に 2 つ宣言できない（`duplicate_name`）。`struct` の中のフィールドの名前、`enum` の中のバリアントの名前も、重ならない。フィールドの名前には、予約語も使える（`struct Span { start: int, end: int }`。1.6）。バリアントの名前には、予約語は使えない。
- 型は、既定値が作れるなら、自分自身を含んでよい（再帰型。3.1）。
- ほかのモジュールの型は、`モジュール名::型名` と書いて使う（型注釈・struct のリテラル・enum の値）。

### 型引数を持つ struct と enum

`struct`・`enum` も、`fn` と同じ書き方（3.5 の `type_params`。制約を含む）で、型引数を宣言できる（`struct Pair<A, B> { a: A, b: B }`・`enum Tree<T> { Leaf, Node(T, list<Tree<T>>) }`）。

- 型引数は、フィールド・バリアントの引数の型に使う。すべての型引数が、どこかに現れなければならない（`unused_type_param`）。同じ名前の型引数・同じモジュールの型と同じ名前は `duplicate_name`。
- **型を書くとき**は、型引数をすべて書く（`Pair<int, str>`・`ほか.Tree<int>`）。数が違えば `arg_count`。制約を満たさない型は `constraint_not_met`。
- 自分自身（と、互いに含む型）を中に書くときは、宣言の型引数をそのまま並べる（`Tree<T>`）。ほかの型を入れた形（`Tree<list<T>>`）は `recursive_type`。既定値の規則（3.1）は、型引数を入れた形で調べる（`Pair<int, str>` の既定値は、`{ a: 0, b: "" }`）。
- **値を作る**：struct のリテラル（`Pair { a: 1, b: "x" }`）と、バリアント（`Tree::Node(1, [])`・`Tree::Leaf`）の型引数は、フィールド・引数の値と、位置の型（3.2 の `None` と同じ位置）から決める。決まらなければ `cannot_infer_type`（`let t = Tree::Leaf` など）。定数式（3.4）の中では、位置の型だけから決める（`const P: Pair<int, str> = Pair { … }`。型注釈がなければ `cannot_infer_type`）。型名に型引数を付けて値を作る書き方は持たない。
- パターン・フィールドの読み出し・代入・分解の `let` は、型引数を入れたフィールドの型で調べる。
- `${}` の文字列は、型引数を付けない型名で書く（`Pair { a: 1, b: x }`・`Tree::Leaf`）。
- ホストが登録する型（host/02-registry.md の 2.5）は、型引数を持てない。トレイトの実装は、台本の側で書ける（3.10）。

### struct の値

```ebnf
struct_literal = identifier "{" [ field_init { "," field_init } [ "," ".." expression ] [ "," ] | ".." expression [ "," ] ] "}" ;
field_init     = field_name ":" expression ;
field_name     = identifier | reserved_word ;   (* 1.6 *)
```

- struct の値は、型名の後ろに `{ フィールド: 値 }` を書いて作る（例：`Chara { name: "案内人", hp: 10 }`）。すべてのフィールドを、宣言と同じ型で与えなければならない。順序は問わない。足りないフィールドは `missing_field`、同じフィールドの繰り返しは `duplicate_field`、無いフィールドは `unknown_field`。リテラルは、1 行に書くか、2.8 のとおり複数行に書く。フィールドの値の式は、書いた順に評価する。
- **一部だけを変えた値**：リテラルの最後に `..式` を書くと、書かなかったフィールドを、`式` の値から取る（`Sprite { flip_x: true, pal: 2, ..base }`・`P { ..p }`）。`式` の型は、リテラルの型と同じでなければならない（`type_mismatch`）。`..式` があれば、`missing_field` は出さない。`..式` は最後に 1 つだけ書ける（後ろの `,` は付けてもよい。複数行に書くときの書式は、ほかの項目と同じく `,` を付ける）。評価の順は、書いたフィールドを書いた順に、そのあと `式`。ホストが登録した型・型引数を持つ型（型引数は、`式` の型からも決める）・定数式（3.4）でも使える。
- `if` `while` `for` `match` の条件・対象の式の中では、struct のリテラルをそのまま書けない（直後の `{` がブロックと紛らわしいため）。書くときは `( )` で囲む。
- フィールドの更新は、代入文で書く（例：`c.hp -= 1`、`c.items.push("薬")`）。値セマンティクスなので、他の変数にコピーした値には影響しない。

### enum の値

- `enum` の値は、`型名::バリアント` か `型名::バリアント(引数, …)` で作る（3.2）。引数の個数と型は、宣言と同じ。引数のないバリアントに `( )` は付けない。
- バリアントの中身の取り出しは、`match`（3.6）で行う。

### 値の大きさ

- `list`・`map`・`struct`・`enum` の値の大きさ（入れ子の中身を含む）は、`max_value_bytes`（host/01-execution.md の 1.9）で数える。超えるときは、実行時エラー（`ValueTooLarge`）。
