# PACKAGE_NAME

`yomi new` の `script` の雛形で作った、台本DSLのプロジェクト。

## ファイル

- `yomi.toml`：プロジェクトの設定（起動ファイルは `main.script.yomi`）。
- `main.script.yomi`：話し手の `identity`・本文の行・選択肢・ラベルへの `jump`。

## 次に書くこと

1. 本文の行と選択肢を書き足す。行の後ろの `#…` は安定 ID で、`yomi assign-ids` が付ける。
2. 場面が増えたら、`yomi new --file script <名前>` でモジュールに分け、`jump <名前>::start` で入る。
3. 状態（所持品・好感度など）は `save var` で持ち、計算は `yomi new --file module <名前>` のモジュールの `fn` に書く。

## コマンド

- `yomi run`：動かす。
- `yomi test`：分岐を探索し、すべての選択肢を通る。
- `yomi check`・`yomi fmt`・`yomi assign-ids`：診断・整形・安定 ID。
- 言語の早見表：<https://github.com/lovelygenerator/yomi-lang/blob/main/guide/00-one-page.md>（生成 AI に台本を書かせるときは、これを先に渡す）。
