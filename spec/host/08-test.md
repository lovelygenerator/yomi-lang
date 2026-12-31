# 8. 分岐の探索

この章は、台本の分岐を自動で巡る**探索**のコア API を定める。この章の API は、yomi-core の feature `dev`（既定では無効）で使え、`yomi_core::tools::explore` にある（不安定。[21 章](21-stability.md)）。探索は、選択と入力の答えをすべて試して、終わりに着く経路・エラーになる経路・着かない停止点を見つける。CLI の `yomi test`（[6.17](06-cli/17-test.md)）は、この API と、経路ごとの表示を保存して比べる golden で作る。この章の Rust のコードは、形を示すためのもので、型の細部は rustdoc を正とする。

## 8.1 探索の API

```rust
fn explore(
    program: &Program,
    registry: &Registry,
    config: &ExploreConfig,
    answers: &mut dyn FnMut(&Yield) -> Option<Vec<Value>>,
) -> Result<ExploreReport, VmError>;

struct ExploreConfig {
    vm: VmConfig,         // VM の設定（開始ラベル・上限など）。`seed` は使わず、`seeds` で替える
    seeds: Vec<u64>,      // 乱数の種。既定は、`VmConfig` の既定の種 1 つ
    max_states: usize,    // 調べる状態の数の上限。既定は 100_000
    start_args: Vec<Value>, // 開始ラベルの引数。既定は空
    frames: usize,        // 毎フレーム始めるラベルとして試すフレームの数。既定は 0（使わない）
    frame_args: Vec<Vec<Value>>, // フレームごとに試す引数の候補。既定は空
    max_depth: usize,     // 1 つの経路の答えの数の上限。既定は 0（上限なし）
    stop_on_violation: bool, // 最初に破れた状態で探索をやめる。既定は false
    strategy: SearchStrategy, // 状態の調べ方（下の「調べ方」）。既定は Breadth
    jobs: usize,          // 1 つの深さの候補を試すスレッドの数（下の「並列」）。既定は 1
    fuzz_runs: usize,     // 打ち切ったときのファジングの実行の回数（下の「ファジング」）。既定は 0
    start_save: Option<Vec<u8>>, // 探索を始めるセーブ（下）。既定は None
    record_graph: bool,   // 状態のつながりを報告の `graphs` に入れる（8.2）。既定は false
    orders: Orders,       // 同時に待つ流れに答える順（下の「流れに答える順」）。既定は All
}

enum SearchStrategy { Breadth, IterativeDeepening }  // #[non_exhaustive]。既定は Breadth
enum Orders { All, Stopped }                         // #[non_exhaustive]。既定は All
```

- 種ごとに、`Vm::new` で開始ラベルから探索する。`Vm::new` が失敗したとき（開始ラベルがないなど）は、`Err`。`seeds` が空なら、既定の種 1 つとみなす。 <!-- rule: explore.per-seed -->
- 種が 2 つ以上のとき、最初の種の探索で台本が一度も乱数を引かなかったら（`random`・名前つきの乱数の流れ・パッケージの `Ctx::rng` のどれも）、残りの種は同じ状態になるので探索せず、その数を報告の `seeds_skipped` に入れる。 <!-- rule: explore.unused-seeds -->
- `start_args` が空でなければ、開始ラベルを持たない VM を作り、`vm.start` のラベルを、`start_label`（[1.4b](01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）でその引数を渡して始めた状態から探索する。`start_label` が失敗したとき（引数の誤りなど）は、`Err`。 <!-- rule: explore.start-args -->
- 本流でない流れが実行時エラーで終わった経路（`Vm::failed_fibers`。[1.4](01-execution/04-run-resume.md#14-run-と-resume-の規則)）は、台本が続けられても、そのエラーの経路として報告する。 <!-- rule: explore.fiber-failures -->
- コマンドの警告（`Vm::command_warnings`。[1.4](01-execution/04-run-resume.md#14-run-と-resume-の規則)）が出た経路は、報告の `warnings` に入れ、その先の探索を続ける。 <!-- rule: explore.command-warnings -->
- ラベルの末尾（`Yield::Returned`）は、台本の終わり（`Yield::End`）と同じに扱う（`frames` が 0 のとき）。 <!-- rule: explore.returned -->
- `start_save` があれば、開始ラベルから始める代わりに、そのセーブを `Vm::load`（`vm` の設定で。[4.6](04-save/06-load.md)）でロードした状態から探索する。種は既定の 1 つだけを使い（`seeds` は使わない）、`start_args`・`frames` は使わない。ロードした VM が停止点で止まっていれば（`resolved_by` が `LabelStart` でなければ）、その停止点を最初の状態にし、止まっていなければ、`run` から始める。ロードに失敗したときは、`Err`（`SnapshotMismatch`）。ロードの報告がほしいホストは、先に `Vm::load` を呼んで確かめる。 <!-- rule: explore.start-save -->

### 毎フレーム始めるラベル（`frames`）

ホストが待機中の VM でラベルを繰り返し始める使い方（[1.4b](01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)、[host/10-bevy/03-runner.md](10-bevy/03-runner.md) の `every_frame`）を探索する。

- `frames` が 1 以上なら、開始ラベルを持たない VM を作り、`vm.start` のラベルを**フレームのラベル**とする（`start_args` は使わない）。 <!-- rule: explore-frames.start -->
- 待機中の状態（作った直後と、`Yield::Returned` のあと）では、始めたフレームの数が `frames` より少なければ、`frame_args` の候補を、順に 1 つずつ試す。候補ごとに、その引数で `start_label` を呼び、止まる所まで進める（`frame_args` が空なら、引数なしの 1 通り）。`frames` 回目のフレームのラベルの末尾は、経路の終わりとする。 <!-- rule: explore-frames.idle-state -->
- `start_label` が失敗した候補（引数の数・型の誤り）は、エラーの経路として報告する。 <!-- rule: explore-frames.failed-candidates -->
- `Yield::End` は、残りのフレームによらず、経路の終わりとする。 <!-- rule: explore-frames.end -->
- 待機中の状態も、停止点と同じく比べる。`frames` が 1 以上のときは、始めたフレームの数も状態に含める（同じ中身でも、始めたフレームの数が違えば別の状態）。そのため、どの経路も、フレームの開始をちょうど `frames` 個まで含む。状態の数は、最大で `frames` 倍になる。 <!-- rule: explore-frames.compare -->
- フレームのラベルは、始めたときに入ったラベルとして数える（`unreached_labels`）。 <!-- rule: explore-frames.labels-entered -->
- 永続データは、空から始める（`VmConfig::persistent` は使わない）。本文の差し替え表は、使わない。 <!-- rule: explore-frames.persistent -->
- 探索は、決定的である。同じプログラム・登録表・設定・`answers` なら、同じ報告になる。 <!-- rule: explore.deterministic -->

### 答えの候補

停止点ごとに、次の候補を、この順に 1 つずつ試す。

| 停止点 | 候補 |
| --- | --- |
| 選択（糖衣の選択。[language の 11.1](../language/11-stops-fibers/01-choice.md)） | 渡した一覧の、すべての番号（先頭から）。`answers` は呼ばない |
| 戻り値が `()` のコマンド（素の行・引用行を含む） | `Value::Unit` の 1 つ。`answers` は呼ばない |
| 選択の糖衣につないだコマンドを、直接呼んだもの | `answers` が返した値。`None` か空なら、第 1 引数の一覧のすべての番号 |
| そのほか | `answers` が返した値（返した順）。重なりは除く |

- 候補が 1 つもない停止点は、**答えられない停止点**として報告し（[8.2](#82-報告)）、その先は探索しない。ホストが答えに失敗したとき（保存先を読めないなど）は、`stuck_reason` が返す文を、報告の `reason` に入れる（既定は `None`）。 <!-- rule: explore-answers.unanswered -->
- 候補を `resume` したときのエラー（型が合わない値・戻り値の検査の失敗）は、実行時エラーと同じく、エラーの経路として報告する。 <!-- rule: explore-answers.resume-error -->
- 標準パッケージのコマンドの候補は、`yomi_std::test_answers`（[8.4](#84-標準パッケージの答え)）が返す。ホストは、自分のコマンドの候補を足した関数を渡す。 <!-- rule: explore-answers.std -->
- `literals(program)` は、プログラム（パッケージを含む）のコードに書いた整数・小数・文字列のリテラルを返す（`Literals { ints, floats, strs }`。整数と小数は小さい順、文字列は短い順。重なりは除く。コンパイルのときに計算した定数式は、計算した値で入る：`4 + 30` は `34`）。候補を作るのに使う（[22.4](22-contract.md#224-答えの候補)）。 <!-- rule: explore-answers.literals -->

### 中へ入らないラベル（`#[explore(skip)]`）

- `#[explore(skip)]` のラベル（[language の 3.12](../language/03-items/12-label-attributes.md)）に入ると、本体の代わりに、そのラベルの入り口に 1 つだけある停止点で止まったものとして扱う。候補は、戻り値の候補（同じ節の表）で、答えた値がラベルの戻り値になる。`answers`・`answered`・`inspect` は、この停止点では呼ばない。`watched_labels` のラベルなら、入ったときの検査（下）はする。 <!-- rule: explore-skip-api.treated-as-stop -->
- この停止点も状態に数える。同じ状態でまた入ったら、その先は探索しない。 <!-- rule: explore-skip-api.state -->
- 待っている停止点の中に、これがあれば、ほかの停止点より先に答える（`Orders` によらない）。 <!-- rule: explore-skip-api.first -->
- 段（[8.2](#82-報告) の `Step`）の `stop` はラベルの名前（`モジュール::ラベル`）、`command` は空、`kind` は `Command`、`answer` は戻り値。経路の名前（[8.3](#83-経路)）は、候補が 2 つ以上なら `r` と候補の番号（1 から）を足す。 <!-- rule: explore-skip-api.step-name -->
- `vm.start` のラベルと、`start_save` でロードしたときに中にいるラベルには、中へ入る。 <!-- rule: explore-skip-api.start-label -->
- `skip_labels(program)` は、ホストが探索の経路を自分で再生するときに使う：`#[explore(skip)]` のラベルの本体を、この停止点に置き換えたプログラムを返す。`skipped(vm)` は、今の停止点がこれなら、ラベルの名前と候補を返す。答えは `resume_skipped(vm, 値)` で渡す（`Vm::resume` は使えない）。 <!-- rule: explore-skip-api.skip-labels -->

### 流れに答える順（`orders`）

2 つ以上の流れ（[language の 11.4](../language/11-stops-fibers/04-fibers.md)）が同時に停止点で待つとき、ホストがどの停止点から答えるかは決まっていない。探索は、その順も分岐として試す。

- `Orders::All`（既定）は、状態ごとに、待っているすべての停止点について、候補を試す。流れは止まった順、候補は上の順。
  - `flow::wait` で待つ流れは、残りの秒数が最も短い 1 つだけを試す（同じなら、先に止まったもの）。長い待ちが、短い待ちより先に終わることはないためである。残りの秒数の決まらない待ちは、いつも試す。`flow::wait` を終わらせると、その残りの秒数だけ、ほかの `flow::wait` の時間も進む。 <!-- rule: explore-order.wait-shortest -->
  - 選択などほかの停止点と `flow::wait` の前後は、どちらも試す（答える前に時間切れになる経路を調べるため）。 <!-- rule: explore-order.both-orders -->
- `Orders::Stopped` は、最も早く止まった停止点だけを試す。 <!-- rule: explore-order.stopped -->
- 答えられない停止点があっても、ほかの流れの停止点は試す。 <!-- rule: explore-order.unanswered-others -->
- 待っている停止点が 1 つなら、どちらも同じである。 <!-- rule: explore-order.single -->

### 状態の検査（`inspect`）

`explore_with` は、答えと世界（ホストが VM の外に持つ状態）を `ExploreHost` で受け取る。`explore` は、`answers` だけのホストで `explore_with` を呼ぶ。

```rust
trait ExploreHost {
    fn answers(&mut self, stop: &Yield) -> Option<Vec<Value>>;
    fn world(&mut self) -> Vec<u8> { Vec::new() }
    fn world_key(&mut self) -> Vec<u8> { self.world() }
    fn set_world(&mut self, world: &[u8]) {}
    fn inspect(&mut self, vm: &Vm<'_>, arrived: Arrived) -> Option<Violation> { None }
    fn answered(&mut self, stop: &Yield, answer: &Value) {}
    fn stuck_reason(&mut self) -> Option<String> { None }
    fn watched_labels(&mut self) -> Vec<String> { Vec::new() }       // "モジュール::ラベル"
    fn reached(&mut self, vm: &Vm<'_>, arrived: Arrived) -> Vec<usize> { Vec::new() }
    fn fork(&self) -> Option<Box<dyn ExploreHost + Send + '_>> { None }
}

enum Arrived { Stop, Idle, End, Entered }  // #[non_exhaustive]
struct Violation { rule: usize, message: String }   // Violation::new(rule, message)
```

- `inspect` は、`run` が止まるたびに呼ぶ：停止点に着いたとき（`Stop`）・待機中の状態に着いたとき（`Idle`。`frames` のとき）・終わりに着いたとき（`End`）。同じ状態に着いたときも呼ぶ。答えの `answers` のあと、その状態の `world` を読む前に呼ぶ。 <!-- rule: explore-inspect.when -->
- `Some` を返すと、その状態を**破れた状態**として報告し（[8.2](#82-報告) の `violations`）、その先を探索しない。終わりで破れたときは、その経路を `paths` に入れない。 <!-- rule: explore-inspect.violation -->
- 同じ `rule` が同じ停止点（終わりはまとめて 1 つ）で破れたときは、最初の 1 つだけを報告する。幅優先なので、報告の経路は最短である。 <!-- rule: explore-inspect.dedup -->
- `stop_on_violation` が真なら、最初の破れた状態で探索の全体をやめ、報告の `halted` を立てる。 <!-- rule: explore-inspect.stop-on-violation -->
- `vm` は、`Vm::evaluate_module`（[9.10](09-debug.md#910-式の評価)）で式を評価できる。 <!-- rule: explore-inspect.evaluate -->
- `inspect` は、世界を変えてよい（経路の記録を世界に持つため）。変えた世界が、その状態の世界になる。 <!-- rule: explore-inspect.world -->
- `world_key` は、世界のうち、状態の比べに使うバイト列を返す（既定は `world`）。同じバイト列なら、`world` が違っても、その先の答えと検査は同じでなければならない。流れの番号を世界に持つホストが、番号を除いて返すために使う。 <!-- rule: explore-inspect.world-key -->
- 種ごとの探索は、`explore_with` を呼んだときのホストの世界から始める（種の初めに `set_world` で戻す）。 <!-- rule: explore-inspect.world-per-seed -->
- `answered` は、停止点に候補を渡す直前（停止点の世界を `set_world` で戻したあと）に、その停止点と候補で呼ぶ（フレームの開始では呼ばない）。世界を変えてよい（答えの記録を世界に持つため）。 <!-- rule: explore-inspect.answered -->
- `fork` は、同じに答え・世界を扱い・状態を検査するホストの写しを返す（`jobs` のスレッドに渡す）。写しの世界は、元のホストの世界から `set_world` で戻す（写しの `world` を元のホストで戻すこともある）ので、同じ形でなければならない。`None` なら、探索は 1 つのスレッドで動く。 <!-- rule: explore-inspect.fork -->

### ラベルに入ったときの検査（`watched_labels`）

- `watched_labels` が空でなければ、探索は、`run` の代わりにデバッグ用の実行（`run_debug`。[9.4](09-debug.md)）で進め、そのラベルに入るたび（[9.2](09-debug.md) の `on_enter`）に一時停止して、`inspect` を `Arrived::Entered` で呼ぶ。`vm` は一時停止中で、0 番目のフレームが入ったラベルである（`Vm::evaluate_cached` で、その引数を使った式を評価できる）。入ったラベルは `Vm::call_stack` の 0 番目で分かる。`watched_labels` は、種ごとの探索の初めに 1 回呼ぶ。 <!-- rule: explore-watch.labels -->
- `Arrived::Entered` で `Some` を返すと、その経路を破れた状態として報告し（報告の `at` は `モジュール::ラベル`）、その先を探索しない。`None` なら、実行を続ける。 <!-- rule: explore-watch.entered-violation -->
- `Arrived::Entered` は状態ではない（比べず、世界を読まない）。`inspect` が世界を変えたときは、次に着いた状態の世界になる。 <!-- rule: explore-watch.entered-not-state -->

### 着いたことの証拠（`reached`）

- `reached` は、`inspect` と同じ時（`Arrived::Entered` を含む）に、`inspect` のあとで呼ぶ（`inspect` が `Some` を返したときは呼ばない）。`Orders::All` で 2 つ以上の流れが待つときは、その停止点を 1 つずつ VM の「今の停止点」（`Vm::current`）にして呼ぶ。返した番号ごとに、最初にそこへ着いた経路を、報告の `witnesses` に入れる（2 回目からは入れない）。幅優先なので、最短の経路である。 <!-- rule: explore-watch.reached -->

### 状態と打ち切り

- 停止点に着くたびに、**状態**を比べる。状態は、スナップショット（[1.8](01-execution/08-save.md)）の内容から履歴を除いたものに、`persistent var` と通過済みの停止点を加えたもの。乱数の状態を含む。`flow::wait` で待つ流れの残りの秒数と、`Orders::Stopped` のときは流れが止まった順も含む（`Orders::All` では、順は結果を変えないので含めない）。 <!-- rule: explore-state.compare -->
- 流れとチャネルの番号（`FiberId` など）は、大小の順だけを比べ、値は比べない（番号は、`spawn` と `channel()` のたびに増える。台本からは読めないので、結果を変えない）。繰り返しのたびに流れを作る台本も、同じ状態に戻る。 <!-- rule: explore-state.numbers -->
- 報告の経路の `fiber` は、その経路を先頭から実行したときに付く番号である（番号だけが違う状態に着いた経路も、自分の番号で書く）。 <!-- rule: explore-state.path-numbers -->
- ただし、台本が読めない記録は、比べに含めない。プログラムが組み込み関数 `visited`（[language/11-stops-fibers/](../language/11-stops-fibers/README.md)）を使わないときは、入ったラベルの記録を、`seen` を使わないときは、通過済みの停止点を、比べから外す（VM の中の記録は、そのまま進む）。 <!-- rule: explore-state.unreadable-excluded -->
- すでに着いた状態に着いたときは、その先を探索しない（経路の扱いは [8.3](#83-経路)）。 <!-- rule: explore-state.visited -->
- 状態の数が `max_states` に達したら、探索をやめ、報告の `truncated` を立てる。 <!-- rule: explore-state.max-states -->
- `max_depth` が 1 以上なら、開始から `max_depth` 個の答えで着いた状態から先を探索せず、報告の `depth_limited` を立てる。 <!-- rule: explore-state.max-depth -->
- 1 回の `run` は、`VmConfig::max_cost_per_run` の上限を受ける。超えたときは、エラーの経路（`cost_limit_exceeded`）として報告する。 <!-- rule: explore-state.cost -->
- 探索は幅優先で、候補の順に進む（状態の数が増え続ける台本でも、浅い所の分岐を先に調べるため）。探索のあいだ、履歴は持たない（`VmConfig::history_limit` は 0 として動かす）。 <!-- rule: explore-state.breadth-first -->

### 調べ方（`strategy`）

- `Breadth`（既定）は、上の幅優先の探索で、状態のつながり（グラフ）を持つ。経路（`paths`）と進行不能の状態（`dead_ends`）は、このつながりから作る。 <!-- rule: explore-search.breadth -->
- `IterativeDeepening` は、深さの上限を 1 から 1 ずつ上げながら、深さ優先で探索する（反復深化）。状態ごとに着いた最も浅い深さだけを覚え、スナップショットは今の経路の分だけ持つので、幅優先より使うメモリが少ない。上限で切った状態がなくなったら（または `max_depth`・`max_states`・最初の違反でやめたら）終わる。
  - 破れた状態・エラー・答えられない停止点・`witnesses` は、浅い上限から順に見つけるので、幅優先と同じ長さの（最短の）経路で報告する（同じ長さの経路が複数あるときは、どれを報告するかが幅優先と違うことがある）。`states`・`truncated`・`depth_limited`・着かなかった停止点と選択肢とラベルは、幅優先と同じに数える。 <!-- rule: explore-search.iddfs.reports -->
  - つながりを持たないので、`paths` と `dead_ends` は空である。同じ状態を上限ごとに調べ直すので、時間は幅優先より長い。 <!-- rule: explore-search.iddfs.no-graph -->
  - `jobs` は使わない（1 つのスレッドで動く）。 <!-- rule: explore-search.iddfs.jobs -->

### 並列（`jobs`）

- `jobs` が 2 以上で、ホストの `fork` がスレッドの数だけ写しを返すとき、幅優先の探索は、深さごとに、その深さのすべての候補をスレッドに分けて試す（スレッドごとに VM とホストの写しを持つ）。結果は候補の順にまとめるので、報告は 1 つのスレッドのときと同じになる。 <!-- rule: explore-search.jobs -->
- `fork` が `None` を返すホスト、`std` のないビルド（no_std）、候補が 1 つの深さでは、1 つのスレッドで動く。 <!-- rule: explore-search.jobs-fallback -->

### ファジング（`fuzz_runs`）

- `fuzz_runs` が 1 以上で、探索が `max_states` で打ち切ったとき（`stop_on_violation` でやめたときを除く）、探索のあとで、開始から答えを選んで進む実行を `fuzz_runs` 回繰り返す。実行は種を順に替え、答えの数が `max_depth`（0 なら 256）に達したら終わる。 <!-- rule: explore-fuzz.when -->
- 答えは、候補（「答えの候補」と同じ）から、決まった種の乱数で選ぶ（同じ設定なら、毎回同じ実行になる）。`int` の候補には、ときどき ±1〜3 を足した値も試す。それで `resume` に失敗した値は、エラーにせずに実行をやめる。 <!-- rule: explore-fuzz.answers -->
- 着いていなかった停止点・ラベル・選択肢に着いた実行の答えの選び方を覚え、あとの実行はその途中から選び直す（カバレッジ誘導）。実行で着いた停止点・ラベル・選択肢と、`reached` の番号は、探索と同じく報告に入れる。 <!-- rule: explore-fuzz.coverage -->
- 実行で破れた規則（`inspect`）か実行時エラーを見つけたら、まだ報告にない規則（`Violation::rule`）・エラーのコードなら、**縮小**して報告に入れ、`fuzzed` を立てる。縮小は、同じ規則（エラーなら同じコード）で破れるまま、答えを減らし、答えを候補の中のより前のものに替え、整数を 0 に、半分に、文字列を空に、半分に替えることを、良くならなくなるまで（最大 400 回の実行）繰り返す。縮小した経路は、最短とは限らない。 <!-- rule: explore-fuzz.findings -->
- `stop_on_violation` が真なら、ファジングで最初に破れた規則を見つけたところでやめる。 <!-- rule: explore-fuzz.stop-on-violation -->

## 8.2 報告

```rust
struct ExploreReport {
    paths: Vec<TestPath>,           // 終わりに着いた経路（8.3）
    errors: Vec<ErrorPath>,         // 実行時エラーに着いた経路
    unanswered: Vec<StuckPath>,     // 答えられない停止点で止まった経路
    warnings: Vec<WarningPath>,     // コマンドの警告が出た経路
    unreached_stops: Vec<String>,   // 一度も着かなかった停止点
    unchosen_options: Vec<String>,  // 一度も選ばれなかった選択肢
    unreached_labels: Vec<String>,  // 一度も入らなかったラベル（"モジュール::ラベル"）
    skipped_labels: Vec<String>,    // 中へ入らなかったラベル（8.1 の `#[explore(skip)]`。"モジュール::ラベル"）
    states: usize,                  // 調べた状態の数
    truncated: bool,                // `max_states` で打ち切った
    violations: Vec<ViolationPath>, // 破れた状態（見つけた順）
    depth_limited: bool,            // `max_depth` で探索しなかった状態がある
    halted: bool,                   // `stop_on_violation` で探索をやめた
    witnesses: Vec<WitnessPath>,    // `reached` が返した番号ごとの、最初の経路（見つけた順）
    dead_ends: Vec<DeadEndPath>,    // 進行不能の状態（下）
    seeds_skipped: usize,           // 乱数を引かなかったので探索しなかった種の数（8.1）
    strategy: SearchStrategy,       // 調べ方（8.1）
    fuzz_runs: usize,               // ファジングの実行の回数（8.1。打ち切らなかったときは 0）
    graphs: Vec<StateGraph>,        // 状態のつながり（下。`record_graph` のときだけ）
}

struct Step {
    fiber: FiberId,      // 答えた流れ
    stop: String,        // 停止点の名前（下）
    command: String,     // 止まったコマンドの名前
    kind: StopKind,      // 停止点の種類（host/04-save/ の 4.3）
    answer: Value,       // 渡した答え（選択は番号。0 から）
    option_id: Option<String>,  // 選択のとき、選んだ選択肢の安定 ID
    frame_args: Option<Vec<Value>>, // フレームの開始のとき、渡した引数（下）
}

struct TestPath  { name: String, seed: u64, steps: Vec<Step> }
struct ErrorPath { seed: u64, steps: Vec<Step>, error: VmError, fuzzed: bool }  // fuzzed はファジングで見つけたもの
struct StuckPath { seed: u64, steps: Vec<Step>, stop: String, command: String, reason: Option<String> }
struct WarningPath { seed: u64, steps: Vec<Step>, warning: CommandWarning, fuzzed: bool }
struct ViolationPath {
    seed: u64,
    steps: Vec<Step>,          // 破れた状態までの答え
    at: Option<String>,        // 停止点の名前。待機中はフレームのラベルの名前。終わりは None
    arrived: Arrived,
    violation: Violation,
    variables: Vec<Variable>,  // その時点のモジュール変数（`save var`・`persistent var`）
    fuzzed: bool,              // ファジングで見つけた（8.1）
}
struct WitnessPath { rule: usize, seed: u64, steps: Vec<Step>, at: Option<String>, arrived: Arrived, fuzzed: bool }
struct DeadEndPath { seed: u64, steps: Vec<Step>, at: String }   // at は停止点の名前か、待機中ならフレームのラベル

struct StateGraph { seed: u64, states: Vec<GraphState>, edges: Vec<GraphEdge> }
struct GraphState { at: Option<String>, broken: bool }
struct GraphEdge  { from: usize, to: usize, step: Step }
```

- `steps` は、開始から、その経路で渡した答えの列（`Value::Unit` の答えも含む）。`frames` のときは、フレームの開始も 1 つの段にする：`frame_args` が `Some`（渡した引数）、`stop` はフレームのラベルの名前（`モジュール::ラベル`）、`command` は空、`kind` は `Command`、`answer` は `Value::Unit`、`option_id` は `None`。同じ種で、同じ流れに同じ答えを渡していけば、同じ所に着く（再現の手順になる）。 <!-- rule: explore-report.steps -->
- **停止点の名前**：安定 ID があれば `モジュール::ラベル#id`。なければ `モジュール::ラベル:行`（行は 1 から）。選択肢の名前も同じ（選択肢の行）。 <!-- rule: explore-report.stop-names -->
- `skipped_labels` は、`#[explore(skip)]` のラベルのうち、一度でも入ったもの。台本の順に並べる。その中の停止点と選択肢、その中から入るラベル（`select` の腕を含む）で一度も入らなかったものは、`unreached_stops`・`unchosen_options`・`unreached_labels` に入れない。 <!-- rule: explore-report.skipped-labels -->
- `unreached_stops`・`unchosen_options`・`unreached_labels` は、すべての種を合わせて決める。台本の順に並べる。パッケージのソースのラベルと、その中の停止点・選択肢は含めない。`truncated` のときは、着かなかったのが打ち切りのためかもしれない（報告はするが、確かではない）。 <!-- rule: explore-report.unreached -->
- `errors` は、同じ停止点・同じ種類のエラーにつき 1 つ（最初に見つけた経路）。`unanswered` も、同じ停止点につき 1 つ。 <!-- rule: explore-report.errors -->
- `warnings` は、同じ位置（モジュール・行）・同じコードにつき 1 つ（最初に見つけた経路）。`steps` は、警告が出るまでに渡した答え。 <!-- rule: explore-report.warnings -->
- `stop_names(program)` は、プログラムのすべての停止点の名前（下の「停止点の名前」）を、台本の順に返す（契約の `reach` の対象を確かめるため）。 <!-- rule: explore-report.stop-names-fn -->
- `stop_name_at(vm)` は、VM が止まっている停止点の名前を返す（止まっていなければ `None`。セーブの見本の名前に使う）。 <!-- rule: explore-report.stop-name-at -->
- `dead_ends` は、**進行不能の状態**：展開し終えた状態（すべての候補を試した状態）のうち、どの続きでも、終わりにも、展開していない状態（`max_states`・`max_depth` で打ち切った状態、答えられない停止点、エラー・破れた状態に着く候補）にも着かない状態。同じ停止点（`at`）につき 1 つ、最初に着いた経路を入れる。打ち切りがあっても、展開していない状態へ着く続きのある状態は入れないので、偽の報告にはならない。 <!-- rule: explore-report.dead-ends -->

- `graphs` は、**状態のつながり**：`record_graph` が真で、`strategy` が `Breadth` のとき、種ごとに 1 つ、探索した状態と、それらを結ぶ答えを入れる（`IterativeDeepening` では空）。`states[0]` は終わり、`states[1]` は開始の状態で、残りは着いた順。`at` は `ViolationPath` の `at` と同じ書き方で、終わりと、探索をやめたときに残った状態では `None`。`broken` は、その状態からの答えのどれかが、エラーか破れた状態に着いたか。`edges` は、試した順に、ある状態で渡した答え（`step`）と、着いた状態（同じ状態のこともある）を入れる。エラー・破れた状態・答えられない停止点・打ち切りで先のない答えは入れない。 <!-- rule: explore-report.graphs -->
## 8.3 経路

- 経路は、開始から終わり（`Yield::End`）までの答えの列である。 <!-- rule: explore-paths.path -->
- 各状態から終わりへの**続き**は、最も短いもの（同じ長さなら、候補の順で先のもの）である。終わりに着く続きがない状態へ向かう候補は、経路に入れない（そこから先のエラーなどは、`errors` と `unanswered` で報告している）。 <!-- rule: explore-paths.continuation -->
- `paths` は、終わりに着く続きのある状態から出るどの候補も、少なくとも 1 つの経路が通るように選ぶ。経路は、開始からその候補までの最短の道、その候補、終わりまでの続き、である。経路の数を少なくするため、あとに見つけた候補から順に選び、すでに選んだ経路が通った候補は、選ばない。結果は、候補を見つけた順に並べる。 <!-- rule: explore-paths.cover -->
- **経路の名前**：経路の中の選択の答えを、選んだ選択肢の安定 ID（なければ `c` と、一覧の 1 始まりの番号）で表し、フレームの開始を `f` と候補の 1 始まりの番号で表して、`-` でつなぐ。中へ入らなかったラベル（[8.1](#81-探索の-api)）の戻り値は、候補が 2 つ以上なら `r` と候補の 1 始まりの番号で表す。どれもなければ `main`。
  - `seeds` が 2 つ以上なら、先頭に `s<種>-` を付ける。 <!-- rule: explore-paths.name.seed -->
  - 同じ名前が重なれば、探索の順で、2 つめから `~2`・`~3` … を付ける。 <!-- rule: explore-paths.name.duplicate -->
  - 200 文字を超えるときは、先頭の 180 文字に、`~` と、名前全体の FNV-1a（64 ビット）の 16 桁の 16 進数（小文字）を続ける。 <!-- rule: explore-paths.name.long -->
- 名前は、ファイル名に使える文字（`a-z`・`0-9`・`_`・`-`・`~`）だけになる。 <!-- rule: explore-paths.name.characters -->

## 8.4 標準パッケージの答え

```rust
fn test_answers(registry: &Registry, stop: &Yield) -> Option<Vec<Value>>;   // yomi_std
```

| コマンド | 候補（重なりは除く） |
| --- | --- |
| `input::text` | `default`、空の文字列、`a` を `max_len` 個並べた文字列（`max_len` が 100000 を超えるときは、100000 個） |
| `input::integer` | `default`、`min`、`max` |
| `input::confirm` | `true`、`false` |
| `event::wait` | `names` の順に、名前ごとに `Arrived(名前, データ)`。データは、`--event`（[6.17](06-cli/17-test.md)）で名前に指定したもの（指定の順）。指定がなければ空の文字列 1 つ。`timeout` が `Some` なら、最後に `TimedOut` |
| そのほか | `None` |

- コマンドの名前を調べるため、登録表を受け取る。 <!-- rule: std-answers.registry -->
- 名前ごとのデータは、`test_answers_with_events(registry, stop, events)`（`events` は `(名前, データ)` の組の並び）で渡す。`test_answers` は、`events` が空のときと同じ。その停止点の `names` にない名前の指定は使わない。名前に指定があるとき、空のデータの候補は含めない（空も試すなら `名前=` と指定する）。 <!-- rule: std-answers.per-name -->
- 戻り値が `()` のコマンド（`flow::wait` など）は、[8.1](#81-探索の-api) のとおり、コアが答える。 <!-- rule: std-answers.unit -->
- ホストのコマンドの候補には、`yomi_core::tools::explore::answers_by_type(registry, ty)` を使える。戻り値の型が `bool` なら両方の値、データを持たないヴァリアントだけの `enum` ならすべてのヴァリアント、そのほかは `None`。 <!-- rule: std-answers.host-commands -->
