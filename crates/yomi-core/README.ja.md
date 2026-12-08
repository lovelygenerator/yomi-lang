# yomi-core

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-core/README.md) | 日本語

yomi 言語のコア（解析・型検査・VM・セーブ）です。yomi は、Rust のアプリケーションに組み込む、静的型付きの小さなスクリプト言語です。実行を途中で止めて、その状態をバイト列に保存し、あとで再開できます。

- 台本を自分で動かすホスト（毎フレームなど）は、ラベルを引数つきで始め（`Vm::start_label`。末尾で `Yield::Returned`）、`fn` を呼んで値を受け取れます（`Vm::call_fn`。止まっている間も呼べます）。名前は前もって一度だけ解決できます（`Program::label_entry`・`fn_entry` と `start_label_entry`・`call_fn_entry`）。
- 台本の位置に戻るツールのために、本文（1 文字ずつ）・停止点・ホストのコマンドの呼び出し（引数の定数の値つき）・identity の宣言を、ソースの位置に対応づけられます（`Program::bodies`・`Vm::stop_position`・`Program::command_calls`・`Program::identities`）。
- 標準パッケージ（`flow`・`math`・`text`・`json`・`audio`・`image`・`screen`・`input`・`event`）は `yomi-std` です。
- 休眠する多くの実行を保存先に置き、イベントや期限で再開するのは `yomi-runs` です。
- `yomi` コマンド（検査・実行・整形・分岐をすべてたどるテスト・デバッガ・REPL・Language Server・MCP サーバー）は `yomi-cli` です。
- 言語とホスト連携の仕様書は、リポジトリの `spec/` にあります。

0.x の間は、言語の文法・API・セーブの形式が変わることがあります。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) のどちらかを選べます。
