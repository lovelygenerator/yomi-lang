# yomi-present

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-present/README.md) | 日本語

Yomi の台本の停止点で場面を見せるためのパッケージです。`audio`（チャンネルで鳴らし続ける音・効果音・ボイス）、`image`（名前つきの枠に置く画像）、`screen`（暗転・揺れ・フラッシュ）があります。

```
use present::audio
use present::image
use present::screen
use std::flow

label start {
    @audio::play("bgm", "town", fade: 1.0)
    @image::show("bg", "square")
    @screen::fade_in(seconds: 0.5)
    @flow::wait_input()
}
```

```rust
use yomi_present::audio::{Audio, AudioCue};

yomi_present::register(&mut registry)?;
// …コンパイルして動かし、停止点で：
for cue in vm.package_cues::<Audio>().unwrap() {
    if let AudioCue::Play { name, .. } = cue { /* `name` を鳴らし始める */ }
}
let shown = vm.package_state::<yomi_present::image::Image>();
```

- このクレートは、音を鳴らしたり絵を描いたりしません。各パッケージは、鳴っているもの・見えているものを状態に持ち、状態はセーブに入るので、ロードやロールバックのあとも場面が戻ります。一度きりの出来事（音を鳴らし始める・効果音を鳴らす）は、キュー（`Vm::package_cues`）でホストに渡します。
- コマンドは止まらないので、毎フレーム描くスケッチからも使えます。
- feature `reference` を有効にすると、`reference_texts()` が、すべてのコマンドと型の説明（英語と日本語）と記載例を返します。

仕様は `spec/packages/audio.md`・`spec/packages/image.md`・`spec/packages/screen.md` です。

## ライセンス

MIT OR Apache-2.0
