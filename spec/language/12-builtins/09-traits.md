## 12.9 組み込みのトレイト

組み込みのトレイトは、比べ（`Eq`・`Ord`）・`map` のキー（`Key`）・補間（`Lerp`）・`${}` での表示（`Display`）・既定の値（`Default`）・反復子（`Iterator`）・型の変換（`From`・`Into`）と、演算子のトレイト（`Add` など）である。名前と形は Rust に合わせる。

```yomi
struct Hp {
    value: int,
}

impl Eq for Hp {
    fn eq(self, other: Self) -> bool {
        self.value == other.value
    }
}

impl Display for Hp {
    fn fmt(self) -> str {
        "HP ${self.value}"
    }
}

fn show(h: Hp) -> str {
    "${h}"
}
```

### 一覧と Rust の名前

- 組み込みのトレイトは、次のものである：`Eq`・`Ord`・`Key`・`Lerp`（`Lerp<float>`・`Lerp<fixed>`）・`Display`・`Default`・`Iterator`・`From`・`Into`（[3.1](../03-items/01-functions.md)）。 <!-- rule: builtin-trait.list -->
- Rust の名前 `PartialEq` は `Eq`、`PartialOrd` は `Ord`、`Hash` は `Key` の別の名前で、制約・`impl`・`dyn` に書ける（`float` は NaN を持たないので、`Partial` の区別は要らない）。同じ名前のトレイトをモジュールで宣言すると、そのモジュールではそちらを指す。 <!-- rule: builtin-trait.rust-aliases -->

### `Eq`・`Ord`・`Key`

- `impl Eq for 型 { fn eq(self, other: Self) -> bool }` で、その型の `==`・`!=` の意味を決める。その型を含む型（`list<型>`、その型のフィールドを持つ `struct` など）の比較と、`list` の `contains` も、この `eq` を使う。実装しなければ、中身の比較。`eq` は、両方の値が同じ型のときだけ呼ばれる。`impl Eq` した型と、それを含む型は、`map` のキーにできない（`invalid_map_key`。制約 `Key` も満たさない。[4.1](../04-types/01-overview.md)、[3.1](../03-items/01-functions.md)）。`impl Eq` も、組み込みの型・ホストの型には書けない（`orphan_impl`）。 <!-- rule: builtin-trait.eq -->
- `impl Ord for 型 { fn cmp(self, other: Self) -> Ordering }` で、その型を並べ替えのキーにできる（`sort`・`sort_by_key`・`min_by_key`・`max_by_key`・`min`・`max`）。`Ordering` は組み込みの `enum`（`Ordering::Less`・`Ordering::Equal`・`Ordering::Greater`）。`Eq` を満たす型だけが実装できる（`constraint_not_met`）。`cmp` が `Ordering::Equal` を返すときは `eq` も真を返すように書く（守らなければ、並べ替えの結果は決まらない）。比べる演算子（`<` `<=` `>` `>=`）も、この `cmp` で決まる（[6.1](../06-expressions/01-overview.md)）。 <!-- rule: builtin-trait.ord -->
- `Key` は実装できない（`structural_trait_impl`。引数 `type`）。 <!-- rule: builtin-trait.key-not-implementable -->
- `Eq`・`Ord`・`Display` の `impl` は、値だけを見て選ばれる（`list` の中の値の比較や表示にも効くため。その値の型引数が何かは分からない）。そのため、これらの `impl` の本体では、`impl` の型引数が何の型かで決まるもの（`T::default()` のような関連関数・関連定数、それを必要とする `fn` の呼び出し）を使えない（`type_param_unknown`。引数 `name`・`trait`）。型引数の値のメソッド（`self.v.name()`）は使える（関連関数を使う `impl` のメソッドになりうるものを除く。そのときも `type_param_unknown`）。 <!-- rule: builtin-trait.by-value -->
  - `impl` の型引数に制約があるとき（`impl<T: Key> Eq for B<T>`）、`Eq`・`Display` の `impl` は、値の中の型引数の値が制約を満たすときだけ使う。満たさない値（`B<float>`）は、`impl` のない型と同じく、中身で比べ、決まった形で表示する。値から型引数の型が決まらないとき（`None`・空の `list`・引数のないバリアント・`dyn` に入れた値）と、制約がほかの型引数を含むとき（`X: Add<Y, Output = X>`）は、満たすものとして扱う。 <!-- rule: builtin-trait.by-value.constraints -->

### `Lerp`

- `impl Lerp for 型 { fn lerp(self, other: Self, x: float) -> Self }` で、その型を補間できるようにする（`std::tween` などが使う）。`x` は 0〜1 に収めずに渡す（範囲の外は外挿）。`x` が 0 なら `self`、1 なら `other` を返すように書く（守らなければ、トゥイーンの始まりと終わりの値が決まらない）。`int`・`float`・`fixed` には組み込みで実装してある（[6.1](../06-expressions/01-overview.md) の `a.lerp(b, x)`）。ほかの組み込みの型（`bool`・`str`・`list` など）には実装できない（`orphan_impl`）。 <!-- rule: builtin-trait.lerp -->
  ```yomi
  struct Pose { x: float, y: float, alpha: float }

  impl Lerp for Pose {
      fn lerp(self, other: Pose, x: float) -> Pose {
          return Pose { x: self.x.lerp(other.x, x), y: self.y.lerp(other.y, x), alpha: self.alpha.lerp(other.alpha, x) }
      }
  }
  ```
- `Lerp` は割合の型を引数に取る：`Lerp<R>`（Rust の `Add<Rhs>` と同じ形。`R` は `float` か `fixed`。ほかの型は `type_mismatch`）。`Lerp` と書けば `Lerp<float>`。`impl Lerp<fixed> for 型 { fn lerp(self, other: Self, t: fixed) -> Self }` は、割合を `fixed` で受け取る実装で、`float` を通さずに補間したい値（状態として保存し、機械をまたいで同じ結果にしたい値）に使う。`t` が 0 なら `self`、1 なら `other` を返すように書く。`int`・`fixed` には組み込みで実装してある（[6.1](../06-expressions/01-overview.md) の `a.lerp(b, t)`）。`float` とほかの組み込みの型には実装できない（`orphan_impl`）。`dyn Lerp<fixed>` も書けない（`invalid_dyn`。`reason` は `self_type`）。1 つの型に `Lerp<float>` と `Lerp<fixed>` の両方を実装してよく、どちらか一方だけでもよい（`std::tween` が使うのは `Lerp<float>`）。 <!-- rule: builtin-trait.lerp-ratio -->
- `a.lerp(b, t)` の実装は、`t` の型で選ぶ（`t` が `float` なら `Lerp<float>`、`fixed` なら `Lerp<fixed>`）。`t` が接尾辞のない数のリテラル（`0.5`・`1`）のときは、受け手の型が `Lerp<float>` を実装していれば `float`、`Lerp<fixed>` だけなら `fixed` として読む（型引数の受け手は、制約に書いた方）。受け手の型が `t` の型の `Lerp` を実装していなければ `type_mismatch`（`1.0.lerp(2.0, 0.5fx)`）。 <!-- rule: builtin-trait.lerp-dispatch -->

### `Display`

- `impl Display for 型 { fn fmt(self) -> str }` で、その型の値の `${}` での文字列を決める。文字列の `${}`、`x.to_string()`、ほかの値の中（`list` の要素・`struct` のフィールド・`Option` の中身など。`[a, b]` の各要素）にも効く。実装しない型は、決まった形（[6.1](../06-expressions/01-overview.md)）のまま。REPL・デバッガ・診断・JSON は、`Display` を使わず決まった形で表示する。利用者の `struct`・`enum` だけが実装でき、組み込みの型・ホストの型には書けない（`orphan_impl`）。`fmt` は `fn` と同じく停止せず、中の実行時エラーは、その `fn` の中のエラーとして報告する。`fmt` の中で自分の値を `${self}` と書くと、終わらない呼び出しになる（呼び出しの深さの上限で実行時エラー）。制約 `T: Display` と `dyn Display` を書ける。 <!-- rule: builtin-trait.display -->
- 制約 `Display` は、`impl Display` した型のほか、組み込みの型（`int`・`float`・`fixed`・`bool`・`char`・`str`・`()`・`Identity`・`Range`・`Ordering`・`list`・`map`・`Option`・`Result`・タプル）が、中身の型によらず満たす。`x.fmt()` は `"${x}"` と同じ文字列を返す（組み込みの型の値にじかに `3.fmt()` とは書けない。`to_string()` を使う）。`impl` のない利用者の型、関数の型、`Iter` は満たさない。`impl<T: Display> Display for U<T>` は、`U<int>` にも、`impl Display` した型を入れた `U<P>` にも効く。 <!-- rule: builtin-trait.display-built-in -->
  ```yomi
  struct Money { gold: int }

  impl Display for Money {
      fn fmt(self) -> str {
          return "${self.gold}G"
      }
  }
  ```

### `Default`

- `Default`（`fn default() -> Self`。関連関数）は、型の既定の値を作る（`int::default()`・`T::default()`）。組み込みで実装してある型と値：`int`（`0`）・`float`（`0.0`）・`fixed`（`0`）・`bool`（`false`）・`str`（`""`）・`list`（`[]`）・`map`（空）・`Option`（`None`）・`()`・要素がすべて `Default` のタプル（各要素の `default()`）。ほかの組み込みの型（`Result`・`Identity`・関数の型・`dyn`）とホストの型は実装しない。組み込みの型への `impl` は `orphan_impl`。
  - すべてのフィールドに既定値（[3.4](../03-items/04-structs-enums.md)）がある `struct` は、`impl` を書かずに `Default` を実装する（`P::default()` は `P { .. }` と同じ値。フィールドのない `struct` も含む）。その型に `impl Default` を書くと `duplicate_impl`。それ以外の `struct` と `enum` は、`impl Default for 型 { fn default() -> 型 { … } }` と書く。 <!-- rule: builtin-trait.default -->
  - 制約 `T: Default` を書ける。`dyn Default` は書けない（`invalid_dyn`）。 <!-- rule: builtin-trait.default-constraint -->
  ```yomi
  struct Stats { hp: int = 10, mp: int = 3 }
  struct Slot<T> { item: T }

  impl<T: Default> Default for Slot<T> {
      fn default() -> Slot<T> {
          return Slot { item: T::default() }
      }
  }

  fn fresh<T: Default>() -> T {
      return T::default()
  }
  ```

### `Iterator`

- `Iterator`（`type Item; fn next(&mut self) -> Option<Self::Item>`。Rust と同じ形）は、利用者の型を反復子にする。`impl Iterator for 型 { type Item = …; fn next(&mut self) -> Option<…> { … } }` と書く。
  - 実装した型の値は、`for x in 値` で回せ、`Iter<Item>` のメソッド（`map`・`filter`・`take`・`collect`・`count` など。[6.6](../06-expressions/06-ranges.md)）を呼べる。どちらも、値を写してから `next` を呼んで進める（元の変数は進まない。回しながら変数を進めるなら `while let Some(x) = it.next()`）。`next` は、利用者の `next` を呼ぶ。同じ名前のメソッドを型が持っていれば、そちらを呼ぶ。 <!-- rule: builtin-trait.iterator -->
  - 制約 `I: Iterator`・`I: Iterator<Item = int>` を書ける。`dyn Iterator<Item = int>` と書くと、`Iterator` を実装した利用者の型の値が入る（`for`・`next` で使える。セーブに入れられる）。`Item` を書かない `dyn Iterator` は `invalid_dyn`（`reason` は `associated_type`）。組み込みの反復子（`Iter<T>`）は入らない（`type_mismatch`。型を問わない反復子は `Iter<T>` で書く）。 <!-- rule: builtin-trait.iterator-constraint -->
  - `Iterator` は組み込みの名前（[1.5](../01-lexical.md#15-予約語と名前の種類)）。同じ名前のトレイトを宣言したモジュールでは、そちらを指す。 <!-- rule: builtin-trait.iterator-name -->
  ```yomi
  struct Countdown { n: int }

  impl Iterator for Countdown {
      type Item = int
      fn next(&mut self) -> Option<int> {
          if self.n == 0 {
              return None
          }
          self.n -= 1
          Some(self.n + 1)
      }
  }

  fn total<I: Iterator<Item = int>>(it: I) -> int {
      it.sum()
  }
  ```

### `From`・`Into`

- `From<T>`（`fn from(value: T) -> Self`）と `Into<T>`（`fn into(self) -> T`）は、型の変換を書く。Rust と同じ形で、`impl From<IoError> for AppError { fn from(e: IoError) -> AppError { … } }` と書き、`AppError::from(e)` で呼ぶ。型引数の違う `From`（`From<IoError>` と `From<str>`）を、1 つの型に並べて実装できる（[3.6](../03-items/06-traits.md) の「トレイトの型引数」）。`Type::from(x)` は、`x` の型で実装を選ぶ。合う実装がなければ `constraint_not_met`。 <!-- rule: from-into.traits -->
- `impl From<A> for B` があれば、`A` の値の `x.into()` は、その位置で求められる型が `B` のとき `B::from(x)` になる（Rust のブランケット実装と同じ。`impl Into<B> for A` は書かない）。`From` を書けない組（`B` が組み込みの型で、`orphan_impl` になるなど）のために、`impl Into<B> for A` も書ける。`x.into()` の行き先の型は、求められる型（型注釈・引数・戻り値など）で決める。同じ組に `From` と `Into` の両方を書くと `conflicting_impl`（引数 `trait`・`type`）。 <!-- rule: from-into.into -->
- どの型 `T` も、自分自身の `From` を満たす：`T::from(x)`・`x.into()` は、`x` の型が `T` なら `x` のまま。`impl From<T> for T` は書けない（`conflicting_impl`）。 <!-- rule: from-into.reflexive -->
- 制約に書ける（`T: From<int>`・`T: Into<str>`）。制約は、書いた `impl` で満たす（自分自身への変換と、`From` から得られる `Into` は、制約を満たさない）。`dyn Into<T>` は書ける。`dyn From<T>` は関連関数を持つので書けない（`invalid_dyn`）。 <!-- rule: from-into.constraint -->
- `Result` の `?` は、エラーの型を `From` で変える（[12.6](06-option-result.md)）。 <!-- rule: from-into.question -->
- 組み込みの実装は、自分自身への変換のほかは持たない（`int` から `float` などは `to_float` などで書く。[付録 A](../appendix-omitted.md)）。 <!-- rule: from-into.no-builtin-impls -->
- `From`・`Into` は組み込みの名前。同じ名前のトレイトを宣言したモジュールでは、そちらを指す。 <!-- rule: from-into.names -->
  ```yomi
  enum AppError {
      Io(int),
      Parse(str),
  }

  impl From<str> for AppError {
      fn from(e: str) -> AppError {
          AppError::Parse(e)
      }
  }

  fn parse(s: str) -> Result<int, str> {
      let r: Result<int, ()> = s.parse()
      r.map_err(|_| "数でない")
  }

  fn load(s: str) -> Result<int, AppError> {
      let n = parse(s)?
      Ok(n)
  }
  ```

### 演算子のトレイト

- **演算子のトレイト**：`Add`（`+`）・`Sub`（`-`）・`Mul`（`*`）・`Div`（`/`）・`Rem`（`%`）・`BitAnd`（`&`）・`BitOr`（`|`）・`BitXor`（`^`）・`Shl`（`<<`）・`Shr`（`>>`）・`Neg`（単項の `-`）・`Not`（単項の `!`）・`Pos`（単項の `+`）。`Pos` のほかは、形は Rust の `std::ops` と同じで、二項の 10 個は右辺の型の型引数（既定は `Self`）と、結果の型 `Output` を持つ。 <!-- rule: op-trait.list -->
  ```
  trait Add<Rhs = Self> { type Output; fn add(self, rhs: Rhs) -> Self::Output }   // Sub・Mul・Div・Rem・BitAnd・BitOr・BitXor・Shl・Shr も同じ（sub・mul・div・rem・bitand・bitor・bitxor・shl・shr）
  trait Neg { type Output; fn neg(self) -> Self::Output }   // Not も同じ（not）
  trait Pos { type Output; fn pos(self) -> Self::Output }   // 単項の +
  ```
  利用者は、これらを宣言せず（組み込み）、`impl` だけを書く。`impl Add for Meters by self.v {}` のように、フィールドに任せることもできる（上の「委譲」）。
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
  - `impl` には、`type Output = 型` を 1 つと、メソッドを 1 つ書く（`Output` がなければ `missing_impl_method`、引数 `name` は `Output`）。右辺の型（`<型>`）を省くと `Self`。メソッドの引数と戻り値の型は、`Rhs` を右辺の型に、`Self::Output` を `Output` の型に置き換えたものと同じでなければならない（`impl_signature_mismatch`）。`Self::Output` とは書けない（型を直に書く。`Self` は書ける）。`type Output` を、演算子のトレイトでない `impl` に書くと `unexpected_token`。型引数を持たないトレイトに `<型>` を付けると `arg_count`。 <!-- rule: op-trait.impl-shape -->
  - `Output` と右辺の型には、何の型でも書ける（`list<Vec2>`・`int` など）。関数の型・`dyn` は書けない（`invalid_operator_type`。引数 `type`）。 <!-- rule: op-trait.output-and-rhs -->
  - **実装できる型と書ける場所**：`Self` が利用者の `struct`・`enum` なら、その型のモジュール。`Self` が組み込みの型（`int`・`float`・`bool`・`str`・`Identity`）なら、右辺の型が利用者の `struct`・`enum` で、そのモジュール（`impl Mul<Vec2> for float` は `Vec2` のモジュールに書く）。ほかは `orphan_impl`。両方が組み込みの型の組（`impl Add<float> for int` など）は書けない（`orphan_impl`）。`Pos` だけは、`Self` が組み込みの型（数の型を除く）でも、`Output` が利用者の `struct`・`enum` なら、その型のモジュールに書ける（`impl Pos for str { type Output = Item … }` で、集めるブロックの中に `+"本文"` と書ける。数の型には書けない（`orphan_impl`））。ホストの型の演算子は、ホストが登録する（[host の 2.4](../../host/02-registry.md#24-登録の書き方)）。 <!-- rule: op-trait.where -->
  - 同じトレイト・`Self`・右辺の型の組の実装は、プログラム全体で 1 つ（`duplicate_impl`。ホストが登録したものとも重ならない）。右辺の型の**種類**が違えば、同じトレイトを同じ型に何度でも実装できる（`Mul<float>` と `Mul<Vec2>`）。種類は、型引数を除いた型の名前（`list<int>` と `list<str>` は同じ種類。タプルは要素の数ごとに別）。右辺が `impl` の型引数そのもの（`impl<T> Mul<T> for V<T>`）のときは、同じ値に当たりうる実装と並べられない（`Mul<int>` とは `duplicate_impl`。`Mul<V<T>>` は、`T` が `V<T>` と同じ型にならないので並べられる）。 <!-- rule: op-trait.one-impl -->
  - 型引数の値の演算（`T: Mul<U, Output = V>` の `a * b`）は、実行のときの両辺の値の種類で実装を選ぶ：右辺の種類が同じ実装、なければ右辺が型引数そのものの実装。決まった型に書いた演算と同じ実装になる（例外は、`Mul<T>` と `Mul<V<T>>` を並べた型を入れ子にした `V<V<int>>` と `V<int>` の演算だけで、型引数を通すと `Mul<V<T>>` を選ぶ）。 <!-- rule: op-trait.chosen-by-value -->
  - 演算子の実装は、`use` によらず、プログラムのどこからでも使える（`impl Eq` と同じ）。演算子のトレイトのメソッド（`add` など）は、メソッド形式（`a.add(b)`）や `Add::add(a, b)` では呼べない（演算子だけで使う。同じ名前の関数・メソッドと重ならない）。 <!-- rule: op-trait.global -->
  - 演算子のトレイトは、`dyn` にできない（`invalid_dyn`。`reason` は `operator`）。型引数の制約には、`Output` を書いた形で書ける（`T: Add<Output = T>`。[3.1](../03-items/01-functions.md)）。 <!-- rule: op-trait.no-dyn -->
  - メソッドの中の実行時エラーは、演算子を書いた式の実行時エラーになる（位置はメソッドの中）。`eq`・`cmp` と同じく停止点を持たない。仕事の量（[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）は、メソッドの命令で数える。 <!-- rule: op-trait.runtime-error -->
  - `Add`・`Sub`・`Mul`・`Div`・`Rem`・`Neg`・`BitAnd`・`BitOr`・`BitXor`・`Shl`・`Shr`・`Not`・`Pos` は、組み込みの名前（[1.5](../01-lexical.md#15-予約語と名前の種類)）。同じ名前のトレイト・型を宣言すると、そのモジュールでは宣言したものを指す（[1.5](../01-lexical.md#15-予約語と名前の種類) の「組み込みの名前を隠す」）。 <!-- rule: op-trait.names -->

### `Ordering` と比べの実行

- `Ordering` は、次の組み込みのメソッドを持つ（Rust の `Ordering` と同じ）。`o.reverse()`（`Less` と `Greater` を入れ替える）・`o.then(p)`（`o` が `Equal` なら `p`、そうでなければ `o`。`p` は先に評価する）・`o.is_eq()`・`o.is_ne()`・`o.is_lt()`・`o.is_gt()`・`o.is_le()`・`o.is_ge()`（`bool`）。 <!-- rule: ordering.methods -->
- `Ordering` は組み込みの名前（[1.5](../01-lexical.md#15-予約語と名前の種類)）。同じ名前の型を宣言したモジュールでは、`Ord` の `cmp` の戻り値の型を書けないので、`Ord` を実装できない。セーブのスキーマには現れない（どのプログラムでも同じ）。 <!-- rule: ordering.name -->
- `eq`・`cmp` の中の実行時エラーは、比較・並べ替えをした式の実行時エラーになる（位置は `eq`・`cmp` の中）。 <!-- rule: ordering.runtime-error -->
- `eq`・`cmp` も `fn` と同じく停止点を持たないので、比較や並べ替えの途中で止まることはない。 <!-- rule: ordering.no-stop -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](../13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`conflicting_impl`](../13-diagnostics/05-codes.md) | エラー | 同じ組の `From` と `Into`、自分自身への `From` を `impl` で書いた |
| [`constraint_not_met`](../13-diagnostics/05-codes.md) | エラー | 型引数に入る型が、制約（`Eq`・`Ord`・`Key`・トレイト）を満たさない |
| [`duplicate_impl`](../13-diagnostics/05-codes.md) | エラー | 同じトレイトと型の組の `impl` が 2 つある |
| [`impl_signature_mismatch`](../13-diagnostics/05-codes.md) | エラー | `impl` のメソッドの引数・戻り値の型が、トレイトの宣言と違う |
| [`invalid_dyn`](../13-diagnostics/05-codes.md) | エラー | `self` 以外の位置に `Self` を使うトレイト（`reason` が `self_type`）、関連関数を持つトレイト（`associated_fn`）、型引数を持つメソッドを持つトレイト（`generic_method`）、関連型の型を書いていないトレイト（`associated_type`。引数 `name`）、演算子のトレイト（`operator`）、`Key`・`Serializable`（`structural`）を `dyn` にした |
| [`invalid_map_key`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `map` のキーにできない型 |
| [`invalid_operator_type`](../13-diagnostics/05-codes.md) | エラー | 演算子のトレイトの右辺の型・`Output` に、書けない型（関数の型・`dyn` など）を書いた |
| [`missing_impl_method`](../13-diagnostics/05-codes.md) | エラー | `impl` に、トレイトの本体のないメソッド・値のない関連定数・関連型がない |
| [`orphan_impl`](../13-diagnostics/05-codes.md) | エラー | 型のモジュールでもトレイトのモジュールでもない場所に `impl` を書いた |
| [`structural_trait_impl`](../13-diagnostics/05-codes.md) | エラー | 型の形で決まるトレイト（`Key`・`Serializable`）を `impl` で実装しようとした |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`type_param_unknown`](../13-diagnostics/05-codes.md) | エラー | `Eq`・`Ord`・`Display` の `impl` の本体で、型引数が何の型かで決まるものを使った |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |

### Rust との違い

- `From`・`Into` は Rust と同じ形。自分自身への変換と、`From` から得られる `Into` は、Rust ではブランケット実装なので制約も満たすが、Yomi では呼び出し（`T::from(x)`・`x.into()`）だけに働き、制約は満たさない。`?` の変換も同じ形。
- `#[derive]` は書かない。`Eq`・`Ord`・`Key`・`Serializable` などは、型の形から決まるか、`impl` で書く。
