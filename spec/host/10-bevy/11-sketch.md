## 10.11 スケッチを描く（`sketch` モジュール）

`yomi-sketch` のパッケージ（[packages/gfx.md](../../packages/gfx.md)・[frame.md](../../packages/frame.md)）を使う台本を、Bevy で動かして描く。公開モジュール `yomi_bevy::sketch` で提供し、機能（feature）で分けずに常に含める。台本の実行とセーブは、[10.1](01-plugin.md)〜[10.10](10-texts.md) のものをそのまま使う。

- 台本の実行 1 本（`YomiRunner` を持つエンティティ 1 つ）が、描く範囲（キャンバス）1 つになる。 <!-- rule: sketch.one-canvas-per-runner -->
- **補足**：描くのは、平面の図形・文字・画像（`gfx::Shape`）。

### 10.11.1 プラグイン

```rust
use yomi_bevy::sketch::SketchPlugin;

App::new()
    .add_plugins(DefaultPlugins)
    .add_plugins(
        YomiPlugin::new(yomi_sketch::register)
            .script("sketches/ball.yomi"),
    )
    .add_plugins(
        SketchPlugin::default()
            .font("fonts/NotoSansJP-Regular.ttf")
            .fonts([("title", "fonts/Title.ttf")]),
    );
```

- `yomi_sketch::register` は、`YomiPlugin` の登録の関数の中で呼ぶ（`SketchPlugin` は登録表を変えない）。 <!-- rule: sketch-plugin.register -->
- `SketchPlugin::font(パス)` は、文字（`gfx::Text`）の既定のフォント（`font` が `None` の文字。アセットのパス）。指定しなければ Bevy の既定のフォント（日本語を含まない）。 <!-- rule: sketch-plugin.font -->
- `SketchPlugin::fonts([(名前, パス), …])` は、文字が名前で選ぶフォント（`gfx::Text`・`gfx::measure` の `font`）。ここにない名前の文字は既定のフォントで描き、その実行とその名前について `YomiFailed` を 1 度出す（実行は止めない）。 <!-- rule: sketch-plugin.fonts -->
- `SketchPlugin::fixed_step(秒)` を指定すると、`frame::next`・`frame::tick` を、Bevy の時間によらず、いつもその秒数で再開する（リプレイ・テスト・録画のため）。指定しなければ、仮想時間（`Time<Virtual>`。一時停止・倍速に従う）の、前のフレームからの経過時間で再開する。 <!-- rule: sketch-plugin.fixed-step -->

### 10.11.2 フレームの進め方

- `frame::next(shapes)` で止まった実行（`YomiCommand`）は、そのフレームの `YomiSet` の後で、`shapes` をキャンバスに描く。次のフレームの `YomiSet` の前に、経過時間（秒）を `YomiResume` で返す。台本は、そのフレームの `YomiSet` の中で次の `frame::next` まで進み、そのフレームで描き直される。 <!-- rule: sketch-frame.next -->
- `frame::size(width, height)` で止まった流れは、キャンバスの大きさを変え、次のフレームで、戻り値なしで再開する。 <!-- rule: sketch-frame.size -->
- `frame::tick()` で止まった流れは、描き直さず、次のフレームの `YomiSet` の前に、`frame::next` と同じ `frame::Tick` で再開する。何本の流れが止まっていてもよい。同じフレームで再開する流れ（`frame::next`・`frame::size`・`frame::tick`）は、流れの番号の順に `YomiResume` を出す。 <!-- rule: sketch-frame.tick -->
- 1 つの実行で `frame::next` で待てる流れは、1 つだけ。ある流れが `frame::next` で待っている間に、別の流れが `frame::next` で止まったら、その実行を止めて `YomiFailed` を出す（文面は `frame::next: fiber 後の番号 stopped while fiber 先の番号 waits` で始まる）。先の流れがもう待っていない（取り消された）ときは、後の流れが代わる。 <!-- rule: sketch-frame.one-fiber -->
- 描いている途中の実行が、`frame` のコマンドで待つ流れを持たず、ほかの停止型コマンド（ゲームのコマンド・`flow::wait`・`event::wait` など）で止まっている間と待機中は、`SketchPlugin::draw_while_stopped` を指定しなければ、最後の `frame::next` の図形を描いたままにする。 <!-- rule: sketch-frame.draw-fn-fibers -->
- `SketchPlugin::draw_while_stopped(名前)`（`モジュール名::名前`）を指定すると、その間、毎フレーム（`YomiSet` の後で）`名前(waited: float) -> list<gfx::Shape>` を呼び、その図形を描く（[1.4c](../01-execution/04-run-resume.md#14c-止まっている間に毎フレーム描く型)）。`waited` は、その停止点で止まってから（待機中になってから）の秒数で、最初のフレームは `0.0`（ロードした停止点は、セーブしたときまでに待った時間。[10.8](08-save.md)）、そのあとはフレームごとに経過時間（`fixed_step` のときはその秒数）ずつ増える。呼んでも実行は変わらない。
  - `fn` がない・引数が `(float)` でないときは、`YomiFailed` を 1 度出し、そのあとは最後の図形を描いたままにする（実行は止めない）。プログラムが変わったとき（[10.7](07-hot-reload.md)・[10.9](09-program-lifetime.md)）は、名前を引き直す。 <!-- rule: sketch-frame.draw-fn-shape -->
  - 呼び出しの実行時エラーと、戻り値が `list<gfx::Shape>` でないときは、そのフレームは最後の図形を描いたままにし、`YomiFailed` を出す。同じエラーが続くときは、最初の 1 度だけ出す。 <!-- rule: sketch-frame.draw-fn-error -->
- ロード（[10.8](08-save.md)）で `frame::next` の `YomiCommand` が出し直されたときも、同じように描いて、次のフレームで再開する。 <!-- rule: sketch-frame.after-load -->

### 10.11.3 入力

- `frame::next`・`frame::tick` を再開するときの `frame::Tick` の `input` は、そのフレームの Bevy の入力から作る（[packages/frame.md](../../packages/frame.md)）。
  - マウスのボタン：`ButtonInput<MouseButton>`（`Left`・`Right`・`Middle` だけ。ほかのボタンは入れない）。 <!-- rule: sketch-input.mouse-buttons -->
  - キー：`ButtonInput<KeyCode>`。名前は `KeyCode` の名前（W3C の `KeyboardEvent.code` と同じ）。`Unidentified` は入れない。 <!-- rule: sketch-input.keys -->
  - `text`：そのフレームのキーボードのメッセージ（押したとき）の、文字を持つものをつないだもの。 <!-- rule: sketch-input.text -->
  - `wheel`：そのフレームのホイールのメッセージの縦の量の合計（行単位とピクセル単位は、区別せずに足す）。 <!-- rule: sketch-input.wheel -->
  - `mouse`：主の窓のカーソルの位置を、カメラ（`Camera2d` を持つ最初のカメラ）でワールドの座標にし、キャンバスの座標（[10.11.4](#10114-キャンバス)）に直したもの。窓・カメラがないとき、カーソルが窓の外のときは `None`。 <!-- rule: sketch-input.mouse -->
- 入力のリソースがない（窓のないテストなど）ときは、入力は空にする。 <!-- rule: sketch-input.no-resources -->
- `fixed_step` のときも、入力はそのフレームのもの。 <!-- rule: sketch-input.fixed-step -->

### 10.11.4 キャンバス

- キャンバスは、実行のエンティティの子のエンティティ（`SketchCanvas`）で、その子に、図形の列を区切ったものを描くエンティティ（`SketchLayer`）を持つ。図形の列は、`Group` をほどいて（各図形は、囲む `Group` の変換を重ねたものを持つ）、`list` の順に「文字・画像・切り抜きでない図形の続き」「文字 1 つ」「画像 1 つ」「切り抜き 1 つ」に区切る。切り抜きの中の図形の列も、同じように区切る。図形の続きは `Mesh2d` 1 つ（毎フレーム、三角形の列に分けて（円・楕円・弧は、大きさで辺の数を決めた多角形、ベジェ曲線は、長さで数を決めた折れ線、多角形は耳を切る分け方。自分と交わる多角形は、最初の頂点からの扇で塗る。折れ線・多角形の輪郭は、三角形が重ならない 1 つの形にする（角の内側は 2 本の縁の交わる点で合わせ、外側は角を中心にした弧で埋める。折り返すほど鋭い角で線分が短いときだけ、角に円を重ねる。端が `Butt` でない線、角が `Round` でない折れ線・多角形・ベジェ曲線は、`Path` と同じ方法で描く）。半透明の線も、重なった所が濃くならない。`Path` は、塗りの規則に従う塗りと、`Stroke` の端・角の形の輪郭を（円弧は 4 分の 1 周ずつの 3 次の曲線にして）、どちらも曲線を画面で約 0.25 論理ピクセルの誤差の折れ線にして、三角形に分ける）、変換をかけ、頂点の色を持つメッシュに作り直す）、文字は `Text2d`、画像は `Sprite` で描く。区切りは、列の順に、少しずつ手前に置く（後の図形が上）。区切りのエンティティは、種類ごとに使い回し、余ったものは隠す。 <!-- rule: sketch-draw.canvas-entity -->
- 文字の位置は、`gfx::Anchor` を Bevy の `Anchor` に直して合わせる。文字・画像の `Group` の変換は、エンティティの `Transform` の位置・回転・拡大・縮小にする（ゆがみ（せん断）は落とす）。画像は、アセットのパスとして読み込み（`AssetServer::load`）、読み込みが終わるまでは描かれない。 <!-- rule: sketch-draw.text-anchor -->
- 文字の `max_width` は `TextBounds` の幅、`align` は `TextLayout` のそろえ（`Start` は `Left`、`Center` は `Center`、`End` は `Right`。折り返しは `WordOrCharacter`）、`line_height` は `LineHeight::RelativeToFont` にする。 <!-- rule: sketch-draw.text-bounds -->
- 画像の `src` は `Sprite` の `rect`、`slice` は 9 枚までの `Sprite`（`gfx::Sprite::pieces`。画像の読み込みが終わってから描く）、`tint` と `alpha` は `Sprite` の `color`（`tint` の不透明度に `alpha` を掛けたもの）にする。幅・高さの片方だけが `None` なら、その辺は `src` の大きさ（`src` がなければ、読み込んだ画像の大きさ。読み込みが終わるまでは元の大きさで描く）にする。 <!-- rule: sketch-draw.image -->
- 切り抜きは、範囲（[packages/gfx.md](../../packages/gfx.md) の `Clip`。キャンバスの座標で、外側の切り抜きの範囲と重ねたもの）の大きさの画像（論理ピクセルに主の窓の拡大率を掛けた画素の数）に、切り抜きの中の図形を、切り抜きごとのカメラ（`Camera2d`。描く先はその画像、背景は透明）で描き、その画像を範囲の位置に `Sprite`（`SketchClip`）で描く。中の図形のエンティティは、切り抜きごとの描画のレイヤー（`RenderLayers`。`CLIP_LAYERS_START`（64）から順に、切り抜きのエンティティを作るときに 1 つ取る）に置く。カメラの順番（`order`）は、入れ子の深さが 1 の切り抜きで -1、深くなるほど 1 ずつ小さい（内側を先に描く）。範囲の幅か高さが 0 の切り抜きは、中も含めて描かない。使わなくなった切り抜きは、隠してカメラを止める。ゲームのカメラが拡大するときは、切り抜きの中はその画像を引き伸ばして描く。 <!-- rule: sketch-draw.clip -->
- `Clip` の中の `Clear` は、切り抜きをそこで区切り、キャンバスの全体を塗る（後ろの図形は、同じ範囲の新しい切り抜きで描く）。 <!-- rule: sketch-draw.clear-in-clip -->
- 座標は、台本の座標（左上が原点、y は下）を、キャンバスの中心が親のエンティティの位置（`Transform`。なければ原点）になるように置く。1 論理ピクセルは、Bevy のワールドの 1 単位。画面への拡大・縮小は、ゲームのカメラが決める。 <!-- rule: sketch-draw.coordinates -->
- 未指定の塗り（`fill` と `stroke` がどちらも `None` の `Paint`。[packages/gfx.md](../../packages/gfx.md)）は、白で塗る（輪郭は描かない）。未指定の線（透明で太さ 0 の `Stroke`）は白・太さ 1、未指定の色（透明の `Color`）の文字は白で描く。 <!-- rule: sketch-draw.unset-paint -->
- 大きさは、`frame::size` の値（呼ばれていなければ 640 × 480）。`Clear` は、キャンバスの範囲だけを塗る。範囲の外の図形も、切り取らずに描く（`Clip` の中は除く）。 <!-- rule: sketch-draw.size -->
- 半透明の色は、重ねた順に混ぜる。範囲外の成分（台本が型の値を直接作ったもの）は、0.0〜1.0 に収めてから使う。 <!-- rule: sketch-draw.alpha -->

### 10.11.5 文字の大きさの問い合わせ

- `SketchPlugin` は、フォント（`font`・`fonts`）の読み込みが終わると、そのフォントで文字を測るもの（`FontMeasure`。Bevy と同じ文字の配置の計算（parley）をする）を、`gfx::TextMeasurer` として、すべての実行の VM と、後から作る VM の設定（`VmConfig::host_data`）に貸す（毎フレーム、`YomiSet` の前）。`gfx::measure` は、それで測る。 <!-- rule: sketch-measure.fonts -->
- 名前のないフォント・知らない名前は既定のフォント（`font`）で測る。既定のフォントを指定していないとき、読み込みが終わる前は、測らずに見積もる（[packages/gfx.md](../../packages/gfx.md) の `gfx::measure`）。 <!-- rule: sketch-measure.unknown-font -->
- 測った箱は、Bevy の `Text2d` の箱と同じ（行の幅のうち最も広いもの、行の高さの合計。どちらも切り上げた論理ピクセル）。 <!-- rule: sketch-measure.same-box -->

### 10.11.6 フレームの入力の記録・再生・巻き戻し

```rust
use yomi_bevy::sketch::{FrameRecorder, SketchReplay, SketchRewind};

commands.spawn((YomiRunner::new().seed(7), FrameRecorder::default()));

// 1 秒（60 フレーム）戻す
rewinds.write(SketchRewind { runner, frames: 60 });
// 記録した入力で、最初からやり直す
let recording = recorder.recording();
replays.write(SketchReplay { runner, recording });
```

```rust
#[derive(Component, Default)]
pub struct FrameRecorder { /* … */ }

impl FrameRecorder {
    pub fn frames(&self) -> usize;              // 記録したフレームの数
    pub fn can_rewind(&self, frames: usize) -> bool;
    pub fn is_replaying(&self) -> bool;         // 記録した Tick を渡している途中か
    pub fn recording(&self) -> FrameRecording;
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FrameRecording {
    pub seed: u64,          // 実行の乱数の種
    pub start: String,      // 開始ラベル
    pub ticks: Vec<Tick>,   // フレームごとに渡した frame::Tick
}

#[derive(Message)]
pub struct SketchRewind { pub runner: Entity, pub frames: usize }

#[derive(Message)]
pub struct SketchReplay { pub runner: Entity, pub recording: FrameRecording }
```

- **記録**：`FrameRecorder` を付けた実行は、`frame::next`・`frame::tick` を再開するフレームごとに、渡した `frame::Tick`（[10.11.3](#10113-入力)）を記録する。30 フレームごとに、再開の前に実行のセーブ（`YomiRunner::save`。[10.8](08-save.md)）を取り、最も新しい 120 個を持つ。`FrameRecorder` を付けない実行は、記録もセーブもしない。 <!-- rule: sketch-record.record -->
- **巻き戻し**：`SketchRewind` を受けると、記録を `frames` フレーム前（記録の先頭より前には戻らない）に戻す。その位置以前の最も新しいセーブをロードし（`YomiRunner::load`）、そのセーブの後の記録を捨て、セーブの位置から戻す位置までの記録した `Tick` を、次のフレームから 1 フレームに 1 つずつ、そのフレームの入力の代わりに渡す（`dt` も記録のもの）。渡し終えると、実際の入力に戻る。その位置以前のセーブがなければ何もしない（`can_rewind` が偽）。 <!-- rule: sketch-record.rewind -->
- **再生**：`SketchReplay` を受けると、実行の種と開始ラベルを `recording` のものにして最初からやり直し（`YomiRunner::restart`）、記録を空にして、`recording.ticks` を 1 フレームに 1 つずつ渡す。渡した `Tick` は、新しい記録になる。 <!-- rule: sketch-record.replay -->
- 記録した `Tick` を渡している間（`is_replaying`）は、Bevy の入力と経過時間を使わない。 <!-- rule: sketch-record.replaying-input -->
- ホストのロード（`YomiRunner::load`）とやり直し（`YomiRunner::restart`）は、記録とセーブを捨てる（巻き戻しのロードを除く）。ホットリロード（[10.7](07-hot-reload.md)）では捨てない。 <!-- rule: sketch-record.load-restart -->
- `FrameRecording` は `yomi_sketch::frame::FrameRecording` と同じ型である。`to_json`・`from_json` で、テストの `play::recorded` が読むファイルと同じ形で書き読みできる（[packages/play.md](../../packages/play.md) の「記録のファイル」）。 <!-- rule: sketch-record.recording-type -->
- `FrameRecorder` は、`Sketch` を持つ実行のエンティティに付ける。`SketchRewind`・`SketchReplay` が `FrameRecorder` のないエンティティを指すときは何もしない。 <!-- rule: sketch-record.recorder-where -->

### 10.11.7 画面の部品（`ui`）

```rust
use yomi_bevy::sketch::{SketchPlugin, SketchUiAction};

App::new()
    .add_plugins(DefaultPlugins)
    .add_plugins(
        YomiPlugin::new(|reg| {
            yomi_sketch::register(reg)?;
            yomi_ui::register(reg)
        })
        .script("menu.yomi"),
    )
    .add_plugins(SketchPlugin::default().ui_style(|name, state| match name {
        "gold" => Some(gold(state)),
        _ => None,
    }))
    .add_systems(Update, act);

fn act(mut actions: MessageReader<SketchUiAction>) {
    for a in actions.read() { /* a.runner, a.action */ }
}
```

- `ui`（[packages/ui.md](../../packages/ui.md)）も登録すると、`ui::show`・`ui::frame` で止まっている流れの木と、重ねた木（`ui::overlay`）を、毎フレーム、`YomiSet` の後で、キャンバスの図形の手前に描く。画面の大きさは、キャンバスの大きさ（[10.11.4](#10114-キャンバス)）。`frame` のコマンドを使わない台本にも、キャンバスを作る。 <!-- rule: sketch-ui.register -->
- `ui::graph` と `ui::link` は、`yomi-bevy` の feature `graph` を有効にすると使える（既定では無効）。線を描く用意は要らない。 <!-- rule: sketch-ui.graph-feature -->
- `ui::show`・`ui::frame` で止まっている流れが 2 つ以上あるときは、先に止まったものだけを見せて、残りは、それが済んでから見せる。 <!-- rule: sketch-ui.multiple-fibers -->
- 入力は、そのフレームの Bevy の入力（[10.11.3](#10113-入力)）を、`yomi_ui::UiInput` にしたもの。ホイールは、行単位なら 1 行を 100 論理ピクセルとし、ピクセル単位ならそのまま使う。`frame::next`・`frame::tick` で待つ流れにも、同じ入力を渡す。 <!-- rule: sketch-ui.input -->
- `ui::show` は出来事があれば、`ui::frame` は毎フレーム、次のフレームの `YomiSet` で再開する。`ui::frame` の `dt` は、`frame::next` と同じ（[10.11.2](#10112-フレームの進め方)）。重ねた木の `ui::action` を押すと、メッセージ `SketchUiAction { runner, action }` を出す。効果音などのために、合図（`yomi_ui::UiCue`）ごとに、メッセージ `SketchUiCue { runner, cue }` も出す。 <!-- rule: sketch-ui.show-and-frame -->
- `SketchPlugin::ui_style(関数)` で、見た目の名前と部品の状態から、見た目（`yomi_ui::Style`）を返す。`None` なら、テーマの見た目。`SketchPlugin::ui_theme(関数)` で、`ui::theme` の名前（まだなら `None`）から、テーマ（`yomi_ui::Theme`）を返す。`None` なら `yomi-ui` のテーマ。文字は `gfx::measure` と同じもの（[10.11.5](#10115-文字の大きさの問い合わせ)）で測り、画像の名前はアセットのパスとする。画像の読み込みやフォントの変化で大きさが変わると、配置を計算し直す。 <!-- rule: sketch-ui.style -->
- 文字の入力（`ui::text_input` など）にフォーカスがある間、IME を有効にし、候補の窓をカーソルの近くに出す。位置は `Sketch::ui_ime` で読める。経過時間（[10.11.2](#10112-フレームの進め方) と同じ）で、見た目の移り変わり・知らせ（`ui::toast`）・キーの繰り返しが進む。 <!-- rule: sketch-ui.text-focus -->
- `Sketch::ui` で、描いている図形を読める。フォーカス・送りの位置・開いている一覧は、セーブ（[10.8](08-save.md)）に入らない。 <!-- rule: sketch-ui.read-shapes -->
- 記録・再生・巻き戻し（[10.11.6](#10116-フレームの入力の記録再生巻き戻し)）は、`ui::show`・`ui::frame` に返したものを記録しない。再生でこれらに着くと、人の操作と時間で進む。 <!-- rule: sketch-ui.record -->
