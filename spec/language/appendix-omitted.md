# 付録 A. 持たない機能

言語は、Rust の部分集合に、途中で止める・保存する・再開することを足したものである。次の機能は持たない。書いたときの診断と、代わりの書き方を示す。

Rust だけの書き方（`mod`・`static`・`extern crate`・属性 `#[…]`・`#![…]`（`#[deprecated]`・`#[non_exhaustive]`・契約・テスト・ラベルの属性を除く。[3.9](03-items/09-attributes.md)〜[3.12](03-items/12-label-attributes.md)）・マクロ `name!(…)`・`unsafe`・ライフタイム `'a`・`Box`）は、ほかの診断より先に `rust_only_syntax` で報告し、文面で Yomi での書き方を示す（引数 `what` は `mod`・`static`・`extern_crate`・`attribute`・`macro`・`unsafe`・`lifetime`・`box`、`name` は書いたもの）。行の頭の形（`mod`・`static`・`extern crate`・属性・マクロ・`unsafe`）は、ファイルの最上位、`fn` の本体の中、コア言語のファイルの本体の中の行で調べる。式の中のマクロ（`vec![1, 2]`）と `unsafe { … }`、型と型引数の位置のライフタイム、`Box::` で始まるパス（`Box` という名前のモジュールも型もないとき）も同じコードで報告する。`as`・`unwrap`・`set` などは、下の表のコードのまま、文面に代わりの書き方を添える。

ほかの言語の書き方のうち、次のものは `foreign_syntax`（引数 `what`・`new`）で報告し、文面で Yomi での書き方を示す。どの語も予約語ではない：下の形の行・式だけを調べ、同じ名前の変数・`fn` を使って文法に合うものには出さない。同じ行のほかの診断は出さない。`new` があるものは `yomi fix`（[host の 6.25](../host/06-cli/25-fix.md)）が置き換える。

| `what` | 書いたもの | Yomi での書き方 | `new` |
| --- | --- | --- | --- |
| `await` | `await h`・`h.await`（`h` は `Fiber`） | `join h`・`h.join()` | `join` |
| `await` | `await rx`・`rx.await`（`rx` は `Receiver`） | `recv rx`・`rx.recv()` | `recv` |
| `await` | `await work()`・`work().await`・`await spawn work()`（`work` はラベル） | `call work()` | `call` |
| `await` | `await flow::wait(1.0)`（停止型コマンド） | `@flow::wait(1.0)` | `@` |
| `await` | 待つものでない値と、`await h.join()` | `await` を消す | 空の文字列 |
| `await` | 型の決まらない値 | 上のどれか | なし |
| `var` | `var x = 1` | ラベル・`fn` の中では `let mut x = 1`、最上位では `save var x: int = 1` | `let mut`、最上位では `save var` |
| `elif` | `} elif 条件 {` | `} else if 条件 {` | `else if` |
| `and`・`or` | `a and b`・`a or b` | `a && b`・`a \|\| b` | `&&`・`\|\|` |
| `not` | `not a` | `!a` | なし（かける範囲が決まらない） |
| `fun`・`func`・`def`・`function` | `def f(…) {` | `fn f(…) -> 型 {` | なし |
| `choice_title` | `choice "問い" {` | 前の行に `@ui::say("問い")`、続けて `choice {` | なし |
| `nullable_type` | `T?`（`Int?`） | `Option<T>` | `Option<…>` |
| `bracket_type` | `名前[…]`（`list[int]`・`dict[str, int]`） | `名前<…>` | `<…>` で書いた型（`tuple[A, B]` は `(A, B)`） |
| `array_type` | `[T]`・`[T; 3]`・`T[]` | `list<T>` | `list<…>` |
| `union_type` | `T \| None`・`A \| B`・`Union[A, B]` | `Option<T>`、いくつかの型のどれかなら `enum` | `None` との組のときだけ、`Option<…>` |
| `function_type` | `(A) -> R`・`Fn(A) -> R`（`impl`・`dyn` が付いたものも）・`Callable[[A], R]` | `fn(A) -> R` | `fn(…) -> …` |

`…_type` は、型を書く位置だけで調べる。`new` は型の全体で、中にある形も一緒に直した書き方である（`dict[str, Int?]` は `map<str, Option<int>>`）。中の型の書き方が分からないとき（`Callable[..., R]` など）は `new` を持たない。`union_type` は、ラムダ式の引数とパターンの型の後ろの `|` には出さない。

ほかの言語の型の名前は `unknown_type` で報告し、文面で Yomi での書き方を示す。同じ名前の型を宣言したモジュールでは、その型を指す（報告しない）。名前を置き換えるだけで済むものは、引数 `new` に Yomi の型を持ち、`yomi fix` が置き換える。

| 書いたもの | `new` |
| --- | --- |
| `i32`・`isize`・`usize`・`Int`・`Integer`・`integer`・`Long`・`long` | `int` |
| `Float`・`Double`・`double` | `float` |
| `Str`・`string`・`CharSequence` | `str` |
| `Bool`・`boolean` | `bool` |
| `Char` | `char` |
| `List`・`Array`・`VecDeque`・`LinkedList`・`MutableList`・`ArrayList`・`Collection`・`Iterable`・`Sequence` | `list` |
| `IntArray`・`LongArray` | `list<int>` |
| `FloatArray`・`DoubleArray` | `list<float>` |
| `BooleanArray` | `list<bool>` |
| `Map`・`Dict`・`dict`・`Mapping`・`MutableMap`・`LinkedHashMap` | `map` |
| `Iterator` | `Iter` |
| `Optional` | `Option` |
| `Unit`・`None`・`NoneType`・`void` | `()` |
| `Nothing`・`Never`・`NoReturn` | `!` |

値の意味や型の形が変わるものは、`new` を持たず（`yomi fix` は書き換えない）、文面だけで示す。

| 書いたもの | 文面で示す書き方 |
| --- | --- |
| `i8`・`i16`・`i128`・`u8`・`u16`・`u32`・`u64`・`u128`・`Byte`・`Short`・`UByte`・`UShort`・`UInt`・`ULong` | `int`（値の範囲が違う） |
| `f32` | `float`（精度が違う） |
| `set`・`Set`・`HashSet`・`BTreeSet`・`MutableSet`・`LinkedHashSet`・`frozenset`・`FrozenSet` | `map<T, ()>` か、`list` の `unique` |
| `BTreeMap`・`TreeMap` | `map<K, V>`（挿入した順を保つ。順が要るところでキーを並べ替える） |
| `Box`・`Rc`・`Arc`・`Cell`・`RefCell` | 中の型 `T` をそのまま書く |
| `Pair`・`Triple`・`tuple`・`Tuple` | タプルの型 `(A, B)` |
| `Any`・`any`・`object`・`Union` | `enum` か型引数 |
| `Fn`・`FnMut`・`FnOnce`・`Callable`・`Function` | 関数の型 `fn(A, B) -> R` |

| 持たないもの | 理由 | 代わりの書き方 |
| --- | --- | --- |
| 幅・符号の違う整数（`i32`・`u8`・`u64` など）と、`f32` | 数の型を増やすと、変換と範囲の検査が型の数だけ増え、セーブの形も増える。整数は `int`（`i64`）、実数は `float`（`f64`）、固定小数点は `fixed` だけにする | `int` とビット演算（`n & 0xFF`）・`wrapping_*`・`checked_*`（[6.1](06-expressions/01-overview.md)）。`u8` などは `unknown_type` |
| `as` による数の変換 | `as` は、範囲外のときに黙って切り詰める・飽和する。失敗の道が式に出ない | 組み込み関数 `to_int`・`to_float`・`to_fixed`（[12.8](12-builtins/08-functions.md)。範囲外は実行時エラー。enum の判別値も `to_int`。[3.4](03-items/04-structs-enums.md)）、`x.floor()`・`x.round()`・`x.trunc()`（[6.1](06-expressions/01-overview.md)）、文字列からは `s.parse()`（[6.1](06-expressions/01-overview.md)）。式の中の `as` は `unexpected_token`（`use` の `as`（[9.3](09-modules/03-use.md)）は別） |
| `str` の添字 1 つ（`s[0]`） | Rust と同じく持たない。位置はバイトで数えるので、`s[i]` は 1 文字にならない | `s.chars().nth(i)`・`s.graphemes()` の反復子、範囲の切り出し `s[a..b]`（[6.1](06-expressions/01-overview.md)。バイトの位置）、`std::text` の `slice`（[packages/text.md](../packages/text.md)。書記素の位置）。`s[0]` は `invalid_operation` |
| 集合の型（`set`・`HashSet`・`BTreeSet`） | `map` と同じ働きで足りる。型を増やすと、セーブの形・`${}` の書き方・JSON の形も増える | 値を `()` にした `map<T, ()>`（`m.insert(k, ())`・`m.contains_key(k)`・`m.remove(k)`）。重複を除くだけなら `list` の `unique`（[3.1](03-items/01-functions.md)）。`set` は `unknown_type` |
| ライフタイム・参照の型・借用の検査 | 値はコピーの意味で受け渡す。参照を値として持つと、セーブに入れられない | 値の受け渡し。書き換えは `fn` の引数の `&mut`（[3.1](03-items/01-functions.md) の「書き換える引数」）。引数の型の `&T`・`&self`・呼び出しと `for` の `&式` は書けるが、値の写しと同じ意味（[3.1](03-items/01-functions.md) の「読むだけの参照の形」）。`'a` は `rust_only_syntax` |
| 初期値のない宣言（`let x;` のあとで代入する） | すべての経路で代入したかの検査が要る。値のない変数をなくすと、読む前に必ず値がある | 式の `if`・`match`（[6.1](06-expressions/01-overview.md)）で初期値を決める（`let x = if c { 1 } else { 2 }`）。値がまだないことは `Option`（`let mut x: Option<int> = None`）。`let x;` は `unexpected_token` |
| マクロ（`macro_rules!`・手続きマクロ） | 診断・整形・エディタの支援・ソースとの対応が難しくなる | `fn`・ブロック引数（[8.1](08-block-args.md)）・DSL（`名前.DSL名.yomi`）。`println!(…)` は `@ui::say(…)` か `${}` の文字列、`format!` は `"…${x}…"`、`vec![…]` は `[…]`、`assert!`・`assert_eq!`・`assert_ne!` は同じ名前の関数（`!` なし。[3.11](03-items/11-tests.md)）。`name!(…)` は `rust_only_syntax` |
| `async`・`await`・スレッド・共有の可変状態 | 実行は同期・単一スレッドで、時間を持たない（時間はホストが進める） | 停止型コマンドで止まって待つ。並行の流れはファイバー（[11.4](11-stops-fibers/04-fibers.md)） |
| `unsafe`・生のポインタ | 台本はホストの中で安全に動く前提である | なし。`unsafe` は `rust_only_syntax` |
| `mod`・`static`・`extern crate`・属性（`#[derive(…)]` など。`#[deprecated]`・`#[non_exhaustive]`・`#[requires]`・`#[ensures]`・`#![invariant]` は書ける）・`Box` | モジュールはファイルで決まり、パッケージは `yomi.toml` で決まる。比較・表示・写しは組み込みで、値は箱に入れずにそのまま持てる | モジュールはファイル（`a.yomi`・`a/b.yomi`）と `use a`（[9.1](09-modules/01-modules.md)）。`static` は `const` か `save var`。依存は `yomi.toml` の `[dependencies]`。`#[derive]` は要らない。`Box::new(x)` は `x`。どれも `rust_only_syntax` |
| クラス・継承 | 合成とトレイトで足りる | `struct`・`enum`・`trait`・`dyn`（[3.4](03-items/04-structs-enums.md)、[3.6](03-items/06-traits.md)） |
| `Option`・`Result` の `unwrap()`・`expect(msg)` | 値がないことを無視するための専用の語は持たない。値がないときの扱いを、書く人に選ばせる（添字 `xs[i]`・`m[k]` と演算は、Rust と同じく、実行時エラーで止まる。[host の 1.5](../host/01-execution/05-errors.md)） | `let Some(v) = x else { … }`・`if let`・`match`（[7.1](07-patterns.md)）、`?`（[3.1](03-items/01-functions.md)）、`unwrap_or`・`unwrap_or_else`・`unwrap_or_default`（[6.1](06-expressions/01-overview.md)）。書くと `unknown_method` |
| 例外（`throw`・`try`・`catch`） | 失敗の道が型に出ない | `Result`・`Option` と `?`（[6.1](06-expressions/01-overview.md)） |
| 暗黙の型変換（数の型の間など） | 意味が型から読めなくなる | 明示の変換（`to_int`・`to_float`・`to_fixed`。[12.8](12-builtins/08-functions.md)）。利用者の型の間の変換は `From`・`Into` で書き、呼び出し（`T::from(x)`・`x.into()`）と `?` だけが変換する（[12.9](12-builtins/09-traits.md)） |
| 関数の多重定義 | 呼び出しの意味が引数の型で変わり、診断と推論が難しくなる | 型ごとのメソッド（[3.7](03-items/07-impl.md)）・トレイト（[3.6](03-items/06-traits.md)） |
| 型の高度な機能（ジェネリックな関連型・高階の型・特殊化・型の計算） | 台本の用途に見合わない | 具体的な型・トレイトの制約（[4.4](04-types/04-generics.md)） |
| 実行時の反射（型の情報を読んで値を作るなど） | 決定性とセーブの互換を崩しやすい | ホスト側の `Value`・宣言ファイル（[host/02-registry.md](../host/02-registry.md)） |
