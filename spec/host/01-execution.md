# 1. 実行モデル

この章の Rust のコードは、形を示すためのもので、型の細部は rustdoc を正とする。

この章は、ホスト（ゲーム側）が VM を動かす約束を定める。言語そのものの規則は、[language/](../language/) にある。

## 1.1 基本の形

- VM は、**同期・単一スレッド**で動く。`async` は使わない。
- `Program`・`Registry`・`Vm` は `Send + Sync` である。VM を作ったスレッドとは別のスレッドで動かしたり、`Program` と `Registry` を複数のスレッドの VM で共有したりできる（1 つの VM を同時に複数のスレッドから動かすことはできない。`run`・`resume` は `&mut self`）。そのため、登録するコマンドの関数・検証の関数と、パッケージの状態（`State`・`Persistent`）は、`Send + Sync` でなければならない。
- ホストは、VM を「次の停止点まで進める」。VM は、停止点で止まり、ホストに `Yield` を返す。
- ホストは、停止点の処理（表示、入力の待ち、時間の待ちなど）を行い、結果を `Input` として返して、VM を再開する。
- コアは、画面・音・時間・ファイルを持たない。停止点の意味は、束縛された停止型コマンド（language/05-sugar.md）と、それを実装するホスト・パッケージが与える。

```rust
let mut vm = Vm::new(program, &registry, VmConfig::default())?;
loop {
    match vm.run()? {                      // 次の停止点まで進める
        Yield::Stop { command, args, id } => {
            let result = host.handle(command, args);   // ホストの処理
            vm.resume(Input::Return(result))?;         // 戻り値を返して再開
        }
        Yield::End => break,
    }
}
```

## 1.1a コンパイル

台本は、ホストが読んだソースの文字列から、`Program` にコンパイルする。コアは、ファイルを読まない。入力は**ソースの並び**で、ソースはそれぞれ、名前・種類・本文を持つ。

```rust
fn compile(sources: &[Source], registry: &Registry, options: &CompileOptions)
    -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>>;
```

- 種類（`SourceKind`）は、ソースごとに持つ。コア言語・台本・移行のファイル・凍結スキーマを、同じ並びに混ぜて渡せる。
- コア言語と台本のソースは、モジュールになる。モジュール名は、language/04-labels-modules.md の 4.1 の規則に従い、重ならない。循環する `use` も書ける（すべてのモジュールを読んでから解決する）。
- 移行のファイル（`SourceKind::Migrations`）と凍結スキーマ（`SourceKind::Schema`）は、モジュールではなく、セーブの移行の入力である（language/07-migrate.md の 7.5a）。名前は、探すディレクトリからの相対パス（区切りは `/`）で、置き場所・重なり・版の検査に使う。
- エラーが 1 つでもあれば `Err` で、エラーと警告の両方を入れる。成功のときは、警告を返す。診断は、渡したソースの順、ソースの中では位置の順に並ぶ（language/06-diagnostics/）。
- 同じ登録表・同じソース・同じ設定からは、同じ `Program` ができる。

### ソース（`Source`）

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source<'a> {
    pub name: &'a str,   // モジュール名、または（移行のファイル・凍結スキーマでは）パス
    pub kind: SourceKind,
    pub text: &'a str,
}

impl<'a> Source<'a> {
    /// コア言語のモジュール（`名前.yomi`）。
    pub fn core(module: &'a str, text: &'a str) -> Source<'a>;
    /// 台本のモジュール（`名前.script.yomi`）。
    pub fn script(module: &'a str, text: &'a str) -> Source<'a>;
    /// 種類を指定して作る。
    pub fn new(kind: SourceKind, name: &'a str, text: &'a str) -> Source<'a>;
    /// 探すディレクトリからの相対パス（区切りは `/`）から、名前と種類を決める（`module_from_path` と同じ規則）。
    /// `.yomi` で終わらないパスは `None`。名前・DSL 名・旧い名前の誤りは、その診断。
    pub fn from_path(path: &'a str, text: &'a str) -> Option<Result<Source<'a>, Diagnostic>>;
}

#[non_exhaustive]
pub enum SourceKind {
    Core,       // 名前.yomi
    Script,     // 名前.script.yomi（台本）
    Migrations, // 名前.migrations.yomi（セーブの移行。モジュールではない）
    Schema,     // schema/vN.schema.yomi（凍結スキーマ。モジュールではない）
}

impl SourceKind {
    /// DSL 名（`Script` は `Some("script")`、`Migrations` は `Some("migrations")`、`Schema` は `Some("schema")`、`Core` は `None`）。
    pub fn dsl_name(self) -> Option<&'static str>;
    /// DSL 名から種類を求める。知らない名前は `None`。
    pub fn from_dsl_name(name: &str) -> Option<SourceKind>;
    /// モジュールになる種類か（`Core`・`Script`）。`Migrations`・`Schema` は `false`。
    pub fn is_module(self) -> bool;
}

/// 探すディレクトリからの相対パスから、モジュールの名前と、ファイルの種類を求める。
/// `.yomi` で終わらないパスは `None`。名前が識別子でない・DSL 名を知らないときは、`invalid_module_name`・`unknown_dsl` の診断。
pub fn module_from_path(path: &str) -> Option<Result<(String, SourceKind), Diagnostic>>;
```

- `Source::from_path` は、`名前.migrations.yomi` と `schema/` の下の `.schema.yomi` に、パスを名前とする `Migrations`・`Schema` のソースを返す。旧い名前の `migrations.yomi`（直下）と `schema/vN.yomi` は、`legacy_migration_file` の診断（language/04-labels-modules.md の 4.1a）。
- 移行のファイルは、並びに 1 つまで（2 つ以上は `duplicate_migrations`）。凍結スキーマは、いくつでも。

### コンパイルの設定（`CompileOptions`）

`CompileOptions::default()` から、メソッドで組み立てる。

| メソッド | 既定 | 内容 |
| --- | --- | --- |
| `entry_label(ラベル)` | なし | ホストが外から始めるラベル（`モジュール::ラベル`）を足す。警告 `label_falls_through` の対象から外す。1 つも足さなければ、名前が `start` のラベル（language/04-labels-modules.md の 4.5） |
| `require_text_ids(bool)` | `false` | ID のない本文の行を、エラー（`missing_text_id`）にする（host/05-texts.md の 5.5） |
| `keep_variables(bool)` | `false` | ローカル変数を、最後に読んだあとも、有効範囲の終わりまで残す（デバッガで値を見せるため）。`false` なら、最後の読みで値を移すことがある（host/09-debug.md） |

### ソースの並びを受けるほかの関数

同じ `&[Source]` を受ける：`ProgramCache::compile`（下）、`plan_ids`（安定 ID の付与）、`infer`・`infer_local_types`（コンパイラが決めたこと）、`analyze`（言語サーバー向けの解析。移行のファイルと凍結スキーマも含む）、`format_source`（整形）。

### コンパイル結果の再利用（`ProgramCache`）

```rust
type CachedCompile = Result<(Arc<Program>, Vec<Diagnostic>), Vec<Diagnostic>>;

impl ProgramCache {
    fn new() -> ProgramCache;
    fn compile(&mut self, sources: &[Source], registry: &Registry, options: &CompileOptions) -> CachedCompile;
    fn clear(&mut self);
}

impl Registry {
    fn revision(&self) -> u64;
}
```

- `ProgramCache::compile` は、`compile` と同じ結果を返す。登録表の `revision`・ソースの並び（名前・種類・本文・順）・設定が、以前の呼び出しと同じなら、コンパイルせずに、その結果（同じ `Arc<Program>`）を返す。失敗の結果も、同じように覚える。
- 覚えるのは、メモリの中の直近の 8 件で、使ったものほど残る。ディスクには書かない。
- `Registry::revision` は、登録するたびに変わる数で、別の登録表どうし（複製を含む）でも違う。同じあいだは、同じソースのコンパイルが同じ結果になる。

## 1.1b `Arc` で持つ `Vm`

```rust
impl Vm<'static> {
    fn new_shared(program: Arc<Program>, registry: Arc<Registry>, cfg: VmConfig) -> Result<Vm<'static>, VmError>;
    fn load_shared(program: Arc<Program>, registry: Arc<Registry>, cfg: VmConfig, bytes: &[u8])
        -> Result<(Vm<'static>, LoadReport), LoadError>;
}
impl Vm {
    fn reload_shared(&self, program: Arc<Program>) -> Result<(Vm, LoadReport), ReloadError>;
}
```

- `Vm::new`・`Vm::load`・`Vm::reload`（host/04-save/）は、`Program` と `Registry` を借りる。参照を持てない場所（ゲームエンジンのコンポーネント・長く生きるタスクなど）に `Vm` を置くときは、`Arc` で渡す版を使う。作った `Vm` は、何も借りない（`Vm<'static>`）。
- 振る舞い・エラー・セーブのバイト列は、借りる版と同じである。借りる `Vm` のセーブを `load_shared` で読める（逆も）。
- `reload_shared` の新しい `Vm` は、新しい `Program` を持ち、登録表は、いまの `Vm` と同じものを持つ。
- `Program` と `Registry` は、それを持つ最後の `Vm`（`reload`・`reload_shared` で作った `Vm`、`Repl::attach` の `Repl` を含む）を捨てたときに解放される。

## 1.2 `Yield`

```rust
#[non_exhaustive]
enum Yield {
    Stop { command: CommandId, args: Vec<Value>, id: Option<String> },
    End,
    Returned(Value),
}
```

- `Stop`：停止型コマンドの呼び出しで止まった。
  - `command`：呼ばれた停止型コマンド（登録表の ID と名前）。
  - `args`：評価済みの引数（糖衣から展開されたものを含む。dsl/script/02-sugar.md の 2.2）。
  - `id`：行末の安定 ID（ない行は `None`）。
- `End`：`end` に達した、または、呼び出し元のない `return` に達した（language/04-labels-modules.md）。ただし、`start_label`（1.4b）で始めたラベルの末尾・呼び出し元のない `return` は、`Returned`。
- `Returned`：`start_label` で始めたラベルが、末尾か呼び出し元のない `return` に達した。値は戻り値（戻り値の型のないラベルは `Value::Unit`）。VM は待機中（1.4b）に戻る。
- `Yield` と `Input` は、`#[non_exhaustive]` とする。後から、項目（ファイバーの識別子など）を足しても、ホストの `match` が壊れないようにする。
- `Say` / `Choice` / `Wait` のような、ジャンルの概念を表す形は持たない。

## 1.3 `Input`

```rust
#[non_exhaustive]
enum Input {
    Return(Value),      // 停止型コマンドの戻り値
}
```

- `Return` の値は、停止中のコマンドの戻り値の型に合っていなければならない。戻り値のないコマンドには `Value::Unit` を返す。
- 型が合わないときは、`resume` がエラーを返し、VM は停止したままにする（ホストは、正しい入力で、もう一度 `resume` できる）。
- 台本が戻り値を受けている停止点（`let name = @input::text(…)`・`name = @input::text(…)`。language/02-lines.md の 2.2a）では、`Return` の値が、その変数に入り、次の文から続く。変数に入るのは、`resume` のあとの `run` の中である（`resume` の直後は、`vm.variables()` に、まだ反映されない）。戻り値を受けていない停止点では、値は台本に使われない（履歴には残る。host/04-save/ の 4.3）。
- コアは、時間を扱わない。時間待ちも、ホストが時間を測り、終わったら `Return` で再開する。

## 1.4 `run` と `resume` の規則

- `run` は、`Yield` を返すか、実行時エラーを返す。停止中に `run` を呼ぶと、エラー。
- `resume` は、停止中にだけ呼べる。停止していないときに呼ぶと、エラー。
- `Yield::End`・`Yield::Returned` のあとに `run` を呼ぶと、エラー（`ended`）。続けるときは、`start_label` でラベルを始める（1.4b）。台本を最初から動かすときは、新しい `Vm` を作る（またはセーブから復元する）。
- 同じ停止点に対して、`resume` を二度成功させることはできない。

## 1.4a 停止点の再取得

- `vm.current()` は、停止中の `Yield` を、そのまま返す（host/04-save/ の 4.6）。
- `vm.refresh_current()` は、停止中だけ呼べる。今の差し替え表で、本文を作り直した `Yield` を返す（式は評価し直さない。host/05-texts.md の 5.3）。
- `vm.set_texts(表)` は、いつでも呼べる。次の停止点から、差し替えが変わる（今の `Yield` は変わらない。host/05-texts.md の 5.3）。
- `vm.stop_position()` は、今の停止点を作った行のソースの位置（モジュール・ラベル・行・桁）を返す（host/13-source-map.md の 13.3）。

## 1.4b 待機中・ラベルを始める・`fn` を呼ぶ

ホストは、台本のラベルを引数つきで始め、`fn` を呼んで値を受け取れる（毎フレーム、`update(pad)` を実行し、`draw()` の値を描く、など）。

```rust
impl Vm {
    fn start_label(&mut self, name: &str, args: Vec<Value>) -> Result<(), VmError>;
    fn call_fn(&mut self, name: &str, args: Vec<Value>) -> Result<Value, VmError>;
    fn is_idle(&self) -> bool;
    fn start_label_entry(&mut self, label: &LabelEntry, args: Vec<Value>) -> Result<(), VmError>;
    fn call_fn_entry(&mut self, f: &FnEntry, args: Vec<Value>) -> Result<Value, VmError>;
    fn program(&self) -> &Program;
}
impl Program {
    fn label_entry(&self, name: &str) -> Option<LabelEntry>;
    fn fn_entry(&self, name: &str) -> Option<FnEntry>;
    fn value_from_json(&self, ty: &Ty, json: &str) -> Result<Value, DeclError>;
}
impl LabelEntry {                          // FnEntry も同じ
    fn params(&self) -> &[Ty];             // 引数の型
    fn required(&self) -> usize;           // 省けない（既定値のない）引数の数
}
```

- **待機中**：VM が、何も実行していない状態。`Vm::new` で作ってまだ `run` していないとき（`VmConfig::start` が空なら、開始のラベルがなくても作れて、`start_label` を呼ぶまで `run` は `ended`）、`Yield::End`・`Yield::Returned` を返したあと、待機中のセーブ（下）をロードしたとき。`is_idle()` で調べられる。停止中・実行時エラーのあとは、待機中ではない。
- **`start_label`**：待機中にだけ呼べる（ほかは `not_idle`。VM は変わらない）。`name` は `モジュール名::ラベル名`。次の `run` から、そのラベルを、`call` と同じく引数を渡して実行する（コールスタックは、そのラベルだけ）。ラベルの中の停止点では、いつもの `Yield::Stop` を返し、`resume` で続ける。ラベルの末尾・呼び出し元のない `return` で `Yield::Returned`、`end` で `Yield::End` を返して、待機中に戻る。`jump` で移った先のラベルの末尾も、同じく `Returned`（戻り値はない。`Value::Unit`）。
  - まだ `run` していない VM に呼ぶと、開始のラベルの代わりに、そのラベルから始める。
  - 引数は、ラベルの引数の型に合っていなければならない。既定値のある末尾の引数は、省ける。数が合わなければ `arg_count`、型が合わなければ `arg_mismatch`、ラベルがなければ `entry_not_found`、ブロックを受け取るラベル（language/04-labels-modules.md の 4.5a）は `entry_not_callable`（`reason` は `yields`）。どれも VM は変わらない。
  - `visited`（language/05-sugar.md の 5.7）は、ラベルに入ったときに記録する（`call` と同じ）。
- **`call_fn`**：待機中と停止中に呼べる（実行時エラーのあとは `poisoned`）。`name` は `モジュール名::名前` の `fn`。引数を渡して呼び、戻り値を返す（戻り値のない `fn` は `Value::Unit`）。
  - `fn` は、モジュール変数を読めるが書けない（language/03-statements/ の 3.5）ので、VM の状態は変わらない。乱数の状態は、呼ぶ前の状態に戻す（`random` を使う `fn` を何回呼んでも、台本の乱数の列は変わらない）。停止中の `current()` の値も変わらない。
  - 仕事の量（`max_cost_per_run`）・呼び出しの深さ・値の大きさの上限は、呼び出しごとに数える（`run` とは別に数える）。上限を超えたとき・`fn` の中の実行時エラーは、`Err` を返す。このとき VM は、呼ぶ前の状態のまま（`poisoned` にならない）。
  - 引数の誤りは `start_label` と同じ（`arg_count`・`arg_mismatch`・`entry_not_found`）。型引数を持つ `fn` は呼べない（`entry_not_callable`。`reason` は `generic`）。書き換える引数（`&mut`。language/03-statements.md の 3.5）を持つ `fn` も呼べない（`entry_not_callable`。`reason` は `mut_ref`）。
- **名前を前もって解決する**：`start_label`・`call_fn` は、呼ぶたびに名前を探す。毎フレーム呼ぶときは、`Program::label_entry`・`Program::fn_entry` で名前を 1 回だけ解決した印（`LabelEntry`・`FnEntry`）を作り、`start_label_entry`・`call_fn_entry` で呼ぶ。
  - 名前の書き方は `start_label`・`call_fn` と同じ。ない名前は `None`。型引数を持つ `fn`・書き換える引数を持つ `fn`・ブロックを受け取るラベルの印も作れ、使うと `entry_not_callable`。
  - 振る舞いとエラーは、名前で呼ぶときと同じ。
  - `params`・`required` で、引数の型と省けない引数の数を調べられる（外から受け取った値を、引数の型で読むときに使う）。
- **VM のプログラム**：`Vm::program(&self) -> &Program` は、VM が動かしているプログラム（`reload` のあとは新しいもの）。印を作り直すときに使う。
- **JSON から引数を読む**：`Program::value_from_json(ty: &Ty, json: &str) -> Result<Value, DeclError>` は、`Registry::value_from_json`（host/02-registry.md の 2.8a）と同じ書き方で値を読む。名前の型は、プログラムの型（コンパイルに使った登録表の型と、台本で宣言した型）で探す。戻り値などを書き出すときは `Value::to_json`（同じ書き方。読み戻せる）。
  - 印は、解決した `Program` のコードを指す。VM の `Program` がそのコードを持たないとき（`reload` で別の `Program` にしたあと、別にコンパイルした `Program`）は `entry_not_found`（引数 `name` は印の名前）。`Program` の写し（`clone`）・`Arc` で共有した `Program` では使える。
- **待機中のセーブ**：待機中も `save`・`snapshot` できる。位置とコールスタックを持たず、変数（`save var`・ホストの変数）・パッケージの状態・`visited`・`once_done`・乱数・履歴を持つ（host/04-save/ の 4.3 の `idle`）。ロードした VM は待機中になり、ホストは `start_label`・`call_fn` で続ける。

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

## 1.5 実行時エラー

- 実行時エラーは、`Result` の `Err` で返す。位置（モジュール・ラベル・行）と、種類を持つ。
- 実行時エラーになるもの：仕事の量・呼び出しの深さ・値の大きさ・値の入れ子の深さの上限（1.9）、整数のオーバーフロー、0 での割り算（`int` でも `float` でも）、`float` の演算の結果が `NaN`・`±∞` になること（`NonFiniteFloat`）、`to_int` の結果が `int` の範囲に収まらないこと（`FloatOutOfRange`）、`random` の最小が最大より大きいこと（`InvalidRandomRange`）、名前つきの乱数の系列の名前が 1〜64 バイトでないこと（`InvalidRandomStream`。引数 `name`）と系列の数の上限（`TooManyRandomStreams`。引数 `limit`。host/03-packages.md の 3.3）、リストの添字の範囲外（`IndexOutOfRange`。引数 `index`・`len`。language/03-statements/ の 3.2・3.3）、シフトの量が 0〜63 の外（`InvalidShift`。引数 `amount`。3.2）、`take`・`skip`・`truncate` の負の数と `chunks`・`windows` の 0 以下（`InvalidCount`。引数 `method`・`value`。3.3・3.5）、`map` にないキーの読み出し・更新（`KeyNotFound`。引数 `key`。3.2・3.3）、再帰の深さの上限、すべての選択肢が一覧に含まれない選択（`NoChoiceAvailable`）、範囲外の選択の番号（`ChoiceOutOfRange`。language/05-sugar.md の 5.5）、中断（`Interrupted`。1.9a）、コマンドの関数が返した `Err`（02-registry.md の 2.4）など。
- エラーのあとの VM は、`run` を続けられない。ホストは、直前のスナップショット（1.8）から `restore` して続ける。エラーの位置を調べる操作（`call_stack`・`frame_variables`・`evaluate`）だけは使える（host/09-debug.md の 9.11）。
- コアは、`panic` しない（台本の誤りでは、`panic` に至らない）。

## 1.6 コマンドの呼び出し

- **副作用型・問い合わせ型**のコマンドは、VM が `run` の中で、登録された Rust の関数を直接呼ぶ。止まらない。
  - 関数は、自分のパッケージの状態スライスを読み書きする（副作用型）、または読むだけ（問い合わせ型）。
- **停止型**のコマンドは、VM が呼ばずに、`Yield::Stop` で止まる。処理はホストが行う。
- 登録表の形（コマンドの型、種類、関数の渡し方）は、[02-registry.md](02-registry.md)で定める。

## 1.7 決定性

- 同じ台本・同じ状態・同じ入力の列に対して、VM は、環境によらず同じ結果になる。
- コアは、時間・乱数（OS の）・ファイルを使わない。乱数は、状態を直列化できる、PRNG（xoshiro256++。状態は `u64` が 4 つ）である。種は `VmConfig::seed` で渡す（language/03-statements/ の 3.8）。

## 1.7a コードの形

- VM は、レジスタ式のコード（値をフレームのレジスタで受け渡す命令）を実行する。
- ラベル・`fn` 1 つが使うレジスタ（ローカル変数と、式の途中の値）は 65536 個まで。超えたら、コンパイルエラー（`too_many_registers`。language/06-diagnostics/）。
- セーブは、位置をラベルと安定 ID で持つので、コードの形によらない（host/04-save/）。スナップショットは、取ったのと同じプログラムにだけ戻せる。
- コンパイラは、小さな `fn` の呼び出しを、本体を呼び出し元に展開して実行することがある（インライン展開。ほかの `fn`・ラムダ式・トレイトのメソッド・コマンドを呼ばない `fn` だけ）。展開しても、結果、実行時エラーの位置（呼ばれた `fn` の行。1.5）、呼び出しの深さの上限と仕事の量（1.9）、デバッグでの見え方（host/09-debug.md）は、呼んだときと同じである。

## 1.8 セーブとの関係

- セーブできるのは、停止点で止まっているときと、待機中（1.4b）である。
- 停止点で、ホストは `vm.snapshot()` で、VM の状態のスナップショットを取れる。スナップショットは、セーブの状態（`save var`・ローカル変数・コールスタック・`visited`・`once_done`・乱数・履歴・位置）と、全パッケージの状態スライスを含む。`persistent var` と通過済みの停止点（`seen`）は、含まない。
- `vm.restore(&snapshot)` で、同じ停止点まで復元できる（ロールバック）。復元した VM は、その停止点で止まっている。`persistent var` と通過済みの停止点は、戻らない。ホストは、`vm.current()` で停止点の `Yield` を得て、通常の停止点と同じように処理し、`resume` する（host/04-save/ の 4.7）。
- 停止点の履歴は、`vm.history()` で読める。停止点に達するたびに、記録される（host/04-save/ の 4.3）。今の言語で本文を引くのは、`vm.render`・`vm.history_text`（host/05-texts.md の 5.6）。
- 言語（差し替え表）は、セーブ・スナップショットの状態に含めない。ロールバックで戻した停止点は、戻すときの表で作り直す（host/05-texts.md の 5.3）。
- スナップショットの形、ロード時の位置の解決、版数は、[04-save/](04-save/README.md) で定める。

## 1.9 実行の上限

台本の誤り（終わらないループ、終わらない再帰）で、ホストが止まらないように、VM は実行の上限を持つ。

```rust
struct VmConfig {
    max_cost_per_run: Option<u64>,    // 1 回の run の仕事の量（命令と、大きさに応じた加算）
    max_call_depth: u32,              // 台本の呼び出しの深さ
    start: String,                    // 開始ラベル。`モジュール::ラベル`（モジュールが 1 つなら、ラベルだけでもよい）。既定は `start`。空なら、開始ラベルを持たず、待機中で作る（1.4b）。引数を持つラベルは、`start_label` に引数を渡さないときと同じに、既定値で始める（既定値のない引数があれば `Vm::new` が `arg_count`、ブロックを受け取るラベルは `entry_not_callable`）
    history_limit: usize,             // 停止点の履歴の件数の上限。既定は 200（0 なら記録しない。host/04-save/ の 4.3）
    seed: u64,                        // 乱数の種。既定は固定の値
    seen_points: Vec<String>,         // 通過済みの停止点（`モジュール::ラベル#id`。`seen` が読む。host/04-save/ の 4.5）
    load_policy: LoadPolicy,          // ロードの方針。`Strict`（既定）か `Lenient`（host/04-save/ の 4.6）
    persistent: Option<Vec<u8>>,      // 永続データ（host/04-save/ の 4.5）。あれば、VM を作る・ロードするときに入れる
    max_value_bytes: usize,           // 1 つの値の大きさ（1.9）。既定は 16 MiB
    max_total_bytes: Option<usize>,   // 変数に保持された値の合計の大きさ（1.9）。既定は `Some(64 MiB)`、`None` は上限なし
    interrupt: Option<InterruptHandle>, // 中断のトークン（1.9a）。`None` なら、VM が自分で作る
    clock: Option<Clock>,             // ホストの時計（下）。`None`（既定）なら、コマンドは時刻を読めない
}
```

- **時計**：`VmConfig::clock(f)`（`f: impl Fn() -> SystemTime + Send + Sync + 'static`）で、ホストが時計を渡す（`Clock` はそれを包む型で、`Clone`）。コマンドは `Ctx::now()`（host/03-packages.md の 3.3）で読む。コアと台本は時間を使わず、時計は、コマンドが記録に時刻を付けるためだけに使う（`log`。packages/log.md）。台本から読む手段はなく、セーブにも入らないので、時計を渡しても、台本の動きとセーブは変わらない。ふつうは `VmConfig::default().clock(SystemTime::now)`。

- **仕事の量の上限**：`run` を呼んでから、次の停止点（または `End`）に着くまでの、仕事の量（**コスト**）の合計の上限。超えると、実行時エラー（`CostLimitExceeded`。名前は `cost_limit_exceeded`）。`run` を呼ぶたびに、数え直す。
- コストは、次の合計である。数えるのは時間ではなく、決まった規則で求める量なので、同じ版の同じ台本・同じ入力なら、環境によらず同じ位置で超える（1.7）。

| 仕事 | コスト |
| --- | --- |
| バイトコードの命令 1 つ（コマンドの呼び出しも 1 つ） | 1 |
| `==`・`!=` で、同じ要素の数の `list`・`map` を比べる | 要素の数 ÷ 16 |
| `==`・`!=` で、同じバイト数の文字列を比べる | バイト数 ÷ 64 |
| `contains`・`reverse`・`sum`・`min_by`・`max_by`、`map` の `keys`・`values` | 要素の数 ÷ 16 |
| `sort`・`sort_by` | 要素の数 n について、n × ⌈log₂ n⌉ ÷ 16 |
| 文字列を作る：`${式}` の埋め込み・連結、値の文字列への変換 | 作った文字列のバイト数 ÷ 64 |
| `map` を文字列のキーで読む（`m[k]`・`has`） | キーのバイト数 ÷ 64 |
| 共有していた `list`・`map` を、書き換えのために複製する（`let ys = xs` のあとの `ys.push(…)` など） | 複製した要素の数 ÷ 16 |
| パッケージのコマンドの中の仕事 | コマンドが `ctx.charge(量)` で足した量、または `charge_by_size` の印のあるコマンドの、引数と結果の大きさ（host/02-registry.md の 2.4） |

- 割り算は切り捨て。比べる値の入れ子の中（`list` の中の文字列など）は、数えない。関数を取るメソッド（`map`・`filter` など）は、要素ごとに関数の命令を数えるので、加算はない。ただし、本体が引数のフィールドを読むだけのラムダ式を取る `map`（`xs.map(|p| p.x)`。外の変数を使わないもの）は、関数を呼ばずにフィールドを集めるので、命令 1 つと、要素の数 ÷ 16 を数える。
- 加算は、その操作を終えたときに足す（コマンドは、呼ぶ前に引数の分、戻ったあとに結果の分。`ctx.charge` は呼んだとき）。足した結果が上限を超えたら、その場で `CostLimitExceeded`。
- 標準パッケージのコマンドのうち、大きさに比例する仕事をするもの（packages/ の text・json の「コスト」の節）は、`charge_by_size` の印を持つ。
- `max_cost_per_run` が `None` のときは、上限なし。既定は `Some(50_000_000)`。`fn` の中・ラムダ式の中・`impl Eq`/`Ord` の `eq`・`cmp`（language/03-statements/ の 3.10）の中で実行した命令も数える。
- コマンドの関数の中の時間は、`ctx.charge` で足した分しか数えない。ホストのコマンドの時間の上限は、ホストの責任（中断。1.9a）。
- **呼び出しの深さ**：`call` の入れ子（コールスタックのフレームの数）と、`fn` の呼び出しの入れ子を合わせた数の上限。`jump` は、フレームを積まない。超えると、実行時エラー（`CallDepthExceeded`）。既定は 256。VM は、`call` も `fn` の呼び出しも Rust の再帰で実行しないので、上限を上げても、ホストのスタックは溢れない。
- **値の大きさ**：1 つの値の大きさが `max_value_bytes` を超えると、実行時エラー（`ValueTooLarge`）。値を作ったとき（文字列の連結、`list`・`map`・`Option`・`struct`・`enum` を作る・要素を足す・フィールドや要素へ代入する、`range` が作る列など（`range` は、列を作る前に大きさを見る））に検査する。入れ子の値は、中身を含めた大きさで数える（language/03-statements/ の 3.7）。
- **値の入れ子の深さ**：値の入れ子は 64 段まで（`MAX_VALUE_DEPTH`。スカラーは 1 段。設定では変えない。セーブの読み込みの上限（04-save/ の 4.3）と同じ）。台本が再帰型・関数の値を含む型の値を作る・入れるとき（language/03-statements/ の 3.1）と、ホストから値が入るとき（コマンドの戻り値、`resume` の入力、`set_var`、デバッガの変数の書き込み）に検査する。超えると、実行時エラー（`ValueTooDeep`。名前は `value_too_deep`、引数 `limit`）。`resume`・`set_var` などでは、VM は変わらない（`BadInput` と同じ扱い）。ホストから入る値の検査は、64 段を超えたところで打ち切るので、ホストが深すぎる値を渡しても、検査でスタックは溢れない。VM の中の値は、いつも 64 段以内なので、値をたどる処理（比較・表示・セーブ・破棄）でホストのスタックは溢れない。`Value::depth_within(limit)` で、ホストも同じ検査ができる。
- **値の合計**：変数（モジュールの変数、ホストが宣言した変数、ラベルと `fn` のローカル変数・引数）に保持された値の大きさの合計が `max_total_bytes` を超えると、実行時エラー（`MemoryLimitExceeded`。名前は `memory_limit_exceeded`）。合計が増える操作（代入・`let`・更新するメソッド・`for` の進み・呼び出しの引数など）のあとに検査する。実装は、増分で数え、ロードや復元のあとは数え直す。
- 値の大きさは、環境によらない**論理の大きさ**で数える（実際のメモリの使用量ではない）。内容を共有する値（`Rc` など）も、共有を数えず、別々のものとして数える。
  - `int`・`float`・`bool`・戻り値なし：8
  - `str`：24 + UTF-8 のバイト数
  - `list<T>`：24 + 要素の大きさの合計
  - `Option<T>`：`None` は 8、`Some(x)` は 8 + `x` の大きさ
  - `struct`・`enum` の値：24 + フィールド（引数）の大きさの合計
  - `map<K, V>`：24 + (キーの大きさ + 値の大きさ) の合計
- `max_total_bytes` が `None` のときは、上限なし。既定は、`max_value_bytes` が 16 MiB、`max_total_bytes` が 64 MiB。
- 上限を超えたあとの VM の扱いは、1.5 のとおり。

## 1.9a 中断

別のスレッドから、実行中の `run` を止める手段。仕事の量の上限（1.9）と違い、どこで止まるかは決まらない（環境と時間による）。

```rust
#[derive(Clone)]
struct InterruptHandle { /* … */ }   // Send + Sync

impl InterruptHandle {
    fn new() -> Self;
    fn interrupt(&self);              // 中断を求める
    fn is_interrupted(&self) -> bool;
    fn reset(&self);                  // 求めを取り消す
}

impl Vm {
    fn interrupt_handle(&self) -> InterruptHandle;   // この VM が見るトークンの複製
}
```

- VM は、トークンを 1 つ見る。`VmConfig::interrupt` で渡せば、それを見る（複数の VM で、1 つのトークンを共有できる）。渡さなければ、VM が自分で作る。`Vm::load` も、`VmConfig` に従う。`restore` は、トークンを替えない。
- `run` の間、VM は、次の**確認点**でトークンを見る。中断が求められていれば、実行時エラー `Interrupted`（コード `interrupted`）を返す。
  - `run` を始めたとき。
  - 命令を実行している間、一定の命令数ごと（間隔は実装が決め、1024 命令以下）。`fn` の中も含む。
  - 副作用型・問い合わせ型のコマンドの関数から戻ったとき。
- 停止点で止まっている VM は、トークンを見ない。止まっている間に中断を求めたときは、次の `run` の始めで `Interrupted` になる。
- 中断の求めは、VM が `Interrupted` を返しても、取り消されない。ホストが `reset` を呼ぶまで、そのトークンを見る VM の `run` は、すべて `Interrupted` になる（共有したトークンで、まとめて止められる）。
- `Interrupted` のあとの VM は、ほかの実行時エラーのあとと同じ（1.5）。ホストは、`reset` してから、スナップショットから `restore` して続ける。
- コマンドの関数は、`Ctx` から中断の求めを読める（host/02-registry.md の 2.4）。長い処理の途中で求めを見つけたら、`CommandError::interrupted()` を返す。VM は、これを `CommandFailed` ではなく、`Interrupted` として返す。
- コアは、時間の期限を持たない。期限は、ホストが見張りのスレッドなどで時間を測り、期限が来たら `interrupt` を呼ぶ（1.10）。
- 中断は、決定性（1.7）の外にある。中断で止まった `run` は、エラーを返すだけで、停止点の履歴・セーブ・スナップショットには、何も残さない。
- `Repl`（host/07-repl/ の 7.8）も、同じトークンを持つ（`repl.interrupt_handle()`）。中断は、ほかの実行時エラーと同じく、その入力を取り消す。

## 1.10 時間と非同期 IO（ホストでの扱い）

コアは、同期・単一スレッドで、時間も非同期 IO も持たない。必要なときは、ホストが次のように受ける。

**非同期 IO**

- IO を伴う処理は、停止型コマンドとして登録する。
- VM が `Yield::Stop { command, args, id }` を返したら、ホストが IO を始める（VM は止まったまま）。完了したら、`vm.resume(Input::Return(値))` で再開する。失敗は `Result` で返す（host/02-registry.md）。
- VM は IO の実行状態を持たない。待ち中の VM は通常の停止点なので、そのままセーブできる。
- 待ち中にセーブしたとき、セーブには IO の進行状態も結果も入らない。ロード後の扱いは、コマンドごとにホストが決め、コマンドの仕様に書く。

| 方式 | 内容 | 向く処理 |
| --- | --- | --- |
| 再発行 | ロード後、停止点で同じコマンドをもう一度実行する | 読み取り・冪等な処理 |
| 結果の記録 | 完了した結果をパッケージの状態スライスに保存し、ロード後はそれを返す | 副作用のある処理・再実行できない処理 |

**外部イベント**

- 外部のイベント（承認・メッセージの到着など）を待つときも、停止型コマンドで受ける。標準パッケージの `event::wait`（packages/event.md）を使える。
- 待ち中は通常の停止点なので、セーブして VM を捨て、イベントが届いたらロードして `resume` できる。多くのセーブから、待っているコマンドと引数を、ロードせずに読むには、`pending_stop`（host/04-save/ の 4.9）を使う。

**時間**

- 待ちは `@flow::wait(秒)` で、ホストが測る（packages/flow.md）。
- 実行の期限（実時間）は、コアに持たせない。ホストが測り、期限が来たら中断する（1.9a）。
- 実時間（`deltaTime` など）を台本に渡さない。リプレイ・ロールバック・golden テストの決定性（1.7）を保つため。
- 台本から時間の値が要るときは、ホストが仮想時間を問い合わせ型コマンドで返す。仮想時間はパッケージの状態スライスに入れ、セーブに含める（host/03-packages.md の 3.2）。実時間から仮想時間への進め方は、ホストが決める。
- リプレイでは、実時間ではなく、記録した仮想時間を使う。

**持たないもの**

- 非同期の Future・タスク・並行実行を、VM に持たせない。
- 実行環境（tokio など）にコアが依存しない。
