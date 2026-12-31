## 13.10 差し替え表のコード

差し替え表（[host/05-texts.md](../../host/05-texts.md)）の誤り（`TextErrorKind`）と、台本との突き合わせの結果（`TextIssueKind`）。誤りは、`TextError`（コード・引数・キー・行）で返す。突き合わせの結果は、`TextIssue`（重大度・キー・種類）で返す。

<!-- codes:text-error -->
| コード | 引数 | 重大度 | 章 | 意味 |
| --- | --- | --- | --- | --- |
| `invalid_escape` | `found`、`key` | エラー | [host の 5.3](../../host/05-texts.md#53-差し替え表と-vm) | 訳文の、使えないエスケープ。`found` は `\` と次の文字、`key` は訳文のキー |
| `invalid_placeholder` | `found`、`key` | エラー | [host の 5.3](../../host/05-texts.md#53-差し替え表と-vm) | 訳文の `${n}` の形でない `${…}`（`n` は 1 以上の整数）か、閉じていない `${`。`found` は見つけた綴り |
| `missing_tab` | なし | エラー | [host の 5.7](../../host/05-texts.md#57-表のファイルの形式ツール用) | 表のファイルの行に、キーと訳文を分ける TAB がない |
| `empty_key` | なし | エラー | [host の 5.7](../../host/05-texts.md#57-表のファイルの形式ツール用) | 表のファイルの行の、キーが空 |
| `duplicate_key` | `key` | エラー | [host の 5.7](../../host/05-texts.md#57-表のファイルの形式ツール用) | 表のファイルで、同じキーが 2 度ある。`key` はそのキー |
| `unknown_directive` | `name` | エラー | [host の 5.7](../../host/05-texts.md#57-表のファイルの形式ツール用) | 表のファイルの、知らない `@` の指示（`@lang` 以外）。`name` は `@` を除く名前 |

<!-- codes:text-issue -->
| コード | 引数 | 重大度 | 章 | 意味 |
| --- | --- | --- | --- | --- |
| `missing` | `key` | 警告 | [host の 5.4](../../host/05-texts.md#54-表の検査) | 台本にあって、表にないキー（足りない訳） |
| `unused` | `key` | 警告 | [host の 5.4](../../host/05-texts.md#54-表の検査) | 表にあって、台本にないキー（余った訳） |
| `stale` | `key` | 警告 | [host の 5.4](../../host/05-texts.md#54-表の検査) | 表の項目が持つ原文の指紋と、台本の同じキーの本文の指紋が違う（古い訳） |
| `bad_number` | `key`、`number`、`count` | エラー | [host の 5.4](../../host/05-texts.md#54-表の検査) | 訳文の `${n}` の `n` が、原文の `${式}` の個数を超える。`number` は超えている最大の `n`、`count` は原文の個数 |
