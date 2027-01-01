## 1.9 実行の上限

台本の誤り（終わらないループ、終わらない再帰）で、ホストが止まらないように、VM は実行の上限を持つ。

```rust
struct VmConfig {
    max_cost_per_run: Option<u64>,    // 1 回の run の仕事の量（命令と、大きさに応じた加算）
    max_call_depth: u32,              // 台本の呼び出しの深さ（流れごとに数える）
    max_fibers: u32,                  // 同時に生きている流れの数（本流を含む。language/11-stops-fibers/ の 11.4）。既定は 256
    record_fibers: bool,              // 流れの始まりと終わりを `vm.fiber_events()` に記録するか（1.4）。既定は `false`
    start: String,                    // 開始ラベル。`モジュール::ラベル`（モジュールが 1 つなら、ラベルだけでもよい）。既定は `start`。空なら、開始ラベルを持たず、待機中で作る（1.4b）。引数を持つラベルは、`start_label` に引数を渡さないときと同じに、既定値で始める（既定値のない引数があれば `Vm::new` が `arg_count`、ブロックを受け取るラベルは `entry_not_callable`）
    history_limit: usize,             // 停止点の履歴の件数の上限。既定は 200（0 なら記録しない。host/04-save/ の 4.3）
    replay_limit: usize,              // 反復子を持ったまま止まったセーブのための、チェックポイントの後の入力の件数の上限。既定は 10000（host/04-save/ の 4.3）
    seed: u64,                        // 乱数の種。既定は固定の値
    seen_points: Vec<String>,         // 通過済みの停止点（`モジュール::ラベル#id`。`seen` が読む。host/04-save/ の 4.5）
    load_policy: LoadPolicy,          // ロードの方針。`Strict`（既定）か `Lenient`（host/04-save/ の 4.6）
    persistent: Option<Vec<u8>>,      // 永続データ（host/04-save/ の 4.5）。あれば、VM を作る・ロードするときに入れる
    max_value_bytes: usize,           // 1 つの値の大きさ（1.9）。既定は 16 MiB
    max_total_bytes: Option<usize>,   // 変数に保持された値の合計の大きさ（1.9）。既定は `Some(64 MiB)`、`None` は上限なし
    interrupt: Option<InterruptHandle>, // 中断のトークン（1.9a）。`None` なら、VM が自分で作る
    clock: Option<Clock>,             // ホストの時計（下）。`None`（既定）なら、コマンドは時刻を読めない
    step_rate: Option<StepRate>,      // `flow::wait` を固定ステップで数えるときの、毎秒のステップの数（packages/flow.md）。`None`（既定）なら、経過時間で数える。コアは使わず、数えるもの（ホスト・道具）が `vm.step_rate()` で読む。セーブに入らない
    host_data: HostData,              // コマンドに貸す読むだけの資料（下）。既定は空
    contracts: ContractCheck,         // 契約の条件を確かめるか（下）。既定は `Check`
}
```

- **契約**：`ContractCheck`（`#[non_exhaustive]`、`Check`・`Skip`）は、契約の属性（`#[requires]`・`#[ensures]`・`#![invariant]`。language の [3.10](../../language/03-items/10-contracts.md)）の条件を確かめるかを決める。`Check`（既定）は確かめ、偽なら実行時エラー（`requires_failed`・`ensures_failed`・`invariant_failed`。種類は `VmErrorKind::RequiresFailed(Box<ContractBreach>)` など）を返す。`Skip` は条件も `old(…)` も評価しない。条件は実行の結果を変えない式に限られるので、破れないかぎり、どちらでも実行の結果（停止点・セーブ・乱数）は同じ。`yomi run`・`yomi test`・`yomi verify`・REPL・Playground は `Check`。速さを優先するリリースのホストは `Skip` にしてよい。`ContractBreach`（`#[non_exhaustive]`）は、`name`（項目のパス、または `#![invariant]` のモジュールの名前）・`condition`（条件の式の文）・`line`・`col`（条件の属性の位置）・`values`（`Vec<(String, String)>`。条件に関わる値の名前とデバッグの表示）を持つ。 <!-- rule: vm-config.contracts -->

- **時計**：`VmConfig::clock(f)`（`f: impl Fn() -> T + Send + Sync + 'static`、`T: Into<Timestamp>`）で、ホストが時計を渡す（`Clock` はそれを包む型で、`Clone`）。コマンドは `Ctx::now()`（[3.3](../03-packages.md#33-コマンドから見える状態)）で読む。コアと台本は時間を使わず、時計は、コマンドが記録に時刻を付けるためだけに使う（`log`。[packages/log.md](../../packages/log.md)）。台本から読む手段はなく、セーブにも入らないので、時計を渡しても、台本の動きとセーブは変わらない。feature `std` では `SystemTime` が `Into<Timestamp>` なので、ふつうは `VmConfig::default().clock(SystemTime::now)`。 <!-- rule: vm-config.clock -->

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
struct Timestamp { /* UNIX 紀元（1970-01-01T00:00:00Z）からの経過。秒（i64）とナノ秒（u32） */ }
impl Timestamp {
    const UNIX_EPOCH: Timestamp;
    fn from_unix(secs: i64, nanos: u32) -> Option<Timestamp>;  // nanos は 0..1_000_000_000。範囲外は None
    fn from_unix_millis(millis: i64) -> Timestamp;
    fn unix_secs(&self) -> i64;            // 紀元より前は負（床に丸める）
    fn subsec_nanos(&self) -> u32;
    fn unix_millis(&self) -> i64;          // 床に丸める。i64 の範囲で飽和
}
// feature `std` だけ
impl From<SystemTime> for Timestamp;
impl From<Timestamp> for SystemTime;     // SystemTime で表せない時刻ではパニック
```
- **ホストの資料**：`VmConfig::host_data(Arc<T>)`（`T: Any + Send + Sync`）で、ホストが読むだけの資料（大きなマップなど、セーブに入れたくないもの）をコマンドに貸す。型ごとに 1 つで、同じ型を渡すと置き換える。VM を作った後は `Vm::set_host_data(Arc<T>)` で置き換え、`Vm::remove_host_data::<T>()`（`Option<Arc<T>>`）で外す。`HostData` は型ごとの値の表で、`Clone`（複製は値を共有する）。コマンドは `Ctx::host::<T>()`（[3.3](../03-packages.md#33-コマンドから見える状態)）で読む。セーブ・永続データ・指紋には入らない。ロードした VM には、`Vm::load` に渡した `VmConfig` の資料が入る。台本から読む手段はない。 <!-- rule: vm-config.host-data -->

- **仕事の量の上限**：`run` を呼んでから、次の停止点（または `End`）に着くまでの、仕事の量（**コスト**）の合計の上限。超えると、実行時エラー（`CostLimitExceeded`。名前は `cost_limit_exceeded`）。`run` を呼ぶたびに、数え直す。 <!-- rule: limit.cost.per-run -->
- コストは、次の合計である。数えるのは時間ではなく、決まった規則で求める量なので、同じ版の同じ台本・同じ入力なら、環境によらず同じ位置で超える（[1.7](07-determinism.md#17-決定性)）。 <!-- rule: limit.cost.sum -->

| 仕事 | コスト |
| --- | --- |
| バイトコードの命令 1 つ（コマンドの呼び出しも 1 つ） | 1 |
| 値の全体を見る操作（`list` のメソッドの大半、反復子を値として持つ・別の値に入れるときの深さの検査など） | 見る値の大きさ |
| `==`・`!=`・`<`・`cmp` | 小さいほうの大きさ（長さの違う `list`・`map`・`str` どうしの `==`・`!=` は 0） |
| `contains`・`binary_search` | 比べる要素ごとに、`==`・`cmp` と同じ量 |
| `sort`・`sort_by`・`sort_by_key`・`sorted`・`sorted_by`・`sorted_by_key` | `list` の大きさ × ⌈log₂ 要素の数⌉ |
| `chunks`・`windows`・`flatten` | 作った `list` の大きさも |
| `zip`・`enumerate`・`entries`・`chunks`・`windows` で組や `list` を作る | 作った組・`list` の数 ÷ 4 |
| 切り出し（`xs[a..b]`・`xs.get(a..b)`・`s[a..b]`） | 切り出した部分の大きさ |
| `insert`・`remove`・`drain`・`split_off` で、残る要素を動かす | 動かした要素の数 ÷ 64 |
| `str` のメソッド（`contains`・`replace`・`split` など） | 受け手と引数の合計か、結果の、大きいほうの大きさ。結果が `list` なら、その大きさも足す |
| 文字列を作る：`${式}` の埋め込み・連結・`join`、値の文字列への変換、`push_str` で足した部分（共有していた文字列を写したときは、写した部分も） | 作った文字列の大きさと、`list`・`struct` などを変換するときは、その値の大きさ |
| `map` のキーを使う（`m[k]`・`get`・`has`・`insert`・`remove`・`map { … }`・`collect`、`&mut m[k]` を通した読み書き） | キーの大きさ（`int`・`bool`・`char` は 0） |
| 共有していた `list`・`map` を、書き換えのために複製する（`let ys = xs` のあとの `ys.push(…)` など） | 複製した要素の数 ÷ 16 |
| 再帰型・関数の値を含む型の値を、別の値に入れる（深さの検査） | 入れる値の大きさ |
| パッケージのコマンド | 引数と結果の大きさ（`charge_by_size` の印があれば、文字列のバイト数と要素の数 ÷ 16 と比べて、多いほう。[2.4](../02-registry.md#24-登録の書き方)）と、コマンドが `ctx.charge(量)` で足した量 |
| 流れの切り替え | 調べた流れの数（`select`・`join_next` で待つ流れは、待つ相手の数も） |
| `cancel` | 生きている流れの数 |
| `join_next` の腕のある `select` | 待つ相手の数 |
| `broadcast` のチャネルの `send`・`close` | 購読者の数 × 4 |
| 終わった流れ・チャネルのうち、もう使われないものを片づける（ときどき、`spawn`・`select`・`channel()`・`subscribe` の中で行う） | 手札を探した値の数 ÷ 2 と、残した手札の数 × 8 と、調べた流れ・チャネルの数 × 4 |

- 表の「大きさ」は、`str` はバイト数 ÷ 64、ほかの値は、中身の論理の大きさ（下の「値の大きさ」の数え方）÷ 128。`int` の `list` なら、要素の数 ÷ 16 になる。`list` の大きさは、要素の数 ÷ 16 より小さくしない（空の文字列の `list` など）。入れ子の中身も含むので、長い文字列が 3 つの `list` は、短い数が千個の `list` と同じように数える。 <!-- rule: limit.cost.size -->
- 大きさによらずに終わる操作（`len`・`is_empty`・`xs[i]`・`xs.get(i)`・`first`・`last`）は、加算しない。 <!-- rule: limit.cost.constant-time -->
- 割り算は切り捨て。関数を取るメソッド（`map`・`filter` など）は、要素ごとに関数の命令を数えるので、加算はない。ただし、本体が引数のフィールドを読むだけのラムダ式を取る `map`（`xs.map(|p| p.x)`。外の変数を使わないもの）は、関数を呼ばずにフィールドを集めるので、命令 1 つと、要素の数 ÷ 16 を数える。 <!-- rule: limit.cost.rounding -->
- 加算は、その操作を終えたときに足す（コマンドは、呼ぶ前に引数の分、戻ったあとに結果の分。`ctx.charge` は呼んだとき）。足した結果が上限を超えたら、その場で `CostLimitExceeded`。 <!-- rule: limit.cost.when-added -->
- 標準パッケージのコマンドのうち、大きさに比例する仕事をするもの（packages/ の text・json の「コスト」の節）は、`charge_by_size` の印を持つ。 <!-- rule: limit.cost.std-commands -->
- `max_cost_per_run` が `None` のときは、上限なし。流れが複数あるときは、1 回の `run` の中のすべての流れの合計で数える。既定は `Some(50_000_000)`。`fn` の中・ラムダ式の中・`impl Eq`/`Ord` の `eq`・`cmp`、`impl Display` の `fmt`、`impl Iterator` の `next`（[language の 3.6](../../language/03-items/06-traits.md)）の中で実行した命令も数える。1 つの命令の途中で呼ばれたとき（`sort` の比較、`${式}` の埋め込みなど）も同じ。 <!-- rule: limit.cost.none -->
- コマンドの関数の中の時間は、`ctx.charge` で足した分しか数えない。ホストのコマンドの時間の上限は、ホストの責任（中断。[1.9a](#19a-中断)）。 <!-- rule: limit.cost.command-time -->
- **呼び出しの深さ**：`call` の入れ子（コールスタックのフレームの数）と、`fn` の呼び出しの入れ子を合わせた数の上限。`jump` は、フレームを積まない。超えると、実行時エラー（`CallDepthExceeded`）。既定は 256。VM は、`call` も `fn` の呼び出しも Rust の再帰で実行しない（例外は次の項目）ので、上限を上げても、ホストのスタックは溢れない。 <!-- rule: limit.call-depth -->
- **ホストのスタックを使う入れ子**：命令の途中で最後まで実行する `fn`（`map`・`sort_by`・`fold` などに渡した関数、`impl Eq`・`Ord`・`Display`・`Iterator` のメソッド）の入れ子と、反復子から要素を取り出すときの手順の入れ子は、ホストのスタックを使う。それぞれ 128 段まで（設定では変えない）。超えると `CallDepthExceeded`。`max_call_depth` を上げても、この上限は変わらない。`flat_map` の関数が、さらに `flat_map` した反復子を返す再帰も、ここで止まる。128 は、Windows のメインスレッドと wasm32 の既定のスタック（1 MiB）に、最適化したビルドで収まるように決めた数である（いちばん重い形で 1 段が約 5 KB、128 段で約 0.7 MB。x86-64 Linux での実測）。VM は、1 MiB 以上のスタックのあるスレッドで動かす。デバッグビルドは 1 段が約 80 KB で、128 段で約 10 MB になるので、深い再帰のある台本には 16 MiB を用意する。スタックがこれより小さい環境では、`max_call_depth` を下げると `fn` の入れ子は浅くなる。反復子だけの入れ子（1 段が約 1.6 KB）は、下げても 128 段まで進む。 <!-- rule: limit.host-stack -->
- **値の大きさ**：1 つの値の大きさが `max_value_bytes` を超えると、実行時エラー（`ValueTooLarge`）。値を作ったとき（文字列の連結、`list`・`map`・`Option`・`struct`・`enum` を作る・要素を足す・フィールドや要素へ代入する、`range` が作る列など（`range` は、列を作る前に大きさを見る））と、コマンドが値を返したときに検査する。入れ子の値は、中身を含めた大きさで数える（[language の 3.4](../../language/03-items/04-structs-enums.md)）。 <!-- rule: limit.value-bytes -->
- **値の入れ子の深さ**：値の入れ子は 64 段まで（`MAX_VALUE_DEPTH`。スカラーは 1 段。設定では変えない。セーブの読み込みの上限（[4.3](../04-save/03-body.md)）と同じ）。台本が再帰型・関数の値を含む型の値を作る・入れるとき（[language の 4.1](../../language/04-types/01-overview.md)）と、ホストから値が入るとき（コマンドの戻り値、`resume` の入力、`set_var`、デバッガの変数の書き込み）に検査する。超えると、実行時エラー（`ValueTooDeep`。名前は `value_too_deep`、引数 `limit`）。`resume`・`set_var` などでは、VM は変わらない（`BadInput` と同じ扱い）。ホストから入る値の検査は、64 段を超えたところで打ち切るので、ホストが深すぎる値を渡しても、検査でスタックは溢れない。VM の中の値は、いつも 64 段以内なので、値をたどる処理（比較・表示・セーブ・破棄）でホストのスタックは溢れない。`Value::depth_within(limit)` で、ホストも同じ検査ができる。 <!-- rule: limit.value-depth -->
- **反復子の手順の深さ**：反復子の手順（`map`・`filter`・`take`・`chain`・`zip` など、別の反復子から要素を取るもの）の入れ子も、元の反復子を 1 段と数えて 64 段まで。`it = it.map(f)` をくり返すなどして超えると、反復子を作ったところで `ValueTooDeep`。元の `list` の要素の深さとは別に数える。数は、値の入れ子の上限にそろえた。 <!-- rule: limit.iter-depth -->
- **値の合計**：変数（モジュールの変数、ホストが宣言した変数、ラベルと `fn` のローカル変数・引数）に保持された値の大きさの合計が `max_total_bytes` を超えると、実行時エラー（`MemoryLimitExceeded`。名前は `memory_limit_exceeded`）。ただし、`fn`（ラムダ式を含む）の引数のうち、`mut` でも `&mut` でもないものは数えない（呼ばれた側で書き換えられず、呼び出し元が渡した値のままなので。式の途中の値を数えないのと同じ扱いで、新しく作ってそのまま渡した値も、呼ばれた側にいる間は数えない）。合計が増える操作（代入・`let`・更新するメソッド・`for` の進み・呼び出しの引数など）のあとに検査する。実装は、増分で数え、ロードや復元のあとは数え直す。 <!-- rule: limit.total-bytes -->
- **流れとチャネルの分**：手札（`Fiber<T>`・`Sender<T>`・`Receiver<T>`）のあるチャネルは、1 本につき 128 と、中で待っている値の大きさを、値の合計に入れる。終わった流れの戻り値は、その手札が残っている間、流れが終わるときの検査でだけ合計に入れる。どの値も手札を持たないチャネルと流れは、上限を超えそうになったときに片づけるので、作って捨てることを何度くり返しても上限には当たらない。ただし、`map` などに渡した関数の中では片づけない。 <!-- rule: limit.total-bytes.fibers -->
- 値の大きさは、環境によらない**論理の大きさ**で数える（実際のメモリの使用量ではない）。内容を共有する値（`Rc` など）も、共有を数えず、別々のものとして数える。
  - `int`・`float`・`bool`・戻り値なし：8 <!-- rule: limit.size.scalars -->
  - `str`：24 + UTF-8 のバイト数 <!-- rule: limit.size.str -->
  - `list<T>`：24 + 要素の大きさの合計 <!-- rule: limit.size.list -->
  - `Option<T>`：`None` は 8、`Some(x)` は 8 + `x` の大きさ <!-- rule: limit.size.option -->
  - `struct`・`enum` の値：24 + フィールド（引数）の大きさの合計 <!-- rule: limit.size.struct-enum -->
  - `map<K, V>`：24 + (キーの大きさ + 値の大きさ) の合計 <!-- rule: limit.size.map -->
  - `Iter<T>`：24 + 手順（別の反復子から要素を取るもの）ごとに 24 + 残りの要素と、手順の関数が捕まえた値の大きさの合計。`it.chain(it)` のように同じ反復子を 2 度使えば、2 つ分を数える <!-- rule: limit.size.iter -->
- `max_total_bytes` が `None` のときは、上限なし。既定は、`max_value_bytes` が 16 MiB、`max_total_bytes` が 64 MiB。 <!-- rule: limit.total-bytes.default -->

## 1.9a 中断

別のスレッドから、実行中の `run` を止める手段。仕事の量の上限（[1.9](#19-実行の上限)）と違い、どこで止まるかは決まらない（環境と時間による）。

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

- VM は、トークンを 1 つ見る。`VmConfig::interrupt` で渡せば、それを見る（複数の VM で、1 つのトークンを共有できる）。渡さなければ、VM が自分で作る。`Vm::load` も、`VmConfig` に従う。`restore` は、トークンを替えない。 <!-- rule: interrupt.token -->
- `run` の間、VM は、次の**確認点**でトークンを見る。中断が求められていれば、実行時エラー `Interrupted`（コード `interrupted`）を返す。
  - `run` を始めたとき。 <!-- rule: interrupt.checked.run-start -->
  - 命令を実行している間、一定の命令数ごと（間隔は実装が決め、1024 命令以下）。`fn` の中も含む。 <!-- rule: interrupt.checked.instructions -->
  - 1 つの命令が反復子から要素を取り出している間、要素を 1 つ取り出すごと（`it.count()`・`nth`・`skip` など、台本の関数を呼ばないものも）。 <!-- rule: interrupt.checked.iterator -->
  - 副作用型・問い合わせ型のコマンドの関数から戻ったとき。 <!-- rule: interrupt.checked.command-return -->
- 停止点で止まっている VM は、トークンを見ない。止まっている間に中断を求めたときは、次の `run` の始めで `Interrupted` になる。 <!-- rule: interrupt.not-while-stopped -->
- 中断の求めは、VM が `Interrupted` を返しても、取り消されない。ホストが `reset` を呼ぶまで、そのトークンを見る VM の `run` は、すべて `Interrupted` になる（共有したトークンで、まとめて止められる）。 <!-- rule: interrupt.request-stays -->
- `Interrupted` のあとの VM は、ほかの実行時エラーのあとと同じ（[1.5](05-errors.md)）。ホストは、`reset` してから、スナップショットから `restore` して続ける。 <!-- rule: interrupt.vm-after -->
- コマンドの関数は、`Ctx` から中断の求めを読める（[2.4](../02-registry.md#24-登録の書き方)）。長い処理の途中で求めを見つけたら、`CommandError::interrupted()` を返す。VM は、これを `CommandFailed` ではなく、`Interrupted` として返す。 <!-- rule: interrupt.ctx -->
- **持たないもの**：コアは、時間の期限を持たない。期限は、ホストが見張りのスレッドなどで時間を測り、期限が来たら `interrupt` を呼ぶ（[1.10](10-time-io.md)）。
- 中断は、決定性（[1.7](07-determinism.md#17-決定性)）の外にある。中断で止まった `run` は、エラーを返すだけで、停止点の履歴・セーブ・スナップショットには、何も残さない。 <!-- rule: interrupt.outside-determinism -->
- `Repl`（[7.8](../07-repl/08-core-api.md)）も、同じトークンを持つ（`repl.interrupt_handle()`）。中断は、ほかの実行時エラーと同じく、その入力を取り消す。 <!-- rule: interrupt.repl -->
