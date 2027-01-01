## 3.6 トレイト

トレイトは、型が持つメソッドの組を決める。`impl トレイト for 型` で型ごとに実装し、型引数の制約と `dyn トレイト` の値で使う。Rust のトレイトと同じ形で、既定の本体・親トレイト・関連定数・関連型を持てる。組み込みのトレイト（`Eq`・`Ord`・`Display` など）は [12.9](../12-builtins/09-traits.md) で定める。

```yomi
trait Describe {
    fn name(self) -> str
    fn tag(self) -> str {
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

```ebnf
trait_decl  = "trait" identifier [ type_params ] [ ":" bounds ] [ where_clause ] "{" { trait_item } "}" ;   (* トレイトの型引数（既定の値は書けない）。: の後ろは親トレイト。type_params・where_clause は 3.1 *)
bounds      = constraint { "+" constraint } ;   (* constraint は 3.1 *)
trait_item  = { attribute } ( trait_fn | assoc_const ) | assoc_type ;   (* attribute は 3.9 *)
trait_fn    = "fn" identifier [ type_params ] "(" ( self_param { "," param } [ "," ] | [ param { "," param } [ "," ] ] ) ")" [ "->" type ] [ where_clause ] [ block ] [ ";" ] ;   (* 後者は self を取らない関連関数 *)
assoc_const = "const" identifier ":" type [ "=" expression ] [ ";" ] ;                (* 関連定数。値は既定の値 *)
assoc_type  = "type" identifier [ ":" bounds ] [ ";" ] ;                         (* 関連型 *)
impl_decl   = "impl" [ type_params ] trait_ref "for" impl_target [ "by" "self" "." identifier ] [ where_clause ] "{" { impl_item } "}" ;   (* where_clause は 3.1。by は下の「委譲」 *)
trait_ref   = trait_path [ "<" type { "," type } ">" ] ;   (* trait_path は 3.1。<型> はトレイトの型引数か、演算子のトレイトの右辺の型 *)
impl_target = type_name [ "<" identifier { "," identifier } ">" ] ;
impl_item   = impl_fn | impl_const | type_def ;
impl_const  = "const" identifier ":" type "=" expression [ ";" ] ;
type_def    = "type" identifier "=" type [ ";" ] ;                               (* 関連型の型。演算子のトレイトでは Output *)
impl_fn     = [ "const" ] "fn" identifier [ type_params ] "(" ( self_param { "," param } [ "," ] | [ param { "," param } [ "," ] ] ) ")" [ "->" type ] [ where_clause ] block [ ";" ] ;   (* const fn は 3.2 *)
self_param  = [ "&" [ "mut" ] | "mut" ] "self" ;   (* `&mut self` は 3.1 の「書き換える引数」。`mut self` は 5.2 の「書き換えられる名前」。`&self` は `self` と同じ（3.1 の「読むだけの参照の形」） *)
type_name   = name_path ;   (* 組み込みの型と、struct・enum・ホストの型の名前（型引数は書かない）。name_path は 9.4 *)
```

トレイトの名前を書かない `impl 型 { … }`（固有のメソッドと関連関数）は [3.7](07-impl.md) で定める。

### 宣言と実装

- **宣言**：`trait` は、モジュールの最上位にだけ書ける（`declaration_not_allowed`）。宣言されていないトレイトの名前は `unknown_type`。名前は、同じモジュールの型・ほかの宣言と重ならない（`duplicate_name`）。メソッドの第 1 引数は `self` で、型は実装する型。第 1 引数に `self` を書かない `fn` は**関連関数**（下の「関連関数」）。`self` 以外の引数・戻り値の型には、実装する型を `Self` と書ける。本体のないメソッドは、`impl` で実装しなければならない。本体のあるメソッドは既定の実装で、`impl` で書き直せる。メソッドの名前は重ならない（`duplicate_name`）。トレイトは型引数を持てる（下の「トレイトの型引数」）。親トレイト・型引数を持つメソッド・関連定数・関連型も、Rust と同じ形で書ける（下の各項）。本体のない `trait T {}`・`impl T for X {}` は 1 行に書ける。 <!-- rule: trait.decl -->
- **公開範囲**：`pub trait` は、ほかのモジュールから使える（付けなければ、宣言したモジュールの中だけ。[9.5](../09-modules/05-visibility.md)）。トレイトのメソッド・関連定数・関連型と、`impl トレイト for 型` のメソッドは、トレイトと同じ公開範囲で、`pub` は書かない（`pub_not_allowed`。引数 `what` は `trait_method`・`trait_impl_method`）。`impl` の前にも書かない（`what` は `impl`）。 <!-- rule: trait.visibility -->
- **メソッドの本体**：`fn` の本体と同じ規則（[3.1](01-functions.md)）。`self` は引数で、代入しても呼び出し元に影響しない。第 1 引数を `&mut self` と書いたメソッドでは、`self` は書き換える引数で、書き込みは受け手の場所に入る（[3.1](01-functions.md) の「書き換える引数」）。既定の実装の中では、`self` はそのトレイトを実装した型の値として扱い、そのトレイトのメソッドだけを呼べる。 <!-- rule: trait.method-body -->
- **1 行の本体**：`trait`・`impl` の本体は、`{` と `}` を同じ行に書いて 1 行にできる（`trait Size { fn size(&self) -> int }`・`impl Size for One { fn size(&self) -> int { 1 } }`。Rust と同じ）。本体を持つ `fn` はその `}` で終わり、ほかの項目（本体のない `fn`・`const`・`type`）は `;` で終わる。最後の項目の `;` と、本体を持つ `fn` の後ろの `;` は書いても書かなくてもよい。中の `fn` の本体は、その行の中で閉じなければならない（[3.1](01-functions.md) の「1 行の本体」）。標準書式は 1 行のまま出す（[15.4](../15-format.md#154-文と式の書式)）。 <!-- rule: trait.one-line-body -->
- **実装**：`impl トレイト for 型` は、モジュールの最上位にだけ書ける。トレイトの名前は、ほかのモジュールのもの（`quest::Describe`）も、自分のモジュールを明示した形（`self::Describe`）も書ける（制約・親トレイト・`dyn`・引数の `impl` でも同じ。[9.4](../09-modules/04-paths.md)）。トレイトの、本体のないメソッドをすべて書く（足りなければ `missing_impl_method`。引数 `trait`・`name`・`type`）。トレイトにないメソッドは `unknown_impl_method`（引数 `trait`・`name`）。引数の数・型・書き換える引数かどうか（`self` と `&mut self` を含む）・戻り値の型は、トレイトの宣言の `Self` を実装する型に置き換えたものと同じでなければならない（`impl_signature_mismatch`。引数 `name`）。組み込みのトレイト（`Eq`・`Ord`・演算子のトレイト）のメソッドは `self` で受け、`&mut self` にできない（`impl_signature_mismatch`）。引数の名前と既定値は、トレイトの宣言のものを使う（`impl` の側の名前は本体の中だけ）。 <!-- rule: trait.impl -->
- **実装できる型**：利用者の `struct`・`enum`、ホストが登録した型、`int`・`float`・`bool`・`str`・`Identity`。型引数を持つ型には、`impl` の型引数を宣言して、そのまま並べて書く（`impl<A, B> Describe for Pair<A, B>`。型引数は、型の宣言と同じ数を、すべて違う名前で、`impl` の宣言と同じ順に並べる。`Pair<int, B>` のように型を入れた形は `invalid_impl_target`（`reason` は `type_args`）、数の違いは `arg_count`）。実行時の値は型引数を持たないので、1 つの型への実装は 1 つだけで、すべての型引数に当たる。`impl` の型引数に制約を付けられ（`impl<A: Describe, B> Describe for Pair<A, B>`）、その型を、制約を満たす型引数のときだけ実装したものとして扱う（本体では、制約のメソッドを呼べる）。型引数のない型には、`impl` の型引数を書けない（`unused_type_param`）。`list<T>`・`map<K, V>`・`Option<T>`・`Result<T, E>` にも、同じく `impl` の型引数をそのまま並べて実装できる（`impl<T: Describe> Describe for list<T>`。`map` のキーの型引数には `Key` の制約が要る）。実行時は値の種類（`list`・`map`・`Option`・`Result`）で選ぶ。組み込みの型と同じく、トレイトのモジュールにだけ書け、組み込みのトレイトは実装できない（`orphan_impl`）。メソッド形式では、組み込みのメソッド（`len` など）が勝つ。関数の型・`dyn`・`Iter`・タプル・`Range` には実装できない（`invalid_impl_target`。引数 `type`）。 <!-- rule: trait.impl-types -->
- **書ける場所**：型を宣言したモジュールか、トレイトを宣言したモジュール。組み込みの型とホストの型への実装は、トレイトのモジュールだけ。ただし、パッケージのソース（[host の 3.1a](../../host/03-packages.md#31a-パッケージのソース)）は、そのパッケージが登録した型を宣言したモジュールとみなす（ソースで、登録した型に組み込みのトレイトを実装できる）。ほかの場所は `orphan_impl`（引数 `trait`・`type`）。演算子のトレイトは、下の「組み込みのトレイト」の規則による。同じトレイトと型の組の実装は、プログラム全体で 1 つ（`duplicate_impl`。引数 `trait`・`type`）。 <!-- rule: trait.impl-where -->

### 関連関数

- **関連関数**：`self` を取らない `fn`（`fn make() -> Self`。本体を書けば既定の実装）。値を持たずに型から呼ぶ。
  - 呼び方は `型::名前(…)`（`Point::make()`・`int::default()`）、制約にそのトレイトを持つ型引数の `T::名前(…)`、既定の実装の中の `Self::名前(…)`、`トレイト名::名前(…)`（型は、呼び出しの位置で求められる型から決める。`let p: Point = Make::make()`。決まらなければ `cannot_infer_type`、その型が実装していなければ `constraint_not_met`）。型の名前の後ろに型引数は書かない（`Slot::default()` の型引数は、求められる型から決める）。 <!-- rule: trait.assoc-fn.call -->
  - 名前が `enum` のバリアントと重なるときは、バリアント。固有の `impl` の関連関数（[3.7](07-impl.md)）と重なるときは、固有の `impl` のもの。見えるトレイトのうち 2 つ以上が同じ名前の関連関数を持ち、型がどちらも実装していれば `ambiguous_method`。 <!-- rule: trait.assoc-fn.name-priority -->
  - `impl` では、トレイトと同じく `self` を書かずに実装する（`self` の有無が違えば `impl_signature_mismatch`）。メソッド形式（`x.make()`）では呼べない。関数の値にできない。 <!-- rule: trait.assoc-fn.impl -->
  - 型引数の `T::名前(…)` は、呼び出しの時に決まった型の関連関数を呼ぶ（型ごとに展開する場合と同じ結果）。`self` を取るメソッド（トレイトの既定の実装と `impl` のメソッド）の中でも同じで、`impl` の型引数・トレイトの型引数の `T::名前(…)`、既定の実装の中の `Self::名前(…)` は、値の型（`B<int>` なら `int`）の関連関数を呼ぶ。制約を通す呼び出し・`dyn` の値の呼び出しでも同じ（下の「`dyn`」）。型引数を入れ子にして自分を呼ぶ形（`T` から `N<T>` を作って呼ぶ）も書ける。 <!-- rule: trait.assoc-fn.type-param -->
  - 関連関数を持つトレイトは `dyn` にできない（`invalid_dyn`。引数 `reason` が `associated_fn`）。 <!-- rule: trait.assoc-fn.no-dyn -->
  ```yomi
  trait Summon {
      fn summon() -> Self
      fn wave() -> list<Self> {
          return [Self::summon(), Self::summon()]
      }
  }

  fn waves<S: Summon>() -> list<S> {
      return S::wave()
  }
  ```

### 呼び出し

- **呼び出し**：メソッド形式（`item.tag()`。[6.1](../06-expressions/01-overview.md)）か、`トレイト名::メソッド(値, …)`（ほかのモジュールのトレイトは `モジュール名::トレイト名::メソッド(…)`）。トレイトのメソッドは、`use` したモジュールのトレイトだけ見える（[6.1](../06-expressions/01-overview.md)）。トレイトのメソッドは関数の値にできない（`generic_fn_value`）。 <!-- rule: trait.call -->

### トレイトの型引数

- **トレイトの型引数**：`trait Convert<T> { fn convert(self) -> T }` のように、トレイトの名前のあとの `<…>` に型引数を宣言できる。型引数には、`fn` と同じく制約（`trait Fill<T: Make + Ord>`）と `where` 節（`trait Fill<T> where T: Make`）を書ける（既定の値は書けない）。制約は、既定の実装の本体の中で、その型引数の値に使える（`a < b`・`T::make()`）。トレイトを使う所（`impl Fill<int> for H`・`C: Fill<int>`）で、書いた型引数が制約を満たさなければ `constraint_not_met`。型引数は、メソッドの引数・戻り値・既定の実装の本体の型として使える。
  - トレイトを使う所では、型引数をすべて書く（`impl Convert<int> for P`・制約 `C: Convert<int>`・`dyn Convert<str>`）。数が違えば `arg_count`。型引数の違う同じトレイト（`Convert<int>` と `Convert<str>`）は、別のトレイトとして扱う：1 つの型に両方を実装でき（`duplicate_impl` は同じ型引数の組だけ）、制約・`dyn` は書いた型引数のものだけを満たす。メソッドの引数・戻り値の型は、トレイトの型引数を書いた型に置き換えたもの。 <!-- rule: trait.generic.args-written -->
  - 宣言の中で自分の型引数をそのまま並べた形（`trait Convert<T>` の中の `Convert<T>`）は、そのトレイト自身。 <!-- rule: trait.generic.own-params -->
  - `impl` の型引数を含む形（`impl<T> Convert<T> for Wrap<T>`）は、合う型引数の組ごとの実装として働く：`Convert<X>` を使う所で、トレイトの型引数と実装する型の型引数がそろえられれば（`T = X`）、その `impl` が `Convert<X>` の実装になる（`Wrap<str>` は `Convert<str>` を実装する）。同じ値に当たる実装がほかにあれば `duplicate_impl`（`impl<T> Convert<int> for Wrap<T>` と並べたときなど）。 <!-- rule: trait.generic.impl-params -->
  - 制約の型引数が同じ並びのほかの型引数を含む形（`fn get<T, C: Convert<T>>(c: C) -> T`）も書ける。本体では `c.conv()` の戻り値が `T` になる。呼び出す所で `T` と `C` が決まり、`C` が決まった `Convert<…>` を満たさなければ `constraint_not_met`。 <!-- rule: trait.generic.constraint-params -->
  - メソッド形式の呼び出し（`p.convert()`）で、受け手の型が型引数の違う同じトレイトを複数実装しているときは、戻り値の型が呼び出しの位置の型（[4.4](../04-types/04-generics.md) の「型引数」の 1）と同じものを呼ぶ（`let n: int = p.convert()`）。位置の型がない・どれとも合わない・複数が合うときは `cannot_infer_type`。 <!-- rule: trait.generic.ambiguous-method -->
  - 型引数を持つトレイトの既定の実装の中から、同じトレイトのメソッドを呼べる（`fn twice(&self) -> list<T> { [self.conv(), self.conv()] }`）。既定の実装は、インスタンス（`Convert<int>`・`Convert<str>`）ごとに、そのインスタンスのメソッドを呼ぶ。 <!-- rule: trait.generic.default-calls-self -->

### 親トレイト

- **親トレイト**：`trait Named: Describe + Display { … }` のように、名前（と型引数）の後ろの `:` に、実装する型が先に実装していなければならないトレイトを書く（Rust と同じ）。
  - 型引数を持つトレイトの親トレイトには、そのトレイトの型引数を書ける（`trait Loud<T>: Named<T>`）。`Loud<int>` の親トレイトは `Named<int>`。 <!-- rule: trait.super.params -->
  - 親トレイトを持つトレイトを `impl` した型が、親トレイトを実装していなければ `missing_supertrait_impl`（引数 `trait`・`supertrait`・`type`）。トレイトが、たどって自分の親トレイトになれば `cyclic_supertrait`（引数 `name`）。 <!-- rule: trait.super.missing -->
  - 制約 `T: Named` は、親トレイトの制約も満たす：本体で、親トレイトのメソッドを呼べ、`T` を親トレイトの制約を持つ `fn` に渡せる。トレイトの既定の実装の中でも、親トレイトのメソッドを呼べる。`dyn Named` の値でも、親トレイトのメソッドを呼べる（親トレイトが `dyn` にできないものなら、`dyn Named` もできない）。 <!-- rule: trait.super.constraint -->
  ```yomi
  trait Shape {
      fn area(&self) -> int
  }

  trait Solid: Shape {
      fn volume(&self, depth: int) -> int {
          self.area() * depth
      }
  }
  ```

### メソッドの型引数

- **メソッドの型引数**：トレイトのメソッドは、`fn convert<U: Show>(&self, x: U) -> str` のように、自分の型引数（制約・`where` も）を持てる。`impl` では、同じ数の型引数を、同じか緩い制約で書く（名前は違ってよい。数・制約が合わなければ `impl_signature_mismatch`）。呼び出しでは、ほかの `fn` と同じく、引数から型引数を決める（[4.4](../04-types/04-generics.md)）。型引数を持つメソッドを持つトレイトは `dyn` にできない（`invalid_dyn`。`reason` は `generic_method`）。 <!-- rule: trait.method-type-params -->

### 委譲（`by self.フィールド`）

- **委譲（`by self.フィールド`）**：`impl トレイト for 型 by self.フィールド` と書くと、`impl` に書かなかったトレイトのメソッドは、そのフィールドの同じ名前のメソッドを呼ぶ（Kotlin の委譲と同じ。Rust にはない）。`impl Describe for Labeled by self.inner { fn name(&self) -> str { … } }` は、`name` を書いた本体で、ほかのメソッド（既定の実装のあるものも）を `self.inner` のメソッドで実装する。`by` は、型（と `where` の前）のあとに書く。本体が空なら `{}` だけでよい（`impl Display for Labeled by self.inner {}`）。
  - 引数の `Self` は、その値のフィールドを渡す（`fn merge(&self, other: Self) -> Self` は `self.inner.merge(other.inner)`）。戻り値の `Self` は、結果をフィールドに入れ直して包む（`W { inner: 結果, ..self }`。ほかのフィールドは `self` のまま）。 <!-- rule: trait.delegate.self-args -->
  - `self` を取らないメソッド（関連関数。`Default` の `default`）は、フィールドの型の関連関数を呼ぶ（`W::default()` は `Inner::default()` を呼ぶ）。戻り値が `Self` なら、型のフィールドがそのフィールドだけのときに限り任せられる（ほかのフィールドの値が決まらないため）。 <!-- rule: trait.delegate.assoc-fn -->
  - 組み込みの `Eq`・`Ord` も任せられる（`self.inner == other.inner`、`self.inner` と `other.inner` の大小）。演算子のトレイト（`Add`・`Neg` など）も任せられ、`Output` を書かなければ、フィールドの型の同じトレイトの `Output` を写す（それがフィールドの型なら `Self`。`impl Add for Meters by self.v {}` は `Meters { v: self.v + rhs.v }`）。右辺の型（`Mul<int>`）が `Self` でなければ、そのまま渡す。 <!-- rule: trait.delegate.eq-ord -->
  - 任せられないのは、`Self` を中に持つ型（`Option<Self>`・`[Self]`・`fn(Self)` など）を引数・戻り値に使うメソッド、`&mut` の引数を持つメソッド、関連定数。これらは既定の実装を使うか、`impl` に書く（どちらもなければ `cannot_delegate`。引数 `trait`・`name`・`reason`。`reason` は、関連定数が `const`、`&mut` の引数が `mut_param`、`Self` を中に持つ型が `self_inside`、`self` を取らずに `Self` を返すのに型にほかのフィールドがあるときが `other_fields`、`self` を取らない関数でフィールドの型が分からないとき（`enum` の型など）が `no_field_type`。位置は `by`）。 <!-- rule: trait.delegate.not-possible -->
  - 関連型（`Iterator` の `type Item`）を `impl` に書かなければ、フィールドの型の同じトレイトの `impl` の型を使う（`impl Iterator for Steps by self.c {}` は、`c` の型の `type Item` を写す）。フィールドの型が型引数のとき、その型の `impl` が見つからないときは、`impl` に書く（なければ `missing_impl_method`）。 <!-- rule: trait.delegate.assoc-type -->
  - 写した関連型と、トレイトから写したメソッドの引数・戻り値の型と制約は、それを書いたモジュールで読む。委譲を書くモジュールに、その型の `use` は要らない。委譲を書くモジュールやほかのモジュールに同じ名前の型があっても、その型にはならない。 <!-- rule: trait.delegate.type-scope -->
  - フィールドの型は、そのトレイトを実装している（型引数なら、その制約を持つ。`impl<T: Describe> Describe for Holder<T> by self.item`）。ないフィールドは `unknown_field`、実装していない型は `unknown_method`（位置は `by`）。 <!-- rule: trait.delegate.field-implements -->
  - 既定の実装のあるメソッドも、フィールドに任せる（フィールドの型の実装を呼ぶ。その中の `self` はフィールドの値）。 <!-- rule: trait.delegate.default-methods -->

### 関連定数と関連型

- **関連定数**：トレイトに `const MAX: int` と書くと、`impl` ごとに値を決める定数になる（`const NAME: str = "x"` のように値を書けば既定の値で、`impl` で書き直せる）。`impl` では `const MAX: int = 3` と書く（値のない関連定数がなければ `missing_impl_method`、型が違えば `impl_signature_mismatch`）。値は定数式（[3.2](02-constants.md)）。読み方は `型::MAX`、制約にそのトレイトを持つ型引数の `T::MAX`、既定の実装・`impl` の中の `Self::MAX`。`型::MAX` は、ほかの定数式と `const fn` の本体でも使える（`impl` の型引数で決まる値（`T::MAX + 1`）は `not_constant`）。`;` で終えてもよい。関連定数を持つトレイトは、関連関数と同じく `dyn` にできない（`reason` は `associated_fn`）。 <!-- rule: trait.assoc-const -->
- **関連型**：トレイトに `type Item` と書くと、`impl` ごとに決める型になる（`type Item: Show` のように、満たすべき制約を書ける）。`impl` では `type Item = int` と書く（なければ `missing_impl_method`、トレイトにない名前は `unknown_impl_method`、制約を満たさなければ `constraint_not_met`）。`;` で終えてもよい。
  - トレイトと `impl` の中では `Self::Item`、制約にそのトレイトを持つ型引数では `T::Item` と書いて、その型を表す。`impl` の中の `Self::Item` は、`impl` で決めた型と同じ。 <!-- rule: trait.assoc-type.paths -->
  - 制約に `T: Container<Item = int>` と書くと、関連型が決まった型だけが満たす（違えば `constraint_not_met`）。本体では、`T::Item` を `int` として扱う。 <!-- rule: trait.assoc-type.constraint -->
  - `<T as Container>::Item` と、どのトレイトの関連型かを書いてもよい（`T::Item` と同じ型。`T` は型引数か `Self`。トレイトが宣言されていなければ `unknown_type`）。 <!-- rule: trait.assoc-type.qualified -->
  - 関連型の制約のトレイトが関連型を持てば、`T::Item::Key` のように続けて書ける（`type Item: Keyed` のとき。`<T as Container>::Item::Key` も同じ。4 段まで）。 <!-- rule: trait.assoc-type.chained -->
  - 関連型は、`fn` の見えない型引数として扱い、呼び出しで、`T` に入る型の `impl` から決める。 <!-- rule: trait.assoc-type.inferred -->
  - `struct`・`enum` のフィールドの型にも、型引数の関連型を書ける（`struct Holder<B: Bag> { bag: B, last: Option<B::Item> }`。`T::Item::X`・`<B as Bag>::Item` も同じ）。関連型は型引数ではなく、型引数に入る型から決まる（`Holder<Ints>` の `last` は `Option<int>`、型引数 `U: Bag` を入れた `Holder<U>` では `Option<U::Item>`、`Holder<dyn Bag<Item = int>>` では `Option<int>`）。型の名前は書いた型引数だけで表す（`Holder<Ints>`）。値を作るときの関連型のフィールドの値は、型引数から決まる型と合わなければ `type_mismatch`。制約に `B: Bag<Item = int>` と書いた型引数の `B::Item` は、その型。関連型だけに使った型引数も、使った型引数として数える。 <!-- rule: trait.assoc-type.in-fields -->
  - 関連型を持つトレイトの `dyn` は、すべての関連型の型を書く（`dyn Container<Item = int>`。親トレイトの関連型も書く。`dyn Named<Item = int>`）。書いた型の関連型を持つ実装の値だけが入る（違えば `type_mismatch`）。そのメソッドの `Self::Item` は、書いた型になる。書いていない関連型があれば `invalid_dyn`（`reason` は `associated_type`、引数 `name` はその名前）、トレイトにない名前は `unknown_impl_method`、同じ名前を 2 回書けば `duplicate_name`、関連型の制約を満たさなければ `constraint_not_met`。関連型の型の違う `dyn` は別の型（`dyn Container<Item = int>` と `dyn Container<Item = str>`）。`T: Container<Item = int>` の型引数に渡せる。 <!-- rule: trait.assoc-type.dyn -->
  ```yomi
  trait Container {
      type Item
      fn get(&self) -> Self::Item
  }

  struct Box1 { v: int }

  impl Container for Box1 {
      type Item = int
      fn get(&self) -> Self::Item {
          self.v
      }
  }

  fn first<C: Container>(c: C) -> C::Item {
      c.get()
  }

  fn plus_one<C: Container<Item = int>>(c: C) -> int {
      c.get() + 1
  }
  ```

### 制約

- **制約**：型引数の制約にトレイトを書ける（`fn show_all<T: Describe>(xs: list<T>)`。[3.1](01-functions.md)）。本体で、型引数の値のメソッドを呼べる。呼び出しで、型がトレイトを実装していなければ `constraint_not_met`。 <!-- rule: trait.constraint -->

### `dyn`

- **`dyn`**：`dyn トレイト` は、そのトレイトを実装したどの型の値も入る型（`let things: list<dyn Describe> = [item, 3]`）。期待される型が `dyn トレイト` の位置（型注釈・引数・戻り値・`list` の要素など、[6.1](../06-expressions/01-overview.md) の `None` と同じ位置）に、実装した型の値を書くと、その値のまま `dyn` の値になる。実装していなければ `type_mismatch`。`dyn` の値でできるのは、そのトレイトのメソッドの呼び出しと、変数・引数・戻り値・`list`・`map` の値・`Option` などに入れること、`match` の型のパターンで元の型に戻すこと（`match d { x: Item => …, n: int => …, _ => … }`。[7.1](../07-patterns.md)）だけ（`==`・`map` のキーにはできない）。型のパターンに書ける型は、そのトレイトを実装した、型引数を持たない型（`dyn_pattern_type`。引数 `type`。型引数を持つ型の値は、実行時に型引数を持たないため）。型引数を持つトレイトの `dyn` は、型引数を書く（`dyn Convert<str>`）。`self` 以外の位置に `Self` を使うメソッドを持つトレイト（`Eq`・`Ord` を含む）は、`dyn` にできない（`invalid_dyn`。引数 `trait`、`reason` は `self_type`）。関連関数・関連定数を持つトレイト（`Default` を含む）も同じ（`reason` は `associated_fn`）。型引数を持つメソッドを持つトレイトは `generic_method`。関連型を持つトレイト（`Iterator` を含む）は、関連型の型を書く（`dyn Iterator<Item = int>`。書かなければ `associated_type`）。`dyn` の値の `${}` は、元の値の表示。 <!-- rule: trait.dyn -->
- **`dyn` の値とメソッドの表**：`impl` の型引数の関連関数を使うメソッドを持つトレイト（`impl<T: Make> Fill for B<T>` の `fill` が `T::make()` を呼ぶ）の `dyn` の値は、元の値に、その型（`B<int>`）のメソッドの表を組にして持つ（Rust の vtable と同じ）。メソッドの呼び出しは表を通り、型引数の型に合った関連関数に届く。`${}`・型のパターンで見える値は、元の値のまま。セーブには、元の値と表の関数の名前で入る（[host の 4.3](../../host/04-save/03-body.md) の「関数の値」）。 <!-- rule: trait.dyn-method-table -->
- **実行**：メソッドは、値が実行時に持つ型（`struct`・`enum` の型名、`int` などの種類）で呼び分ける。型ごとに展開しない。関連関数を持つトレイトを制約に持つ型引数の `fn` は、呼び出しで決まった型の関連関数を、見えない引数として受け取る（関数の値。停止点をまたがないので、セーブには入らない）。`impl` の型引数の関連関数を使う `self` のメソッドも、値の型（`B<int>`）に合った関数の表を、同じく見えない引数として受け取る（値だけで選ばれる `Eq`・`Ord`・`Display` の `impl` は受け取らない。[12.9](../12-builtins/09-traits.md)）。 <!-- rule: trait.dispatch -->

- **セーブ**：`dyn` の値は、元の値のままセーブに入る（[host/04-save/](../../host/04-save/README.md)）。`impl` はコードなので、変えてもセーブの形は変わらない。ロードでは、値の型（制約つきの `impl` なら、型引数に入る値の型も、値をたどって）が、いまの台本でそのトレイトを実装しているかを確かめる。 <!-- rule: trait.dyn-save -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`ambiguous_method`](../13-diagnostics/06-codes-types-exprs.md) | エラー | メソッドの形で呼べる可視の関数・トレイトのメソッドが複数ある |
| [`arg_count`](../13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`cannot_delegate`](../13-diagnostics/05-codes.md) | エラー | `impl … by self.フィールド` で、フィールドに任せられないメソッド（`Option<Self>` のように `Self` を中に持つ型を引数・戻り値に使う・`self` を取らずに `Self` を返すのに型にほかのフィールドがある・`&mut` の引数がある・関連定数）を、トレイトにも `impl` にも本体なしのままにした |
| [`cannot_infer_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`constraint_not_met`](../13-diagnostics/05-codes.md) | エラー | 型引数に入る型が、制約（`Eq`・`Ord`・`Key`・トレイト）を満たさない |
| [`cyclic_supertrait`](../13-diagnostics/05-codes.md) | エラー | トレイトが、ほかのトレイトをたどって自分の親トレイトになっている |
| [`declaration_not_allowed`](../13-diagnostics/07-codes-modules.md) | エラー | ラベルの中に書けない宣言（`save var`・`persistent var`・`label` など）、型引数を持つ `impl` の関連定数 |
| [`duplicate_impl`](../13-diagnostics/05-codes.md) | エラー | 同じトレイトと型の組の `impl` が 2 つある |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`dyn_pattern_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 型のパターンを、型が `dyn` の対象のいちばん外のほかに書いた |
| [`generic_fn_value`](../13-diagnostics/05-codes.md) | エラー | 型引数を持つ `fn`・トレイトのメソッドを、型引数を書かずに関数の値にした（`fn` はターボフィッシュで型引数をすべて書けば値にできる） |
| [`impl_signature_mismatch`](../13-diagnostics/05-codes.md) | エラー | `impl` のメソッドの引数・戻り値の型が、トレイトの宣言と違う |
| [`invalid_dyn`](../13-diagnostics/05-codes.md) | エラー | `self` 以外の位置に `Self` を使うトレイト（`reason` が `self_type`）、関連関数を持つトレイト（`associated_fn`）、型引数を持つメソッドを持つトレイト（`generic_method`）、関連型の型を書いていないトレイト（`associated_type`）、演算子のトレイト（`operator`）、`Key`・`Serializable`（`structural`）を `dyn` にした |
| [`invalid_impl_target`](../13-diagnostics/05-codes.md) | エラー | `type`：実装できない型（`Iter`・関数の型・`dyn`・タプル・`Range`）に `impl` を書いた |
| [`invalid_operator_type`](../13-diagnostics/05-codes.md) | エラー | 演算子のトレイトの右辺の型・`Output` に、書けない型（関数の型・`dyn` など）を書いた |
| [`missing_impl_method`](../13-diagnostics/05-codes.md) | エラー | `impl` に、トレイトの本体のないメソッド・値のない関連定数・関連型がない |
| [`missing_supertrait_impl`](../13-diagnostics/05-codes.md) | エラー | トレイトを実装した型が、その親トレイトを実装していない |
| [`operator_trait_constraint`](../13-diagnostics/05-codes.md) | エラー | 型引数の制約に書いた演算子のトレイト（`Add` など）に、結果の型 `Output` を書いていない |
| [`orphan_impl`](../13-diagnostics/05-codes.md) | エラー | 型のモジュールでもトレイトのモジュールでもない場所に `impl` を書いた |
| [`pub_not_allowed`](../13-diagnostics/07-codes-modules.md) | エラー | `pub` を書けないところに書いた（`what` は `reexport`（再公開できない `use`。`std::f64::consts` そのもの）・`impl`・`trait_method`・`trait_impl_method`・`variant`（enum のバリアント）・`variant_field`（バリアントのフィールド）・`script`（ブロックの埋め込み。[3.8](../03-items/08-embed.md)）） |
| [`structural_trait_impl`](../13-diagnostics/05-codes.md) | エラー | 型の形で決まるトレイト（`Key`・`Serializable`）を `impl` で実装しようとした |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`unknown_field`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `struct`・バリアントに無いフィールド（読み出し・代入・リテラル・パターン。[6.1](../06-expressions/01-overview.md)、[6.2](../06-expressions/02-literals.md)） |
| [`unknown_impl_method`](../13-diagnostics/05-codes.md) | エラー | `impl` に、トレイトにないメソッド・関連定数・関連型を書いた |
| [`unknown_method`](../13-diagnostics/06-codes-types-exprs.md) | エラー | その型に無いメソッド |
| [`unknown_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 知らない型の名前（宣言されていないトレイトの名前、宣言の型引数でない `where` 句の名前も） |
| [`unused_type_param`](../13-diagnostics/05-codes.md) | エラー | `struct`・`enum` の型引数がフィールド・引数の型に現れない（`impl` の型の型引数を書かないときも） |

### Rust との違い

- 委譲（`impl Trait for W by self.inner`）を書ける（Kotlin の `by`。Rust にはない）。
- メソッドは実行時の値の型で呼び分け、型ごとに展開しない（実行の速さは同じ）。
- ジェネリックな関連型・特殊化はない（付録 A）。
- 型引数を持つ型への `impl` は、`impl` の型引数をそのまま並べた形だけ（`impl Describe for Vec<i32>` に当たる `list<int>` への実装は書けない）。値が実行時に型引数を持たないため、1 つの種類の型に実装は 1 つ。
