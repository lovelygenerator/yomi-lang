# yomi-ui

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-ui/README.md) | 日本語

Yomi のパッケージ `ui` です。HUD や画面（セーブ・設定・マップなど）を、台本で部品の木として組みます。ホストは、このクレートで木を配置し、描き、操作を読み取ります。

```
use std::log
use ui

label start {
    ui::overlay("hud", ui::gauge(72, 100).size(240, 16).margin(16))
    let event = @ui::show(ui::column(gap: 8) {
        text("セーブ", size: 32)
        button("slot1", "森の入口")
        button("close", "閉じる")
    }.padding(32))
    match event {
        ui::Event::Pressed(id) => { @log::info("${id} を押した") }
        _ => {}
    }
}
```

```rust
yomi_ui::register(&mut registry)?;
// …コンパイルして動かし、流れが待っている間、毎フレーム（`view` は `UiView`、`tick` は `frame::Tick`）：
let input = UiInput::from(&tick);
if let Some(frame) = view.advance(&vm, &registry, size, &host, Some(&tick), &input) {
    draw(&frame.shapes);
    if let Some((fiber, value)) = frame.answer {
        vm.resume_fiber(fiber, Input::Return(value))?;
    }
}
```

- 木は関数を含まないただの値なので、`ui::show` で待っている間もセーブできます。重ねた木（`ui::overlay`）もセーブに入ります。
- `ui::frame`（feature `frame`。既定では無効）は、木を毎フレーム見せて、経過時間・部品が使わなかった入力・部品の出来事を返します。`ui::canvas` の `keys` で、フォーカスのある `canvas` がキーを受け取ります。画面の中で遊ぶゲームを書けます。
- テストでは、`UiPlayer` を `yomi_sketch::play::TestOptions::player` に渡すと、`#[test]` のラベルから、入力（`play::frame`）と出来事（`ui::answer`）で画面を操作できます。
- 部品：並べる枠（`row`・`column`・`grid`・`stack`・`panel`・`scroll`）、文字と画像、ボタン、`check`・`radio`・`tabs`・`dropdown`・`picker`・`slider`・`palette`、文字の入力（`text_input`・`text_area`）、`calendar`・`date_picker`・`color_picker`、`dialog`・`popover`・`toast`、台本の図形を描く `canvas`、部品を線でつないで自動で並べる `graph`（feature `graph`。既定では無効）、中身を動かし・拡大して見る `pan`。
- 図形は `gfx`（`yomi-sketch`）のもので、使うのは `Rect`・`Image`・`Text`・`Clip` だけです（feature `graph` を有効にすると、`ui::graph` の線の `Polyline`・`Polygon` が、`ui::canvas` を使うと台本の図形も入ります）。このクレートは描きません。
- 見た目はテーマ（`Theme::dark`・`light`・`framed`、または自分の色から作ったもの）で、台本は `ui::theme` で選びます。feature `tokens` で、色や余白をデザイントークン（DTCG）として読み書きし、CSS にも書き出せます。
- 描くホストは、feature `samples` の見本で自分の描き方を確かめられます。図形を描いて画素を渡すと、約束と違う所が分かります。
- 文字と画像の大きさ、見た目の名前の中身は、トレイト `UiHost` でホストが答えます。どのメソッドにも既定があります。
- Bevy では、`yomi-bevy` の `SketchPlugin` が、これをすべて行います。
- feature `reference` を有効にすると、`reference_texts()` が、すべてのコマンドと型の説明（英語と日本語）と記載例を返します。

仕様は `spec/packages/ui.md` です。

## ライセンス

MIT OR Apache-2.0
