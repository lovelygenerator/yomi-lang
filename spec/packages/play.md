# パッケージ `play`（yomi-sketch）

安定度：`experimental`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

テスト（`#[test]` のラベル。[language の 3.11](../language/03-items/11-tests.md)）の中から、毎フレーム動くゲームを進める停止型コマンド。テストは、ゲームを `spawn` で始め、入力を与えて進め、`assert` で状態を確かめる。

`yomi-std` の標準パッケージではない。台本では `use sketch::play` と書く。`frame`（[frame.md](frame.md)）の型を使うので、`frame` を先に登録する（`yomi_sketch::register` は、すべてをこの順で登録する）。状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。

## 例

```
use sketch::frame
use sketch::play

save var x: int = 0

label start {
  loop {
    let { input } = @frame::tick()
    if input.keys_down.contains("ArrowRight") {
      x = (x + 2).min(100)
    }
  }
}

#[test]
label the_player_stops_at_the_wall {
  spawn start()
  @play::frames(600, frame::Input { keys_down: ["ArrowRight"], .. })
  assert_eq(x, 100)
}

#[test(seed = 7)]
label random_keys_keep_the_player_inside {
  spawn start()
  for _ in 0..600 {
    let key = ["ArrowLeft", "ArrowRight"][random(0, 1)]
    @play::frame(frame::Input { keys_down: [key], .. })
    assert(x >= 0 && x <= 100)
  }
}
```

## コマンド

| コマンド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `play::frame` | `input: frame::Input` | なし | この入力で 1 フレーム進める |
| `play::frames` | `count: int`, `input: frame::Input` | なし | どのフレームも同じ入力で、`count` フレーム進める。負なら、止まらずに実行時エラー（`play.negative_count`）。`0` なら進めない |
| `play::recorded` | `name: str` | なし | 記録のファイル `tests/recordings/<name>.json` のフレームを、最後まで流す |

## 1 フレーム

- 1 フレームは、ほかの流れが待っている `frame::next`・`frame::tick` のすべてに同じ `frame::Tick` を渡し、すべての流れが次に止まるまで進めることである。`dt` は、`play::frame`・`play::frames` では `1/60`、`play::recorded` では記録の値。 <!-- rule: pkg-play.frame.answers-next -->
- コマンドは、最後のフレームのあと、すべての流れが次に止まってから、テストに戻る。`play::frame` のすぐ後ろの `assert` は、そのフレームのあとの状態を見る。 <!-- rule: pkg-play.frame.returns-after -->
- 1 フレームで、`flow::wait` で待つ流れの時計も `dt` だけ進む（[flow.md](flow.md) の仮想の時計）。残りがなくなった待ちは終わり、その流れは次に止まるまで進む。 <!-- rule: pkg-play.frame.flow-wait -->
- `play` のコマンドを待つ流れがなく、`flow::wait` を待つ流れがあれば、次の待ちが終わるまで時計を進める。テスト自身も `@flow::wait(2.0)` で待てる。この間、フレームは進まない。 <!-- rule: pkg-play.frame.no-waiter -->
- パッケージ `ui`（[ui.md](ui.md) の「テスト」）を足したホストでは、`ui::show`・`ui::frame` で見せている木にも、同じ入力を渡す。出来事を直接起こすには `ui::answer` を使う（1 フレームに数える）。 <!-- rule: pkg-play.frame.ui -->
- `frame::size` には、いつも答える（フレームに数えない）。 <!-- rule: pkg-play.frame.size -->
- どのコマンドも、履歴に残さない（[host の 2.4](../host/02-registry.md#24-登録の書き方) の `no_history`）。 <!-- rule: pkg-play.no-history -->
- 複数の流れが同時に `play` のコマンドで止まったら、先に止まったものから、1 つずつ最後まで進める。 <!-- rule: pkg-play.multiple-fibers -->
- **持たないもの**：テストから、ゲームのラベルのローカル変数は読めない。確かめる状態は、`save var` に置く（ほかのモジュールから読むには `pub`）。

次のとき、テストは、その停止点の位置の実行時エラーで失敗する。

- フレームを進めるときに、`frame::next`・`frame::tick`・`flow::wait`（と、足したパッケージの停止点）を待つ流れが 1 つもない（`play.nothing_waits`）。ゲームが途中で終わったことに気づくため。 <!-- rule: pkg-play.error.no-frame-waiter -->
- `frame`・`play`・`flow::wait` と、足したパッケージ（`TestOptions::player`）のほかの停止点に着いた、または `play` のコマンドと `flow::wait` を待つ流れがないのに `frame::next`・`frame::tick` を待っている（`play.unanswered`）。 <!-- rule: pkg-play.error.other-stop -->
- 1 つのテストで進めたフレームが上限を超えた（`play.too_many_frames`）。上限は、ホストが決める（既定は 100000）。 <!-- rule: pkg-play.error.max-frames -->
- 1 つのテストで終わった `flow::wait` が、同じ上限を超えた（`play.too_many_waits`）。 <!-- rule: pkg-play.error.max-waits -->

## 記録のファイル

```json
{ "seed": 7, "start": "main::start", "ticks": [{ "dt": 0.016, "input": { "keys_pressed": ["Space"] } }, { "dt": 0.017 }] }
```

- `seed`（0 以上の整数）は、記録した実行の乱数の種。`start` は、開始ラベルの名前で、省ける。テストは `start` を見ない（始めるのはテスト）。 <!-- rule: pkg-play.recording.seed -->
- `ticks` は、フレームごとの `frame::Tick`。値は、宣言ファイルの `default` と同じ書き方（[host の 2.8](../host/02-registry.md#28-宣言ファイル)）で、`dt`・`input` と、`input` のフィールドは省ける（既定値になる）。 <!-- rule: pkg-play.recording.ticks -->
- 記録の `seed` が、テストの種（`#[test(seed = …)]`。既定は `0`）と違えば、流さずに失敗する（`play.seed_mismatch`）。ファイルがなければ `play.recording_not_found`、形が違えば `play.invalid_recording`。 <!-- rule: pkg-play.recording.seed-mismatch -->
- Rust では、`yomi_sketch::frame::FrameRecording`（`seed`・`start`・`ticks`）の `to_json()` で書き、`from_json(&registry, 文字列)` で読む。yomi-bevy の `FrameRecorder::recording`（[host/10-bevy/11-sketch.md](../host/10-bevy/11-sketch.md)）が返すのも、この型である。 <!-- rule: pkg-play.recording.rust -->

## 走らせる（`run_test`）

`play` のコマンドに答えるのは、`run_test` だけである（`yomi test`・MCP の `test`・yomi-wasm の `runTests` が使う）。ほかのホストでは、知らない停止型コマンドとして扱う。独自のパッケージを使うゲームは、自分の登録表で呼ぶ。

```rust
use yomi_sketch::play::{TestOptions, run_test};

for test in program.tests() {
    let mut options = TestOptions::new()
        .recordings(|name| std::fs::read_to_string(format!("tests/recordings/{name}.json")).ok());
    let report = run_test(&program, &registry, test, &mut options);
    assert_eq!(report.error, None, "{}（{} フレーム）", test.name(), report.frames);
}
```

- `run_test` は、`fn` のテストもラベルのテストも走らせ、`TestReport`（`frames` は進めたフレームの数、`error` は失敗の `VmError`）を返す。 <!-- rule: pkg-play.rust.run-test -->
- `TestOptions`：`max_frames(数)`（既定は `MAX_FRAMES` の 100000）、`max_cost(数)`（[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限) の `max_cost_per_run`）、`recordings(関数)`（名前から記録の文字列。なければ、どの記録もない）、`step_rate(毎秒のステップの数)`（`flow::wait` を固定ステップで数える。`Option<StepRate>`。[packages/flow.md](flow.md)。`yomi test` は `yomi.toml` の値を渡す）、`draw(関数)`（`frame::next` で描いた図形を、フレームごとに受け取る）、`player(値)`（ほかのパッケージの停止点に答えるもの。トレイト `Player` の値で、`ui` には `yomi_ui::UiPlayer`。`yomi test`・MCP・yomi-wasm は渡す）。 <!-- rule: pkg-play.rust.options -->

## エラーコード

コマンドの実行時エラーは `command_failed`（[language の 13.8](../language/13-diagnostics/08-runtime-codes.md)）で、次のコードと引数を持つ（文面は持たない）。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `play.invalid_recording` | `name` | 記録のファイルの形が違う |
| `play.negative_count` | `count` | `play::frames` の数が負 |
| `play.nothing_waits` | なし | 次のフレームを待つ流れがない |
| `play.recording_not_found` | `name` | 記録のファイルがない |
| `play.seed_mismatch` | `name`, `recorded`, `seed` | 記録の種（`recorded`）とテストの種（`seed`）が違う |
| `play.too_many_frames` | `max` | 進めたフレームが上限を超えた |
| `play.too_many_waits` | `max` | 終わった `flow::wait` の数が上限を超えた |
| `play.unanswered` | `stop` | テストが答えられない停止点に着いた |
