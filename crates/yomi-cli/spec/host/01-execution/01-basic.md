## 1.1 基本の形

- **補足**：VM は、**同期・単一スレッド**で動く。`async` は使わない。
- `Program`・`Registry`・`Vm` は `Send + Sync` である。VM を作ったスレッドとは別のスレッドで動かしたり、`Program` と `Registry` を複数のスレッドの VM で共有したりできる（1 つの VM を同時に複数のスレッドから動かすことはできない。`run`・`resume` は `&mut self`）。そのため、登録するコマンドの関数・検証の関数と、パッケージの状態（`State`・`Persistent`）は、`Send + Sync` でなければならない。 <!-- rule: vm.send-sync -->
- ホストは、VM を「次の停止点まで進める」。VM は、停止点で止まり、ホストに `Yield` を返す。 <!-- rule: vm.advance-to-stop -->
- ホストは、停止点の処理（表示、入力の待ち、時間の待ちなど）を行い、結果を `Input` として返して、VM を再開する。 <!-- rule: vm.host-handles-stops -->
- **補足**：コアは、画面・音・時間・ファイルを持たない。停止点の意味は、束縛された停止型コマンド（[language/11-stops-fibers/](../../language/11-stops-fibers/README.md)）と、それを実装するホスト・パッケージが与える。

```rust
let mut vm = Vm::new(program, &registry, VmConfig::default())?;
loop {
    match vm.run()? {                      // 次の停止点まで進める
        Yield::Stop { command, args, id, .. } => {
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

- 種類（`SourceKind`）は、ソースごとに持つ。コア言語・台本・移行のファイル・凍結スキーマを、同じ並びに混ぜて渡せる。 <!-- rule: compile.source-kind -->
- コア言語と台本のソースは、モジュールになる。モジュール名は、[language の 9.1](../../language/09-modules/01-modules.md) の規則に従い、重ならない。循環する `use` も書ける（すべてのモジュールを読んでから解決する）。 <!-- rule: compile.modules -->
- 移行のファイル（`SourceKind::Migrations`）と凍結スキーマ（`SourceKind::Schema`）は、モジュールではなく、セーブの移行の入力である（[language の 14.6](../../language/14-migrate.md#146-ホストrustへの渡し方)）。名前は、探すディレクトリからの相対パス（区切りは `/`）で、置き場所・重なり・版の検査に使う。 <!-- rule: compile.migration-sources -->
- エラーが 1 つでもあれば `Err` で、エラーと警告の両方を入れる。成功のときは、警告を返す。診断は、渡したソースの順、ソースの中では位置の順に並ぶ（[language/13-diagnostics/](../../language/13-diagnostics/README.md)）。 <!-- rule: compile.errors-and-warnings -->
- 同じ登録表・同じソース・同じ設定からは、同じ `Program` ができる。 <!-- rule: compile.deterministic -->
- コンパイルした `Program` は、バイト列に書き出し、コンパイラなしで読み込める（[host/18-compiled.md](../18-compiled.md)）。コンパイラは feature `compiler`（既定で有効）にある（[18.5](../18-compiled.md#185-feature-compiler)）。 <!-- rule: compile.program-bytes -->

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
    /// 台本DSLのモジュール（`名前.script.yomi`）。
    pub fn script(module: &'a str, text: &'a str) -> Source<'a>;
    /// 種類を指定して作る。
    pub fn new(kind: SourceKind, name: &'a str, text: &'a str) -> Source<'a>;
    /// 探すディレクトリからの相対パス（区切りは `/`）から、名前と種類を決める（`module_from_path` と同じ規則）。
    /// `.yomi` で終わらないパスと、契約のファイル（`名前.contract.yomi`。host/22-contract.md）は `None`。名前・DSL 名・旧い名前の誤りは、その診断。
    pub fn from_path(path: &'a str, text: &'a str) -> Option<Result<Source<'a>, Diagnostic>>;
}

#[non_exhaustive]
pub enum SourceKind {
    Core,       // 名前.yomi
    Script,     // 名前.script.yomi（台本DSL）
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
/// `.yomi` で終わらないパスと、契約のファイル（`名前.contract.yomi`）は `None`。名前が識別子でない（予約語を含む。[language の 9.1](../../language/09-modules/01-modules.md)）・DSL 名を知らないときは、`invalid_module_name`・`unknown_dsl` の診断。
pub fn module_from_path(path: &str) -> Option<Result<(String, SourceKind), Diagnostic>>;
```

- `Source::from_path` は、`名前.migrations.yomi` と `schema/` の下の `.schema.yomi` に、パスを名前とする `Migrations`・`Schema` のソースを返す。旧い名前の `migrations.yomi`（直下）と `schema/vN.yomi` は、`legacy_migration_file` の診断（[language の 9.2](../../language/09-modules/02-file-kinds.md)）。 <!-- rule: compile.from-path -->
- 移行のファイルは、並びに 1 つまで（2 つ以上は `duplicate_migrations`）。凍結スキーマは、いくつでも。 <!-- rule: compile.one-migrations-file -->

### コンパイルの設定（`CompileOptions`）

`CompileOptions::default()` から、メソッドで組み立てる。

| メソッド | 既定 | 内容 |
| --- | --- | --- |
| `entry_label(ラベル)` | なし | ホストが外から始めるラベル（`モジュール::ラベル`）を足す。警告 `label_falls_through` の対象から外す。1 つも足さなければ、名前が `start` のラベル（[language の 10.2](../../language/10-labels.md#102-呼び出しcall)） |
| `require_text_ids(bool)` | `false` | ID のない本文の行を、エラー（`missing_text_id`）にする（[5.5](../05-texts.md#55-id-の必須化)） |
| `package(名前)` | なし | 名前が `名前`・`名前::…` のモジュールを、1 つのパッケージ（クレート）にする。その中の `pub(crate)` と `pub(in crate::…)`（[language の 9.5](../../language/09-modules/05-visibility.md)）は、そのパッケージを指す。`yomi` コマンドは、プロジェクトの依存と、ライブラリのプロジェクト自身に使う。足さなければ、プログラムのモジュールの全体が 1 つのクレート |
| `keep_variables(bool)` | `false` | ローカル変数を、最後に読んだあとも、有効範囲の終わりまで残す（デバッガで値を見せるため）。`false` なら、最後の読みで値を移すことがある（[host/09-debug.md](../09-debug.md)） |

### ソースの並びを受けるほかの関数

同じ `&[Source]` を受ける：`ProgramCache::compile`（下）、`tools::ids::plan`（安定 ID の付与。feature `dev`）、`infer`・`infer_local_types`（コンパイラが決めたこと）、`tools::format::format_source`（整形。feature `fmt`）、`tools::editor::Workspace::set_sources`（エディタ向けの問い合わせ。feature `editor`）。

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

- `ProgramCache::compile` は、`compile` と同じ結果を返す。登録表の `revision`・ソースの並び（名前・種類・本文・順）・設定が、以前の呼び出しと同じなら、コンパイルせずに、その結果（同じ `Arc<Program>`）を返す。失敗の結果も、同じように覚える。 <!-- rule: program-cache.same-result -->
- 覚えるのは、メモリの中の直近の 8 件で、使ったものほど残る。ディスクには書かない。 <!-- rule: program-cache.capacity -->
- 方言のファイル（[host/20-dialects.md](../20-dialects.md)。feature `unstable-dialect`）を含むときは、変換のコンパイルと方言のファイルの変換の結果も覚え、ほかのソースだけが変わったときも使い回す（[20.4](../20-dialects.md#204-コンパイル)）。 <!-- rule: program-cache.dialects -->
- `Registry::revision` は、登録するたびに変わる数で、別の登録表どうし（複製を含む）でも違う。同じあいだは、同じソースのコンパイルが同じ結果になる。 <!-- rule: program-cache.registry-revision -->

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

- `Vm::new`・`Vm::load`・`Vm::reload`（[host/04-save/](../04-save/README.md)）は、`Program` と `Registry` を借りる。参照を持てない場所（ゲームエンジンのコンポーネント・長く生きるタスクなど）に `Vm` を置くときは、`Arc` で渡す版を使う。作った `Vm` は、何も借りない（`Vm<'static>`）。 <!-- rule: vm-shared.constructors -->
- 振る舞い・エラー・セーブのバイト列は、借りる版と同じである。借りる `Vm` のセーブを `load_shared` で読める（逆も）。 <!-- rule: vm-shared.same-behavior -->
- `reload_shared` の新しい `Vm` は、新しい `Program` を持ち、登録表は、いまの `Vm` と同じものを持つ。 <!-- rule: vm-shared.reload -->
- `Program` と `Registry` は、それを持つ最後の `Vm`（`reload`・`reload_shared` で作った `Vm`、`Repl::attach` の `Repl` を含む）を捨てたときに解放される。 <!-- rule: vm-shared.lifetime -->
- **何も共有しない写し**：`Program::unshared(&self) -> Program` は、中身が同じで、文字列・型の名前・定数を元と共有しない `Program` を返す（`clone` は共有する）。
  - 1 つの `Program` を共有した VM を複数のスレッドで同時に動かすと、文字列・`enum` の値・関数の値・定数そのものを値として作る所で、スレッドどうしが待ち合って遅くなる。スレッドごとに写しを 1 つ作り、そのスレッドの VM で共有すると、待ち合わない。値は同じになる。 <!-- rule: program-unshared.parallel -->
  - 振る舞い・セーブのバイト列は元と同じで、一方のセーブをもう一方で読める。REPL 用のソースや、[13 章](../13-source-map.md) の一覧も写る。 <!-- rule: program-unshared.same -->
  - 名前を解決した印（`LabelEntry`・`FnEntry`。[1.4b](04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）は、写しから取り直す（元の印は `entry_not_found`）。 <!-- rule: program-unshared.entries -->
