# yomi-resolver

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-resolver/README.md) | 日本語

Yomi のプロジェクトのファイルを、道具のために読みます。`yomi.toml`・ワークスペース・Yomi で書いたパッケージへの依存（`[dependencies]`・`yomi.lock`）・プロジェクトのモジュール（`.yomi` のファイル）が対象です。`yomi` コマンドはこのクレートの上に作ってあります。プロジェクトを同じように読む別の道具やプレイヤーを作るときに使います。

```rust,no_run
use std::path::Path;
use yomi_resolver::{deps, modules, project};

let file = project::find(Path::new("game")).expect("yomi.toml");
let (project, _issues, _text) = project::load(&file);
let project = project.expect("no errors");
let loaded = deps::resolve(&project, &deps::Options::default()).expect("dependencies");
let mut files = modules::collect_dir(&project.root).expect("modules");
loaded.extend(&mut files).expect("names and uses");

let options = project::with_packages(project::options_with(&loaded.dialects), &loaded);
let compiled = yomi_core::compile(&modules::sources(&files), &yomi_core::Registry::new(), &options);
let compiled = project.lints.apply_result(compiled, Some(&loaded));
```

- 問題は、コードと引数（`project::Issue`）で返します。文面は持たないので、道具が自分の言葉で見せます。
- プロセスに何も覚えず、何も出力しません。書き込むのは `deps::resolve` だけです（`yomi.lock` と、`git` コマンドで `$YOMI_HOME` に取った git の依存）。
- コンパイル済みのプログラムを動かすだけのホストには要りません。

仕様は、[リポジトリ](https://github.com/lovelygenerator/yomi-lang)の `spec/host/24-resolver.md`（API）と `spec/host/06-cli/22-project.md`・`23-dependencies.md`（ファイル）です。

版が 0.x の間、API は不安定です。

## ライセンス

[MIT](LICENSE-MIT) か [Apache-2.0](LICENSE-APACHE) のどちらかを選べます。
