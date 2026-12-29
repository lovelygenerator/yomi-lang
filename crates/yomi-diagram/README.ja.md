# yomi-diagram

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-diagram/README.md) | 日本語

Yomi の台本の図を、SVG とテキストで描きます。文字の幅は、入っているフォントではなく、クレートに入れた Noto Sans JP の幅（`yomi-text-metrics`）で測るので、どのマシンでも同じ図になります。

- `project`：**プロジェクトのモデル**。コンパイルした台本が何でできているかを 1 つの JSON にしたもの：モジュール、停止点つきのラベル、ラベルの遷移（`jump`・`call`・`spawn`）、モジュール変数とそれを読み書きするラベル、契約のファイルの規則とその指す名前（`Model::from_program`）。モデルと探索の結果から、ラベルの図（探索で着いた範囲の重ね描きも）、モジュール変数の図、経路の図（停止と答えのシーケンス図）、探索した状態の図を描きます。
- `Chart`・`layout`・`svg` / `ascii`：図（まとまりつきのフローチャートとシーケンス図）、その配置、出力。`layout_from` は前の配置を引き継ぐので、少しの変更では図が動きません。
- `label_graph`：Playground のラベルの遷移の図。

`yomi` コマンドでは、`yomi model`（モデルの JSON）・`yomi diagram`（`labels`・`variables`・`path`・`coverage`・`states`）・`yomi verify`・`yomi test`・`yomi compat` の `--html`（図つきの報告）で使えます。仕様は[リポジトリ](https://github.com/lovelygenerator/yomi-lang)の `spec/host/23-diagram.md` です。

版が 0.x の間は、API とモデルの形が変わることがあります。

## ライセンス

[MIT](LICENSE-MIT) と [Apache-2.0](LICENSE-APACHE) のどちらかを選べます。
