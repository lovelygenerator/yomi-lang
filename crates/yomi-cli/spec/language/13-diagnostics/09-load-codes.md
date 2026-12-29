## 13.9 ロードエラーのコード

ロードエラー（`LoadErrorKind`）は、`Vm::load`・`Vm::load_persistent` と `Program::from_bytes`（host/18-compiled.md）が `LoadError` で返す（host/04-save/ の 4.8）。

<!-- codes:load -->
| コード | 引数 | 重大度 | 章 | 意味 |
| --- | --- | --- | --- | --- |
| `bad_magic` | なし | エラー | host/04 4.2 | マジックが違う |
| `unsupported_version` | `version` | エラー | host/04 4.2 | 知らない形式の版数。`version` は読んだ版数 |
| `checksum_mismatch` | なし | エラー | host/04 4.2 | フッタのチェックサム（スキーマ表とペイロード）が合わない |
| `corrupt` | なし | エラー | host/04 4.2 | スキーマ表かペイロードが壊れている |
| `label_not_found` | `name` | エラー | host/04 4.4 | 保存したラベルが、台本にない。`name` はそのラベル |
| `module_mismatch` | `name` | エラー | host/04 4.4 | 保存したモジュールの名前が、台本のどのモジュールにもない。`name` はそのモジュール |
| `command_missing` | `name` | エラー | host/02 2.1 | プログラムが使うコマンド、または変数（ホストの変数）が、登録表にない。`name` はその名前 |
| `stop_args_failed` | なし | エラー | host/04 4.5 | 停止点の引数を、作り直せなかった |
| `package_slice` | `name` | エラー | host/04 4.6 | パッケージのスライスを復元できなかった（壊れている・`migrate` が `Err`）。`name` はパッケージの名前 |
| `decl_only_registry` | なし | エラー | host/02 2.8 | 宣言ファイルから作った登録表では、ロードできない |
| `save_from_newer_version` | `saved`・`current` | エラー | host/04 4.6 | セーブのスキーマの版（`saved`）が、台本の版（`current`）より新しい |
| `save_version_unsupported` | `saved`・`min` | エラー | host/04 4.6 | セーブのスキーマの版（`saved`）が、台本の `min_save_version`（`min`）より古い |
| `schema_mismatch` | `vars` | エラー | host/04 4.6 | `Strict` で、保存した型と台本の型が違う変数がある。`vars` は、すべての変数の「名前: 保存した型 -> 台本の型」 |
| `migrate_failed` | `vars` | エラー | host/04 4.6 | `Strict` で、`migrate` の変換が実行時エラーになった。`vars` は、失敗した変数の名前 |
| `version_mismatch` | `version` | エラー | host/18 18.3 | コンパイル済みのプログラムを書き出した Yomi の版（`version`）が、読む側の版と違う |
| `registry_mismatch` | なし | エラー | host/18 18.3 | コンパイル済みのプログラムを書き出したときの登録表と、読み込みに渡した登録表の宣言が違う |
| `header_checksum_mismatch` | なし | エラー | host/04 4.2 | ヘッダのチェックサムが合わない |
| `unsupported_flags` | `flags` | エラー | host/04 4.2 | ヘッダのフラグに、知らないビットがある。`flags` は読んだフラグ |
| `length_mismatch` | なし | エラー | host/04 4.2 | バイト列の長さが、ヘッダの長さと合わない（途中で切れた・後ろに余分がある） |
| `position_lost` | `label` | エラー | host/04 4.6 | 流れを、保存した位置に置けない（`Strict` ではいつも。位置を推してしか見つけられないときも含む。`Lenient` では始め直せるラベルがないとき）。`label` は、その流れのラベル（`モジュール::ラベル`） |
| `unsupported_revision` | `revision` | エラー | host/04 4.2 | 新しい Yomi が書いたセーブか永続データ。`revision` は読んだ追補の番号 |
