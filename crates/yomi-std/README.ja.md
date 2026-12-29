# yomi-std

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-std/README.md) | 日本語

Yomi 言語の標準パッケージです（`flow`・`math`・`text`・`json`・`input`・`event`・`tween`・`spatial`・`rand`・`grid`・`log`・`metrics`・`regex`・`geom`・`color`・`time`・`noise`・`heap`・`hash`）。`yomi_std::register_all` ですべてを登録します。`flow`・`event`・`input` は停止型コマンドを持ち、ホストが答えます（`yomi_std::STOP_COMMANDS`）。答えないホストは、ほかのパッケージを `yomi_std::register_compute` で登録します（`register_stops` は、この 3 つだけを登録します）。台本がホストから受けるものは停止型コマンドで、ホストへ渡すものは合図です（`event::emit` は名前つきのイベントを、`log`・`metrics` は記録を渡します）。パッケージを選んで登録するときは、`yomi_core::Registry::package` を使います。シーンの音・画像・画面の効果は、クレート `yomi-present` にあります（`use present::audio`）。台本の分岐をすべてたどる（`yomi_core::tools::explore`。`yomi-core` の feature `dev`）ときは、`yomi_std::test_answers` が、`input::*`・`event::wait` で試す答えを作ります。`tween` は、時間とともに変わる値（トゥイーン）と、それを順に・同時に並べたもの（タイムライン）を、台本が時刻を渡して読む値として作ります。`spatial` は、近い点・距離が一定以下の組・重なる円の組を探します（台本のループですべての組を比べずに済みます）。`log` は、OpenTelemetry のログの形の記録と、`call log::span("支払い") { … }` で書く区間（セーブをまたいで開いていてよい）をホストへ渡します。`metrics` は、ホストが `yomi_std::metrics::declare` で宣言したカウンタ・ヒストグラム・ゲージに値を記録します（宣言していない名前・属性はコンパイルエラー。単位・説明は宣言ファイルとエディタに届きます）。`noise` は、座標と種から決まるパーリンノイズとそのフラクタルの和を返します（どこでも同じ値で、乱数を引きません）。`heap` は、`list` で持つ優先度つきの待ち行列（最小ヒープ）です。`text` は、表示幅（全角は 2）、禁則処理つきの折り返し、かな・全角半角の変換、`{名前}` のテンプレートも扱います。各パッケージの仕様は、リポジトリの `spec/packages/` にあります。0.x の間は、パッケージのコマンドと状態の形が変わることがあります。

既定で feature `std` が有効です。外すと、`yomi-core` と同じく `no_std` + `alloc` でビルドできます（組み込み機器向け）。

feature `reference` を有効にすると、`reference_texts()` で、これらのパッケージのすべてのコマンド・型の説明（英語・日本語）と記載例を渡せます（`yomi_core::reference::Reference` 向け）。

feature `angle-table` を有効にすると、`geom::Angle` の正弦・余弦を、計算せずに組み込みの 4 分の 1 周の表（約 64 KB）から読みます。結果は同じです。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) のどちらかを選べます。
