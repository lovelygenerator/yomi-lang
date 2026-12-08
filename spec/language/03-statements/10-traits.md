## 3.10 トレイト

```ebnf
trait_decl  = [ "private" ] "trait" identifier "{" { trait_fn } "}" ;
trait_fn    = "fn" identifier "(" self_param { "," param } ")" [ "->" type ] [ block ] ;
impl_decl   = "impl" [ type_params ] trait_ref [ "<" type ">" ] "for" impl_target "{" { impl_item } "}" ;   (* trait_ref の後ろの <型> は、演算子のトレイトの右辺の型 *)
trait_ref   = [ identifier "." ] identifier ;                                (* ほかのモジュールのトレイトは モジュール名::トレイト名 *)
impl_target = type_name [ "<" identifier { "," identifier } ">" ] ;
impl_item   = impl_fn | output_decl ;
output_decl = "type" "Output" "=" type ;                                     (* 演算子のトレイトの結果の型 *)
impl_fn     = "fn" identifier "(" self_param { "," param } ")" [ "->" type ] block ;
self_param  = [ "&" "mut" ] "self" ;   (* `&mut self` は 3.5 の「書き換える引数」 *)
type_name   = "int" | "float" | "bool" | "str" | "Identity" | identifier ;   (* struct・enum・ホストの型の名前（型引数は書かない） *)
```

**トレイト**は、型が持つメソッドの組を決める。`impl` で、型ごとにメソッドを実装する。

```yomi
trait Describe {
    fn name(self) -> str
    fn label(self) -> str {
        return "[${self.name()}]"
    }
}

struct Item {
    title: str,
    price: int,
}

impl Describe for Item {
    fn name(self) -> str {
        return self.title
    }
}
```

- **宣言**：`trait` は、モジュールの最上位にだけ書ける（`declaration_not_allowed`）。宣言されていないトレイトの名前は `unknown_type`。名前は、同じモジュールの型・ほかの宣言と重ならない（`duplicate_name`）。メソッドの第 1 引数は `self` で、型は実装する型。`self` 以外の引数・戻り値の型には、実装する型を `Self` と書ける。本体のないメソッドは、`impl` で実装しなければならない。本体のあるメソッドは既定の実装で、`impl` で書き直せる。メソッドの名前は重ならない（`duplicate_name`）。トレイトは型引数・関連型・親トレイトを持たず（組み込みの演算子のトレイトを除く。下の「組み込みのトレイト」）、メソッドは型引数を持たない。
- **メソッドの本体**：`fn` の本体と同じ規則（3.5）。`self` は引数で、代入しても呼び出し元に影響しない。第 1 引数を `&mut self` と書いたメソッドでは、`self` は書き換える引数で、書き込みは受け手の場所に入る（3.5 の「書き換える引数」）。既定の実装の中では、`self` はそのトレイトを実装した型の値として扱い、そのトレイトのメソッドだけを呼べる。
- **実装**：`impl トレイト for 型` は、モジュールの最上位にだけ書ける。トレイトの、本体のないメソッドをすべて書く（足りなければ `missing_impl_method`。引数 `trait`・`name`・`type`）。トレイトにないメソッドは `unknown_impl_method`（引数 `trait`・`name`）。引数の数・型・書き換える引数かどうか（`self` と `&mut self` を含む）・戻り値の型は、トレイトの宣言の `Self` を実装する型に置き換えたものと同じでなければならない（`impl_signature_mismatch`。引数 `name`）。組み込みのトレイト（`Eq`・`Ord`・演算子のトレイト）のメソッドは `self` で受け、`&mut self` にできない（`impl_signature_mismatch`）。引数の名前と既定値は、トレイトの宣言のものを使う（`impl` の側の名前は本体の中だけ）。
- **実装できる型**：利用者の `struct`・`enum`、ホストが登録した型、`int`・`float`・`bool`・`str`・`Identity`。型引数を持つ型には、`impl` の型引数を宣言して、そのまま並べて書く（`impl<A, B> Describe for Pair<A, B>`。型引数は、型の宣言と同じ数を、すべて違う名前で、`impl` の宣言と同じ順に並べる。`Pair<int, B>` のように型を入れた形は `invalid_impl_target`、数の違いは `arg_count`）。実行時の値は型引数を持たないので、1 つの型への実装は 1 つだけで、すべての型引数に当たる。`impl` の型引数に制約を付けられ（`impl<A: Describe, B> Describe for Pair<A, B>`）、その型を、制約を満たす型引数のときだけ実装したものとして扱う（本体では、制約のメソッドを呼べる）。型引数のない型には、`impl` の型引数を書けない（`unused_type_param`）。`list`・`map`・`Option`・`Result`・関数の型・`dyn` には実装できない（`invalid_impl_target`。引数 `type`）。
- **書ける場所**：型を宣言したモジュールか、トレイトを宣言したモジュール。組み込みの型とホストの型への実装は、トレイトのモジュールだけ。ほかの場所は `orphan_impl`（引数 `trait`・`type`）。演算子のトレイトは、下の「組み込みのトレイト」の規則による。同じトレイトと型の組の実装は、プログラム全体で 1 つ（`duplicate_impl`。引数 `trait`・`type`）。
- **呼び出し**：メソッド形式（`item.label()`。3.2）か、`トレイト名::メソッド(値, …)`（ほかのモジュールのトレイトは `モジュール名::トレイト名::メソッド(…)`）。トレイトのメソッドは、`use` したモジュールのトレイトだけ見える（3.2）。トレイトのメソッドは関数の値にできない（`generic_fn_value`）。
- **制約**：型引数の制約にトレイトを書ける（`fn show_all<T: Describe>(xs: list<T>)`。3.5）。本体で、型引数の値のメソッドを呼べる。呼び出しで、型がトレイトを実装していなければ `constraint_not_met`。
- **`dyn`**：`dyn トレイト` は、そのトレイトを実装したどの型の値も入る型（`let things: list<dyn Describe> = [item, 3]`）。期待される型が `dyn トレイト` の位置（型注釈・引数・戻り値・`list` の要素など、3.2 の `None` と同じ位置）に、実装した型の値を書くと、その値のまま `dyn` の値になる。実装していなければ `type_mismatch`。`dyn` の値でできるのは、そのトレイトのメソッドの呼び出しと、変数・引数・戻り値・`list`・`map` の値・`Option` などに入れること、`match` の型のパターンで元の型に戻すこと（`match d { x: Item => …, n: int => …, _ => … }`。3.6）だけ（`==`・`map` のキーにはできない）。型のパターンに書ける型は、そのトレイトを実装した、型引数を持たない型（`dyn_pattern_type`。引数 `type`。型引数を持つ型の値は、実行時に型引数を持たないため）。`self` 以外の位置に `Self` を使うメソッドを持つトレイト（`Eq`・`Ord` を含む）は、`dyn` にできない（`invalid_dyn`。引数 `trait`）。`dyn` の値の `${}` は、元の値の表示。
- **実行**：メソッドは、値が実行時に持つ型（`struct`・`enum` の型名、`int` などの種類）で呼び分ける。型ごとに展開しない。
- **組み込みのトレイト**：`Eq`・`Ord`・`Key`（3.5）。
  - `impl Eq for 型 { fn eq(self, other: Self) -> bool }` で、その型の `==`・`!=` の意味を決める。その型を含む型（`list<型>`、その型のフィールドを持つ `struct` など）の比較と、`list` の `contains` も、この `eq` を使う。実装しなければ、中身の比較。`eq` は、両方の値が同じ型のときだけ呼ばれる。`impl Eq` も、組み込みの型・ホストの型には書けない（`orphan_impl`）。
  - `impl Ord for 型 { fn cmp(self, other: Self) -> Ordering }` で、その型を並べ替えのキーにできる（`sort`・`sort_by`・`min_by`・`max_by`）。`Ordering` は組み込みの `enum`（`Ordering::Less`・`Ordering::Equal`・`Ordering::Greater`）。`Eq` を満たす型だけが実装できる（`constraint_not_met`）。`cmp` が `Ordering::Equal` を返すときは `eq` も真を返すように書く（守らなければ、並べ替えの結果は決まらない）。比べる演算子（`<` `<=` `>` `>=`）も、この `cmp` で決まる（3.2）。
  - `Key` は実装できない（`invalid_impl_target`）。
  - **演算子のトレイト**：`Add`（`+`）・`Sub`（`-`）・`Mul`（`*`）・`Div`（`/`）・`Rem`（`%`）・`BitAnd`（`&`）・`BitOr`（`|`）・`BitXor`（`^`）・`Shl`（`<<`）・`Shr`（`>>`）・`Neg`（単項の `-`）・`Not`（単項の `!`）・`Pos`（単項の `+`）。`Pos` のほかは、形は Rust の `std::ops` と同じで、二項の 10 個は右辺の型の型引数（既定は `Self`）と、結果の型 `Output` を持つ。
    ```
    trait Add<Rhs = Self> { type Output; fn add(self, rhs: Rhs) -> Self::Output }   // Sub・Mul・Div・Rem・BitAnd・BitOr・BitXor・Shl・Shr も同じ（sub・mul・div・rem・bitand・bitor・bitxor・shl・shr）
    trait Neg { type Output; fn neg(self) -> Self::Output }   // Not も同じ（not）
    trait Pos { type Output; fn pos(self) -> Self::Output }   // 単項の +
    ```
    利用者は、これらを宣言せず（組み込み）、`impl` だけを書く。
    ```yomi
    struct Vec2 { x: float, y: float }

    impl Add for Vec2 {
        type Output = Vec2
        fn add(self, rhs: Vec2) -> Vec2 {
            return Vec2 { x: self.x + rhs.x, y: self.y + rhs.y }
        }
    }

    impl Mul<float> for Vec2 {
        type Output = Vec2
        fn mul(self, rhs: float) -> Vec2 {
            return Vec2 { x: self.x * rhs, y: self.y * rhs }
        }
    }

    impl Mul<Vec2> for float {
        type Output = Vec2
        fn mul(self, rhs: Vec2) -> Vec2 {
            return rhs * self
        }
    }
    ```
    - `impl` には、`type Output = 型` を 1 つと、メソッドを 1 つ書く（`Output` がなければ `missing_impl_method`、引数 `name` は `Output`）。右辺の型（`<型>`）を省くと `Self`。メソッドの引数と戻り値の型は、`Rhs` を右辺の型に、`Self::Output` を `Output` の型に置き換えたものと同じでなければならない（`impl_signature_mismatch`）。`Self::Output` とは書けない（型を直に書く。`Self` は書ける）。`type Output` を、演算子のトレイトでない `impl` に書くと `unexpected_token`。演算子のトレイトでないトレイトに `<型>` を付けると `arg_count`。
    - `Output` と右辺の型には、何の型でも書ける（`list<Vec2>`・`int` など）。関数の型・`dyn` は書けない（`invalid_impl_target`）。
    - **実装できる型と書ける場所**：`Self` が利用者の `struct`・`enum` なら、その型のモジュール。`Self` が組み込みの型（`int`・`float`・`bool`・`str`・`Identity`）なら、右辺の型が利用者の `struct`・`enum` で、そのモジュール（`impl Mul<Vec2> for float` は `Vec2` のモジュールに書く）。ほかは `orphan_impl`。両方が組み込みの型の組（`impl Add<float> for int` など）は書けない（`orphan_impl`）。`Pos` だけは、`Self` が組み込みの型（数の型を除く）でも、`Output` が利用者の `struct`・`enum` なら、その型のモジュールに書ける（`impl Pos for str { type Output = Item … }` で、集めるブロックの中に `+"本文"` と書ける。数の型には書けない（`orphan_impl`））。ホストの型の演算子は、ホストが登録する（host/02-registry.md の 2.4）。
    - 同じトレイト・`Self`・右辺の型の組の実装は、プログラム全体で 1 つ（`duplicate_impl`。ホストが登録したものとも重ならない）。右辺の型が違えば、同じトレイトを同じ型に何度でも実装できる（`Mul<float>` と `Mul<Vec2>`）。
    - 演算子の実装は、`use` によらず、プログラムのどこからでも使える（`impl Eq` と同じ）。演算子のトレイトのメソッド（`add` など）は、メソッド形式（`a.add(b)`）や `Add::add(a, b)` では呼べない（演算子だけで使う。同じ名前の関数・メソッドと重ならない）。
    - 演算子のトレイトは、`dyn` にできない（`invalid_dyn`）。制約にも書けない（3.5）。
    - メソッドの中の実行時エラーは、演算子を書いた式の実行時エラーになる（位置はメソッドの中）。`eq`・`cmp` と同じく停止点を持たない。仕事の量（host/01-execution.md の 1.9）は、メソッドの命令で数える。
    - `Add`・`Sub`・`Mul`・`Div`・`Rem`・`Neg`・`BitAnd`・`BitOr`・`BitXor`・`Shl`・`Shr`・`Not`・`Pos` は、組み込みの名前（1.6）で、同じ名前の型・トレイトは宣言できない（`duplicate_name`）。
  - `Ordering` は組み込みの名前（1.6）で、同じ名前の型は宣言できない（`duplicate_name`）。セーブのスキーマには現れない（どのプログラムでも同じ）。
  - `eq`・`cmp` の中の実行時エラーは、比較・並べ替えをした式の実行時エラーになる（位置は `eq`・`cmp` の中）。
  - `eq`・`cmp` も `fn` と同じく停止点を持たないので、比較や並べ替えの途中で止まることはない。
- **セーブ**：`dyn` の値は、元の値のままセーブに入る（host/04-save/）。`impl` はコードなので、変えてもセーブの形は変わらない。ロードでは、値の型（制約つきの `impl` なら、型引数に入る値の型も、値をたどって）が、いまの台本でそのトレイトを実装しているかを確かめる。
