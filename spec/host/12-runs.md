# 12. 休眠する実行をまとめて扱う（`yomi-runs`）

制作の流れ（エージェントへの依頼・人の判断待ち）のように、台本の実行が外部の答え・イベント・期限を長く待つ用途のために、多くの実行のセーブを保存先に置き、イベントが届いたもの・期限が来たものを選んで再開する。

- 1 つのプログラムと登録表を、すべての実行が共有する。実行は、ホストが付ける名前 `RunId` と、`Runs` が振る番号 `RunKey`（グループと連番）を持つ。 <!-- rule: runs.shared-program -->
- 実行は、止まるたびにセーブ（[host/04-save/](04-save/README.md)）して保存先に置く。メモリの上に `Vm` を持ち続けない。 <!-- rule: runs.saved-on-stop -->
- 待ちの条件（待っているイベントの名前・期限）は、実行の索引に持つ。セーブの形式・台本・コアは変えない。 <!-- rule: runs.wait-index -->
- 実行は 1 つのスレッドで、1 回に 1 つずつ進める。 <!-- rule: runs.single-thread -->
- 待っている停止点は、コマンドと引数ごと索引に持つ（**タスク板**）。ホストの外の道具（`yomi runs`。[6.32](06-cli/32-runs.md)）も、索引を読んで答えられる。 <!-- rule: runs.stop-index -->
- 実行ごとに、止まった所と答えを**記録**に残せる（[12.9](#129-記録)）。記録の答えの列で、同じ経路を再生できる。 <!-- rule: runs.journal -->

## 12.1 使い方

```rust
use std::sync::Arc;
use yomi_runs::{DirStore, Reply, RunId, Runs, Stop};

fn handler(_run: &RunId, stop: &Stop<'_>) -> Reply {
    match stop.command {
        "ui::say" => Reply::Return(Value::Unit),
        _ => Reply::Suspend,
    }
}

let mut runs = Runs::new(program, registry, VmConfig::default(), DirStore::open("data")?, handler)?;

let step = runs.start(RunId::new("req-0001")?, None)?;      // 最初の待ちまで進めて保存する（step.key に番号）
runs.deliver("approved", "{}", Some(&RunId::new("req-0001")?))?; // イベントを届ける
runs.tick()?;                                               // 期限が来た実行を進める
```

## 12.2 型

| 型 | 内容 |
| --- | --- |
| `RunId` | ホストが付ける実行の名前。1〜128 バイトの UTF-8 で、制御文字（`char::is_control`）を含まない。保存先の中で重ならない。`RunId::new(s)` は、違えば `RunsError::InvalidId(s)` |
| `Group` | 番号を振るグループの名前。1〜32 バイトで、ASCII の英小文字・数字・`_`・`-` だけ（先頭は英小文字か数字）。`Group::new(s)` は、違えば `RunsError::InvalidGroup(s)`。`Group::random()` は、乱数で 16 文字の名前を作る（乱数を得られなければ `io::Error`） |
| `RunKey` | `Runs` が振る番号。`group: Group`・`seq: u64`（グループごとに 1 から数え、使い回さない）。表示は `グループ/番号`（`a3f9…/12`） |
| `Timestamp` | UNIX 時刻のミリ秒（`u64`） |
| `Wait` | 待ちの条件。`Event { names: Vec<String>, deadline: Option<Timestamp> }`（`event::wait`）・`Timer { deadline: Timestamp }`（`flow::wait`）・`Host { command: String, args: String }`（ホストのコマンド。[12.4](#124-handler)。`args` は引数の JSON の配列。書き方は [12.8.3](#1283-索引の形式)） |
| `FiberWait` | 1 つの流れ（[language の 11.4](../language/11-stops-fibers/04-fibers.md)）の待ち。`FiberWait { fiber: FiberId, key: Option<String>, wait: Wait }`。`key` は停止点の `"モジュール::ラベル#id"`（安定 ID のない停止点・選択・履歴を残さない VM は `None`）。`FiberWait::new(fiber, wait)` は `key` を `None` にし、`with_key(key)` で替える。`spawn` を使わない台本では、本流（`FiberId::MAIN`）だけ |
| `RunState` | 実行の状態。`Waiting(Vec<FiberWait>)`（流れごとの待ち。止まった順。空にならない）・`Ended`・`Quarantined { reason: String }`（ロードの失敗。[12.6](#126-失敗の扱い)）・`Failed { error: String, wait: Option<Vec<FiberWait>> }`（実行時エラー・`Reply::Fail`。`wait` は失敗する前の待ち。[12.6](#126-失敗の扱い)） |
| `RunMeta` | 索引の 1 件。`id: RunId`・`key: RunKey`・`state: RunState`・`saved_at: Timestamp`（最後に状態を書いた時刻）・`trace: Option<String>`（観測の文脈。[12.3.3](#1233-observer)）。`RunMeta::new(id, key, state, saved_at)` は `trace` を `None` にし、`with_trace(trace)` で替える |
| `Step` | 実行を 1 回進めた結果。`id: RunId`・`key: RunKey`・`state: RunState`（進めたあと）・`load_report: Option<LoadReport>`（ロードしたとき。[host/04-save/](04-save/README.md)）・`emitted: Vec<yomi_std::event::Emitted>`（進める間に `event::emit` で渡されたもの。[12.3.1](#1231-実行を進める手順)） |
| `Clock` | 時刻を読むトレイト（`fn now(&self) -> Timestamp`。`Send`）。`SystemClock` は壁時計。`ManualClock` は手で進める時計（`new(t)`・`set(t)`・`advance(ミリ秒)`。複製は時刻を共有する） |
| `RunsError` | `InvalidId(String)`・`InvalidGroup(String)`・`DuplicateId(RunId)`・`UnknownRun(RunId)`・`NotWaiting(RunId)`（その操作で進められる待ちでない）・`Store(io::Error)`・`Index(String)`（索引が読めない）・`Vm(VmError)`（新しい実行を作れない・ラベルがない） |

- **補足**：`RunState`・`Wait`・`RunsError`・`FiberWait`・`Stop`・`Replay` は `#[non_exhaustive]`。

### 12.2.1 グループと番号

- 保存先は、**既定のグループ**を 1 つ持つ（[12.8](#128-store)）。`start` は既定のグループで、`start_in` は指定したグループで番号を振る。グループは、フローの種類ごとなど、ホストが自由に分けてよい。 <!-- rule: runs-group.default -->
- 番号は、グループごとに保存先が数える（`Store::next_seq`）。実行を消しても、その番号は使わない。番号を進めてから実行を保存するまでに落ちると、番号が飛ぶ（重ならなければよい）。 <!-- rule: runs-group.sequence -->
- 既定のグループの名前は、指定がなければ、保存先を初めて作るときに乱数で作る（英小文字と数字の 16 文字）。別の保存先から実行を移したり、保存先をまとめたりしても、グループが違えば番号は衝突しない。ホストがグループの名前を付けるときは、まとめる可能性のある保存先どうしで重ならない名前（マシンの名前を含めるなど）にする。 <!-- rule: runs-group.default-name -->
- `remove` したあと、同じ `RunId` で `start` すると、新しい番号が振られる。ホストは、`RunKey` を覚えておけば、使い回された名前の実行を見分けられる。 <!-- rule: runs-group.restart-after-remove -->
- `Runs`・`MemoryStore`・`DirStore` は `Send`。 <!-- rule: runs-group.send -->

## 12.3 `Runs`

`Runs<S: Store, H: Handler>`。

| 関数 | 内容 |
| --- | --- |
| `Runs::new(program: Arc<Program>, registry: Arc<Registry>, config: VmConfig, store: S, handler: H) -> Result<Self, RunsError>` | 保存先の索引をすべて読む（`Store::list`） |
| `clock(self, clock: impl Clock) -> Self` | 時計を替える（既定は `SystemClock`。壁時計。wasm32-unknown-unknown（ブラウザ）では `SystemClock` は動かないので、ホストが `Clock` を実装して渡す。[16.1](16-wasm.md#161-web-で使えるクレート)） |
| `counts(&self) -> BTreeMap<Group, RunCounts>` | 索引の実行の数を、グループごと・状態ごとに数える（[12.3.3](#1233-observer)） |
| `with_observer(self, observer: impl Observer + 'static) -> Self` | 実行を進める前後と止まるたびに呼ぶ `Observer` を置く（[12.3.3](#1233-observer)。既定は何もしない） |
| `start(&mut self, id: RunId, label: Option<&str>) -> Result<Step, RunsError>` | 新しい実行を作り（`label` が `None` なら台本の開始の位置）、既定のグループで番号を振り、次の待ちまたは終わりまで進めて保存する。同じ `id` があれば `DuplicateId` |
| `start_in(&mut self, group: &Group, id: RunId, label: Option<&str>) -> Result<Step, RunsError>` | `start` と同じで、番号を `group` で振る |
| `default_group(&self) -> &Group` | 保存先の既定のグループ |
| `deliver(&mut self, name: &str, data: &str, to: Option<&RunId>) -> Result<Vec<Step>, RunsError>` | `name` を待っている実行（`Wait::Event` の `names` に `name` を含むもの）を、`event::Outcome::Arrived(name, data)` で再開する。実行の中では、`name` を待つすべての流れを、番号の順に再開する。`to` が `None` なら、待っているすべての実行を `RunId` の順に。`Some` なら、その実行だけ（ないと `UnknownRun`、`name` を待っていないと `NotWaiting`）。待っている実行がなければ、空の `Vec` |
| `tick(&mut self) -> Result<Vec<Step>, RunsError>` | 期限が今（`Clock::now`）以前の待ちを持つ実行を、いちばん早い期限の順（同じなら `RunId` の順）に再開する。実行の中では、期限の来たすべての流れを、番号の順に再開する。`Wait::Event` は `TimedOut`、`Wait::Timer` は `()` で |
| `resume(&mut self, id: &RunId, fiber: FiberId, value: Value) -> Result<Step, RunsError>` | 実行の流れ `fiber` の `Wait::Host` を、コマンドの戻り値 `value` で再開する（`spawn` を使わない台本では `FiberId::MAIN`）。その流れが `Wait::Host` でなければ `NotWaiting` |
| `retry(&mut self, id: &RunId) -> Result<Step, RunsError>` | `Quarantined` の実行を、今のプログラムでロードし直す。成功すれば、セーブを書き直して `Waiting` に戻す（再開はしない）。待ちは、セーブで待っているそれぞれの停止点のコマンドから作る（`event::wait`・`flow::wait` は [12.3.1](#1231-実行を進める手順) の 4 のとおり、それ以外は `Wait::Host`）。期限は `retry` した時刻から数え直す（元の期限は残らない）。失敗すれば `Quarantined` のまま、理由を書き直す。`Quarantined` でなければ `NotWaiting` |
| `revive(&mut self, id: &RunId) -> Result<Step, RunsError>` | `Failed` の実行を、失敗する前の待ち（`wait`）に戻す（再開はしない。セーブは失敗する前のもの）。そのあと、ホストは `deliver`・`tick`・`resume` で配り直す。`Failed` でない、または `wait` が `None`（`start` で失敗した）なら `NotWaiting` |
| `remove(&mut self, id: &RunId) -> Result<(), RunsError>` | 実行を保存先から消す（状態は問わない） |
| `set_program(&mut self, program: Arc<Program>)` | プログラムを替える。保存されている実行には、次にロードするとき当てはまる（[12.6](#126-失敗の扱い)） |
| `get(&self, id: &RunId) -> Option<&RunMeta>` | 索引の 1 件 |
| `find(&self, key: &RunKey) -> Option<&RunMeta>` | 番号で索引の 1 件を引く |
| `runs(&self) -> impl Iterator<Item = &RunMeta>` | 索引のすべて（`RunId` の順） |
| `waiting_for(&self, name: &str) -> Vec<&RunId>` | `name` を待っている実行（`RunId` の順） |
| `next_deadline(&self) -> Option<Timestamp>` | 待っている実行の、いちばん早い期限（ホストが次に `tick` を呼ぶ時刻） |
| `pending(&self, id: &RunId) -> Result<Option<PendingStop>, RunsError>` | 待っている実行のセーブから、コマンドと引数を読む（`pending_stop`。[4.9](04-save/09-pending-stop.md)）。`Waiting` でなければ `None` |
| `with_journal(self) -> Self` | 実行ごとの記録（[12.9](#129-記録)）を保存先に残す（既定は残さない） |
| `journal(&self, id: &RunId) -> Result<Vec<String>, RunsError>` | その実行の記録（[12.9](#129-記録)）の行（JSON の文字列）。残していなければ空 |
| `replay(&self, id: &RunId) -> Result<Replay, RunsError>` | 記録の答えの列で、今のプログラムを最初から動かし、記録と比べる（[12.9](#129-記録) の「再生」）。保存先は変えない |
| `store(&self) -> &S` | 保存先 |

### 12.3.1 実行を進める手順

`start`・`deliver`・`tick`・`resume` は、実行ごとに次を行う。

1. 保存先の永続データ（[12.5](#125-永続データ)）があれば、`VmConfig::persistent_data` で渡す。
2. `start` は、`Vm::new_shared` で作る（`label` は `VmConfig::start`。失敗は `RunsError::Vm`）。ほかは、保存先からセーブを読み、`Vm::load_shared` でロードする。ロードに失敗すれば `Quarantined` にして、この実行を終える（[12.6](#126-失敗の扱い)）。
3. 再開する流れを、それぞれ答えの値で `resume_fiber` し、`run` する（`start` は `run` だけ）。
4. 止まったら、待っている停止点（`Vm::waiting`）のうち、まだ待ちを決めていないもの（再開した流れと新しく止まった流れ）を、止まった順にコマンドで分ける。再開しなかった流れの待ちは、そのまま残す（期限も変えない）。
   - `event::wait`：期限を計算して（[12.3.2](#1232-期限)）、`Wait::Event` にする。 <!-- rule: runs-step.event-wait -->
   - `flow::wait`：同じく `Wait::Timer` にする。 <!-- rule: runs-step.flow-wait -->
   - そのほか：`Handler::on_stop` を呼ぶ。`Reply::Return(値)` なら、その流れを、その値で再開する。`Reply::Suspend` なら `Wait::Host`。`Reply::Fail(理由)` なら `Failed`（[12.6](#126-失敗の扱い)）。 <!-- rule: runs-step.handler -->
   - 分け終えて、`Reply::Return` で再開した流れがあれば、`run` して 4 に戻る。 <!-- rule: runs-step.rerun -->
5. 待ちになったら、セーブして保存先に置き、索引を書く。終わり（`Yield::End`、または `Yield::Returned`。ホストが `start_label` で始めたラベルの途中のセーブから続けたとき。戻り値は捨てる）なら `Ended` にして、セーブを消し、索引を書く。どちらも、このステップで永続データが変わりえた（変更番号が増えた。[4.5](04-save/05-persistent.md)）ときだけ、永続データを書き戻す。

- `resume`・`run` の実行時エラーは `Failed`（[12.6](#126-失敗の扱い)）。 <!-- rule: runs-step.runtime-error -->
- 1 回の呼び出しで複数の実行を進めるとき（`deliver`・`tick`）、1 つの実行の `Quarantined`・`Failed` は、ほかの実行を止めない。保存先の読み書きの失敗（`RunsError::Store`）は、そこで止めて返す（それまでに進めた実行は、保存済み）。 <!-- rule: runs-step.multiple -->
- 3 と 4 の `run`・`resume` が戻るたびに、`event::emit` の合図（[packages/event.md](../packages/event.md)）を集め、`Step::emitted` に順に入れる（`Reply::Return` で続けた分も含む。`Failed` になっても、失敗の前の分は入る。`Quarantined` では空）。Runs は、集めたイベントをほかの実行へ届けない。届けるときは、ホストが `deliver` を呼ぶ。合図はセーブに入らないので、保存のあとでホストが止まると、そのイベントは失われる。 <!-- rule: runs-step.emit -->
- `event::wait`・`flow::wait` は、登録表の名前で見分ける（yomi-std を登録していない登録表では、すべて `Handler` に渡る）。 <!-- rule: runs-step.by-registry-name -->

### 12.3.2 期限

- 期限は、待ちに入った時刻（`Clock::now`）に、秒数をミリ秒に直したもの（小数は切り上げ。`u64` を超えれば `u64::MAX`）を足した時刻。 <!-- rule: runs-deadline.computed -->
- `event::wait` の `timeout` が `None` なら、期限はない。`Some(0.0)` は、待ちに入った時刻が期限で、次の `tick` で `TimedOut` になる（すぐには再開しない）。 <!-- rule: runs-deadline.timeout -->
- `tick` で再開するのは、期限が `Clock::now` 以前のもの。期限を過ぎたあとに届いたイベントも、`tick` の前なら `deliver` で届く。 <!-- rule: runs-deadline.tick -->

### 12.3.3 `Observer`

実行を進める様子をホストが観測するためのトレイト（OpenTelemetry の span・メトリクスなど。[14.8](14-otel.md#148-yomi-runs-での-spanfeature-runs)・[14.9](14-otel.md#149-メトリクスfeature-metrics)）。どの関数も既定は何もしない。

```rust
pub trait Observer: Send {
    fn step_started(&mut self, step: &StepStart<'_>) {}
    fn on_yield(&mut self, id: &RunId, vm: &Vm, result: &Result<Yield, VmError>) {}
    fn trace(&mut self, id: &RunId) -> Option<String> { None }
    fn step_finished(&mut self, meta: &RunMeta) {}
    fn step_aborted(&mut self, id: &RunId, error: &RunsError) {}
    fn counts(&mut self, counts: &BTreeMap<Group, RunCounts>) {}
}

#[non_exhaustive]
pub struct StepStart<'a> {
    pub id: &'a RunId,
    pub key: &'a RunKey,
    pub kind: StepKind,
    pub trace: Option<&'a str>,       // 索引の RunMeta::trace（観測の文脈。start では None）
    pub wait: Option<&'a Wait>,       // 進める前の待ち（start では None。複数の流れを再開するときは、最初の流れのもの）
    pub waited: Option<Duration>,     // 待ちに入ってから今までの長さ（Runs の時計で、今 − saved_at。start では None）
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RunCounts {
    pub waiting: u64,
    pub ended: u64,
    pub failed: u64,
    pub quarantined: u64,
}
```

- `StepKind` は `Start`・`Deliver`・`Tick`・`Resume`。実行を進めた操作。`name()` は `"start"`・`"deliver"`・`"tick"`・`"resume"`。`retry`・`revive` は台本を動かさないので呼ばない。 <!-- rule: runs-observer.step-kind -->
- `step_started` は、[12.3.1](#1231-実行を進める手順) の 1 の前（`deliver`・`tick`・`resume` では、セーブを読む前）に、実行ごとに呼ぶ。時計が戻っていて `今 < saved_at` なら、`waited` は 0。 <!-- rule: runs-observer.step-started -->
- `on_yield` は、[12.3.1](#1231-実行を進める手順) の 3 と 4 の `run`・`resume` が戻るたび（`Reply::Return` で続けるときを含む）に、`Handler::on_stop` より前に呼ぶ。ロードに失敗したときは呼ばない。 <!-- rule: runs-observer.on-yield -->
- `trace` は、進めた実行の索引の 1 件を書く直前に呼ぶ。返した `Some` を `RunMeta::trace` にして書く。`None` なら、今の値のまま。 <!-- rule: runs-observer.trace -->
- `step_finished` は、[12.3.1](#1231-実行を進める手順) の 5、または `Quarantined`・`Failed` にして索引を書いたあとに、書いた索引の 1 件で呼ぶ。 <!-- rule: runs-observer.step-finished -->
- `step_aborted` は、`step_finished` の代わりに、実行を進める途中で `RunsError` で止まったとき（保存先の読み書きの失敗・`start` で `Vm` を作れなかったとき）に呼ぶ。 <!-- rule: runs-observer.step-aborted -->
- `counts` は、`with_observer` で置いたときと、索引が変わるたび（実行を進めたあと・`retry`・`revive`・`remove`）に、`Runs::counts()` と同じ値で呼ぶ。数が 0 のグループは入れない。 <!-- rule: runs-observer.counts -->
- `Observer` は `Runs` の状態を変えない。`Observer` の中で起きたことは、実行の結果に影響しない。 <!-- rule: runs-observer.read-only -->

## 12.4 `Handler`

```rust
pub trait Handler: Send {
    fn on_stop(&mut self, run: &RunId, stop: &Stop<'_>) -> Reply;
}

#[non_exhaustive]
pub struct Stop<'a> {
    pub command: &'a str,
    pub args: &'a [Value],
    pub id: Option<&'a str>,
    pub fiber: FiberId,
}

pub enum Reply {
    Return(Value),
    Suspend,
    Fail(String),
}
```

- `command` は登録表の名前、`args` は評価した引数、`id` は行の安定 ID、`fiber` は止まった流れ。`Reply::Suspend` で休眠させた流れは、`resume(id, stop.fiber, 値)` で再開する。 <!-- rule: runs-handler.stop -->
- `FnMut(&RunId, &Stop<'_>) -> Reply + Send` は `Handler` を実装する。 <!-- rule: runs-handler.closure -->
- `Reply::Return` の値が戻り値の型に合わないなど、`resume` の実行時エラーは `Failed`。 <!-- rule: runs-handler.bad-reply -->

### 12.4.1 構造化した答え（確信度つきの判断）

判断を AI のエージェントに任せるときは、判断ごとに停止型のコマンドを宣言し、戻り値を確信度を含む構造体にする。しきい値は台本に書き、低ければ人に回す。

```yomi
// 宣言ファイル：judge::triage(report: str) -> judge::Triage
//   judge::Triage { severity: judge::Severity, confidence: int in 0..=100, reason: str }
let t = @judge::triage(tester.summary) #triage
if t.confidence >= TRUST {
    match t.severity {
        judge::Severity::Blocker => jump fix
        _ => {}
    }
}
let verdict = call ask_human("判断：${t.reason}、確信度 ${t.confidence}", build)
```

- 答えは戻り値の型で検査する（`yomi runs answer` では JSON。型に合わなければ受け付けない）。答えは記録（[12.9](#129-記録)）に残り、再生で同じ判断を再現する。 <!-- rule: runs-answer.type-checked -->
- 確信度は整数にし、宣言ファイルのフィールドの `range`（`{"min": 0, "max": 100}`。[2.5](02-registry.md#25-rust-の型と-yomi-の型の対応)）で範囲を決める。範囲の外の答えは受け取る口で誤りになり（`resume` は `answer_out_of_range` で停止点のまま、`yomi runs answer` は引数の誤りで待ちのまま）、答えたエージェントは答え直せる。整数なので比較が決定的になる。`yomi verify` は、契約に `input` を書かなくても、範囲の端としきい値の前後の確信度を、ほかのフィールドの値と組み合わせて答えの候補にし（[契約の 4.2](../dsl/contract/04-answers.md#42-入力の自動の有限化)）、高い分岐と低い分岐の両方を探索する。特定の答えだけを試すときは、契約の `input` で並べる（範囲の外の `input` は契約の誤り）。 <!-- rule: runs-answer.confidence -->

## 12.5 永続データ

- 台本の永続データ（`persistent var`。[4.5](04-save/05-persistent.md)）は、保存先に 1 つだけ持ち、すべての実行で共有する。 <!-- rule: runs-persistent.shared -->
- 実行を進めるたび、作成・ロードと一緒に読み込み、止まったら（待ち・終わり・`Failed`）書き戻す。`Failed` では、実行時エラーの前の状態ではなく、エラーの時点の値を書き戻す。 <!-- rule: runs-persistent.loaded-each-step -->
- 永続データが読み込めないとき（形式の誤り・`LoadPolicy::Strict` で解決できない変更）は、その実行を `Quarantined` にする（`start` では `RunsError::Vm`）。 <!-- rule: runs-persistent.load-failure -->
- 実行のセーブを書いてから、永続データを書く。そのステップで永続データが変わりえなかった（VM を作ってからの変更番号が同じ）ときは、書かない。 <!-- rule: runs-persistent.write-order -->

## 12.6 失敗の扱い

| 状態 | なるとき | セーブ | 戻すには |
| --- | --- | --- | --- |
| `Quarantined { reason }` | セーブ・永続データのロードの失敗（`LoadError`。`reason` はその表示） | そのまま残す | 台本を直して `set_program` のあと `retry` |
| `Failed { error, wait }` | 実行時エラー（`error` はその表示）、`Reply::Fail` | 再開の前のセーブを残す（`start` で失敗したときは、セーブも `wait` もない） | 台本を直して `set_program` のあと `revive` し、配り直す |

- ロードの規則（`LoadPolicy`・`migrations`）は、`Runs::new` に渡した `VmConfig` とプログラムのとおり（[host/04-save/](04-save/README.md)）。 <!-- rule: runs-quarantine.load-rules -->
- 隔離・失敗した実行は、`deliver`・`tick` の対象にならない。 <!-- rule: runs-quarantine.not-advanced -->
- **ホストの責務**：`revive` でやり直すと、`Handler` で行った外部への副作用は繰り返されうる（[12.7](#127-一貫性)）。

## 12.7 一貫性

- 実行を進めて保存するまでに、プロセスが落ちたとき、保存先は進める前の状態のまま残る。ホストは、同じイベントを配り直せる（少なくとも 1 回の配達）。`Handler` で行った外部への副作用は、繰り返されうる。 <!-- rule: runs-crash.before-save -->
- **持たないもの**：複数のプロセス・スレッドが、同じ保存先を同時に使うときの排他は扱わない。

## 12.8 `Store`

```rust
pub trait Store: Send {
    fn default_group(&self) -> &Group;
    fn next_seq(&mut self, group: &Group) -> io::Result<u64>;
    fn list(&self) -> io::Result<Vec<RunMeta>>;
    fn load(&self, key: &RunKey) -> io::Result<Option<Vec<u8>>>;
    fn save(&mut self, meta: &RunMeta, save: Option<&[u8]>) -> io::Result<()>;
    fn remove(&mut self, key: &RunKey) -> io::Result<()>;
    fn load_persistent(&self) -> io::Result<Option<Vec<u8>>>;
    fn save_persistent(&mut self, bytes: &[u8]) -> io::Result<()>;
    fn append_journal(&mut self, key: &RunKey, lines: &[String]) -> io::Result<()> { Ok(()) }
    fn load_journal(&self, key: &RunKey) -> io::Result<Option<String>> { Ok(None) }
}
```

- `next_seq` は、そのグループの次の番号を返し、続きを保存先に書いてから戻る（同じ番号を 2 度返さない）。 <!-- rule: runs-store.next-seq -->
- `save` は、`save` が `Some` ならセーブと索引を、`None` なら索引だけを書き、セーブを消す（`Ended`・`start` で失敗した `Failed`）。`Quarantined` では、`Runs` は `None` を渡さず、セーブはそのまま残る（`save` を呼ぶときは、読んだセーブを渡す）。 <!-- rule: runs-store.save -->
- `append_journal` は、記録（[12.9](#129-記録)）の行を末尾に足す。`load_journal` は、記録の全体（改行で区切った行）を返す。既定は、残さない・ない。`remove` は、記録も消す。`Ended` で `save` に `None` を渡しても、記録は消さない。 <!-- rule: runs-store.journal -->
- 同じ `RunId` の索引が 2 件あるときも、`Runs::new` は `RunsError::Index` にする（保存先をまとめたときなど）。 <!-- rule: runs-store.duplicate-index -->
- 索引が読めないとき（形式の誤り）、`list` は `io::ErrorKind::InvalidData` を返し、`Runs::new` は `RunsError::Index` にする。 <!-- rule: runs-store.unreadable-index -->

### 12.8.1 `MemoryStore`

- **補足**：メモリの上に持つ。テストと、プロセスの中だけの用途に。記録も持つ。
- `MemoryStore::new() -> io::Result<MemoryStore>` は、既定のグループを乱数で作る。`MemoryStore::with_group(group)` は、指定したグループにする。 <!-- rule: runs-memory-store.new -->

### 12.8.2 `DirStore`

- `DirStore::open(dir)` は、ディレクトリ（なければ作る）を保存先にする。初めて作るときは、既定のグループを乱数で作る。 <!-- rule: runs-dir-store.open -->
- `DirStore::open_with_group(dir, group)` は、初めて作るときの既定のグループを `group` にする。すでにある保存先の既定のグループが違えば、`io::ErrorKind::InvalidInput`。 <!-- rule: runs-dir-store.open-with-group -->
- 置き方：
  - `group`：既定のグループの名前（UTF-8。改行を含まない） <!-- rule: runs-dir-store.file.group -->
  - `runs/<グループ>/<番号>.save`：セーブのバイト列（番号は 10 進） <!-- rule: runs-dir-store.file.save -->
  - `runs/<グループ>/<番号>.json`：索引の 1 件（[12.8.3](#1283-索引の形式)） <!-- rule: runs-dir-store.file.index -->
  - `runs/<グループ>/<番号>.journal`：記録（[12.9](#129-記録)。1 行に 1 件の JSON） <!-- rule: runs-dir-store.file.journal -->
  - `runs/<グループ>/next_seq`：次の番号（10 進。なければ 1） <!-- rule: runs-dir-store.file.next-seq -->
  - `persistent.bin`：永続データのバイト列 <!-- rule: runs-dir-store.file.persistent -->
- ファイル名には `RunId` を使わない（大文字と小文字を区別しないファイルシステム・予約名でも衝突しない）。 <!-- rule: runs-dir-store.no-run-id-in-names -->
- 書くときは、同じディレクトリに一時ファイル（`<名前>.tmp`）を書いてから名前を変える。セーブを先に、索引を後に書く。 <!-- rule: runs-dir-store.atomic-write -->
- シンボリックリンクの先には書かない。一時ファイルの名前にあるリンクは消し、記録のファイルがリンクなら `io::ErrorKind::InvalidInput`。 <!-- rule: runs-dir-store.no-links -->
- 記録は、一時ファイルを使わずに末尾へ足す。最後の行が途中で切れていたら（書く途中で落ちた）、読むときにその行を捨てる。 <!-- rule: runs-dir-store.journal-append -->
- `list` は `runs/*/*.json` を読む（`.tmp` と、ほかの名前のファイルは無視する）。 <!-- rule: runs-dir-store.list -->

### 12.8.3 索引の形式

UTF-8 の JSON。

```json
{"version":2,"id":"game-1","group":"a3f9c01d7e5b2846","seq":12,"saved_at":1764720000000,"state":"waiting","wait":[{"fiber":0,"key":"game_dev::ask_human#review","kind":"event","names":["approve","revise"],"deadline":1765324800000},{"fiber":2,"key":"game_dev::part#part","kind":"host","command":"agent::task","args":["Artist","キャラクターの絵を描く",["plan.md"]]}]}
```

| キー | 内容 |
| --- | --- |
| `version` | 形式の版。今は `2`。`1` も読める（`key` と `args` のない待ちとして読む）。ほかの版は読めない（`InvalidData`） |
| `id` | `RunId` |
| `group`・`seq` | `RunKey`。ファイルの置き場所と違えば `InvalidData` |
| `saved_at` | `Timestamp` |
| `state` | `"waiting"`・`"ended"`・`"quarantined"`・`"failed"` |
| `wait` | `state` が `"waiting"` のとき。流れごとの待ちの配列（止まった順）。1 件は、流れの番号 `fiber`、停止点の `key`（なければ省く）と、`{"kind":"event","names":[…],"deadline":数または null}`・`{"kind":"timer","deadline":数}`・`{"kind":"host","command":名前,"args":[…]}` の欄。`args` の値の書き方は、宣言ファイルの `default`（[2.8](02-registry.md#28-宣言ファイル)）と同じ。`enum` は、データのないバリアントは名前の文字列、あるものは `{"名前": [値, …]}`。関数の値など JSON にできない値は `null`。配列でない 1 件（流れを持つ前の形）は、本流の待ちとして読む |
| `reason` | `"quarantined"` のときだけ。文字列 |
| `error` | `"failed"` のときだけ。文字列 |
| `wait` | `"failed"` のときは、失敗する前の待ち（`wait` と同じ形）。`start` で失敗したときはない |
| `trace` | `RunMeta::trace` が `Some` のときだけ。文字列（[12.3.3](#1233-observer)） |

- 知らないキーは無視する。 <!-- rule: runs-index.unknown-keys -->

## 12.9 記録

`with_journal` で、実行ごとに、止まった所・答え・合図を、起きた順に保存先へ残す（`Store::append_journal`）。記録は人とエージェントが読むためのもので、実行の続きには使わない（続きはセーブから）。

```json
{"n":1,"at":1764720000000,"kind":"started","label":null}
{"n":2,"at":1764720000000,"kind":"stopped","fiber":0,"key":"game_dev::start#draft_plan","command":"agent::task","args":["Planner","企画書を書く",[]]}
{"n":3,"at":1764723600000,"kind":"answered","fiber":0,"by":"resume","value":{"done":true,"summary":"企画書を書いた","artifacts":["plan.md"]}}
{"n":4,"at":1764723600000,"kind":"emitted","name":"review_requested","data":"企画: plan.md"}
```

| キー | 内容 |
| --- | --- |
| `n` | 実行の中の通し番号（1 から） |
| `at` | `Clock::now`（`Timestamp`） |
| `kind` | `started`・`stopped`・`answered`・`emitted`・`ended`・`failed`・`quarantined`・`retried`・`revived` |
| `fiber`・`key`・`command`・`args` | `stopped` のとき。[12.8.3](#1283-索引の形式) の待ちと同じ書き方（`key` は、なければ `null`）。`Runs` が扱う `event::wait`・`flow::wait` も、`Handler` が `()` で答える本文なども残る |
| `by`・`value` | `answered` のとき。`by` は `handler`（`Reply::Return`）・`resume`・`deliver`・`tick`。`value` は答えの値（[12.8.3](#1283-索引の形式) の `args` と同じ書き方。`event::wait` の答えは `{"Arrived": [名前, データ]}`・`"TimedOut"`） |
| `name`・`data` | `emitted` のとき |
| `label` | `started` のとき。開始したラベル（なければ `null`） |
| `error`・`reason` | `failed`・`quarantined` のとき |

- 行は、[12.3.1](#1231-実行を進める手順) の手順で、起きたときに足す。保存先に書くのは、手順の 5 で索引を書く前（1 回の進めの分をまとめて）。進めている途中で落ちたときは、その分の行は残らない（セーブと同じく、前の待ちのまま）。 <!-- rule: runs-journal.when -->

### 再生

`replay` は、記録の `started` のラベルから、新しい VM を今のプログラムで動かし、記録の `answered` の値を、同じ流れの停止点へ順に答える。動かすたびに止まった所（`fiber`・`key`・`command`・`args`）・合図（`emitted`）・終わり（`ended`・`failed`）を記録と比べ、最初に違ったところで止める。

- `Replay` は、`same: bool`・`at: Option<u64>`（最初に違った記録の `n`。再生の側が記録より長いときは `None`）・`expected: Option<String>`・`actual: Option<String>`（違った行。`n`・`at` を除いた記録の形の JSON。ない側は `None`）。`#[non_exhaustive]`。 <!-- rule: runs-replay.result -->
- 答えの値は記録のとおりで、`Handler` は呼ばない。外への副作用は起きない。 <!-- rule: runs-replay.answers -->
- 乱数の種・永続データは、`Runs::new` に渡した `VmConfig` のとおり（今の保存先の永続データは使わない）。永続データで分かれる経路は、同じには再生できないことがある。 <!-- rule: runs-replay.seed-and-persistent -->
- `retried`・`quarantined` の行は飛ばす。`failed` の後に `revived` があれば、失敗の前の待ちから続ける。 <!-- rule: runs-replay.skipped-lines -->
- 台本を直したあとで、記録のある実行の経路が変わるかを確かめるのに使う。 <!-- rule: runs-replay.after-edit -->

