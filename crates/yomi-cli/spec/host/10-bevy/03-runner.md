## 10.3 実行（`YomiRunner`）

```rust
commands.spawn(YomiRunner::new().start("main::start").seed(7));
```

- `YomiRunner::config(cfg: VmConfig)` で、その実行だけの設定にする（プラグインの `.config` の代わりに使う。`start`・`seed`・`load_policy`・`persistent_data` の扱いは、プラグインの `.config` と同じ）。
- `YomiRunner::persistent(bytes: Vec<u8>)` で、その実行が最初に持つ永続データ（`save_persistent` で書き出したもの。host/04-save/ の 4.5）を渡す。アプリを起動し直したあと、クリアの記録・既読を戻すのに使う。読めない永続データ（形式の誤りなど）を渡した実行は、`YomiFailed` で止まる。永続データを持つ実行は、そのあとのロード・やり直しで、自分が持つ永続データを引き継ぐ（10.8。`persistent` で渡したものではなく、その時点のもの）。
- `YomiRunner::program(name)` で、使うプログラムを選ぶ（選ばなければ既定のプログラム）。実行を作るときに選び、あとから変えない。定義にない名前（または、台本のない既定のプログラム）を選んだ実行は、`YomiFailed` で止まる。
- `YomiRunner` を持つエンティティができると、その実行が使うプログラムが用意でき次第、`Vm` を作って、開始ラベル（既定は `start`。host/01-execution.md）から実行を始める。`start("")` の実行は、開始ラベルを持たず、待機中（10.3a）で作る。
- 実行は、`Update` の `YomiSet`（システムセット）の中で進める。1 フレームの中で、止まるところ（待ち）まで、次を繰り返す。`vm.run()` が返した結果に応じて、
  - `Yield::End`：`YomiEnded { runner }` を出して、実行を終える（`YomiRunner` は残る。`restart`・`load` で動かし直せる。待機中になり、`start_label` もできる）。
  - `Yield::Returned`：`YomiReturned { runner, value }` を出して、待機中に戻る（10.3a）。
  - `Yield::Stop`：コマンドの名前で分ける（下）。
  - 実行時エラー：`YomiFailed { runner, error }` を出して、実行を止める。
- 1 フレームで続ける回数は、`YomiPlugin::max_steps_per_frame`（既定 1000 回の `run`）まで。超えたら、続きは次のフレームにする。
- 停止型のコマンドは、次のように扱う。

| コマンド | 扱い |
| --- | --- |
| `flow::wait` | プラグインが待つ。時間は、Bevy の仮想時間（`Time<Virtual>`。一時停止・倍速に従う）で測る。経ったら再開する。`0` は、すぐ再開する |
| `event::wait` | プラグインが待つ。`YomiEvent`（10.5）が届くか、期限（`timeout`。仮想時間）が切れるまで待ち、`event::Outcome` で再開する |
| `.immediate` で指定したもの | `YomiCommand` を出して、**すぐ**、戻り値なし（`()`）で再開する（戻り値が `()` のコマンドだけ指定できる。違うとプラグインの組み立てで panic する） |
| それ以外（`flow::wait_input`・`input.*`・ゲームのコマンド） | `YomiCommand { runner, command, args, id }` を出して、**止まる**。ゲームが `YomiResume`（10.4）を出すまで待つ |

- メッセージは、停止点に着いたフレームの `YomiSet` の中で書く。ゲームのシステムは、`YomiSet` の後（`after`）で読めば、同じフレームで受け取れる。

## 10.3a ラベルを始める・`fn` を呼ぶ

ホストがフレームごとに台本を動かすときは、開始ラベルから動かす代わりに、待機中の実行でラベルを引数つきで始め、`fn` を呼んで値を受け取る（host/01-execution.md の 1.4b）。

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
| `start_label(&mut self, name: &str, args: Vec<Value>) -> Result<(), String>` | 待機中の実行で、ラベルを引数つきで始める。進めるのは、そのフレームの `YomiSet`（`YomiSet` の後で呼んだときは、次のフレーム）から。止まる所・コマンドの扱いは 10.3 と同じ |
| `start_label_entry(&mut self, label: &LabelEntry, args: Vec<Value>) -> Result<(), String>` | 名前を前もって解決した印で始める |
| `label_entry(&self, name: &str) -> Option<LabelEntry>`・`fn_entry(&self, name: &str) -> Option<FnEntry>` | いま使っているプログラムで、名前を前もって解決する（`Vm` がまだない・名前がないときは `None`） |
| `call_fn(&mut self, name: &str, args: Vec<Value>) -> Result<Value, String>` | 待機中か止まっている間に、`fn` を呼んで値を返す。実行は変わらない |
| `call_fn_entry(&mut self, f: &FnEntry, args: Vec<Value>) -> Result<Value, String>` | 名前を前もって解決した印で呼ぶ |

- エラー（`Vm` がまだない・待機中でない・名前がない・引数の誤り）は `Err` で、実行は変わらない。文面は、実行時エラーと同じ（`Vm` がないときは `the script has not started`）。`YomiFailed` は出さない。`call_fn` の中の実行時エラーも `Err` で、実行は止まらない。
- 印（`LabelEntry`・`FnEntry`）は、`YomiRunner::label_entry`・`fn_entry` で作る。ホットリロード（10.7）で差し替えたあとは、前のプログラムの印は使えない（`entry_not_found`）ので、作り直す。
- 始めたラベルの末尾（`return` を含む）で、`YomiReturned { runner, value }` を出して待機中に戻る。同じフレームの中で、もう一度 `start_label` できる（進むのは次のフレーム）。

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

- `YomiRunner::every_frame(label: &str) -> Self`：プラグインが、フレームごとに、`YomiSet` の中で、そのラベルを始める。開始ラベルは使わない（`start` の値は無視し、待機中で作る）。
- 引数は、同じエンティティの `YomiArgs(pub Vec<Value>)` の値（写し）。`YomiArgs` がなければ、引数なし。ゲームは、`YomiSet` の前（`before`）のシステムで書き換えれば、そのフレームの値で始まる。
- 始めるのは、そのフレームの初めに待機中（`is_idle`）のときだけ。前のフレームに始めたラベルが、コマンド・`flow::wait`・`event::wait` で止まっている間は、そのフレームは始めない（溜めない）。始めたフレームの中で、10.3 と同じく止まる所まで進め、末尾なら `YomiReturned` を出す。1 フレームに始めるのは 1 回まで。
- `end` のあと（`YomiEnded`）は、始めない。`restart`・`load` で、ふたたび始める。
- ラベルを始められないとき（名前がない・引数の誤り・ブロックを受け取るラベル）は、`YomiFailed { runner, error }` を出して、実行を止める（毎フレームの開始もやめる。`restart`・`load` で戻る）。
- `start_label` は、`every_frame` の実行でも使える（そのフレームの開始より先に始めたなら、そのフレームは始めない）。
