## 4.4 型引数

`fn`・`struct`・`enum`・トレイトは、型引数（`<T>`）を持てる。型引数には制約（`T: Ord` や `where` 句）を付けられる。Rust の型引数と同じ書き方で、型引数は呼び出しの引数と求められる型から決まる。

```yomi
pub struct Pair<A, B> {
    pub first: A,
    pub second: B,
}

fn largest<T: Ord>(xs: list<T>) -> Option<T> {
    xs.iter().max()
}

fn swap<A, B>(p: Pair<A, B>) -> Pair<B, A> {
    Pair { first: p.second, second: p.first }
}
```

### `fn` の型引数

`fn` は、名前のあとの `<…>` に、**型引数**を宣言できる（`fn first<T>(xs: list<T>) -> Option<T>`）。

- 型引数の名前は識別子で、その `fn` の引数・戻り値・本体の型として使える。同じモジュールの型・ほかの型引数と同じ名前は `duplicate_name`。 <!-- rule: generic.params -->
- 型引数は、引数・戻り値の型に現れなくてよい（`fn total<T: Size>() -> int { T::size() }`。Rust と同じ）。呼び出しで決まらない型引数は `cannot_infer_type` で、ターボフィッシュ（`total::<One>()`。下の「型引数の明示」）で決める。 <!-- rule: generic.unused-in-signature -->
- **呼び出し**：型引数は、次の順に決める。`::<…>` で明示した型引数（下の「型引数の明示」）は、この手順より先に決まる。 <!-- rule: generic.decide-order -->
  1. 呼び出しの置かれた位置の型（`None` の型を決める位置と同じ。[6.2](../06-expressions/02-literals.md) の「バリアントの名前だけの値」）が決まっていれば、戻り値の型をそれに合わせる（`fn empty<T>() -> list<T>` は `let xs: list<int> = empty()` と書ける。`let x: float = id(1)` の `1` は `float` の位置の整数リテラル（[4.1](01-overview.md)））。
  2. 引数を左から順に合わせる。ただし、次の 2 種類の引数は、ほかの引数のあとに、決まった型を位置の型として合わせる。
     - **数のリテラル**（接尾辞 `fx` のないもの。`-` を前に付けたものも）を、型が型引数そのもの（`x: T`）の引数に渡したもの。 <!-- rule: generic.number-literals -->
     - **位置の型だけで型が決まる引数**（`None`・空の `[]`・型注釈のないラムダ式・型引数が引数で決まらない呼び出し、と、それらだけを要素に持つ `list`・`Some( )` など）と、型引数の型の引数の、数のリテラルの既定値（下の「既定の型」）。数のリテラルより後に合わせる。 <!-- rule: generic.position-typed-args -->
  3. 数のリテラルを合わせる前に、まだ決まらない型引数のうち、既定の型（下）を持つものは、その型に決める。数のリテラルは、決まった型の位置に書いた数（[4.1](01-overview.md)。`float` の位置の `1` は `1.0`）として読み、型引数がまだ決まらなければ、リテラル自身の型（`int` か `float`）で決める。
  4. 決まらない型引数が残れば `cannot_infer_type`（`let xs = empty()`）、食い違えば `type_mismatch`。戻り値の型は、決まった型で置き換えたもの。
  - 例：`fn ease<T: Ratio = float>(e: Ease, x: T) -> T` は、`ease(e, 1)` で `T` が `float`（`1` は `1.0`）、`ease(e, t)`（`t: fixed`）で `fixed`。`fn or_else<T>(x: Option<T>, d: T) -> T` の `or_else(None, 10)` は、`10` で `T` が `int`。`fn both<X>(a: X, b: X) -> X` の `both(1, "a")` は、`"a"` で `X` が `str` に決まり、`1` が `type_mismatch`。 <!-- rule: generic.default-example -->
- メソッド形式（`xs.first()`。[6.1](../06-expressions/01-overview.md)）でも同じで、第 1 引数（受け手）も引数として合わせる。メソッドの形の左辺は、ふつう位置の型を持たない（[4.1](01-overview.md)）。ただし、次をすべて満たすときは、メソッドの戻り値の型を呼び出しの位置の型に合わせて決まる受け手の型を、左辺の位置の型にする（`fn view() -> Node<Msg> { return text("a").padding(2) }` の `text("a")` は `Node<Msg>`）。決まらなければ、位置の型を持たない。
  - 呼び出しの位置の型が決まっている。 <!-- rule: generic.receiver.position-typed -->
  - 左辺が、`fn` の呼び出し（`text("a")`・`view::text("a")`・集めるブロック（[8.1](../08-block-args.md)）で省いた名前の呼び出し）か、それに固有のメソッド（[3.7](../03-items/07-impl.md)）の呼び出しを続けたもので、その戻り値の型として宣言された型が、型引数を持つ `struct`・`enum` である。 <!-- rule: generic.receiver.call -->
  - 呼ぶメソッドが、その型の固有の `impl`（[3.7](../03-items/07-impl.md)）の、`self` か `&mut self` を持つメソッドで、型引数を持つ。 <!-- rule: generic.receiver.inherent-method -->
- `list` のリテラルの要素、`map` のリテラルのキーと値、struct のリテラルのフィールド、バリアントの引数も、同じ規則で、位置の型だけで型が決まるものを、ほかのもののあとに合わせる（`[None, Some(1)]` は `list<Option<int>>`、`[Tree::Leaf, Tree::Node("a")]` は `list<Tree<str>>`）。集めるブロック（[8.1](../08-block-args.md)）の行は、文をはさむので、あとに回さず上から順に合わせる（[8.1](../08-block-args.md) の「集めるブロック」）。 <!-- rule: generic.list-literal-elements -->
- **本体**では、型引数の値は、どの型でもできることだけに使える：変数・引数・戻り値にする、`list`・`map` の値・`Option`・`Result` に入れる・取り出す、関数の値に渡す、`${}` に埋め込む。`==`・`!=`・比較・演算・`map` のキー・型引数の値へのメソッドの呼び出しは、制約（下）で許したもののほかは使えない（`invalid_operation`・`invalid_map_key`・`unknown_method`）。`list<T>`・`Option<T>` などの組み込みのメソッドは、要素の型に `T` が要らないもの（`len`・`push`・`map` など）を使える。 <!-- rule: generic.body -->
- **制約**：型引数に、`:` のあとで制約を付けられる（`fn has<T: Eq>(xs: list<T>, x: T) -> bool`。複数は `T: Ord + Key`）。制約は、組み込みのトレイト `Eq`・`Ord`・`Key`・`Lerp`・`Display`・`Default`・`Iterator`・`Serializable`（次のとおり。`Iterator` は [3.6](../03-items/06-traits.md)）と、利用者のトレイト（[3.6](../03-items/06-traits.md)。本体で、そのメソッドと関連関数を呼べる）。これらは予約語ではない（[1.5](../01-lexical.md#15-予約語と名前の種類)）。
  - `Eq`：`==`・`!=` で比べられる型（関数の型と `dyn` を含まない型）。本体で、`==`・`!=` に使える。`impl Eq` で比べ方を決められる（[3.6](../03-items/06-traits.md)）。 <!-- rule: constraint.eq -->
  - `Ord`：順序を持つ型（`int`・`float`・`fixed`・`str`・`bool`・`char` と、`impl Ord` した型。[6.1](../06-expressions/01-overview.md)、[3.6](../03-items/06-traits.md)）。`Eq` も満たす。本体で、`==`・`!=`・比べる演算子（`<` `<=` `>` `>=`）・`sort`・`sort_by_key`・`min_by_key`・`max_by_key` のキーと `cmp`（[6.1](../06-expressions/01-overview.md)）に使える。 <!-- rule: constraint.ord -->
  - `Key`：`map` のキーにできる型（[4.3](03-values.md)）。`Eq` も満たす。本体で、`==`・`!=`・`map` のキーに使える。実装できない。`impl Eq` した型と、それを含む型は、`Key` を満たさない（[3.6](../03-items/06-traits.md)）。 <!-- rule: constraint.key -->
  - `Lerp`（`Lerp<float>`）：`float` の割合で補間できる型（`int`・`float`・`fixed` と、`impl Lerp` した型。[3.6](../03-items/06-traits.md)）。本体で、`a.lerp(b, x)` を呼べる。`Lerp<fixed>`：`fixed` の割合で補間できる型（`int`・`fixed` と、`impl Lerp<fixed>` した型）。本体で、`a.lerp(b, t)`（`t` は `fixed`）を呼べる。 <!-- rule: constraint.lerp -->
  - `Display`：`impl Display` した型と、組み込みの型（`int`・`str`・`list` など。[12.9](../12-builtins/09-traits.md)）。本体で、`x.fmt()` を呼べる（`${}` は制約がなくても書ける）。 <!-- rule: constraint.display -->
  - `Default`：既定の値を作れる型（組み込みで実装した型、すべてのフィールドに既定値がある `struct`、`impl Default` した型。[3.6](../03-items/06-traits.md)）。本体で、`T::default()` を呼べる。 <!-- rule: constraint.default -->
  - `Serializable`：JSON にでき、JSON から読める型（[packages/json.md](../../packages/json.md)）。`Key` と同じく、型の形で決まり、実装できない（`impl Serializable for …` は `structural_trait_impl`）。`dyn Serializable` は書けない（`invalid_dyn`。`reason` は `structural`）。本体で、`json::to_string` などの型引数に渡せる。満たす型は次のとおり。満たさない型を渡すと `constraint_not_met`。
    - `int`・`float`・`fixed`・`bool`・`str`・`char`・`()`。 <!-- rule: constraint.serializable.scalars -->
    - 要素が満たす `list<T>`・タプル・`Option<T>`・`Result<T, E>`。キーが `str` か `int` で、値が満たす `map<K, V>`。 <!-- rule: constraint.serializable.containers -->
    - すべてのフィールド（バリアントの引数）が満たし、ホストが隠したフィールド（Rust で `pub` だけを付けていないフィールドと `#[yomi(private)]` のフィールド。[host の 2.5](../../host/02-registry.md#25-rust-の型と-yomi-の型の対応)）を持たない `struct`・`enum`（台本・パッケージのソース・ホストが登録したもの。`Range` を含む）。自分自身を含む型（`enum Tree { Leaf, Node(list<Tree>) }`）も、この規則で満たす。 <!-- rule: constraint.serializable.fields -->
    - 満たさない：関数の型・`Iter<T>`・`Identity`・`dyn Trait`・それを含む型、ホストが隠したフィールドを持つ型。台本・パッケージのソースの非公開のフィールド（[3.4](../03-items/04-structs-enums.md)）は、妨げにならない（Rust の `#[derive(Serialize)]` と同じく、すべてのフィールドを読み書きする）。 <!-- rule: constraint.serializable.not -->
  - 演算子のトレイト（`Add`・`Sub`・`Mul`・`Div`・`Rem`・`Neg`・`BitAnd`・`BitOr`・`BitXor`・`Shl`・`Shr`・`Not`・`Pos`。[3.6](../03-items/06-traits.md)）は、Rust と同じ形で制約に書ける：`T: Add<Output = T>`・`T: Mul<float, Output = T>`・`T: Neg<Output = T>`。
    - 二項の 10 個は、`<` の後ろに右辺の型（`Rhs`）を書ける。省くと、その型引数自身（`Self`）。単項の 3 つ（`Neg`・`Not`・`Pos`）は、右辺の型を書けない（`arg_count`）。 <!-- rule: constraint.operator.rhs -->
    - 結果の型 `Output` は、必ず書く（Yomi は `T::Output` の形の型を持たないため）。書かなければ `operator_trait_constraint`（引数 `trait`）。`Rhs`・`Output` には、型引数を含む型を書ける（`T: Add<U, Output = T>`）。 <!-- rule: constraint.operator.output -->
    - 本体では、制約に書いた演算子を、その型引数の値に使える（`a + b` の結果の型は `Output`）。`+=` などの複合代入も、`Output` が左辺の型と同じなら使える。制約に書いていない演算子は、型引数の値に使えない（`invalid_operation`）。 <!-- rule: constraint.operator.body -->
    - 制約を満たすかは、呼び出しで型引数に入る型について、その演算が型の検査を通るか（組み込みの演算、台本の `impl`、ホストが登録した演算子。[6.1](../06-expressions/01-overview.md)・[12.9](../12-builtins/09-traits.md)、[host の 2.4](../../host/02-registry.md#24-登録の書き方)）で決める。右辺の型・結果の型も一致しなければならない（`constraint_not_met`）。 <!-- rule: constraint.operator.met -->
    - 実行では、値が実行時に持つ型で演算を選ぶ（型ごとに展開しない）。 <!-- rule: constraint.operator.dispatch -->
  - **`where` 句**：制約は、宣言の `{` の前に `where T: 制約 + 制約, U: 制約` とも書ける（Rust と同じ。`fn biggest<T>(xs: list<T>) -> T where T: Ord {`）。意味は `<T: …>` に書いたときと同じで、両方に書けば合わせる。`where` は文脈つきの語（[1.5](../01-lexical.md#15-予約語と名前の種類)）。名前は、その宣言の型引数でなければならない（違えば `unknown_type`）。末尾のカンマを許す。`fn` のほか、`impl` の宣言（`impl<T> Box<T> where T: Ord {`。[3.6](../03-items/06-traits.md)・[3.7](../03-items/07-impl.md)）と、固有の `impl` の中の `fn`（[3.7](../03-items/07-impl.md)）にも書ける。`where` で始まる行を宣言の次の行に置くと、`{` で終わる行までを 1 つの宣言として読む（`fn f<T>(x: T) -> T` / `where` / `    T: Ord,` / `{`）。標準書式は、宣言と同じ行に ` where T: 制約, U: 制約` と書く形（型引数の順。[15 章](../15-format.md)）。 <!-- rule: generic.where-clause -->
  - **引数の `impl Trait`**：引数の型に `impl 制約 + 制約` と書くと、その制約を持つ名前のない型引数を宣言したのと同じ（`fn show(x: impl Describe) -> str` は `fn show<T: Describe>(x: T) -> str`。Rust と同じ）。制約には、上の組み込みのトレイトと利用者のトレイト（型引数つきも。`impl Convert<int>`）を書ける。`impl` を書いた引数ごとに別の型引数になる。`fn` と固有の `impl` の中の `fn`（[3.7](../03-items/07-impl.md)）の引数に書ける。戻り値・変数・フィールドなど、ほかの位置の `impl` は `unexpected_token`（`dyn` を使う）。診断・表示では、型引数の名前の代わりに書いた形（`impl Describe`）で示す。 <!-- rule: generic.impl-trait-arg -->
  - 呼び出しで、型引数に入る型が制約を満たさなければ `constraint_not_met`（引数 `name` は型引数の名前、`type`、`constraint`）。型引数を、制約のある型引数に渡すときは、渡す側も同じ制約（か、それを含む制約）を持たなければならない。 <!-- rule: constraint.not-met -->
- 型引数を持つ `fn` は、名前だけでは関数の値にできない（`generic_fn_value`。引数 `name`）。ターボフィッシュで型引数をすべて書いた形（`let g = total::<One>`・`wrap::<int>`）は、その型で呼ぶ関数の値になる（`_` は書けない。`unexpected_token`）。既定値は、型引数を含む型の引数にも書ける。そのとき式は、型引数を「どの型でもよい未知の型」として検査し、どの型引数でも合う定数式だけを受け付ける（`xs: list<T> = []`・`pick: Option<T> = None`。`x: T = "a"` は `type_mismatch`）。ただし、型が型引数そのもの（`x: T`）の引数には、数のリテラル（接尾辞 `fx` のないもの。`-` を前に付けたものも）を書ける（`gain: T = 0.5`）。省いた呼び出しでは、そのリテラルを呼び出しの位置に書いたものとして、上の「呼び出し」の 2 の順に合わせる（`T` が `fixed` なら `0.5` は `fixed`、決まらなければリテラル自身の型）。リテラルが決まった型に書けなければ（`T` が `str` など）、呼び出しの位置で `type_mismatch`。書き換える引数（`&mut`）には書けない（`type_mismatch`）。 <!-- rule: generic.no-fn-value -->
- **既定の型**：`fn` の型引数に、`=` のあとで既定の型を書ける（`fn unit<T: Real = float>(stream: str = "") -> T`。Rust の型引数の既定値と同じ形。制約のあとに書く）。呼び出しで、ほかの引数と位置の型から決まらなかった型引数は、この型になる（上の「呼び出し」の 3）。既定の型は、その型引数の制約を満たさなければならない（`constraint_not_met`）。`struct`・`enum`・`trait`・`impl`・`type` の型引数には書けない（`=` が `unexpected_token`）。 <!-- rule: generic.default-type -->
- **補足**：本体は 1 つだけ作る（値は実行時に自分の種類を持つので、型ごとに展開しない）。実行の速さは、型引数のない `fn` と同じ。

### 型引数の明示（`::<…>`）

呼び出しと型のパスでは、名前のすぐ後ろに `::<型, …>`（ターボフィッシュ）を書いて、型引数を明示できる（Rust と同じ）。

```yomi
fn first<T>(xs: list<T>) -> Option<T> {
    xs.iter().next()
}

fn demo() -> int {
    let none = first::<int>([])
    let n = "42".parse::<int>().unwrap_or(0)
    let names = Vec::<str>::new()
    let total = [1, 2].iter().sum::<int>()
    n + total + names.len() + none.unwrap_or(0)
}
```

```ebnf
turbofish = "::" "<" type_arg { "," type_arg } [ "," ] ">" ;
type_arg  = type | "_" ;
```

#### 書ける位置

- `fn`・パッケージの問い合わせのコマンド（`@` を付けない呼び出し）・組み込みの関数の呼び出し：`first::<int>(xs)`・`json::parse::<Item>(s)`・`channel::<str>()`。組み込みの関数で型引数を持つのは `channel`・`todo`・`collect`（1 つ）と `Ok`・`Err`（2 つ。`Ok::<int, str>(1)`）。 <!-- rule: turbofish.where -->
- メソッド形式の呼び出し：`p.with::<bool>(true)`。型引数を持つ `impl` のメソッドでは、メソッド自身の型引数だけを書く（`impl` の型引数は受け手の型で決まる）。組み込みの型のメソッドで型引数を持つのは、値の型を書く次の 4 つ。
  - `parse::<T>()`：読む型（値は `Result<T, ()>`）。 <!-- rule: turbofish.parse -->
  - `collect::<C>()`：集めた値の型（`list<int>`・`map<str, int>`・`str`）。 <!-- rule: turbofish.collect -->
  - `sum::<T>()`・`product::<T>()`：値の型。 <!-- rule: turbofish.sum-product -->
- 型の名前のあとのパスと、構造体のリテラル：`Vec::<int>::new()`・`Pair::<int, str>::new(1, "a")`・`Slot::<int>::Full(1)`・`Pair::<int, str> { a: 1, b: "x" }`。型引数は、その型の型引数（宣言の順）。 <!-- rule: turbofish.type-paths -->
- 文の行（`consume::<int>(x)`）・`${}` の中にも書ける。定数式（`const`・引数の既定値）では、定数になる形（`Ok::<int, str>(1)`・構造体のリテラル・列挙子）に書ける。 <!-- rule: turbofish.statement-and-interpolation -->

#### 規則

- 型引数は、宣言の順にすべて書く。`_` と書いたものは、明示しない型引数として、上の「呼び出し」の手順で決める（`pair::<_, str>(1, "a")`）。既定の型を持つ型引数（`<T = float>`）も省かずに書く（`_` なら既定の型）。 <!-- rule: turbofish.all-params -->
- 明示した型は、引数・位置の型より先に決まる。明示した型と引数・位置の型が合わなければ `type_mismatch`。制約を満たさなければ、推論したときと同じ診断（`constraint_not_met`）。 <!-- rule: turbofish.explicit-first -->
- `::<…>` のあとには、呼び出しの `(`、パスの続きの `::名前`、構造体のリテラルの `{` のどれかが続く。`fn` の名前のあとで何も続かなければ、関数の値（`let f = first::<int>`）。`@` を付けたコマンドの呼び出し（`@say::<str>(…)`）には書けない（`unexpected_token`）。 <!-- rule: turbofish.followed-by -->
- `::` を付けない `first<int>(xs)` は、比べる演算子 `<` として読む（Rust と同じ）。 <!-- rule: turbofish.needs-colons -->

#### 診断

- 数が違えば `arg_count`（`name` は呼んだ名前か型の名前、`expected`・`found` は型引数の数）。型引数を持たない `fn`・メソッド・型に書いても `arg_count`（`expected` は 0）。
- 型が合わなければ `type_mismatch`、制約を満たさなければ `constraint_not_met`、書く位置が違えば `unexpected_token`。

#### Rust との違い

- `Option::<int>::None`・`Some::<int>(1)` は書けない（`Option` の列挙子は `None`・`Some(…)` とだけ書く。位置の型で決まる）。
- 型引数を持つ `fn` を関数の値にするときは、`first::<int>` と型引数をすべて書く（`_` は書けない。Rust は `first` だけでも、使い方から決まれば値にできる）。
- `@` を付けたコマンドの呼び出しには書けない。

### 型引数を持つ struct と enum

`struct`・`enum` も、`fn` と同じ書き方（[3.1](../03-items/01-functions.md) の `type_params`。制約を含む）で、型引数を宣言できる（`struct Pair<A, B> { a: A, b: B }`・`enum Tree<T> { Leaf, Node(T, list<Tree<T>>) }`）。

- 型引数は、フィールド・バリアントの引数の型に使う。すべての型引数が、どこかに現れなければならない（`unused_type_param`）。同じ名前の型引数・同じモジュールの型と同じ名前は `duplicate_name`。 <!-- rule: generic-type.params-used -->
- **型を書くとき**は、型引数をすべて書く（`Pair<int, str>`・`ほか.Tree<int>`）。数が違えば `arg_count`。制約を満たさない型は `constraint_not_met`。 <!-- rule: generic-type.args-written -->
- 自分自身（と、互いに含む型）を中に書くときは、宣言の型引数をそのまま並べる（`Tree<T>`）。ほかの型を入れた形（`Tree<list<T>>`）は `recursive_type`。既定値の規則（[4.1](01-overview.md)）は、型引数を入れた形で調べる（`Pair<int, str>` の既定値は、`{ a: 0, b: "" }`）。 <!-- rule: generic-type.self-reference -->
- **値を作る**：struct のリテラル（`Pair { a: 1, b: "x" }`）と、バリアント（`Tree::Node(1, [])`・`Tree::Leaf`）の型引数は、フィールド・引数の値と、位置の型（[6.1](../06-expressions/01-overview.md) の `None` と同じ位置）から決める。決まらなければ `cannot_infer_type`（`let t = Tree::Leaf` など）。定数式（[3.2](../03-items/02-constants.md)）の中では、位置の型だけから決める（`const P: Pair<int, str> = Pair { … }`。型注釈がなければ `cannot_infer_type`）。型名に型引数を付けて値を作る書き方は持たない。 <!-- rule: generic-type.values -->
- パターン・フィールドの読み出し・代入・分解の `let` は、型引数を入れたフィールドの型で調べる。 <!-- rule: generic-type.field-types -->
- `${}` の文字列は、型引数を付けない型名で書く（`Pair { a: 1, b: x }`・`Tree::Leaf`）。 <!-- rule: generic-type.to-string -->
- ホストが登録する型（[host の 2.5](../../host/02-registry.md#25-rust-の型と-yomi-の型の対応)）は、フィールド・バリアントの引数の型に使う型引数を持てない。パッケージが登録する型は、台本の型の検査だけに使う、名前だけの型引数を持てる（`store::Table<Hero>`。値には入らない。[host の 2.5](../../host/02-registry.md#25-rust-の型と-yomi-の型の対応)）。トレイトの実装は、台本の側で書ける（[3.6](../03-items/06-traits.md)）。 <!-- rule: generic-type.host-types -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](../13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`cannot_infer_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`constraint_not_met`](../13-diagnostics/05-codes.md) | エラー | 型引数に入る型が、制約（`Eq`・`Ord`・`Key`・トレイト）を満たさない |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`generic_fn_value`](../13-diagnostics/05-codes.md) | エラー | 型引数を持つ `fn`・トレイトのメソッドを、型引数を書かずに関数の値にした（`fn` はターボフィッシュで型引数をすべて書けば値にできる） |
| [`invalid_dyn`](../13-diagnostics/05-codes.md) | エラー | `self` 以外の位置に `Self` を使うトレイト（`reason` が `self_type`）、関連関数を持つトレイト（`associated_fn`）、型引数を持つメソッドを持つトレイト（`generic_method`）、関連型の型を書いていないトレイト（`associated_type`。引数 `name`）、演算子のトレイト（`operator`）、`Key`・`Serializable`（`structural`）を `dyn` にした |
| [`invalid_map_key`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `map` のキーにできない型 |
| [`invalid_operation`](../13-diagnostics/06-codes-types-exprs.md) | エラー | この型には使えない演算 |
| [`operator_trait_constraint`](../13-diagnostics/05-codes.md) | エラー | 型引数の制約に書いた演算子のトレイト（`Add` など）に、結果の型 `Output` を書いていない |
| [`recursive_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 既定値を作るのに自分自身が要る型の宣言（`struct A { a: A }` など。`list`・`map`・`Option` を通す再帰と、`enum` の最初でないバリアントの再帰は許す） |
| [`structural_trait_impl`](../13-diagnostics/05-codes.md) | エラー | 型の形で決まるトレイト（`Key`・`Serializable`）を `impl` で実装しようとした |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`unknown_method`](../13-diagnostics/06-codes-types-exprs.md) | エラー | その型に無いメソッド |
| [`unknown_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 知らない型の名前（宣言されていないトレイトの名前、宣言の型引数でない `where` 句の名前も） |
| [`unused_type_param`](../13-diagnostics/05-codes.md) | エラー | `struct`・`enum` の型引数がフィールド・引数の型に現れない（`impl` の型の型引数を書かないときも） |

### Rust との違い

- 型ごとに展開しない（単相化しない）。本体は 1 つで、値が実行時に持つ型で動く。
- 既定の型（`<T = float>`）は `fn` の型引数にだけ書ける。
- 型引数の明示（`::<…>`）の違いは、上の「型引数の明示」。
