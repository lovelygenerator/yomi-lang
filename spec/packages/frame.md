# パッケージ `frame`（yomi-sketch）

安定度：`experimental`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

毎フレーム描く使い方（スケッチ）のための、フレームの停止点。すべて停止型コマンド。時間を測るのも、描くのも、ホストである（[host の 1.3](../host/01-execution/03-input.md)）。

`yomi-std` の標準パッケージではない。台本では `use sketch::frame` と書く。`gfx`（[gfx.md](gfx.md)）の型を使うので、`gfx` を先に登録する（`yomi_sketch::register` は、両方をこの順で登録する）。

状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。経過時間の合計やフレーム数が要るときは、台本がラベルのローカル変数に持つ（セーブに入る）。

## 例

```
use sketch::gfx
use sketch::frame
use std::color

struct Ball { x: float, y: float, vx: float }

fn update(b: Ball, dt: float) -> Ball {
  return Ball { x: b.x + b.vx * dt, y: b.y, vx: b.vx }
}

fn draw(b: Ball) -> list<gfx::Shape> {
  return [gfx::clear(color::rgb(0.1, 0.1, 0.1)), gfx::circle(b.x, b.y, 20.0, gfx::fill(color::WHITE))]
}

label start {
  @frame::size(320, 240)
  let mut b = Ball { x: 0.0, y: 120.0, vx: 60.0 }
  while true {
    let { dt, input } = @frame::next(draw(b))
    b = update(b, dt)
    if input.mouse_pressed.contains("left") {
      b = Ball { x: b.x, y: b.y, vx: -b.vx }
    }
  }
}
```

- **補足**：状態（`b`）は、ラベルのローカル変数なので、`frame::next` で止まっている間にセーブ・ロールバックできる。
- 1 フレームの仕事は、`max_cost_per_run`（[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限)）に数える。`run` は、フレームごとに呼ぶので、数はフレームごとに数え直す。 <!-- rule: pkg-frame.cost-per-frame -->

## 型

```
struct frame::Input {
  mouse: Option<gfx::Point>,
  mouse_down: list<str>,
  mouse_pressed: list<str>,
  mouse_released: list<str>,
  keys_down: list<str>,
  keys_pressed: list<str>,
  keys_released: list<str>,
  text: str,
  wheel: float,
  pads_down: list<str>,
  pads_pressed: list<str>,
  pads_released: list<str>,
  left_stick: gfx::Point,
  right_stick: gfx::Point,
  preedit: str,
}
struct frame::Tick { dt: float, input: frame::Input }
```

- `dt`：前のフレームからの経過時間（秒）。0 以上の有限の値。 <!-- rule: pkg-frame.input.dt -->
- `mouse`：カーソルの位置（キャンバスの座標。左上が原点、y は下）。カーソルが窓の外なら `None`。キャンバスの外でも、窓の中なら位置を持つ（負の値や、大きさを超える値になる）。 <!-- rule: pkg-frame.input.mouse -->
- `mouse_down`・`mouse_pressed`・`mouse_released`：押している間・このフレームで押した・このフレームで離したマウスのボタン（`"left"`・`"right"`・`"middle"`）。 <!-- rule: pkg-frame.input.mouse-buttons -->
- `keys_down`・`keys_pressed`・`keys_released`：同じく、キー。名前は、W3C の `KeyboardEvent.code` の値（`"KeyA"`・`"Digit1"`・`"Space"`・`"Enter"`・`"ArrowLeft"`・`"ShiftLeft"` など）。キーボードの配列によらない、キーの位置の名前である。 <!-- rule: pkg-frame.input.keys -->
- `text`：このフレームで入力された文字（配列と変換を通した文字）。 <!-- rule: pkg-frame.input.text -->
- **ホストの責務**：`wheel`：このフレームのホイールの量（上が正。単位はホストが決める）。
- `pads_down`・`pads_pressed`・`pads_released`：つながっているゲームパッドの、押している間・このフレームで押した・このフレームで離したボタン（すべてのゲームパッドをまとめる）。名前は、ボタンの位置の名前：`"South"`・`"East"`・`"West"`・`"North"`（右側の 4 つ。下・右・左・上）、`"LeftTrigger"`・`"LeftTrigger2"`・`"RightTrigger"`・`"RightTrigger2"`、`"Select"`・`"Start"`・`"Mode"`、`"LeftThumb"`・`"RightThumb"`（スティックの押し込み）、`"DPadUp"`・`"DPadDown"`・`"DPadLeft"`・`"DPadRight"`。 <!-- rule: pkg-frame.input.pads -->
- `left_stick`・`right_stick`：スティックの傾き。`x`・`y` は -1 以上 1 以下で、右・下が正（キャンバスと同じ向き）。ゲームパッドがなければ (0, 0)。複数あれば、ホストが決めた 1 つ。 <!-- rule: pkg-frame.input.sticks -->
- `preedit`：IME で変換中の文字（未確定の文字）。変換中でなければ空。確定した文字は `text` に入る。IME は、`frame::next` の図形に `gfx::Shape::Ime` があるフレームの間だけ働く。 <!-- rule: pkg-frame.input.preedit -->
- **ホストの責務**：各 `list<str>` の並びは、ホストが決める（台本は `contains` などで調べる）。
- `frame::Input`・`frame::Tick` のフィールドは、どれも既定値（空の `list`・空の文字列・`0`・`None`・(0, 0)）を持つ。テスト（language の [3.11](../language/03-items/11-tests.md)）で入力を作るときは、`frame::Input::default()` や、書かなかったフィールドを既定値で埋める `frame::Input { keys_pressed: ["Space"], .. }`（language の [3.4](../language/03-items/04-structs-enums.md)）を使う。 <!-- rule: pkg-frame.input.defaults -->

- `frame::next` は、履歴に残さない停止型コマンド（[host の 2.4](../host/02-registry.md#24-登録の書き方) の `no_history`）である。止まっている間は、ほかの停止点と同じくセーブでき、再開すると、その記録は履歴から取り除かれる（[host の 4.3](../host/04-save/03-body.md)）。 <!-- rule: pkg-frame.next.no-history -->
- **ホストの責務**：ホストは、`frame::next` の `shapes` を描き、次のフレームで `frame::Tick`（経過時間と入力）を `Input::Return` で返す。`dt` は 0 以上の有限の値でなければならない。負の値は、`resume` が実行時エラー（`frame.negative_delta`）を返す（[host/02-registry.md](../host/02-registry.md) の `stop_validated`）。入力のない `Tick` は、`yomi_sketch::frame::Tick::idle(dt)` で作れる。
- **ホストの責務**：ホストが、時間を止めたい・一定の刻みで進めたい（リプレイ・テスト）ときは、実際の時間ではなく、決めた値を返してよい。
- `frame::tick` は、`frame::next` と同じく、履歴に残さない停止型コマンドで、ホストは次のフレームで `frame::Tick` を返す（`dt` の決まり・`frame.negative_delta` も同じ）。同じフレームで再開する流れには、`frame::next` を待つ流れも含めて、同じ `Tick` を返す。 <!-- rule: pkg-frame.tick -->

### 流れ（ファイバー）で使うとき

- **ホストの責務**：`frame::next` で同時に待てる流れ（[language の 11.4](../language/11-stops-fibers/04-fibers.md)）は、1 つだけ。描くのは 1 つの流れにまとめ、毎フレーム更新するだけのほかの流れは `frame::tick` で待つ。`frame::tick` は、何本の流れが同時に待ってもよい。
- **ホストの責務**：ほかの流れが `frame::next` で待っている間に、別の流れが `frame::next` で止まったときの扱いは、ホストが決める（yomi-bevy は、実行を止めてエラーを知らせる。[host/10-bevy/11-sketch.md](../host/10-bevy/11-sketch.md)）。
- **補足**：ほかの流れが描きたいもの（位置・状態）は、値にして描く流れに渡す（`join` の戻り値など）。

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
    let { dt } = @frame::next([gfx::circle(x, 120.0, 10.0, gfx::fill(color::WHITE))])
    x += 60.0 * dt
  }
}
```

- **補足**：`countdown` は描かずに毎フレーム時間を数え、描く流れ（本流）は `frame::next` で描く。同じフレームでは、どちらも同じ `dt` を受け取る。
- **ホストの責務**：`frame::size` を呼ばないときの大きさは、ホストが決める。
- **ホストの責務**：`frame::next` の図形に `gfx::Shape::Ime(位置)`（`gfx::ime(x, y)`）があれば、ホストは、次のフレームまで IME を有効にし、変換の候補をその位置（ふつうはカーソルの下）の近くに出す。なければ IME を無効にする（キーはそのまま `keys_*` と `text` に届く）。IME を持たないホストは、`Ime` を無視し、`preedit` をいつも空にする。
- ロードしたとき、止まっていた `frame::next` の `shapes` は、保存したときのまま戻る（[host の 4.6](../host/04-save/06-load.md)）。いまの台本の `fn` で描くのは、次のフレームから。リロードでは、すぐ作り直す。 <!-- rule: pkg-frame.after-load -->

## コマンド

| コマンド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `frame::size` | `width: int`, `height: int` | なし | 描く範囲の大きさ（論理ピクセル）をホストに伝える。1 以上でなければ、止まらずに実行時エラー（`frame.invalid_size`） |
| `frame::next` | `shapes: list<gfx::Shape>` | `frame::Tick` | `shapes` を描き、次のフレームまで止まる。戻り値は、前のフレームからの経過時間（秒）と、そのフレームの入力 |
| `frame::tick` | なし | `frame::Tick` | 描かずに、次のフレームまで止まる。戻り値は `frame::next` と同じ |

## エラーコード

コマンドの実行時エラーは、コード（`パッケージ名.エラー名`）と、名前つきの引数を持つ（文面は持たない。表示は、ホストの責務）。VM の実行時エラーとしては、`command_failed`（[language の 13.8](../language/13-diagnostics/08-runtime-codes.md)）で、`VmErrorKind::CommandFailed { code, args }` からコードと引数を取り出せる。位置は VM が付ける。小数の値は、文字列で渡す。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `frame.invalid_size` | `width`, `height` | `frame::size` の幅・高さが 1 未満 |
| `frame.negative_delta` | `value` | ホストが返した経過時間が負 |
