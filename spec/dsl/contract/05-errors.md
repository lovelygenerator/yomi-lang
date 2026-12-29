# 5. 契約ファイルのエラー

契約ファイルを読む（`parse`）・確かめる（`validate`）ときのエラーのコード（`ErrorKind`。[host の 22.5](../../host/22-contract.md#225-api)）。

| コード | 意味 |
| --- | --- |
| `contract_syntax` | その場所に書けない行 |
| `contract_unclosed` | `{` に対応する `}` がない |
| `contract_unknown_module` | そのモジュールがない |
| `contract_unknown_label` | 契約のモジュールに、そのラベルがない |
| `contract_unknown_variable` | そのモジュール変数がない |
| `contract_unknown_command` | そのコマンド（`::*` なら、そのパッケージのコマンド）が登録表にない |
| `contract_not_stop_command` | `input`・`protocol` のコマンドが停止型でない |
| `contract_bad_value` | `input`・`protocol` の `returns` の値が、戻り値の型の値として読めない（`input` では、戻り値・フィールドの範囲の外も） |
| `contract_not_int_command` | 範囲の `input` のコマンドが `int` を返さない |
| `contract_input_out_of_range` | 範囲の `input` が、コマンドの戻り値の範囲（[host の 2.4](../../host/02-registry.md#24-登録の書き方)）からはみ出す |
| `contract_invalid_expression` | 不変条件・`ensures`・`requires`・`where` が、型検査の通る式でない |
| `contract_not_bool` | 不変条件・`ensures`・`requires`・`where` の型が `bool` でない |
| `contract_unknown_target` | `reach` の対象（ラベル・安定 ID の停止点）がない |
| `contract_duplicate` | `terminates within`・`can always end` を 1 つの契約に 2 回書いた |

- エラーは、行と桁（1 から）を持つ。`validate` のエラーの桁は、行の先頭（1）である。 <!-- rule: contract-error.position -->

