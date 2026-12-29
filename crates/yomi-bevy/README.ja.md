# yomi-bevy

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-bevy/README.md) | 日本語

[Yomi](https://github.com/lovelygenerator/yomi-lang) の台本を動かす [Bevy](https://bevyengine.org/) のプラグインです。会話・クエストなど、途中で止めて保存し、再開できるゲームの処理を書けます。

```rust
App::new()
    .add_plugins(DefaultPlugins)
    .add_plugins(
        YomiPlugin::new(|reg: &mut Registry| {
            reg.stop::<(String,), ()>("ui::say")?;
            reg.bind(Sugar::Plain, "ui::say")?;
            Ok(())
        })
        .script("scripts/main.yomi")
        .immediate(["ui::say"]),
    );

// 台本を動かし始める
commands.spawn(YomiRunner::new().start("main::start"));
```

- 台本は `YomiRunner` のコンポーネントで動きます。停止型のコマンドは `YomiCommand` のメッセージで届き、ゲームは `YomiResume` で答えます（ファイバーには、送った流れへ返す `YomiResume::reply(&command, 値)`）。`flow::wait`・`event::wait` はプラグインが仮想時間（`Time<Virtual>`。一時停止・倍速に従う）で待ちます。`YomiPlugin::steps_per_second(60)` を付けると、1 秒を 60 回に刻んだ固定ステップで数え、fps が変わっても、待ちはいつも同じステップで終わります。イベントは `YomiEvent` で届けます。実行時エラーになると `YomiFailed` を送って止まります。ファイバーの中なら、そのファイバーだけが終わり、`YomiFiberFailed` を送って、ほかは続きます。空の枠への `image::move` のように、対象の無いコマンドは `YomiCommandWarning` を送り、台本は続きます。
- 台本はアセット（`.yomi`。`名前.script.yomi` は台本DSLの構文を書けるファイルで、モジュール名は最初の `.` より前）です。ファイルを直すと、動いている台本のプログラムが差し替わります（ホットリロード）。名前つきのプログラムを、動いている間に足せます。`YomiPlugin::module(名前, include_str!(…))` で、実行ファイルに入れたライブラリをすべてのプログラムに足せます。`YomiPlugin::dialect(名前, モジュール)`（feature `unstable-dialect`。不安定）で、`*.<名前>.yomi` を、Yomi で書いた変換で読めます。
- `start("")` で作った実行は待機中になり、ゲームが毎フレームなどにラベルを引数つきで始め（`YomiRunner::start_label`。末尾で `YomiReturned`）、`fn` を呼んで値を受け取れます（`YomiRunner::call_fn`）。`YomiRunner::every_frame("main::update")` を使うと、プラグインが毎フレーム、`YomiArgs` コンポーネントの値を引数にして始めます。
- セーブは `YomiRunner::save`・`load` です。永続データ（クリアの記録・既読）は `save_persistent` で書き出し、アプリを起動し直したあと `YomiRunner::persistent` で新しい実行へ戻します。`YomiRunner::persistent_revision` は永続データが変わりうるときだけ変わるので、変わったときだけ書き出せます。
- 実行の上限（コスト・値の大きさ・履歴の件数）は、`YomiPlugin::config` か `YomiRunner::config` で決めます。
- 差し替え表（`.texts`）で、ほかの言語へ、ゲームの途中で切り替えられます。
- `audio`・`image`・`screen` のパッケージ（`yomi-present`。標準パッケージと一緒に登録します。`without_present()` で外せます）の合図は、メッセージで届きます。鳴らし方・見せ方はゲームが決めます。

- モジュール `yomi_bevy::sketch` は、`yomi-sketch` の `gfx`・`frame` のパッケージを使う台本（スケッチ）を描きます。台本が `frame::next(図形)` で止まると、実行のキャンバスに図形を描き、次のフレームで経過時間と入力（キー・マウス・ゲームパッド・IME。図形に `gfx::ime(x, y)` があるフレームの間は、窓の IME が働き、候補がその位置の近くに出ます）を渡して再開します。`frame::tick()` で止まった流れ（ファイバー）は、描かずに同じ経過時間と入力で再開します。`frame::next` で待てる流れは同時に 1 つだけです（2 つ目が来ると実行を止めます）。例 `bouncing`（feature `window`）が一例です。`SketchPlugin::draw_while_stopped("main::draw")` を付けると、ほかの停止点（会話・`flow::wait` など）で止まっている間も、毎フレーム台本の `fn` を呼んで描きます。`SketchPlugin::font`・`fonts([(名前, パス)])` で文字のフォントを渡すと、読み込み後は `gfx::measure` もそのフォントで測ります。切り抜き（`gfx::clip`）の中は、切り抜きごとのカメラで画像に描きます。`FrameRecorder` を付けた実行は、各フレームの `frame::Tick` を記録し、30 フレームごとにセーブを取ります。`SketchRewind { runner, frames }` で巻き戻し（前のセーブをロードし、記録した入力を与え直す）、`SketchReplay { runner, recording }` で記録した入力のまま最初からやり直せます。

画面（UI）はゲームが作ります。例 `dialogue_ui`・`mini_game_ui`（feature `window`）が、`bevy_ui` での一例です。例 `ui_samples` は、パッケージ `ui` の描き方を確かめます。`ui::graph`・`ui::link`（線でつないだ部品）は、feature `graph` を有効にすると使えます。

| yomi-bevy | Bevy | yomi-core | Rust |
| --- | --- | --- | --- |
| 0.5 | 0.20 | 0.5 | 1.97.1 以上 |

仕様は、[リポジトリ](https://github.com/lovelygenerator/yomi-lang)の `spec/host/10-bevy/` にあります。0.x の間は、API が変わることがあります。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) の、お好きな方で使えます。
