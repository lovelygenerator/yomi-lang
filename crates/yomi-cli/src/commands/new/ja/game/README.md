# PACKAGE_NAME

`yomi new` の `game` の雛形で作った、スケッチのゲーム。

## ファイル

- `yomi.toml`：プロジェクトの設定（起動ファイルは `main.yomi`）。
- `main.yomi`：状態の `Game`・それを進める `update`・描く `draw`・回す `label start`・`update` のテスト。

## 次に書くこと

1. `Game` に、ゲームの状態（得点・敵の位置など）を足す。
2. `update` で、入力と経過時間 `dt` から次の状態を返す。停止点のない `fn` にしておくと、`#[test]` で確かめられる。
3. `draw` で、状態から図形の列を返す。
4. 計算が増えたら、`yomi new --file module <名前>` でモジュールに分け、`yomi new --file test <名前>` でテストを足す。

## コマンド

- `yomi run`：動かす。
- `yomi test`：テストを走らせ、分岐を探索する。
- `yomi check`・`yomi fmt`：診断と整形。
- 言語の早見表：<https://github.com/lovelygenerator/yomi-lang/blob/main/guide/00-one-page.md>（生成 AI に台本を書かせるときは、これを先に渡す）。
