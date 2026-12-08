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

- `NAME` は、コマンド名の前半（`audio::bgm` の `audio`）と、状態スライスのキーになる。
- `VERSION` は、状態スライスの版数。状態の形を変えたら、上げる。
- `Persistent` は、セーブとは別に、全セーブで共有する、パッケージの状態（3.5）。持たないパッケージは、`()` にする。`migrate_persistent` と `PERSISTENT_VERSION` は、`migrate` と `VERSION` と同じ役割。
- `RULES_VERSION` は、コマンドの結果を決める規則（たとえば、文字の数え方）の版。状態の形とは別に、同じ引数に対する結果が変わる直し方をしたら、上げる。状態を持たないパッケージでも使う。セーブに記録し、ロードで違えば `LoadReport::changed_rules` に出す（host/04-save/ の 4.6。`migrate` は呼ばない）。
- `STD` は、標準パッケージか（既定は `false`）。`true` のパッケージは、台本では `use std::名前` と書く（`std` はモジュールの名前に使えない。language/04-labels-modules.md の 4.1・4.2）。ホストが作るパッケージは、`false` のまま、`use 名前` と書く。宣言ファイル（host/02-registry.md の 2.8）には、`true` のものだけ `"std": true` を書く。
- `NAMESPACE` は、`use` で名前の前に書く名前空間（既定は `None`）。`Some(ns)` のパッケージは、台本では `use ns::名前` と書き、`use` のあとは名前だけで使う。`STD = true` は、`NAMESPACE = Some("std")` と同じ意味である。`STD = true` と、`std` 以外の `NAMESPACE` を両方指定する、または名前空間が識別子でない（予約語を含む）と、`RegistryError::InvalidName`。名前空間は、`use` の書き方と、モジュールの名前との衝突の検査（language/04-labels-modules.md の 4.2）にだけ使う。パッケージの名前（`NAME`）は、名前空間によらず、登録表の中で重ならない。宣言ファイルには、`std` 以外の名前空間を `"namespace": "名前空間"` と書く。
- `DEPENDS` は、このパッケージのコマンドが、状態を**読む**相手のパッケージの名前（3.3）。
- `register` は、コマンドと変数を登録する（host/02-registry.md）。コマンド・変数の名前の前半は、`NAME` でなければならない（違うと `RegistryError::InvalidName`）。`reg` は `PackageReg<Self>` で、`effect`・`query`・`stop`・`stop_checked`・`stop_validated`・`var`・`ty`（型の登録。名前空間は `NAME`。host/02-registry.md の 2.5）・`source`（3.1a）を持つ。直前に登録したものへ、`doc`・`param_names`・`alias`・`internal`（3.1a）を付けられる（2.4）。
- `migrate` は、旧い版数のセーブから読んだバイト列を、今の `State` に直す。版数が同じときは呼ばれない。既定の実装は `Err` を返す（版数を上げたら、書く）。`Err` なら、そのスライスは復元できず、ロードが `LoadError`（`PackageSlice`）になる（host/04-save/ の 4.6）。
- `MigrateError::new(メッセージ)`・`MigrateError::unsupported_version(版数)` で作る。バイト列は、`decode_slice::<T>(raw)`（`postcard`）で読む。パッケージが `postcard` に依存しなくてよいように、コアが `decode_slice`・`encode_slice` を公開する。
- `State`・`Persistent` が `()` のスライスは、セーブ・永続データに入れない。
- `Cues` は、合図（3.6）の型。状態と別に持ち、セーブ・スナップショットに入らない。合図を持たないパッケージは `()` にする。
- パッケージを登録するときの検査（`Registry::package`）：同じ名前の二重登録は `DuplicatePackage`、`DEPENDS` の相手が先に登録されていなければ `MissingDependency`、自分自身への依存は `DependencyCycle`。`package` は、依存先を先に登録する順に限る。失敗したとき、登録表は変わらない。
- **一括登録**（`Registry::package_set`。`packages![A, B, C]` が、型を消した項目の列を作る）：順を問わずに、まとめて登録する。`DEPENDS` を見て、依存先を先にして並べ替える（依存に関係のないものは、渡した順を保つ）。依存先は、同じ一括の中か、すでに登録済みのもの。依存先がどこにもなければ `MissingDependency`、依存が輪になれば（自分自身を含む）`DependencyCycle`、名前の重複は `DuplicatePackage`、名前・コマンドの名前の誤りは `InvalidName` など、`package` と同じエラー。失敗したとき、登録表は、一括の前から変わらない（全部登録するか、何もしないか）。`package::<P>()` は、1 つだけの一括と同じである。

## 3.1a パッケージのソース

パッケージは、台本のソース（ラベルと `fn`）を持てる。ブロックを受け取るラベル（language/04-labels-modules.md の 4.5a）で、前後の処理を持つ包みを提供するときに使う。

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

- `reg.source(text)` は、パッケージのソースを登録する。ソースは、モジュールの種類がコア（`Source::core`）の台本として読み、1 つのパッケージに 1 つまで（2 回目は `RegistryError::DuplicateSource`）。
- ソースに書けるのは、`use`・ラベル・`fn` だけ。変数（`var`・`persistent var`）・定数・型（`struct`・`enum`・`trait`・`impl`）・`identity` を書くと、コンパイルの診断 `invalid_package_source`（引数 `package`、`what`：`variable`・`const`・`type`・`identity`）。ソースの外から使えるのはラベルだけ（`fn` はソースの中で使う）。ソースの中のラベルは、開始ラベルにならない。
- ソースのラベルは、パッケージの名前で使う（`use std::log` のあと `call log::span(…) { … }`）。ソースの中から、自分のパッケージのコマンドは `use` で使う（ソースの先頭に `use std::log` などを書く）。
- ソースは、そのパッケージを `use` した台本があるときに、プログラムに入る（REPL の入力は、元のプログラムに入っているソースだけを使う）。プログラムの中のモジュールの名前は、`use` に書くパス（`std::log`）。台本のモジュールの名前と重ならない（language/04-labels-modules.md の 4.2 の衝突の検査のとおり）。`Program::sources` から渡し直したソースのうち、この名前のものは、登録表のソースで置き換える。
- ソースの中の診断（コンパイルのエラー）は、パッケージの誤りである。位置は、パッケージのソースの中の位置（ファイルの名前は `<package:名前>`）。
- `.internal()` は、直前に登録したコマンドを、そのパッケージのソースの中からだけ呼べるものにする。ほかから呼ぶと、コンパイルの診断 `internal_command`（エラー。引数 `name`）。補完（LSP）にも出さない。
- **呼んだ位置**：ソースの中で呼ばれたコマンドの `ctx.caller()`（3.3）は、ソースの外で最も近い呼び出し（`call log::span(…)` を書いた行）。
- **デバッガ**：ソースの中の行では、行イベント（host/09-debug.md の 9.2）を出さない。ブレークポイントもステップも、ソースの中では止まらない。スタック（`call_stack`）には、ソースのラベルのフレームも出る（モジュールは `std::log` のようなパス）。
- セーブの中のフレームは、ほかのラベルと同じく、ソースのラベルを名前で持つ。ソースの中身を変えたら、`RULES_VERSION` を上げる（ロードで `changed_rules` に出る）。

## 3.2 状態スライス

- パッケージの状態は、パッケージごとに 1 つの**状態スライス**（`State`）に持つ。
- 状態スライスは、コアから見ると、「パッケージ名 → （版数、直列化したバイト列）」の汎用の入れ物である。コアは、中身を解釈しない。
- 中身の直列化は、`serde` と `postcard` で行う。パッケージは、`State` に `Serialize` と `Deserialize` を実装する。
- ロードのとき（host/04-save/ の 4.6）：
  - セーブにあって、登録されていないパッケージのスライスは、無視する（`LoadReport::ignored_slices`）。
  - 登録されていて、セーブにないパッケージのスライスは、`State::default()` で補う（`defaulted_slices`）。
  - 版数がセーブと今で違うときは、`migrate` を呼ぶ（`migrated_slices`）。
- 状態は、台本の変数とは別のものである。台本は、問い合わせ型コマンドを通してだけ、状態を読む（language/02-lines.md の 2.2）。

## 3.3 コマンドから見える状態

```rust
reg.effect("audio::bgm", |ctx: &mut Ctx<Audio>, name: String| { ctx.state_mut().bgm = Some(name); });
reg.query("audio::playing", |ctx: &Ctx<Audio>| -> bool { ctx.state().bgm.is_some() });
```

- コマンドの関数は、**自分のパッケージの状態スライス**を、`Ctx<P>` を通して受け取る。副作用型は `&mut Ctx<P>`（`state()`・`state_mut()`）、問い合わせ型は `&Ctx<P>`（`state()`）。書けるのは、自分のスライスだけである。
- ほかのパッケージの状態は、`DEPENDS` に宣言した相手のものだけ、**読める**。`ctx.dep::<Q>()` が、相手の状態への `&` を `Result<&Q::State, CommandError>` で返す。`Q` が `DEPENDS` にないとき（宣言のし忘れ）は、`Err`（実行時エラー）になる。
- 依存の宣言は、パッケージの層を表す。**循環する依存は、作れない**（登録のとき、輪を `DependencyCycle` で断る。3.1）。
- 宣言した相手が、登録済みでも、同じ一括の中にもないときは、登録のエラー（`MissingDependency`）。
- 複数のパッケージにまたがるコマンドは、両方に依存する上位のパッケージに置く。上位のパッケージは、自分のスライスに書き、下位のパッケージのスライスは読むだけである。
- `Ctx<P>` の中身は、状態への参照（自分のスライス、依存先のスライス、永続スライス）と、乱数（下）だけである。時間・ファイルは持たない。
- **乱数**：副作用型の関数は、`ctx.rng()` で、コアの PRNG の主の系列（`Rng`。`range_inclusive(min, max)` など）への `&mut` を借りる。台本の `random`（language/03-statements/ の 3.8）と、同じ系列である。名前つきの系列は `ctx.rng_stream(名前)`（`Result<&mut Rng, CommandError>`）で借りる。乱数つき問い合わせ型（host/02-registry.md の 2.3）の関数は、引数の `Rngs` の `main()`（主の系列）・`stream(名前)`（名前つきの系列。`Result<&mut Rng, CommandError>`）・`main_or_stream(名前)`（名前が空文字列なら主の系列、ほかは名前つきの系列）で借りる。問い合わせ型の関数は、`&Ctx` しか受け取らないので、乱数を使えない（コンパイルエラー）。`range_inclusive` に `min > max` の範囲を渡したときは、`min` を返す。
- **名前つきの系列**：名前ごとに独立した系列。値を作るのは、主の系列と同じ xoshiro256++ である。ある系列で引く回数を変えても、ほかの系列（主の系列を含む）の値は変わらない。
  - 系列は、最初に借りたときに作る。xoshiro256++ の初期状態（`u64` が 4 つ）は、主の系列と同じく、`u64` の種を splitmix64 で広げて作る。種は、`VmConfig::seed`（ロードした VM では、セーブの `rng_seed`。host/04-save/ の 4.3）と名前から、`seed ^ fnv1a64("yomi-rng-stream:" + 名前の UTF-8)` とする（FNV-1a の 64 ビット版。オフセット `0xcbf29ce484222325`、素数 `0x100000001b3`）。
  - 名前は 1〜64 バイト。外れれば、`stream`・`rng_stream` は `Err` を返し、VM は実行時エラー `InvalidRandomStream`（引数 `name`）として返す。1 つの VM で作れる系列は 64 まで。超えると `TooManyRandomStreams`（引数 `limit`）。
  - `Err` は、`CommandFailed` ではなく、上の実行時エラーとして返る（`ctx.interrupted()` の `Err` と同じ扱い。host/02-registry.md の 2.4）。
- **呼んだ位置**：`ctx.caller()` は、コマンドを呼んだ台本の位置 `Caller { module, function, line }`（モジュール、ラベルか `fn` の名前、行）を返す（`&Ctx` からも呼べる）。`call` のブロック（language/04-labels-modules.md の 4.5a）の中では、ブロックを書いたラベル。パッケージのソース（3.1a）の中では、ソースの外で最も近い呼び出しの位置。位置を記録に残すパッケージ（packages/log.md）が使う。
- **時刻**：`ctx.now()` は、ホストが `VmConfig::clock`（host/01-execution.md の 1.9）で渡した時計の今の時刻（`Option<SystemTime>`）。渡していなければ `None`。台本の動きを変えるのに使ってはならない（同じ入力から同じ結果になるように）。記録に時刻を付けるのに使う（`&Ctx` からも呼べる）。
- **合図**：`ctx.cues()`（読む。`&Ctx` からも呼べる）・`ctx.cues_mut()`（書く。副作用型だけ）で、自分のパッケージの合図（3.6）を使う。状態を変えて合図も足すコマンドは、`ctx.state_and_cues_mut()`（`(&mut State, &mut Cues)`）で両方を借りる。
- PRNG の状態（主の系列と名前つきの系列）は、セーブに含める（host/04-save/ の 4.3）。ロールバックで、元に戻る。同じ状態から、同じ順に使えば、同じ値が出る。

## 3.4 スナップショットと状態

- 停止点のスナップショットは、VM の状態と、全パッケージの状態スライスを含む（host/01-execution.md の 1.8）。合図（3.6）は含まない。
- ロールバックのために、スナップショットを履歴に残す。状態スライスは、`State: Clone` の `clone()` で複製する。
- 複製が重い状態（大きな表、画像の情報など）を持つパッケージは、`State` の中で、内容を共有する持ち方（`Rc` など）を使って、`clone()` を軽くする。
- 共有を使った `State` も、直列化（セーブ）は、共有を展開した値として行う。

## 3.5 永続スライス

- パッケージは、`State`（セーブごと）のほかに、`Persistent`（全セーブで共有）を持てる（例：音量の設定）。
- 永続スライスは、永続データ（host/04-save/ の 4.5）に、パッケージ名をキーに、版数と、直列化したバイト列で入る。ロードの規則は、状態スライスと同じ（欠けたら既定値、余分は無視、版数が違えば `migrate_persistent`）。
- コマンドの関数は、`ctx.persistent()`（読む。問い合わせ型でも使える）と `ctx.persistent_mut()`（書く。副作用型だけ）で、**自分のパッケージの**永続スライスを使える。依存先の永続スライスは、読めない。
- 永続スライスは、スナップショットに含めず、ロールバックでも、元に戻らない。
- 永続スライスを書いたことは、コアからホストへ知らせない。ホストは、停止点ごとに `vm.save_persistent()` を呼ぶなど、保存の時機を自分で決める（host/04-save/ の 4.5）。

## 3.6 ホストが状態を読む

- ホストは、停止点（`Yield::Stop`）で、パッケージの状態と合図を読んで、画面などに反映する。入口は、`vm.package_state::<P>()`（`Option<&P::State>`）・`vm.package_cues::<P>()`（`Option<&P::Cues>`）・`vm.package_persistent::<P>()`（`Option<&P::Persistent>`）。`P` が登録されていなければ `None`。
- 一度きりの出来事は、状態と別の「合図」（`Package::Cues`）に入る。合図は、直前の `resume` の後に実行したコマンドが足したものだけを持つ。

```rust
trait Cues: Clone + Default + Send + Sync + 'static {
    fn len(&self) -> usize;          // 合図の数（書いた順の表に使う）
}
impl Cues for () { … }              // 0
impl<T: Clone + Send + Sync + 'static> Cues for Vec<T> { … }   // 長さ
```

- 空にするのは、VM である。**全パッケージについて**、合図を `Default::default()` に戻す。場面は次のとおり。
  - `run`・`resume` の始め（実行を再開する前。`resume` は、入力を検査して受け入れたあと。受け入れられなかった `resume` は、何も変えない）
  - ロード（`Vm::load`）・ロールバック（`Vm::restore`）の直後（停止点の引数を作り直す前）
- 合図は、セーブにもスナップショットにも入らない（同じ入力から同じセーブになる）。ロード・ロールバックの直後は空なので、古い合図は、再生されない。状態（表示中のもの・鳴らしているもの）は、戻る。
- パッケージをまたいだ順（台本で書いた順）は、`vm.cue_order()` で分かる。`CueRef { package, index }`（`package` は `Package::NAME`、`index` は、そのパッケージの合図の中の位置）の列を、足された順に返す。VM は、コマンドの実行の前後で `Cues::len` を比べ、増えた分を記録する。表は、合図と同じ場面で空になる。コマンドが足した合図だけを記録する（途中の合図を消すパッケージには向かない）。
- ホストは、停止点（`Yield::Stop`、または `Yield::End`・`Yield::Returned`）の直後に、`vm.package_cues::<P>()` で合図を読む。次の `resume` の前に、読み終える（`resume` が空にする）。
- ホストは、状態を書き換えない（読むだけ）。書くのは、コマンドだけである。

## 3.7 標準パッケージの状態と合図

- `audio`・`image`・`screen`・`log`・`metrics`（yomi-std）が、合図を使う（packages/audio.md・image.md・screen.md・log.md・metrics.md）。`audio`・`image`・`screen` の合図は `Vec<…Cue>`、`log` の合図は `LogCues`（記録・閉じた区間など）、`metrics` の合図は `MetricsCues`。
- 合図の列の形（型）は、パッケージごとに決める。コアは、型を知らない（型を失わないため）。
- `input` は、状態を持たない。入力の値は、停止型コマンドの戻り値で受ける（packages/input.md、host/02-registry.md の `stop_validated`）。
