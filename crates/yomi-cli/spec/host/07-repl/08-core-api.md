## 7.8 コア API

ホストは、コアの API で、自分の REPL を作れる。この節の API は、yomi-core の feature `repl`（既定では無効。feature `dev` も有効にする）で使え、`yomi_core::tools::repl` にある（`Vm::evaluate` は `Vm` のメソッド。どちらも不安定。[host の 21 章](../21-stability.md)）。`yomi repl` と `:repl` は、同じ API の上にある（表示と入力は、CLI の責務である）。形は、[host/01-execution/](../01-execution/README.md) の 1 章と同じ書き方で示す。

```rust
let mut repl = Repl::attach(&vm)?;                 // 停止中の vm の複製の上で始める（vm は変わらない）

loop {
    let text = read_input(&mut repl);              // 7.5 の流れで 1 つの入力を作る（行を足すたびに completeness。空行では確定しない）
    match repl.submit(&text) {
        Err(diags) => report(diags),               // 構文・型検査の診断（実行しない）
        Ok(submitted) => loop {
            match repl.run() {
                Ok(ReplYield::Stop { command, args, id, .. }) => {
                    let result = host.handle(command, args, id);      // host/01-execution/ の 1.1 と同じ
                    repl.resume(Input::Return(result))?;
                }
                Ok(ReplYield::Done { value, declared, ended }) => { show(value, declared, ended); break }
                Err(e) => { report_runtime(e); break }                // 入力は取り消され、repl は続けて使える
            }
        },
    }
}
```

### 7.8.1 `Repl`

```rust
pub struct Repl<'a> { /* 複製の環境と、REPL の宣言 */ }

impl<'a> Repl<'a> {
    /// 台本のない、空の環境で始める。
    pub fn empty(registry: &'a Registry, cfg: VmConfig) -> Result<Self, VmError>;
    /// 台本の開始ラベルの先頭の状態（実行前）の複製の上で始める。開始ラベルがなくてもよい。
    pub fn from_program(program: &'a Program, registry: &'a Registry, cfg: VmConfig) -> Result<Self, VmError>;
    /// 停止中の VM の複製の上で始める。`vm` は変わらない（`apply` を呼ぶまで）。停止中でなければ `Err`。
    pub fn attach(vm: &Vm<'a>) -> Result<Self, VmError>;

    /// 入力の種類（language/09-modules/ の 9.2）を変える。`empty`・`from_program` は `SourceKind::Core`、`attach` は停止点のモジュールの種類で始まる。
    pub fn set_source_kind(&mut self, kind: SourceKind);
    /// いまの入力の種類。
    pub fn source_kind(&self) -> SourceKind;

    /// 入力を、型検査して、実行の準備をする（実行はしない）。
    pub fn submit(&mut self, input: &str) -> Result<Submitted, Vec<Diagnostic>>;
    /// 準備した入力を、次の停止点（または終わり）まで進める。
    pub fn run(&mut self) -> Result<ReplYield, VmError>;
    /// 停止中の入力を、停止型コマンドの戻り値で再開する。
    pub fn resume(&mut self, input: Input) -> Result<(), VmError>;
    /// 実行中（停止中を含む）の入力を取り消す。
    pub fn abort(&mut self);
    /// パッケージ `P` の状態スライスを読む（読むだけ。合図の表示に使う）。
    pub fn package_state<P: Package>(&self) -> Option<&P::State>;
    /// パッケージ `P` の合図を読む（読むだけ）。
    pub fn package_cues<P: Package>(&self) -> Option<&P::Cues>;

    /// 直前の `run` で、実行時エラーで終わった流れ（`Vm::failed_fibers`。host/01-execution/ の 1.4）。
    pub fn failed_fibers(&self) -> &[FiberFailure];

    /// 直前の `run` で、コマンドが残した警告（`Vm::command_warnings`。host/01-execution/ の 1.4）。
    pub fn command_warnings(&self) -> &[CommandWarning];

    /// 式の型を調べる（評価しない）。式でなければ `Err`。
    pub fn type_of(&self, input: &str) -> Result<Ty, Vec<Diagnostic>>;
    /// 複製の変数の一覧。REPL の変数は、`module` が `Some("<repl>")`。
    pub fn variables(&self) -> Vec<Variable>;
    /// REPL で宣言した `fn`・型・`use`・`identity`（宣言の順）。
    pub fn defs(&self) -> Vec<Def>;
    /// REPL の宣言を捨て、複製を、始めたとき（`apply` が反映したあとは、そのとき）の状態に戻す。
    pub fn reset(&mut self) -> Result<(), VmError>;
    /// 複製で変えた変数を、`attach` した `vm` へ反映する（7.3.6）。全部反映するか、何も反映しないか。
    pub fn apply(&mut self, vm: &mut Vm<'a>) -> Result<Applied, ApplyError>;
}

/// 構文だけで、入力が完了しているかを判定する（環境によらない。7.5）。
pub fn completeness(input: &str) -> Completeness;

#[non_exhaustive]
pub enum Completeness {
    Complete,
    Incomplete,
    Invalid(Vec<Diagnostic>),     // 7.5.1 の不正。診断は、入力の位置の順
}
```

- `Repl` は、台本の `Program` を変えない。`Vm` も、`apply`（[7.3.6](03-state.md#736-apply台本本体への反映)）を呼ばないかぎり変えない。REPL の宣言は、`Repl` の中にだけある（[7.3.3](03-state.md#733-repl-の宣言の有効範囲)）。 <!-- rule: repl-api.program-unchanged -->
- `completeness` は、[7.5.1](05-multiline.md#751-判定の規則) の規則のとおりに、`Complete`・`Incomplete`・`Invalid` を返す。`Incomplete` は、診断のコードが `unterminated_block` か `unterminated_quote` のものだけのときである。コマンド（`:` で始まる行）は、`Complete` を返す。 <!-- rule: repl-api.completeness -->
- ホストは、行を足すたびに、それまでの入力全体（行を改行でつないだもの。空行を含む）に `completeness` を呼ぶ。`Complete` なら確定して `submit` へ、`Incomplete` なら次の行を足す（空行でも、確定しない）、`Invalid` なら診断を出して捨てる。空白だけの文字列（空行）は `Complete` で、`submit` は何もしない入力として受ける。入力の取り消し（`:cancel`・Ctrl-C）は、ホストが、入力の文字列を捨てるだけで行う（[7.5.2](05-multiline.md#752-入力の流れ)）。入力の終わり（EOF）で `Incomplete` のままのときは、`submit` を呼ぶ。`submit` は、未完了の入力に、`unterminated_block`・`unterminated_quote` の診断を返す。 <!-- rule: repl-api.whole-input -->
- `type_of` は、副作用なしで、`submit` と同じ検査を式にだけ行う。 <!-- rule: repl-api.type-of -->
- `package_state::<P>()`・`package_cues::<P>()` は、`run` のあと（入力の実行中は、その入力の、そうでなければ確定した複製の）パッケージ `P` の状態・合図を読む（`Vm::package_state`・`Vm::package_cues` と同じ。音・画像の合図を、停止点や入力の終わりの前に表示するために使う）。 <!-- rule: repl-api.package-state -->

### 7.8.2 入力の実行

```rust
#[non_exhaustive]
pub struct Submitted {
    pub kind: InputKind,
    pub warnings: Vec<Diagnostic>,            // 警告（位置の順）
}

#[non_exhaustive]
pub enum InputKind { Expression(Ty), Statement, Declaration }

#[non_exhaustive]
pub enum ReplYield {
    /// 停止型コマンドで止まった（`Yield::Stop` と同じ。`id` は、`call` したラベルの中の行のときだけ `Some`。
    /// `type_arg` は、型引数を持つ停止型コマンド（host/02-registry.md の 2.4c）のときだけ `Some`）。
    #[non_exhaustive]
    Stop { command: CommandId, args: Vec<Value>, id: Option<String>, type_arg: Option<Box<TypeArg>> },
    /// 入力の実行が終わった。
    Done {
        value: Option<(Value, Ty)>,           // 式の値（式の入力だけ）
        declared: Vec<Declared>,              // この入力で宣言したもの（`let` の値を含む）
        ended: bool,                          // `call` したラベルの中で `end` に達した
    },
}

#[non_exhaustive]
pub enum Declared {
    Let { name: String, value: Value, ty: Ty },
    Fn { name: String },
    Type { name: String },
    Import { name: String },
    Identity { name: String },
}
```

- `submit` → `run` →（`Stop` なら `resume` → `run` を繰り返し）→ `Done` の順に呼ぶ。`submit` は、前の入力が終わって（`Done`・実行時エラー・`abort` のあと）いるときだけ呼べる。順序を守らない呼び出しは、`Err`（[1.4](../01-execution/04-run-resume.md#14-run-と-resume-の規則) と同じ規則）。 <!-- rule: repl-api.cycle -->
- `submit` が `Err` のとき（診断）、`Repl` の状態は変わらない。 <!-- rule: repl-api.submit-err -->
- **取り消し**：`run`・`resume` が実行時エラーを返したとき、または `abort` を呼んだとき、`Repl` は、その入力の前の状態に戻る（REPL の変数・宣言・複製の台本の状態・乱数・パッケージの状態。[7.7](07-errors.md)）。`Vm` と違い、続けて `submit` できる（`poisoned` にならない）。 <!-- rule: repl-api.undo -->
- `Done` のあとの `Repl` は、入力の変更を残す（[7.3.4](03-state.md#734-台本への影響) の複製の中）。 <!-- rule: repl-api.done -->
- 仕事の量の上限（`max_cost_per_run`）は、`run` ごとに数え直す（[1.9](../01-execution/09-limits.md#19-実行の上限)）。上限・決定性（同じ複製・同じ入力の列は、同じ結果。[1.7](../01-execution/07-determinism.md#17-決定性)）は、`Vm` と同じである。中断（[1.9a](../01-execution/09-limits.md#19a-中断)）も `Vm` と同じで、`repl.interrupt_handle()` でトークンを得る。中断された入力は、取り消す。 <!-- rule: repl-api.cost -->
- 表示形（[7.2.4](02-input-kinds.md#724-値の表示形)）の文字列は、`Value::to_repl_text()` で作れる。`yomi run` の `:vars` も、これを使う（`Value::to_text()` は、`${式}` の埋め込み用で、別）。 <!-- rule: repl-api.repl-text -->

### 7.8.3 `apply` の結果

```rust
#[non_exhaustive]
pub struct Applied {
    pub variables: Vec<Variable>,     // 反映した変数（反映後の値。`vm.variables()` と同じ形・並び）
    pub skipped: Vec<Name>,           // 値が違っていたが、反映しなかった変数（`persistent var`・`Kind::Persistent`）
}

#[non_exhaustive]
pub enum ApplyError {
    /// `from_program`・`empty` で作った `Repl`（台本本体がない）。入力の実行の途中（停止点で止まっている間）にも、この値を返す。
    NotAttached,
    /// `attach` したときの停止点から、`vm` が進んだ・読み直した（`resume`・`restore`・`load` をした）、または別の `Vm`。
    VmChanged,
    /// 反映する値が、型・上限・セーブできる形の検査に失敗した。
    Invalid { name: Name, reason: ApplyInvalid },
    /// 反映後の値で、停止点の引数を作り直せなかった（実行時エラー）。
    StopArgs(VmError),
}
```

- `apply` が `Err` のとき、`vm` と `Repl` は、変わらない（`vm` は `poisoned` にならない）。`Ok` のとき、`Applied::variables` が空なら、何も変わっていない。 <!-- rule: repl-api.apply-err -->
- `ApplyInvalid` は、`Type`・`ValueTooLarge`・`MemoryLimit`・`NotSavable`（[7.3.6](03-state.md#736-apply台本本体への反映) の検査の 1〜3）のどれか。 <!-- rule: repl-api.apply-invalid -->

### 7.8.4 ホストの責務

- **ホストの責務**：入力を読む・プロンプト・行の編集・継続の判定の呼び出し（`completeness`）は、ホストが行う（[7.5.2](05-multiline.md#752-入力の流れ) の流れは、CLI の例である）。
- **ホストの責務**：停止型コマンドの処理と、副作用型コマンドが外の世界へ与える影響は、ホストが決める（[7.3.5](03-state.md#735-副作用のあるコマンドと上限)）。REPL の中で外の世界へ反映したくないホストは、`ReplYield::Stop` を、表示だけにして、`Input::Return` を返す。
- `attach` を呼んだ `Vm` は、REPL を使っている間も、停止点のままである。ホストは、`Repl` を捨てれば、同じ停止点から `resume` を続けられる（[7.3.4](03-state.md#734-台本への影響)）。`apply` を呼んだときだけ、`Vm` は（反映した変数の値と、作り直した停止点の引数が）変わる。 <!-- rule: repl-api.host-duty.attached-vm -->
- **ホストの責務**：`apply` が `Ok` を返したら、ホストは、ロールバック用のスナップショットのうち、いまの停止点のもの（末尾）を、`vm.snapshot()` で取り直して置き換える。それより前のものは変えない（[7.3.6](03-state.md#736-apply台本本体への反映)）。表示は、`Applied::variables` と、`vm.current()`（作り直した停止点）から作る。
