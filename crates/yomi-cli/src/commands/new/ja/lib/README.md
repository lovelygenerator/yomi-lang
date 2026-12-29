# PACKAGE_NAME

`yomi new` の `lib` の雛形で作った、Yomi のライブラリ。

## ファイル

- `yomi.toml`：プロジェクトの設定（`[lib]` でライブラリになる）。
- `lib.yomi`：`pub fn` とそのテスト。ほかのパッケージからは `use PACKAGE_NAME::lib` で使う。

## 次に書くこと

1. `lib.yomi` の `pub fn` を、このライブラリの計算に書き換え、テストも合わせて直す。
2. モジュールを足すときは `yomi new --file module <名前>`、テストを足すときは `yomi new --file test <名前>`。
3. 使う側の `yomi.toml` の `[dependencies]` に、このパッケージを書く。

## コマンド

- `yomi test`：テストを走らせる。
- `yomi check`・`yomi fmt`：診断と整形。
- 言語の早見表：<https://github.com/lovelygenerator/yomi-lang/blob/main/guide/00-one-page.md>（生成 AI に台本を書かせるときは、これを先に渡す）。
