# yomi-sketch-bevy

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-sketch-bevy/README.md) | 日本語

[yomi](https://github.com/lovelygenerator/yomi-lang) のスケッチを [Bevy](https://bevyengine.org/) で描きます。`yomi-sketch` の `gfx`・`frame` のパッケージで、毎フレーム描く台本のためのクレートです。

```rust
App::new()
    .add_plugins(DefaultPlugins)
    .add_plugins(YomiPlugin::new(yomi_sketch::register).script("sketches/ball.yomi"))
    .add_plugins(SketchPlugin::default());
```

- `yomi-bevy` の上で動きます。台本が `frame.next(図形)` で止まると、実行のキャンバスに図形を描き、次のフレームで、経過時間と入力（キー・マウス）を渡して再開します。
- 図形・パス・線は lyon で三角形に分け、文字と画像は `Text2d`・`Sprite` で描きます。
- `SketchPlugin::fixed_step` で、決まった時間の刻みで進めます。`SketchPlugin::font` で、文字のフォントを決めます。

| yomi-sketch-bevy | Bevy | yomi-core | Rust |
| --- | --- | --- | --- |
| 0.2 | 0.20 | 0.2 | 1.97.1 以上 |

仕様は、[リポジトリ](https://github.com/lovelygenerator/yomi-lang)の `spec/host/11-sketch-bevy.md` と `spec/packages/gfx.md`・`frame.md` にあります。0.x の間は、API が変わることがあります。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) の、お好きな方で使えます。
