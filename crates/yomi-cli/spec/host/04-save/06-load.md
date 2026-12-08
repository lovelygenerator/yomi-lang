## 4.6 ロード

```rust
struct LoadReport {
    resolved_by: ResolvedBy,         // Id / Hash / Similar / Gap / LabelStart。停止点とフレームの解決のうち、最も弱いもの（フレームは、`Hash` か `Gap`）
    added_vars: Vec<Name>,           // 既定値で補った変数（`save var`）
    removed_vars: Vec<Name>,         // 台本から消えていて、捨てた変数（`save var`）
    type_changed_vars: Vec<Name>,    // 型が変わっていた変数（`save var`。ラベルの先頭へ戻る）
    changed_types: Vec<Name>,        // 宣言が変わっていた `struct`・`enum`（`モジュール::型名`。それを含む型も）
    type_changed_locals: Vec<Name>,  // 型が変わっていたローカル変数（`モジュール::ラベル::変数`。ラベルの先頭へ戻る）
    ignored_slices: Vec<Name>,       // 登録されていないので無視した状態スライス（パッケージ名）
    defaulted_slices: Vec<Name>,     // セーブになかったので、既定値にした状態スライス
    migrated_slices: Vec<Name>,      // `migrate` を通した状態スライス
    changed_rules: Vec<Name>,        // 規則の版が、セーブしたときと違うパッケージ
    from_schema_version: u32,        // セーブのスキーマの版（4.3）
    to_schema_version: u32,          // 台本のスキーマの版
    migrated_vars: Vec<Name>,        // `migrate` で変換した変数（`save var`。`rename` した変数は、新しい名前）
    migrate_failed_vars: Vec<Name>,  // `migrate` の変換が失敗し、`Lenient` で初期値にした変数（ラベルの先頭へ戻る）
    persistent: Option<PersistentReport>,   // `VmConfig::persistent_data` を渡したときの、永続データの報告
}
```

### ロードの順序

`Vm::load` は、次の順に進む。どこで失敗しても、`LoadError` を返し、渡されたバイト列も既存の VM も変わらない。

1. マジック・形式の版数・チェックサムの検査（4.2）。本体を読む。
2. スキーマの版の検査と、スキーマの比較・移行（下の「スキーマの検査と移行」。メモリ上で行う）。
3. パッケージのスライスの復元（`migrate`。4.6 の「スライス」）。
4. 位置の解決（4.4）。
5. VM の復元（停止点の引数の作り直し）。

### ロードの方針（`LoadPolicy`）

```rust
enum LoadPolicy { Strict, Lenient }      // 既定は Strict
```

- `VmConfig::load_policy` で選ぶ（host/01-execution.md の 1.9）。`Vm::load`、`Vm::new`（`persistent_data` を渡したとき）、`load_persistent` に効く。
- スキーマが合わない（下）とき、`Strict` は、`LoadError` を返す。`Lenient` は、その変数を台本の初期値にし、位置をラベルの先頭へ戻して、続行する（報告に出す）。
- `Strict` でも `Lenient` でも変わらない扱いは、「スキーマの検査と移行」に書く。

### スキーマの検査と移行

保存したスキーマ（4.3）と、台本の現在のスキーマを、変数ごとに比べる。対象は、`save var`（永続データでは `persistent var`）である。ホストが宣言した変数とローカル変数は、対象としない（下）。

1. **版の検査**。セーブの `schema_version` を `s`、台本の版を `v` とする。
   - `s` > `v`：`LoadError`（`SaveFromNewerVersion`）。古い台本での、新しいセーブの読み込み（ダウングレード）はしない。
   - `s` < 台本の `min_save_version`（language/07-migrate.md。書かれていなければ 1）：`LoadError`（`SaveVersionUnsupported`）。
   - どちらも、`LoadPolicy` によらない。
2. **移行**。`s` < `v` のとき、`migrate s+1`、`migrate s+2`、…、`migrate v` を、この順に、保存した変数の集まりに適用する（`rename`・`convert`・`drop`。language/07-migrate.md）。`migrate` のない版は、何もしない版として進む。`convert` を通した変数と、`rename` した変数は、`migrated_vars` に出る。
3. **比較**。移行したあとの各変数を、台本の宣言と比べる。比べるのは、**展開した型**である（`struct`・`enum` は、`types` の宣言の形で置き換える。再帰する型は、2 回目の出現を名前のままにする）。`struct`・`enum` の宣言が変わると、それを含む変数も、型が違うものになる（`changed_types`）。
   - 台本にあって、セーブにない変数：台本の初期値で補う（`added_vars`）。
   - セーブにあって、台本にない変数：捨てる（`removed_vars`）。
   - 型が同じ変数：そのまま使う。
   - 型が違う変数（**スキーマの不一致**）：`Strict` は、`LoadError`（`SchemaMismatch`）。`Lenient` は、その変数を台本の初期値にし、位置をラベルの先頭へ戻す（`type_changed_vars`・`changed_types`）。
4. **`convert` の実行時エラー**（0 による割り算・整数の桁あふれなど）：`Strict` は、`LoadError`（`MigrateFailed`）。`Lenient` は、その変数を台本の初期値にし、位置をラベルの先頭へ戻す（`migrate_failed_vars`）。

- `SchemaMismatch` は、不一致の変数を**すべて**持つ。1 件は、変数の名前・保存した型・台本の型（どちらも展開した型）である。`MigrateFailed` も、失敗した変数をすべて持つ。
- **ホストが宣言した変数**（`Kind::Save`・`Kind::Persistent`）は、台本の `migrate` の対象にならず、`LoadPolicy` にもよらない。追加・消えた・型が変わったときの扱いは、従来どおり（追加は初期値、消えたものは捨てる、型が変わったものは初期値にして位置をラベルの先頭へ戻す。`added_vars`・`removed_vars`・`type_changed_vars`）。状態スライスの移行は、パッケージの `migrate`（host/03-packages.md の 3.2）が行う。
- **ローカル変数**は、スキーマに含めない。名前・型・個数が合わないときは、`LoadPolicy` によらず、位置をラベルの先頭へ戻す（下の「変数の互換」）。
- ロードしたあとのセーブ（`vm.save()`）は、台本の現在のスキーマで書かれる。変換後のセーブを元のファイルに書き戻すかどうかは、ホストが決める。コアは、渡されたバイト列に書かない。ロードの前にバックアップを取りたいホストは、元のバイト列を保っておく。

- ロードの直後に、全パッケージの合図（host/03-packages.md の 3.6）を空にする（セーブに入っていた合図は、再生されない）。
- 待機中のセーブ（4.3 の `idle`）をロードすると、VM は待機中（host/01-execution.md の 1.4b）になる。位置は解決しないので、`resolved_by` は `Id`。
- ロードに成功すると、VM は、復元した停止点で止まった状態になる。ただし、解決のしかたが `LabelStart`（4.4 の 4）のときは、停止していない。`vm.current()` は `None`（`vm.is_stopped()` は偽）で、ホストは `vm.run()` で、ラベルの先頭から実行する。ホストは、`vm.current()` で、その停止点の `Yield` を得て、通常の停止点と同じように処理し、`resume` する。
- **変数の互換**：台本の宣言を調べる。対象は `save var` と、ホストが宣言した `Kind::Save` の変数と、ローカル変数である（`persistent var` と `Kind::Persistent` の変数は、4.5）。`added_vars` などには、ホストが宣言した変数も、`パッケージ名::変数名` で入る。
  - 台本に追加された変数は、既定値で補う（`added_vars`）。
  - 台本から消えた変数は、捨てる（`removed_vars`）。`save var` を `persistent var` に変えたときも、セーブの値は捨てる。
  - 型が変わった変数（`migrate` で直らないもの）は、`LoadPolicy` に従う（上の「スキーマの検査と移行」）。`Lenient` では、位置を、ラベルの先頭へ戻し、その変数を台本の初期値にする（`type_changed_vars`）。`struct`・`enum` の宣言が変わったとき（フィールド・バリアントの名前・個数・型・順序の変更）も、その型（と、それを `list`・`Option`・ほかの型の中に含む型）の値を持つ変数は、型が変わったものとして扱い、変わった型は `changed_types` に出る。保存した値が、いまの型に合わないとき（壊れている）は、`LoadPolicy` によらず、`LoadError`（壊れている）。
  - `for` は、隠しのローカル変数（回す列のコピーと次の位置。名前は `$` で始まる）に状態を持つので、ループの途中のセーブもローカル変数として保存・復元される。隠し変数は、`Vm::variables()`・CLI の `:vars` の表示と `type_changed_locals` に出ない。
  - ローカル変数も同じ。保存したときと、名前・型・個数が 1 つでも合わないときは、位置を、ラベルの先頭へ戻す。`type_changed_locals` に出るのは、現在のラベルと、コールスタックの各フレームのラベルの、名前が同じで型が変わったものだけで、名前や個数が変わっただけのときは、出ない（`resolved_by` が `LabelStart` になる）。停止点の引数を再評価できないときも、ラベルの先頭へ戻す。
- **戻り値を受ける停止点**：停止点が `let 名前 = @コマンド(…)`・`名前 = @コマンド(…)` のとき、ロードのあとの `resume` の値も、同じ変数に入る（位置は、停止点の ID・指紋の突き合わせから決まる）。位置を決められず、ラベルの先頭へ戻るときは、その `let`・代入を、最初から実行し直す（変数は、ラベルの先頭からの実行で、また受ける）。
- **停止点の引数の作り直し**：ロードは、停止点の引数を、台本から作り直す。乱数は、セーブの `rng`（引数を求め始めたときの状態）から始める。
- **スライス**：host/03-packages.md の 3.2 に従う。登録されていないパッケージのスライスは無視し、セーブになかったものは既定値にし、版数が違えば `migrate` を通す。`migrate` が `Err` のとき、または壊れたバイト列のときは、`LoadError`（`PackageSlice`。値はパッケージ名）。
- **規則の版**：セーブの `rules` と、登録されているパッケージの `RULES_VERSION` を比べ、違うパッケージを `changed_rules` に入れる（登録の順）。ロードは続け、今の規則で動く（同じ引数のコマンドでも、セーブ前と結果が違うことがある）。セーブにないパッケージ・登録されていないパッケージは、比べない。
- 永続データを先に入れてから（`VmConfig::persistent_data`）セーブを読んでも、スライスの結果は変わらない。永続スライスは、セーブからは復元しない。
- 実行時にソースをロードするので、ロードに使う `program` は、セーブしたときと違ってよい（台本が更新されている場合）。
