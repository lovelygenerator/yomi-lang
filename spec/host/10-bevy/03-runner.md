## 10.3 実行（`YomiRunner`）

```rust
commands.spawn(YomiRunner::new().start("main::start").seed(7));
```

- `YomiRunner::config(cfg: VmConfig)` で、その実行だけの設定にする（プラグインの `.config` の代わりに使う。`start`・`seed`・`load_policy`・`persistent_data` の扱いは、プラグインの `.config` と同じ）。 <!-- rule: bevy-runner.config -->
- `YomiRunner::persistent(bytes: Vec<u8>)` で、その実行が最初に持つ永続データ（`save_persistent` で書き出したもの。[4.5](../04-save/05-persistent.md)）を渡す。アプリを起動し直したあと、クリアの記録・既読を戻すのに使う。読めない永続データ（形式の誤りなど）を渡した実行は、`YomiFailed` で止まる。永続データを持つ実行は、そのあとのロード・やり直しで、自分が持つ永続データを引き継ぐ（[10.8](08-save.md)。`persistent` で渡したものではなく、その時点のもの）。 <!-- rule: bevy-runner.persistent -->
- `YomiRunner::program(name)` で、使うプログラムを選ぶ（選ばなければ既定のプログラム）。実行を作るときに選び、あとから変えない。定義にない名前（または、台本のない既定のプログラム）を選んだ実行は、`YomiFailed` で止まる。 <!-- rule: bevy-runner.program -->
- `YomiRunner` を持つエンティティができると、その実行が使うプログラムが用意でき次第、`Vm` を作って、開始ラベル（既定は `start`。[host/01-execution/](../01-execution/README.md)）から実行を始める。`start("")` の実行は、開始ラベルを持たず、待機中（[10.3a](#103a-ラベルを始めるfn-を呼ぶ)）で作る。 <!-- rule: bevy-runner.spawn -->
- 実行は、`Update` の `YomiSet`（システムセット）の中で進める。1 フレームの中で、止まるところ（待ち）まで、次を繰り返す。`vm.run()` が返した結果に応じて、
  - `Yield::End`：`YomiEnded { runner }` を出して、実行を終える（`YomiRunner` は残る。`restart`・`load` で動かし直せる。待機中になり、`start_label` もできる）。 <!-- rule: bevy-runner.result.end -->
  - `Yield::Returned`：`YomiReturned { runner, value }` を出して、待機中に戻る（[10.3a](#103a-ラベルを始めるfn-を呼ぶ)）。 <!-- rule: bevy-runner.result.returned -->
  - `Yield::Stop`：待っている停止点（`vm.waiting()`。ファイバーがあれば複数。[language の 11.4](../../language/11-stops-fibers/04-fibers.md)）のうち、まだ扱っていないものを、流れの番号の順に、コマンドの名前で分ける（下）。すぐ再開したものがあれば、続けて `run` する。 <!-- rule: bevy-runner.result.stop -->
  - 実行時エラー：`YomiFailed { runner, error }` を出して、実行を止める。 <!-- rule: bevy-runner.result.failed -->
  - どの結果でも、実行時エラーで終わった流れ（`vm.failed_fibers()`）ごとに、`YomiFiberFailed { runner, fiber, error }` を先に出す。 <!-- rule: bevy-runner.fiber-failures -->
  - どの結果でも、コマンドの警告（`vm.command_warnings()`）ごとに、`YomiCommandWarning { runner, warning }` を先に出す。 <!-- rule: bevy-runner.command-warnings -->
- 1 フレームで続ける回数は、`YomiPlugin::max_steps_per_frame`（既定 1000 回の `run`）まで。超えたら、続きは次のフレームにする。 <!-- rule: bevy-runner.max-steps -->
- 停止型のコマンドは、次のように扱う。 <!-- rule: bevy-runner.stop-commands -->

| コマンド | 扱い |
| --- | --- |
| `flow::wait` | プラグインが待つ。時間は、Bevy の仮想時間（`Time<Virtual>`。一時停止・倍速に従う）で測る。経ったら再開する。待ちは、フレームごとに経過時間を引いて数え、0 以下になったフレームで再開する（超えた分は次の待ちに持ち越さない。`flow::wait` を繰り返すと、1 回ごとに 1 フレーム未満ずつ遅れる。一定の間隔が要るときは、固定ステップで数える。下の「固定ステップの待ち」）。`0` は、すぐ再開する |
| `event::wait` | プラグインが待つ。`YomiEvent`（[10.5](05-events.md)）が届くか、期限（`timeout`。仮想時間）が切れるまで待ち、`event::Outcome` で再開する |
| `.immediate` で指定したもの | `YomiCommand` を出して、**すぐ**、戻り値なし（`()`）で再開する（戻り値が `()` のコマンドだけ指定できる。違うとプラグインの組み立てで panic する） |
| それ以外（`flow::wait_input`・`input.*`・ゲームのコマンド） | `YomiCommand { runner, command, args, id, fiber }` を出して、**止まる**。ゲームが `YomiResume`（[10.4](04-messages.md)）を出すまで待つ |

- 待っている流れは、フレームごとに、待った時間（仮想時間）を `Vm::set_waited` で VM に記録する（セーブに入る。[10.8](08-save.md)）。 <!-- rule: bevy-runner.wait.elapsed -->
- 待ちは、流れごとに持つ。流れが取り消されたら（`select` の選ばれなかった腕など）、その待ちも捨てる。ある流れの待ちが済めば、その流れだけを `resume_fiber` で再開し、ほかの流れは待ったままにする。同じフレームで済んだ待ちは、流れの番号の順に再開する（固定ステップのときは、下の順）。1 つの `YomiEvent` は、その名前を待つすべての流れを再開する。 <!-- rule: bevy-runner.wait.per-fiber -->

**固定ステップの待ち**（`YomiPlugin::steps_per_second(n)`、または設定の `VmConfig::step_rate`）

`flow::wait` と `event::wait` の期限を、フレームの経過時間ではなく、ステップの回数で数える（[packages/flow.md](../../packages/flow.md) の「固定ステップで数える」）。

```rust
YomiPlugin::new(|_| Ok(())).script("scripts/main.yomi").steps_per_second(60)
```

- 実行ごとに、仮想時間（`Time<Virtual>`）の経過を貯め、`1 / n` 秒たまるごとに 1 ステップ進める。1 フレームで進むのは 0 回のことも、2 回以上のこともある。1 ステップに満たない余りは、次のフレームへ持ち越す（貯めた時間は整数で持ち、誤差が出ない）。 <!-- rule: bevy-fixed-step.accumulate -->
- 1 ステップごとに、待っているすべての流れの待ちを 1 つ減らし、0 になった流れを、止まった順に 1 つずつ再開して、次の待ちまで進める（道具の仮想の時計と同じ順）。そこで始まった待ちは、次のステップから数える。待ちが終わる順は、フレームの速さによらない。 <!-- rule: bevy-fixed-step.per-step -->
- そのフレームに届いた `YomiResume`・`YomiEvent` は、そのフレームの最初のステップと一緒に渡す。イベントが届いた `event::wait` は、同じステップで期限が切れても、イベントで再開する。 <!-- rule: bevy-fixed-step.messages -->
- 実行が始まった・ロードしたフレームの経過時間は、数えない。余りはセーブに入らない（1 ステップ未満）。 <!-- rule: bevy-fixed-step.first-frame -->
- 1 フレームで続ける回数（`max_steps_per_frame`）は、そのフレームのすべてのステップを合わせて数える。超えたら、残りのステップは次のフレームで進める。 <!-- rule: bevy-fixed-step.max-steps -->
- **補足**：仮想時間が 1 フレームで進む長さの上限は、Bevy の `Time<Virtual>::max_delta`（既定 0.25 秒）で決まる。超えた分は進まないので、待ちは実時間では長くなる。
- `frame::next`・`frame::tick` の `dt` は変わらない（[10.11](11-sketch.md) の `SketchPlugin::fixed_step`）。 <!-- rule: bevy-fixed-step.frame-dt -->

- メッセージは、停止点に着いたフレームの `YomiSet` の中で書く。ゲームのシステムは、`YomiSet` の後（`after`）で読めば、同じフレームで受け取れる。 <!-- rule: bevy-runner.message-set -->

## 10.3a ラベルを始める・`fn` を呼ぶ

ホストがフレームごとに台本を動かすときは、開始ラベルから動かす代わりに、待機中の実行でラベルを引数つきで始め、`fn` を呼んで値を受け取る（[1.4b](../01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）。

```rust
commands.spawn(YomiRunner::new().start(""));

fn update(mut runners: Query<&mut YomiRunner>, pad: Res<Pad>) {
    for mut r in &mut runners {
        if r.is_idle() {
            let _ = r.start_label("main::update", vec![pad.into_value()]);
        }
        let _ = r.call_fn("main::draw", vec![]);
    }
}
```

| メソッド | 内容 |
| --- | --- |
| `every_frame(self, label: &str) -> Self` | 毎フレーム始めるラベル（下の「毎フレーム始めるラベル」） |
| `is_idle(&self) -> bool` | 待機中か。`Vm` ができていて、何も実行していない（`start("")` で作った直後、ラベルの末尾・`end` のあと、待機中のセーブをロードしたあと） |
| `start_label(&mut self, name: &str, args: Vec<Value>) -> Result<(), String>` | 待機中の実行で、ラベルを引数つきで始める。進めるのは、そのフレームの `YomiSet`（`YomiSet` の後で呼んだときは、次のフレーム）から。止まる所・コマンドの扱いは [10.3](#103-実行yomirunner) と同じ |
| `start_label_entry(&mut self, label: &LabelEntry, args: Vec<Value>) -> Result<(), String>` | 名前を前もって解決した印で始める |
| `label_entry(&self, name: &str) -> Option<LabelEntry>`・`fn_entry(&self, name: &str) -> Option<FnEntry>` | いま使っているプログラムで、名前を前もって解決する（`Vm` がまだない・名前がないときは `None`） |
| `call_fn(&mut self, name: &str, args: Vec<Value>) -> Result<Value, String>` | 待機中か止まっている間に、`fn` を呼んで値を返す。実行は変わらない |
| `call_fn_entry(&mut self, f: &FnEntry, args: Vec<Value>) -> Result<Value, String>` | 名前を前もって解決した印で呼ぶ |

- エラー（`Vm` がまだない・待機中でない・名前がない・引数の誤り）は `Err` で、実行は変わらない。文面は、実行時エラーと同じ（`Vm` がないときは `the script has not started`）。`YomiFailed` は出さない。`call_fn` の中の実行時エラーも `Err` で、実行は止まらない。 <!-- rule: bevy-start-label.errors -->
- 印（`LabelEntry`・`FnEntry`）は、`YomiRunner::label_entry`・`fn_entry` で作る。ホットリロード（[10.7](07-hot-reload.md)）で差し替えたあとは、前のプログラムの印は使えない（`entry_not_found`）ので、作り直す。 <!-- rule: bevy-start-label.entries -->
- 始めたラベルの末尾（`return` を含む）で、`YomiReturned { runner, value }` を出して待機中に戻る。同じフレームの中で、もう一度 `start_label` できる（進むのは次のフレーム）。 <!-- rule: bevy-start-label.returned -->

### 毎フレーム始めるラベル（`every_frame`）

```rust
commands.spawn((YomiRunner::new().every_frame("main::update"), YomiArgs::default()));

fn read_pad(mut q: Query<&mut YomiArgs>, pad: Res<Pad>) {
    for mut a in &mut q {
        a.0 = vec![pad.into_value()];
    }
}
app.add_systems(Update, read_pad.before(YomiSet));
```

- `YomiRunner::every_frame(label: &str) -> Self`：プラグインが、フレームごとに、`YomiSet` の中で、そのラベルを始める。開始ラベルは使わない（`start` の値は無視し、待機中で作る）。 <!-- rule: bevy-every-frame.label -->
- 引数は、同じエンティティの `YomiArgs(pub Vec<Value>)` の値（写し）。`YomiArgs` がなければ、引数なし。ゲームは、`YomiSet` の前（`before`）のシステムで書き換えれば、そのフレームの値で始まる。 <!-- rule: bevy-every-frame.args -->
- 始めるのは、そのフレームの初めに待機中（`is_idle`）のときだけ。前のフレームに始めたラベルが、コマンド・`flow::wait`・`event::wait` で止まっている間は、そのフレームは始めない（溜めない）。始めたフレームの中で、[10.3](#103-実行yomirunner) と同じく止まる所まで進め、末尾なら `YomiReturned` を出す。1 フレームに始めるのは 1 回まで。 <!-- rule: bevy-every-frame.when -->
- `end` のあと（`YomiEnded`）は、始めない。`restart`・`load` で、ふたたび始める。 <!-- rule: bevy-every-frame.after-end -->
- ラベルを始められないとき（名前がない・引数の誤り・ブロックを受け取るラベル）は、`YomiFailed { runner, error }` を出して、実行を止める（毎フレームの開始もやめる。`restart`・`load` で戻る）。 <!-- rule: bevy-every-frame.cannot-start -->
- `start_label` は、`every_frame` の実行でも使える（そのフレームの開始より先に始めたなら、そのフレームは始めない）。 <!-- rule: bevy-every-frame.start-label -->
