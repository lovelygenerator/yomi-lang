## 4.8 エラー

`LoadError` は、次の場合に返る。

- マジックが違う（`BadMagic`）、形式の版数が知らないもの（`UnsupportedVersion`。読んだ版数を持つ）、ヘッダのチェックサムが合わない（`HeaderChecksumMismatch`）、フラグに知らないビットがある（`UnsupportedFlags`。読んだフラグを持つ）、追補の番号が知っているものより大きい（`UnsupportedRevision`。新しい Yomi が書いたもの。読んだ番号を持つ）、全体の長さがヘッダの長さと合わない（`LengthMismatch`。途中で切れた・後ろに余分がある）、フッタのチェックサムが合わない（`ChecksumMismatch`）、スキーマ表かペイロードが壊れている（`Corrupt`。4.2 の「ロードの検査」の順に確かめる。`float` の値が `NaN`・`±∞` のセーブ、入れ子が深すぎる複合値、節の数が合わない複合値も、壊れているとみなす。値として現れないため。乱数の状態が 0 だけのセーブも同じ）。 <!-- rule: load-error.header -->
- ラベルが存在せず、位置を決められない（`LabelNotFound`。そのラベルの名前を持つ。`LoadPolicy` によらない。4.4）。 <!-- rule: load-error.label-missing -->
- 永続データを、セーブとして（またはセーブを永続データとして）読もうとした（マジックが違う）。 <!-- rule: load-error.wrong-kind -->
- `load_persistent` が、停止点の引数を作り直せなかった（`StopArgsFailed`）。 <!-- rule: load-error.stop-args -->
- パッケージのスライスを復元できなかった（`PackageSlice`。壊れている・`migrate` が `Err`。状態スライス・永続スライスとも）。 <!-- rule: load-error.package-slice -->
- セーブのスキーマの版が、台本の版より新しい（`SaveFromNewerVersion`。保存した版と台本の版と、ルートのほかのパッケージの版のときはその名前 `package` を持つ）。 <!-- rule: load-error.newer -->
- セーブのスキーマの版が、台本の `min_save_version` より古い（`SaveVersionUnsupported`。保存した版と下限と、ルートのほかのパッケージの版のときはその名前 `package` を持つ）。 <!-- rule: load-error.too-old -->
- `Strict` で、スキーマが合わない変数がある（`SchemaMismatch`。変数の名前・保存した型・台本の型の並びを持つ。すべての変数を、まとめて返す）。 <!-- rule: load-error.schema-mismatch -->
- `Strict` で、`migrate` の変換が実行時エラーになった（`MigrateFailed`。変数の名前の並びを持つ）。 <!-- rule: load-error.migrate-failed -->
- どれかの流れを、保存した位置に置けない（`PositionLost`。その流れのラベル `モジュール::ラベル` を持つ。`Strict` ではいつも、`Lenient` では始め直せるラベルがないとき。4.6 の「位置を失ったとき」）。 <!-- rule: load-error.position-lost -->
- コンパイル済みのプログラム（host/18-compiled.md）を読むとき、書き出した Yomi の版が違う（`VersionMismatch`。書き出した版を持つ）、登録表の宣言が違う（`RegistryMismatch`）。 <!-- rule: load-error.compiled-version -->

- `LoadError` は、種類（コード）と、引数を持つ。文面は持たない。 <!-- rule: load-error.shape -->
- コアは、ロードが失敗したとき、既存の VM の状態を壊さない（`Vm::load` は、新しい VM を返すだけである。`load_persistent` は、失敗したら、VM を元のままにする）。 <!-- rule: load-error.keeps-vm -->
