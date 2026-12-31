## 6.25 `yomi fix`

```
yomi fix [<台本のパス…>] [--root <ディレクトリ>] [--decls <宣言ファイル>] [--check] [--diff] [--migrate]
```

診断が指す箇所を、新しい書き方に書き換える。直すのは、直し方が 1 つに決まる診断だけで、LSP が優先のクイックフィックス（[6.12](12-lsp.md)）を返すものと同じ直しをする。

| 直す診断 | 直し方 |
| --- | --- |
| `assign_to_immutable` | 書き換えた名前の宣言に `mut` を足す。型の頭に `&` を書いた引数（`h: &Hero`）は `h: &mut Hero` に、`for x in &xs` は `for x in &mut xs` にする（名前の前に `mut` を足すと、写しだけが書き換わり、元の値が変わらないため）。引数を `&mut` にすると、呼び出しの側のエラーが残ることがある（`&mut 場所` で渡すように、手で直す） |
| `unused_mut` | 書き換えない名前の `mut` と、その後ろの空白を消す |
| `legacy_sort_value` | 同じ名前に代入する `xs = xs.sort()` は `xs = ` を消して `xs.sort()` に、それ以外はメソッドの名前を値を返す版（引数 `new`。`xs.sorted()`）に書き換える。`dedup` の値は直さない |
| `unqualified_variant_pattern` | パターンの名前だけのバリアントの前に、型の書き方（引数 `type`）と `::` を足す（`Common` は `Rank::Common`） |
| `stop_call_without_at` | 停止型のコマンドの呼び出しの文の前に `@` を足す（`flow::wait(1)` は `@flow::wait(1)`） |
| `non_exhaustive_match` | 足りないアームを、本体を `todo()` にして足す（`Rank::Rare(_) => todo()`。足す位置と、足さない書き方は [6.12](12-lsp.md) と同じ） |
| `own_module_path` | 自分のモジュールの名前の頭（`main::`）を消す。消すと別の名前に変わるときは `self::` にする |
| `private_item`・`private_field` | 使われた宣言・フィールドの前（引数 `decl_module`・`decl_line`・`decl_col` の位置）に `pub ` を足す（`use` で入れた名前なら、`use` の前に足して再公開にする）。ほかのモジュールのファイルも書き換える（そのファイルも、指定したファイルの中にあるときだけ）。`pub(…)` が付いているときは直さない（どこまで広げるかを選ぶため） |
| `private_removed` | `private` と、その後ろの空白を消す。前の版（宣言は既定で公開）の台本を移すときは、`private_item` の直しと合わせて、ほかのモジュールから使う宣言にだけ `pub` が付く |
| `pub_not_allowed` | `pub`（`pub(…)` も）と、その後ろの空白を消す（再公開できない `use`・`impl`・トレイトのメソッド・enum のバリアントとそのフィールドの前の `pub`） |
| `unknown_name`（`self` で、`suggestions` が `self::名前` のとき） | メソッドの外の `self.名前` の `.` を `::` にする（`self.score` は `self::score`） |
| `module_not_imported` | `use` していないモジュール・パッケージを使う箇所のために、`use パス`（引数 `path`。`std::text` など）の行を足す。最初の `use` の前、`use` がなければ先頭のコメントのあとに置く。引数 `via` があるとき（モジュールが `pub use` で渡すパッケージに、そのモジュールを通るパスで届いたとき）は直さない。同じ名前を入れる `use` がすでにあるときも足さない（その `use` のパスの誤りを、次の `unknown_module` で直す） |
| `unknown_module`（`suggestions` のうち、最後の名前が同じものが 1 つだけのとき） | `use` のパスを、その候補に書き換える（別のパッケージに移ったモジュール。`use std::audio` は `use present::audio`） |
| `unknown_type`（引数 `new` があるとき） | 型の名前を `new` に書き換える（`Int` は `int`） |
| `foreign_syntax`（引数 `new` があるとき） | ほかの言語の書き方を `new` に書き換える（`await` は待つ対象に合わせて `join h`・`recv rx`・`call work()`・`@flow::wait(1.0)` など。`work().await` は書き換えない。`var` は `let mut`（行の頭に書いた最上位のものは `save var`）、`elif` は `else if`、`and`・`or` は `&&`・`\|\|`） |
| `possible_missing_dollar` | `{` の前に `$` を足す（`"{n}"` は `"${n}"`）。エラーのない台本では、足すとエラーになる箇所には足さない |
| `import_hides_builtin_type`（Rust の組み込みの型のパスのとき） | `use std::collections::HashMap` などの行を消す（その行に `use` が 1 つだけのとき） |
| `type_mismatch`（`join` の結果 `Result<T, JoinError>` を、`Option` のパターンで受けたとき） | `Some(…)` を `Ok(…)` に、`None` を `Err(_)` に書き換える（[language の 11.4](../../language/11-stops-fibers/04-fibers.md)） |
| `str_unit_changed` | `--migrate` のときだけ出る。前の数え方で書いた `str` のメソッドを、同じ働きの書き方にする：`s.len()` は `s.graphemes().count()`、`s.chars()` は `s.graphemes()`、`s.find(x)`・`s.rfind(x)` は `text::find(s, x)`・`text::rfind(s, x)`（`use std::text` も足す）。`find`・`rfind` は、台本が名前 `text` をほかのもの（変数・引数・関数）に使っていれば、`text_find(s, x)`・`text_rfind(s, x)` と書き、`use std::text::find as text_find` を足す（`unknown_function` の `text_find` の直し）。受け手が複数の行にまたがるときも直さない |
| `deprecated_syntax`（`what` が `pub_super`・`pub_in`・`pub_self` のとき） | `--migrate` のときだけ直す。`pub(super)`・`pub(in パス)` は `pub(crate)` に書き換え（使えるところは広がる）、`pub(self)` は消す。ほかの `what` は直さず、代わりの書き方を文面で示す |

| 引数・オプション | 内容 |
| --- | --- |
| `<台本のパス…>` | 台本のファイル、またはディレクトリ（下の `.yomi` すべて。別のプロジェクトのディレクトリ（[6.1](01-common.md)）の下は除く）。書き換えるのは、指定したファイルだけ。省くと、`yomi.toml` の `modules.root`（[6.22](22-project.md)）の下のすべて。`yomi.toml` もなければエラー（終了コード 1） |
| `--root <ディレクトリ>` | モジュールを探すディレクトリ。なければ、最初の台本のあるディレクトリ（[6.1](01-common.md)） |
| `--decls <宣言ファイル>` | 宣言ファイルから作った登録表で検査する。なければ、`yomi.toml` の `host.decls`（[6.22](22-project.md)）、それもなければ、組み込みの登録表 |
| `--check` | 書かない。直す箇所を、標準出力に `ファイル:行:桁: will fix コード` の形で 1 件 1 行出し、件数を出す。あれば終了コード 1、なければ 0 |
| `--diff` | 書かない。直す箇所と、変わる行（`--- ファイル`・`+++ ファイル`・`@@ 行 @@`・`-前の行`・`+後の行`）を標準出力に出す。終了コード 0 |
| `--migrate` | 言語の働きが変わったところを、前の働きのまま書き換え（`str_unit_changed`）、非推奨の書き方のうち決まった直し方のあるものを書き換える（`deprecated_syntax`）。直せなかった箇所は、警告として標準エラーに出す。前の版の台本を移すときに一度だけ使う（新しく書いた `s.len()` なども書き換えるため） |

- 検査して直すことを、直す箇所がなくなるまで繰り返す（1 つの直しで別の診断が出ることがあるため。最大 8 回）。すべて終えてから、変わったファイルをまとめて書く。直した箇所は、標準出力に `ファイル:行:桁: fixed コード` の形で 1 件 1 行出し、最後に件数とファイル数を出す。直す箇所がなければ、何も書かず、その旨を標準出力に出す。 <!-- rule: cli-fix.repeat -->
- エラーのない台本に直しをした結果、エラーが出るときは、エラーになる種類（コード）の直しだけを取りやめ、ほかの直しを書く（繰り返しをすべて終えたところで確かめる）。取りやめた直しは、標準エラーに `ファイル:行:桁: not fixed: コード` の形で 1 件 1 行出す（終了コードは変わらない）。 <!-- rule: cli-fix.no-new-errors -->
- `possible_missing_dollar` の直しは、エラーのない台本では、`$` を足してもエラーにならない箇所にだけする。`"{name.len}"` のように、足すとエラーになる箇所（`name` にフィールド `len` がない）は書き換えず、警告が残る。同じファイルのほかの箇所は直す。 <!-- rule: cli-fix.missing-dollar-compiles -->
- `unused_mut` は、コンパイルエラーのない台本でだけ出る（6 章）。エラーが残る台本では、`mut` を消す直しはしない。 <!-- rule: cli-fix.unused-mut -->
- 直したあとに残ったエラーは、`yomi check`（[6.4](04-check.md)）と同じ形で標準エラーに出し、終了コード 1。書いたファイルは、そのまま残る。 <!-- rule: cli-fix.remaining-errors -->
- 整形はしない（`yomi fmt`。[6.13](13-fmt.md)）。文字コードと改行コードは保つ（`yomi assign-ids` と同じ書き込みの手順。[5.10](../05-texts.md#510-安定-id-の自動付与assign-ids)）。 <!-- rule: cli-fix.no-format -->
- 指定したファイルが、探すディレクトリの下になければ、エラー（終了コード 1）。 <!-- rule: cli-fix.outside-root -->
