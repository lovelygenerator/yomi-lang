# yomi-std

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/README.md) | 日本語

yomi 言語の標準パッケージです（`flow`・`math`・`text`・`json`・`audio`・`image`・`screen`・`input`・`event`・`tween`・`spatial`・`rand`・`grid`・`log`・`metrics`・`regex`・`geom`）。パッケージを選んで登録するときは、`yomi_core::Registry::package` を使います。音・画像・画面の効果は、状態と合図（`cues`）を持ちます。ホストは停止点で `Vm::package_cues`（状態は `Vm::package_state`）から読んで、音を鳴らし、画を描きます。台本の分岐をすべてたどる（`yomi_core::explore`）ときは、`yomi_std::test_answers` が、`input.*`・`event::wait` で試す答えを作ります。`tween` は、時間とともに変わる値（トゥイーン）と、それを順に・同時に並べたもの（タイムライン）を、台本が時刻を渡して読む値として作ります。`spatial` は、近い点・距離が一定以下の組・重なる円の組を探します（台本のループですべての組を比べずに済みます）。`log` は、OpenTelemetry のログの形の記録と、`call log::span("支払い") { … }` で書く区間（セーブをまたいで開いていてよい）をホストへ渡します。`metrics` は、ホストが `yomi_std::metrics::declare` で宣言したカウンタ・ヒストグラム・ゲージに値を記録します（宣言していない名前・属性はコンパイルエラー。単位・説明は宣言ファイルとエディタに届きます）。各パッケージの仕様は、リポジトリの `spec/packages/` にあります。0.x の間は、パッケージのコマンドと状態の形が変わることがあります。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) のどちらかを選べます。
