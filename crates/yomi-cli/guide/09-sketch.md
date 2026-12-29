# 09 スケッチを描く

Yomi は、Processing のように、毎フレーム絵を描く使い方（**スケッチ**）にも使えます。台本は、図形の列を返す純粋な `fn` で絵を作り、`@frame::next(図形)` で 1 フレームずつ止まります。止まっているあいだに、ホストが図形を描き、経過時間と入力を渡して再開します。

台本は、ほかの台本と同じく、停止点で止まる VM の上で動きます。なので、スケッチも、セーブ・ロード、ホットリロード（[08 テストとデバッグ](08-test-and-debug.md) の `--watch`）、`yomi debug` がそのまま使えます。

使うパッケージは、`yomi-sketch` クレートの `gfx`（図形と色）と `frame`（フレームの停止点）です。`yomi` コマンドの組み込みの登録表には、どちらも入っています。

## 最初のスケッチ

```yomi
use sketch::gfx
use sketch::frame
use std::color

fn draw(x: float) -> list<gfx::Shape> {
    return gfx::scene() {
        clear(color::hex("#202830"))
        circle(x, 120, 20, fill(color::hsv(3.49, 0.6, 0.95)))
    }
}

label start {
    @frame::size(320, 240)
    let mut x = 20.0
    while true {
        let { dt } = @frame::next(draw(x))
        x += 80 * dt
        if x > 300 {
            x = 20.0
        }
    }
}
```

- 座標は、左上が原点で、x は右、y は下に増えます。単位は論理ピクセルです。
- 色の成分は 0.0〜1.0 です。色は標準パッケージ `color` の `color::Color` で、`color::rgb255`・`color::hex`・`color::hsv`（色相はラジアン）で、ほかの書き方から作れます（`use std::color`）。
- `float` が求められる引数には、整数のリテラル（`120`）をそのまま書けます。
- `gfx::scene() { … }` は、ブロックの中の行の図形を順に集めた列です（ブロック引数。[02 台本の基本](02-script-basics.md)）。ブロックの中では、`gfx::` を付けずに書けます。
- 描く順は、列の順です。後の図形が上に重なります。
- `@frame::next` は `frame::Tick` を返します。`let { dt } = …` で、前のフレームからの経過時間（秒）を取り出します。
- 状態（`x`）は、ラベルのローカル変数に持ちます。`fn` は純粋なので、描くたびに図形の列を作り直します。

画面がなくても、`yomi run` で動きを確かめられます。`frame::next` の図形を 1 行で表示し、Enter で次のフレーム（1/60 秒後）へ進みます。

## 入力を受け取る

`frame::Tick` の `input` には、そのフレームのマウスとキーが入っています。

```yomi
use sketch::gfx
use sketch::frame
use std::color

fn draw(points: list<gfx::Point>) -> list<gfx::Shape> {
    return gfx::scene() {
        clear(color::gray(0.1))
        for p in points {
            circle(p.x, p.y, 6)
        }
    }
}

label start {
    let mut points: list<gfx::Point> = []
    while true {
        let { input } = @frame::next(draw(points))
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
- `pads_pressed`・`pads_down`・`pads_released` は、ゲームパッドのボタンの位置の名前（`South`・`East`・`DPadUp`・`Start` など）の列です。スティックの傾きは `left_stick`・`right_stick`（-1〜1。右・下が正）です。
- 文字を入力させるときは、図形に `gfx::ime(x, y)` を入れます（描かれません）。そのフレームの間 IME が働き、候補が (x, y) の近くに出ます。変換中の文字は `preedit`、確定した文字は `text` に入ります。

## 図形・線・塗り

| コマンド | 図形 |
| --- | --- |
| `gfx::circle`・`gfx::ellipse`・`gfx::rect`・`gfx::polygon` | 塗りと輪郭のある形（`gfx::Paint`） |
| `gfx::line`・`gfx::polyline`・`gfx::bezier`・`gfx::arc` | 線（`gfx::Stroke`） |
| `gfx::path` | 区切りの列で作る形（穴・曲線） |
| `gfx::text` | 文字（基準の 9 点を選べる） |
| `gfx::image`・`gfx::image_sized` | 画像（名前で選ぶ。切り出し・9 スライス・色合い） |
| `gfx::clip` | ブロックの図形を範囲の中だけに描く |
| `gfx::place`・`gfx::group`・`gfx::translate`・`gfx::rotate`・`gfx::scale` | 図形のまとまりに変換をかける |
| `gfx::style` | 塗り・線・文字の色を指定していない図形に、まとめて入れる |

塗り・線・色は省けます。省くと、囲む `gfx::style` の塗り（`paint`）・線（`pen`）・文字の色（`color`）になります。`style` がなければ、塗りは白、線は白の太さ 1、文字は白です。線の描き方は `gfx::pen(色, 太さ)` で作り、線の図形にも輪郭にも使います。端の形（`gfx::Cap`）と角の形（`gfx::Join`）は、`gfx::with_cap`・`gfx::with_join` で替えます。

```yomi
use sketch::gfx
use std::color

fn draw() -> list<gfx::Shape> {
    let pen = gfx::pen(color::hsv(0.7, 0.8, 1), 6)
    let round = gfx::with_cap(pen, gfx::Cap::Round)
    let sharp = gfx::with_join(pen, gfx::Join::Miter)
    return gfx::scene() {
        clear(color::gray(0.1))
        line(20, 30, 140, 30, round)
        polyline(sharp) { pt(20, 120); pt(60, 80); pt(100, 120); pt(140, 80) }
        bezier(pt(180, 120), pt(200, 20), pt(260, 20), pt(280, 120), pen)
        arc(pt(80, 190), 30, 0, 4.5, round)
        rect(180, 160, 80, 50, fill_stroke(color::gray(0.3), pen))
        style(fill(color::hsv(2.09, 0.5, 0.8))) {
            circle(40, 220, 10)
            rect(60, 210, 20, 20)
        }
    }
}

label start {
    let _shapes = draw()
    end
}
```

- 角度はラジアンで、画面の右が 0、画面で時計回りに増えます（`float` の `sin`・`cos` メソッドとそのまま合わせられます）。
- 半径・太さが負、`polygon` の点が 3 つより少ない、などは実行時エラーになります（コードは `gfx.negative_size`・`gfx.too_few_points` など）。

## グループで組み立てる

`gfx::place(x, y, angle: 角度, scale: 倍率) { … }` は、ブロックの図形のまとまりに、拡大・縮小 → 回転 → 移動の順で変換をかけます（引数はどれも省けます）。まとまりは入れ子にできるので、部分ごとに回る絵を、座標の計算なしに書けます。縦横で違う拡大・縮小は `gfx::scale`、変換を値で渡すときは `gfx::group(gfx::transform(…))` を使います。

```yomi
use sketch::gfx
use sketch::frame
use std::color

// 羽根を 3 枚、ハブのまわりに回して並べ、全体を時間で回す
fn windmill(t: float) -> gfx::Shape {
    return gfx::place(160, 100) {
        rect(-4, 0, 8, 120, fill(color::hex("#c8a46e")))
        place(angle: t * 1.5) {
            for k in 0..3 {
                place(angle: to_float(k) * float::TAU / 3) {
                    polygon(fill(color::gray(0.9))) { pt(0, 0); pt(70, -10); pt(70, 10) }
                }
            }
        }
    }
}

label start {
    let mut t = 0.0
    while true {
        let { dt } = @frame::next() {
            clear(color::gray(0.1))
            windmill(t)
        }
        t += dt
    }
}
```

`gfx::Shape` は、自分自身（`Group` の中の図形の列）を含む再帰型です。値の入れ子は 64 段までなので、グループの入れ子は 30 段くらいまでです（超えると実行時エラー `value_too_deep`）。

## パスで形を作る

パスは、`gfx::move_to`・`gfx::line_to`・`gfx::quad_to`・`gfx::cubic_to`・`gfx::arc_to`・`gfx::close` の列で、`gfx::path(塗り) { … }` のブロックに並べて書けます。`move_to` で始め直すと、1 つのパスに輪郭をいくつも入れられます。重なった所の塗り方は、塗りの規則で選びます。

```yomi
use sketch::gfx
use std::color

fn square(x: float, y: float, size: float) -> list<gfx::Seg> {
    return [
        gfx::move_to(gfx::pt(x, y)),
        gfx::line_to(gfx::pt(x + size, y)),
        gfx::line_to(gfx::pt(x + size, y + size)),
        gfx::line_to(gfx::pt(x, y + size)),
        gfx::close(),
    ]
}

fn draw() -> list<gfx::Shape> {
    // 偶奇の規則では、内側の四角が穴になる
    let mut frame_segs = square(20, 20, 120)
    for s in square(50, 50, 60) {
        frame_segs.push(s)
    }
    // 扇形：中心から弧の始めへ直線、弧、中心へ戻る
    let c = gfx::pt(240, 80)
    return gfx::scene() {
        clear(color::gray(0.1))
        path(fill(color::hsv(3.49, 0.6, 0.9)), gfx::FillRule::EvenOdd, frame_segs)
        path(fill(color::hsv(0.96, 0.9, 1))) {
            move_to(c)
            arc_to(c, 60, 0.4, float::TAU - 0.4)
            close()
        }
    }
}

label start {
    let _shapes = draw()
    end
}
```

- `gfx::path` の塗りの規則は非ゼロ（SVG・Canvas の既定）です。非ゼロでは、逆向きに描いた輪郭が穴になります。
- 2 番目の引数で偶奇（`gfx::FillRule::EvenOdd`）を選ぶと、向きを気にせず、重なった所が穴になります。

## トゥイーンで動かす

標準パッケージの `std::tween` で、時間とともに変わる値（トゥイーン）を作れます。`tween::from(始めの値)` から `to`・`by`・`hold`・`yoyo`・`forever` などをつなぎ、`at(t)` で時刻 `t` の値を読みます。名前をつけたトゥイーンを `seq`（順に）・`par`（同時に）・`stagger`（少しずつずらして）で並べたものがタイムラインで、`get(名前, t)` で読みます。どちらも状態を持たない値なので、描く `fn` の中で作って、そのまま使えます。

```yomi
use std::tween
use sketch::gfx
use sketch::frame
use std::color

fn intro() -> tween::Timeline<float> {
    return tween::seq() {
        par() {
            track("x", from(20.0).to(260, 0.8, ease: tween::Ease::OutCubic))
            track("size", from(0.0).to(24, 0.4, ease: tween::Ease::OutBack))
        }
        wait(0.3)
        track("x", from(260.0).to(160, 0.5, ease: tween::Ease::InOutSine))
    }
}

fn draw(t: float) -> list<gfx::Shape> {
    let tl = intro()
    let pulse = tween::from(1.0).to(1.2, 0.3, ease: tween::Ease::InOutSine).yoyo().forever()
    return gfx::scene() {
        clear(color::gray(0.1))
        place(tl.get("x", t), 120, scale: pulse.at(t)) {
            circle(0, 0, tl.get("size", t), fill(color::hsv(3.49, 0.6, 0.95)))
        }
    }
}

label start {
    let mut t = 0.0
    while true {
        let { dt } = @frame::next(draw(t))
        t += dt
    }
}
```

- イージングは `tween::Ease` で選びます（`OutCubic`・`InOutSine`・`OutBack`・`OutBounce`・`CubicBezier(…)`・`Steps(n)` など）。設定ファイルに名前で書くときは、`tween::ease_named("out_back")` で引けます。
- 始めるのを遅らせるには `delay(秒)`、タイムラインの途中に目印を置くには `mark(名前)` を使います。`marks(t0, t1)` は、前のフレームの時刻 `t0` から今の時刻 `t1` までに通った目印を返します（効果音のきっかけなど）。
- 途中から始めるには、`at(t - 始めた時刻)`・`get(名前, t - 始めた時刻)` と書きます。
- 上の例は、描くたびにタイムラインを作り直しています。値は小さいので負担は小さいですが、作るのを 1 回にしたいときは、ラベルの `let` に持って、描く `fn` に渡します。

```yomi
use std::tween
use sketch::gfx
use sketch::frame

fn draw(tl: tween::Timeline<float>, t: float) -> list<gfx::Shape> {
    return gfx::scene() {
        circle(tl.get("x", t), 120, 16)
    }
}

label start {
    let tl = tween::track("x", tween::from(20.0).to(300, 1, ease: tween::Ease::InOutSine).yoyo().forever())
    let mut t = 0.0
    while true {
        let { dt } = @frame::next(draw(tl, t))
        t += dt
    }
}
```
- 終わったかどうかは、トゥイーンは `done(t)`、タイムラインは `finished(t)` で調べます。
- `mirror()` は、タイムラインを再生したあと、終わりから逆に戻します（長さは 2 倍）。`names()` は使っている名前の一覧で、テストで打ち間違いを確かめるのに使えます。
- 点や色も、そのまま動かせます。動かせるのは `Lerp` を実装した型（`float`・`int`・`geom::Vec2`・`color::Color` や、自分で `impl Lerp` を書いた型）です。`int` で動かすと、途中の値は最も近い整数に丸めます（`from(20)` は `int`、`from(20.0)` は `float`）。

```yomi
use std::tween
use std::geom
use std::color
use sketch::gfx

fn marker(t: float) -> gfx::Shape {
    let a = geom::Vec2 { x: 20.0, y: 40.0 }
    let b = geom::Vec2 { x: 300.0, y: 200.0 }
    let p = tween::from(a).to(b, 2.0, ease: tween::Ease::InOutSine).yoyo().forever().at(t)
    let c = tween::from(color::rgb(1, 0.4, 0.2)).to(color::rgb(0.2, 0.6, 1), 2.0).yoyo().forever().at(t)
    return gfx::circle(p.x, p.y, 12, gfx::fill(c))
}
```

決まりの全体は、仕様書の `spec/packages/tween.md` にあります。

## 文字・画像・切り抜きで画面の部品を作る

ボタンや窓のような部品は、文字の大きさを測り、伸ばせる画像を敷き、はみ出す所を切り抜いて作ります。

```yomi
use sketch::gfx

fn panel(title: str, lines: list<str>) -> list<gfx::Shape> {
    let size = gfx::measure(title, 20, font: Some("title"))
    return gfx::scene() {
        image("panel.png", 10, 10, w: Some(300.0), h: Some(200.0), slice: Some(insets(12)))
        text(title, 160.0 - size.w / 2.0, 24, 20, font: Some("title"))
        clip(20, 60, 280, 140) {
            text(lines.join("\n"), 20, 60, 16, max_width: Some(260.0), align: gfx::Align::Start)
        }
    }
}

label start {
    let _shapes = panel("持ち物", ["回復薬 × 3", "古い鍵"])
    end
}
```

- `gfx::text` の `font` はホストが名前で引くフォント、`max_width` は折り返す幅、`align` は行のそろえです。
- `gfx::measure` は、同じ値の `Text` の箱の大きさ（`gfx::Size`）を返します。ホストが測れないとき（窓のないテストなど）は、全角を `size`、半角をその半分とする見積もりです。
- `gfx::image` の `src` は画像の中の切り出す範囲（画素）、`slice` は 9 スライスの縁（`gfx::insets`・`gfx::insets4`）、`tint` は画素に掛ける色、`alpha` は不透明度です。
- `gfx::clip(x, y, w, h) { … }` は、ブロックの図形を範囲の中だけに描きます。リストのスクロールは、中身を `gfx::place` でずらして作れます。

## 流れ（ファイバー）と一緒に使う

`spawn` で始めた流れも、毎フレーム動かせます。ただし、決まりが 1 つあります。

- `@frame::next(shapes)` で待てる流れは、同時に 1 つだけです。描くのは 1 つの流れにまとめます。
- 毎フレーム更新するだけのほかの流れは、`@frame::tick()` で待ちます。描かずに次のフレームまで止まり、`frame::next` と同じ `frame::Tick`（`dt` と入力）を返します。何本の流れが待ってもかまいません。
- 同じフレームでは、どの流れも同じ `dt` を受け取ります。
- Bevy で、2 つの流れが同時に `frame::next` で待つと、その実行は止まり、`YomiFailed` が出ます。

```
use sketch::gfx
use sketch::frame
use std::color

label countdown(secs: float) -> int {
    let mut left = secs
    while left > 0.0 {
        let { dt } = @frame::tick()
        left -= dt
    }
    return 1
}

label start {
    let timer = spawn countdown(3.0)
    let mut x = 0.0
    while !timer.is_done() {
        let { dt } = @frame::next([gfx::circle(x, 120, 10, gfx::fill(color::WHITE))])
        x += 60.0 * dt
    }
}
```

`countdown` は描かずに 3 秒を数え、本流は円を動かしながら描きます。ほかの流れが描きたいもの（位置など）は、値にして描く流れに渡します（`join` の戻り値など）。

## Bevy で描く

`yomi-bevy` のモジュール `yomi_bevy::sketch` は、Bevy のアプリでスケッチを描くプラグインを持ちます。窓つきの例は、`crates/yomi-bevy` で `cargo run --example bouncing --features window` です。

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

- 図形はメッシュに、文字は `Text2d`、画像は `Sprite` にして、キャンバス（`frame::size` の大きさ）に並べます。切り抜きの中は、切り抜きごとのカメラで画像に描きます。
- フォントは `SketchPlugin::default().font("fonts/NotoSansJP-Regular.ttf").fonts([("title", "fonts/Title.ttf")])` のように渡します（`font` が既定、`fonts` が名前で選ぶもの）。読み込みが終わると、`gfx::measure` はそのフォントで測ります。
- マウスとキーは、そのフレームの入力として台本に届きます。
- `flow::wait` は、既定ではフレームの経過時間で数えるので、fps によって最大 1 フレームずつ遅れます。`YomiPlugin` に `.steps_per_second(60)` を付けると、1 秒を 60 回に刻んだステップの回数で数え、fps が変わっても、待ちはいつも同じステップで終わります。`yomi.toml` にも同じ数を書くと（`[time]` の `steps-per-second = 60`）、`yomi run`・`yomi test` も同じ順で待ちを終わらせます。
- 実行中に台本を保存すると、その場で差し替わり、状態（ローカル変数）はそのまま続きます。

Bevy を使わないホストは、`frame::next` の停止点の図形（`yomi_sketch::frame::shapes`）を自分で描き、`frame::Tick` を返して再開します（`yomi_sketch::frame::Tick::idle(dt)` は、入力のない `Tick`）。決まりの全体は、仕様書の `spec/packages/gfx.md`・`frame.md` と `spec/host/10-bevy/11-sketch.md` にあります。
