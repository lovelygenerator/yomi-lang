# 15. 診断・エラーの文面（`yomi_core::messages`）

コアは、診断・実行時エラー・ロードのエラー・本文の差し替え表の誤り・宣言ファイルの誤りを、コードと引数だけで持つ（[language/13-diagnostics/](../language/13-diagnostics/README.md)、[01-execution/](01-execution/README.md)、[04-save/](04-save/README.md)、[05-texts.md](05-texts.md)）。このモジュールは、それを英語・日本語の文面にする。`yomi` コマンド（Language Server・MCP サーバーを含む）が出す文面は、すべてこのモジュールで作る。

yomi-core の feature `messages`（既定では無効）で使える。組み込みのパッケージのコマンドエラーの文面は、それぞれのクレート（`yomi-std`・`yomi-present`・`yomi-sketch`・`yomi-ui`）の feature `messages` にある（[15.3](#153-パッケージの文面packagetexts)）。

```rust
use yomi_core::messages::{Lang, Messages};

let mut m = Messages::new(Lang::from_tag("ja-JP"));
m.add_package_texts(yomi_std::package_texts());
for d in &diagnostics {
    eprintln!("{}", m.diagnostic_line("main.yomi", d)); // main.yomi:3:5: エラー: …
}
```

## 15.1 `Lang`

```rust
#[non_exhaustive]
pub enum Lang { En, Ja }
```

- `Lang::from_tag(tag: &str) -> Lang` は、BCP 47 の言語タグ（`ja`・`ja-JP`・`en-US` など）から選ぶ。主言語が `ja`（大文字・小文字を区別しない）なら `Ja`、それ以外は `En`。 <!-- rule: messages.lang.from-tag -->
- `Lang::tag(self) -> &'static str` は、`"en"`・`"ja"`。 <!-- rule: messages.lang.tag -->
- 既定（`Default`）は `En`。 <!-- rule: messages.lang.default -->

## 15.2 `Messages`

| 関数 | 内容 |
| --- | --- |
| `Messages::new(lang: Lang) -> Messages` | 言語を決めて作る。コアの文面だけを持つ |
| `lang(&self) -> Lang` | 言語 |
| `add_package_texts(&mut self, texts: PackageTexts)` | パッケージのコマンドエラーの文面を足す（[15.3](#153-パッケージの文面packagetexts)） |
| `diagnostic(&self, d: &Diagnostic) -> String` | 診断の文面（位置・重大度を含まない）。引数 `suggestions`（近い綴りの候補。[language/13-diagnostics/](../language/13-diagnostics/README.md)）が空でなければ、「もしかして」の文を続ける |
| `diagnostic_code(&self, code: DiagCode, args: &[(&'static str, DiagArg)]) -> String` | コードと引数から作る `diagnostic` の文面 |
| `diagnostic_line(&self, file: &str, d: &Diagnostic) -> String` | 1 行 `<file>:<行>:<桁>: <重大度>: <文面>` |
| `severity(&self, s: Severity) -> String` | 重大度の名前（`error`・`warning`／`エラー`・`警告`）。言語によらない名前（JSON など）は `Severity::as_str`（`error`・`warning`） |
| `vm_error(&self, e: &VmError) -> String` | 実行時エラーの文面（位置を含む。モジュールが分かれば、ラベルを `モジュール::ラベル` で書く） |
| `vm_error_kind(&self, kind: &VmErrorKind) -> String` | 実行時エラーの種類だけからの文面（位置を含まない） |
| `command_error(&self, code: &str, args: &[(&'static str, DiagArg)]) -> Option<String>` | コマンドエラーの文面（下）。文面がなければ `None` |
| `load_error(&self, e: &LoadError) -> String` | ロードのエラーの文面 |
| `load_error_kind(&self, kind: &LoadErrorKind) -> String` | ロードのエラーの種類からの文面 |
| `decl_error(&self, e: &DeclError) -> String` | 宣言ファイルの誤りの文面。場所（[2.8](02-registry.md#28-宣言ファイル)）があれば続けて書く。feature `json` も有効なときだけ |
| `text_error(&self, e: &TextError) -> String` | 差し替え表の誤りの文面 |
| `text_issue(&self, i: &TextIssue) -> String` | 差し替え表と台本の照合の結果の文面 |
| `error_line(&self, file: &str, message: &str) -> String` | 位置のない誤りの 1 行 `<file>: <エラー>: <message>` |
| `warning_line(&self, file: &str, message: &str) -> String` | 位置のない警告の 1 行 `<file>: <警告>: <message>` |
| `fiber_failure(&self, f: &FiberFailure) -> String` | 実行時エラーで終わった流れ（`Vm::failed_fibers`。[1.4](01-execution/04-run-resume.md#14-run-と-resume-の規則)）の文面。流れの番号と、エラーの文面 |
| `command_warning(&self, w: &CommandWarning) -> String` | コマンドの警告（`Vm::command_warnings`。[1.4](01-execution/04-run-resume.md#14-run-と-resume-の規則)）の文面。`command_error` と同じ文面と、位置 |
| `describe_code(&self, c: &CodeInfo) -> String` | コードの一覧（`all_codes`。[language/13-diagnostics/](../language/13-diagnostics/README.md)）の項目の説明。引数は `<名前>` で埋める |
| `code_action(&self, kind: &editor::CodeActionKind) -> String` | コードアクションの見出し（[17.9](17-editor.md#179-コードアクション)。`Replace` は「`候補` に置き換える」、`AddId` は「安定 ID を足す」、`Fix` は診断のコードごとの直しの名前（`insert` を埋める）、`AddMissingArms`・`AddAllIds` は件数つき、`Dialect` は `title` をそのまま）。feature `editor` も有効なときだけ |
| `rename_error(&self, e: &editor::RenameError) -> String` | 名前の変更の誤りの文面（[17.7](17-editor.md#177-定義参照名前の変更)）。feature `editor` も有効なときだけ |
| `dialect_mapping_error(&self, e: &dialect::DialectMappingError) -> String` | 方言の変換の対応の誤りの文面（[20.7a](20-dialects.md#207a-変換の結果)）。feature `unstable-dialect` も有効なときだけ |

- `Messages` は `Clone`・`Send`・`Sync`。 <!-- rule: messages.send-sync -->
- コマンドエラー（`VmErrorKind::CommandFailed { code, args }`。[2.4](02-registry.md#24-登録の書き方)）は、`add_package_texts` で足した文面に `code` があればそれを使い、引数を埋める。なければ、`vm_error`・`vm_error_kind` は、コードと引数をそのまま書く（`code (name=value, …)`）。コアのコマンドエラー（[02-registry.md](02-registry.md) の「コアのコマンドエラーコード」）の文面は、はじめから持つ。 <!-- rule: messages.command-errors -->
- `const_eval_failed` の文面は、`error` が指す実行時エラーの文面（引数を埋めたもの）を中に入れる。コマンドの失敗は、コマンドエラーの文面を使う。 <!-- rule: messages.const-eval-failed -->
- コアのすべての診断コード・実行時エラー・ロードのエラー・差し替え表の誤り・宣言ファイルの誤りの種類に、英語と日本語の文面がある。日本語の文面がない項目は、英語の文面を使う。 <!-- rule: messages.covers-all-codes -->

## 15.3 パッケージの文面（`PackageTexts`）

```rust
pub struct PackageTexts { /* 非公開 */ }

impl PackageTexts {
    pub const fn new(en: &'static str, ja: &'static str) -> Self;
}
```

- `en`・`ja` は、Fluent（FTL）の文。メッセージの ID は、コード `パッケージ.誤りの名前` の `.` を `-` に替え、`std-error-` を前に付けたもの（例：`input.text_too_long` → `std-error-input-text_too_long`）。引数は、`ErrorCodeInfo::args` の名前で `$名前` と書く。 <!-- rule: messages.package-texts.ftl -->
- 誤った FTL（構文の誤り）は、`add_package_texts` で panic する（組み込みの文面の誤りなので、テストで見つける）。 <!-- rule: messages.package-texts.bad-ftl -->
- `yomi_std::package_texts()`・`yomi_present::package_texts()`・`yomi_sketch::package_texts()`・`yomi_ui::package_texts()`（各クレートの feature `messages`）は、そのクレートの `error_codes()` のすべてのコードの文面を、英語と日本語で返す。ホストのパッケージも、同じ形で文面を渡せる。 <!-- rule: messages.package-texts.std -->
