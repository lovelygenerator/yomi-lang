## 6.2 リテラルと値の式

リテラルと値の式は、`list`・`map`・タプル・`struct`・`enum` の値を作る。`Some(x)`・`None`、フィールドの読み出し（`s.f`）、`${}` での値の書き方も、この節で定める。数・文字列・文字のリテラルの字句は [1.6](../01-lexical.md#16-リテラル) で定める。

```yomi
pub struct Item {
    pub name: str,
    pub price: int = 0,
}

pub enum Reward {
    Gold(int),
    Item(Item),
}

fn rewards() -> list<Reward> {
    let potion = Item { name: "薬草", price: 8 }
    let bag = [Reward::Gold(100), Reward::Item(potion)]
    let prices = map { "薬草": 8, "毒消し": 12 }
    let pos = (3, 4)
    if prices.len() > pos.0 { bag } else { [] }
}
```

### リテラルと値の書き方

- `list`・`map`・struct のリテラルと、呼び出しの引数は、最後の `,` を付けてもよい（`[1, 2,]`・`f(a, b,)`。意味は変わらない）。複数行に書けるのは、[2.7](../02-lines.md#27-式の継続複数行の式) のとおり。 <!-- rule: literal.trailing-comma -->

- `Some(x)` と `None` は、`Option<T>` の値。 <!-- rule: literal.option -->
- `s.f` は、`struct` のフィールドの読み出し。無いフィールドは、`unknown_field`。struct のリテラルは、[6.2](02-literals.md)。 <!-- rule: literal.field-read -->
- `enum` の値は `型名::バリアント`（引数があれば `型名::バリアント(式, …)`）。ほかのモジュールの型は `モジュール名::型名::バリアント`（[9.4](../09-modules/04-paths.md)）。無いバリアントは、`unknown_variant`。 <!-- rule: literal.enum-value -->
- **バリアントの名前だけの値**：位置の型（`None`・空の `[]` の型を決める位置と同じ：引数（名前つきの引数・既定値を含む）・型注釈のある `let`・変数とフィールドと添字への代入・`return`・struct のリテラルのフィールド・バリアントの引数・求められる型が決まる `list`・`map` の要素と値・`Some( )`・`Ok( )`・`Err( )` の中・`==` `!=` の反対側）が `enum` のとき、名前だけ（`Left`）か、名前の呼び出し（`Gold(10)`）で、その型のバリアントを書ける（`pad.down(Left)`・`let b: Button = Left`・`if b == Left {`）。名前は、まずふつうに探し（ローカル変数・引数・同じモジュールの名前・`use` した名前・組み込み関数）、見つかればそれを使う。見つからず、位置の型の `enum` にその名前のバリアントがあれば、そのバリアント。どちらでもなければ `unknown_name`（位置の型が `enum` なら、そのバリアントの名前から近い綴りを `suggestions` に入れる。[13.4](../13-diagnostics/04-suggestions.md)）。定数式（[3.2](../03-items/02-constants.md)）でも同じ。`a.b` は、いつも値 `a` のフィールドかメソッドとして読む。`a` が変数でなく、モジュール・パッケージ・型の名前なら、`legacy_path_dot`（[9.4](../09-modules/04-paths.md)）。 <!-- rule: literal.bare-variant -->
- `${式}` に埋め込む `fixed` の値は、正確な 10 進で書く（小数部の末尾の `0` を除く。整数の値は `.0` を付ける：`1.5`・`-0.25`・`3.0`・`0.0000152587890625`）。 <!-- rule: interpolation.fixed -->
- `${式}` に埋め込む複合値の文字列は、決まった書き方になる。`list` は `[a, b]`、タプルは `(a, b)`（要素 1 つは `(a,)`、単位の値は `()`）、`Option` は `Some(x)` と `None`、`Result` は `Ok(x)` と `Err(e)`、`struct` は `Chara { name: 案内人, hp: 10 }`（フィールドは宣言の順。非公開のフィールドは書かず、あれば最後に `..`：`Party { limit: 4, .. }`。[3.4](../03-items/04-structs-enums.md)）、`enum` は `Dir::North`・`Dir::Item(1, a)`、`map` は `map { a: 1, b: 2 }`（挿入順。空は `map {}`）、`Identity` は表示名（`name`）、関数の値は `<fn>`、ラベルの値は `<label>`。要素の文字列は、`${}` に埋め込む書き方のまま（`str` に引用符は付かない）。 <!-- rule: interpolation.compound -->
- `Display`（[3.6](../03-items/06-traits.md)）を実装した型の値は、`${式}` で、その `fmt` の結果になる（複合値の中でも）。どの型の値も、`x.to_string()`（引数なし、戻り値 `str`）で、`${x}` と同じ文字列にできる（関数の型・ラベルの型を除く。`unknown_method`）。 <!-- rule: interpolation.display -->
- **`clone()`**：どの型の値も `x.clone()`（引数なし）を持ち、同じ値を返す（値は代入・引数でいつも写る意味なので、`x` と同じ。Rust から写したコードのため）。利用者の型に同じ名前のメソッドがあれば、そちらを呼ぶ。 <!-- rule: literal.clone -->

### struct の値

```ebnf
struct_literal = path "{" [ field_init { "," field_init } [ "," rest ] [ "," ] | rest [ "," ] ] "}" ;
rest           = ".." expression | ".." ;   (* 後者は既定値で埋める。後ろに "," を付けない *)
field_init     = any_name ":" expression | identifier ;   (* 後者は省略形。予約語は r# を付けて書く。any_name は 1.5 *)
```

- struct の値は、型名の後ろに `{ フィールド: 値 }` を書いて作る（例：`Chara { name: "案内人", hp: 10 }`）。すべてのフィールドを、宣言と同じ型で与えなければならない。順序は問わない。足りないフィールドは `missing_field`、同じフィールドの繰り返しは `duplicate_field`、無いフィールドは `unknown_field`。リテラルは、1 行に書くか、[2.7](../02-lines.md#27-式の継続複数行の式) のとおり複数行に書く。フィールドの値の式は、書いた順に評価する。 <!-- rule: struct-literal.form -->
- **省略形**：フィールドに名前だけを書くと（`Point { x, y }`・`Timer { left, .. }`）、`名前: 名前` と同じ（同じ名前の変数・引数・`const` の値を入れる）。名前が見つからなければ `unknown_name`。予約語の名前は `r#` を付けて書き（`P { r#end }`）、付けなければ `unexpected_token`（構造体のパターンの名前だけの形と同じ）。`..式`・`..` と組み合わせられる。定数式（[3.2](../03-items/02-constants.md)）では、`const` の名前だけを書ける。整形は、省略形と `名前: 名前` を互いに書き換えない（[15.13](../15-format.md#1513-式の標準書式)）。 <!-- rule: struct-literal.shorthand -->
- **一部だけを変えた値**：リテラルの最後に `..式` を書くと、書かなかったフィールドを、`式` の値から取る（`Sprite { flip_x: true, pal: 2, ..base }`・`P { ..p }`）。`式` の型は、リテラルの型と同じでなければならない（`type_mismatch`）。`..式` があれば、`missing_field` は出さない。`..式` は最後に 1 つだけ書ける（後ろの `,` は付けてもよい。複数行に書くときの書式は、ほかの項目と同じく `,` を付ける）。評価の順は、書いたフィールドを書いた順に、そのあと `式`。ホストが登録した型・型引数を持つ型（型引数は、`式` の型からも決める）・定数式（[3.2](../03-items/02-constants.md)）でも使える。 <!-- rule: struct-literal.update -->
- **既定値で埋めた値**：リテラルの最後に `..` だけを書くと（`Timer { left: 60, .. }`・`Timer { .. }`）、書かなかったフィールドを、宣言の既定値（上の「フィールドの既定値」）で埋める。既定値のないフィールドを書かなければ `missing_field`。ほかのモジュールの型でも使える。定数式（[3.2](../03-items/02-constants.md)）でも使えるので、`save var`・`persistent var` の初期値に書ける。ホストが登録した型は既定値を持たない。 <!-- rule: struct-literal.defaults -->
- **フィールドのない struct** は、名前だけ（`Flat`・`skin::Flat`）でも値を作れる（`Flat {}` と同じ値）。定数式にも書け、メソッドも呼べる（`Flat.name()`）。 <!-- rule: struct-literal.fieldless -->
- `if` `while` `for` `match` の条件・対象の式の中では、struct のリテラルをそのまま書けない（直後の `{` がブロックと紛らわしいため）。書くときは `( )` で囲む。 <!-- rule: struct-literal.not-in-head -->
- フィールドの更新は、代入文で書く（例：`c.hp -= 1`、`c.items.push("薬")`）。値セマンティクスなので、他の変数にコピーした値には影響しない。 <!-- rule: struct-literal.field-update -->

### enum の値

- `enum` の値は、`型名::バリアント` か `型名::バリアント(引数, …)` で作る（[6.1](01-overview.md)）。引数の個数と型は、宣言と同じ。引数のないバリアントに `( )` は付けない（付けると `name_not_callable`）。 <!-- rule: enum-value.form -->
- バリアントの中身の取り出しは、`match`（[7.1](../07-patterns.md)）で行う。 <!-- rule: enum-value.take-out -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`duplicate_field`](../13-diagnostics/05-codes.md) | エラー | 同じフィールドの名前が重なっている（`struct`・バリアントの宣言、struct・バリアントのリテラル、構造体のパターンと分解） |
| [`legacy_path_dot`](../13-diagnostics/07-codes-modules.md) | エラー | パッケージ・モジュール・型の中の名前を `.` でたどった |
| [`missing_field`](../13-diagnostics/05-codes.md) | エラー | `struct` のリテラル・名前つきのフィールドを持つバリアントの値に無いフィールド |
| [`name_not_callable`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 関数でない名前を `名前(…)` の形で呼んだ（引数のないバリアントに `( )` を付けたときも） |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`unknown_field`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `struct`・バリアントに無いフィールド（読み出し・代入・リテラル・パターン。[6.1](../06-expressions/01-overview.md)、[6.2](../06-expressions/02-literals.md)） |
| [`unknown_name`](../13-diagnostics/05-codes.md) | エラー | 宣言されていない変数の名前 |
| [`unknown_variant`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `enum` に無いバリアント |

### Rust との違い

- `list` は `[a, b]`、`map` は `map { k: v }` のリテラルで作る（Rust は `vec![…]`・`HashMap::from(…)`）。
- 構造体のリテラルの `..` だけ（`T { a: 1, .. }`）で、残りのフィールドに既定値を入れる。
