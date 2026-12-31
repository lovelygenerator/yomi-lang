# 3. パッケージと状態

この章は、パッケージの形と、パッケージの状態（状態スライス）の約束を定める。

## 3.1 パッケージ

パッケージは、コマンドと、それらが使う状態を、まとめて提供する単位である。

```rust
trait Package: Sized + 'static {
    const NAME: &'static str;
    const VERSION: u32 = 1;                          // 状態スライスの版数
    const DEPENDS: &'static [&'static str] = &[];    // 読む相手のパッケージ名（なければ空）
    const STD: bool = false;                         // 標準パッケージか（台本では `use std::名前`）
    const NAMESPACE: Option<&'static str> = None;    // `use` の名前空間（`Some("sketch")` なら `use sketch::名前`）
    type State: Clone + Serialize + DeserializeOwned + Default + Send + Sync + 'static;   // なければ ()
    const PERSISTENT_VERSION: u32 = 1;               // 永続スライスの版数
    const RULES_VERSION: u32 = 1;                    // コマンドの結果を決める規則の版
    type Persistent: Clone + Serialize + DeserializeOwned + Default + Send + Sync + 'static;  // なければ ()
    type Cues: Cues;                                 // 合図（3.6）。なければ ()

    fn register(reg: &mut PackageReg<'_, Self>);     // コマンドと変数の登録
    fn migrate(old_version: u32, raw: &[u8]) -> Result<Self::State, MigrateError> { … }              // 既定は Err
    fn migrate_persistent(old_version: u32, raw: &[u8]) -> Result<Self::Persistent, MigrateError> { … } // 既定は Err
}

registry.package::<Audio>()?;   // 1 つを登録（失敗したら、登録表は変わらない）
registry.package_set(&packages![Audio, Image, Input])?;   // 順を問わずにまとめて登録（3.1 の最後の項目）
```

- `NAME` は、コマンド名の前半（`audio::bgm` の `audio`）と、状態スライスのキーになる。 <!-- rule: package.name -->
- `VERSION` は、状態スライスの版数。状態の形を変えたら、上げる。 <!-- rule: package.version -->
- `Persistent` は、セーブとは別に、全セーブで共有する、パッケージの状態（[3.5](#35-永続スライス)）。持たないパッケージは、`()` にする。`migrate_persistent` と `PERSISTENT_VERSION` は、`migrate` と `VERSION` と同じ役割。 <!-- rule: package.persistent-type -->
- `RULES_VERSION` は、コマンドの結果を決める規則（たとえば、文字の数え方）の版。状態の形とは別に、同じ引数に対する結果が変わる直し方をしたら、上げる。状態を持たないパッケージでも使う。セーブに記録し、ロードで違えば `LoadReport::changed_rules` に出す（[4.6](04-save/06-load.md)。`migrate` は呼ばない）。 <!-- rule: package.rules-version -->
- `STD` は、標準パッケージか（既定は `false`）。`true` のパッケージは、台本では `use std::名前` と書く（`std` はモジュールの名前に使えない。[language の 9.1](../language/09-modules/01-modules.md)・[language の 9.3](../language/09-modules/03-use.md)）。ホストが作るパッケージは、`false` のまま、`use 名前` と書く。宣言ファイル（[2.8](02-registry.md#28-宣言ファイル)）には、`true` のものだけ `"std": true` を書く。 <!-- rule: package.std -->
- `NAMESPACE` は、`use` で名前の前に書く名前空間（既定は `None`）。`Some(ns)` のパッケージは、台本では `use ns::名前` と書き、`use` のあとは名前だけで使う。`STD = true` は、`NAMESPACE = Some("std")` と同じ意味である。`STD = true` と、`std` 以外の `NAMESPACE` を両方指定する、または名前空間が識別子でない（予約語を含む）と、`RegistryError::InvalidName`。名前空間は、`use` の書き方と、モジュールの名前との衝突の検査（[language の 9.3](../language/09-modules/03-use.md)）にだけ使う。パッケージの名前（`NAME`）は、名前空間によらず、登録表の中で重ならない。宣言ファイルには、`std` 以外の名前空間を `"namespace": "名前空間"` と書く。 <!-- rule: package.namespace -->
- `DEPENDS` は、このパッケージのコマンドが、状態を**読む**相手のパッケージの名前（[3.3](#33-コマンドから見える状態)）。 <!-- rule: package.depends -->
- `register` は、コマンドと変数を登録する（[host/02-registry.md](02-registry.md)）。コマンド・変数の名前の前半は、`NAME` でなければならない（違うと `RegistryError::InvalidName`）。`reg` は `PackageReg<Self>` で、`effect`・`query`・`stop`・`stop_checked`・`stop_validated`・`var`・`ty`（型の登録。名前空間は `NAME`。[2.5](02-registry.md#25-rust-の型と-yomi-の型の対応)）・`source`・`module`（[3.1a](#31a-パッケージのソース)）を持つ。直前に登録したものへ、`doc`・`param_names`・`alias`・`internal`（[3.1a](#31a-パッケージのソース)）を付けられる（[2.4](02-registry.md#24-登録の書き方)）。 <!-- rule: package.register -->
- `migrate` は、旧い版数のセーブから読んだバイト列を、今の `State` に直す。版数が同じときは呼ばれない。既定の実装は `Err` を返す（版数を上げたら、書く）。`Err` なら、そのスライスは復元できず、ロードが `LoadError`（`PackageSlice`）になる（[4.6](04-save/06-load.md)）。 <!-- rule: package.migrate -->
- `MigrateError::new(メッセージ)`・`MigrateError::unsupported_version(版数)` で作る。バイト列は、`decode_slice::<T>(raw)`（`postcard`）で読む。パッケージが `postcard` に依存しなくてよいように、コアが `decode_slice`・`encode_slice` を公開する。 <!-- rule: package.migrate-error -->
- `State`・`Persistent` が `()` のスライスは、セーブ・永続データに入れない。 <!-- rule: package.unit-slices -->
- `Cues` は、合図（[3.6](#36-ホストが状態を読む)）の型。状態と別に持ち、セーブ・スナップショットに入らない。合図を持たないパッケージは `()` にする。 <!-- rule: package.cues-type -->
- パッケージを登録するときの検査（`Registry::package`）：同じ名前の二重登録は `DuplicatePackage`、`DEPENDS` の相手が先に登録されていなければ `MissingDependency`、自分自身への依存は `DependencyCycle`。`package` は、依存先を先に登録する順に限る。失敗したとき、登録表は変わらない。 <!-- rule: package.registration-checks -->
- **一括登録**（`Registry::package_set`。`packages![A, B, C]` が、型を消した項目の列を作る）：順を問わずに、まとめて登録する。`DEPENDS` を見て、依存先を先にして並べ替える（依存に関係のないものは、渡した順を保つ）。依存先は、同じ一括の中か、すでに登録済みのもの。依存先がどこにもなければ `MissingDependency`、依存が輪になれば（自分自身を含む）`DependencyCycle`、名前の重複は `DuplicatePackage`、名前・コマンドの名前の誤りは `InvalidName` など、`package` と同じエラー。失敗したとき、登録表は、一括の前から変わらない（全部登録するか、何もしないか）。`package::<P>()` は、1 つだけの一括と同じである。 <!-- rule: package.set -->

## 3.1a パッケージのソース

パッケージは、台本のソース（ラベル・`fn`・型・トレイトなど）を持てる。ブロックを受け取るラベル（[language の 10.3](../language/10-labels.md#103-ブロックを受け取るラベル)）で前後の処理を持つ包みを提供するとき、型引数を持つ型・`fn` やトレイトの実装を台本のコードで提供するとき（`std::tween` など）に使う。コマンドと台本のモジュールを一緒に提供するライブラリも、1 つのパッケージ（Rust のクレート）にまとめ、Cargo で配る（コマンドとモジュールの版がずれないため。台本だけのライブラリは [6.23](06-cli/23-dependencies.md) の依存で配る）。

```rust
fn register(reg: &mut PackageReg<'_, Self>) {
    reg.effect("log::span_enter", span_enter)?.internal();
    reg.effect("log::span_exit", span_exit)?.internal();
    reg.source(include_str!("log.yomi"));
}
```

```
label span(name: str, attrs: map<str, log::Attr> = map {}) yields {
    @log::span_enter(name, attrs)
    yield
    @log::span_exit()
}
```

```rust
// NAMESPACE = Some("gamekit")、NAME = "ui" のパッケージ。台本では use gamekit::ui・use gamekit::ui::widgets
fn register(reg: &mut PackageReg<'_, Self>) {
    reg.effect("ui::show", show)?;
    reg.source(include_str!("ui/mod.yomi"));
    reg.module("widgets", include_str!("ui/widgets.yomi"));
    reg.module("layout", include_str!("ui/layout.yomi"));   // 項目を pub(crate) にした、パッケージの中だけの補助
}
```

- `reg.source(text)` は、パッケージのソースを登録する。ソースは、モジュールの種類がコア（`Source::core`）の台本として読み、パッケージのルートのモジュール（`use std::log` の `std::log`）になる。1 つのパッケージに 1 つまで（2 回目は `RegistryError::DuplicateSource`）。 <!-- rule: package-source.root -->
- `reg.module(path, text)` は、パッケージの下のモジュールのソースを登録する。`path` は、ルートのモジュールからの相対のパス（`"widgets"`・`"widgets::list"`）で、モジュールのパスはルートのモジュールのパスに続けたもの（`NAMESPACE` が `gamekit`、`NAME` が `ui` のパッケージの `"widgets"` は `gamekit::ui::widgets`）。`path` の各部は識別子で、予約語は使えない（違うと `RegistryError::InvalidName`）。同じ `path` を 2 回登録すると `RegistryError::DuplicateSource`。下のモジュールは、モジュールの種類がコアの台本として読み、ルートのソースと同じ決まり（下の項目）に従う。ルートのソースを持たず、下のモジュールだけを持つパッケージも作れる。 <!-- rule: package-source.module -->
- コマンド・変数・型を登録せず、ソースだけを持つパッケージも作れる。 <!-- rule: package-source.only -->
- 1 つのパッケージのソース（ルートと下のモジュール）の全体を、1 つのクレートとする。`pub(crate)` は、そのパッケージのソースの全体を指す。ソースの中では、同じパッケージのほかのモジュールを、モジュールのパスで `use` する（`use gamekit::ui::widgets`。`self::`・`super::`、パッケージのルートのモジュールを指す `crate::` も使える）。 <!-- rule: package-source.one-crate -->
- ソースに書けるのは、`use`・ラベル・`fn`・定数（`const`）・型（`struct`・`enum`）・トレイト（`trait`）・実装（`impl`）。変数（`var`・`persistent var`）と `identity` を書くと、コンパイルの診断 `invalid_package_source`（引数 `package`、`what`：`variable`・`identity`）。パッケージの状態は、状態スライス（[3.2](#32-状態スライス)）が持つ。ソースの中のラベルは、開始ラベルにならない。 <!-- rule: package-source.allowed-items -->
- ソースの宣言（ラベル・`fn`・定数・型・トレイト）は、`pub`（[language の 9.5](../language/09-modules/05-visibility.md)）を付けたものだけが、パッケージのソースの外から使える。外からは、パッケージの名前で使う（`use std::log` のあと `call log::span(…) { … }`、`use std::tween` のあと `tween::Track<float>`・`tween::from(0.0)`）。ソースの宣言の名前は、そのパッケージのコマンド・登録した型の名前と重ならない（重なれば `duplicate_name`。パッケージの誤り）。 <!-- rule: package-source.visibility -->
- ソースの型・トレイトは、登録した型と同じく、パッケージの名前に属する。セーブの型の名前（[4.3](04-save/03-body.md) の `types`）も `パッケージ名::型名`（`tween::Track`）。ソースの型の形を変えると、その型の値を持つセーブの読み込みでは、台本の型が変わったときと同じく扱う（[4.6](04-save/06-load.md) の `LoadPolicy`）。 <!-- rule: package-source.type-names -->
- **実装の書ける場所**：ソースは、そのパッケージが登録した型を宣言したモジュールとみなす。ソースで、登録した型に、組み込みのトレイト（`Eq`・`Ord`・`Lerp`・演算子のトレイト）と、ソースのトレイトを実装できる（[language の 12.9](../language/12-builtins/09-traits.md)。`geom` のソースの `impl Lerp for geom::Vec2`）。ほかのパッケージの型には実装できない（`orphan_impl`）。ソースの中から、自分のパッケージのコマンドは `use` で使う（ソースの先頭に `use std::log` などを書く）。 <!-- rule: package-source.impl-where -->
- ソースは、そのパッケージ（ルートか下のモジュール）を `use` した台本があるとき、または、そのソースの型を使うコマンド・変数・型が登録されているとき（[2.5](02-registry.md#25-rust-の型と-yomi-の型の対応)）に、プログラムに入る。入るときは、そのパッケージのソース（ルートと下のモジュール）をまとめて入れる（REPL の入力は、元のプログラムに入っているソースだけを使う）。プログラムの中のモジュールの名前は、`use` に書くパス（`std::log`）。台本のモジュールの名前と重ならない（[language の 9.3](../language/09-modules/03-use.md) の衝突の検査のとおり）。`Program::sources` から渡し直したソースのうち、この名前のものは、登録表のソースで置き換える。 <!-- rule: package-source.use-own -->
- ソースの中の診断（コンパイルのエラー）は、パッケージの誤りである。位置は、パッケージのソースの中の位置で、診断の `module` は、パッケージのモジュールの名前（`audio`。標準パッケージは `std::log`。下のモジュールは `audio::fade`）。 <!-- rule: package-source.diagnostics -->
- `.internal()` は、直前に登録したコマンドを、そのパッケージのソースの中からだけ呼べるものにする。ほかから呼ぶと、コンパイルの診断 `internal_command`（エラー。引数 `name`）。補完（LSP）にも出さない。 <!-- rule: package-source.internal -->
- **呼んだ位置**：ソースの中で呼ばれたコマンドの `ctx.caller()`（[3.3](#33-コマンドから見える状態)）は、ソースの外で最も近い呼び出し（`call log::span(…)` を書いた行）。 <!-- rule: package-source.caller -->
- **実行時エラーの位置**：ソースの中（ラベル・`fn`・ソースの `impl` のメソッドと関連関数を、型引数の値から `T::名前` で呼ぶときに通る部分を含む）で起きた実行時エラーの位置（`VmError` の `module`・`label`・`line`）も、ソースの外で最も近い呼び出しの位置にする（台本の書き手が直す場所を指すため）。 <!-- rule: package-source.runtime-error-position -->
- **デバッガ**：ソースの中の行では、行イベント（[9.2](09-debug.md#92-行イベントとフック)）を出さない。ブレークポイントもステップも、ソースの中では止まらない。スタック（`call_stack`）には、ソースのラベルのフレームも出る（モジュールは `std::log` のようなパス）。 <!-- rule: package-source.debugger -->
- セーブの中のフレームは、ほかのラベルと同じく、ソースのラベルを名前で持つ。ソースの中身を変えたら、`RULES_VERSION` を上げる（ロードで `changed_rules` に出る）。 <!-- rule: package-source.saved-frames -->

## 3.2 状態スライス

- パッケージの状態は、パッケージごとに 1 つの**状態スライス**（`State`）に持つ。 <!-- rule: state-slice.one-per-package -->
- **補足**：状態スライスは、コアから見ると、「パッケージ名 → （版数、直列化したバイト列）」の汎用の入れ物である。コアは、中身を解釈しない。
- 中身の直列化は、`serde` と `postcard` で行う。パッケージは、`State` に `Serialize` と `Deserialize` を実装する。 <!-- rule: state-slice.serialization -->
- ロードのとき（[4.6](04-save/06-load.md)）：
  - セーブにあって、登録されていないパッケージのスライスは、無視する（`LoadReport::ignored_slices`）。 <!-- rule: state-slice.unregistered-in-save -->
  - 登録されていて、セーブにないパッケージのスライスは、`State::default()` で補う（`defaulted_slices`）。 <!-- rule: state-slice.missing-in-save -->
  - 版数がセーブと今で違うときは、`migrate` を呼ぶ（`migrated_slices`）。 <!-- rule: state-slice.version-migrate -->
- **補足**：状態は、台本の変数とは別のものである。台本は、問い合わせ型コマンドを通してだけ、状態を読む（[language の 2.2](../language/02-lines.md#22-コマンド行)）。

## 3.3 コマンドから見える状態

```rust
reg.effect("audio::bgm", |ctx: &mut Ctx<Audio>, name: String| { ctx.state_mut().bgm = Some(name); });
reg.query("audio::playing", |ctx: &Ctx<Audio>| -> bool { ctx.state().bgm.is_some() });
```

- コマンドの関数は、**自分のパッケージの状態スライス**を、`Ctx<P>` を通して受け取る。副作用型は `&mut Ctx<P>`（`state()`・`state_mut()`）、問い合わせ型は `&Ctx<P>`（`state()`）。書けるのは、自分のスライスだけである。 <!-- rule: ctx.own-slice -->
- ほかのパッケージの状態は、`DEPENDS` に宣言した相手のものだけ、**読める**。`ctx.dep::<Q>()` が、相手の状態への `&` を `Result<&Q::State, CommandError>` で返す。`Q` が `DEPENDS` にないとき（宣言のし忘れ）は、`Err`（実行時エラー）になる。 <!-- rule: ctx.depends -->
- 依存の宣言は、パッケージの層を表す。**循環する依存は、作れない**（登録のとき、輪を `DependencyCycle` で断る。[3.1](#31-パッケージ)）。 <!-- rule: ctx.no-cycles -->
- 宣言した相手が、登録済みでも、同じ一括の中にもないときは、登録のエラー（`MissingDependency`）。 <!-- rule: ctx.missing-dependency -->
- **補足**：複数のパッケージにまたがるコマンドは、両方に依存する上位のパッケージに置く。上位のパッケージは、自分のスライスに書き、下位のパッケージのスライスは読むだけである。
- **持たないもの**：`Ctx<P>` の中身は、状態への参照（自分のスライス、依存先のスライス、永続スライス）と、乱数・呼んだ位置・時刻・ホストの資料（下）だけである。ファイルは持たない。
- **乱数**：副作用型の関数は、`ctx.rng()` で、コアの PRNG の主の系列（`Rng`。`range_inclusive(min, max)` など）への `&mut` を借りる。台本の `random`（[language の 12.8](../language/12-builtins/08-functions.md)）と、同じ系列である。名前つきの系列は `ctx.rng_stream(名前)`（`Result<&mut Rng, CommandError>`）で借りる。乱数つき問い合わせ型（[2.3](02-registry.md#23-コマンドの種類)）の関数は、引数の `Rngs` の `main()`（主の系列）・`stream(名前)`（名前つきの系列。`Result<&mut Rng, CommandError>`）・`main_or_stream(名前)`（名前が空文字列なら主の系列、ほかは名前つきの系列）で借りる。問い合わせ型の関数は、`&Ctx` しか受け取らないので、乱数を使えない（コンパイルエラー）。`range_inclusive` に `min > max` の範囲を渡したときは、`min` を返す。 <!-- rule: ctx.rng -->
- **名前つきの系列**：名前ごとに独立した系列。値を作るのは、主の系列と同じ xoshiro256++ である。ある系列で引く回数を変えても、ほかの系列（主の系列を含む）の値は変わらない。
  - 系列は、最初に借りたときに作る。xoshiro256++ の初期状態（`u64` が 4 つ）は、主の系列と同じく、`u64` の種を splitmix64 で広げて作る。種は、`VmConfig::seed`（ロードした VM では、セーブの `rng_seed`。[4.3](04-save/03-body.md)）と名前から、`seed ^ fnv1a64("yomi-rng-stream:" + 名前の UTF-8)` とする（FNV-1a の 64 ビット版。オフセット `0xcbf29ce484222325`、素数 `0x100000001b3`）。 <!-- rule: ctx.rng-stream.created -->
  - 名前は 1〜64 バイト。外れれば、`stream`・`rng_stream` は `Err` を返し、VM は実行時エラー `InvalidRandomStream`（引数 `name`）として返す。1 つの VM で作れる系列は 64 まで。超えると `TooManyRandomStreams`（引数 `limit`）。 <!-- rule: ctx.rng-stream.name -->
  - `Err` は、`CommandFailed` ではなく、上の実行時エラーとして返る（`ctx.interrupted()` の `Err` と同じ扱い。[2.4](02-registry.md#24-登録の書き方)）。 <!-- rule: ctx.rng-stream.error -->
- **呼んだ位置**：`ctx.caller()` は、コマンドを呼んだ台本の位置 `Caller { module, function, line }`（モジュール、ラベルか `fn` の名前、行）を返す（`&Ctx` からも呼べる）。`call` のブロック（[language の 10.3](../language/10-labels.md#103-ブロックを受け取るラベル)）の中では、ブロックを書いたラベル。パッケージのソース（[3.1a](#31a-パッケージのソース)）の中では、ソースの外で最も近い呼び出しの位置。位置を記録に残すパッケージ（[packages/log.md](../packages/log.md)）が使う。 <!-- rule: ctx.caller -->
- **時刻**：`ctx.now()` は、ホストが `VmConfig::clock`（[1.9](01-execution/09-limits.md#19-実行の上限)）で渡した時計の今の時刻（`Option<Timestamp>`。[1.9](01-execution/09-limits.md#19-実行の上限)）。渡していなければ `None`。台本の動きを変えるのに使ってはならない（同じ入力から同じ結果になるように）。記録に時刻を付けるのに使う（`&Ctx` からも呼べる）。 <!-- rule: ctx.now -->
- **ホストの資料**：`ctx.host::<T>()` は、ホストが `VmConfig::host_data`・`Vm::set_host_data`（[1.9](01-execution/09-limits.md#19-実行の上限)）で貸した型 `T` の資料（`Option<&T>`）。貸していなければ `None`（`&Ctx` からも呼べる）。資料はセーブに入らないので、ロードの後も同じ結果を返すには、ホストが同じ資料を貸す。 <!-- rule: ctx.host -->
- **値の大きさの上限**：`ctx.max_value_bytes()` は、VM の値の大きさの上限（`VmConfig::max_value_bytes`。[1.9](01-execution/09-limits.md#19-実行の上限)）。大きな値を作るコマンドが、先に確かめるのに使う（`&Ctx` からも呼べる。[2.4b](02-registry.md#24b-型引数を持つコマンド)）。 <!-- rule: ctx.max-value-bytes -->
- **合図**：`ctx.cues()`（読む。`&Ctx` からも呼べる）・`ctx.cues_mut()`（書く。副作用型だけ）で、自分のパッケージの合図（[3.6](#36-ホストが状態を読む)）を使う。状態を変えて合図も足すコマンドは、`ctx.state_and_cues_mut()`（`(&mut State, &mut Cues)`）で両方を借りる。 <!-- rule: ctx.cues -->
- **警告**：`ctx.warn(コード, [(引数名, 値), …])`（副作用型だけ）は、台本を止めずに、作る人に知らせる警告を残す（引数の形は `CommandError::with_code` と同じ。[2.4](02-registry.md#24-登録の書き方)）。ホストは `vm.command_warnings()`（[1.4](01-execution/04-run-resume.md#14-run-と-resume-の規則)）で読む。
  - **ホストの責務**：警告にするのは、次のすべてに当たるときに限る。ほかの誤りは `Err` を返す：戻り値がない。引数の値は正しく、指した対象が今はないだけである。何もしなくても、状態が壊れない。
  - 警告を残したコマンドは、状態を変えず、合図も足さずに `Ok` を返す。 <!-- rule: ctx.warn.no-change -->
  - 同じ呼び出しで `Err` を返したときは、その呼び出しの警告を捨てる。 <!-- rule: ctx.warn.dropped-on-err -->
  - **ホストの責務**：コードは、エラーのコードと同じ一覧（`ErrorCodeInfo`）に登録し、文面も同じ所（[15.3](15-messages.md#153-パッケージの文面packagetexts)）に置く。
- PRNG の状態（主の系列と名前つきの系列）は、セーブに含める（[4.3](04-save/03-body.md)）。ロールバックで、元に戻る。同じ状態から、同じ順に使えば、同じ値が出る。 <!-- rule: ctx.rng-saved -->

## 3.4 スナップショットと状態

- 停止点のスナップショットは、VM の状態と、全パッケージの状態スライスを含む（[1.8](01-execution/08-save.md)）。合図（[3.6](#36-ホストが状態を読む)）は含まない。 <!-- rule: state-snapshot.contents -->
- ロールバックのために、スナップショットを履歴に残す。状態スライスは、`State: Clone` の `clone()` で複製する。 <!-- rule: state-snapshot.clone -->
- **補足**：複製が重い状態（大きな表、画像の情報など）を持つパッケージは、`State` の中で、内容を共有する持ち方（`Rc` など）を使って、`clone()` を軽くする。
- **補足**：共有を使った `State` も、直列化（セーブ）は、共有を展開した値として行う。

## 3.5 永続スライス

- パッケージは、`State`（セーブごと）のほかに、`Persistent`（全セーブで共有）を持てる（例：音量の設定）。 <!-- rule: persistent-slice.type -->
- 永続スライスは、永続データ（[4.5](04-save/05-persistent.md)）に、パッケージ名をキーに、版数と、直列化したバイト列で入る。ロードの規則は、状態スライスと同じ（欠けたら既定値、余分は無視、版数が違えば `migrate_persistent`）。 <!-- rule: persistent-slice.stored -->
- コマンドの関数は、`ctx.persistent()`（読む。問い合わせ型でも使える）と `ctx.persistent_mut()`（書く。副作用型だけ）で、**自分のパッケージの**永続スライスを使える。依存先の永続スライスは、読めない。 <!-- rule: persistent-slice.access -->
- 永続スライスは、スナップショットに含めず、ロールバックでも、元に戻らない。 <!-- rule: persistent-slice.not-in-snapshot -->
- 永続スライスを書いたことは、コアからホストへ直接は知らせない。`ctx.persistent_mut()` を呼ぶと、永続データの変更番号（`vm.persistent_revision()`）が増える（実際に書き換えたかどうかによらない）。ホストは、番号が変わった停止点で `vm.save_persistent()` を書き出すなど、保存の時機を自分で決める（[4.5](04-save/05-persistent.md)）。 <!-- rule: persistent-slice.dirty -->

## 3.6 ホストが状態を読む

- ホストは、停止点（`Yield::Stop`）で、パッケージの状態と合図を読んで、画面などに反映する。入口は、`vm.package_state::<P>()`（`Option<&P::State>`）・`vm.package_cues::<P>()`（`Option<&P::Cues>`）・`vm.package_persistent::<P>()`（`Option<&P::Persistent>`）。`P` が登録されていなければ `None`。 <!-- rule: cue.host-reads-state -->
- 一度きりの出来事は、状態と別の「合図」（`Package::Cues`）に入る。合図は、直前の `resume` の後に実行したコマンドが足したものだけを持つ。 <!-- rule: cue.one-shot -->

```rust
trait Cues: Clone + Default + Send + Sync + 'static {
    fn len(&self) -> usize;          // 合図の数（書いた順の表に使う）
}
impl Cues for () { … }              // 0
impl<T: Clone + Send + Sync + 'static> Cues for Vec<T> { … }   // 長さ
```

- 空にするのは、VM である。**全パッケージについて**、合図を `Default::default()` に戻す。場面は次のとおり。
  - `run`・`resume` の始め（実行を再開する前。`resume` は、入力を検査して受け入れたあと。受け入れられなかった `resume` は、何も変えない） <!-- rule: cue.cleared.run -->
  - ロード（`Vm::load`）・ロールバック（`Vm::restore`）の直後（停止点の引数を作り直す前） <!-- rule: cue.cleared.load -->
- 合図は、セーブにもスナップショットにも入らない（同じ入力から同じセーブになる）。ロード・ロールバックの直後は空なので、古い合図は、再生されない。状態（表示中のもの・鳴らしているもの）は、戻る。 <!-- rule: cue.not-saved -->
- パッケージをまたいだ順（台本で書いた順）は、`vm.cue_order()` で分かる。`CueRef { package, index }`（`package` は `Package::NAME`、`index` は、そのパッケージの合図の中の位置）の列を、足された順に返す。VM は、コマンドの実行の前後で `Cues::len` を比べ、増えた分を記録する。表は、合図と同じ場面で空になる。コマンドが足した合図だけを記録する（途中の合図を消すパッケージには向かない）。 <!-- rule: cue.order -->
- ホストは、停止点（`Yield::Stop`、または `Yield::End`・`Yield::Returned`）の直後に、`vm.package_cues::<P>()` で合図を読む。次の `resume` の前に、読み終える（`resume` が空にする）。 <!-- rule: cue.host-reads -->
- **ホストの責務**：ホストは、状態を書き換えない（読むだけ）。書くのは、コマンドだけである。

## 3.7 標準パッケージの状態と合図

- **補足**：`log`・`metrics`（yomi-std）と `audio`・`image`・`screen`（yomi-present）が、合図を使う（[packages/audio.md](../packages/audio.md)・[image.md](../packages/image.md)・[screen.md](../packages/screen.md)・[log.md](../packages/log.md)・[metrics.md](../packages/metrics.md)）。`audio`・`image`・`screen` の合図は `Vec<…Cue>`、`log` の合図は `LogCues`（記録・閉じた区間など）、`metrics` の合図は `MetricsCues`。
- **補足**：合図の列の形（型）は、パッケージごとに決める。コアは、型を知らない（型を失わないため）。
- `input` は、状態を持たない。入力の値は、停止型コマンドの戻り値で受ける（[packages/input.md](../packages/input.md)、[host/02-registry.md](02-registry.md) の `stop_validated`）。 <!-- rule: cue.input-stateless -->

## 3.8 標準パッケージの登録とホストとの入出力

- **ホストの責務**：外部との入出力（ファイル・ネットワーク・時刻など）は、ホストが担う。台本がホストから受けるもの（読む）は、停止型コマンドで、ホストが `Input::Return` で答える（[1.3](01-execution/03-input.md)・[1.10](01-execution/10-time-io.md)）。台本がホストへ渡すもの（書く）は、止まらないコマンドが足す合図で、ホストが停止点で読む（[3.6](#36-ホストが状態を読む)）。汎用の口は、読む側が `event::wait`、書く側が `event::emit`（[packages/event.md](../packages/event.md)）で、用途別の口は、読む側が `input`・`flow`、書く側が `log`・`metrics`。位置を持つ入出力のストリームは持たない。
- yomi-std のパッケージは、停止型コマンドを持たない計算のパッケージ（`math`・`text`・`json`・`tween`・`spatial`・`rand`・`grid`・`log`・`metrics`・`regex`・`geom`・`color`・`time`・`noise`・`heap`・`hash`）と、停止型コマンドだけを持つパッケージ（`flow`・`event`・`input`）に分かれる。 <!-- rule: std-io.no-stop-commands -->
- `yomi_std::register_compute(reg)` は計算のパッケージを、`yomi_std::register_stops(reg)` は停止型のパッケージを、`yomi_std::register_all(reg)` は両方を、まとめて登録する（[3.1](#31-パッケージ) の一括登録）。失敗したとき、登録表は変わらない。 <!-- rule: std-io.register-fns -->
- **ホストの責務**：停止型のパッケージを登録したホストは、その停止型コマンドに答える（`Input::Return`。[1.3](01-execution/03-input.md)）。コマンドの名前は `yomi_std::STOP_COMMANDS`（`flow::wait`・`flow::wait_input`・`event::wait`・`input::text`・`input::integer`・`input::confirm`）。答えないホストは、`register_compute` だけを使う。そのホストでは、台本が停止型のパッケージを `use` すると `unknown_module`（[language の 9.3](../language/09-modules/03-use.md)）になる。
