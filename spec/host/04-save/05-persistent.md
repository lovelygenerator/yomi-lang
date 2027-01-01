## 4.5 永続データ

- 永続データは、`persistent var` の値と、通過済みの停止点（安定 ID の集合）である。セーブとは別のバイト列とし、全セーブで共有する。パッケージの**永続スライス**（[3.5](../03-packages.md#35-永続スライス)）も、パッケージ名・版数・バイト列として入る。 <!-- rule: persistent.contents -->
- 構成は、セーブと同じ（[4.2](02-structure.md)。ヘッダ・スキーマ表・ペイロード・フッタ。マジック `YOMP`、形式の版数 16。`struct` は、[4.3](03-body.md) の「記録」）。版 15 までの永続データは読めない。スキーマ表（[4.3](03-body.md)）の変数表は、`persistent var` と、ホストが宣言した `Kind::Persistent` の変数。ヘッダのスキーマのハッシュは、`Program::persistent_schema_hash()` と比べる。 <!-- rule: persistent.structure -->

```rust
struct PersistentBody {
    vars: Vec<SavedValue>,           // 変数の値（スキーマ表の変数表の順。4.3 の `vars` と同じ形）
    slices: Vec<SavedSlice>,         // パッケージの永続スライス（登録の順。`Persistent` が `()` のものは入れない）
    seen: Vec<String>,               // 通過済みの停止点（`モジュール::ラベル#id`。昇順）。安定 ID のある停止点だけ
    read: Vec<LabelRead>,            // 通過済みの、安定 ID のない停止点（指紋。下の「既読（ID のない停止点）」）
}
```

- ホストが宣言した `Kind::Persistent` の変数（[2.7](../02-registry.md#27-変数の宣言)）も、変数表と `vars` に入る。永続スライスは、`slices` に、セーブの `slices`（[4.3](03-body.md)）と同じ形で入る。 <!-- rule: persistent.host-vars -->
- 永続データも、セーブと同じスキーマ（[4.3](03-body.md)）を持ち、ロードのときに、セーブとは別に、同じ規則（[4.6](06-load.md) の「スキーマの検査と移行」。`LoadPolicy` も同じ）で検査して、`migrate` を適用する。`PersistentReport` に、`from_schema_version`・`to_schema_version`・`package_schema_versions`・`migrated_vars`・`migrate_failed_vars`・`adapted_types` が加わる（意味は `LoadReport` と同じ）。 <!-- rule: persistent.schema -->
- 永続スライスの規則は、状態スライスと同じ（[4.6](06-load.md)）。登録されていないパッケージのものは無視し（`ignored_slices`）、永続データになかったものは `Persistent::default()` にし（`defaulted_slices`）、版数が違えば `migrate_persistent` を通す（`migrated_slices`）。`migrate_persistent` が `Err` のとき、または壊れたバイト列のときは、`LoadError`（`PackageSlice`）で、VM は変わらない。 <!-- rule: persistent.slices -->
- `save_persistent` は、`Result<Vec<u8>, VmError>` を返す。直列化できないスライスがあっても、失敗しない（そのスライスは入れない）。失敗するのは、スキーマ表かペイロードが 4 GiB 以上になるとき（`save_too_large`。[4.2](02-structure.md)）だけである。セーブ（`save`）は、直列化できないスライスがあると、実行時エラー（`SliceSerialize`）を返す。 <!-- rule: persistent.save-result -->
- `persistent var` の型に使う `struct`・`enum` の宣言が変わったときも、台本の変数と同じ規則（[4.6](06-load.md) の「スキーマの検査と移行」と「型の形の合わせ方」）で扱う。合わせられれば値を今の形にし（`adapted_types`）、合わせられなければ、`Strict` は `LoadError`、`Lenient` は、その変数を初期値に戻す（`changed_types`・`type_changed_vars`。`PersistentReport`）。 <!-- rule: persistent.type-changes -->
- ホストが宣言した `Kind::Persistent` の変数も、台本の変数と同じ規則（`migrate` と `LoadPolicy` を含む）で扱い、`added_vars`・`removed_vars`・`type_changed_vars`・`migrated_vars`（名前は `パッケージ名::変数名`）で知らせる。 <!-- rule: persistent.host-vars.compat -->
- ホストは、永続データを、セーブとは別の場所に保存する。ロード・セーブの順序や、同時に書く場合の整合は、ホストの責任とする。 <!-- rule: persistent.separate-storage -->
- 通過済みの停止点は、`モジュール名::ラベル名#id` をキーに持つ。台本の `seen()` が読む（[台本DSL の 4 章](../../dsl/script/04-seen.md)）。安定 ID のない停止点は、次の「既読」で持つ。 <!-- rule: persistent.seen-keys -->

### 既読（ID のない停止点）

安定 ID のない停止点（素の行・引用行・`choice`・停止型コマンドの行）の通過は、**指紋**で持つ。安定 ID のある停止点は `read` に入れない（`seen` だけで持つ）。

```rust
struct LabelRead {
    module: Name,
    label: Name,
    points: Vec<ReadPoint>,    // 台本の順
}

struct ReadPoint {
    hash: u64,                 // 4.4 の `hash`
    nth: u32,                  // 同じラベルで `hash` が同じ停止点（安定 ID の有無は問わない）の、何番目か（0 から。ラベルの先頭から順に数える）
    kind: StopKind,
    sim: Option<u64>,          // 4.4 の `sim`
}
```

- **記録**：停止点に入ったとき（引数を求める前。`seen` と同じ時機）に、その停止点の指紋を、`read` の同じラベルに足す。同じ指紋は 1 つだけ。ロールバックでは、元に戻らない（[4.7](07-rollback.md)）。 <!-- rule: read.record -->
- **補足**：1 つの停止点につき、約 25 バイト。
- **付け替え**：永続データを `Vm` に入れるとき（`Vm::new`・`Vm::load`・`load_persistent`）と `Vm::reload` のとき、保存した指紋を、いまの台本に合わせる。ラベルごとに、いまの台本の、安定 ID のない停止点の列（`new`）と、次の順に突き合わせる。 <!-- rule: read.remap -->
  1. `hash` と `nth` が等しい `new` の停止点に対応づける（変わっていない）。
  2. 残りの保存した停止点を保存の順に見て、`kind` が同じで、`sim` が `Some`、距離（[4.4](04-position.md)）が 16 以下の、まだ対応づかない `new` の停止点のうち、距離が最小のもの（同じなら添字の小さいほう）に対応づける（本文を少し直した行）。
  3. 対応づかないものと、台本にないラベルのものは、捨てる（未読に戻る）。
- [4.4](04-position.md) の最長共通部分列・移動・隙間は使わない（保存しているのは通過した停止点だけで、ラベルの列の全体は持たない）。結果は、台本と保存した指紋だけで決まる。付け替えた指紋は、次の `save_persistent` で書かれる。 <!-- rule: read.no-lcs -->
- `Vm::is_read(&self) -> Result<bool, VmError>`：停止中に、いまの停止点を、**今回入る前に**通過していたか。安定 ID のある停止点は `seen`、ない停止点は `read` で調べる。停止していないときは `NotStopped`。ホストの既読スキップは、これを使う。 <!-- rule: read.is-read -->
- `Vm::is_read_of(&self, fiber: FiberId) -> Result<bool, VmError>`：流れ `fiber` が止まっている停止点について、`is_read` と同じことを返す。その流れが停止点で止まっていなければ `fiber_not_stopped`。流れが複数あって、`current()` でない流れの本文も見せるホストが使う。 <!-- rule: read.is-read-of -->
- 止まっている間に `load_persistent` で永続データを入れたとき、また `Vm::load` で止まったところに戻したときは、どの流れの停止点も、入れた永続データにあるかで答える。 <!-- rule: read.after-load-persistent -->
- `Vm::reload` の後も、止まったままの停止点については、リロードの前と同じことを返す。初めて見せている途中の停止点が、リロードで既読に変わることはない。 <!-- rule: read.after-reload -->
- `PersistentReport` に、`remapped_read: Vec<(String, String)>`（付け替えた旧キーと新キー）と `dropped_read: Vec<String>`（捨てたキー）を足す。キーは、`モジュール名::ラベル名@ハッシュ`（16 桁の小文字の 16 進）に、`nth` が 1 以上なら `~(nth + 1)` を付けた形（導出キー。[5.2](../05-texts.md#52-キー)）。 <!-- rule: read.report -->
- 既読は、スクリプトからは見えないので、探索の状態（`explore`。[host/08-test.md](../08-test.md)）の同一性には入れない。 <!-- rule: read.not-in-explore-state -->
- `persistent var` の宣言が変わったとき（追加、消えた、型の変更）の扱いは、セーブの変数と同じ規則だが、位置は戻らない（永続データは位置を持たない）。**追加された変数は、宣言の初期値になる**。型が変わった変数は、`migrate` で直せなければ、`Strict` は `LoadError`、`Lenient` は宣言の初期値になる。消えた変数は、捨てる。`PersistentReport`（`added_vars`・`removed_vars`・`type_changed_vars`・`ignored_slices`・`defaulted_slices`・`migrated_slices`。変数の名前は `モジュール名::変数名`、スライスはパッケージ名）で知らせる。 <!-- rule: persistent.decl-changes -->

```rust
let bytes: Vec<u8> = vm.save_persistent()?;                // 停止中でなくても呼べる
let report: PersistentReport = vm.load_persistent(&bytes)?;
```

- **変更番号**：`vm.persistent_revision() -> u64` は、永続データが変わりうる操作のたびに増える番号である。VM を作った直後は 0 で、減らない。増えるのは、`persistent var` への代入（ホストの永続の変数と、参照・`mut` の引数を通した書き込みを含む）、停止点を初めて通った（`seen`・既読に入った）とき、コマンドの関数が `ctx.persistent_mut()` を呼んだとき（[3.5](../03-packages.md#35-永続スライス)）、`load_persistent`、スナップショットの復元（[4.7](07-rollback.md)）、デバッガと REPL からの書き換え。同じ値の代入でも増えるので、番号が増えてもバイト列が同じことはある。番号が同じなら、永続データは変わっていない。ホストは、最後に書き出したときの番号を覚えておき、違うときだけ `save_persistent` を書き出せばよい。番号は VM ごとで、VM を作り直した（`Vm::load`・`reload` など）ときは 0 からになるので、作り直したら次は必ず書き出す。 <!-- rule: persistent.revision -->
- `load_persistent` は、`persistent var` と通過済みの停止点を、**置き換える**（永続データになかった `persistent var` は、初期値になる）。セーブの状態（`save var`・位置・履歴・乱数）は変えない。壊れたバイト列は `LoadError` を返し、VM は変わらない。 <!-- rule: persistent.load-replaces -->
- 停止中に呼ぶと、永続データを読む停止点の引数（[4.6](06-load.md) の「停止点の引数を戻す」）を、新しい `persistent var` と `seen` で作り直す（`${式}` や `if` が、それらを読む台本のため）。ほかの停止点の引数は、今のままになる。作り直せなかった（実行時エラーになった）ときは、`LoadError`（`StopArgsFailed`）を返し、VM は変わらない。引数を求める間に引数の外の値を変える停止点は、ここでも作り直さない。 <!-- rule: persistent.load-rebuilds-args -->
- **ロードの順序**：セーブを先に読んでから永続データを読んでも（`Vm::load` のあとに `load_persistent`）、永続データを先に入れてからセーブを読んでも（`VmConfig::persistent_data` に永続データを渡して、`Vm::load`）、結果は同じである（引数の作り直しで、実行時エラーにならないかぎり）。作り直しで実行時エラーになりうる台本（`persistent var` で割るなど）は、後者（永続データを先に渡す）にする。 <!-- rule: persistent.load-order -->
- `VmConfig::persistent_data(bytes)` は、`Vm::new` と `Vm::load` が、`persistent var` と通過済みの停止点を入れるときに使う。`Vm::new` は、読めなければ実行時エラー（`PersistentData`）を返す。`Vm::load` は、`LoadReport::persistent` に報告を入れる。 <!-- rule: persistent.config -->
- `VmConfig::seen_points`・`Vm::seen_points()`・`Vm::set_seen_points()` は、通過済みの停止点だけを出し入れする、低い水準の口である。永続データを読むと、通過済みの停止点は、永続データのもので置き換わる（`VmConfig::seen_points` と `VmConfig::persistent_data` を両方渡したときは、永続データが優先する）。 <!-- rule: persistent.seen-points-api -->
- **セーブには、`persistent var` も通過済みの停止点も含めない**。セーブを読んでも、それらは変わらない。ロールバックでも、元に戻らない（[4.7](07-rollback.md)）。 <!-- rule: persistent.not-in-save -->
