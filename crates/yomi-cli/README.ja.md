# yomi-cli

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-cli/README.md) | 日本語

yomi 言語の `yomi` コマンドです。`check`（実行せずに検査）・`run`（停止点ごとに止めながら実行）・`repl`（式・文・宣言を試す）のほか、分岐の探索と golden の比較（`yomi test`。`--frames` で、毎フレーム始めるラベルを引数の候補で探索）、デバッガ（端末の `yomi debug` と、エディタ向けの `yomi dap`）、エディタ向けの Language Server（`yomi lsp`）、AI エージェント向けの MCP サーバー（`yomi mcp`。ホストが許す値（メトリクスの名前など）の一覧、サンドボックスでの実行・テスト、止まる所ごとの対話の実行、差し替え表の確認・ひな形・書き直し）があります。`fmt`（整形）・`release`（公開前の検査）・`schema` と `migrate-init`（セーブの移行）・`assign-ids`（安定 ID を書き足す）・`decls`（宣言ファイル）・`allowed`（許す値の一覧。ホストが宣言したメトリクスなど）・`codes`（診断コードの一覧）・`texts`（本文の差し替え表。`texts update` を含む）もあります。`yomi --help` で一覧を見られます。`lsp`・`mcp` は feature（既定で有効）で切り離せます。表示は英語と日本語です。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) のどちらかを選べます。
