# 9. デバッグ

この章は、台本をソースの行の単位で追い、止め、調べるための、コアの約束を定める。この章の API は、yomi-core の feature `dev`（既定では無効）で使え、`yomi_core::tools::debug` にある（不安定。[21 章](21-stability.md)）。式の評価（[9.10](#910-式の評価)）は feature `repl` で使える（`dev` は `repl` を有効にする）。`CompileOptions::keep_variables` は、feature によらず使える。ブレークポイント・ステップ実行・呼び出しの確認・トレースの土台である。コマンドライン（`yomi debug`）と Debug Adapter Protocol のサーバー（`yomi dap`）は、この上に作る（別の章）。この章の Rust のコードは、形を示すためのもので、型の細部は rustdoc を正とする。

## 9.1 考え方

- **補足**：通常の実行（`run`・`resume`）は、この章の機能を使わない。**デバッグ用の実行（`run_debug`）を使ったときだけ**、行の切り替わりごとに、ホストが渡した**フック**が呼ばれる。通常の実行の速さは変わらない。
- 止める・止めないは、フックが決める。ブレークポイント・ステップ・トレースは、フックの作り方の違いである。コアは、よく使う組み合わせを `Debugger` として用意する（[9.6](#96-debuggerブレークポイントとステップ)）。 <!-- rule: debug.hook-decides -->
- 止まる単位は、**ソースの行**である。`fn`・ラムダ式・高階メソッド（`map` など）の本体の中も、行ごとに追える。 <!-- rule: debug.line-unit -->
- デバッグ用の実行が止まるのは、停止点（`Yield::Stop`）とは別の、**一時停止**である。一時停止中は、セーブ・スナップショット・`reload` はできない（停止点でだけできる）。 <!-- rule: debug.stops-at -->

## 9.2 行イベントとフック

```rust
trait DebugHook {
    fn on_line(&mut self, event: &LineEvent) -> HookAction;
    fn on_enter(&mut self, event: &EnterEvent) -> HookAction { HookAction::Continue }
}

struct EnterEvent<'a> {
    module: &'a str,       // 入ったラベルのモジュール
    label: &'a str,        // 入ったラベルの名前
    depth: usize,          // 入ったあとの呼び出しの深さ（9.3）
}

struct LineEvent<'a> {
    module: &'a str,       // 行があるモジュール
    unit: &'a str,         // 行があるラベルまたは `fn` の名前（コンパイラが作る関数は、`<` で始まる名前）
    kind: UnitKind,        // Label / Fn
    line: u32,             // 1 から数える行番号
    depth: usize,          // 呼び出しの深さ（9.3）
}

enum HookAction { Continue, Pause }
```

**行イベント**は、命令を実行する直前に、次のときに起こる。

- 直前に実行した命令と、**ラベルまたは `fn` が違う**、または**行が違う**。 <!-- rule: debug-line.event.changed -->
- 初めて実行するとき（直前の命令がないとき）。 <!-- rule: debug-line.event.first -->

次の場合は、起こらない。

- 一時停止から続けるとき、止まった行の最初の命令（もう知らせたため）。 <!-- rule: debug-line.no-event.resume-from-pause -->
- 停止点（`Yield::Stop`）から `resume` して `run_debug` を続けるとき、停止点の命令と同じ行の、続きの命令（戻り値を受ける代入など）。 <!-- rule: debug-line.no-event.resume-from-stop -->

次のあとは、「直前の命令」を忘れる（続きの最初の命令で、必ず起こる）。`run`（通常の実行）・`restore`・`load`・`reload`。

- 行のない命令（コンパイラが足した命令。行番号が 0）では、起こらない。 <!-- rule: debug-line.no-line-instructions -->
- `fn` から戻った直後は、呼び出した行（呼び出し元の、行の途中）で、もう一度起こる。ラベルの終わり（暗黙の `end`）は、ラベルを宣言した行の行イベントを起こす。 <!-- rule: debug-line.after-return -->
- フックが `Pause` を返すと、その命令を実行せずに、`run_debug` が `DebugYield::Paused` を返す。`Continue` なら、そのまま実行する。 <!-- rule: debug-line.pause-before -->
- 1 行の中で何度も繰り返す処理（1 行に書いた `while` など）は、行が変わらないので、続けて起こらない。 <!-- rule: debug-line.repeat-in-line -->

**入るイベント**（`on_enter`）は、ラベルの実行を始めたとき、そのラベルの最初の命令の前（その命令の行イベントより前）に起こる：開始ラベル（`Vm::new` で始めたもの）・`jump`・`call`・ホストの `start_label`。引数は、もう入っている。`spawn` で始めた流れは、デバッグ用の実行の中で始めた流れが、デバッグ用の実行の中で初めて動くときに起こる（通常の実行で始めた流れ・動き始めた流れでは起こらない）。インラインの `spawn { … }` のブロック（コンパイラが作るラベル）では起こらない。`fn` から戻ったとき・ラベルの中のループで先頭に戻ったとき・一時停止から続けるときは、起こらない。

- フックが `Pause` を返すと、`run_debug` が `DebugYield::Paused` を返し、続けると、同じラベルの入るイベントは起こさずに、最初の命令（の行イベント）から進む。 <!-- rule: debug-entry.pause -->
- パッケージのソースのラベルでも起こる（行イベントと違い、隠さない。契約がパッケージのラベルを指せるため）。 <!-- rule: debug-entry.package-source -->

## 9.3 呼び出しの深さ

`depth` は、呼び出しの入れ子の数である。ラベルの `call` と、`fn`・ラムダ式の呼び出し（高階メソッドの本体を含む）を、1 つずつ数える。最初のラベルの中は 0。

- ステップ実行（[9.6](#96-debuggerブレークポイントとステップ)）は、`depth` の比べで、「中へ入る・飛ばす・出る」を決める。 <!-- rule: debug-depth.stepping -->
- `jump` は、深さを変えない。 <!-- rule: debug-depth.jump -->
- コンパイラが本体を呼び出し元に展開した `fn` の呼び出し（[1.7a](01-execution/07-determinism.md#17a-コードの形)）も、呼んだときと同じに、1 つの呼び出しとして数える。行イベント・`call_stack`・`frame_variables`・`set_frame_variable`・`evaluate`（[9.5](#95-呼び出しの確認)・[9.9](#99-エラー)・[9.10](#910-式の評価)）でも、呼んだときと同じフレームとして見える。 <!-- rule: debug-depth.inlined -->

## 9.4 デバッグ用の実行

```rust
enum DebugYield {
    Stop(Yield),     // 通常の実行と同じ停止点（`Yield::Stop`）、または終わり（`Yield::End`）
    Paused,          // フックが一時停止を求めた
}

impl Vm {
    fn run_debug(&mut self, hook: &mut dyn DebugHook) -> Result<DebugYield, VmError>;
    fn is_paused(&self) -> bool;
}
```

- `run_debug` は、`run` と同じく、実行を始める（`Ready`）ときと、一時停止から続けるときに呼べる。停止中（`resume` を待っている）に呼ぶと、`run` と同じエラー（`AlreadyStopped`）。 <!-- rule: run-debug.like-run -->
- 停止点で `Yield::Stop` を受けたら、ホストは、通常どおり `resume` してから、また `run_debug` を呼ぶ。 <!-- rule: run-debug.stops -->
- 一時停止中に、`run`（通常の実行）を呼ぶと、フックなしで、続きを実行する。一時停止中の `resume`・`save`・`snapshot`・`reload` は、`NotStopped`。 <!-- rule: run-debug.plain-run -->
- 実行の上限（仕事の量）・中断（`InterruptHandle`）は、デバッグ用の実行でも、通常と同じように効く。一時停止のあいだの時間は、数えない。 <!-- rule: run-debug.limits -->
- 実行時エラーは、通常と同じ（VM は、続けられない状態になる）。エラーの位置は、調べられる（[9.11](#911-実行時エラーのあとの調べ)）。 <!-- rule: run-debug.runtime-error -->

## 9.5 呼び出しの確認

```rust
struct FrameInfo {
    module: String,
    name: String,        // ラベルまたは `fn` の名前
    kind: UnitKind,
    line: u32,           // そのフレームがいま実行している行（上のフレームを呼んでいる行）
}

impl Vm {
    fn call_stack(&self) -> Result<Vec<FrameInfo>, VmError>;
    fn call_stack_of(&mut self, fiber: FiberId) -> Result<Vec<FrameInfo>, VmError>;
    fn frame_variables(&self, frame: usize) -> Result<Vec<Variable>, VmError>;
}
```

- どちらも、**一時停止中**と、**停止点で止まっているとき**と、**実行時エラーのあと**（[9.11](#911-実行時エラーのあとの調べ)）に呼べる。それ以外は `NotStopped`。 <!-- rule: debug-inspect.when -->
- `call_stack` は、いちばん内側のフレームから外側へ並べる（`frame` の 0 が、いま実行しているところ）。ラベルの `call` と、`fn`・ラムダ式の呼び出しが、同じ並びに入る。`call` のブロック（[language の 10.3](../language/10-labels.md#103-ブロックを受け取るラベル)）を実行しているところは、ブロックを書いたラベルのフレームとして 1 つ入り、その変数は、ブロックを書いたラベルの変数（ブロックの中の `let` と値の名前を含む）。`yield` での「中へのステップ」は、ブロックの最初の行で止まる。停止点で止まっているときの 0 番目の行は、その停止点の行。 <!-- rule: debug-inspect.call-stack -->
- 流れが複数あるとき（[language の 11.4](../language/11-stops-fibers/04-fibers.md)）、中断点・ステップは、どの流れでも止まる。`call_stack`・`frame_variables` は、一時停止した流れ（停止点では `current` の流れ）のもの。`call_stack_of(fiber)` は、ほかの流れのコールスタック（待っている停止点・`join` の行。まだ動いていない流れは、ラベルの先頭）を返す。生きていない流れ、一時停止中・停止点でないときは `NotStopped`。生きている流れは `Vm::fibers()`（[1.4](01-execution/04-run-resume.md#14-run-と-resume-の規則)）で得る。 <!-- rule: debug-inspect.fibers -->
- `frame_variables` は、そのフレームの**ローカル変数**（引数を含む。名前が `$` で始まる隠しの変数と、関数の型の変数は除く）を、`Variable`（`local` は真）で返す。モジュール変数・ホストの変数は、`Vm::variables()` の既存の結果を使う。`frame` が範囲の外なら、空の `Vec` を返す。ホストがデバッガで使うプログラムは、`CompileOptions::keep_variables(true)` でコンパイルする。既定では、あとで読まれない変数の値を取り出して速くするため、`fn` の中で止めたとき、読み終えた変数が空（`()`）に見えることがある。 <!-- rule: debug-inspect.frame-variables -->
- **補足**：一時停止中の値は、実行の途中のもので、まだ代入されていない変数は、型の初期値か、前の値のままである。

## 9.6 `Debugger`（ブレークポイントとステップ）

```rust
struct Debugger { /* … */ }
enum StepMode { Continue, In, Over, Out }

impl Debugger {
    fn new() -> Self;
    fn set_breakpoints(&mut self, module: &str, lines: &[u32]);   // そのモジュールの分を置き換える。空で消す
    fn set_mode(&mut self, mode: StepMode);
    fn pause_handle(&self) -> PauseHandle;       // 別のスレッドから、次の行で一時停止を求める
    fn set_trace(&mut self, f: Option<Box<dyn FnMut(&LineEvent) + Send>>);
}
impl DebugHook for Debugger { /* … */ }
```

`Debugger` は、行イベントごとに、次のとおり判定する。上から順に見て、当てはまれば `Pause`。

1. 一時停止の要求がある（`PauseHandle::request`。要求は、止まったときに消える）。
2. その行（モジュールと行番号）に、ブレークポイントがある。
3. `StepMode` が次のとおり。
   - `In`：次の行イベントで止まる。 <!-- rule: step-mode.in -->
   - `Over`：`depth` が、**最後に止まったときの深さ以下**の、次の行イベントで止まる。 <!-- rule: step-mode.over -->
   - `Out`：`depth` が、**最後に止まったときの深さより小さい**、次の行イベントで止まる。 <!-- rule: step-mode.out -->
   - `Continue`：止まらない（既定）。 <!-- rule: step-mode.continue -->

- ステップの基準になる「最後に止まったときの深さ」は、`Debugger` が一時停止のたびに覚える。まだ止まっていないときは、`In` は最初の行で止まり、`Over`・`Out` は `In` と同じに扱う。 <!-- rule: step-mode.base-depth -->
- 止まったら、`StepMode` は `Continue` に戻る。続けてステップしたいときは、ホストが `set_mode` を呼んでから `run_debug` を呼ぶ。 <!-- rule: step-mode.resets -->
- ブレークポイントは、**そのブレークポイントの行に、実行できる命令がなければ、止まらない**（空行・コメント・`}` の行など）。どの行で止まれるかは、`Debugger::breakable_lines(program, module)` で調べられる（[9.7](#97-ブレークできる行)）。 <!-- rule: step-mode.breakpoints -->
- `set_trace` のフックは、行イベントごとに呼ばれる（止めるかどうかとは別）。トレースの出力に使う。 <!-- rule: step-mode.trace -->
- 停止点のある行で、ステップが止まった場合、続けると、その停止点で `DebugYield::Stop` になる。 <!-- rule: step-mode.stop-line -->

## 9.7 ブレークできる行

```rust
impl Debugger {
    fn breakable_lines(program: &Program, module: &str) -> Vec<u32>;
}
```

- そのモジュールの、実行できる命令を持つ行を、小さい順に返す（ラベルと `fn` の両方）。重複はない。 <!-- rule: debug-lines.executable -->
- **ホストの責務**：ホストは、設定されたブレークポイントを、これで、一番近い後ろの行に寄せたり、無効として知らせたりできる。`Debugger` 自身は、寄せない。

## 9.8 `reload` との関係

- `reload`（[4.10](04-save/10-hot-reload.md)）は、停止点でだけ呼べる。一時停止中は呼べない。 <!-- rule: debug-reload.when -->
- `reload` のあと、ブレークポイントの行番号は、そのままである（行がずれたときの調整は、ホストが `set_breakpoints` で行う）。 <!-- rule: debug-reload.breakpoints -->

## 9.9 エラー

- `Vm::set_frame_variable(frame, 名前, 値)`・`Vm::set_module_variable(モジュール名, 名前, 値)` は、一時停止中（`Paused`・`Stopped`）に、ローカル変数・モジュール変数を書き換える。実行時エラーのあとは `Poisoned`（[9.11](#911-実行時エラーのあとの調べ)）。`frame` は `call_stack` の番号。値は、変数の宣言の型に合っていなければならず（合わなければ `BadInput`）、有限でない float は `NonFiniteFloat`、知らない名前は `UnknownVariable`、範囲の外のフレームは `UnknownFrame`（名前は `unknown_frame`、引数 `frame` はその番号）、停止していなければ `NotStopped`。書いた値は、再開後の台本がそのまま使う。 <!-- rule: debug-set.variables -->
- `call_stack`・`frame_variables`・`run_debug` の誤った呼び方は、`VmError`（`NotStopped`・`AlreadyStopped`・`Ended`・`Poisoned`）で返る。コードは既存のものである（[host/01-execution/](01-execution/README.md)）。 <!-- rule: debug-set.misuse -->

## 9.10 式の評価

この節の API は、feature `repl` で使える。

`Vm::evaluate(frame, 式)` は、一時停止中（`Paused`）か停止点（`Stopped`）か実行時エラーのあと（[9.11](#911-実行時エラーのあとの調べ)）で、`call_stack` の `frame` 番目のフレームの環境で、式を評価する。

- 環境は、そのフレームのローカル変数（引数を含む）・モジュール変数・ホストの変数と、フレームのモジュールの宣言（`fn`・型・`use`）。 <!-- rule: debug-eval.environment -->
- 評価は、VM の複製の上で行う。元の VM は変わらない（変数への代入は、式にない）。台本が登録した関数（ホスト関数）は、そのまま呼ぶので、ホストの状態を変える関数は、評価でも、変えうる。 <!-- rule: debug-eval.on-copy -->
- 結果は、値と型（`Evaluated`）。式でないもの（文・宣言）は `NotExpression`、型検査を通らない式は `Invalid`（診断の列）、停止型の命令に当たる式は `Stops`、実行時のエラーは `Runtime`、停止していない・フレームが範囲の外のときは `Misuse`。 <!-- rule: debug-eval.result -->
- `Vm::evaluate_cached(&mut EvalCache, frame, 式)` は、同じことを、コンパイルした式を `EvalCache` に残して行う。同じ式を同じ種類のフレーム（モジュールと、ローカル変数の名前・型が同じ）で評価するときは、2 回目から、コンパイルしない。キャッシュは、台本のソースが変わると（`reload`）、自分で空にする。1 つの VM（1 つの登録表）に 1 つ使う。 <!-- rule: debug-eval.cached -->
- `Vm::evaluate_in_label(&mut EvalCache, モジュール, ラベル, LabelScope, 式)` は、`evaluate_module` の環境に、そのラベルのローカル変数（`LabelScope::Params` なら引数だけ、`LabelScope::Locals` ならすべて）を、型の初期値で足して評価する。呼べる時は `evaluate_module` と同じ。ラベルの中で評価する式（契約の `requires`・`where`）の型を、実行の前に確かめるために使う。ラベルがないときは `UnknownLabel`。 <!-- rule: debug-eval.in-label -->
- `Vm::evaluate_module(&mut EvalCache, モジュール, 式)` は、モジュールの環境（モジュール変数・ホストの変数と、そのモジュールの宣言。ローカル変数はない）で式を評価する。実行中でなければ、いつでも呼べる（最初の `run` の前・停止点・一時停止中・待機中・終わりのあと・実行時エラーのあと）。評価は VM の複製の上で行い、コンパイルした式を `EvalCache` に残す。結果とエラーは `evaluate` と同じで、プログラムにないモジュールは `UnknownModule`。契約の不変条件（[host/22-contract.md](22-contract.md)）は、これで評価する。 <!-- rule: debug-eval.module -->
- `yomi debug` の `set <名前> <式>` と DAP の `setVariable` は、この評価で値を求めてから、`set_frame_variable`・`set_module_variable`（型を検査する）で書く。 <!-- rule: debug-eval.set-uses -->

## 9.11 実行時エラーのあとの調べ

`run`・`run_debug`・`resume` の途中の実行時エラー（[1.5](01-execution/05-errors.md)）のあと、VM は続けられないまま、エラーが起きた位置を調べる操作だけを受ける。

- `call_stack`・`frame_variables`：エラーのときの呼び出しの並びと変数。0 番目のフレームの行は、エラーが起きた行（エラーの `line` と同じ）。値は、エラーのときのもので、エラーを起こした命令の途中で取り出された値は、空（`()`）に見えることがある。 <!-- rule: debug-after-error.inspect -->
- `evaluate`・`evaluate_cached`：そのフレームの環境で、式を評価する（[9.10](#910-式の評価)。複製の上で行う）。 <!-- rule: debug-after-error.evaluate -->
- `set_frame_variable`・`set_module_variable` は `Poisoned`。続ける・保存する操作（`run`・`run_debug`・`resume`・`save`・`snapshot`・`reload` など）は、これまでどおり失敗する。 <!-- rule: debug-after-error.set -->
- `restore`・`load` で、続けられる状態に戻る（調べる操作は、戻った先の位置のものになる）。 <!-- rule: debug-after-error.recover -->
- 使い方の誤り（`NotStopped` など、位置を持たないエラー）では、VM の状態は変わらない（調べる対象もない）。 <!-- rule: debug-after-error.misuse -->

