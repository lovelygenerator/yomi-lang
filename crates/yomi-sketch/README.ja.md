# yomi-sketch

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-sketch/README.md) | 日本語

Yomi 言語で、毎フレーム描く使い方（Processing のようなスケッチ）のためのパッケージです。`gfx`（図形・曲線・文字・画像と色、切り抜き、入れ子にできる変換のグループ）と `frame`（フレームごとの停止点。経過時間と入力を受け取る）と `play`（ゲームを 1 フレームずつ進めるテスト）があります。

```rust
let mut reg = yomi_core::Registry::new();
yomi_sketch::register(&mut reg)?; // gfx、frame、play の順に登録する
```

台本は、`list<gfx::Shape>` を返す純粋な `fn` で描き（ブロックで `gfx::scene() { … }` と書けて、中では `gfx::` を省けます）、状態はラベルのローカル変数に持ち、図形を `@frame::next(shapes)` に渡します。

```
use sketch::gfx
use sketch::frame
use std::color

fn draw(x: float) -> list<gfx::Shape> {
  return gfx::scene() {
    clear(color::hex("#202020"))
    circle(x, 120, 20, fill(color::hsv(3.49, 0.6, 0.9)))
  }
}

label start {
  @frame::size(320, 240)
  let mut x = 0.0
  while true {
    let { dt, input } = @frame::next(draw(x))
    x += 60 * dt
    if input.keys_pressed.contains("Space") {
      x = 0.0
    }
  }
}
```

ホストは、`frame::next` の停止点の図形（`yomi_sketch::frame::shapes`）を描き、前のフレームからの経過時間（秒）とそのフレームの入力（`frame::Tick`。マウス・キー・文字・ホイール・ゲームパッド・IME の変換中の文字）を返して再開します。このクレートは、描画も時間の計測もしません。`gfx::measure` は、文字の箱の大きさをホストに `gfx::TextMeasurer`（`VmConfig::host_data` で貸す）で問い合わせ、貸されていなければ見積もります。どちらのパッケージも状態を持たず、`frame::next` の停止点は再開すると履歴から外れるので、スケッチも、ほかの台本と同じくセーブ・ロールバック・ホットリロードできます。`frame::next` で待てる流れは 1 つのキャンバスにつき 1 本で、毎フレーム更新するだけのほかの流れは、描かずに同じ `frame::Tick` を返す `@frame::tick()` で待ちます。仕様は、[リポジトリ](https://github.com/lovelygenerator/yomi-lang)の `spec/packages/gfx.md`・`frame.md` にあります。

テストからゲームを動かせます。`#[test]` のラベルが、ゲームを `spawn` で始め、`play` でフレームごとの入力を与え、状態（`save var`）を `assert` で確かめます。`yomi test` が走らせます。独自のパッケージを使うホストは `yomi_sketch::play::run_test` で走らせます。`play::recorded("名前")` は、記録（`frame::FrameRecording`）のフレームを流します。

```
#[test]
label the_player_stops_at_the_wall {
  spawn start()
  @play::frames(600, frame::Input { keys_down: ["ArrowRight"], .. })
  assert_eq(x, 100)
}
```

0.x の間は、コマンドと型が変わることがあります。

feature `reference` を有効にすると、`reference_texts()` で、これらのパッケージのすべてのコマンド・型の説明（英語・日本語）と記載例を渡せます（`yomi_core::reference::Reference` 向け）。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) の、お好きな方で使えます。
