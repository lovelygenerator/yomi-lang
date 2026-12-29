# パッケージ `gfx`（yomi-sketch）

安定度：`experimental`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

図形の描画の命令を作る。描画はしない。描くのは、描画の命令を受け取ったホストである（[frame.md](frame.md)）。

`yomi-std` の標準パッケージではない。台本では `use sketch::gfx` と書く（[language の 9.3](../language/09-modules/03-use.md)）。色は、標準パッケージ `color` の `color::Color`（[color.md](color.md)）で、色を作るには `use std::color` も書く。`yomi_sketch::register` は、`color` と `geom`（`geom::Rect` を使う。[geom.md](geom.md)）がまだ登録されていなければ、先に登録する。

状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。コマンドはすべて問い合わせ型で、`fn` の中で呼べる（[language の 3.1](../language/03-items/01-functions.md)）。

## 座標と色

- 座標は、描く範囲の左上を原点とし、x は右、y は下に増える。単位は論理ピクセル。 <!-- rule: pkg-gfx.coordinates -->
- **ホストの責務**：半透明の色を混ぜる計算を、sRGB の成分のまま行うか、線形の値に直して行うかは、ホストが決める。不透明な色は、どのホストでも同じ色になる。
- 描く順は、`list` の順である。後の図形が、前の図形の上に描かれる。種類の違う図形（四角形・画像・文字など）の間でも同じで、ホストが種類ごとにまとめて描くときは、重なる図形の順を変えない。 <!-- rule: pkg-gfx.draw-order -->
- **ホストの責務**：角度は、ラジアンである。画面の右を 0 とし、画面で時計回りに増える（y が下に増えるため）。

## 型

```
struct gfx::Stroke { color: color::Color, width: float, cap: gfx::Cap, join: gfx::Join }
struct gfx::Paint { fill: Option<color::Color>, stroke: Option<gfx::Stroke> }
enum gfx::Cap { Butt, Round, Square }
enum gfx::Join { Round, Miter, Bevel }
enum gfx::Shape {
  Clear(color::Color),
  Circle(float, float, float, gfx::Paint),          // 中心の x, y, 半径
  Rect(float, float, float, float, gfx::Paint),     // 左上の x, y, 幅, 高さ
  Line(float, float, float, float, gfx::Stroke),    // 始点の x, y, 終点の x, y, 線
  Text(gfx::Label),                                  // 文字
  Image(gfx::Sprite),                                // 画像
  Group(list<gfx::Shape>, gfx::Transform),           // 図形の列, 変換
  Polygon(list<gfx::Point>, gfx::Paint),             // 頂点（閉じた形）
  Polyline(list<gfx::Point>, gfx::Stroke),          // 点, 線
  Bezier(gfx::Point, gfx::Point, gfx::Point, gfx::Point, gfx::Stroke), // 始点, 制御点 1, 制御点 2, 終点, 線
  Ellipse(float, float, float, float, gfx::Paint),  // 中心の x, y, 横の半径, 縦の半径
  Arc(gfx::Point, float, float, float, gfx::Stroke), // 中心, 半径, 始めの角度, 終わりの角度, 線
  Path(list<gfx::Seg>, gfx::Paint, gfx::FillRule),    // 区切りの列, 塗りと輪郭, 塗りの規則
  Clip(geom::Rect, list<gfx::Shape>),                // 範囲, 図形の列
  Ime(gfx::Point),                                   // IME の候補を出す位置
}
struct gfx::Sprite {
  name: str, x: float, y: float,                    // 画像の名前, 左上の x, y
  w: Option<float>, h: Option<float>,               // 幅, 高さ
  src: Option<geom::Rect>,                          // 画像の中の切り出す範囲（画素）
  slice: Option<gfx::Insets>,                       // 9 スライスの縁（画素）
  tint: color::Color,                               // 画素の色に掛ける色
  alpha: float,                                     // 不透明度
}
struct gfx::Label {
  s: str, x: float, y: float, size: float,          // 文字列, 基準点の x, y, 文字の大きさ
  color: color::Color, anchor: gfx::Anchor,         // 色, 基準
  font: Option<str>,                                // フォントの名前
  max_width: Option<float>,                         // 折り返す幅
  align: gfx::Align,                                // 行のそろえ
  line_height: float,                               // 行の送り（文字の大きさに対する比）
}
struct gfx::Insets { left: float, top: float, right: float, bottom: float }
struct gfx::Size { w: float, h: float }
enum gfx::Align { Start, Center, End }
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

- **ホストの責務**：`Clear` は、描く範囲の全体を、その色で塗る。
- **未指定の塗り**：`fill` と `stroke` がどちらも `None` の `Paint` は、「塗りを指定していない」ことを表す。`gfx::style` の中では、その `style` の塗りに置き換わる（下の「コマンド」）。置き換わらずに残ったものは、白（`rgb(1, 1, 1)`）で塗る（輪郭は描かない）。何も描かない図形は、作れない。 <!-- rule: pkg-gfx.shape.unset-paint -->
- **未指定の線・色**：透明（`rgba(0, 0, 0, 0)`）で太さ 0 の `Stroke`（端は `Butt`、角は `Round`）は「線を指定していない」こと、透明（`rgba(0, 0, 0, 0)`）の `Color` は、文字の色として「色を指定していない」ことを表す（どちらも、そのまま描いても何も見えない値）。`gfx::style` の中では、その `style` の線・色に置き換わる。置き換わらずに残ったものは、線は白・太さ 1、文字は白で描く。 <!-- rule: pkg-gfx.shape.unset-stroke -->
- **ホストの責務**：`Stroke` は、線（線の図形と、輪郭）の描き方。色・太さ・端の形・角の形を持つ。`Paint` の `fill` が `None` なら塗らない。`stroke` が `None` なら輪郭を描かない。
- `Stroke` の `cap` は、閉じていない線の端の形（`Line`・`Polyline`・`Bezier`・`Arc` と、`Path` の閉じていない輪郭に効く）。`Butt` は端の点で切る、`Round` は端の先に半円、`Square` は端の先に太さの半分の四角。`join` は、角の形（`Polyline`・`Polygon`・`Path` に効く）。`Round` は丸、`Miter` は尖り（尖りが太さの半分の 4 倍を超えて伸びる所は切る）、`Bevel` は角をまっすぐ切り落とす。`gfx::pen` は `Butt`・`Round` にする（`gfx::with_cap`・`gfx::with_join` で替える）。`Rect` の輪郭の角は、いつも尖り。`Circle`・`Ellipse` の輪郭は、角も端もない。 <!-- rule: pkg-gfx.shape.stroke-cap -->
- **ホストの責務**：`Rect` の輪郭は、辺の内と外に太さの半分ずつ描く。塗りの後に、輪郭を重ねる。
- `Text` は、文字列を、文字の箱（全体を囲む長方形）の `Anchor` の位置が (x, y) に来るように描く（`TopLeft` は箱の左上、`Center` は中心、`BottomRight` は右下）。`\n` で改行する。文字の大きさは論理ピクセル。`font` は、ホストが名前で引くフォント（`None` はホストの既定のフォント。名前とフォントを結ぶのはホスト）。`max_width` があれば、その幅で折り返す（単語の切れ目で。切れ目のない語がその幅より長ければ、文字の間で）。`align` は、行を箱の中でそろえる向き（`Start` は左、`Center` は中央、`End` は右）。`line_height` は、行の送り（文字の大きさに対する比。`gfx::text` で作ると 1.2）。箱の大きさは `gfx::measure` で測れる（下）。 <!-- rule: pkg-gfx.shape.text -->
- `Image` は、ホストが決める場所の画像を、名前で選んで描く。`src` は、画像の中の描く範囲（画像の左上からの画素。`None` は画像の全体）。幅・高さが `None` なら、描く範囲の元の大きさ（1 画素を 1 論理ピクセル）。`slice` があれば、9 スライスで描く：四隅（縁の幅・高さの矩形）は大きさを変えず、上下の辺は横に、左右の辺は縦に、中央は両方に伸ばす。向かい合う縁の和が、描く幅か高さを超えるときは、四隅を、収まる大きさまで同じ比で縮める。縁の和が、描く範囲より大きいときは、分けずに全体を伸ばす。`tint` は、画素の色に成分ごとに掛ける色（`color::WHITE` は元の色のまま）。`alpha` は、不透明度に掛ける値。画像が読み込めていない・見つからないときは、描かない（台本のエラーにはしない）。 <!-- rule: pkg-gfx.shape.image -->
- `Clip` は、図形の列を、範囲の中だけに描く。範囲は、囲む `Group` の変換をかけた座標で、軸にそろった矩形として扱う（回転を含む変換の中では、範囲の 4 つの角を囲む最小の矩形）。入れ子の `Clip` は、範囲の重なりの中だけに描く。`Clear` は、`Clip` の中でも、描く範囲の全体を塗る。 <!-- rule: pkg-gfx.shape.clip -->
- `Ime` は描かない。`frame::next` に渡す図形の中にあれば、ホストはそのフレームの間 IME を有効にし、候補をその位置の近くに出す（`frame` の章）。位置は、囲む `Group` の変換をかけた座標。複数あれば、深さ優先・並びの順で最初のものを使う。 <!-- rule: pkg-gfx.shape.ime -->
- `Group` は、図形の列を、変換をかけて描く。変換は、拡大・縮小（`scale_x`・`scale_y`。原点が中心）、回転（`rotate`。原点のまわり）、移動（`x`・`y`）の順にかける。`Group` は入れ子にでき、内側の変換を先にかける。輪郭・線の太さも、変換で拡大・縮小する。`Clear` は、変換によらず、描く範囲の全体を塗る。入れ子の深さは、値の入れ子の上限（[language の 4.3](../language/04-types/03-values.md)。64 段）に従う（`Group` 1 つで 2 段）。 <!-- rule: pkg-gfx.shape.group -->
- **ホストの責務**：文字・画像に回転と、縦横で違う拡大・縮小が重なって、ゆがみ（せん断）になるときの描き方は、ホストが決める。
- `Polygon` は、頂点を順に結んで閉じた形。自分と交わる多角形の塗り方は、ホストが決める。輪郭の角は、`Stroke` の `join` の形。 <!-- rule: pkg-gfx.shape.polygon -->
- `Polyline`・`Bezier` は、開いた線。端と角は、`Stroke` の形。`Bezier` は 3 次のベジェ曲線で、ホストは、十分に細かい折れ線にして描く。 <!-- rule: pkg-gfx.shape.polyline-bezier -->
- **ホストの責務**：`Ellipse` は、軸が座標軸にそろった楕円（回すには `Group` を使う）。輪郭は、各半径の内外に太さの半分ずつ描く。
- `Arc` は、円の弧の線。始めの角度から終わりの角度まで描く（終わりが始めより小さければ、逆向きに描く。差が 1 周を超える分は描かない）。 <!-- rule: pkg-gfx.shape.arc -->
- `Path` は、区切りの列で輪郭を描く。区切りは、いまの点から続け、いまの点を自分の最後の点へ進める。`MoveTo` で新しい輪郭を始め、1 つのパスに輪郭をいくつも入れられる（穴など）。`ArcTo` は、いまの点から弧の始めまで直線でつなぎ、弧をたどる（角度の向きと、1 周を超える分を描かないことは `Arc` と同じ。弧の終わりが、いまの点になる）。`Close` は、いまの輪郭を始めの点へ直線で閉じ、いまの点もそこへ戻す（その後に `MoveTo` 以外が続けば、その点から新しい輪郭を始める）。塗りでは、閉じていない輪郭も、始めの点へ閉じたものとして塗る。輪郭の線の角と、閉じていない輪郭の端は、`Stroke` の形。 <!-- rule: pkg-gfx.shape.path -->
- `FillRule` は、輪郭が重なる・交わる所の塗り方。`NonZero`（非ゼロ）は、点のまわりを輪郭が回る数（向きで足し引きする）が 0 でなければ塗る。逆向きに描いた輪郭が穴になる。`EvenOdd`（偶奇）は、点から伸ばした半直線が輪郭と交わる数が奇数なら塗る。重なった所が穴になる（自分と交わる星形は、中心が抜ける）。 <!-- rule: pkg-gfx.shape.fill-rule -->


## コマンド

| コマンド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `gfx::pen` | `color: color::Color`, `width: float` | `gfx::Stroke` | 線（端は `Butt`、角は `Round`） |
| `gfx::with_cap` | `pen: gfx::Stroke`, `cap: gfx::Cap` | `gfx::Stroke` | 端の形だけを替えた線 |
| `gfx::with_join` | `pen: gfx::Stroke`, `join: gfx::Join` | `gfx::Stroke` | 角の形だけを替えた線 |
| `gfx::fill` | `color: color::Color` | `gfx::Paint` | 塗るだけの `Paint`（輪郭なし） |
| `gfx::stroke` | `pen: gfx::Stroke` | `gfx::Paint` | 輪郭だけの `Paint`（塗らない） |
| `gfx::fill_stroke` | `fill: color::Color`, `pen: gfx::Stroke` | `gfx::Paint` | 塗りと輪郭の `Paint` |
| `gfx::clear` | `color: color::Color` | `gfx::Shape` | `Clear` |
| `gfx::circle` | `x: float`, `y: float`, `r: float`, `paint: gfx::Paint = 未指定` | `gfx::Shape` | `Circle` |
| `gfx::rect` | `x: float`, `y: float`, `w: float`, `h: float`, `paint: gfx::Paint = 未指定` | `gfx::Shape` | `Rect` |
| `gfx::line` | `x1: float`, `y1: float`, `x2: float`, `y2: float`, `pen: gfx::Stroke = 未指定の線` | `gfx::Shape` | `Line` |
| `gfx::text` | `s: str`, `x: float`, `y: float`, `size: float`, `color: color::Color = 未指定の色`, `anchor: gfx::Anchor = TopLeft`, `font: Option<str> = None`, `max_width: Option<float> = None`, `align: gfx::Align = Start` | `gfx::Shape` | `Text`（`line_height` は 1.2） |
| `gfx::image` | `name: str`, `x: float`, `y: float`, `w: Option<float> = None`, `h: Option<float> = None`, `src: Option<geom::Rect> = None`, `slice: Option<gfx::Insets> = None`, `tint: color::Color = WHITE`, `alpha: float = 1.0` | `gfx::Shape` | `Image` |
| `gfx::image_sized` | `name: str`, `x: float`, `y: float`, `w: float`, `h: float` | `gfx::Shape` | `Image`（大きさを指定）。`gfx::image(name, x, y, w: Some(w), h: Some(h))` と同じ |
| `gfx::with_image_alpha` | `shape: gfx::Shape`, `a: float` | `gfx::Shape` | `Image` の `alpha` を替えたもの。`Image` でなければ実行時エラー（`gfx.not_image`） |
| `gfx::insets` | `all: float` | `gfx::Insets` | 4 辺が同じ縁 |
| `gfx::insets4` | `left: float`, `top: float`, `right: float`, `bottom: float` | `gfx::Insets` | 縁 |
| `gfx::measure` | `s: str`, `size: float`, `font: Option<str> = None`, `max_width: Option<float> = None`, `line_height: float = 1.2` | `gfx::Size` | 同じ値の `Text` の箱の大きさ（下） |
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
| `gfx::style` | `paint: gfx::Paint = 未指定`, `pen: gfx::Stroke = 未指定の線`, `color: color::Color = 未指定の色`, `shapes: list<gfx::Shape> = []` | `gfx::Shape` | 変換のない `Group`。中の図形（入れ子の `Group` の中も）のうち、塗りが未指定のもの（`Circle`・`Rect`・`Polygon`・`Ellipse`・`Path`）の塗りを `paint` に、線が未指定のもの（`Line`・`Polyline`・`Bezier`・`Arc`）の線を `pen` に、色が未指定の `Text` の色を `color` にする。未指定の引数は置き換えない（外側の `style` に任せる）。内側の `style` が先に置き換えるので、近い `style` が勝つ。`Paint` の中の輪郭の線は変えない（輪郭は `paint` で指定する） |
| `gfx::clip` | `x: float`, `y: float`, `w: float`, `h: float`, `shapes: list<gfx::Shape> = []` | `gfx::Shape` | `Clip` |
| `gfx::ime` | `x: float`, `y: float` | `gfx::Shape` | `Ime` |
| `gfx::scene` | `shapes: list<gfx::Shape> = []` | `list<gfx::Shape>` | `shapes` をそのまま返す（描画の関数を `return gfx::scene() { … }` と書くため） |
| `gfx::polygon` | `paint: gfx::Paint = 未指定`, `points: list<gfx::Point> = []` | `gfx::Shape` | `Polygon`。3 点より少なければ実行時エラー（`gfx.too_few_points`） |
| `gfx::polyline` | `pen: gfx::Stroke = 未指定の線`, `points: list<gfx::Point> = []` | `gfx::Shape` | `Polyline`。2 点より少なければ実行時エラー（`gfx.too_few_points`） |
| `gfx::bezier` | `p0: gfx::Point`, `c1: gfx::Point`, `c2: gfx::Point`, `p1: gfx::Point`, `pen: gfx::Stroke = 未指定の線` | `gfx::Shape` | `Bezier` |
| `gfx::ellipse` | `x: float`, `y: float`, `rx: float`, `ry: float`, `paint: gfx::Paint = 未指定` | `gfx::Shape` | `Ellipse` |
| `gfx::arc` | `center: gfx::Point`, `r: float`, `start: float`, `end: float`, `pen: gfx::Stroke = 未指定の線` | `gfx::Shape` | `Arc` |

- 表の `= 値` は、引数の既定値（[language の 3.1](../language/03-items/01-functions.md)。名前つきの引数で、省いたものの後ろの引数も渡せる）。「未指定」は未指定の塗り（`gfx::Paint { fill: None, stroke: None }`。上の「型」）、「未指定の線」は `gfx::pen(rgba(0, 0, 0, 0), 0.0)`、「未指定の色」は `rgba(0, 0, 0, 0)`。 <!-- rule: pkg-gfx.fn.defaults -->
- 図形・点・区切りの列は、最後の引数である。ブロック引数（[language の 8.1](../language/08-block-args.md)）で書ける（`gfx::translate(160, 100) { … }`・`gfx::polygon() { pt(0, 0); pt(10, 0); pt(5, 8) }`）。集めるブロックの中では、`gfx` の関数を `gfx::` を付けずに書ける。 <!-- rule: pkg-gfx.fn.last-list-arg -->

- `with_image_alpha` の不透明度と、`image` の `alpha` が 0.0〜1.0 の外なら、実行時エラー（`gfx.color_out_of_range`）。 <!-- rule: pkg-gfx.fn.image-alpha -->
- **`gfx::measure`**：ホストが、描くときと同じフォントと配置で測る。ホストが測れないとき（測る仕組みを渡していない・フォントがまだ読み込まれていない・窓のないテストや CLI）は、次の見積もりを返す：1 つの書記素クラスタ（`text::len` と同じ数え方）の幅は、表示幅（`text::width` と同じ数え方）が 2 なら `size`、そうでなければ `size * 0.5`。`\n` で行を分け、`max_width` があれば、各行を `text::wrap` と同じ決まりでこの幅に折り返す（空白の後と、幅の広い文字の前後で折る。行頭に来ない文字（`。`・`、`・`」` など）の前と、行末に来ない文字（`「` など）の後では折らない。行に入らない単語は、文字の間で）。行末の空白は幅に数えない（行頭の空白は数える）。幅は、いちばん広い行の幅。高さは、行の数 × `size * line_height`。空の文字列は `{ w: 0, h: 0 }`。測った値はセーブに入らない。同じフォントなら、同じ値になる。 <!-- rule: pkg-gfx.fn.measure -->
- 座標・大きさは `float` である。`int` は暗黙に変換されないので、`10.0` と書くか、`to_float(n)` で変換する（[language の 4.1](../language/04-types/01-overview.md)）。 <!-- rule: pkg-gfx.fn.float-coordinates -->
- 半径（`Ellipse` の各半径を含む）・幅・高さ・太さ・文字の大きさ・縁・`src` の幅と高さ・`max_width`・`line_height` が負なら、実行時エラー（`gfx.negative_size`）。0 は許す（何も描かれない）。 <!-- rule: pkg-gfx.fn.non-negative -->
- **ホストの責務**：型の値を、コマンドを使わずに台本で直接作ることもできる。そのときは、上の検査は行われない。範囲外の値の描き方は、ホストが決める。

## 使い方

```
use sketch::gfx
use std::color

fn draw(x: float) -> list<gfx::Shape> {
  return gfx::scene() {
    clear(color::rgb255(26, 26, 26))
    circle(x, 120, 20)
    line(0, 160, 320, 160, pen: with_cap(pen(color::hsv(3.5, 0.6, 0.9), 2), gfx::Cap::Round))
    text("スコア", 160, 20, 18, anchor: gfx::Anchor::Top)
    image("icons/star.png", 8, 8, alpha: 0.5)
    image("ui/frame.png", 20, 200, w: Some(280), h: Some(60), slice: Some(insets(8)))
    clip(20, 200, 280, 60) {
      text("長い文章を枠の幅で折り返す", 28, 208, 16, max_width: Some(264))
    }
    place(260, 60, angle: x / 50) {
      rect(-10, -10, 20, 20)
    }
    style(fill(color::hsv(0.7, 0.8, 1))) {
      polygon() { pt(20, 200); pt(60, 200); pt(40, 170) }
      circle(80, 190, 10)
    }
  }
}
```

## エラーコード

コマンドの実行時エラーは、コード（`パッケージ名.エラー名`）と、名前つきの引数を持つ（文面は持たない。表示は、ホストの責務）。VM の実行時エラーとしては、`command_failed`（[language の 13.8](../language/13-diagnostics/08-runtime-codes.md)）で、`VmErrorKind::CommandFailed { code, args }` からコードと引数を取り出せる。位置は VM が付け、状態は変わらない。引数の `command` は、コマンドの名前、`arg` は引数の名前、小数の値は、文字列で渡す。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `gfx.color_out_of_range` | `command`, `arg`, `value` | 不透明度（`with_image_alpha` の `a`・`image` の `alpha`）が 0.0〜1.0 の外 |
| `gfx.negative_size` | `command`, `arg`, `value` | 半径・幅・高さ・太さ・文字の大きさ・縁・`max_width`・`line_height` が負 |
| `gfx.not_image` | `command` | `gfx::with_image_alpha` に `Image` でない図形を渡した |
| `gfx.too_few_points` | `command`, `count` | `gfx::polygon`（3 点）・`gfx::polyline`（2 点）の点が足りない。`count` は渡した点の数 |
| `gfx.path_without_start` | `command` | `gfx::path` の区切りの列が `gfx::move_to` で始まらない |
