# yomi-bevy

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-bevy/README.md) | 日本語

[yomi](https://github.com/lovelygenerator/yomi-lang) の台本を動かす [Bevy](https://bevyengine.org/) のプラグインです。会話・クエストなど、途中で止めて保存し、再開できるゲームの処理を書けます。

```rust
App::new()
    .add_plugins(DefaultPlugins)
    .add_plugins(
        YomiPlugin::new(|reg: &mut Registry| {
            reg.stop::<(String,), ()>("ui.say")?;
            reg.bind(Sugar::Plain, "ui.say")?;
            Ok(())
        })
        .script("scripts/main.yomi")
        .immediate(["ui.say"]),
    );

// 台本を動かし始める
commands.spawn(YomiRunner::new().start("main.start"));
```

- 台本は `YomiRunner` のコンポーネントで動きます。停止型のコマンドは `YomiCommand` のメッセージで届き、ゲームは `YomiResume` で答えます。`flow.wait`・`event.wait` はプラグインが仮想時間（`Time<Virtual>`。一時停止・倍速に従う）で待ちます。イベントは `YomiEvent` で届けます。
- 台本はアセット（`.yomi`）です。ファイルを直すと、動いている台本のプログラムが差し替わります（ホットリロード）。名前つきのプログラムを、動いている間に足せます。
- セーブは `YomiRunner::save`・`load` です。永続データ（クリアの記録・既読）は `save_persistent` で書き出し、アプリを起動し直したあと `YomiRunner::persistent` で新しい実行へ戻します。
- 実行の上限（コスト・値の大きさ・履歴の件数）は、`YomiPlugin::config` か `YomiRunner::config` で決めます。
- 差し替え表（`.texts`）で、ほかの言語へ、ゲームの途中で切り替えられます。
- `audio`・`image`・`screen` のパッケージの合図は、メッセージで届きます。鳴らし方・見せ方はゲームが決めます。

画面（UI）はゲームが作ります。例 `dialogue_ui`・`mini_game_ui`（feature `window`）が、`bevy_ui` での一例です。

| yomi-bevy | Bevy | yomi-core | Rust |
| --- | --- | --- | --- |
| 0.2 | 0.20 | 0.2 | 1.97.1 以上 |

仕様は、[リポジトリ](https://github.com/lovelygenerator/yomi-lang)の `spec/host/10-bevy.md` にあります。0.x の間は、API が変わることがあります。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) の、お好きな方で使えます。
