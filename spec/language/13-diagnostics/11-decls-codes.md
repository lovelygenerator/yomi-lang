## 13.11 宣言ファイルのコード

宣言ファイル（[host の 2.8](../../host/02-registry.md#28-宣言ファイル)）を読めなかったときの誤り（`DeclErrorKind`）。`DeclError` は、種類のほかに、誤りのある場所（JSON のパス）を持つ。

<!-- codes:decl-error -->
| コード | 引数 | 重大度 | 章 | 意味 |
| --- | --- | --- | --- | --- |
| `syntax` | `line`、`col` | エラー | [host の 2.8](../../host/02-registry.md#28-宣言ファイル) | JSON として読めない。`line`・`col` は位置（1 始まり） |
| `too_large` | なし | エラー | [host の 2.8](../../host/02-registry.md#28-宣言ファイル) | 入力が大きすぎる（16 MiB を超える） |
| `too_deep` | なし | エラー | [host の 2.8](../../host/02-registry.md#28-宣言ファイル) | JSON か型の名前の入れ子が深すぎる（128 を超える） |
| `not_decls` | なし | エラー | [host の 2.8](../../host/02-registry.md#28-宣言ファイル) | 宣言ファイルではない（全体がオブジェクトでない、`format` が `"yomi-decls"` でない） |
| `unsupported_version` | `version` | エラー | [host の 4.2](../../host/04-save/02-structure.md) | 読めない版数の宣言ファイル。`version` は書かれた版数（読めるのは 1 と 2） |
| `missing_field` | なし | エラー | [host の 2.8](../../host/02-registry.md#28-宣言ファイル) | 必要な項目がない |
| `wrong_type` | なし | エラー | [host の 2.8](../../host/02-registry.md#28-宣言ファイル) | 項目の JSON の型が合わない |
| `invalid_type` | `found` | エラー | [host の 2.8](../../host/02-registry.md#28-宣言ファイル) | 型の名前が正しくない（登録されていない型・読めない書き方）。`found` は書かれた文字列 |
| `invalid_value` | なし | エラー | [host の 2.8](../../host/02-registry.md#28-宣言ファイル) | 値が正しくない（知らない `kind`・型に合わない `default` など） |
| `registry` | `reason` | エラー | [host の 2.8](../../host/02-registry.md#28-宣言ファイル) | 登録表として正しくない（名前の重なり・型の宣言の誤りなど）。`reason` は、登録エラーの説明（[13.12](12-registry-errors.md)） |
| `out_of_range` | `value`、`range` | エラー | [host の 2.8a](../../host/02-registry.md#28a-宣言ファイルを足すadd_decls) | `value_from_json` で読んだ値の、範囲（[host の 2.5](../../host/02-registry.md#25-rust-の型と-yomi-の型の対応)）のあるフィールドが範囲の外。場所は `型.フィールド` |
