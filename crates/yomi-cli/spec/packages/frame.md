# パッケージ `frame`（yomi-sketch）

毎フレーム描く使い方（スケッチ）のための、フレームの停止点。すべて停止型コマンド。時間を測るのも、描くのも、ホストである（host/01-execution.md の 1.3）。

`yomi-std` の標準パッケージではない。台本では `use sketch::frame` と書く。`gfx`（[gfx.md](gfx.md)）の型を使うので、`gfx` を先に登録する（`yomi_sketch::register` は、両方をこの順で登録する）。

状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。経過時間の合計やフレーム数が要るときは、台本がラベルのローカル変数に持つ（セーブに入る）。

| コマンド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `frame::size` | `width: int`, `height: int` | なし | 描く範囲の大きさ（論理ピクセル）をホストに伝える。1 以上でなければ、止まらずに実行時エラー（`frame.invalid_size`） |
| `frame::next` | `shapes: list<gfx::Shape>` | `frame::Tick` | `shapes` を描き、次のフレームまで止まる。戻り値は、前のフレームからの経過時間（秒）と、そのフレームの入力 |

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
}
struct frame::Tick { dt: float, input: frame::Input }
```

- `dt`：前のフレームからの経過時間（秒）。0 以上の有限の値。
- `mouse`：カーソルの位置（キャンバスの座標。左上が原点、y は下）。カーソルが窓の外なら `None`。キャンバスの外でも、窓の中なら位置を持つ（負の値や、大きさを超える値になる）。
- `mouse_down`・`mouse_pressed`・`mouse_released`：押している間・このフレームで押した・このフレームで離したマウスのボタン（`"left"`・`"right"`・`"middle"`）。
- `keys_down`・`keys_pressed`・`keys_released`：同じく、キー。名前は、W3C の `KeyboardEvent.code` の値（`"KeyA"`・`"Digit1"`・`"Space"`・`"Enter"`・`"ArrowLeft"`・`"ShiftLeft"` など）。キーボードの配列によらない、キーの位置の名前である。
- `text`：このフレームで入力された文字（配列と変換を通した文字）。
- `wheel`：このフレームのホイールの量（上が正。単位はホストが決める）。
- 各 `list<str>` の並びは、ホストが決める（台本は `contains` などで調べる）。

- `frame::next` は、履歴に残さない停止型コマンド（host/02-registry.md の 2.4 の `no_history`）である。止まっている間は、ほかの停止点と同じくセーブでき、再開すると、その記録は履歴から取り除かれる（host/04-save/ の 4.3）。
- ホストは、`frame::next` の `shapes` を描き、次のフレームで `frame::Tick`（経過時間と入力）を `Input::Return` で返す。`dt` は 0 以上の有限の値でなければならない。負の値は、`resume` が実行時エラー（`frame.negative_delta`）を返す（host/02-registry.md の `stop_validated`）。入力のない `Tick` は、`yomi_sketch::frame::Tick::idle(dt)` で作れる。
- ホストが、時間を止めたい・一定の刻みで進めたい（リプレイ・テスト）ときは、実際の時間ではなく、決めた値を返してよい。
- `frame::size` を呼ばないときの大きさは、ホストが決める。
- ロードしたとき、止まっていた `frame::next` の `shapes` は、いまの台本の `fn` で作り直される（host/04-save/ の 4.4）。
- 入力（マウス・キー）は、この版では扱わない。

## 使い方

```
use sketch::gfx
use sketch::frame

struct Ball { x: float, y: float, vx: float }

fn update(b: Ball, dt: float) -> Ball {
  return Ball { x: b.x + b.vx * dt, y: b.y, vx: b.vx }
}

fn draw(b: Ball) -> list<gfx::Shape> {
  return [gfx::clear(gfx::rgb(0.1, 0.1, 0.1)), gfx::circle(b.x, b.y, 20.0, gfx::fill(gfx::rgb(1.0, 1.0, 1.0)))]
}

label start {
  @frame::size(320, 240)
  let b = Ball { x: 0.0, y: 120.0, vx: 60.0 }
  while true {
    let { dt, input } = @frame::next(draw(b))
    b = update(b, dt)
    if input.mouse_pressed.contains("left") {
      b = Ball { x: b.x, y: b.y, vx: -b.vx }
    }
  }
}
```

- `let { dt, input } = …` は、構造体の分解（language/03-statements/ の 3.3）。`dt` だけ要るときは `let { dt } = …`。
- 状態（`b`）は、ラベルのローカル変数なので、`frame::next` で止まっている間にセーブ・ロールバックできる。
- 1 フレームの仕事は、`max_cost_per_run`（host/01-execution.md の 1.9）に数える。`run` は、フレームごとに呼ぶので、数はフレームごとに数え直す。

## エラーコード

コマンドの実行時エラーは、コード（`パッケージ名.エラー名`）と、名前つきの引数を持つ（文面は持たない。表示は、ホストの責務）。VM の実行時エラーとしては、`command_failed`（language/06-diagnostics/ の 6.6）で、`VmErrorKind::CommandFailed { code, args }` からコードと引数を取り出せる。位置は VM が付ける。小数の値は、文字列で渡す。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `frame.invalid_size` | `width`, `height` | `frame::size` の幅・高さが 1 未満 |
| `frame.negative_delta` | `value` | ホストが返した経過時間が負 |
