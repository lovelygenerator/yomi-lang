# 12. 休眠する実行をまとめて扱う（`yomi-runs`）

業務フロー・ボットのように、台本の実行が外部のイベントや期限を長く待つ用途のために、多くの実行のセーブを保存先に置き、イベントが届いたもの・期限が来たものを選んで再開する。

- 1 つのプログラムと登録表を、すべての実行が共有する。実行は、ホストが付ける名前 `RunId` と、`Runs` が振る番号 `RunKey`（グループと連番）を持つ。
- 実行は、止まるたびにセーブ（host/04-save/）して保存先に置く。メモリの上に `Vm` を持ち続けない。
- 待ちの条件（待っているイベントの名前・期限）は、実行の索引に持つ。セーブの形式・台本・コアは変えない。
- 実行は 1 つのスレッドで、1 回に 1 つずつ進める。

## 12.1 使い方

```rust
use std::sync::Arc;
use yomi_runs::{DirStore, Reply, RunId, Runs};

fn handler(_run: &RunId, command: &str, _args: &[Value], _id: Option<&str>) -> Reply {
    match command {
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
| `Wait` | 待ちの条件。`Event { names: Vec<String>, deadline: Option<Timestamp> }`（`event::wait`）・`Timer { deadline: Timestamp }`（`flow::wait`）・`Host { command: String }`（ホストのコマンド。12.4） |
| `RunState` | 実行の状態。`Waiting(Wait)`・`Ended`・`Quarantined { reason: String }`（ロードの失敗。12.6）・`Failed { error: String, wait: Option<Wait> }`（実行時エラー・`Reply::Fail`。`wait` は失敗する前の待ち。12.6） |
| `RunMeta` | 索引の 1 件。`id: RunId`・`key: RunKey`・`state: RunState`・`saved_at: Timestamp`（最後に状態を書いた時刻）・`trace: Option<String>`（観測の文脈。12.3.3）。`RunMeta::new(id, key, state, saved_at)` は `trace` を `None` にし、`with_trace(trace)` で替える |
| `Step` | 実行を 1 回進めた結果。`id: RunId`・`key: RunKey`・`state: RunState`（進めたあと）・`load_report: Option<LoadReport>`（ロードしたとき。host/04-save/） |
| `Clock` | 時刻を読むトレイト（`fn now(&self) -> Timestamp`。`Send`）。`SystemClock` は壁時計。`ManualClock` は手で進める時計（`new(t)`・`set(t)`・`advance(ミリ秒)`。複製は時刻を共有する） |
| `RunsError` | `InvalidId(String)`・`InvalidGroup(String)`・`DuplicateId(RunId)`・`UnknownRun(RunId)`・`NotWaiting(RunId)`（その操作で進められる待ちでない）・`Store(io::Error)`・`Index(String)`（索引が読めない）・`Vm(VmError)`（新しい実行を作れない・ラベルがない） |

- `RunState`・`Wait`・`RunsError` は `#[non_exhaustive]`。

### 12.2.1 グループと番号

- 保存先は、**既定のグループ**を 1 つ持つ（12.8）。`start` は既定のグループで、`start_in` は指定したグループで番号を振る。グループは、フローの種類ごとなど、ホストが自由に分けてよい。
- 番号は、グループごとに保存先が数える（`Store::next_seq`）。実行を消しても、その番号は使わない。番号を進めてから実行を保存するまでに落ちると、番号が飛ぶ（重ならなければよい）。
- 既定のグループの名前は、指定がなければ、保存先を初めて作るときに乱数で作る（英小文字と数字の 16 文字）。別の保存先から実行を移したり、保存先をまとめたりしても、グループが違えば番号は衝突しない。ホストがグループの名前を付けるときは、まとめる可能性のある保存先どうしで重ならない名前（マシンの名前を含めるなど）にする。
- `remove` したあと、同じ `RunId` で `start` すると、新しい番号が振られる。ホストは、`RunKey` を覚えておけば、使い回された名前の実行を見分けられる。
- `Runs`・`MemoryStore`・`DirStore` は `Send`。

## 12.3 `Runs`

`Runs<S: Store, H: Handler>`。

| 関数 | 内容 |
| --- | --- |
| `Runs::new(program: Arc<Program>, registry: Arc<Registry>, config: VmConfig, store: S, handler: H) -> Result<Self, RunsError>` | 保存先の索引をすべて読む（`Store::list`） |
| `clock(self, clock: impl Clock) -> Self` | 時計を替える（既定は `SystemClock`。壁時計） |
| `counts(&self) -> BTreeMap<Group, RunCounts>` | 索引の実行の数を、グループごと・状態ごとに数える（12.3.3） |
| `with_observer(self, observer: impl Observer + 'static) -> Self` | 実行を進める前後と止まるたびに呼ぶ `Observer` を置く（12.3.3。既定は何もしない） |
| `start(&mut self, id: RunId, label: Option<&str>) -> Result<Step, RunsError>` | 新しい実行を作り（`label` が `None` なら台本の開始の位置）、既定のグループで番号を振り、次の待ちまたは終わりまで進めて保存する。同じ `id` があれば `DuplicateId` |
| `start_in(&mut self, group: &Group, id: RunId, label: Option<&str>) -> Result<Step, RunsError>` | `start` と同じで、番号を `group` で振る |
| `default_group(&self) -> &Group` | 保存先の既定のグループ |
| `deliver(&mut self, name: &str, data: &str, to: Option<&RunId>) -> Result<Vec<Step>, RunsError>` | `name` を待っている実行（`Wait::Event` の `names` に `name` を含むもの）を、`event::Outcome::Arrived(name, data)` で再開する。`to` が `None` なら、待っているすべての実行を `RunId` の順に。`Some` なら、その実行だけ（ないと `UnknownRun`、`name` を待っていないと `NotWaiting`）。待っている実行がなければ、空の `Vec` |
| `tick(&mut self) -> Result<Vec<Step>, RunsError>` | 期限が今（`Clock::now`）以前の実行を、期限の順（同じなら `RunId` の順）に再開する。`Wait::Event` は `TimedOut`、`Wait::Timer` は `()` で |
| `resume(&mut self, id: &RunId, value: Value) -> Result<Step, RunsError>` | `Wait::Host` の実行を、コマンドの戻り値 `value` で再開する。`Wait::Host` でなければ `NotWaiting` |
| `retry(&mut self, id: &RunId) -> Result<Step, RunsError>` | `Quarantined` の実行を、今のプログラムでロードし直す。成功すれば、セーブを書き直して `Waiting` に戻す（再開はしない）。待ちは、セーブが止まっているコマンドから作る（`event::wait`・`flow::wait` は 12.3.1 の 4 のとおり、それ以外は `Wait::Host`）。期限は `retry` した時刻から数え直す（元の期限は残らない）。失敗すれば `Quarantined` のまま、理由を書き直す。`Quarantined` でなければ `NotWaiting` |
| `revive(&mut self, id: &RunId) -> Result<Step, RunsError>` | `Failed` の実行を、失敗する前の待ち（`wait`）に戻す（再開はしない。セーブは失敗する前のもの）。そのあと、ホストは `deliver`・`tick`・`resume` で配り直す。`Failed` でない、または `wait` が `None`（`start` で失敗した）なら `NotWaiting` |
| `remove(&mut self, id: &RunId) -> Result<(), RunsError>` | 実行を保存先から消す（状態は問わない） |
| `set_program(&mut self, program: Arc<Program>)` | プログラムを替える。保存されている実行には、次にロードするとき当てはまる（12.6） |
| `get(&self, id: &RunId) -> Option<&RunMeta>` | 索引の 1 件 |
| `find(&self, key: &RunKey) -> Option<&RunMeta>` | 番号で索引の 1 件を引く |
| `runs(&self) -> impl Iterator<Item = &RunMeta>` | 索引のすべて（`RunId` の順） |
| `waiting_for(&self, name: &str) -> Vec<&RunId>` | `name` を待っている実行（`RunId` の順） |
| `next_deadline(&self) -> Option<Timestamp>` | 待っている実行の、いちばん早い期限（ホストが次に `tick` を呼ぶ時刻） |
| `pending(&self, id: &RunId) -> Result<Option<PendingStop>, RunsError>` | 待っている実行のセーブから、コマンドと引数を読む（`pending_stop`。host/04-save/ の 4.9）。`Waiting` でなければ `None` |
| `store(&self) -> &S` | 保存先 |

### 12.3.1 実行を進める手順

`start`・`deliver`・`tick`・`resume` は、実行ごとに次を行う。

1. 保存先の永続データ（12.5）があれば、`VmConfig::persistent_data` で渡す。
2. `start` は、`Vm::new_shared` で作る（`label` は `VmConfig::start`。失敗は `RunsError::Vm`）。ほかは、保存先からセーブを読み、`Vm::load_shared` でロードする。ロードに失敗すれば `Quarantined` にして、この実行を終える（12.6）。
3. 答えの値で `resume` する（`start` は `run`）。
4. 止まったら、コマンドで分ける。
   - `event::wait`：期限を計算して（12.3.2）、`Wait::Event` にする。
   - `flow::wait`：同じく `Wait::Timer` にする。
   - そのほか：`Handler::on_stop` を呼ぶ。`Reply::Return(値)` なら、その値で `resume` して 4 に戻る。`Reply::Suspend` なら `Wait::Host`。`Reply::Fail(理由)` なら `Failed`（12.6）。
5. 待ちになったら、セーブして保存先に置き、索引を書く。終わり（`Yield::End`、または `Yield::Returned`。ホストが `start_label` で始めたラベルの途中のセーブから続けたとき。戻り値は捨てる）なら `Ended` にして、セーブを消し、索引を書く。どちらも、永続データを書き戻す。

- `resume`・`run` の実行時エラーは `Failed`（12.6）。
- 1 回の呼び出しで複数の実行を進めるとき（`deliver`・`tick`）、1 つの実行の `Quarantined`・`Failed` は、ほかの実行を止めない。保存先の読み書きの失敗（`RunsError::Store`）は、そこで止めて返す（それまでに進めた実行は、保存済み）。
- `event::wait`・`flow::wait` は、登録表の名前で見分ける（yomi-std を登録していない登録表では、すべて `Handler` に渡る）。

### 12.3.2 期限

- 期限は、待ちに入った時刻（`Clock::now`）に、秒数をミリ秒に直したもの（小数は切り上げ。`u64` を超えれば `u64::MAX`）を足した時刻。
- `event::wait` の `timeout` が `None` なら、期限はない。`Some(0.0)` は、待ちに入った時刻が期限で、次の `tick` で `TimedOut` になる（すぐには再開しない）。
- `tick` で再開するのは、期限が `Clock::now` 以前のもの。期限を過ぎたあとに届いたイベントも、`tick` の前なら `deliver` で届く。

### 12.3.3 `Observer`

実行を進める様子をホストが観測するためのトレイト（OpenTelemetry の span・メトリクスなど。host/14-otel.md の 14.8・14.9）。どの関数も既定は何もしない。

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
    pub wait: Option<&'a Wait>,       // 進める前の待ち（start では None）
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

- `StepKind` は `Start`・`Deliver`・`Tick`・`Resume`。実行を進めた操作。`name()` は `"start"`・`"deliver"`・`"tick"`・`"resume"`。`retry`・`revive` は台本を動かさないので呼ばない。
- `step_started` は、12.3.1 の 1 の前（`deliver`・`tick`・`resume` では、セーブを読む前）に、実行ごとに呼ぶ。時計が戻っていて `今 < saved_at` なら、`waited` は 0。
- `on_yield` は、12.3.1 の 3 と 4 の `run`・`resume` が戻るたび（`Reply::Return` で続けるときを含む）に、`Handler::on_stop` より前に呼ぶ。ロードに失敗したときは呼ばない。
- `trace` は、進めた実行の索引の 1 件を書く直前に呼ぶ。返した `Some` を `RunMeta::trace` にして書く。`None` なら、今の値のまま。
- `step_finished` は、12.3.1 の 5、または `Quarantined`・`Failed` にして索引を書いたあとに、書いた索引の 1 件で呼ぶ。
- `step_aborted` は、`step_finished` の代わりに、実行を進める途中で `RunsError` で止まったとき（保存先の読み書きの失敗・`start` で `Vm` を作れなかったとき）に呼ぶ。
- `counts` は、`with_observer` で置いたときと、索引が変わるたび（実行を進めたあと・`retry`・`revive`・`remove`）に、`Runs::counts()` と同じ値で呼ぶ。数が 0 のグループは入れない。
- `Observer` は `Runs` の状態を変えない。`Observer` の中で起きたことは、実行の結果に影響しない。

## 12.4 `Handler`

```rust
pub trait Handler: Send {
    fn on_stop(&mut self, run: &RunId, command: &str, args: &[Value], id: Option<&str>) -> Reply;
}

pub enum Reply {
    Return(Value),
    Suspend,
    Fail(String),
}
```

- `command` は登録表の名前、`args` は評価した引数、`id` は行の安定 ID。
- `FnMut(&RunId, &str, &[Value], Option<&str>) -> Reply + Send` は `Handler` を実装する。
- `Reply::Return` の値が戻り値の型に合わないなど、`resume` の実行時エラーは `Failed`。

## 12.5 永続データ

- 台本の永続データ（`persistent var`。host/04-save/ の 4.5）は、保存先に 1 つだけ持ち、すべての実行で共有する。
- 実行を進めるたび、作成・ロードと一緒に読み込み、止まったら（待ち・終わり・`Failed`）書き戻す。`Failed` では、実行時エラーの前の状態ではなく、エラーの時点の値を書き戻す。
- 永続データが読み込めないとき（形式の誤り・`LoadPolicy::Strict` で解決できない変更）は、その実行を `Quarantined` にする（`start` では `RunsError::Vm`）。
- 実行のセーブを書いてから、永続データを書く。

## 12.6 失敗の扱い

| 状態 | なるとき | セーブ | 戻すには |
| --- | --- | --- | --- |
| `Quarantined { reason }` | セーブ・永続データのロードの失敗（`LoadError`。`reason` はその表示） | そのまま残す | 台本を直して `set_program` のあと `retry` |
| `Failed { error, wait }` | 実行時エラー（`error` はその表示）、`Reply::Fail` | 再開の前のセーブを残す（`start` で失敗したときは、セーブも `wait` もない） | 台本を直して `set_program` のあと `revive` し、配り直す |

- ロードの規則（`LoadPolicy`・`migrations`）は、`Runs::new` に渡した `VmConfig` とプログラムのとおり（host/04-save/）。
- 隔離・失敗した実行は、`deliver`・`tick` の対象にならない。
- `revive` でやり直すと、`Handler` で行った外部への副作用は繰り返されうる（12.7）。

## 12.7 一貫性

- 実行を進めて保存するまでに、プロセスが落ちたとき、保存先は進める前の状態のまま残る。ホストは、同じイベントを配り直せる（少なくとも 1 回の配達）。`Handler` で行った外部への副作用は、繰り返されうる。
- 複数のプロセス・スレッドが、同じ保存先を同時に使うときの排他は扱わない。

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
}
```

- `next_seq` は、そのグループの次の番号を返し、続きを保存先に書いてから戻る（同じ番号を 2 度返さない）。
- `save` は、`save` が `Some` ならセーブと索引を、`None` なら索引だけを書き、セーブを消す（`Ended`・`start` で失敗した `Failed`）。`Quarantined` では、`Runs` は `None` を渡さず、セーブはそのまま残る（`save` を呼ぶときは、読んだセーブを渡す）。
- 同じ `RunId` の索引が 2 件あるときも、`Runs::new` は `RunsError::Index` にする（保存先をまとめたときなど）。
- 索引が読めないとき（形式の誤り）、`list` は `io::ErrorKind::InvalidData` を返し、`Runs::new` は `RunsError::Index` にする。

### 12.8.1 `MemoryStore`

- メモリの上に持つ。テストと、プロセスの中だけの用途に。
- `MemoryStore::new() -> io::Result<MemoryStore>` は、既定のグループを乱数で作る。`MemoryStore::with_group(group)` は、指定したグループにする。

### 12.8.2 `DirStore`

- `DirStore::open(dir)` は、ディレクトリ（なければ作る）を保存先にする。初めて作るときは、既定のグループを乱数で作る。
- `DirStore::open_with_group(dir, group)` は、初めて作るときの既定のグループを `group` にする。すでにある保存先の既定のグループが違えば、`io::ErrorKind::InvalidInput`。
- 置き方：
  - `group`：既定のグループの名前（UTF-8。改行を含まない）
  - `runs/<グループ>/<番号>.save`：セーブのバイト列（番号は 10 進）
  - `runs/<グループ>/<番号>.json`：索引の 1 件（12.8.3）
  - `runs/<グループ>/next_seq`：次の番号（10 進。なければ 1）
  - `persistent.bin`：永続データのバイト列
- ファイル名には `RunId` を使わない（大文字と小文字を区別しないファイルシステム・予約名でも衝突しない）。
- 書くときは、同じディレクトリに一時ファイル（`<名前>.tmp`）を書いてから名前を変える。セーブを先に、索引を後に書く。
- `list` は `runs/*/*.json` を読む（`.tmp` と、ほかの名前のファイルは無視する）。

### 12.8.3 索引の形式

UTF-8 の JSON。

```json
{"version":1,"id":"req-0001","group":"a3f9c01d7e5b2846","seq":12,"saved_at":1764720000000,"state":"waiting","wait":{"kind":"event","names":["approved","rejected"],"deadline":1765324800000}}
```

| キー | 内容 |
| --- | --- |
| `version` | 形式の版。今は `1`。ほかの版は読めない（`InvalidData`） |
| `id` | `RunId` |
| `group`・`seq` | `RunKey`。ファイルの置き場所と違えば `InvalidData` |
| `saved_at` | `Timestamp` |
| `state` | `"waiting"`・`"ended"`・`"quarantined"`・`"failed"` |
| `wait` | `state` が `"waiting"` のとき。`{"kind":"event","names":[…],"deadline":数または null}`・`{"kind":"timer","deadline":数}`・`{"kind":"host","command":名前}` |
| `reason` | `"quarantined"` のときだけ。文字列 |
| `error` | `"failed"` のときだけ。文字列 |
| `wait` | `"failed"` のときは、失敗する前の待ち（`wait` と同じ形）。`start` で失敗したときはない |
| `trace` | `RunMeta::trace` が `Some` のときだけ。文字列（12.3.3） |

- 知らないキーは無視する。
