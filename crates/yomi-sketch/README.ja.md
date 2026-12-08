# yomi-sketch

[English](https://github.com/lovelygenerator/yomi-lang/blob/main/crates/yomi-sketch/README.md) | 日本語

yomi 言語で、毎フレーム描く使い方（Processing のようなスケッチ）のためのパッケージです。`gfx`（図形・曲線・文字・画像と色、入れ子にできる変換のグループ）と `frame`（フレームごとの停止点。経過時間と入力を受け取る）があります。

```rust
let mut reg = yomi_core::Registry::new();
yomi_sketch::register(&mut reg)?; // gfx、frame の順に登録する
```

台本は、`list<gfx::Shape>` を返す純粋な `fn` で描き（ブロックで `gfx::scene() { … }` と書けて、中では `gfx.` を省けます）、状態はラベルのローカル変数に持ち、図形を `@frame::next(shapes)` に渡します。

```
use sketch::gfx
use sketch::frame

fn draw(x: float) -> list<gfx::Shape> {
  return gfx::scene() {
    clear(hex("#202020"))
    circle(x, 120, 20, fill(hsv(200, 0.6, 0.9)))
  }
}

label start {
  @frame::size(320, 240)
  let x = 0.0
  while true {
    let { dt, input } = @frame::next(draw(x))
    x += 60 * dt
    if input.keys_pressed.contains("Space") {
      x = 0.0
    }
  }
}
```

ホストは、`frame::next` の停止点の図形（`yomi_sketch::frame::shapes`）を描き、前のフレームからの経過時間（秒）とそのフレームの入力（`frame::Tick`。マウス・キー・文字・ホイール）を返して再開します。このクレートは、描画も時間の計測もしません。どちらのパッケージも状態を持たず、`frame::next` の停止点は再開すると履歴から外れるので、スケッチも、ほかの台本と同じくセーブ・ロールバック・ホットリロードできます。仕様は、[リポジトリ](https://github.com/lovelygenerator/yomi-lang)の `spec/packages/gfx.md`・`frame.md` にあります。

0.x の間は、コマンドと型が変わることがあります。

## ライセンス

[MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) の、お好きな方で使えます。
