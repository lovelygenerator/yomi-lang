# パッケージ `gfx`（yomi-sketch）

図形の描画の命令を作る。描画はしない。描くのは、描画の命令を受け取ったホストである（[frame.md](frame.md)）。

`yomi-std` の標準パッケージではない。台本では `use sketch::gfx` と書く（language/04-labels-modules.md の 4.2）。

状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。コマンドはすべて問い合わせ型で、`fn` の中で呼べる（language/03-statements/ の 3.5）。

## 座標と色

- 座標は、描く範囲の左上を原点とし、x は右、y は下に増える。単位は論理ピクセル。
- 色の成分（赤・緑・青・不透明度）は、0.0〜1.0 の `float`。
- 描く順は、`list` の順である。後の図形が、前の図形の上に描かれる。
- 角度は、ラジアンである。画面の右を 0 とし、画面で時計回りに増える（y が下に増えるため）。

## 型

```
struct gfx::Color { r: float, g: float, b: float, a: float }
struct gfx::Stroke { color: gfx::Color, width: float, cap: gfx::Cap, join: gfx::Join }
struct gfx::Paint { fill: Option<gfx::Color>, stroke: Option<gfx::Stroke> }
enum gfx::Cap { Butt, Round, Square }
enum gfx::Join { Round, Miter, Bevel }
enum gfx::Shape {
  Clear(gfx::Color),
  Circle(float, float, float, gfx::Paint),          // 中心の x, y, 半径
  Rect(float, float, float, float, gfx::Paint),     // 左上の x, y, 幅, 高さ
  Line(float, float, float, float, gfx::Stroke),    // 始点の x, y, 終点の x, y, 線
  Text(str, float, float, float, gfx::Color, gfx::Anchor), // 文字列, 基準点の x, y, 文字の大きさ, 色, 基準
  Image(str, float, float, Option<float>, Option<float>, float), // 画像の名前, 左上の x, y, 幅, 高さ, 不透明度
  Group(list<gfx::Shape>, gfx::Transform),           // 図形の列, 変換
  Polygon(list<gfx::Point>, gfx::Paint),             // 頂点（閉じた形）
  Polyline(list<gfx::Point>, gfx::Stroke),          // 点, 線
  Bezier(gfx::Point, gfx::Point, gfx::Point, gfx::Point, gfx::Stroke), // 始点, 制御点 1, 制御点 2, 終点, 線
  Ellipse(float, float, float, float, gfx::Paint),  // 中心の x, y, 横の半径, 縦の半径
  Arc(gfx::Point, float, float, float, gfx::Stroke), // 中心, 半径, 始めの角度, 終わりの角度, 線
  Path(list<gfx::Seg>, gfx::Paint, gfx::FillRule),    // 区切りの列, 塗りと輪郭, 塗りの規則
}
enum gfx::Seg {
  MoveTo(gfx::Point),                       // 新しい輪郭を始める
  LineTo(gfx::Point),                       // 直線
  QuadTo(gfx::Point, gfx::Point),            // 2 次のベジェ曲線（制御点, 終点）
  CubicTo(gfx::Point, gfx::Point, gfx::Point), // 3 次のベジェ曲線（制御点 1, 制御点 2, 終点）
  ArcTo(gfx::Point, float, float, float),   // 円弧（中心, 半径, 始めの角度, 終わりの角度）
  Close,                                   // 輪郭を始めの点へ直線で閉じる
}
enum gfx::FillRule { NonZero, EvenOdd }
struct gfx::Point { x: float, y: float }
struct gfx::Transform { x: float, y: float, rotate: float, scale_x: float, scale_y: float }
enum gfx::Anchor { TopLeft, Top, TopRight, Left, Center, Right, BottomLeft, Bottom, BottomRight }
```

- `Clear` は、描く範囲の全体を、その色で塗る。
- **未指定の塗り**：`fill` と `stroke` がどちらも `None` の `Paint` は、「塗りを指定していない」ことを表す。`gfx::style` の中では、その `style` の塗りに置き換わる（下の「コマンド」）。置き換わらずに残ったものは、白（`rgb(1, 1, 1)`）で塗る（輪郭は描かない）。何も描かない図形は、作れない。
- **未指定の線・色**：透明（`rgba(0, 0, 0, 0)`）で太さ 0 の `Stroke`（端は `Butt`、角は `Round`）は「線を指定していない」こと、透明（`rgba(0, 0, 0, 0)`）の `Color` は、文字の色として「色を指定していない」ことを表す（どちらも、そのまま描いても何も見えない値）。`gfx::style` の中では、その `style` の線・色に置き換わる。置き換わらずに残ったものは、線は白・太さ 1、文字は白で描く。
- `Stroke` は、線（線の図形と、輪郭）の描き方。色・太さ・端の形・角の形を持つ。`Paint` の `fill` が `None` なら塗らない。`stroke` が `None` なら輪郭を描かない。
- `Stroke` の `cap` は、閉じていない線の端の形（`Line`・`Polyline`・`Bezier`・`Arc` と、`Path` の閉じていない輪郭に効く）。`Butt` は端の点で切る、`Round` は端の先に半円、`Square` は端の先に太さの半分の四角。`join` は、角の形（`Polyline`・`Polygon`・`Path` に効く）。`Round` は丸、`Miter` は尖り（尖りが太さの半分の 4 倍を超えて伸びる所は切る）、`Bevel` は角をまっすぐ切り落とす。`gfx::pen` は `Butt`・`Round` にする（`gfx::with_cap`・`gfx::with_join` で替える）。`Rect` の輪郭の角は、いつも尖り。`Circle`・`Ellipse` の輪郭は、角も端もない。
- `Text` は、文字列を、文字の箱（全体を囲む長方形）の `Anchor` の位置が (x, y) に来るように描く（`TopLeft` は箱の左上、`Center` は中心、`BottomRight` は右下）。`\n` で改行する。文字の大きさは論理ピクセル。フォントは、ホストが決める（台本からは選ばない）。文字の幅を台本から測る方法はない。
- `Group` は、図形の列を、変換をかけて描く。変換は、拡大・縮小（`scale_x`・`scale_y`。原点が中心）、回転（`rotate`。原点のまわり）、移動（`x`・`y`）の順にかける。`Group` は入れ子にでき、内側の変換を先にかける。輪郭・線の太さも、変換で拡大・縮小する。`Clear` は、変換によらず、描く範囲の全体を塗る。入れ子の深さは、値の入れ子の上限（language/03-statements/ の 3.1。64 段）に従う（`Group` 1 つで 2 段）。
- 文字・画像に回転と、縦横で違う拡大・縮小が重なって、ゆがみ（せん断）になるときの描き方は、ホストが決める。
- `Polygon` は、頂点を順に結んで閉じた形。自分と交わる多角形の塗り方は、ホストが決める。輪郭の角は、`Stroke` の `join` の形。
- `Polyline`・`Bezier` は、開いた線。端と角は、`Stroke` の形。`Bezier` は 3 次のベジェ曲線で、ホストは、十分に細かい折れ線にして描く。
- `Ellipse` は、軸が座標軸にそろった楕円（回すには `Group` を使う）。輪郭は、各半径の内外に太さの半分ずつ描く。
- `Arc` は、円の弧の線。始めの角度から終わりの角度まで描く（終わりが始めより小さければ、逆向きに描く。差が 1 周を超える分は描かない）。
- `Path` は、区切りの列で輪郭を描く。区切りは、いまの点から続け、いまの点を自分の最後の点へ進める。`MoveTo` で新しい輪郭を始め、1 つのパスに輪郭をいくつも入れられる（穴など）。`ArcTo` は、いまの点から弧の始めまで直線でつなぎ、弧をたどる（角度の向きと、1 周を超える分を描かないことは `Arc` と同じ。弧の終わりが、いまの点になる）。`Close` は、いまの輪郭を始めの点へ直線で閉じ、いまの点もそこへ戻す（その後に `MoveTo` 以外が続けば、その点から新しい輪郭を始める）。塗りでは、閉じていない輪郭も、始めの点へ閉じたものとして塗る。輪郭の線の角と、閉じていない輪郭の端は、`Stroke` の形。
- `FillRule` は、輪郭が重なる・交わる所の塗り方。`NonZero`（非ゼロ）は、点のまわりを輪郭が回る数（向きで足し引きする）が 0 でなければ塗る。逆向きに描いた輪郭が穴になる。`EvenOdd`（偶奇）は、点から伸ばした半直線が輪郭と交わる数が奇数なら塗る。重なった所が穴になる（自分と交わる星形は、中心が抜ける）。
- `Image` は、ホストが決める場所の画像を、名前で選んで描く。幅・高さが `None` なら、元の大きさ（1 画素を 1 論理ピクセル）。画像が読み込めていない・見つからないときは、描かない（台本のエラーにはしない）。

## コマンド

| コマンド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `gfx::rgb` | `r: float`, `g: float`, `b: float` | `gfx::Color` | 不透明度 1.0 の色 |
| `gfx::rgba` | `r: float`, `g: float`, `b: float`, `a: float` | `gfx::Color` | 色 |
| `gfx::rgb255` | `r: int`, `g: int`, `b: int` | `gfx::Color` | 0〜255 の整数から、不透明度 1.0 の色（各成分を 255 で割る） |
| `gfx::rgba255` | `r: int`, `g: int`, `b: int`, `a: int` | `gfx::Color` | 0〜255 の整数から、色 |
| `gfx::hex` | `code: str` | `gfx::Color` | `#RRGGBB` または `#RRGGBBAA`（16 進。大文字・小文字を問わない）から、色 |
| `gfx::hsv` | `h: float`, `s: float`, `v: float` | `gfx::Color` | 色相（度）・彩度・明度から、不透明度 1.0 の色。`h` は 360 で割った余り（0 以上 360 未満）にしてから使う |
| `gfx::gray` | `v: float` | `gfx::Color` | 灰色（`rgb(v, v, v)`） |
| `gfx::with_alpha` | `color: gfx::Color`, `a: float` | `gfx::Color` | 不透明度だけを替えた色 |
| `gfx::lerp_color` | `from: gfx::Color`, `to: gfx::Color`, `t: float` | `gfx::Color` | 2 つの色の、成分ごとの線形補間（`t` は 0.0〜1.0） |
| `gfx::to_rgba255` | `color: gfx::Color` | `list<int>` | 色を、0〜255 の整数 4 つ（赤・緑・青・不透明度）にする。各成分は、255 倍して四捨五入する（半分は 0 から遠いほうへ） |
| `gfx::to_hex` | `color: gfx::Color` | `str` | 色を、`#rrggbbaa`（小文字）にする。丸め方は `to_rgba255` と同じ |
| `gfx::pen` | `color: gfx::Color`, `width: float` | `gfx::Stroke` | 線（端は `Butt`、角は `Round`） |
| `gfx::with_cap` | `pen: gfx::Stroke`, `cap: gfx::Cap` | `gfx::Stroke` | 端の形だけを替えた線 |
| `gfx::with_join` | `pen: gfx::Stroke`, `join: gfx::Join` | `gfx::Stroke` | 角の形だけを替えた線 |
| `gfx::fill` | `color: gfx::Color` | `gfx::Paint` | 塗るだけの `Paint`（輪郭なし） |
| `gfx::stroke` | `pen: gfx::Stroke` | `gfx::Paint` | 輪郭だけの `Paint`（塗らない） |
| `gfx::fill_stroke` | `fill: gfx::Color`, `pen: gfx::Stroke` | `gfx::Paint` | 塗りと輪郭の `Paint` |
| `gfx::clear` | `color: gfx::Color` | `gfx::Shape` | `Clear` |
| `gfx::circle` | `x: float`, `y: float`, `r: float`, `paint: gfx::Paint = 未指定` | `gfx::Shape` | `Circle` |
| `gfx::rect` | `x: float`, `y: float`, `w: float`, `h: float`, `paint: gfx::Paint = 未指定` | `gfx::Shape` | `Rect` |
| `gfx::line` | `x1: float`, `y1: float`, `x2: float`, `y2: float`, `pen: gfx::Stroke = 未指定の線` | `gfx::Shape` | `Line` |
| `gfx::text` | `s: str`, `x: float`, `y: float`, `size: float`, `color: gfx::Color = 未指定の色`, `anchor: gfx::Anchor = TopLeft` | `gfx::Shape` | `Text` |
| `gfx::image` | `name: str`, `x: float`, `y: float` | `gfx::Shape` | `Image`（元の大きさ・不透明度 1.0） |
| `gfx::image_sized` | `name: str`, `x: float`, `y: float`, `w: float`, `h: float` | `gfx::Shape` | `Image`（大きさを指定・不透明度 1.0） |
| `gfx::with_image_alpha` | `shape: gfx::Shape`, `a: float` | `gfx::Shape` | `Image` の不透明度を替えたもの。`Image` でなければ実行時エラー（`gfx.not_image`） |
| `gfx::move_to` | `p: gfx::Point` | `gfx::Seg` | `MoveTo` |
| `gfx::line_to` | `p: gfx::Point` | `gfx::Seg` | `LineTo` |
| `gfx::quad_to` | `c: gfx::Point`, `p: gfx::Point` | `gfx::Seg` | `QuadTo` |
| `gfx::cubic_to` | `c1: gfx::Point`, `c2: gfx::Point`, `p: gfx::Point` | `gfx::Seg` | `CubicTo` |
| `gfx::arc_to` | `center: gfx::Point`, `r: float`, `start: float`, `end: float` | `gfx::Seg` | `ArcTo` |
| `gfx::close` | なし | `gfx::Seg` | `Close` |
| `gfx::path` | `paint: gfx::Paint = 未指定`, `rule: gfx::FillRule = NonZero`, `segs: list<gfx::Seg> = []` | `gfx::Shape` | `Path`。空でない列が `MoveTo` で始まらなければ実行時エラー（`gfx.path_without_start`） |
| `gfx::pt` | `x: float`, `y: float` | `gfx::Point` | 点 |
| `gfx::transform` | `x: float`, `y: float`, `rotate: float`, `scale_x: float`, `scale_y: float` | `gfx::Transform` | 変換 |
| `gfx::group` | `t: gfx::Transform`, `shapes: list<gfx::Shape> = []` | `gfx::Shape` | `Group` |
| `gfx::translate` | `x: float`, `y: float`, `shapes: list<gfx::Shape> = []` | `gfx::Shape` | 移動だけの `Group` |
| `gfx::rotate` | `angle: float`, `shapes: list<gfx::Shape> = []` | `gfx::Shape` | 原点のまわりの回転だけの `Group` |
| `gfx::scale` | `sx: float`, `sy: float`, `shapes: list<gfx::Shape> = []` | `gfx::Shape` | 原点を中心にした拡大・縮小だけの `Group` |
| `gfx::place` | `x: float = 0.0`, `y: float = 0.0`, `angle: float = 0.0`, `scale: float = 1.0`, `shapes: list<gfx::Shape> = []` | `gfx::Shape` | 拡大・縮小（縦横とも `scale`）・回転・移動の `Group`（`transform(x, y, angle, scale, scale)`）。`scale` が負なら実行時エラー（`gfx.negative_size`） |
| `gfx::style` | `paint: gfx::Paint = 未指定`, `pen: gfx::Stroke = 未指定の線`, `color: gfx::Color = 未指定の色`, `shapes: list<gfx::Shape> = []` | `gfx::Shape` | 変換のない `Group`。中の図形（入れ子の `Group` の中も）のうち、塗りが未指定のもの（`Circle`・`Rect`・`Polygon`・`Ellipse`・`Path`）の塗りを `paint` に、線が未指定のもの（`Line`・`Polyline`・`Bezier`・`Arc`）の線を `pen` に、色が未指定の `Text` の色を `color` にする。未指定の引数は置き換えない（外側の `style` に任せる）。内側の `style` が先に置き換えるので、近い `style` が勝つ。`Paint` の中の輪郭の線は変えない（輪郭は `paint` で指定する） |
| `gfx::scene` | `shapes: list<gfx::Shape> = []` | `list<gfx::Shape>` | `shapes` をそのまま返す（描画の関数を `return gfx::scene() { … }` と書くため） |
| `gfx::polygon` | `paint: gfx::Paint = 未指定`, `points: list<gfx::Point> = []` | `gfx::Shape` | `Polygon`。3 点より少なければ実行時エラー（`gfx.too_few_points`） |
| `gfx::polyline` | `pen: gfx::Stroke = 未指定の線`, `points: list<gfx::Point> = []` | `gfx::Shape` | `Polyline`。2 点より少なければ実行時エラー（`gfx.too_few_points`） |
| `gfx::bezier` | `p0: gfx::Point`, `c1: gfx::Point`, `c2: gfx::Point`, `p1: gfx::Point`, `pen: gfx::Stroke = 未指定の線` | `gfx::Shape` | `Bezier` |
| `gfx::ellipse` | `x: float`, `y: float`, `rx: float`, `ry: float`, `paint: gfx::Paint = 未指定` | `gfx::Shape` | `Ellipse` |
| `gfx::arc` | `center: gfx::Point`, `r: float`, `start: float`, `end: float`, `pen: gfx::Stroke = 未指定の線` | `gfx::Shape` | `Arc` |

- 表の `= 値` は、引数の既定値（language/03-statements/ の 3.5。名前つきの引数で、省いたものの後ろの引数も渡せる）。「未指定」は未指定の塗り（`gfx::Paint { fill: None, stroke: None }`。上の「型」）、「未指定の線」は `gfx::pen(rgba(0, 0, 0, 0), 0.0)`、「未指定の色」は `rgba(0, 0, 0, 0)`。
- 図形・点・区切りの列は、最後の引数である。ブロック引数（language/03-statements/ の 3.11）で書ける（`gfx::translate(160, 100) { … }`・`gfx::polygon() { pt(0, 0); pt(10, 0); pt(5, 8) }`）。集めるブロックの中では、`gfx` の関数を `gfx.` を付けずに書ける。

- 色の成分（`float` は 0.0〜1.0、`rgb255`・`rgba255` は 0〜255）、`hsv` の `s`・`v`、`lerp_color` の `t` が範囲の外なら、実行時エラー（`gfx.color_out_of_range`）。
- `hex` の文字列が `#` で始まらない・長さが違う・16 進でない文字を含むなら、実行時エラー（`gfx.invalid_hex`）。
- 座標・大きさは `float` である。`int` は暗黙に変換されないので、`10.0` と書くか、`to_float(n)` で変換する（language/03-statements/ の 3.1）。
- 半径（`Ellipse` の各半径を含む）・幅・高さ・太さ・文字の大きさが負なら、実行時エラー（`gfx.negative_size`）。0 は許す（何も描かれない）。
- 型の値を、コマンドを使わずに台本で直接作ることもできる。そのときは、上の検査は行われない。範囲外の値の描き方は、ホストが決める。`to_rgba255`・`to_hex` は、0.0〜1.0 の外の成分を、0.0〜1.0 に収めてから変換する。

## 使い方

```
use sketch::gfx

fn draw(x: float) -> list<gfx::Shape> {
  return gfx::scene() {
    clear(rgb255(26, 26, 26))
    circle(x, 120, 20)
    line(0, 160, 320, 160, pen: with_cap(pen(hsv(200, 0.6, 0.9), 2), gfx::Cap::Round))
    text("スコア", 160, 20, 18, anchor: gfx::Anchor::Top)
    with_image_alpha(image("icons/star.png", 8, 8), 0.5)
    place(260, 60, angle: x / 50) {
      rect(-10, -10, 20, 20)
    }
    style(fill(hsv(40, 0.8, 1))) {
      polygon() { pt(20, 200); pt(60, 200); pt(40, 170) }
      circle(80, 190, 10)
    }
  }
}
```

## エラーコード

コマンドの実行時エラーは、コード（`パッケージ名.エラー名`）と、名前つきの引数を持つ（文面は持たない。表示は、ホストの責務）。VM の実行時エラーとしては、`command_failed`（language/06-diagnostics/ の 6.6）で、`VmErrorKind::CommandFailed { code, args }` からコードと引数を取り出せる。位置は VM が付け、状態は変わらない。引数の `command` は、コマンドの名前、`arg` は引数の名前、小数の値は、文字列で渡す。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `gfx.color_out_of_range` | `command`, `arg`, `value` | 色の成分が 0.0〜1.0 の外 |
| `gfx.negative_size` | `command`, `arg`, `value` | 半径・幅・高さ・太さが負 |
| `gfx.invalid_hex` | `code` | `gfx::hex` の文字列の形が違う |
| `gfx.not_image` | `command` | `gfx::with_image_alpha` に `Image` でない図形を渡した |
| `gfx.too_few_points` | `command`, `count` | `gfx::polygon`（3 点）・`gfx::polyline`（2 点）の点が足りない。`count` は渡した点の数 |
| `gfx.path_without_start` | `command` | `gfx::path` の区切りの列が `gfx::move_to` で始まらない |
