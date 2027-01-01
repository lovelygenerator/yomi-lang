## 4.6 ロード

```rust
struct LoadReport {
    resolved_by: ResolvedBy,         // Id / Hash / Similar / Gap / LabelStart。停止点とフレームの解決のうち、最も弱いもの（フレームは、`Id`・`Hash`・`Gap`）
    added_vars: Vec<Name>,           // 既定値で補った変数（`save var`）
    removed_vars: Vec<Name>,         // 台本から消えていて、捨てた変数（`save var`）
    type_changed_vars: Vec<Name>,    // 型が変わっていた変数（`save var`。ラベルの先頭へ戻る）
    changed_types: Vec<Name>,        // 宣言が変わり、合わせられなかった `struct`・`enum`（`モジュール::型名`。それを含む型も）
    adapted_types: Vec<Name>,        // 宣言が変わり、値を今の形に合わせた `struct`・`enum`（下の「型の形の合わせ方」）
    type_changed_locals: Vec<Name>,  // 型が変わっていたローカル変数（`モジュール::ラベル::変数`。ラベルの先頭へ戻る）
    ignored_slices: Vec<Name>,       // 登録されていないので無視した状態スライス（パッケージ名）
    defaulted_slices: Vec<Name>,     // セーブになかったので、既定値にした状態スライス
    migrated_slices: Vec<Name>,      // `migrate` を通した状態スライス
    changed_rules: Vec<Name>,        // 規則の版が、セーブしたときと違うパッケージ
    from_schema_version: u32,        // セーブのスキーマの版（4.3）
    to_schema_version: u32,          // 台本のスキーマの版
    package_schema_versions: Vec<PackageSchemaVersion>, // ルートのほかのパッケージの版（移行の順。下）
    migrated_vars: Vec<Name>,        // `migrate` で変換した変数（`save var`。`rename` した変数は、新しい名前）
    migrate_failed_vars: Vec<Name>,  // `migrate` の変換が失敗し、`Lenient` で初期値にした変数（ラベルの先頭へ戻る）
    persistent: Option<PersistentReport>,   // `VmConfig::persistent_data` を渡したときの、永続データの報告
    replay: Option<ReplayResult>,    // 再生の記録（4.3 の `replay`）を持つセーブのときだけ。再生の結果（下の「再生」）
    fibers: Vec<(FiberId, FiberLoad)>, // `position` の流れのほかの流れの、ロードの結果（番号の順。下の「ファイバー」）
}

struct PackageSchemaVersion {
    package: String,     // パッケージの名前
    from: Option<u32>,   // セーブの版（セーブにそのパッケージがなければ None）
    to: u32,             // プログラムの版
}

enum FiberLoad {
    Resolved(ResolvedBy),  // 位置が見つかった
    Restarted,             // 位置が見つからず、始めたラベルの先頭から、保存した引数で始め直した（本流は、今のラベルの先頭から）
    Cancelled,             // 始めたラベルが消えた・引数が合わないので、取り消した
}

enum ReplayResult {
    Replayed { inputs: u32 },                  // 保存した停止点まで戻した（再生した入力の数）
    Checkpoint { reason: ReplayFallback },     // チェックポイントへ戻した
}

enum ReplayFallback {
    Truncated,            // 入力が `replay_limit` を超えて、捨てられていた
    CheckpointLost,       // チェックポイントの停止点が台本で見つからない（ラベルの先頭へ戻った）
    Diverged { at: u32 }, // `at` 番目（0 から）の入力が合わない（違う停止点に達した・値を受け付けない）
    Error,                // 実行時エラー・上限
    StateDiffers,         // 保存した停止点に達したが、状態がセーブと違う
}
```

### ロードの順序

`Vm::load` は、次の順に進む。どこで失敗しても、`LoadError` を返し、渡されたバイト列も既存の VM も変わらない。

1. ヘッダ・フッタの検査（[4.2](02-structure.md) の「ロードの検査」の 1〜7）。古い形式の版数なら、版数ごとの変換を順に通す（[4.2](02-structure.md) の「互換」）。スキーマ表を読み、整合を確かめる（[4.3](03-body.md)）。
2. スキーマの版の検査。ペイロードを、保存したスキーマ表の型で読む。スキーマの比較・移行（下の「スキーマの検査と移行」。メモリ上で行う）。
3. パッケージのスライスの復元（`migrate`。[4.6](#46-ロード) の「スライス」）。
4. 位置の解決（[4.4](04-position.md)）。
5. VM の復元（停止点の引数を戻す）。

### ファイバー

- 位置の解決（[4.4](04-position.md)）と停止点の引数を戻すことは、流れごとに行う。`position` の流れは今までどおりで、結果は `resolved_by` に出る。`position` の流れが本流でなく、ラベルの先頭へ戻るときは、その流れを始めたラベルの先頭から、保存した引数で始め直す。本流がラベルを始め直すときの決まりは、下の「位置を失ったとき」。始めたラベルから始め直せないとき（ラベルが消えた・引数が合わない）は、その流れを取り消し（`LoadReport::fibers` に `Cancelled` で出る）、残りの流れから、`run` と同じ決まりで次の流れを選ぶ。選ばれた流れが停止点で止まっていれば、VM はそこで止まっていて、`resolved_by` はその流れの解決のしかたになる。どの流れも進めないときは、本流を今のラベルの先頭から始め直す。 <!-- rule: load.fibers.per-flow -->
- ほかの流れ（[4.3](03-body.md) の `flows`）は、`LoadReport::fibers` に結果を出す。位置が見つからない・要る変数を戻せない・コールスタックが合わない・停止点の引数を作り直せないときは、その流れだけを、始めたラベルの先頭から保存した引数で始め直す（`Restarted`。まだ動いていない流れになり、次の `run` で動く）。始めたラベルが消えた・引数の型が合わない・引数の関数の値が見つからないときは、その流れを取り消す（`Cancelled`。手札の `join` は `Err(JoinError::Cancelled)`）。本流の位置が見つからないときは、今のラベルの先頭から始め直す。 <!-- rule: load.fibers.report -->
- 流れを始め直すときは、**やり直す区間で始めた流れ**を取り消す（残すと、先頭からもう一度始めたものと二重になるため）。`LoadReport::fibers` に `Cancelled` で出る。
  - 本流では、今のラベルに入ってから始めた流れ（そこから `call` したラベルで始めたものを含む）。前のラベルと、呼び出し元のラベルで始めた流れは残す。 <!-- rule: load.fibers.restart.main -->
  - ほかの流れでは、その流れが始めたものすべて。 <!-- rule: load.fibers.restart.other -->
  - 取り消す流れが始めた流れも取り消す。途中の流れがもう終わっているときは、それを始めた流れが始めたものとして数える。 <!-- rule: load.fibers.restart.descendants -->
  - 取り消した流れの `defer` は動かさない。手札の `join` は `Err(JoinError::Cancelled)`。 <!-- rule: load.fibers.restart.no-defers -->
- `join`・`recv` で待っている流れは、その位置を、`call` の行と同じく `calls` で探す。`send` で待っている流れが送る値の関数の値が見つからないときは、その流れを始め直す。チャネル（[4.3](03-body.md) の `channels`）は、中身と閉じたかをそのまま戻す。 <!-- rule: load.fibers.wait-position -->
- 停止点の引数を戻すのは、すべての流れを元の位置に置いてからである。作り直すとき、引数の中の `h.is_done()` は、流れの今の状態を返す。 <!-- rule: load.fibers.args-after-placing -->

### 再生

本体に `replay`（[4.3](03-body.md) の「再生の記録」）があるセーブは、次の順に読む。

1. `checkpoint` を、このロードの手順（マジックの検査を除く 2〜5）で読む。`LoadReport` の `replay` 以外の欄は、このロードのもの。エラーなら、`LoadError` を返す。
2. `truncated` が真なら、チェックポイントへ戻す（下の 5）。`entry` がなく、チェックポイントの停止点で止まれなかった（`LabelStart`）ときも、そのまま返す（`CheckpointLost`）。
3. **再生**：`entry` があれば、そのラベルを引数で始める。止まっていなければ、次の停止点まで実行する。`inputs` の 1 件ごとに、`ran` が真なら次の停止点まで実行し、`fiber` の流れが止まっている停止点の `hash` を比べ、同じなら、`host_vars` を `set_var` で書いてから、`ret` でその流れを再開する（`resume_fiber`）。最後の入力の後で、次の停止点まで実行する。ホストには、`Yield` を返さず、ホストのコードを呼ばない（副作用型・問い合わせ型のコマンドは、今までどおり VM の中で呼ぶ。ただし、`.skip_on_replay()` を付けて登録した副作用型のコマンドは呼ばない。[2.3](../02-registry.md#23-コマンドの種類)・[2.4](../02-registry.md#24-登録の書き方)）。仕事の量・呼び出しの深さ・合計メモリの上限は、`run` と同じに数える。
4. 達した停止点の状態を、本体と比べる。複数の流れが止まっているときは、セーブしたときの `current` の流れを前に出してから比べる（どの流れを前に出すかはホストが選び、入力の記録には入らないため）。比べるのは、位置（モジュール・ラベル・`hash`）、ローカル変数とコールスタック（反復子を含む型の変数と、`held` を除く）、ほかの流れ（[4.3](03-body.md) の `fibers`。指紋を除く）、`blocks`・`host_entry`、乱数（`rng`・`rng_seed`・`rng_streams`）、状態スライス、入ったラベルと選ばれた `once`、両方にあって型の同じ `save var`・`Kind::Save` の変数。すべて同じなら、ロードは成功する（`Replayed`）。VM は、反復子を持ったまま、保存した停止点で止まっている。
   - 履歴は、本体の `history` にする（再生の間の記録は使わない）。 <!-- rule: load.replay.history -->
   - 再生の間の `persistent var`・`Kind::Persistent` の変数・永続スライス・通過済みの停止点への書き込みは、再生の前の値に戻す（最初に通ったときに入っている）。再生の間に読むのは、ロードの時点の値なので、チェックポイントの後で変えた永続データで分かれる台本は、4 で合わなくなり、チェックポイントへ戻る。戻したあとで、停止点の引数を、ロードと同じ決まりで戻す。 <!-- rule: load.replay.persistent-writes -->
   - 全パッケージの合図を空にする。 <!-- rule: load.replay.cues -->
5. **チェックポイントへ戻す**：3・4 で `hash` が合わない・入力が足りない・余る・値を受け付けない・実行時エラー・上限・状態が違うときは、再生をやめ、1 で読んだ VM を返す（`Checkpoint`）。チェックポイントが停止点なら、その停止点で止まっている。`entry` なら、そのラベルを引数で始めた所（止まっていない。`resolved_by` は `LabelStart`。ホストは `vm.run()`）。`LoadPolicy` によらない。

- 再生は、台本を直したあとでも行う。合っていれば、保存した停止点へ戻り、合わなければ、矛盾のないチェックポイントへ戻る。 <!-- rule: load.replay.after-edit -->
- ロードした VM は、チェックポイントと入力を引き継ぐ（再生のときに記録し直す）。そのまま再びセーブできる。 <!-- rule: load.replay.carried -->

### ロードの方針（`LoadPolicy`）

```rust
enum LoadPolicy { Strict, Lenient }      // 既定は Strict
```

- `VmConfig::load_policy` で選ぶ（[1.9](../01-execution/09-limits.md#19-実行の上限)）。`Vm::load`、`Vm::new`（`persistent_data` を渡したとき）、`load_persistent` に効く。 <!-- rule: load.policy.where -->
- スキーマが合わない（下）とき、`Strict` は、`LoadError` を返す。`Lenient` は、その変数を台本の初期値にし、位置をラベルの先頭へ戻して、続行する（報告に出す）。 <!-- rule: load.policy.schema -->
- `Strict` でも `Lenient` でも変わらない扱いは、「スキーマの検査と移行」に書く。 <!-- rule: load.policy.common -->

### 位置を失ったとき

直した台本では、戻れるときだけ戻り、戻れないときは失敗として知らせる。作った値で続けない。

ある流れが**位置を失う**とは、その流れを保存した位置に置けないことをいう：停止点かフレームの解決がラベルの先頭になる（[4.4](04-position.md) の `LabelStart`）、要る変数を戻せない（下の「ローカル変数の合わせ方」）、停止点の引数を作り直せない、流れを始め直す・取り消す（上の「ファイバー」の `Restarted`・`Cancelled`）。この節と [4.4](04-position.md) で「ラベルの先頭へ戻す」「始め直す」と書いた所は、すべて次の決まりに従う。

- **`Strict`**：推した位置（[4.4](04-position.md) の `Similar`・`Gap`。停止点のものも、フレームの呼び出しの位置のものも）も、位置を失ったものとする。成功するのは、すべての流れの位置が `Id` か `Hash` で見つかったときだけである（本文を直した行と、引数や呼び出し先の書き方を直した `call` は、安定 ID があれば `Id` で見つかる。[台本DSL の 1.4](../../dsl/script/01-lines.md#14-安定-id)）。どれかの流れが位置を失うときは、`LoadError`（`PositionLost`。最初のその流れのラベル `モジュール::ラベル` を持つ。原因が変数なら、その名前も持つ。[4.8](08-errors.md)）。再生（上）でチェックポイントへ戻すことは、位置を失うことに数えない（チェックポイントを読むときに位置を失えば、`PositionLost`）。 <!-- rule: load.lost.strict -->
- **`Lenient`**：推した位置（`Similar`・`Gap`）は受け入れ、`resolved_by` に出す。位置を失った流れは、次のように始め直し、`LoadReport` に出す（`resolved_by` は `LabelStart`、ほかの流れは `fibers`）。 <!-- rule: load.lost.lenient -->
  - **本流**：止まっていたラベルから、コールスタックを呼び出し元へ順にたどり、**宣言した既定値だけで始められる**最初のラベルを、先頭から始め直す。始められるのは、引数がないか、すべての引数に既定値があり、ブロックを受け取らないラベル（[language の 10.5](../../language/10-labels.md#105-開始位置) の開始ラベルと同じ条件）。引数は宣言した既定値にする。型の既定値で引数を作ることはしない。 <!-- rule: load.lost.main -->
    - コールスタックが解決できているとき（[4.4](04-position.md)）は、選んだラベルより外のフレームを残す。始め直したラベルの `return` は、元の呼び出し元へ戻る。ブロックを実行している途中のセーブ（[4.3](03-body.md) の `blocks`）では、残さない。 <!-- rule: load.lost.main.keep-frames -->
    - 残せないときは、コールスタックを捨てる。このときは、戻り値のないラベルだけを選ぶ（値つきの `return` が、呼び出し元なしで実行されることはない）。 <!-- rule: load.lost.main.drop-frames -->
    - 選べるラベルがなければ、`LoadError`（`PositionLost`）。 <!-- rule: load.lost.main.none -->
  - **本流でない流れ**：始めたラベルの先頭から、保存した引数で始め直す。始め直せなければ取り消す（上の「ファイバー」）。 <!-- rule: load.lost.other -->
  - 始め直しで捨てたローカル変数（始め直したラベルと、そのために取り消した流れのもの）が持っていた手札は、次のようになる。ファイバーの手札は、取り消した流れのものになる（`join` は `Err(JoinError::Cancelled)`）。チャネルは、送り口がその捨てた変数にしかなかったものを閉じる（その受け口で待っていた流れは、`None` を受け取って進む）。送り口が、ほかの流れ・モジュールの変数・チャネルの中の値に残っているチャネルは、閉じない。 <!-- rule: load.lost.handles -->
  - 始め直す前に行った `save var` への書き込みは残る。先頭から停止点までの書き込みは、もう一度起きる。 <!-- rule: load.lost.writes -->

### ローカル変数の合わせ方

台本を直したあとのロードは、止まった所の後で読むローカル変数だけを合わせる。後で読まない変数は、足しても、消しても、型を変えても、位置を保つ。

```
label start {
    let gold = 10
    いらっしゃい。 #greet      // ここで止まったセーブ
    let price = 3              // 後から足しても、位置を保つ
    ${gold - price} G 残った。
}
```

`price` の行を `#greet` の前へ移すと、`price` は後で読む変数になる。セーブに値がないので、位置を失う。

**要る変数**は、流れが止まっている所から後に、書き換えられる前に読まれうるローカル変数である。今の台本から、コンパイラが決める。どの経路で読むかは区別しない（条件の片方でだけ読む変数も、要る変数である）。

- 要る変数を数え始める所は、停止点では、その引数を求め始める所（ロードは引数を作り直すため）。`call` の行と、`join`・`recv`・`send`・`select`・`yield` で待っている行では、その行の次。 <!-- rule: load.locals.from -->
- `call` のブロックを実行している途中では、ブロックの中で読む変数と、`call` から戻ったあとで読む変数の両方が要る。 <!-- rule: load.locals.block -->
- 効いている `defer` の本体が読む変数も要る（待っている流れが取り消されると動くため）。 <!-- rule: load.locals.defer -->
- 要る変数のすべてについて、名前の同じ、値の入っていた変数（[4.3](03-body.md) の `held` が 1）がセーブにあり、値が今の型に合えば、その値を戻して位置を保つ。 <!-- rule: load.locals.needed -->
- 要る変数が 1 つでも戻せなければ、その流れは位置を失う。 <!-- rule: load.locals.needed-missing -->
- 同じ名前の変数がいくつか見えるときは、宣言の順に（外側から）対応させる。数が違えば、戻せない。 <!-- rule: load.locals.shadowed -->
- `for` の隠し変数は、止まっている所を囲む `for` の、外側からの順に対応させる。囲む `for` の数が違えば、戻せない。 <!-- rule: load.locals.for -->
- 要らない変数は、名前・個数・型が合えば値を戻し、合わなければ型の既定値にする（`Vm::variables()` などで見える値）。位置は失わない。 <!-- rule: load.locals.not-needed -->
- セーブの変数のうち、チャネルの送り口（`Sender<T>`）を持つものは、後で読まなくても、名前と型の合う変数が今の台本になければ、位置を失う。送り口がなくなるとチャネルが閉じ、受け口で待つ流れの動きが変わるためである。 <!-- rule: load.locals.sender -->
- `#[ensures]` のための隠し変数は、要る変数に数えない。戻せなければ、そのフレームの `#[ensures]` は確かめない。 <!-- rule: load.locals.contract -->
- `held` が 0 の変数を持つセーブは、ラベルのすべてのローカル変数が、名前・型・個数で合うときだけ位置を保つ。値が入っていたかが分からないので、`let` を止まった所の前へ移した台本では、その変数は型の既定値になる。 <!-- rule: load.locals.held-unknown -->
- **補足**：反復子を持ったまま止まったセーブは、再生（上）で状態のすべてを比べるので、変数を足した台本では、チェックポイントへ戻ることがある。

### スキーマの検査と移行

保存したスキーマ（[4.3](03-body.md)）と、台本の現在のスキーマを、変数ごとに比べる。対象は、`save var` とホストが宣言した `Kind::Save` の変数（永続データでは `persistent var` と `Kind::Persistent` の変数）である。ローカル変数は、スキーマに含めない（下）。

1. **版の検査**。パッケージ（ルートのパッケージと、`CompileOptions::package` で渡したパッケージ。[language の 14.6](../../language/14-migrate.md#146-ホストrustへの渡し方)）ごとに、セーブの版を `s`、台本の版を `v` とする。セーブに版のないパッケージ（後から足した依存）は検査せず、移行もしない（その変数は初期値になる。下の「追加された変数」）。
   - `s` > `v`：`LoadError`（`SaveFromNewerVersion`）。古い台本での、新しいセーブの読み込み（ダウングレード）はしない。 <!-- rule: load.schema.newer -->
   - `s` < 台本の `min_save_version`（[language/14-migrate.md](../../language/14-migrate.md)。書かれていなければ 1）：`LoadError`（`SaveVersionUnsupported`）。 <!-- rule: load.schema.too-old -->
   - どちらも、`LoadPolicy` によらない。ルートのほかのパッケージの版のときは、誤りがそのパッケージの名前を持つ（`package`。ルートは `None`）。 <!-- rule: load.schema.policy-independent -->
2. **移行**。パッケージごとに、依存されるパッケージを先に（`CompileOptions::package` で渡した順。CLI は依存の順に渡す）、最後にルートのパッケージを、移行する。パッケージの移行は、そのパッケージの変数（名前がパッケージの名前で始まる変数。ルートのパッケージでは、ほかのパッケージのものでない変数と、ホストが宣言した変数）だけに適用する。ほかのパッケージの型の値は、そのパッケージの今の形として扱い、形の違いは値を合わせる（下の「型の形の合わせ方」）。ローカル変数・コールスタックの値の型の文（`convert type` など）は、ルートのパッケージのものだけを適用する。`s` < `v` のとき、`migrate s+1`、`migrate s+2`、…、`migrate v` を、この順に、保存した変数の集まりに適用する（[language/14-migrate.md](../../language/14-migrate.md)）。版 `K` の `migrate K` は、次の順に行う。`migrate` のない版は、文のない版として進む。
   - 始める前に、`rename fn`・`rename label`（[language の 14.4](../../language/14-migrate.md#144-migrations-モジュール)）を、版 `s+1` から順にたどり、セーブ（永続データ）の中の名前を、最後に行き着く名前に 1 度だけ変える。変えるのは、関数の値（ラムダ式の値の、書かれている `fn`・ラベルの名前を含む）とラベルの値、位置・`frames`・`flows` のラベル、指紋（`prints`）・`visited`・`once_done`・履歴のラベル、永続データの通過済みの停止点のラベルである。停止点と `call` の行の `hash` は変えないので、名前を書いた行は、[4.4](04-position.md) の突き合わせで探す。 <!-- rule: load.migrate.renames -->
   1. 変数の文（`rename`・`convert`・`drop`）を、その変数に適用する。
   2. 型の文（`convert type`・フィールドとバリアントの `rename`・`drop`）を、変数の文で扱わなかった変数の中の、その型の値に適用する（入れ子の値も）。
   3. ほかの `struct`・`enum` の値を、版 `K-1` の形から版 `K` の形へ合わせる（下の「型の形の合わせ方」）。版 `K` の形は、凍結スキーマ `vK`（最新の未リリースの版では、現在の台本）の宣言である。
   - 最初の版 `s+1` の旧い形は、セーブのスキーマ表の型表の宣言である。`convert` を通した変数と、`rename` した変数は、`migrated_vars` に出る。 <!-- rule: load.migrate.old-shape -->
3. **比較**。移行したあとの各変数を、台本の宣言と比べる。比べるのは、**展開した型**である（`struct`・`enum` は、宣言の形で置き換える。再帰する型は、2 回目の出現を名前のままにする）。`struct`・`enum` の宣言が変わっているときは、値を今の形に合わせる（下の「型の形の合わせ方」。`s` = `v` のときも行う）。合わせられた型は `adapted_types` に出し、その型を含む変数は、型が同じ変数として扱う。合わせられない型は `changed_types` に出し、その型を含む変数は、型が違う変数になる。
   - 台本にあって、セーブにない変数：台本の初期値（ホストが宣言した変数は、登録した初期値）で補う（`added_vars`）。 <!-- rule: load.vars.added -->
   - セーブにあって、台本にない変数：捨てる（`removed_vars`）。 <!-- rule: load.vars.removed -->
   - 型が同じ変数：そのまま使う。 <!-- rule: load.vars.same-type -->
   - 型が違う変数（**スキーマの不一致**）：`Strict` は、`LoadError`（`SchemaMismatch`）。`Lenient` は、その変数を台本の初期値にし、位置をラベルの先頭へ戻す（`type_changed_vars`・`changed_types`）。 <!-- rule: load.vars.type-changed -->
4. **`convert` の実行時エラー**（0 による割り算・整数の桁あふれなど）：`Strict` は、`LoadError`（`MigrateFailed`）。`Lenient` は、その変数を台本の初期値にし、位置をラベルの先頭へ戻す（`migrate_failed_vars`）。

- `SchemaMismatch` は、不一致の変数を**すべて**持つ。1 件は、変数の名前・保存した型・台本の型（どちらも展開した型）である。`MigrateFailed` も、失敗した変数をすべて持つ。 <!-- rule: load.schema.all-mismatches -->
- **ホストが宣言した変数**（`Kind::Save`・`Kind::Persistent`）は、台本の変数と同じに扱う。凍結スキーマに入り（[language の 14.3](../../language/14-migrate.md#143-凍結スキーマ)）、`migrate` で `パッケージ名::変数名` として扱え、型が違えば `LoadPolicy` に従う。報告の名前は `パッケージ名::変数名`。状態スライスの移行は、パッケージの `migrate`（[3.2](../03-packages.md#32-状態スライス)）が行う。 <!-- rule: load.schema.host-vars -->
- **近道**：ヘッダのスキーマの版が台本の版と同じで、スキーマのハッシュが今のプログラムのハッシュ（`Program::save_schema_hash()`。永続データは `persistent_schema_hash()`）と同じなら、保存したスキーマ表は今のものと同じなので、型の比べ合わせと型の形の合わせ方を省く（結果は省かないときと同じ）。値が型に合うかは、ハッシュによらず確かめる（合わなければ `Corrupt`）。 <!-- rule: load.schema.shortcut -->
- **ローカル変数**は、スキーマに含めない。停止点の後で要る変数を戻せないときは、その流れは位置を失う（上の「ローカル変数の合わせ方」）。 <!-- rule: load.locals.not-in-schema -->
- ロードしたあとのセーブ（`vm.save()`）は、台本の現在のスキーマで書かれる。変換後のセーブを元のファイルに書き戻すかどうかは、ホストが決める。コアは、渡されたバイト列に書かない。ロードの前にバックアップを取りたいホストは、元のバイト列を保っておく。 <!-- rule: load.resave-schema -->

- ロードの直後に、全パッケージの合図（[3.6](../03-packages.md#36-ホストが状態を読む)）を空にする（セーブに入っていた合図は、再生されない）。 <!-- rule: load.cues-cleared -->
- 待機中のセーブ（[4.3](03-body.md) の `idle`）をロードすると、VM は待機中（[1.4b](../01-execution/04-run-resume.md#14b-待機中ラベルを始めるラベルへ移るfn-を呼ぶ)）になる。位置は解決しないので、`resolved_by` は `Id`。 <!-- rule: load.idle -->
- ロードに成功すると、VM は、復元した停止点で止まった状態になる。ただし、`Lenient` で、解決のしかたが `LabelStart`（上の「位置を失ったとき」）のときは、停止していない。`vm.current()` は `None`（`vm.is_stopped()` は偽）で、ホストは `vm.run()` で、ラベルの先頭から実行する。ホストは、`vm.current()` で、その停止点の `Yield` を得て、通常の停止点と同じように処理し、`resume` する。 <!-- rule: load.stopped-state -->
- **変数の互換**：台本の宣言を調べる。対象は `save var` と、ホストが宣言した `Kind::Save` の変数と、ローカル変数である（`persistent var` と `Kind::Persistent` の変数は、[4.5](05-persistent.md)）。`added_vars` などには、ホストが宣言した変数も、`パッケージ名::変数名` で入る。
  - 台本に追加された変数は、既定値で補う（`added_vars`）。 <!-- rule: load.compat.added -->
  - 台本から消えた変数は、捨てる（`removed_vars`）。`save var` を `persistent var` に変えたときも、セーブの値は捨てる。 <!-- rule: load.compat.removed -->
  - 型が変わった変数（`migrate` で直らないもの）は、`LoadPolicy` に従う（上の「スキーマの検査と移行」）。関数の値が名前で指す `fn` が、いまの台本にないか、型（引数と戻り値）が違うときも、その変数は型が変わったものとして扱う。手札（`Fiber<T>`・`Sender<T>`・`Receiver<T>`）も、終わった流れの戻り値・動いている流れのラベルの戻り値の型・チャネルの要素の型が、いまの `T` と合わないか、チャネルの中の関数の値が見つからないときは、型が変わったものとして扱う。`Lenient` では、位置を、ラベルの先頭へ戻し、その変数を台本の初期値にする（`type_changed_vars`）。`struct`・`enum` の宣言が変わったときは、上の「型の形の合わせ方」で合わせられなければ、その型（と、それを `list`・`Option`・ほかの型の中に含む型）の値を持つ変数を、型が変わったものとして扱い、変わった型は `changed_types` に出る。保存した値が、いまの型に合わないとき（壊れている）は、`LoadPolicy` によらず、`LoadError`（壊れている）。 <!-- rule: load.compat.type-changed -->
  - `for` は、隠しのローカル変数（回す列のコピーと次の位置。名前は `$` で始まる）に状態を持つので、ループの途中のセーブもローカル変数として保存・復元される。隠し変数は、`Vm::variables()`・CLI の `:vars` の表示と `type_changed_locals` に出ない。 <!-- rule: load.compat.for-hidden-locals -->
  - ローカル変数は、上の「ローカル変数の合わせ方」で合わせる。要る変数を 1 つでも戻せないときは、位置を失う。`type_changed_locals` に出るのは、現在のラベルと、コールスタックの各フレームのラベルの、要る変数で、名前が同じで型が変わったものだけである。停止点の引数を再評価できないときも、位置を失う。 <!-- rule: load.compat.locals -->
- **戻り値を受ける停止点**：停止点が `let 名前 = @コマンド(…)`・`名前 = @コマンド(…)` のとき、ロードのあとの `resume` の値も、同じ変数に入る（位置は、停止点の ID・指紋の突き合わせから決まる）。位置を決められず、ラベルの先頭へ戻るときは、その `let`・代入を、最初から実行し直す（変数は、ラベルの先頭からの実行で、また受ける）。 <!-- rule: load.result-binding -->
- **停止点の引数を戻す**：ロードは、停止点の引数と `choice` の選択肢の一覧を、保存したときのまま、セーブの `shown`（[4.3](03-body.md) の「停止点が見せていたもの」）から戻す。止まったあとにほかの流れが変数を変えていても、`history_limit` が 0 でも、見せるものは変わらない。乱数は、保存したときの状態から続ける。 <!-- rule: load-shown.same -->
  - `choice` の答えは、戻した一覧の番号で受ける。 <!-- rule: load-shown.choice -->
  - 本文と選択肢の文を変えずに、それらが使う `fn` や選択肢の `if` だけを直したときも、保存したときのまま戻す。直した結果は、次にその停止点に来たときに出る。 <!-- rule: load-shown.unchanged-text -->
- **停止点の引数を作り直すとき**：次のどれかのときは、停止点の引数を、台本から作り直す。乱数は、セーブの `rng`（引数を求め始めたときの状態）から始める。 <!-- rule: load.args-rebuilt -->
  - 停止点の `hash`（[4.4](04-position.md)）が、保存したときと違う。 <!-- rule: load-shown.changed -->
  - 引数を求める間に、永続データを読みうる：`persistent var`、`Kind::Persistent` の変数、`seen`、永続スライスを持つパッケージのコマンド（呼んだ `fn` の中のものも。関数の値を呼ぶときは、その値になりうるものすべての中を見る）。 <!-- rule: load-shown.persistent -->
  - `shown` がないか、今の台本とコマンドの型に合わない（追補の番号が 1 以下のセーブなど）。 <!-- rule: load-shown.missing -->
  - リロード（[4.10](10-hot-reload.md)）。直した台本の結果をすぐ見せるため。 <!-- rule: load-shown.reload -->
  - 作り直すとき、引数を求める文が、関数の値を持つローカル変数を読む停止点は、名前で探した関数の値（[4.3](03-body.md) の「関数の値」）で作り直す。見つからない関数の値があれば、位置を失う（上の「位置を失ったとき」）。 <!-- rule: load.args-rebuilt.function-values -->
  - 引数を求める間に、引数の外の値を変える停止点は、作り直さない（作り直すと、変更が 2 度起きるため）。`hash` が同じなら、上の条件に当たっても（リロードでも）`shown` を使う。`shown` を使えないときは、セーブの履歴の最後の記録がその停止点のものなら、その記録の引数と `${式}` の値を使う（乱数はセーブの `rng` のまま）。記録がないとき（`history_limit` が 0 など）と、`choice` のときは、位置を失う。変えるとは、引数の外で宣言した変数への代入・`&mut` での受け渡し・書き換えるメソッド（`xs.pop()` など）と、`try_recv`・`try_send`・`close`・`subscribe`・`cancel`・`channel()`・`broadcast()`（呼んだ `fn` の中のものも）。引数の中のブロックで宣言した変数だけを変えるもの、乱数を引くだけのものは、作り直す。 <!-- rule: load.args-rebuilt.side-effects -->
  - **補足**：永続データと、止まったあとにほかの流れが変えた変数の両方を読む停止点は、作り直すので、見せるものが変わることがある。止まる前に `let` で写しておけば変わらない。
  - **補足**：引数を求める文が、反復子を持つローカル変数を読む停止点は、作り直さずに再生（上の「再生」）で戻す。
- **スライス**：[3.2](../03-packages.md#32-状態スライス) に従う。登録されていないパッケージのスライスは無視し、セーブになかったものは既定値にし、版数が違えば `migrate` を通す。`migrate` が `Err` のとき、または壊れたバイト列のときは、`LoadError`（`PackageSlice`。値はパッケージ名）。 <!-- rule: load.slices -->
- **規則の版**：セーブの `rules` と、登録されているパッケージの `RULES_VERSION` を比べ、違うパッケージを `changed_rules` に入れる（登録の順）。ロードは続け、今の規則で動く（同じ引数のコマンドでも、セーブ前と結果が違うことがある）。セーブにないパッケージ・登録されていないパッケージは、比べない。 <!-- rule: load.rules-version -->
- 永続データを先に入れてから（`VmConfig::persistent_data`）セーブを読んでも、スライスの結果は変わらない。永続スライスは、セーブからは復元しない。 <!-- rule: load.persistent-order -->
- 実行時にソースをロードするので、ロードに使う `program` は、セーブしたときと違ってよい（台本が更新されている場合）。 <!-- rule: load.program-may-differ -->

### 型の形の合わせ方

`struct`・`enum` の値を、旧い宣言の形から新しい宣言の形へ、名前で合わせる。値を失わない変更だけを合わせ、ほかは合わせられないものとする。

- **名前**：型・フィールド・バリアントは、名前で対応づける。ホストが登録した型では、今の名前と別名（[2.5](../02-registry.md#25-rust-の型と-yomi-の型の対応) の `alias`）を同じ名前として扱う。移行の文の `rename`（[language の 14.4](../../language/14-migrate.md#144-migrations-モジュール)）で変えた名前は、新しい名前で対応づける。 <!-- rule: adapt.by-name -->
- **struct**（名前つきのフィールドを持つバリアントも同じ）：
  - 旧い形と新しい形の両方にあるフィールドは、値を移す。フィールドの型も、同じ規則で再帰して合わせる。宣言の順が変わってもよい。 <!-- rule: adapt.struct.common-fields -->
  - 新しい形だけにあるフィールドは、既定値（[language の 3.4](../../language/03-items/04-structs-enums.md)。ホストの型は [2.5](../02-registry.md#25-rust-の型と-yomi-の型の対応) の `default`）で埋める。既定値がなければ、合わせられない。凍結スキーマの版の既定値は、凍結スキーマに書いた値（[language の 14.3](../../language/14-migrate.md#143-凍結スキーマ)）。 <!-- rule: adapt.struct.added-fields -->
  - 旧い形だけにあるフィールドは、合わせられない。値を捨ててよいときは、`migrate` で `drop 型.フィールド` を書く。 <!-- rule: adapt.struct.removed-fields -->
- **enum**：
  - 新しい形にバリアントが増えたのは、合わせられる。宣言の順が変わってもよい。 <!-- rule: adapt.enum.added-variants -->
  - 旧い形だけにあるバリアントは、合わせられない（値がそのバリアントでなくても。型の `convert` で移す）。 <!-- rule: adapt.enum.removed-variants -->
  - 両方にあるバリアントの引数は、個数と型が同じでなければ、合わせられない。名前つきのフィールドは、struct と同じ。 <!-- rule: adapt.enum.arguments -->
- タプル構造体（フィールドの名前が `0`・`1`・…）・型引数の個数と名前・判別値の変更は、合わせられない。 <!-- rule: adapt.not-fitted -->
- **パッケージと同じ名前の型**：台本の型の名前が、パッケージに同じ名前の型ができて `gfx::Shape` から `crate::gfx::Shape` に変わったとき（[language の 9.3](../../language/09-modules/03-use.md)）、セーブの台本の型 `gfx::Shape` は、`crate::gfx::Shape` の値として読む。セーブに `crate::gfx::Shape` もあるとき、ホストの宣言のとき、形が今のパッケージの型だけと同じときは、パッケージの型として読む。トレイト（`dyn gfx::Draw`）も、今のプログラムに `gfx::Draw` がなければ、同じに読む。 <!-- rule: load.same-name-as-package -->
- 合わせるのは、変数の値と、ローカル変数・コールスタックのフレームの値（[4.4](04-position.md)）と、ファイバーの値である。ローカル変数の型が合わせられないときは、今までどおり位置をラベルの先頭へ戻す。 <!-- rule: adapt.scope -->
- ロードは、値の大きさの上限（[1.9](../01-execution/09-limits.md#19-実行の上限) の `max_value_bytes`）を確かめない（合わせて大きくなった値も、そのまま入る）。値の合計（`max_total_bytes`）は、合わせたあとの値で数え直し、次に合計が増える操作で検査する（超えていれば `MemoryLimitExceeded`）。 <!-- rule: adapt.size-limit -->
