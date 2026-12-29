# PACKAGE_NAME

`yomi new` の `flow` の雛形で作った、ホストの停止型コマンドを待つ作業の流れ。

## ファイル

- `yomi.toml`：プロジェクトの設定（起動ファイル・宣言ファイル・`yomi runs` の保存先）。
- `host.decls.json`：ホストが答える停止型コマンド `review::ask` と、その答えの型 `review::Verdict` の宣言。
- `main.script.yomi`：確認を頼み、結果で分かれる流れ。
- `main.contract.yomi`：流れの契約（`invariant`・`reach`・`can always end`・`input`）。

## 次に書くこと

1. `host.decls.json` に、流れが待つコマンドと型を足す（Rust のホストなら `Registry::export_decls` で書き出せる）。
2. `main.script.yomi` に、コマンドを呼んで結果で分かれる流れを書く。
3. 契約を作り直すときは、`main.contract.yomi` を消して `yomi verify --init` を動かし、`invariant`・`requires` の行を足す。

## コマンド

- `yomi verify`：契約を確かめる。
- `yomi test`：分岐を探索する。
- `yomi runs start`：タスク板として動かす（`yomi runs list` で待ちを見る）。
- 言語の早見表：<https://github.com/lovelygenerator/yomi-lang/blob/main/guide/00-one-page.md>（生成 AI に台本を書かせるときは、これを先に渡す）。
