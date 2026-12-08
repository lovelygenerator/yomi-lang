## 6.11 `yomi codes`

`yomi codes [--json] [--packages]` は、6.5〜6.9 の組（`diag`・`vm`・`load`・`text-error`・`text-issue`・`decl-error`）のコードを、すべて表示する。

- 既定：1 コードを 1 行に、TAB 区切りで、組・コード・重大度・引数の名前（`,` 区切り）・今の言語の 1 行の説明（引数は `<名前>` の形で示す）。
- `--json`：言語によらない機械可読の形。`{ "format": "yomi-codes", "version": 1, "codes": [ { "group", "code", "severity"（`error` か `warning`）, "args": [名前…] } … ] }`。
- `--packages`：コマンドのエラーコード（標準パッケージの `error_codes()` と、コアの `core_command_error_codes()`。host/02 の 2.4）を、言語のコードの後ろに足す。既定の表示では、組の列が `package`・`core`、重大度が `error`。`--json` では、全項目が `kind`（`language`・`package`・`core`）を持ち、`language` の項目は従来の `group` も持つ。`package`・`core` の項目は `group` を持たず、`code` が `パッケージ名.エラー名` の形になる。`--packages` なしの出力は、この項目の追加の影響を受けない。
- 文面（説明）は、`yomi-cli` の FTL（en・ja）にあり、キーは、組の接頭辞（`diag-`・`vm-`・`load-`・`text-error-`・`text-issue-`・`decl-error-`）にコードを続けた形。コマンドの実行時エラー（`command_failed`）の文面は、パッケージのコードごとに `std-error-<コード。. は ->` のキーで引く（host/02 の 2.4）。コアは、文面を持たない。
