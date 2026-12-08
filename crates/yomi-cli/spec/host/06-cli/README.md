# 6. コマンドライン（`yomi`）

この章は、`yomi` コマンド（`yomi-cli`）の約束を定める。台本を動かす・検査する・ID を付ける・差し替え表を扱う、ホストなしの道具である。コアの API は host/01〜05 にあり、この章は、その上の CLI だけを書く。

CLI の文面（メッセージの文）は、表示言語（6.1）ごとに変わる。この章が定めるのは、サブコマンド・引数・オプション・終了コード・出力の先と形であり、文の言い回しは定めない。文中の出力例は、表示言語が `en` のときのものである。

## 節

- [6.1 共通の約束](01-common.md)
- [6.2 `yomi version`](02-version.md)
- [6.3 `yomi run`](03-run.md)
- [6.4 `yomi check`](04-check.md)
- [6.5 `yomi decls`](05-decls.md)
- [6.6 `yomi assign-ids`](06-assign-ids.md)
- [6.7 `yomi texts`](07-texts.md)
- [6.8 `yomi codes`](08-codes.md)
- [6.9 終了コードの一覧](09-exit-codes.md)
- [6.10 `yomi repl`](10-repl.md)
- [6.11 `yomi mcp`](11-mcp.md)
- [6.12 `yomi lsp`](12-lsp.md)
- [6.13 `yomi fmt`](13-fmt.md)
- [6.14 `yomi schema`](14-schema.md)
- [6.15 `yomi migrate-init`](15-migrate-init.md)
- [6.16 `yomi release`](16-release.md)
- [6.17 `yomi test`](17-test.md)
- [6.18 `yomi debug`](18-debug.md)
- [6.19 `yomi dap`](19-dap.md)
- [6.20 `yomi allowed`](20-allowed.md)
