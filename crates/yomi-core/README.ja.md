# yomi-core

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-core/README.md) | 日本語

Yomi 言語のコア（解析・型検査・VM・セーブ）です。Yomi は、Rust のアプリケーションに組み込む、静的型付きの小さなスクリプト言語です。実行を途中で止めて、その状態をバイト列に保存し、あとで再開できます。

- 台本を自分で動かすホスト（毎フレームなど）は、ラベルを引数つきで始め（`Vm::start_label`。末尾で `Yield::Returned`）、`fn` を呼んで値を受け取れます（`Vm::call_fn`。止まっている間も呼べます）。`Vm::jump_label` は、今の停止点を捨ててラベルを始めます（どの停止点からでもラベルへ移る画面のボタンなど）。名前は前もって一度だけ解決できます（`Program::label_entry`・`fn_entry` と `start_label_entry`・`jump_label_entry`・`call_fn_entry`）。
- 台本の位置に戻るツールのために、本文（1 文字ずつ）・停止点・ホストのコマンドの呼び出し（引数の定数の値つき）・ラベルと `fn` の呼び出しと宣言（引数がどの引数をそのまま渡すかつき）・ラベルの遷移（`jump`・`call`・`spawn`）・identity の宣言・文字列リテラル（1 文字ずつ）を、ソースの位置に対応づけられます（`Program::bodies`・`Vm::stop_position`・`Program::command_calls`・`Program::unit_calls`・`Program::units`・`Program::label_transitions`・`Program::identities`・`Program::string_literals`）。
- コンパイルしたプログラムをバイト列に書き出し（`Program::to_bytes`）、読み込めます（`Program::from_bytes`）。台本を前もってコンパイルして配れます。コンパイラは feature `compiler`（既定で有効）にあり、コンパイル済みのプログラムを動かすだけのホストは `default-features = false, features = ["std"]` でコンパイラをビルドから外せます。
- 標準ライブラリなし：既定の feature `std` を外すと、`no_std` + `alloc` でビルドできます（`thumbv7em-none-eabihf` など、アトミックの比較交換を持つ環境）。台本・セーブ・コンパイル済みのプログラムの振る舞いは変わりません。上限の既定値は PC 向けなので、機器のメモリに合わせて下げます（[マイコンで動かす](https://github.com/lovelygenerator/yomi-lang/blob/main/guide/13-microcontrollers.md)）。
- feature `messages` を有効にすると、`yomi_core::messages::Messages` で、診断・実行時エラー・ロードのエラーを英語・日本語の文面にできます（組み込みのパッケージは、それぞれの feature `messages` でコマンドエラーの文面を足します）。
- feature `fmt` を有効にすると、`yomi_core::tools::format::format_source` で台本を 1 通りの書式に整形できます（feature `editor` も有効にします）。
- feature `editor` を有効にすると、`yomi_core::tools::editor::Workspace` で、メモリ上の台本に対するエディタの問い合わせ（補完・ホバー・引数の案内・インレイヒント・定義・参照・名前の変更・宣言の木・コードアクション）に答えられます。位置は 1 始まりの行と文字の列です。
- feature `json` を有効にすると、登録表を宣言ファイルに書き出し・読み込みでき（`Registry::export_decls`・`from_decls`・`add_decls`）、値を JSON で受け渡せます（`Value::to_json`・`Program::value_from_json`）。ツールと、Rust 以外で書いたホストのためのものです。
- feature `reference` を有効にすると、`yomi_core::reference::Reference` で、コマンド・型・変数・定数・演算子の説明（英語・日本語）と記載例を、登録した名前をキーにした TOML から読めます。`Registry::set_reference` で、登録表の説明を選んだ言語にできます。組み込みのメソッド（`str`・`list`・`map`・`Option` など）の説明も持ち、補完とホバーに出ます。組み込みのパッケージは、それぞれの feature `reference` で文面を渡します（`reference_texts()`）。
- feature `repl` を有効にすると、`yomi_core::tools::repl::Repl` で式の評価や行の実行をその場で試せ、`Vm::evaluate` で止まっている VM のフレームの中で式を評価できます。
- feature `dev`（`repl` も有効にします）を有効にすると、開発向けの道具を使えます。台本の分岐をすべてたどる探索（`tools::explore`）、デバッガ（`Vm::run_debug`・`tools::debug::Debugger`・`Vm::call_stack`）、安定 ID の付与（`tools::ids`）、セーブの移行のためのファイル（`tools::schema`）です。台本を動かすだけのホストは、これらの feature を要りません。
- クレートのルートの名前と、モジュール `messages`・`reference`・`text` が安定の API で、semver で約束します。`yomi_core::tools` の下の道具（feature `fmt`・`editor`・`repl`・`dev`・`unstable-dialect`）は不安定で、どの版でも変わりえます。
- 標準パッケージ（`flow`・`math`・`text`・`json`・`input`・`event` など）は `yomi-std`、シーンを演出するパッケージ（`audio`・`image`・`screen`）は `yomi-present` です。
- 休眠する多くの実行を保存先に置き、イベントや期限で再開するのは `yomi-runs` です。
- `yomi` コマンド（検査・実行・整形・分岐をすべてたどるテスト・デバッガ・REPL・Language Server・MCP サーバー）は `yomi-cli` です。
- 言語とホスト連携の仕様書は、リポジトリの `spec/` にあります。

0.x の間は、言語の文法・API が変わることがあります。0.5.0 以降のセーブは、後の版でも読めます。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) のどちらかを選べます。
