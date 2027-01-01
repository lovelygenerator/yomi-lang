## 9.3 use

`use` は、ほかのモジュール・パッケージ・その中の項目の名前を、短く書けるように持ち込む。Rust の `use` と同じ形（`use a::b`・`use a::{b, c}`・`use a::*`・`pub use`）で書く。

```yomi
use std::text

pub(crate) const SHOP_NAME: str = "道具屋"

pub fn title(name: str) -> str {
    "${SHOP_NAME}：${name}（幅 ${text::width(name)}）"
}
```

```ebnf
use_decl    = [ visibility ] "use" import_tree ;                  (* visibility は 9.5。`pub use` は再公開 *)
import_tree = import_path [ "as" identifier ]
            | import_path "::" "*"                                   (* 下の「use … ::*」 *)
            | [ import_path "::" ] "{" import_tree { "," import_tree } [ "," ] "}"
            | "self" [ "as" identifier ] ;                           (* `{ }` の中だけ。下の「use a::{self, …}」 *)
import_path = [ path_head "::" ] identifier { "::" identifier } ;  (* 下の「use self::…・super::…・crate::…」 *)
path_head   = "self" | "crate" | "super" { "::" "super" } ;
```

- `use story::ch1` のように、ほかのモジュールを参照する。標準パッケージ（`yomi-std` の `flow` `input` `math` `text` など）は、`use std::flow` のように、名前空間 `std` を付けて `use` する。名前空間を持つパッケージ（`yomi-present` の `audio`・`image`・`screen`、`yomi-sketch` の `gfx`・`frame` など。[host の 3.1](../../host/03-packages.md#31-パッケージ)）は、`use present::audio`・`use sketch::gfx` のように、その名前空間を付けて `use` する。ホストが作るパッケージと `yomi-ui` の `ui` は、名前空間を持たず、`use ui` のように、名前だけで `use` する。 <!-- rule: use.module -->
- `{ }` で、複数の名前をまとめて書ける。パスの前半を共通にでき、入れ子にでき、末尾のカンマを許す（Rust の `use` と同じ形）。`{ }` の中では改行できる（整形の形は [15.6](../15-format.md#156-複数行の式)）。`use story::{ch1, part::{a, b}}` は、`use story::ch1`・`use story::part::a`・`use story::part::b` と同じ。`{ }` が空のとき、`{ }` の入れ子が深すぎる（16 段を超える）ときは、構文エラー。 <!-- rule: use.braces -->
- **`use a::{self, …}`**：`{ }` の中の `self` は、`{ }` の前のパスそのものを `use` する（Rust と同じ）。`use story::{self, ch1}` は、`use story`・`use story::ch1` と同じ。`as` で別名を付けられる（`use story::{self as s}`）。 <!-- rule: use.self-in-braces -->
- **`use self::…`・`use super::…`・`use crate::…`**：パスの頭の `self::` は書いたモジュール、`super::` は親のモジュール（`super::super::` と重ねられる）、`crate::` はクレートの最上位（[9.5](05-visibility.md)）を指す（Rust と同じ）。`parser` の中の `use self::token::*` は `use parser::token::*`、`story::ch1` の中の `use super::K` は `use story::K` と同じ（`use self::Color::Red`・`use self::Rank::*` は下の「`use 型::バリアント`」）。最上位のモジュールの `super::` は、指すモジュールがないので `unknown_module`。 <!-- rule: use.self-super-crate -->
- **`use パッケージ::コマンド`**：パッケージのコマンドを 1 つ、名前だけで使える（Rust の `use std::mem::swap` と同じ）。`use std::text::len` のあと、`len(s)` と書ける（パッケージを `use` したことにもなる。`text::len(s)` は `use std::text` がなければ書けない）。`as` で別名を付けられる（`use std::text::len as bytes`）。停止型のコマンドは `@len(…)` と同じく `@` を付けて呼ぶ。`pub use std::text::len` で再公開すると、ほかのモジュールは `facade::len(s)` と書け、`use facade::len`・`use facade::*` でも名前だけで書ける。`pub` のない `use` で入れたコマンドを、ほかのモジュールから `facade::len` と書くと `private_item`。パッケージにないコマンドは `unknown_item`。同じ名前を 2 度 `use` すると `duplicate_import`。 <!-- rule: use.package-command -->
- **本体の中の `use`**：`use` は、本体（`fn`・ラベル・メソッド）の中のブロックにも書ける（Rust と同じ）。その名前は、そのブロックの中だけで、ブロックの最初の文から使える。ブロックの中の `fn`（[3.1](../03-items/01-functions.md)）の本体からも見える。書けるのは、モジュール・パッケージ・モジュールの項目（`use inner::f`）・パッケージのコマンド（`use std::text::len`）・`std::f64::consts` の定数・`enum` のバリアント・`*`（`use inner::*`・`use std::text::*`・`use Color::*`）。本体の中の名前は、同じ名前の最上位の宣言や `use` の名前を、そのブロックの中だけ隠す。`*` で入る名前は、本体の中で名前を指した `use` の名前を隠さない。値を返すブロック（`{ … }` の式・式の `if`・`match` の枝・ラムダ式のブロック）の中にも書ける（Rust と同じ）。`use モジュール::*` で、そのモジュールが `pub use` で再公開したモジュール・パッケージ・`pub use std::text::*` のコマンドも入る。ほかの規則（`private_item`・`duplicate_import`・`unused_import` など）は、最上位の `use` と同じ。 <!-- rule: use.in-body -->
- `use` したモジュールは、パスの最後の 1 語で使う（`use story::ch1` のあとは `call ch1::start()`、`ch1::favor`）。`as` で別名を付けると、別名で使う（`use story::ch1 as c` のあとは `c::start`）。 <!-- rule: use.last-segment -->
- **`use モジュール::名前`**：ほかのモジュールの項目（ラベル・`fn`・変数・定数・型・型の別名・トレイト・identity）1 つを、名前だけで使える（Rust と同じ）。`use story::start` のあとは `call start()`、`use inner::Item as It` のあとは `It { … }`、`use cast::門番` のあとは `門番「…」`。
  - そのモジュールにその名前がないときは `unknown_item`。使えない非公開（[9.5](05-visibility.md)）の名前は `private_item`。 <!-- rule: use.item.unknown-or-private -->
  - 同じ名前の宣言を、`use` したモジュールに書くと `duplicate_name`。`*` で入る同じ名前より先に使う。 <!-- rule: use.item.duplicate -->
  - 台本のどこでも名前だけで書かなければ、警告（`unused_import`。引数 `name` は `use` に書いたパス）。`self::名前`・`名前::…`（型の関連定数・バリアント）で書いても、使ったことになる。`pub use`（`pub(…) use` も）は、ほかのモジュールが使うので、警告しない。 <!-- rule: use.item.unused -->
- 別名は、`a::util` と `b::util` のように、最後の 1 語が同じモジュールを両方 `use` するときに使える。パッケージ（標準パッケージを含む）には別名を付けられない（`package_alias`）。標準パッケージ・名前空間を持つパッケージは、`use present::audio` のあと `audio::play(…)`、`use sketch::gfx` のあと `gfx::circle(…)` と、名前だけで使う。 <!-- rule: use.alias -->
- パッケージとモジュールの名前（パス）が同じになったら、エラー（`duplicate_module`）。名前空間を持つパッケージは、`名前空間::名前` の全体が同じときだけ（`sketch/gfx.yomi` と `sketch::gfx`）。名前空間の語で始まる、ほかのモジュール（`sketch.yomi`・`sketch/util.yomi`）は使える。名前空間を持つパッケージ（標準パッケージを除く）の名前と同じ名前のモジュール（`frame.yomi` と `sketch::frame`）も使える（`use` のパスが違う）。両方を `use` すると、`duplicate_import`。ホストが宣言した変数・登録した型・コマンドの旧名（別名）の名前の前半（`ui::text_speed` の `ui`、`game::Chara` の `game`）も、パッケージと同じに、`use` する名前になる。 <!-- rule: use.package-module-clash -->
  - パッケージと同じ名前のモジュールは、パッケージと同じ名前の型・トレイトも宣言できる（`gfx.yomi` の `struct Shape` と `sketch::gfx` の `gfx::Shape`）。2 つは別の型である。モジュールの側の型の完全な名前（診断・スキーマ・セーブ・ホストに渡る値の名前）は、`crate::` を付けた `crate::gfx::Shape` になる。`gfx::Shape` は、パッケージの型を指す。名前が決まるのは登録表のパッケージによるので、台本がそのパッケージを `use` していなくても同じ。同じ名前の型・トレイトがパッケージになければ、`crate::` は付かない。台本の中での書き方は変わらない（`use gfx` のあと `gfx::Shape`、`use gfx as mine` のあと `mine::Shape`）。 <!-- rule: use.package-module-clash.type-names -->
- `use` したものは、`@audio::play("bgm", "x")`、`text::to_int(s)`、`chapter2::start` のように、名前を付けて使う。 <!-- rule: use.qualified-access -->
- `use` していないモジュールのラベル・変数・型は、使えない（`module_not_imported`。引数 `name` は、台本に書いた最後の 1 語）。存在しないモジュールの `use` は `unknown_module`（引数 `name` は `use` に書いたパス、近いパスがあれば `suggestions`）。 <!-- rule: use.not-imported -->
- 自分のモジュールの中の名前は、名前だけで書く（`score`、`call back()`）。自分のモジュールを指すことをはっきり書くときは、`self::` を付ける（`self::score`、`call self::back()`、`self::Item { … }`、`self::Mood::Happy`）。`self::` は、名前空間をたどる参照（[9.4](04-paths.md)）を書けるところなら、どこにでも書ける（台本の発話行の `self::案内人「…」` も）。メソッドの外（`self` のないところ）で `self.名前` と書くと、`unknown_name`（引数 `name` は `self`）。`名前` がそのモジュールの宣言（変数・定数・`fn`・ラベル・identity）なら、`suggestions` に `self::名前` を入れる（`yomi fix` が直す）。`seen`・`visited` に渡す文字列の中のパスは、名前ではなくモジュールの名前で書く（`"main::start"`。`self::` は使えず、自分のモジュールの名前も書ける）。 <!-- rule: use.own-names -->
- モジュールの中では、自分のモジュールの名前（パスの最後の 1 語）は見えない（Rust のモジュールと同じ）。自分の名前で始まる参照（`main` の中の `main::score`）は、エラー（`own_module_path`。引数 `name` は自分の名前。位置はその名前）。`yomi fix` は、自分の名前を消して名前だけにする（`use … ::*` があるモジュールでは、名前だけだと別のモジュールの名前と重なることがあるので、`self::` に書き換える）。`use` した名前・ローカル変数・型・トレイト・ホストの名前空間（ホストのコマンドの `agent::request` の `agent` も）が同じ名前なら、そちらを指し、このエラーにならない（`a::util` の中の `use b::util` のあとの `util::f()` は `b::util` の `fn`）。組み込みの型の名前は、組み込みの型を指す（`fixed` の中の `fixed::MAX`）。 <!-- rule: use.own-module-name -->
- `use` で使う名前（最後の 1 語か別名）が、すでに `use` した名前と重なると、エラー（`duplicate_import`。`as` で別名を付けられる）。 <!-- rule: use.duplicate-name -->
- `use` で使う名前（最後の 1 語か別名）が、組み込みの型の名前（[1.5](../01-lexical.md#15-予約語と名前の種類)）と同じなら、エラー（`import_hides_builtin_type`。引数 `name` は使う名前、`path` は `use` に書いたパス）。その名前を `::` の前に書くと組み込みの型を指すので（`fixed::MAX`）、`use fixed as fx` のように別名を付ける。 <!-- rule: use.builtin-type-name -->
- `use` したのに、台本のどこでも使っていない名前は、警告（`unused_import`。引数 `name` は `use` に書いたパス）。エラーがあるときは、使用の記録が途中で切れるので、出さない。`pub use`（`pub(…) use` も）には出さない（[9.5](05-visibility.md)）。 <!-- rule: use.unused -->
- `use` で使う名前と同じ名前の変数・ラベル・引数・`let` は、エラー（`duplicate_name`）。パッケージの名前と同じ名前でも、同じ（`use` の有無によらない）。 <!-- rule: use.clash-with-declaration -->
- `std` は、標準パッケージの名前空間なので、モジュールの名前（パスの最初の語）に使えない（`invalid_module_name`。`std/` ディレクトリの下のファイルも同じ）。標準パッケージを `std::` なしで `use` する（`use flow`）と、`unknown_module`（`suggestions` の先頭が `std::flow`）。名前空間を持つパッケージを名前空間なしで `use` したときも同じ（`use gfx` は、`suggestions` の先頭が `sketch::gfx`）。名前空間を持つパッケージを違う名前空間で `use` したとき（`use std::image`）も、`unknown_module`（`suggestions` の先頭が `present::image`）。`std` 以外の名前空間は、モジュールの名前に使える（上）。 <!-- rule: use.std-reserved -->
- `migrations`、`v` に数字が続く名前（`v2` など）、`schema` も、モジュールの名前（パスの最初の語）に使えない（`invalid_module_name`。[14.3](../14-migrate.md#143-凍結スキーマ)・[14.4](../14-migrate.md#144-migrations-モジュール)）。 <!-- rule: use.migration-names-reserved -->
- `use` で指定した名前が、モジュールにもパッケージにもなければ `unknown_module`（引数 `name`、近い名前があれば `suggestions`）。モジュール・パッケージはあって最後の名前がないときは `unknown_item`（引数は同じ）、ソースを持たないパッケージをモジュールの位置（`call` の行き先など）に書いたときは `unexpected_package`（引数 `name`）。パッケージの名前を `use` せずに使うと `module_not_imported`。 <!-- rule: use.unknown-module -->
- `use` したモジュールで宣言された identity は、名前だけで使える（[2.5](../02-lines.md#25-identity-の宣言)）。 <!-- rule: use.identities -->
- 循環する `use`（`ep1` が `ep2` を、`ep2` が `ep1` を `use` する）を許す。宣言（ラベル・identity・型・変数）は、すべてのモジュールを読み込んでから解決するので、読み込みの順序には依存しない。 <!-- rule: use.cycles -->
- 旧い書き方の `import パス`（モジュールの最上位の行頭）は、エラー（`legacy_import`）。案内に従って `use` に直す。 <!-- rule: use.legacy-import -->
- **`use 型::バリアント`**：`use 型::バリアント`・`use モジュール::型::バリアント` で、その `enum` のバリアント 1 つを、名前だけで書ける（`use Rank::Common` のあとは `Common`・`Rare(3)`。パターンでも同じ。[7.1](../07-patterns.md)）。`{ }` で並べられる（`use Rank::{Common, Rare}`）。
  - 持ち込む名前は、`use` で使う名前と同じに扱う：ほかの `use` の名前と重なると `duplicate_import`、同じモジュールの宣言と重なると `duplicate_name`。`*` で入る同じ名前は隠す（エラーにしない）。台本のどこでも名前だけで書かなければ、警告（`unused_import`。引数 `name` は `use` に書いたパス）。 <!-- rule: use.variant.as-names -->
  - 型が `enum` でないときは `not_an_enum`、型がないときは `unknown_item`（モジュールもないときは `unknown_module`。`use 型::*` と同じ）。その型にそのバリアントがないときは `unknown_variant`（位置はバリアントの名前）。 <!-- rule: use.variant.not-enum -->
  - `as` で別名を付けられる（`use Rank::Rare as Top` のあとは `Top(3)`）。別名は、値・パターン（構造体の形の `Top { hp }` を含む）で、そのバリアントとして読む。重なりと `unused_import` の判定は、別名で行う。 <!-- rule: use.variant.alias -->
- **`use … ::*`**：パスの後ろに `::*` を書くと、その中の名前を、名前だけで使える（Rust の glob import と同じ）。`{ }` の中にも書ける（`use {util::*, other::*}`）。
  - `use モジュール::*`：そのモジュールのラベル・`fn`・変数（`save var`・`persistent var`）・定数・型（`struct`・`enum`・型の別名）・トレイトを、`call start()`・`twice(2)`・`gold`・`LIMIT`・`Item { … }` のように書ける。使えない非公開（[9.5](05-visibility.md)）の名前は入らない。そのモジュールが `use` で入れた名前は、そのモジュールの非公開の宣言と同じで、`pub use` で再公開したもの（[9.5](05-visibility.md)）と、そのモジュールの下のモジュール（`use super::*`）にだけ渡る。 <!-- rule: use.glob.module -->
  - `use std::パッケージ::*`（名前空間を持つパッケージは `use 名前空間::パッケージ::*`）：そのパッケージの問い合わせ型のコマンドを `pi()`、副作用型・停止型のコマンドを `@wait(1.0)` と書ける。パッケージを `use` したことにもなる（`パッケージ::名前` とも書ける）。 <!-- rule: use.glob.package -->
  - `use std::f64::consts::*`：`std::f64::consts` の定数（[4.1](../04-types/01-overview.md)）を `PI` と書ける。 <!-- rule: use.glob.consts -->
  - `use 型::*`・`use モジュール::型::*`：その `enum` のバリアントを、`Happy`・`Gold(3)` と書ける（パターンでは、型から決まる位置と同じに名前だけで書ける。[7.1](../07-patterns.md)）。`enum` でない型は `not_an_enum`、ない型は `unknown_item`。 <!-- rule: use.glob.variants -->
  - 名前は、次の順に探す：ローカル変数・引数、同じモジュールの宣言と `use` した名前（パスの最後の 1 語か別名）、`*` で入った名前、組み込みの名前（組み込み関数など）。同じモジュールの宣言は、`*` で入る同じ名前を隠す（エラーにしない）。 <!-- rule: use.glob.lookup-order -->
  - 2 つ以上の `*` から、別々の宣言の同じ名前が入るとき（`pub use` で再公開された同じ宣言なら、重ならない）、その名前は入らず、名前だけで使うと `ambiguous_name`（引数 `name`、`candidates` は候補の全体のパス）。パスを付けて書けば使える（そのモジュールを `use` する）。使わなければエラーにしない。 <!-- rule: use.glob.ambiguous -->
  - `*` で入った名前を使わなくても、`unused_import` は出さない。本体の中の `use … ::*` は、上の「本体の中の `use`」。 <!-- rule: use.glob.unused -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`ambiguous_name`](../13-diagnostics/07-codes-modules.md) | エラー | 2 つ以上の `use … ::*` から入る名前を、名前だけで使った（`candidates` は候補の全体のパス）。集めるブロックで省略した名前が、パッケージと同じ名前のモジュールにもあるときも（[8.1](../08-block-args.md)） |
| [`duplicate_import`](../13-diagnostics/07-codes-modules.md) | エラー | `use` で使う名前が、すでに `use` した名前と重なる（`as` で別名を付けられる） |
| [`duplicate_module`](../13-diagnostics/07-codes-modules.md) | エラー | 同じ名前のモジュールが複数ある |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`import_hides_builtin_type`](../13-diagnostics/07-codes-modules.md) | エラー | `use` で使う名前が組み込みの型の名前（`use fixed`） |
| [`invalid_module_name`](../13-diagnostics/07-codes-modules.md) | エラー | モジュールの名前（パスの各語）が識別子でない、または予約語 |
| [`legacy_import`](../13-diagnostics/05-codes.md) | エラー | 旧い書き方の `import` を書いた |
| [`module_not_imported`](../13-diagnostics/07-codes-modules.md) | エラー | `use` していないモジュールの使用 |
| [`not_an_enum`](../13-diagnostics/07-codes-modules.md) | エラー | バリアントの `use`（`use 型::*`・`use 型::バリアント`）で、型が `enum` でない |
| [`own_module_path`](../13-diagnostics/07-codes-modules.md) | エラー | モジュールの中で、自分のモジュールの名前で始まる参照を書いた（`main` の中の `main::score`） |
| [`package_alias`](../13-diagnostics/07-codes-modules.md) | エラー | パッケージの `use` に `as` で別名を付けた |
| [`private_item`](../13-diagnostics/07-codes-modules.md) | エラー | 使えないところから、非公開の（`pub` のない、または `pub(…)` で使えるところを限った）宣言を使った |
| [`unexpected_package`](../13-diagnostics/07-codes-modules.md) | エラー | ソースを持たないパッケージを、モジュールを書く位置（`call` の行き先など）に書いた |
| [`unknown_item`](../13-diagnostics/07-codes-modules.md) | エラー | `use` のパスのモジュール・パッケージはあるが、最後の名前がそこにない |
| [`unknown_module`](../13-diagnostics/07-codes-modules.md) | エラー | 存在しないモジュールの `use`・参照 |
| [`unknown_name`](../13-diagnostics/05-codes.md) | エラー | 宣言されていない変数の名前 |
| [`unknown_variant`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `enum` に無いバリアント |
| [`unused_import`](../13-diagnostics/07-codes-modules.md) | 警告 | `use` したのに、使っていない（`name` は `use` に書いたパス） |

### Rust との違い

- Rust と同じ形。`use std::…` は標準パッケージ（コマンドの集まり）を指す。
