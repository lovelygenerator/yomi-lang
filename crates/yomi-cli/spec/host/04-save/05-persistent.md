## 4.5 永続データ

- 永続データは、`persistent var` の値と、通過済みの停止点（安定 ID の集合）である。セーブとは別のバイト列とし、全セーブで共有する。パッケージの**永続スライス**（host/03-packages.md の 3.5）も、パッケージ名・版数・バイト列として入る。
- 構成は、セーブと同じ（4.2。マジック `YOMP`、形式の版数 8、本体、チェックサム）。古い版数（1〜7）の永続データは読めない。

```rust
struct PersistentBody {
    schema_version: u32,             // 台本のスキーマの版（4.3）
    types: Vec<(Name, String)>,      // 宣言した `struct`・`enum`（4.3 と同じ）
    var_types: Vec<(Name, String)>,  // `vars`・`host_vars` の各変数の型（4.3 と同じ）
    vars: Vec<(Name, SavedValue)>,   // `persistent var`（名前は `モジュール名::変数名`）
    host_vars: Vec<(Name, SavedValue)>,   // ホストが宣言した `Kind::Persistent` の変数（名前は `パッケージ名::変数名`）
    slices: Vec<SavedSlice>,         // パッケージの永続スライス（登録の順。`Persistent` が `()` のものは入れない）
    seen: Vec<String>,               // 通過済みの停止点（`モジュール::ラベル#id`。昇順）。安定 ID のある停止点だけ
    read: Vec<LabelRead>,            // 通過済みの、安定 ID のない停止点（指紋。下の「既読（ID のない停止点）」）
}
```

- ホストが宣言した `Kind::Persistent` の変数（host/02-registry.md の 2.7）も、`host_vars` に入る。永続スライスは、`slices` に、セーブの `slices`（4.3）と同じ形で入る。
- 永続データも、セーブと同じスキーマ（4.3）を持ち、ロードのときに、セーブとは別に、同じ規則（4.6 の「スキーマの検査と移行」。`LoadPolicy` も同じ）で検査して、`migrate` を適用する。`PersistentReport` に、`from_schema_version`・`to_schema_version`・`migrated_vars`・`migrate_failed_vars` が加わる（意味は `LoadReport` と同じ）。
- 永続スライスの規則は、状態スライスと同じ（4.6）。登録されていないパッケージのものは無視し（`ignored_slices`）、永続データになかったものは `Persistent::default()` にし（`defaulted_slices`）、版数が違えば `migrate_persistent` を通す（`migrated_slices`）。`migrate_persistent` が `Err` のとき、または壊れたバイト列のときは、`LoadError`（`PackageSlice`）で、VM は変わらない。
- `save_persistent` は、直列化できないスライスがあっても、失敗しない（そのスライスは入れない）。セーブ（`save`）は、直列化できないスライスがあると、実行時エラー（`SliceSerialize`）を返す。
- `persistent var` の型に使う `struct`・`enum` の宣言が変わったときも、台本の変数と同じ規則（4.6 の「スキーマの検査と移行」）で扱う。`Strict` は `LoadError`、`Lenient` は、その変数を初期値に戻す（`changed_types`・`type_changed_vars`。`PersistentReport`）。
- ホストが宣言した変数の互換は、台本の変数と同じ規則（追加は初期値、消えたものは捨てる、型が変わったものは初期値）で、`added_vars`・`removed_vars`・`type_changed_vars`（名前は `パッケージ名::変数名`）で知らせる。
- ホストは、永続データを、セーブとは別の場所に保存する。ロード・セーブの順序や、同時に書く場合の整合は、ホストの責任とする。
- 通過済みの停止点は、`モジュール名::ラベル名#id` をキーに持つ。台本の `seen()` が読む（language/05-sugar.md の 5.7）。安定 ID のない停止点は、次の「既読」で持つ。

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

- **記録**：停止点に入ったとき（引数を求める前。`seen` と同じ時機）に、その停止点の指紋を、`read` の同じラベルに足す。同じ指紋は 1 つだけ。ロールバックでは、元に戻らない（4.7）。
- **大きさ**：1 つの停止点につき、約 25 バイト。
- **付け替え**：永続データを `Vm` に入れるとき（`Vm::new`・`Vm::load`・`load_persistent`）と `Vm::reload` のとき、保存した指紋を、いまの台本に合わせる。ラベルごとに、いまの台本の、安定 ID のない停止点の列（`new`）と、次の順に突き合わせる。
  1. `hash` と `nth` が等しい `new` の停止点に対応づける（変わっていない）。
  2. 残りの保存した停止点を保存の順に見て、`kind` が同じで、`sim` が `Some`、距離（4.4）が 16 以下の、まだ対応づかない `new` の停止点のうち、距離が最小のもの（同じなら添字の小さいほう）に対応づける（本文を少し直した行）。
  3. 対応づかないものと、台本にないラベルのものは、捨てる（未読に戻る）。
- 4.4 の最長共通部分列・移動・隙間は使わない（保存しているのは通過した停止点だけで、ラベルの列の全体は持たない）。結果は、台本と保存した指紋だけで決まる。付け替えた指紋は、次の `save_persistent` で書かれる。
- `Vm::is_read(&self) -> Result<bool, VmError>`：停止中に、いまの停止点を、**今回入る前に**通過していたか。安定 ID のある停止点は `seen`、ない停止点は `read` で調べる。停止していないときは `NotStopped`。ホストの既読スキップは、これを使う。
- `PersistentReport` に、`remapped_read: Vec<(String, String)>`（付け替えた旧キーと新キー）と `dropped_read: Vec<String>`（捨てたキー）を足す。キーは、`モジュール名::ラベル名@ハッシュ`（16 桁の小文字の 16 進）に、`nth` が 1 以上なら `~(nth + 1)` を付けた形（導出キー。host/05-texts.md の 5.2）。
- 既読は、スクリプトからは見えないので、探索の状態（`explore`。host/08-test.md）の同一性には入れない。
- `persistent var` の宣言が変わったとき（追加、消えた、型の変更）の扱いは、セーブの変数と同じ規則だが、位置は戻らない（永続データは位置を持たない）。**追加された変数は、宣言の初期値になる**。型が変わった変数は、`migrate` で直せなければ、`Strict` は `LoadError`、`Lenient` は宣言の初期値になる。消えた変数は、捨てる。`PersistentReport`（`added_vars`・`removed_vars`・`type_changed_vars`・`ignored_slices`・`defaulted_slices`・`migrated_slices`。変数の名前は `モジュール名::変数名`、スライスはパッケージ名）で知らせる。

```rust
let bytes: Vec<u8> = vm.save_persistent();                 // 停止中でなくても呼べる
let report: PersistentReport = vm.load_persistent(&bytes)?;
```

- `load_persistent` は、`persistent var` と通過済みの停止点を、**置き換える**（永続データになかった `persistent var` は、初期値になる）。セーブの状態（`save var`・位置・履歴・乱数）は変えない。壊れたバイト列は `LoadError` を返し、VM は変わらない。
- 停止中に呼ぶと、停止点の引数を、新しい `persistent var` と `seen` で作り直す（`${式}` や `if` が、それらを読む台本のため）。作り直せなかった（実行時エラーになった）ときは、`LoadError`（`StopArgsFailed`）を返し、VM は変わらない。
- **ロードの順序**：セーブを先に読んでから永続データを読んでも（`Vm::load` のあとに `load_persistent`）、永続データを先に入れてからセーブを読んでも（`VmConfig::persistent_data` に永続データを渡して、`Vm::load`）、結果は同じである（引数の作り直しで、実行時エラーにならないかぎり）。作り直しで実行時エラーになりうる台本（`persistent var` で割るなど）は、後者（永続データを先に渡す）にする。
- `VmConfig::persistent_data(bytes)` は、`Vm::new` と `Vm::load` が、`persistent var` と通過済みの停止点を入れるときに使う。`Vm::new` は、読めなければ実行時エラー（`PersistentData`）を返す。`Vm::load` は、`LoadReport::persistent` に報告を入れる。
- `VmConfig::seen_points`・`Vm::seen_points()`・`Vm::set_seen_points()` は、通過済みの停止点だけを出し入れする、低い水準の口である。永続データを読むと、通過済みの停止点は、永続データのもので置き換わる（`VmConfig::seen_points` と `VmConfig::persistent_data` を両方渡したときは、永続データが優先する）。
- **セーブには、`persistent var` も通過済みの停止点も含めない**。セーブを読んでも、それらは変わらない。ロールバックでも、元に戻らない（4.7）。
