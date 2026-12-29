## 13.11 宣言ファイルのコード

宣言ファイル（host/02-registry.md の 2.8）を読めなかったときの誤り（`DeclErrorKind`）。`DeclError` は、種類のほかに、誤りのある場所（JSON のパス）を持つ。

<!-- codes:decl-error -->
| コード | 引数 | 重大度 | 章 | 意味 |
| --- | --- | --- | --- | --- |
| `syntax` | `line`、`col` | エラー | host/02 2.8 | JSON として読めない。`line`・`col` は位置（1 始まり） |
| `too_large` | なし | エラー | host/02 2.8 | 入力が大きすぎる（16 MiB を超える） |
| `too_deep` | なし | エラー | host/02 2.8 | JSON か型の名前の入れ子が深すぎる（128 を超える） |
| `not_decls` | なし | エラー | host/02 2.8 | 宣言ファイルではない（全体がオブジェクトでない、`format` が `"yomi-decls"` でない） |
| `unsupported_version` | `version` | エラー | host/04 4.2 | 読めない版数の宣言ファイル。`version` は書かれた版数（読めるのは 1 と 2） |
| `missing_field` | なし | エラー | host/02 2.8 | 必要な項目がない |
| `wrong_type` | なし | エラー | host/02 2.8 | 項目の JSON の型が合わない |
| `invalid_type` | `found` | エラー | host/02 2.8 | 型の名前が正しくない（登録されていない型・読めない書き方）。`found` は書かれた文字列 |
| `invalid_value` | なし | エラー | host/02 2.8 | 値が正しくない（知らない `kind`・型に合わない `default` など） |
| `registry` | `reason` | エラー | host/02 2.8 | 登録表として正しくない（名前の重なり・型の宣言の誤りなど）。`reason` は、登録エラーの説明（[13.12](12-registry-errors.md)） |
| `out_of_range` | `value`、`range` | エラー | host/02 2.8a | `value_from_json` で読んだ値の、範囲（host/02-registry.md の 2.5）のあるフィールドが範囲の外。場所は `型.フィールド` |
