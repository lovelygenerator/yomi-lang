# 24. プロジェクトの読み込みと依存の解決（`yomi-resolver`）

`yomi.toml`・ワークスペース・依存・モジュールの集め方の決まりは、CLI の章（[6.1](06-cli/01-common.md)・[6.22](06-cli/22-project.md)・[6.23](06-cli/23-dependencies.md)）で定める。この章は、それを読む Rust の API を定める。`yomi` コマンドのほかに、プロジェクトを同じように読む道具が使う。

この章の API は、クレート `yomi-resolver` にあり、**不安定**である（semver の約束と 1.0 の凍結の外）。コンパイル済みのプログラムを動かすだけのホストには要らない。

## 24.1 例

```rust
use std::path::Path;
use yomi_resolver::{deps, modules, project};

let file = project::find(Path::new("game")).expect("yomi.toml");
let (project, issues, text) = project::load(&file);
let project = project.expect("エラーがない");
let loaded = deps::resolve(&project, &deps::Options::default()).expect("依存");
let mut files = modules::collect_dir(&project.root).expect("モジュール");
loaded.extend(&mut files).expect("名前と use");

let options = project::with_packages(project::options_with(&loaded.dialects), &loaded);
let compiled = yomi_core::compile(&modules::sources(&files), &registry, &options);
let compiled = project.lints.apply_result(compiled, Some(&loaded));
```

## 24.2 モジュール

| モジュール | 内容 |
| --- | --- |
| `project` | `yomi.toml` を探す（`find`）・読む（`load`・`parse`）。読んだ結果の `Project`、問題の `Issue`、警告の扱いの `Lints`、コンパイルのオプション（`options_with`・`with_packages`） |
| `workspace` | プロジェクトが属するワークスペース（`find_for`）と、`workspace = true` の依存の読み替え（`inherit`） |
| `deps` | 依存の解決（`resolve`。`Options` は `--locked`・`--offline` などに当たる）。結果の `Loaded`、問題の `Problem`、依存のモジュールを足す `Loaded::extend`、書き出す `vendor` |
| `modules` | モジュールを集める（`collect`・`collect_dir`）。集めたファイルの `SourceFile`、コンパイラへの入力（`sources`）、集められない理由の `CollectError` |

## 24.3 規則

- **補足**：問題は、コード（[6.22](06-cli/22-project.md)・[6.23](06-cli/23-dependencies.md) のコード）と引数で返す。文面は持たない。
- **補足**：プロセス全体で覚えるものを持たず、標準出力・標準エラーに出力しない。
- ファイルに書くのは `deps::resolve` と `deps::vendor` だけである。`resolve` は、`yomi.lock` と、取った git の依存（`$YOMI_HOME`）を書く。`Options::read_only` なら `yomi.lock` を書かず、`Options::offline` ならネットワークを使わない。 <!-- rule: resolver-api.writes -->
- `modules::collect`・`collect_dir` は、ルートのパッケージのファイルだけを集める。依存のモジュールは、`Loaded::extend` で足す。 <!-- rule: resolver-api.collect-root-only -->
- `Lints::apply`・`apply_result` に依存（`Loaded`）を渡すと、依存のモジュールの警告を落とす（[6.23](06-cli/23-dependencies.md)）。 <!-- rule: resolver-api.dependency-warnings -->

## 関連

- [6.22 プロジェクトの設定](06-cli/22-project.md)・[6.23 依存](06-cli/23-dependencies.md)
- [21 章 安定の範囲](21-stability.md)
