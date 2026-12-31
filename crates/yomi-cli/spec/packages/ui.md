# パッケージ `ui`（yomi-ui）

安定度：`experimental`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

HUD や画面（セーブ・設定・マップなど）を、部品の木で組む。木を見せて、押す・変えるまで止まる（`ui::show`）か、毎フレーム見せる（`ui::frame`）か、止まらずに重ねる（`ui::overlay`）。配置・図形・操作の計算は `yomi-ui` がホストの中で行い、描くのと、文字・画像の大きさを答えるのは、ホストである。

`yomi-std` の標準パッケージではない。台本では `use ui` と書く（[language の 9.3](../language/09-modules/03-use.md)）。`yomi_ui::register` は、`color`・`geom`・`time`（[color.md](color.md)・[geom.md](geom.md)・[time.md](time.md)）と `gfx`（[gfx.md](gfx.md)）、feature `frame` なら `frame`（[frame.md](frame.md)）がまだ登録されていなければ、先に登録する。標準パッケージや `yomi-sketch` もまとめて登録するホストは、それらを先に登録する。

## 例

```
use ui

fn save_screen(names: list<str>, page: int) -> ui::Node {
  return ui::column(gap: 12) {
    text("セーブ", size: 32)
    panel(gap: 8) {
      for (i, name) in names.iter().enumerate() {
        button("slot${i}", name).width(400)
      }
    }.grow(1)
    row(gap: 8) {
      button("prev", "前へ").enabled(page > 0)
      text("${page + 1} ページ")
      spacer()
      button("close", "閉じる")
    }
  }.padding(32)
}

label start {
  let mut page = 0
  ui::overlay("hud", ui::gauge(72, 100).size(240, 16).anchor(ui::Anchor::TopLeft).margin(16))
  loop {
    match @ui::show(save_screen(["森の入口", "空き"], page)) {
      ui::Event::Pressed(id) => {
        if id == "close" { break }
        if id == "prev" { page -= 1 }
      }
      ui::Event::Dismissed => { break }
      _ => {}
    }
  }
  ui::remove("hud")
}
```

- 木は、ただの値である。`fn` で組み立てて返せる。状態（いまのページ・選んでいる項目など）は台本の変数に持ち、変わるたびに木を作り直して見せる。 <!-- rule: pkg-ui.tree.value -->
- **持たないもの**：部品は、押したときに動く関数を持たない。何が押されたかは、`ui::show` の戻り値の `id` で分かる。関数の値を含まないので、見せている間もセーブできる。
- 子の列は最後の引数なので、ブロック引数（[language の 8.1](../language/08-block-args.md)）で書ける。ブロックの中では、`ui` の関数を `ui::` を付けずに書ける。 <!-- rule: pkg-ui.tree.block-args -->
- 部品を変える関数（`padding`・`anchor` など）は、第 1 引数が部品で、メソッドの形（`node.padding(8)`）で書ける。元の部品は変えず、変えた部品を返す。 <!-- rule: pkg-ui.tree.modifiers -->

## 型

```
struct ui::Node {
  kind: ui::Kind, children: list<ui::Node>,          // 部品の種類, 子
  id: Option<str>,                                   // 出来事に入る名前
  gap: float, align: Option<ui::Align>,              // 子の間, 子のそろえ
  anchor: Option<ui::Anchor>, offset: gfx::Point,    // 置く点, ずらす量
  margin: gfx::Insets, padding: Option<gfx::Insets>, // 外側の余白, 内側の余白
  width: Option<float>, height: Option<float>,
  min_width: Option<float>, min_height: Option<float>,
  max_width: Option<float>, max_height: Option<float>,
  grow: float, enabled: bool, focus_order: int,
  action: Option<str>, style: Option<str>,
  selected: bool, tooltip: Option<str>,
}
enum ui::Kind {
  Row, Column, Grid(int), Stack, Panel, Scroll, Spacer,
  Text(str, float, color::Color, ui::Align),         // 文字, 大きさ, 色, 行のそろえ
  Image(str, Option<geom::Rect>, Option<gfx::Insets>, color::Color, float), // 名前, 切り出す範囲, 9 スライスの縁, 掛ける色, 不透明度
  Gauge(float, float),                               // 値, 最大
  Button, Check(bool, str),                          // （Check）入りか, 文字
  Slider(float, float, float, float, bool),          // 値, 最小, 最大, 刻み, 引いている間も返すか
  Area,
  Picker(list<str>, int),                            // 選択肢, 選んでいる番号
  Dialog,
  Popover(str),                                      // そばに置く部品の id
  Radio(list<str>, int, int),                        // 選択肢, 選んでいる番号, 列の数
  Tabs(list<str>, int), Dropdown(list<str>, int),    // 選択肢, 選んでいる番号
  Palette(list<(str, str)>, int, int),               // 画像の名前と説明, 選んでいる番号, 列の数
  TextInput(str, str), TextArea(str, str, int),      // 文字, 空のときの文字, （TextArea）行の数
  Calendar(time::Date, Option<time::Date>, bool, list<str>), // 月, 選んでいる日, 月曜始まりか, 曜日の名前
  DatePicker(time::Date, bool, list<str>),           // 日付, 月曜始まりか, 曜日の名前
  ColorPicker(color::Color, list<color::Color>),     // 色, よく使う色
  Canvas(list<gfx::Shape>, list<str>),               // 図形, 受け取るキー
  Pan(float, float, float),                          // 倍率, 最小, 最大
  Graph(ui::Dir, float),                             // 段の進む向き, 段の間
  Link(str, str, str, bool, bool),                   // 始まりと終わりの id, 文字, 矢じりがあるか, 破線か
}
enum ui::Event {
  Pressed(str),                                      // 押した button・area、Enter を押した text_input の id
  Changed(str, float),                               // 変えた check（0 か 1）・slider・pan（倍率）・picker・radio・tabs・dropdown・palette（番号）の id と値
  Edited(str, str),                                  // 変えた text_input・text_area の id と、変わった後の文字
  Dated(str, time::Date),                            // 選んだ calendar・date_picker の id と日付
  Colored(str, color::Color),                        // 選んだ color_picker の id と色
  Touched(str, ui::Touch, gfx::Point),               // canvas の id と、したこと、位置
  Key(str, str),                                     // canvas の id と、押したキーの名前
  Dismissed,                                         // 戻る。popover の外を押す
}
struct ui::Tick {                                    // feature frame
  dt: float, input: frame::Input, events: list<ui::Event>, // 秒数, 残りの入力, 部品の出来事
}
enum ui::Dir { Right, Left, Down, Up }                // 右へ, 左へ, 下へ, 上へ
enum ui::Touch { Down, Move, Up }                    // 押した, 引いた, 放した
enum ui::Anchor { TopLeft, Top, TopRight, Left, Center, Right, BottomLeft, Bottom, BottomRight }
enum ui::Align { Start, Center, End, Stretch }       // 左か上, 中央, 右か下, いっぱい
```

- **補足**：台本では、`Node` を直接作らず、上の関数で作る。
- `Align` の `Stretch` は、文字の行のそろえでは `Start` と同じ。 <!-- rule: pkg-ui.types.align-stretch -->

## 部品を作る

| コマンド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `ui::row` | `gap: float = 0.0`, `children: list<ui::Node> = []` | `ui::Node` | 子を左から右へ並べる。`gap` は子の間の幅 |
| `ui::column` | `gap: float = 0.0`, `children: list<ui::Node> = []` | `ui::Node` | 子を上から下へ並べる |
| `ui::grid` | `cols: int`, `gap: float = 0.0`, `children: list<ui::Node> = []` | `ui::Node` | 子を、同じ幅の `cols` 列に、左上から並べる。`gap` は縦と横の間 |
| `ui::stack` | `children: list<ui::Node> = []` | `ui::Node` | 子を同じ場所に重ねる。後の子が上 |
| `ui::dialog` | `children: list<ui::Node> = []` | `ui::Node` | 子を、画面全体の手前の中央に置く（確かめの窓など）。後ろは暗くなり、操作に答えない |
| `ui::popover` | `anchor: str`, `gap: float = 0.0`, `children: list<ui::Node> = []` | `ui::Node` | 背景のある `column` を、`id` が `anchor` の部品のそばに、ほかの部品の手前に置く。外を押すか戻ると、`Dismissed` を返す |
| `ui::panel` | `gap: float = 0.0`, `children: list<ui::Node> = []` | `ui::Node` | 背景のある `column`。下にある部品への操作をさえぎる |
| `ui::scroll` | `id: str`, `gap: float = 0.0`, `children: list<ui::Node> = []` | `ui::Node` | 縦に送れる `column`。収まらない子は切り取る |
| `ui::pan` | `id: str`, `zoom: float = 1.0`, `min: float = 1.0`, `max: float = 1.0`, `children: list<ui::Node> = []` | `ui::Node` | 縦と横に動かして見る `stack`。収まらない子は切り取る（広い地図や図など）。中身を `zoom` 倍で見せる。`min` が `max` より小さければ、その間でホイールが倍率を変える |
| `ui::spacer` | なし | `ui::Node` | 何も描かず、余った長さを取る（`grow` が 1） |
| `ui::text` | `s: str`, `size: float = 0.0`, `color: color::Color = 未指定の色`, `align: ui::Align = Start` | `ui::Node` | 文字。幅に収まらなければ折り返す。`size` が 0 なら、見た目の大きさ。色が未指定なら、見た目の色。`align` は行のそろえ |
| `ui::title` | `s: str` | `ui::Node` | 見出し。見た目の名前が `title` の `text` |
| `ui::image` | `name: str`, `src: Option<geom::Rect> = None`, `slice: Option<gfx::Insets> = None`, `tint: color::Color = WHITE`, `alpha: float = 1.0` | `ui::Node` | 画像。引数の意味は `gfx::Sprite`（[gfx.md](gfx.md#型)）と同じ。幅と高さの片方だけを指定すると、もう片方は元の比で決まる |
| `ui::gauge` | `value: float`, `max: float = 1.0` | `ui::Node` | 値の割合だけ塗った横の棒。範囲の外の値は、端までにして描く |
| `ui::button` | `id: str`, `caption: str = ""`, `icon: str = ""`, `children: list<ui::Node> = []` | `ui::Node` | 押せる部品。`caption`（空でなければ）と子を、上から下へ中央に並べる。`icon`（画像の名前。空でなければ）は、`caption` の左に 24×24 で置く |
| `ui::icon_button` | `id: str`, `icon: str`, `name: str` | `ui::Node` | 画像だけのボタン。`name` は、そばに出す説明（`tooltip`）になる |
| `ui::check` | `id: str`, `on: bool`, `caption: str = ""` | `ui::Node` | 入り切りの四角。`caption` を右に添えると、文字を押しても変わる |
| `ui::radio` | `id: str`, `options: list<str>`, `index: int`, `cols: int = 1` | `ui::Node` | 選択肢を丸の印つきで `cols` 列に並べ、1 つを選ぶ |
| `ui::tabs` | `id: str`, `options: list<str>`, `index: int` | `ui::Node` | 選択肢を横に並べ、1 つを選ぶ（画面の切り替えなど） |
| `ui::dropdown` | `id: str`, `options: list<str>`, `index: int` | `ui::Node` | 押すと選択肢の一覧が開き、1 つを選ぶと閉じる |
| `ui::palette` | `id: str`, `tools: list<(str, str)>`, `index: int`, `cols: int = 1` | `ui::Node` | 画像のボタンを `cols` 列に並べ、1 つを選ぶ（道具の切り替えなど）。`tools` は、画像の名前と、説明の組 |
| `ui::slider` | `id: str`, `value: float`, `min: float = 0.0`, `max: float = 1.0`, `step: float = 0.0`, `live: bool = false` | `ui::Node` | つまみ。`step` が 0 なら、刻みなし。`live` なら、引いている間も値を返す |
| `ui::text_input` | `id: str`, `value: str`, `placeholder: str = ""` | `ui::Node` | 1 行の文字の入力。`placeholder` は、空のときに薄く出す文字 |
| `ui::text_area` | `id: str`, `value: str`, `placeholder: str = ""`, `rows: int = 4` | `ui::Node` | 複数行の文字の入力。高さは `rows` 行。長い行は折り返さず、横に送る |
| `ui::calendar` | `id: str`, `month: time::Date`, `selected: Option<time::Date> = None`, `monday_first: bool = false`, `weekdays: list<str> = ["日", "月", "火", "水", "木", "金", "土"]` | `ui::Node` | `month` の月の暦から、日付を 1 つ選ぶ。前後の月へは、暦の中のボタンで動く。`weekdays` は、日曜から土曜の名前 |
| `ui::date_picker` | `id: str`, `value: time::Date`, `monday_first: bool = false`, `weekdays: list<str> = ["日", "月", "火", "水", "木", "金", "土"]` | `ui::Node` | 日付のボタン。押すと暦が開き、日付を選ぶと閉じる |
| `ui::color_picker` | `id: str`, `value: color::Color`, `swatches: list<color::Color> = []` | `ui::Node` | 色のボタン。押すと、彩度と明るさの面・色相のつまみ・`swatches`（よく使う色）が開く |
| `ui::picker` | `id: str`, `options: list<str>`, `index: int` | `ui::Node` | 選択肢の 1 つを、左右の矢印で切り替える（端で一周する）。`index` は選んでいる番号。幅は、いちばん長い選択肢に合わせる |
| `ui::area` | `id: str` | `ui::Node` | 押せる範囲。何も描かない（マップの場所など）。大きさは `size` などで決める |
| `ui::canvas` | `id: str`, `shapes: list<gfx::Shape> = []`, `keys: list<str> = []` | `ui::Node` | 台本が描いた図形。原点は部品の左上で、部品の外は切り取る。`id` が空でなければ、押した・引いた位置と、`keys` に書いたキー（名前は `frame::Input` と同じ）を返す。大きさは `size` などで決める |
| `ui::graph` | `dir: ui::Dir = Right`, `gap: float = 24.0`, `rank_gap: float = 48.0`, `children: list<ui::Node> = []` | `ui::Node` | 子を `link` の線でつなぎ、線の向きに段を分けて並べる。`dir` は段の進む向き、`gap` は同じ段の子の間、`rank_gap` は段の間 |
| `ui::link` | `from: str`, `to: str`, `text: str = ""`, `arrow: bool = true`, `dashed: bool = false` | `ui::Node` | `graph` の子の間の線。`from` と `to` は子の `id`。`text` は線に添える文字、`arrow` は `to` の側に矢じりを付けるか、`dashed` は破線か |
| `ui::beside` | `a: ui::Node`, `b: ui::Node` | `ui::Node` | `a` の右に `b`（`row`）。中置で呼べる（`a beside b`） |
| `ui::above` | `a: ui::Node`, `b: ui::Node` | `ui::Node` | `a` の下に `b`（`column`）。中置で呼べる |
| `ui::over` | `a: ui::Node`, `b: ui::Node` | `ui::Node` | `b` の上に `a` を重ねる（`stack`）。中置で呼べる |

- **`dialog`** は、木のどこに書いてもよい。書いた場所には場所を取らず、画面と同じ大きさで、木のほかの部品の手前に描く。木に 2 つ以上あれば、後に書いたものだけが操作に答える。窓の背景は付かないので、ふつうは `panel` を中に置く。閉じるには、`dialog` のない木を見せる。 <!-- rule: pkg-ui.part.dialog -->
- **`popover`** も、書いた場所には場所を取らない。`anchor` の部品の下（収まらなければ上、どちらにも収まらなければ、部品に重ねて画面の中）に出る。出ている間、後ろの部品は操作に答えない。閉じるには、`popover` のない木を見せる。 <!-- rule: pkg-ui.part.popover -->
- `dropdown`・`date_picker`・`color_picker` の一覧や暦の開け閉めと、暦で見ている月は、台本には見えない。開いている間に後ろを押すか戻ると、出来事を返さずに閉じる。 <!-- rule: pkg-ui.part.open-lists -->
- `radio`・`tabs`・`palette`・`calendar` に `style` を付けると、並ぶ項目の見た目になる。`tooltip` は、項目に説明がなければ、項目に出る。 <!-- rule: pkg-ui.part.style -->
- **`graph`・`link`** と型 `ui::Dir` は、ホストが `yomi-ui` の feature `graph` を有効にしたときだけ使える（既定では無効）。無効なホストでは、使った台本はコンパイルエラーになる。`yomi` コマンドと Playground では、いつも使える。 <!-- rule: pkg-ui.part.graph-feature -->
- **`graph`** の子は、ふつうの部品である。ボタンなら押せて、フォーカスも持てる。`link` は、部品とまぜて、どの順に書いてもよい。線は、部品の奥に描く。`link` には、`style`（既定の見た目の名前は `link`）と `selected`（道すじを目立たせるとき）が使える。ほかの、部品を変える関数は、効かない。 <!-- rule: pkg-ui.part.graph-children -->
- `graph` に、輪になる線・同じ 2 つの部品の間の何本もの線・自分への線があってもよい。 <!-- rule: pkg-ui.part.graph-invalid -->
- 中置の 3 つは、ブロックの外では `use ui::*` を書いて使う（中置の名前には `ui::` を付けられない。[language の 6.3](../language/06-expressions/03-calls.md)）。 <!-- rule: pkg-ui.part.infix -->
- ボタンの中の部品は、操作に答えない。ボタン全体が 1 つの押せる部品になる。 <!-- rule: pkg-ui.part.inside-button -->
- 部品の入れ子は、値の入れ子の上限（[language の 4.3](../language/04-types/03-values.md)。64 段）に従う。部品 1 つで 2 段使う。 <!-- rule: pkg-ui.part.nesting -->

## 場所と大きさ

| コマンド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `ui::anchor` | `node: ui::Node`, `at: ui::Anchor` | `ui::Node` | 自分の場所の、9 点のどこに置くか |
| `ui::align` | `node: ui::Node`, `how: ui::Align` | `ui::Node` | 子を、並べる向きと交わる向きでどうそろえるか |
| `ui::offset` | `node: ui::Node`, `x: float`, `y: float` | `ui::Node` | 決まった場所から、中身ごとずらす。ほかの部品は動かない |
| `ui::margin` | `node: ui::Node`, `all: float` | `ui::Node` | 外側の余白（4 辺が同じ） |
| `ui::margin4` | `node: ui::Node`, `left: float`, `top: float`, `right: float`, `bottom: float` | `ui::Node` | 外側の余白 |
| `ui::padding` | `node: ui::Node`, `all: float` | `ui::Node` | 縁と中身の間の余白（4 辺が同じ） |
| `ui::padding4` | `node: ui::Node`, `left: float`, `top: float`, `right: float`, `bottom: float` | `ui::Node` | 縁と中身の間の余白 |
| `ui::width` | `node: ui::Node`, `w: float` | `ui::Node` | 幅 |
| `ui::height` | `node: ui::Node`, `h: float` | `ui::Node` | 高さ |
| `ui::size` | `node: ui::Node`, `w: float`, `h: float` | `ui::Node` | 幅と高さ |
| `ui::min_size` | `node: ui::Node`, `w: float`, `h: float` | `ui::Node` | 幅と高さの下限 |
| `ui::max_size` | `node: ui::Node`, `w: float`, `h: float` | `ui::Node` | 幅と高さの上限 |
| `ui::grow` | `node: ui::Node`, `weight: float` | `ui::Node` | `row`・`column`・`panel` の向きに余った長さを、重みの割合で取る |
| `ui::id` | `node: ui::Node`, `id: str` | `ui::Node` | 部品の名前。`panel`・`text` などの、`id` の引数がない部品に付ける（`link` の端や、`popover` の `anchor` にするため）。押せる部品にはならない |

- **ホストの責務**：単位は、ホストが決めた設計の画面の px である。幅・高さ・その下限と上限は、`padding` を含み、`margin` を含まない。
- **木のルート**は、画面と同じ大きさの `stack` の子として置く。 <!-- rule: pkg-ui.layout.root -->
- **大きさ**を指定しない部品は、中身の大きさになる。 <!-- rule: pkg-ui.layout.size -->
- **並べる向き**（`row` は横、`column`・`panel`・`scroll`・`button` は縦）には、子を始めから順に置き、余った長さを `grow` の重みで分ける。 <!-- rule: pkg-ui.layout.main-axis -->
- **並べる向きと交わる向き**には、子の `anchor`、親の `align`、下の既定の順で、先にあるものを使う。`anchor` は、縦に並べる中では左右、横に並べる中では上下の位置だけを使う。`stack`・`grid` の升の中では、両方を使う。 <!-- rule: pkg-ui.layout.cross-axis -->

| 親 | 既定 |
| --- | --- |
| `row` | 子を持てる部品は、高さいっぱい。ほかは上下の中央 |
| `column`・`panel`・`scroll` | 子を持てる部品・`gauge`・`slider` は、幅いっぱい。ほかは左 |
| `button` | 左右の中央 |
| `dialog` | 上下左右の中央 |
| `stack` | 子を持てる部品は、場所いっぱい。`gauge`・`slider` は幅いっぱいで上。ほかは左上 |
| `grid` | `stack` と同じ。`button` も升いっぱい |

- 表の「子を持てる部品」は、`row`・`column`・`grid`・`stack`・`panel`・`scroll`。`text_input`・`text_area` の幅は、`gauge` と同じに決まる。いっぱいに広がるのは、大きさを指定していない向きだけ。 <!-- rule: pkg-ui.layout.containers -->
- `row` の中で幅が足りないとき、幅を指定した部品と画像は縮まず、ほかの部品が縮む（文字は折り返す）。`column` の中で高さが足りないとき、高さを指定していない、子を持てる部品が、中身の入る大きさまで縮む。`scroll` と、中に `scroll` を持つ部品は、中身より小さく縮む（その分を送れる）。それでも足りなければ、はみ出す。 <!-- rule: pkg-ui.layout.row-shrink -->
- **`graph`** の子は、中身の大きさになる（文字は折り返さない。折り返すには `width` を付ける）。子の `grow`・`anchor` は効かない。`graph` は、全部の子と線の入る大きさになり、それより大きくしたときは、まん中に並べる。並びは、木・部品の大きさだけで決まり、前に見せた木には左右されない。 <!-- rule: pkg-ui.layout.graph -->
- **`pan`** は、幅も高さも、中身より小さく縮む。中身が収まる向きは、まん中に置き、収まらない向きは、左上から見せる。`zoom` は、中身の並びを変えずに、文字や画像ごと大きく・小さく見せる。`pan` そのものの大きさは、`zoom` で変わらない。 <!-- rule: pkg-ui.layout.pan -->

## 操作と見た目

| コマンド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `ui::enabled` | `node: ui::Node`, `on: bool` | `ui::Node` | `false` なら、自分と中の部品が操作に答えない |
| `ui::focus_order` | `node: ui::Node`, `order: int` | `ui::Node` | フォーカスの順（小さいほうが先。既定は 0。同じなら、木に書いた順） |
| `ui::selected` | `node: ui::Node`, `on: bool` | `ui::Node` | 選んでいるもの（タブ・一覧の行など）か。見た目だけが変わる |
| `ui::tooltip` | `node: ui::Node`, `s: str` | `ui::Node` | 操作に答える部品にポインタを重ねるか、フォーカスがある間、そばに出す説明。空なら出さない |
| `ui::action` | `node: ui::Node`, `name: str` | `ui::Node` | 重ねた木（`ui::overlay`）の中で押したときに、ホストが行うことの名前 |
| `ui::style` | `node: ui::Node`, `name: str` | `ui::Node` | 見た目の名前 |

- 見た目（色・枠・画像・フォント・内側の余白）は、台本には書かず、名前だけを付ける。名前と見た目を結ぶのは、ホストである。付けなければ、部品を作った関数の名前（`button`・`panel` など）の見た目になる。ホストが見た目を決めていない名前は、`yomi-ui` の既定の見た目で描く。 <!-- rule: pkg-ui.look.theme -->
- 既定の見た目には、部品ごとの名前のほかに、ボタンに付ける `primary`（いちばん大事なもの）と `danger`（元に戻せないもの）がある。 <!-- rule: pkg-ui.look.default-names -->
- 文字の大きさ・色・フォントは、外側の部品の見た目から受け継ぐ。 <!-- rule: pkg-ui.look.inherited-text -->

- **選んでいるもの**（`selected`）は、普通のときと、ポインタを重ねたときに、状態 `Selected` の見た目になる。フォーカスがあるときは、それに、状態 `Focused` の枠を重ねる。 <!-- rule: pkg-ui.look.selected -->
- **`tooltip`** は、部品の下（収まらなければ上）に、いちばん手前に描く。見た目の名前は `tooltip`。画面の半分の幅で折り返す。 <!-- rule: pkg-ui.look.tooltip -->
- **状態の変わり目**では、色が 0.12 秒で移る（ホストが、時間を渡さないか、長さを変えたときを除く）。 <!-- rule: pkg-ui.look.transition -->
- **`dialog`** の後ろの部品がフォーカスを持っていたら、`dialog` がなくなったときに、フォーカスを返す。 <!-- rule: pkg-ui.look.dialog-focus -->

## 見せる

| コマンド | 種類 | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- | --- |
| `ui::show` | 停止型 | `node: ui::Node` | `ui::Event` | 木を見せて、押す・変える・戻るのどれかまで止まる |
| `ui::frame` | 停止型 | `node: ui::Node` | `ui::Tick` | 木を見せて、次のフレームまで止まる。経過時間・残りの入力・部品の出来事を返す（下の「毎フレーム見せる」）。feature `frame` のあるホストだけ |
| `ui::answer` | 停止型 | `event: ui::Event` | なし | テスト（`#[test]` のラベル）で、見せている木に出来事を 1 つ起こし、1 フレーム進める（下の「テスト」） |
| `ui::overlay` | 副作用 | `id: str`, `node: ui::Node` | なし | 木を重ねて、続ける。外すまで残る。同じ `id` があれば、重なりの順を変えずに差し替える |
| `ui::toast` | 副作用 | `s: str`, `seconds: float = 2.0` | なし | 短い知らせを、画面の下の中央に、いちばん手前に `seconds` 秒だけ出す。前の知らせが出ていれば、入れ替わる。操作には答えない |
| `ui::theme` | 副作用 | `name: str` | なし | 見た目の組（テーマ）を切り替える。`dark`（既定）・`light`・`framed`（二重の枠と `▶`）のほかは、ホストが決めた名前。知らない名前は、既定になる |
| `ui::remove` | 副作用 | `id: str` | なし | 重ねた木を外す。なければ、何もしない |
| `ui::clear` | 副作用 | なし | なし | 重ねた木と知らせを、すべて外す |

- `ui::show` は、木を 1 回見せて 1 つの出来事を返す。画面を続けるには、`loop` の中で呼ぶ。続けて見せた木に同じ `id` の部品があれば、フォーカスと送りの位置を引き継ぐ。 <!-- rule: pkg-ui.show.one-event -->
- **つまみ**は、引いている間は出来事を返さず、放したときに、値が変わっていれば 1 回だけ `Changed` を返す。矢印キーでは、1 回押すごとに返す。 <!-- rule: pkg-ui.show.slider -->
- **`text_input`・`text_area`** は、文字が変わるたびに、変わった後の全体を `Edited` で返す。台本が見せる次の木の `value` が、画面の文字になる（受け付けない文字は、`value` を変えなければ入らない）。`text_input` で `Enter` を押すと、`Pressed(id)` を返す。`text_area` では改行になる。カーソルは、左右の矢印・`Home`・`End`・押した位置で動く（`text_area` は、上下の矢印でも）。`Backspace`・`Delete` で消す。変換中の文字は、カーソルの位置に下線つきで出る。範囲の選択とコピー・貼り付けはない。 <!-- rule: pkg-ui.show.text-input -->
- **`dropdown`** は、上下の矢印で選び、決定で確定する。 <!-- rule: pkg-ui.show.dropdown -->
- **`calendar`・`date_picker`** は `Dated`、**`color_picker`** は `Colored` を返す。`color_picker` は、引いている間も返す。 <!-- rule: pkg-ui.show.date-color -->
- **`canvas`** は、押したときに `Touched(id, Down, 位置)`、引いて位置が変わるたびに `Move`、放したときに `Up` を返す。位置は、部品の左上からの px で、部品の中に収める。`keys` があれば、フォーカスがある間、書いたキーを `Key(id, キー)` で返す（下の「`canvas` のキー」）。`keys` がなければ、フォーカスは持たない。 <!-- rule: pkg-ui.show.canvas -->
- **`picker`** は、矢印キーと決定（次へ）、左 1/3 を押す（前へ）、ほかを押す（次へ）で、`Changed(id, 番号)` を返す。選択肢が 1 つなら、何も返さない。 <!-- rule: pkg-ui.show.picker -->
- **`pan`** は、引く（ボタンの上からでもよい。8 px 動くと、ボタンは押されない）と縦横に、ホイールで縦に動く。下にある部品への操作はさえぎる。キーでフォーカスを動かすと、フォーカスの部品が見える所まで動く。位置は、`scroll` と同じに、続けて見せた木に引き継ぐ。 <!-- rule: pkg-ui.show.pan -->
- `pan` の `min` が `max` より小さければ、ホイールは、動かす代わりに `Changed(id, 新しい倍率)` を返す（100 px で約 1.22 倍。`min` と `max` の間に収める）。台本が次の木の `zoom` に渡すと、ポインタの下の所を動かさずに、倍率が変わる。ボタンなどで変えたときは、まん中を保つ。重ねた木では、出来事が台本に返らないので、変わらない。 <!-- rule: pkg-ui.show.pan-min-max -->
- 重ねた木を押しても、台本には出来事が返らない。ホストが、`ui::action` の名前を受け取って決める。 <!-- rule: pkg-ui.show.overlay-silent -->
- コスト：`ui::overlay`・`ui::remove` は、重ねた木の数 ÷ 16 を、`run` の仕事の量に足す（[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限)）。 <!-- rule: pkg-ui.show.overlay-cost -->
- `ui::show`・`ui::frame`・`ui::overlay` は、木を確かめる。次のどれかなら、止まらず・重ねず、実行時エラーになる（末尾の「エラーコード」）：1 つの木の中で `id` が重なる、大きさ・余白・間・重みが負、数が有限でない、`cols` が 1 より小さい、`alpha` が 0.0〜1.0 の外、`slider` の `min` が `max` より大きい、選んでいる番号の選択肢がない、`popover` の `anchor` の部品がない、`text_area` の `rows` が 1 より小さい、`pan` の `zoom`・`min` が 0 以下か、`min` が `max` より大きい、`link` が `graph` の子でない、`link` の端の `id` が同じ `graph` の子にない、日付がない（2 月 30 日など）、`weekdays` が 7 つでない、`canvas` の `keys` に `Tab`・`Escape` がある。 <!-- rule: pkg-ui.show.tree-checked -->
- **ホストの責務**：標準の割り当て（ホストは変えてよい）：矢印・十字ボタン・左スティック（倒すたびに 1 回）で、その向きの部品へ。`Tab`・`Shift+Tab` で、次・前の部品へ。`Enter`・`Space`・ゲームパッドの下のボタンで押す。`Escape`・右のボタンで `Dismissed`。文字の入力にフォーカスがある間、`Space` と左右の矢印は、文字の入力に使う。矢印・`Backspace`・`Delete` は、押し続けると繰り返す。

### `canvas` のキー

```
use ui
use sketch::gfx

save var x: float = 0.0

label start {
  loop {
    match @ui::show(ui::canvas("room", [gfx::rect(x * 32.0, 0, 32, 32)], keys: ["ArrowLeft", "ArrowRight"]).size(320, 32)) {
      ui::Event::Key(_, key) => { x += if key == "ArrowRight" { 1.0 } else { -1.0 } }
      ui::Event::Dismissed => { return }
      _ => {}
    }
  }
}
```

- `keys` と `id` のある `canvas` は、フォーカスを持つ。フォーカスがどこにもなければ、フォーカスの順で最初の 1 つが持つ。 <!-- rule: pkg-ui.keys.canvas-focus -->
- フォーカスがある間、`keys` のキーは `Key` を返し、フォーカスの移動や決定には使わない。ほかのキーは、標準の割り当てのとおりに働く。出るには `Tab`。 <!-- rule: pkg-ui.keys.returned -->
- ポインタでボタンなどを押しても、フォーカスは `canvas` に残る。開いた一覧や暦を閉じると、`canvas` に戻る。文字の入力を押すと、そちらへ移る。 <!-- rule: pkg-ui.keys.pointer-focus -->
- 十字ボタンと左スティック（倒すたびに 1 回）は、その向きの矢印のキー、ゲームパッドの下のボタンと `NumpadEnter` は `Enter` として返す。矢印は、押し続けると繰り返す。変換中のキーは返さない。 <!-- rule: pkg-ui.keys.pad -->
- `Tab` と `Escape` は、`keys` に書けない（`ui.reserved_key`）。画面から出るためのキーだからである。 <!-- rule: pkg-ui.keys.reserved -->
- 標準のテーマでは、`canvas` のフォーカスに輪郭を付けない（見た目の名前は `canvas`）。 <!-- rule: pkg-ui.keys.focus-outline -->
- 重ねた木（`ui::overlay`）には、キーは届かない。 <!-- rule: pkg-ui.keys.overlay -->

### 毎フレーム見せる（`ui::frame`）

動き続けるもの（歩き回るマップ・アクション）を、部品と一緒に見せる。

```
use ui
use sketch::gfx

save var x: float = 0.0

label walk() -> bool {
  loop {
    let t = @ui::frame(ui::panel(gap: 8) {
      canvas("map", [gfx::circle(x, 40, 12)], keys: ["ArrowLeft", "ArrowRight"]).size(400, 80)
      button("quit", "やめる")
    })
    if t.events.contains(ui::Event::Pressed("quit")) { return false }
    if t.input.keys_down.contains("ArrowRight") { x += 120.0 * t.dt }
    if t.input.keys_down.contains("ArrowLeft") { x -= 120.0 * t.dt }
    if x > 400.0 { return true }
  }
}
```

- `ui::Tick` の `dt` は、前のフレームからの秒数。`events` は、そのフレームに部品にしたことを、起きた順に持つ（なければ空）。`input` は、部品が使わなかった入力（[frame.md](frame.md) の `frame::Input`）。 <!-- rule: pkg-ui.frame.tick -->
- 履歴に残さない（[host の 2.4](../host/02-registry.md) の `no_history`）。フォーカス・送りの位置は、`ui::show` と同じに引き継ぐ。 <!-- rule: pkg-ui.frame.no-history -->
- キーは、部品にフォーカスがあるか、手前に開いたもの（`dialog`・`popover`・一覧・暦）があるときだけ、部品が使う。どちらでもなければ、`Tab` のほかは台本に渡し、矢印でフォーカスは動かない。`keys` のある `canvas` のフォーカスは、ないのと同じに扱う。 <!-- rule: pkg-ui.frame.keys -->
- フォーカスのある部品で `Escape` を押すと、フォーカスを外す（`Dismissed` は返さない）。`Dismissed` を返すのは、手前に `dialog`・`popover` があるときだけである。 <!-- rule: pkg-ui.frame.escape -->
- ポインタで部品を押しても、フォーカスは移らない（文字の入力と、`keys` のある `canvas` だけに移る）。 <!-- rule: pkg-ui.frame.pointer-focus -->
- フォーカスのある `canvas` の `keys` のキーは、`dialog` の中でも、`events` と `input` の両方に入る（同じ向きの十字ボタン・左スティックも）。1 歩ずつ動かすなら `Key`、押している間動かすなら `keys_down` を使う。 <!-- rule: pkg-ui.frame.canvas-keys -->

`input` から除くもの：

| 部品が使うとき | 除くもの |
| --- | --- |
| いつも | `Tab` |
| 部品にフォーカスがある、または手前に開いたものがある（フォーカスのある `canvas` の `keys` は除かない） | 矢印・`Enter`・`NumpadEnter`・`Space`・`Escape`、十字ボタンとゲームパッドの下・右のボタン、左スティック |
| 文字の入力にフォーカスがある | 上に加えて、すべてのキーと、打った文字・変換中の文字 |
| 部品の上で、左ボタンを押した | 左ボタン |
| `scroll`・`pan` が、ホイールで動く | ホイール |

- 除いたキー・ボタンは、離すまで `*_down` にも入れない。離した知らせ（`*_released`）とポインタの位置は、いつも渡す。 <!-- rule: pkg-ui.frame.consumed-keys -->
- 重ねた木の部品の上で押したボタンとホイールも、除く。 <!-- rule: pkg-ui.frame.overlay-buttons -->

### テスト

`#[test]` のラベル（[play.md](play.md)）では、`play::frame`・`play::frames`・`play::recorded` の入力が、見せている木にも、画面と同じに働く。`ui::answer` は、部品の場所によらずに、出来事を直接起こす。

```
use sketch::play
use sketch::frame
use ui

save var x: float = 0.0

label walk() -> bool {
  loop {
    let tick = @ui::frame(ui::button("quit", "終える"))
    if tick.input.keys_down.contains("ArrowRight") { x += 120.0 * tick.dt }
    if tick.events.contains(ui::Event::Pressed("quit")) { return false }
  }
}

#[test]
label quitting_gives_false {
  let f = spawn walk()
  @play::frames(30, frame::Input { keys_down: ["ArrowRight"], .. })
  assert(x > 59.0)
  @ui::answer(ui::Event::Pressed("quit"))
  let result = f.join()
  assert_eq(result, Ok(false))
}
```

- 部品は、1280 × 720 の画面に、文字の大きさの見積もりで並べる。ホイールは、1 で 100 px 動く。 <!-- rule: pkg-ui.test.layout -->
- `ui::answer` は、`1/60` 秒の入力のない 1 フレームを進める。`ui::show` はその出来事で再開し、`ui::frame` の `events` はその出来事 1 つになる。木で起きない出来事なら、見せている停止点の実行時エラー（`ui.unknown_id`）になる。 <!-- rule: pkg-ui.test.answer -->
- `ui::show`・`ui::frame` で待っている流れがなければ、`ui::answer` の停止点の実行時エラー（`ui.nothing_shown`）になる。 <!-- rule: pkg-ui.test.no-waiter -->

## 例：タブ・切り替え・確かめの窓

```
use ui

struct Config { quality: int, tab: int, asking: bool }

fn config_screen(c: Config) -> ui::Node {
  return ui::column(gap: 12) {
    if c.asking {
      dialog {
        panel(gap: 12) {
          text("はじめの設定に戻しますか？")
          row(gap: 8) {
            button("yes", "はい")
            button("no", "いいえ")
          }
        }
      }
    }
    row(gap: 8) {
      for (i, name) in ["画面", "音"].iter().enumerate() {
        button("tab${i}", name).selected(i == c.tab)
      }
    }
    row(gap: 8) {
      text("画質")
      picker("quality", ["低", "中", "高"], c.quality).tooltip("動きが重いときは下げる")
    }
    button("reset", "はじめに戻す")
  }.padding(32)
}
```

## 例：入力欄のある画面

```
use ui
use std::time
use std::color

struct Entry { name: str, memo: str, kind: int, day: time::Date, mark: color::Color }

fn form(e: Entry) -> ui::Node {
  return ui::panel(gap: 12) {
    title("予定")
    text_input("name", e.name, placeholder: "名前")
    text_area("memo", e.memo, rows: 3)
    row(gap: 12) {
      dropdown("kind", ["探索", "買い物", "休み"], e.kind)
      date_picker("day", e.day)
      color_picker("mark", e.mark, [color::rgb(0.9, 0.3, 0.3), color::rgb(0.3, 0.6, 0.9)])
    }
    button("save", "決定").style("primary").enabled(e.name != "")
  }
}

label start {
  let mut e = Entry { name: "", memo: "", kind: 0, day: time::date(2026, 4, 1), mark: color::rgb(0.9, 0.3, 0.3) }
  loop {
    match @ui::show(form(e)) {
      ui::Event::Edited(id, s) => {
        if id == "name" { e.name = s } else { e.memo = s }
      }
      ui::Event::Changed(_, i) => { e.kind = to_int(i) }
      ui::Event::Dated(_, d) => { e.day = d }
      ui::Event::Colored(_, c) => { e.mark = c }
      ui::Event::Pressed("save") => {
        ui::toast("${e.name} を保存しました")
        break
      }
      ui::Event::Dismissed => { break }
      _ => {}
    }
  }
}
```

## 例：線でつないだ部品

```
use ui

struct Skill { id: str, name: str, level: int, needs: list<str> }

fn skill_tree(skills: list<Skill>, chosen: str, zoom: float) -> ui::Node {
  return ui::pan("tree", zoom: zoom, min: 0.5, max: 2.0) {
    graph(dir: ui::Dir::Right) {
      for s in skills {
        button(s.id, s.name) {
          gauge(to_float(s.level), 5.0).size(80, 8)
        }.selected(s.id == chosen).tooltip("レベル ${s.level}")
        for need in s.needs {
          link(need, s.id).selected(s.id == chosen)
        }
      }
    }
  }
}

label start {
  let skills = [
    Skill { id: "slash", name: "切る", level: 3, needs: [] },
    Skill { id: "spin", name: "回転切り", level: 1, needs: ["slash"] },
    Skill { id: "guard", name: "受け流し", level: 0, needs: ["slash"] },
    Skill { id: "counter", name: "反撃", level: 0, needs: ["spin", "guard"] },
  ]
  let mut chosen = "slash"
  let mut zoom = 1.0
  loop {
    match @ui::show(skill_tree(skills, chosen, zoom)) {
      ui::Event::Pressed(id) => { chosen = id }
      ui::Event::Changed("tree", z) => { zoom = z }
      ui::Event::Dismissed => { break }
      _ => {}
    }
  }
}
```

## 状態スライス

```rust
struct UiSlice {
    overlays: Vec<Overlay>,  // 重ねた木。奥から手前（重ねた順）
    toast: Option<Toast>,    // いちばん新しい知らせ
    theme: Option<String>,   // ui::theme の名前
}
struct Overlay { id: String, node: Node }
struct Toast { serial: i64, text: String, seconds: f64 } // serial は、知らせるたびに 1 増える
```

- 重ねた木・知らせ・テーマの名前は、セーブに入る。ホストは、停止点ごとに `UiSlice` を読んで描く。知らせが消えたかどうかはセーブに入らないので、ロードすると、最後の知らせがもう一度出る。`ui::clear` は、知らせも消す。 <!-- rule: pkg-ui.state.not-saved -->
- **持たないもの**：永続スライス・合図は、持たない。
- **補足**：フォーカス・送りの位置・引いている途中の値・カーソルの位置・開いている一覧や暦は、セーブに入らない（ホストの `UiState` が持つ）。

## ホスト（Rust）

描くホストは、`yomi_ui` の次の関数と型を使う。

| 項目 | 意味 |
| --- | --- |
| `shown(&args)` | `ui::show`・`ui::frame` で止まったときの引数から、木を取り出す |
| `layout(&node, size, &state, &host) -> Laid` | 大きさ `size` の画面に、部品を置く。木・大きさ・見た目が変わったときと、`Laid::is_stale(&state)` が `true` のとき（一覧や暦が開いた・閉じたなど）だけ呼べばよい |
| `Laid::shapes(&state, &host)` | 描く図形（`gfx::Shape`）を、描く順に返す。使うのは `Rect`・`Image`・`Text`・`Clip` の 4 つと、`ui::graph` の線、`ui::canvas` の中の図形だけ |
| `Laid::ime(&state, &host)` | 文字の入力にフォーカスがあるとき、変換の候補を出す位置。ホストは、ある間だけ IME（スマートフォンでは画面のキーボード）を使えるようにする |
| `input(&laid, &mut state, &input, &host)` | 入力（`UiInput`）を進め、出来事があれば `Event` を返す。`ui::show` なら、その値で再開する |
| `Laid::place(id, &state)`・`Laid::action(id)`・`Laid::focusable()` | 部品の場所、`ui::action` の名前、フォーカスを持てる部品の順 |
| `UiState` | ポインタが重なっている部品・フォーカス・送りの位置。`ui::show` に 1 つ、重ねた木ごとに 1 つ持つ |
| `UiInput` | 前のフレームからの秒数（`dt`）、ポインタの位置、押した・離した、ホイール、キー（`UiKey`）、そのほかのキーの名前（`others`）、押し続けているキー、打った文字、変換中の文字。`frame::Tick`・`frame::Input`（[frame.md](frame.md)）から作れる |
| `UiHost` | ホストが答えること：文字の大きさ（`measure`）、画像の大きさ（`image_size`）、名前と状態（`PartState`）から見た目（`style`）、`ui::theme` の名前からテーマ（`theme`）、状態の変わり目の秒数（`motion`）。どれも既定がある |
| `Theme` | 見た目の組。`Theme::dark()`・`light()`・`framed()`、色と大きさの役割からの `Theme::from_roles(Roles)`、画像の枠にする `with_images(前置き, 縁)`、大きさを変える `scaled(倍率)`。`Theme::style(名前, 状態)` が見た目を返す |
| `Roles` | 色・余白・文字の大きさの、役割ごとの値。`Roles::new(&KeyColors, Mode)` が、灰・強調・危険の 3 色と、明暗（`Scheme`）・コントラスト（`Contrast`）・詰め具合（`Density`）から作る。`Roles::issues()` は、読みにくい色の組を返す |

- `UiView` は、見せている木と重ねた木をまとめて扱う。毎フレーム `UiView::advance(&vm, &registry, size, &host, Some(&tick), &input)` を呼ぶと、描く図形・再開する流れと値（`answer`。`resume_fiber` に渡す）・重ねた木で押した部品の `ui::action` の名前・効果音などのための合図（`UiCue`）・IME の位置（`ime`）を返す。見せている木がいちばん手前で、キーはその木だけに届く。ポインタは、その位置に部品のある、いちばん手前の木に届く。`tick` は `frame::next` に渡すのと同じ `frame::Tick`、`input` は同じ入力の `UiInput`（ホイールは px）。`tick` が `None` なら、描くだけで答えない。見せるものがなければ `None` を返す。配置は、木か大きさが変わったときだけ計算し直す（見た目・フォント・画像が変わったら、`UiView::refresh` を呼ぶ）。 <!-- rule: pkg-ui.rust.ui-view -->
- `UiView::frame(木, &UiSlice, size, &host, &input)` は、木と状態スライスを自分で取り出すホストのためのもので、`ui::show` を再開する出来事を `event` で返す。`ui::frame` には答えない。 <!-- rule: pkg-ui.rust.frame -->
- `UiCue` は、`Hover`（ポインタが別の部品に重なった）・`Focus`（キーでフォーカスが動いた）・`Press`・`Change`・`Open`（一覧・暦・`dialog`・`popover` が開いた）・`Back`（戻る・閉じる）。`yomi-ui` は音を鳴らさない。 <!-- rule: pkg-ui.rust.cue -->
- **ホストの責務**：`yomi-ui` は、画面の倍率を知らない。倍率を掛けて描くホストは、画面の大きさを倍率で割って `layout` に渡し、図形に倍率を掛け（下の「描き方の約束」）、ポインタの位置を倍率で割る。
- **ホストの責務**：文字は、描くときと同じフォントで測る。`measure` を実装しなければ、`gfx::measure` の見積もりと同じになる。
- 見せた木にない `id`・操作に答えない部品の `id`・`canvas` の `keys` にないキーで再開すると、`resume` が実行時エラー（`ui.unknown_id`）を返す。 <!-- rule: pkg-ui.rust.unknown-id -->
- 分岐の探索（`yomi_core::tools::explore`）では、`yomi_ui::test_answers` が試す答えを返す：操作に答える部品のすべての `Pressed`、`check` の反対の値、`slider` の両端、`picker`・`radio`・`tabs`・`dropdown`・`palette` のほかの選択肢すべて（`pan` の倍率は試さない）、文字の入力の空と `a`、暦の月の初日と末日、`color_picker` の `swatches`、`canvas` の左上の `Down` と `keys` のすべて、`Dismissed`。`ui::frame` では、出来事のないフレームと、上の出来事を 1 つずつ持つフレーム（どれも `1/60` 秒）。 <!-- rule: pkg-ui.rust.explore -->
- テストの実行（`yomi_sketch::play::run_test`）には、`TestOptions::player(UiPlayer::default())` を渡す。渡さなければ、`ui` の停止点は `play.unanswered` になる。 <!-- rule: pkg-ui.rust.run-test -->
- feature `frame` を有効にすると、`ui::frame` と `ui::Tick` を台本に出す。ホストは、見せている間、毎フレーム `UiView::advance` の `answer` で再開する。`frame` のコマンド（`frame::next` など）に答える必要はない。 <!-- rule: pkg-ui.rust.feature-frame -->
- feature `graph` を有効にすると、`graph`・`link` を台本に出す。並べるための `yomi-diagram` に依存し、ホストは線の図形（下の「描き方の約束」）も描く。有効と無効では登録表が違うので、コンパイル済みのプログラムは、同じ設定のホストどうしでだけ使える。 <!-- rule: pkg-ui.rust.feature-graph -->
- feature `tokens` の `yomi_ui::tokens` は、`Roles` を、DTCG（デザイントークンの標準の JSON）と CSS の変数に書き出し、DTCG から読む。 <!-- rule: pkg-ui.rust.feature-tokens -->

### 描き方の約束

`yomi-ui` は、位置・大きさ・重なり・操作を決め、図形の列を返す。描くのは、いつもホストである（Bevy・ブラウザーの Canvas・WGPU など）。どのホストでも同じ画面になるように、図形とホストの約束を決める。図形の意味は、[gfx.md](gfx.md) のとおり。

#### `yomi-ui` が守ること

- 返す図形は、`Rect`・`Image`・`Text`・`Clip` の 4 種類だけで、`Clip` の中もこの 4 種類だけである。`Group` は使わないので、ホストは回転・拡大・縮小を扱わなくてよい。例外は `ui::canvas` で、台本が書いた図形を、`Clip` の中の `Group`（平行移動と、`ui::pan` の倍率だけ）に入れて返す。もう 1 つの例外は `ui::graph`（feature `graph`）で、線を `Polyline`（端は `Butt`、角は `Round`。破線は、短い `Polyline` に分けてある）、矢じりを塗った `Polygon` で返す。`ui::canvas` も `ui::graph` も使わないゲームのホストは、4 種類だけを描けばよい。`ui::pan` の倍率は、`yomi-ui` が、位置・大きさ・文字の大きさ・輪郭の太さに掛けてから返す（`slice` のある画像は、伸ばすだけの画像に分ける）。 <!-- rule: pkg-ui.shapes.kinds -->
- 座標は、`layout` に渡した画面の左上を原点とする px で、画面の外にはみ出す図形もある。 <!-- rule: pkg-ui.shapes.coordinates -->
- `Rect`・`Image`・`Clip` の幅と高さは、0 より大きい。`Image` は、幅と高さをいつも持つ。 <!-- rule: pkg-ui.shapes.positive-size -->
- `Text` は、空でない文字列だけを持つ。折り返す文字だけが `max_width` を持つ。`line_height` は、`UiHost::measure` に渡した値と同じである。 <!-- rule: pkg-ui.shapes.text -->
- 図形は、奥から手前の順に並ぶ。1 つの部品の中は、影、地の色と輪郭、地の画像、中身、子の順。`dialog`・`popover`・開いた一覧や暦はほかの部品の手前、吹き出し（`tooltip`）はその手前、知らせ（`toast`）はいちばん手前。 <!-- rule: pkg-ui.shapes.order -->

#### ホストが守ること

| 図形 | 描き方 |
| --- | --- |
| 共通 | 列の順に重ねる。四角形・画像・文字を種類ごとにまとめて描くと、重なりの順が変わるので、重なる図形の順は変えない。中が半透明の図形も、奥の図形の上に混ぜる |
| `Rect` | 塗り、輪郭の順に描く。輪郭は、辺の内と外に太さの半分ずつ、角は尖り。塗りも輪郭も未指定なら、白で塗る |
| `Image` | (x, y) を左上に、幅・高さいっぱいに伸ばす（元の縦横の比は保たない）。`src` があれば、その範囲だけを伸ばす。`slice` があれば、9 スライスで描く（`Sprite::pieces(画像の大きさ)` が、伸ばすだけの画像 9 枚までに分ける）。`tint` を画素に掛け、`alpha` を不透明度に掛ける。画像がないとき・読み込みの途中は、その画像だけを飛ばす |
| `Text` | 文字の箱の `anchor` の点を (x, y) に置く。`align` は、箱の中での行のそろえ。`max_width` があれば折り返す。色が未指定（透明）なら白 |
| `Clip` | 中の図形を、範囲の中だけに描く。文字・画像・輪郭も切る。入れ子では、すべての範囲が重なる所だけに描く。重なりがなければ、何も描かない。`Clip` の後の図形は、切らない |
| `Polyline`・`Polygon` | feature `graph` を有効にしたときだけ。`Polyline` は、点を順に結ぶ太さのある線で、閉じない。`Polygon` は、閉じて中を塗る。意味は [gfx.md](gfx.md) のとおり |

- **文字の大きさ**：`UiHost::measure` は、描くときと同じフォント・同じ折り返しで測った箱を返す。測った箱と描いた文字がずれると、文字が部品からはみ出したり、違う所で折り返したりする。`measure` に渡す大きさは、画面の倍率を掛ける前の px である。 <!-- rule: pkg-ui.host.measure -->
- **画面の倍率**：倍率を掛けて描くホストは、位置と大きさのほか、文字の大きさ・`max_width`・輪郭の太さ・`slice` の四隅にも、同じ倍率を掛ける。文字は、倍率を掛ける前に測った箱に倍率を掛けた所へ、収まるように描く。 <!-- rule: pkg-ui.host.scale -->
- **ホストの責務**：半透明の色を混ぜる色空間、画像を伸ばすときの補間、縁のなめらかさ、画素の境目に来ない辺の丸め方、文字の形と行の中の縦の位置。

#### 見本で確かめる

feature `samples` を有効にすると、`yomi_ui::samples` が、上の約束を確かめる見本を返す。ホストのテストで、描いた結果の画素を渡すと、約束と違う所を返す。

```rust
use yomi_ui::samples;

for image in samples::images() {
    renderer.add_image(image.name, image.width, image.height, &image.rgba);
}
for sample in samples::all(&host) {
    let pixels = renderer.draw(sample.size, &sample.shapes); // 幅 × 高さの RGBA
    let misses = sample.check(1.0, |x, y| pixels.at(x, y));
    assert!(misses.is_empty(), "{}: {misses:?}", sample.name);
}
```

| 項目 | 意味 |
| --- | --- |
| `images() -> Vec<SampleImage>` | 見本が使う画像。名前と、幅・高さ・画素（RGBA、8 ビット、乗算済みでない）。名前は `samples/` で始まり、`.png` で終わる |
| `all(&host) -> Vec<Sample>` | 見本。文字の見本は、`host`（`UiHost`）の `measure` で測った箱から作る |
| `lines() -> Vec<Sample>` | `ui::graph` の線の見本（`Polyline`・`Polygon`）。feature `graph` を有効にしたホストだけが確かめる |
| `Sample { name, size, shapes }` | 見本の名前、画面の大きさ、描く図形。最初の図形が、画面の全体を不透明な色で塗る |
| `Sample::check(scale, pixel) -> Vec<Miss>` | 描いた結果を確かめる。`scale` は掛けた倍率、`pixel(x, y)` は、画面の左上から数えた画素の色（RGBA、sRGB） |
| `Miss` | 約束と違う所。約束（`rule`）、場所（`at`。倍率を掛ける前の px）、画素の色（`found`）を持ち、`Display` で 1 行の文になる |

- 確かめるのは、色の決まる点（図形の縁から離れた点）と、文字のあるべき範囲・ないはずの範囲だけである。上の「ホストの責務」の違いでは、失敗しない。 <!-- rule: pkg-ui.check.points -->
- 文字は、フォントによらず確かめられるように、画素が地の色と違うかだけを見る。`measure` を実装したホストは、描くときと同じフォントを使う。 <!-- rule: pkg-ui.check.text -->

## エラーコード

コマンドの実行時エラーは、コード（`パッケージ名.エラー名`）と、名前つきの引数を持つ（文面は持たない。表示は、ホストの責務）。VM の実行時エラーとしては、`command_failed`（[language の 13.8](../language/13-diagnostics/08-runtime-codes.md)）で、`VmErrorKind::CommandFailed { code, args }` からコードと引数を取り出せる。位置は VM が付け、状態は変わらない。引数の `command` は `ui::show`・`ui::frame`・`ui::overlay` のどれか、`part` は誤りのある部品を作った関数の名前（`button` など）、`arg` は引数か、部品を変える関数の名前、`value` は値（文字列）。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `ui.duplicate_id` | `command`, `id` | 1 つの木の中で、`id` が重なっている |
| `ui.invalid_columns` | `command`, `part`, `arg`, `value` | `cols`（`grid`・`radio`・`palette`）か、`text_area` の `rows` が 1 より小さい |
| `ui.invalid_date` | `command`, `part`, `arg`, `value` | `calendar`・`date_picker` の日付がない（2 月 30 日など） |
| `ui.invalid_index` | `command`, `part`, `arg`, `value` | `index` の選択肢がない（選択肢が空のときも） |
| `ui.invalid_weekdays` | `command`, `part`, `arg`, `value` | `weekdays` の数（`value`）が 7 でない |
| `ui.invalid_zoom` | `command`, `part`, `arg`, `value` | `ui::pan` の `zoom`・`min` が 0 以下 |
| `ui.misplaced_link` | `command`, `from`, `to` | `link` が、`graph` の子でない所にある |
| `ui.negative_size` | `command`, `part`, `arg`, `value` | 大きさ・余白・間・重み・`gauge` の `max`・`slider` の `step` が負 |
| `ui.not_finite` | `command`, `part`, `arg`, `value` | 数が `NaN`・`±∞`（`ui::toast` の `seconds` も） |
| `ui.nothing_shown` | なし | `ui::answer` のときに、`ui::show`・`ui::frame` で待つ流れがない |
| `ui.out_of_unit_range` | `command`, `part`, `arg`, `value` | `ui::image` の `alpha` が 0.0〜1.0 の外 |
| `ui.range_reversed` | `command`, `part`, `arg`, `value` | `ui::slider`・`ui::pan` の `min` が `max` より大きい |
| `ui.reserved_key` | `command`, `key` | `ui::canvas` の `keys` に、`Tab` か `Escape` がある |
| `ui.unknown_anchor` | `command`, `id` | `popover` の `anchor` の部品が、木にない |
| `ui.unknown_id` | `command`, `id` | 見せている木に、その出来事を起こせる `id` の部品がない（ホストの誤り） |
| `ui.unknown_link` | `command`, `id` | `link` の `from` か `to` の部品が、同じ `graph` の子にない |
