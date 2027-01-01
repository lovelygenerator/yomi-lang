## 1.4 `run` と `resume` の規則

- `run` は、`Yield` を返すか、実行時エラーを返す。停止中に `run` を呼ぶと、エラー。 <!-- rule: run.result -->
- `resume` は、停止中にだけ呼べる。停止していないときに呼ぶと、エラー。 <!-- rule: resume.only-when-stopped -->
- `Yield::End`・`Yield::Returned` のあとに `run` を呼ぶと、エラー（`ended`）。続けるときは、`start_label` でラベルを始める（[1.4b](#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）。台本を最初から動かすときは、新しい `Vm` を作る（またはセーブから復元する）。 <!-- rule: run.after-end -->
- 同じ停止点に対して、`resume` を二度成功させることはできない。 <!-- rule: resume.once -->
- 流れが複数あるとき（[language の 11.4](../../language/11-stops-fibers/04-fibers.md)）、**停止中**は「動ける流れがなく、停止点で待っている流れがある」状態をいう。 <!-- rule: run.multiple-fibers -->
- `run` は、動ける流れがなくなるまで進め、待っている停止点のうち最も早く止まったものを返す。 <!-- rule: run.until-no-runnable -->
- `vm.resume_fiber(fiber, 入力)` は、その流れの停止点を再開する（入力の規則は [1.3](03-input.md) と同じ）。その流れが停止点で止まっていなければ `fiber_not_stopped`。再開したあとは、ほかの停止点が待っていても `run` を呼べる。`vm.resume(入力)` は、`vm.resume_fiber(current の流れ, 入力)` と同じ。 <!-- rule: resume-fiber.by-id -->
- `vm.waiting() -> Vec<Yield>` は、待っている停止点を止まった順に返す（すべて `Yield::Stop`）。`vm.fibers() -> Vec<FiberId>` は、生きている流れを返す（本流が先、あとは番号の順。終わったあとは空）。`vm.fiber_state(fiber) -> Option<FiberState>` は各流れの実行・待ち状態（`Running` / `Ready` / `Stopped` / `Joining` / `Receiving` / `Sending` / `Selecting`）を返す。`vm.cancel_fiber(fiber) -> Result<bool, VmError>` は本流以外の流れと、その流れが始めた流れを、ホストから直接取り消す（範囲と順は `f.cancel()` と同じ。`defer` がある流れは、次の `run()` で後片付けをする。すでに終わった流れ・取り消した流れでは `false`）。取り消した流れは、`defer` のほかは、そのあと動かない。ほかに動ける流れも待っている停止点もないとき、次の `run()` は `deadlock` になる（それまでにホストが `send_channel` などで動けるようにした流れがあれば、その流れを進める）。 <!-- rule: vm-waiting.order -->
- `vm.cancelled_fibers() -> &[FiberId]` は、直前の `run`・`resume`・`jump_label` の間に、停止点（`Yield::Stop`）で待っていた状態から取り消された流れ（`cancel`・本流の終わり・`jump_label` による取り消し）の番号を返す。`join`・`recv`・`select`・`send` で待っていた流れや、まだ停止していない流れは含まない。次の `run`・`resume` の始めとロード・スナップショットの復元のあとで空になり、セーブには含めない（`package_cues` と同じ寿命）。 <!-- rule: vm-fibers.cancelled -->
- `vm.failed_fibers() -> &[FiberFailure]` は、直前の `run`・`resume`・`jump_label` の間に、実行時エラーで終わった流れ（[language の 11.4](../../language/11-stops-fibers/04-fibers.md) の「失敗」）を、起きた順に返す。`FiberFailure` は、流れの番号 `fiber: FiberId` と、位置を持つエラー `error: VmError`。`join` されたかどうかに関わらず、すべて入る。1 つの流れにつき 1 つ（最初のエラー）で、取り消された流れの `defer` で起きたエラーも入る。寿命は `cancelled_fibers` と同じ（次の `run`・`resume` の始めとロード・復元のあとで空。セーブに含めない）。`run` がエラーを返したあとも読める（流れの失敗のあとで、`deadlock` などになったとき）。 <!-- rule: vm-fibers.failed -->
- `vm.command_warnings() -> &[CommandWarning]` は、直前の `run`・`resume`・`jump_label` の間にコマンドが残した警告（[3.3](../03-packages.md#33-コマンドから見える状態) の `Ctx::warn`）を、起きた順に返す。警告は、台本を止めない。`CommandWarning` は、流れの番号 `fiber: FiberId`・コード `code`・名前つきの引数 `args`（`VmErrorKind::CommandFailed` と同じ形）と、コマンドを呼んだ位置 `module`・`function`・`line`（`Ctx::caller` と同じ）を持つ。`w.to_error() -> VmError` は、同じ内容を `VmErrorKind::CommandFailed` のエラーの形にする（位置と文面を、エラーと同じ道具で出すとき）。
  - 寿命は `failed_fibers` と同じ（次の `run`・`resume` の始めとロード・復元のあとで空。セーブ・スナップショットに含めない）。`run` がエラーを返したあとも読める。台本からは見えない。 <!-- rule: vm-fibers.events.lifetime -->
  - 持つのは 1024 件まで。超えると古いものから捨て、捨てた数を `vm.command_warnings_dropped() -> u64` が返す（寿命は同じ）。 <!-- rule: vm-fibers.events.limit -->
- `vm.fiber_info(fiber) -> Option<FiberInfo>` は、生きている流れの、始めた流れ `parent`（終わっていても、その番号。本流では `None`）・`module`・`label` を返す。`label` は始めたラベル（本流では、呼び出しの段の一番下のラベル）。`select` の腕の停止型コマンドを待つ流れ（[language の 11.6](../../language/11-stops-fibers/06-select.md)）は `arm` が `true` で、`label` は `select` を書いたラベル。 <!-- rule: vm-fibers.info -->
- `vm.fiber_events() -> &[FiberEvent]` は、直前の `run`・`resume`・`jump_label` の間に始まった流れと終わった流れを、起きた順に返す。`VmConfig::record_fibers` が `true` のときだけ記録する（既定は `false` で、常に空）。
  - `FiberEvent::Started(FiberInfo)`：`spawn` した（または `select` の腕が待ち始めた）。 <!-- rule: vm-fibers.events.started -->
  - `FiberEvent::Ended { fiber, how }`：流れが終わった。`defer` があれば、動き終わったあと。1 つの流れにつき 1 度だけ出る。`how` は `FiberEnd::Returned(値)`・`Cancelled`（本流が先に終わったときと `jump_label` を含む）・`Failed(実行時エラーのコード)`。 <!-- rule: vm-fibers.events.ended -->
  - 本流の出来事は出ない（終わりは `Yield` で分かる）。寿命は `cancelled_fibers` と同じで、`vm.cancel_fiber` で終わった流れも、次の `run`・`resume` までに読む。時刻は持たないので、要るホストが `run` のあとで付ける。 <!-- rule: vm-fibers.events.no-main -->
- `vm.stop_error(fiber, error: CommandError) -> VmError` は、流れ `fiber` が待っている停止点で起きた `error` を、その位置（モジュール・ラベル・行）を付けた実行時エラーにして返す。答えられない停止点を、ホストが失敗として知らせるために使う。VM は変わらない（続けられる）。停止点で待っていない流れなら、位置を付けない。 <!-- rule: vm-fibers.stop-error -->
- `vm.send_channel(channel: ChannelId, value: Value) -> Result<(), VmError>` は、指定したチャネルへ待たずに値を送る（深さ・有限浮動小数・要素型を検査する）。閉じた（または破棄された）チャネルは `channel_closed`、満杯の容量つきチャネルは `channel_full`、型不一致は `bad_input`（VM は変わらない）。`vm.close_channel(channel)` はチャネルを閉じる（ブロードキャストは全購読者も閉じる）。`vm.try_recv_channel(channel) -> Result<Option<Value>, VmError>` は待たずに 1 件取り出す（空・閉じ済みは `Ok(None)`）。状態確認用に `vm.channel_len(channel)`・`vm.channel_capacity(channel)`・`vm.channel_is_full(channel)`・`vm.channel_is_closed(channel)`・`vm.channel_lagged(channel)` がある。これらの操作で `recv`・`select`・`send` 待ちの流れが動けるようになったときは、停止中であっても `vm.run()` が `already_stopped` にならず、その流れを進める。 `channel_lagged` は非推奨で、`broadcast` と一緒に 1.0 の前になくなる。 <!-- rule: vm-fibers.send-channel -->
- `vm.set_waited(fiber, 時間: core::time::Duration)` は、その流れの停止点が待った時間（ホストの仮想時間。`flow::wait` で経った時間など）を記録する。セーブ・スナップショットに入り、ロード・`restore` のあとは `vm.waited(fiber)` で読める。ホストは、時間で終わる待ちを、ロードのあと続きから数えるのに使う（[1.10](10-time-io.md)）。コアは値を解釈しない。その流れが停止点で止まっていなければ `fiber_not_stopped`。 <!-- rule: vm-waited.set -->
- `vm.waited(fiber) -> Option<Duration>` は、その流れが今の停止点で記録した時間を返す（記録していなければ 0）。停止点で止まっていなければ `None`。再開すると、記録は消える（次の停止点では 0 から）。 <!-- rule: vm-waited.get -->
- `vm.step_rate() -> Option<StepRate>` は、`VmConfig::step_rate`（[1.9](09-limits.md#19-実行の上限)）を返す。`flow::wait` を数えるホストが、固定ステップで数えるかを知るために使う（[packages/flow.md](../../packages/flow.md)）。 <!-- rule: vm-waited.step-rate -->

## 1.4a 停止点の再取得

- `vm.current()` は、停止中の `Yield` を、そのまま返す（[4.6](../04-save/06-load.md)）。流れが複数あるときは、`run` が返したのと同じ「最も早く止まった停止点」（`resume_fiber` のあとは、再開した流れのもの）。 <!-- rule: vm-current.yield -->
- `vm.current_fiber() -> FiberId` は、`current()` の流れ（最後に止まった・一時停止した流れ。動いている間は、動いている流れ）を返す。流れが 1 つなら、常に `FiberId::MAIN`。 <!-- rule: vm-current.fiber -->
- `vm.refresh_current()` は、停止中だけ呼べる。今の差し替え表で、本文を作り直した `Yield` を返す（式は評価し直さない。[5.3](../05-texts.md#53-差し替え表と-vm)）。 <!-- rule: vm-current.refresh -->
- `vm.refresh_waiting()` は、停止中だけ呼べる。`waiting()` の停止点を、今の差し替え表で作り直して返す。 <!-- rule: vm-current.refresh-waiting -->
- `vm.set_texts(表)` は、いつでも呼べる。次の停止点から、差し替えが変わる（今の `Yield` は変わらない。[5.3](../05-texts.md#53-差し替え表と-vm)）。 <!-- rule: vm-current.set-texts -->
- `vm.stop_position()` は、今の停止点を作った行のソースの位置（モジュール・ラベル・行・桁）を返す（[13.3](../13-source-map.md#133-停止点の位置vmstop_position)）。`vm.stop_position_of(fiber)` は、その流れの停止点の位置を返す（停止点で止まっていなければ `None`）。 <!-- rule: vm-current.stop-position -->

## 1.4b 待機中・ラベルを始める・ラベルへ移る・`fn` を呼ぶ

ホストは、台本のラベルを引数つきで始め、`fn` を呼んで値を受け取れる（毎フレーム、`update(pad)` を実行し、`draw()` の値を描く、など）。

```rust
impl Vm {
    fn start_label(&mut self, name: &str, args: Vec<Value>) -> Result<(), VmError>;
    fn call_fn(&mut self, name: &str, args: Vec<Value>) -> Result<Value, VmError>;
    fn is_idle(&self) -> bool;
    fn start_label_entry(&mut self, label: &LabelEntry, args: Vec<Value>) -> Result<(), VmError>;
    fn jump_label(&mut self, name: &str, args: Vec<Value>) -> Result<(), VmError>;
    fn jump_label_entry(&mut self, label: &LabelEntry, args: Vec<Value>) -> Result<(), VmError>;
    fn call_fn_entry(&mut self, f: &FnEntry, args: Vec<Value>) -> Result<Value, VmError>;
    fn program(&self) -> &Program;
}
impl Program {
    fn label_entry(&self, name: &str) -> Option<LabelEntry>;
    fn fn_entry(&self, name: &str) -> Option<FnEntry>;
    fn value_from_json(&self, ty: &Ty, json: &str) -> Result<Value, DeclError>;
    fn tests(&self) -> &[TestInfo];
    fn random_draws(&self, f: &FnEntry, registry: &Registry) -> Vec<RandomDraw>;
}
impl TestInfo {
    fn name(&self) -> &str;                // モジュール名::名前
    fn is_label(&self) -> bool;            // ラベルか（違えば fn）
    fn seed(&self) -> u64;                 // 乱数の種（既定は 0）
}
impl LabelEntry {                          // FnEntry も同じ
    fn params(&self) -> &[Ty];             // 引数の型
    fn required(&self) -> usize;           // 省けない（既定値のない）引数の数
}
#[non_exhaustive]
pub struct RandomDraw {
    pub name: String,                      // 引くもの：`random` など組み込みの名前か、コマンドの正式名（`rand::between_int`）
    pub module: String,                    // 台本のモジュール
    pub unit: String,                      // 書いてある `fn`（ラムダ式は、書いてある `fn` かラベル）
    pub line: u32,                         // 行（1 始まり）
}
```

- **待機中**：VM が、何も実行していない状態。`Vm::new` で作ってまだ `run` していないとき（`VmConfig::start` が空なら、開始のラベルがなくても作れて、`start_label` を呼ぶまで `run` は `ended`）、`Yield::End`・`Yield::Returned` を返したあと、待機中のセーブ（下）をロードしたとき。`is_idle()` で調べられる。停止中・実行時エラーのあとは、待機中ではない。 <!-- rule: vm-idle.state -->
- **`start_label`**：待機中にだけ呼べる（ほかは `not_idle`。VM は変わらない）。`name` は `モジュール名::ラベル名`。次の `run` から、そのラベルを、`call` と同じく引数を渡して実行する（コールスタックは、そのラベルだけ）。ラベルの中の停止点では、いつもの `Yield::Stop` を返し、`resume` で続ける。ラベルの末尾・呼び出し元のない `return` で `Yield::Returned`、`end` で `Yield::End` を返して、待機中に戻る。`jump` で移った先のラベルの末尾も、同じく `Returned`（戻り値はない。`Value::Unit`）。
  - まだ `run` していない VM に呼ぶと、開始のラベルの代わりに、そのラベルから始める。 <!-- rule: start-label.before-run -->
  - 引数は、ラベルの引数の型に合っていなければならない。既定値のある末尾の引数は、省ける。数が合わなければ `arg_count`、型が合わなければ `arg_mismatch`、ラベルがなければ `entry_not_found`、ブロックを受け取るラベル（[language の 10.3](../../language/10-labels.md#103-ブロックを受け取るラベル)）は `entry_not_callable`（`reason` は `yields`）。どれも VM は変わらない。 <!-- rule: start-label.args -->
  - `visited`（[language の 11.3](../../language/11-stops-fibers/03-seen.md)）は、ラベルに入ったときに記録する（`call` と同じ）。 <!-- rule: start-label.visited -->
- **`tests`**：プログラムのテスト（[language の 3.11](../../language/03-items/11-tests.md)）の `fn` とラベルを、走らせる順（モジュールの名前の順、同じモジュールでは宣言の順）に返す。依存のパッケージ（[3.1a](../03-packages.md#31a-パッケージのソース)）のモジュールのテストは含まない。ホストは、テストごとに、開始のラベルを持たない新しい VM（乱数の種は `seed()`）を作り、`fn` は `call_fn(パス, vec![])` で呼び、ラベルは `start_label(パス, vec![])` で始めて停止点に答える。`Ok` なら成功、`Err`（ラベルでは、`failed_fibers` に入った流れの失敗も）なら失敗。両方を走らせる関数が `yomi_sketch::play::run_test`（[packages/play.md](../../packages/play.md)）である。`yomi test`（[6.17](../06-cli/17-test.md)）・MCP の `test`・`yomi-wasm` の `Program.runTests`（[16-wasm.md](../16-wasm.md)）は、この手順で走らせる。 <!-- rule: vm-tests.list -->
- **`jump_label`**：今の停止点とコールスタックを捨てて、`start_label` する。`start_label` との違いは、停止中にも呼べることだけ（画面のボタンなどで、どの停止点からでも決まったラベルへ移るときに使う）。
  - 本流でない流れ（[language の 11.4](../../language/11-stops-fibers/04-fibers.md)）は、すべて取り消す。移った先のラベルは本流で動く。 <!-- rule: jump-label.cancels-fibers -->
  - 捨てる流れ（本流と、取り消した流れ）の、着いている `defer`（[language の 5.6](../../language/05-statements/06-defer.md)）は、次の `run` の先頭で動く。順は `cancel` と同じで、後から始めた流れが先、本流が最後。すべて動き終わってから、移った先のラベルの最初の命令へ進む。`jump_label` そのものは、台本を実行しない。
    - `defer` の本体のコマンドは、その `run` の中で、いつもどおりホストに届く。仕事の量（`max_cost_per_run`）も、その `run` で数える。`jump_label` のあと、次の `run` までは、後片付けはまだ済んでいない。 <!-- rule: jump-label.defer.commands -->
    - `defer` の本体で実行時エラーになったら、その本体の残りを捨てて、次の `defer` へ進む。捨てた本流の `defer` のエラーも同じで、台本全体は止まらない。エラーは `failed_fibers` に入る（本流のものは、`fiber` が `FiberId::MAIN`）。台本全体を止めるエラー（[language の 11.4](../../language/11-stops-fibers/04-fibers.md) の「失敗」）は、ここでも全体を止める。 <!-- rule: jump-label.defer.runtime-error -->
    - `cancelled_fibers` は、`jump_label` の直後から読める。`fiber_events` の終わりの出来事は、`defer` が動き終わったとき（次の `run` の中）に出る。 <!-- rule: jump-label.defer.cancelled-fibers -->
  - 呼べるのは、待機中と停止中。ほか（`resume`・`start_label`・`jump_label` のあとで、まだ `run` していないとき、デバッガの一時停止中。[host/09-debug.md](../09-debug.md)）は `not_idle`、実行時エラーのあとは `poisoned`。 <!-- rule: jump-label.when -->
  - 今の停止点には答えない（`resume` しない）。`call` で積まれたコールスタックと、今のラベルのローカル変数も捨てる（台本の `jump` と違い、移った先の `return` は、元の `call` へ戻らない）。 <!-- rule: jump-label.discards -->
  - 変数（`save var`・`persistent var`・ホストの変数）・パッケージの状態・乱数・履歴・通過済みの停止点・`visited`・`once_done` は、そのまま残す。捨てた停止点も、着いたときに履歴に記録したまま残る。 <!-- rule: jump-label.keeps -->
  - 引数・誤り・`visited` の記録・ラベルの末尾の `Yield::Returned`・`end` の `Yield::End` は、`start_label` と同じ。誤りのときは VM は変わらない（停止中なら、同じ停止点で止まったまま。`current()` も同じ。`defer` も動かない）。引数は、`jump_label` を呼んだときに決まる（`defer` が変数を変えても、渡した引数は変わらない）。`visited` は、`defer` のあと、ラベルに入るときに記録する。 <!-- rule: jump-label.same-as-start-label -->
  - 移る前の停止点へ戻れるようにするには、移る前に `snapshot` を取り、`restore` する（[1.8](08-save.md)）。`defer` が動く前の状態へ戻る。`jump_label` のあと、次の `run` までは、セーブもスナップショットも取れない（停止中でない）。 <!-- rule: jump-label.snapshot-to-return -->
- **`call_fn`**：待機中と停止中に呼べる（実行時エラーのあとは `poisoned`）。`name` は `モジュール名::名前` の `fn`。引数を渡して呼び、戻り値を返す（戻り値のない `fn` は `Value::Unit`）。
  - `fn` は、モジュール変数を読めるが書けない（[language の 3.1](../../language/03-items/01-functions.md)）ので、VM の状態は変わらない。乱数の状態は、呼ぶ前の状態に戻す（`random` を使う `fn` を何回呼んでも、台本の乱数の列は変わらない）。停止中の `current()` の値も変わらない。 <!-- rule: call-fn.no-state-change -->
  - 仕事の量（`max_cost_per_run`）・呼び出しの深さ・値の大きさの上限は、呼び出しごとに数える（`run` とは別に数える）。上限を超えたとき・`fn` の中の実行時エラーは、`Err` を返す。このとき VM は、呼ぶ前の状態のまま（`poisoned` にならない）。ただし `corrupt_program`（壊れたプログラム。[18.3](../18-compiled.md#183-読み込みの検査とエラー)）のあとは、`poisoned` になる。 <!-- rule: call-fn.limits -->
  - 引数の誤りは `start_label` と同じ（`arg_count`・`arg_mismatch`・`entry_not_found`）。型引数を持つ `fn` は呼べない（`entry_not_callable`。`reason` は `generic`）。書き換える引数（`&mut`。[language の 3.1](../../language/03-items/01-functions.md)）を持つ `fn` も呼べない（`entry_not_callable`。`reason` は `mut_ref`）。 <!-- rule: call-fn.arg-errors -->
- **名前を前もって解決する**：`start_label`・`jump_label`・`call_fn` は、呼ぶたびに名前を探す。毎フレーム呼ぶときは、`Program::label_entry`・`Program::fn_entry` で名前を 1 回だけ解決した印（`LabelEntry`・`FnEntry`）を作り、`start_label_entry`・`jump_label_entry`・`call_fn_entry` で呼ぶ。
  - 名前の書き方は `start_label`・`call_fn` と同じ。ない名前は `None`。型引数を持つ `fn`・書き換える引数を持つ `fn`・ブロックを受け取るラベルの印も作れ、使うと `entry_not_callable`。 <!-- rule: entry-handle.names -->
  - 振る舞いとエラーは、名前で呼ぶときと同じ。 <!-- rule: entry-handle.same-behavior -->
  - `params`・`required` で、引数の型と省けない引数の数を調べられる（外から受け取った値を、引数の型で読むときに使う）。 <!-- rule: entry-handle.params -->
- **VM のプログラム**：`Vm::program(&self) -> &Program` は、VM が動かしているプログラム（`reload` のあとは新しいもの）。印を作り直すときに使う。 <!-- rule: vm-program.accessor -->
- **JSON から引数を読む**（feature `json`）：`Program::value_from_json(ty: &Ty, json: &str) -> Result<Value, DeclError>` は、`Registry::value_from_json`（[2.8a](../02-registry.md#28a-宣言ファイルを足すadd_decls)）と同じ書き方で値を読む。名前の型は、プログラムの型（コンパイルに使った登録表の型と、台本で宣言した型）で探す。戻り値などを書き出すときは `Value::to_json`（同じ書き方。読み戻せる）。
  - 印は、解決した `Program` のコードを指す。VM の `Program` がそのコードを持たないとき（`reload` で別の `Program` にしたあと、別にコンパイルした `Program`）は `entry_not_found`（引数 `name` は印の名前）。`Program` の写し（`clone`）・`Arc` で共有した `Program` では使える。 <!-- rule: entry-handle.code-mismatch -->
- **`random_draws`**：`f` を呼んだときに VM の乱数（主の系列と名前つきの系列）を引きうる所の一覧。`call_fn` は乱数を元に戻すので、引く `fn` は、呼ぶたびに同じ値を返す。状態に入れた生成器（`rand::Rng`）から引く決まりのホストは、読み込むときに調べて断れる。
  - `f` が呼ぶ `fn`・メソッド・演算子の実装・ラムダ式と、値を比べる・並べる・文字列にするときに動く `eq`・`cmp`・`fmt` をたどる。空なら、`f` は引かない。 <!-- rule: random-draws.reach -->
  - 関数の値と `dyn` の値を呼ぶ所では、その型でありうるものをすべてたどる。実際には呼ばれないものが入ることはあるが、引く所は漏れない。 <!-- rule: random-draws.values -->
  - 引くものは、`random`・`random_float`・`list` の `shuffle`・`choose` と、乱数つき問い合わせ型のコマンド（[2.3](../02-registry.md)）。`rand::Rng` のメソッドは、VM の乱数を引かないので入らない。 <!-- rule: random-draws.what -->
  - パッケージのソースの中で引くときは、パッケージを呼んだ台本の行を場所にする。 <!-- rule: random-draws.package-line -->
  - 並びは、モジュールの順、その中は行の順。同じ所の同じ名前は 1 つにまとめる。 <!-- rule: random-draws.order -->
  - コマンドが乱数つきかは登録表で見分けるので、`registry` にはコンパイルに使ったものを渡す。登録表にないコマンドは、引くものとして入れる。 <!-- rule: random-draws.registry -->
- **待機中のセーブ**：待機中も `save`・`snapshot` できる。位置とコールスタックを持たず、変数（`save var`・ホストの変数）・パッケージの状態・`visited`・`once_done`・乱数・履歴を持つ（[4.3](../04-save/03-body.md) の `idle`）。ロードした VM は待機中になり、ホストは `start_label`・`call_fn` で続ける。 <!-- rule: vm-idle.save -->

```rust
let mut vm = Vm::new(program, &registry, VmConfig::default())?;
let update = program.label_entry("main::update").expect("ラベルがある");
let draw = program.fn_entry("main::draw").expect("fn がある");
loop {
    vm.start_label_entry(&update, vec![pad.into_value()])?;
    loop {
        match vm.run()? {
            Yield::Stop { command, args, .. } => {
                // 演出の停止点：描画は call_fn で続ける
                host.present(vm.call_fn_entry(&draw, vec![])?);
                vm.resume(Input::Return(host.handle(command, args)))?;
            }
            Yield::Returned(_) | Yield::End => break,
            _ => unreachable!(),
        }
    }
    host.present(vm.call_fn_entry(&draw, vec![])?);
}
```

## 1.4c 止まっている間に毎フレーム描く（型）

会話の窓・選択肢・`flow::wait` などで止まっている間も、ゲームの画面は毎フレーム描く必要がある。台本のループ（`frame::next` やホストの `every_frame`）は止まっているので、描くのはホストが呼ぶ `fn` にする。

```
save var player: Player = Player { x: 0.0, y: 0.0 }

fn draw(waited: float) -> list<gfx::Shape> {
    return [gfx::circle(player.x, player.y, 8, gfx::fill(color::gray(1)))]
}
```

```rust
let draw = vm.program().fn_entry("main::draw").expect("draw がある");
// 毎フレーム：止まっている（または待機中）なら
if vm.current().is_some() || vm.is_idle() {
    let shapes = vm.call_fn_entry(&draw, vec![Value::Float(waited)])?;
    host.draw(shapes);
}
```

- 台本は、描く値を返す `fn` を宣言する。名前・引数・戻り値の型は、ホストが決める（ホストの文書に書く）。 <!-- rule: draw-fn.declared -->
- ホストは、止まっている間（`vm.current()` が `Some`）と待機中（[1.4b](#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）に、毎フレーム `call_fn`・`call_fn_entry` で呼び、戻り値を描く。名前は、コンパイル・`reload` のあとに 1 度 `Program::fn_entry` で引いておく。 <!-- rule: draw-fn.when -->
- 呼んでも、VM の状態は変わらない（`fn` はモジュール変数を書けず、乱数は元に戻る。[1.4b](#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）。そのため、セーブ・ロールバック・停止点の引数・履歴は、呼んだかどうか・何回呼んだかで変わらない。同じ状態と同じ引数なら、同じ値を返す。 <!-- rule: draw-fn.no-state-change -->
- `fn` が読めるのは、モジュール変数・ホスト宣言の変数・パッケージの状態（問い合わせ型のコマンド）・`const`。ラベルのローカル変数は見えないので、止まっている間も描く値は、モジュール変数に置く。 <!-- rule: draw-fn.reads -->
- 呼び出しの実行時エラーは `Err` で返り、実行は止まらない。ホストは、前のフレームの絵を描いたままにするなどを決める。仕事の量などの上限は、呼び出しごとに数える（[1.9](09-limits.md#19-実行の上限)）。 <!-- rule: draw-fn.runtime-error -->
- **ホストの責務**：止まっている停止点の表示（会話の窓・選択肢）は、ホストが停止点の引数から描き、`fn` の絵の上に重ねる。
