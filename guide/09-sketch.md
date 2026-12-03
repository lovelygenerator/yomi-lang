# 09 スケッチを描く

yomi は、Processing のように、毎フレーム絵を描く使い方（**スケッチ**）にも使えます。台本は、図形の列を返す純粋な `fn` で絵を作り、`@frame.next(図形)` で 1 フレームずつ止まります。止まっているあいだに、ホストが図形を描き、経過時間と入力を渡して再開します。

台本は、ほかの台本と同じく、停止点で止まる VM の上で動きます。なので、スケッチも、セーブ・ロード、ホットリロード（[08 テストとデバッグ](08-test-and-debug.md) の `--watch`）、`yomi debug` がそのまま使えます。

使うパッケージは、`yomi-sketch` クレートの `gfx`（図形と色）と `frame`（フレームの停止点）です。`yomi` コマンドの組み込みの登録表には、どちらも入っています。

## 最初のスケッチ

```yomi
import sketch::gfx
import sketch::frame

fn draw(x: float) -> list<gfx.Shape> {
    return [
        gfx.clear(gfx.hex("#202830")),
        gfx.circle(x, 120, 20, gfx.fill(gfx.hsv(200, 0.6, 0.95))),
    ]
}

label start {
    @frame.size(320, 240)
    let x = 20.0
    while true {
        let { dt } = @frame.next(draw(x))
        x += 80 * dt
        if x > 300 {
            x = 20.0
        }
    }
}
```

- 座標は、左上が原点で、x は右、y は下に増えます。単位は論理ピクセルです。
- 色の成分は 0.0〜1.0 です。`gfx.rgb255`・`gfx.hex`・`gfx.hsv` で、ほかの書き方から作れます。
- `float` が求められる引数には、整数のリテラル（`120`）をそのまま書けます。
- 描く順は、`list` の順です。後の図形が上に重なります。
- `@frame.next` は `frame.Tick` を返します。`let { dt } = …` で、前のフレームからの経過時間（秒）を取り出します。
- 状態（`x`）は、ラベルのローカル変数に持ちます。`fn` は純粋なので、描くたびに図形の列を作り直します。

画面がなくても、`yomi run` で動きを確かめられます。`frame.next` の図形を 1 行で表示し、Enter で次のフレーム（1/60 秒後）へ進みます。

## 入力を受け取る

`frame.Tick` の `input` には、そのフレームのマウスとキーが入っています。

```yomi
import sketch::gfx
import sketch::frame

fn draw(points: list<gfx.Point>) -> list<gfx.Shape> {
    let shapes = [gfx.clear(gfx.gray(0.1))]
    for p in points {
        shapes.push(gfx.circle(p.x, p.y, 6, gfx.fill(gfx.gray(1))))
    }
    return shapes
}

label start {
    let points: list<gfx.Point> = []
    while true {
        let { input } = @frame.next(draw(points))
        if let Some(p) = input.mouse {
            if input.mouse_pressed.contains("left") {
                points.push(p)
            }
        }
        if input.keys_pressed.contains("Backspace") && points.len() > 0 {
            points.remove(points.len() - 1)
        }
    }
}
```

- `mouse` は、カーソルの位置（キャンバスの座標）です。窓の外なら `None` です。
- `mouse_pressed`・`mouse_down`・`mouse_released` は、ボタンの名前（`left`・`right`・`middle`）の列です。
- `keys_pressed`・`keys_down`・`keys_released` は、キーの名前（W3C の `code`。`Space`・`KeyA`・`ArrowLeft` など）の列です。入力した文字は `text`、ホイールは `wheel` です。

## 図形・線・塗り

| コマンド | 図形 |
| --- | --- |
| `gfx.circle`・`gfx.ellipse`・`gfx.rect`・`gfx.polygon` | 塗りと輪郭のある形（`gfx.Paint`） |
| `gfx.line`・`gfx.polyline`・`gfx.bezier`・`gfx.arc` | 線（`gfx.Stroke`） |
| `gfx.path`・`gfx.path_with` | 区切りの列で作る形（穴・曲線） |
| `gfx.text`・`gfx.text_at` | 文字（基準の 9 点を選べる） |
| `gfx.image`・`gfx.image_sized` | 画像（名前で選ぶ） |
| `gfx.group`・`gfx.translate`・`gfx.rotate`・`gfx.scale` | 図形のまとまりに変換をかける |

線の描き方は `gfx.pen(色, 太さ)` で作り、線の図形にも輪郭にも使います。端の形（`gfx.Cap`）と角の形（`gfx.Join`）は、`gfx.with_cap`・`gfx.with_join` で替えます。

```yomi
import sketch::gfx

fn draw() -> list<gfx.Shape> {
    let pen = gfx.pen(gfx.hsv(40, 0.8, 1), 6)
    let round = gfx.with_cap(pen, gfx.Cap.Round)
    let sharp = gfx.with_join(pen, gfx.Join.Miter)
    let zigzag = [gfx.pt(20, 120), gfx.pt(60, 80), gfx.pt(100, 120), gfx.pt(140, 80)]
    return [
        gfx.clear(gfx.gray(0.1)),
        gfx.line(20, 30, 140, 30, round),
        gfx.polyline(zigzag, sharp),
        gfx.bezier(gfx.pt(180, 120), gfx.pt(200, 20), gfx.pt(260, 20), gfx.pt(280, 120), pen),
        gfx.arc(gfx.pt(80, 190), 30, 0, 4.5, round),
        gfx.rect(180, 160, 80, 50, gfx.fill_stroke(gfx.gray(0.3), pen)),
    ]
}

label start {
    let _shapes = draw()
    end
}
```

- 角度はラジアンで、画面の右が 0、画面で時計回りに増えます（`std::math` の `sin`・`cos` とそのまま合わせられます）。
- 半径・太さが負、`polygon` の点が 3 つより少ない、などは実行時エラーになります（コードは `gfx.negative_size`・`gfx.too_few_points` など）。

## グループで組み立てる

`gfx.group(図形の列, 変換)` は、図形のまとまりに、拡大・縮小 → 回転 → 移動の順で変換をかけます。グループは入れ子にできるので、部分ごとに回る絵を、座標の計算なしに書けます。

```yomi
import std::math
import sketch::gfx
import sketch::frame

// 羽根を 3 枚、ハブのまわりに回して並べ、全体を時間で回す
fn windmill(t: float) -> gfx.Shape {
    let blade = gfx.polygon([gfx.pt(0, 0), gfx.pt(70, -10), gfx.pt(70, 10)], gfx.fill(gfx.gray(0.9)))
    let blades: list<gfx.Shape> = []
    for k in range(0, 3) {
        blades.push(gfx.rotate([blade], to_float(k) * math.tau() / 3))
    }
    let pole = gfx.rect(-4, 0, 8, 120, gfx.fill(gfx.hex("#c8a46e")))
    return gfx.translate([pole, gfx.rotate(blades, t * 1.5)], 160, 100)
}

label start {
    let t = 0.0
    while true {
        let { dt } = @frame.next([gfx.clear(gfx.gray(0.1)), windmill(t)])
        t += dt
    }
}
```

`gfx.Shape` は、自分自身（`Group` の中の図形の列）を含む再帰型です。値の入れ子は 64 段までなので、グループの入れ子は 30 段くらいまでです（超えると実行時エラー `value_too_deep`）。

## パスで形を作る

パスは、`gfx.move_to`・`gfx.line_to`・`gfx.quad_to`・`gfx.cubic_to`・`gfx.arc_to`・`gfx.close` の列です。`move_to` で始め直すと、1 つのパスに輪郭をいくつも入れられます。重なった所の塗り方は、塗りの規則で選びます。

```yomi
import std::math
import sketch::gfx

fn square(x: float, y: float, size: float) -> list<gfx.Seg> {
    return [
        gfx.move_to(gfx.pt(x, y)),
        gfx.line_to(gfx.pt(x + size, y)),
        gfx.line_to(gfx.pt(x + size, y + size)),
        gfx.line_to(gfx.pt(x, y + size)),
        gfx.close(),
    ]
}

fn draw() -> list<gfx.Shape> {
    // 偶奇の規則では、内側の四角が穴になる
    let frame_segs = square(20, 20, 120)
    for s in square(50, 50, 60) {
        frame_segs.push(s)
    }
    // 扇形：中心から弧の始めへ直線、弧、中心へ戻る
    let c = gfx.pt(240, 80)
    let pie = [gfx.move_to(c), gfx.arc_to(c, 60, 0.4, math.tau() - 0.4), gfx.close()]
    return [
        gfx.clear(gfx.gray(0.1)),
        gfx.path_with(frame_segs, gfx.fill(gfx.hsv(200, 0.6, 0.9)), gfx.FillRule.EvenOdd),
        gfx.path(pie, gfx.fill(gfx.hsv(55, 0.9, 1))),
    ]
}

label start {
    let _shapes = draw()
    end
}
```

- `gfx.path` の塗りの規則は非ゼロ（SVG・Canvas の既定）です。非ゼロでは、逆向きに描いた輪郭が穴になります。
- `gfx.path_with` で偶奇を選ぶと、向きを気にせず、重なった所が穴になります。

## Bevy で描く

`yomi-sketch-bevy` は、Bevy のアプリでスケッチを描くプラグインです（`yomi-bevy` の上で動きます）。窓つきの例は、`crates/yomi-sketch-bevy` で `cargo run --example bouncing --features window` です。

アプリには、台本を動かすプラグインと、描くプラグインを足します。

```rust
.add_plugins(YomiPlugin::new(yomi_sketch::register).script("bouncing.yomi"))
.add_plugins(SketchPlugin::default())
```

カメラと、台本を動かすエンティティを置きます。

```rust
fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);
    commands.spawn(YomiRunner::new());
}
```

- 図形はメッシュに、文字は `Text2d`、画像は `Sprite` にして、キャンバス（`frame.size` の大きさ）に並べます。
- マウスとキーは、そのフレームの入力として台本に届きます。
- 実行中に台本を保存すると、その場で差し替わり、状態（ローカル変数）はそのまま続きます。

Bevy を使わないホストは、`frame.next` の停止点の図形（`yomi_sketch::frame::shapes`）を自分で描き、`frame.Tick` を返して再開します（`yomi_sketch::frame::Tick::idle(dt)` は、入力のない `Tick`）。決まりの全体は、仕様書の `spec/packages/gfx.md`・`frame.md` と `spec/host/11-sketch-bevy.md` にあります。
