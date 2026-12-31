# 5. 台本DSLの診断コード

台本DSLの構文の規則で出る診断のコード。形・重大度・引数の決まりは、コア言語のコード（[language の 13 章](../../language/13-diagnostics/README.md)）と同じ。「節」は、そのコードを定める規則のある節。この表と[language の 13.5](../../language/13-diagnostics/05-codes.md)〜[13.11](../../language/13-diagnostics/11-decls-codes.md) の表を合わせたものが、コアの `DiagCode::ALL` と完全に一致する（[language の 13.14](../../language/13-diagnostics/14-list-consistency.md)）。

<!-- codes:diag -->
| コード | 引数 | 重大度 | 節 | 意味 |
| --- | --- | --- | --- | --- |
| `unterminated_quote` | なし | エラー | [1.2](01-lines.md#12-引用行) | identity つきの引用行・選択肢の文の `「` が、`」` で閉じていない |
| `text_after_quote` | なし | エラー | [1.2](01-lines.md#12-引用行) | identity つきの引用行で、`」` の後ろに、空白と安定 ID 以外の文字が続く |
| `possible_missing_at` | `name` | 警告 | [1.3](01-lines.md#13-素の行) | 台本DSLのファイルの素の行（`fn` の中も）が、`@` を付け忘れた呼び出し（`名前(…)`）に見える。`name` は呼び出しの名前 |
| `possible_mistyped_statement` | `name`、`suggestions` | 警告 | [1.3](01-lines.md#13-素の行) | 素の行が、打ち間違えた文に見える（行頭が変数で次が演算子の記号、または行頭の語が文の予約語に近い）。`name` は行頭の語、`suggestions` は近い予約語（あれば） |
| `identity_typo` | `name`、`suggestions` | 警告 | [1.3](01-lines.md#13-素の行) | 未宣言の名前の後ろに `「` が続く素の行で、近い綴りの identity がある |
| `duplicate_stable_id` | `id` | エラー | [1.4](01-lines.md#14-安定-id) | 安定 ID が、同じラベルの中で重なっている |
| `invalid_stable_id` | `id` | エラー | [1.4](01-lines.md#14-安定-id) | 安定 ID の形が正しくない |
| `stable_id_not_allowed` | `id`、`reason`（`effect`・`fn`） | エラー | [1.4](01-lines.md#14-安定-id) | 安定 ID を付けられない行に付いている。`effect`：副作用型コマンドの行。`fn`：関数を呼ぶ行 |
| `missing_text_id` | `kind`（`plain`・`quote`・`choice`・`command`） | エラー | [1.4](01-lines.md#14-安定-id)、[host の 5.5](../../host/05-texts.md#55-id-の必須化) | `require_text_ids` が有効なとき、安定 ID のない素の行・引用行・選択肢の文と、訳せる引数を文字列リテラルで書いた `@` のコマンドの行 |
| `once_without_id` | なし | エラー | [1.6](01-lines.md#16-コア言語の構文の台本dslでの違い) | `once` を付けた選択肢に、安定 ID がない（`yomi assign-ids` が、ID を書き足して直せる。[host の 5.10](../../host/05-texts.md#510-安定-id-の自動付与assign-ids)） |
| `jump_to_callable_label` | `name` | エラー | [1.7](01-lines.md#17-遷移jump) | 引数・戻り値の型を持つラベル、またはブロックを受け取るラベル（[10.3](../../language/10-labels.md#103-ブロックを受け取るラベル)）への `jump` |
| `jump_in_returning_label` | `name` | エラー | [1.7](01-lines.md#17-遷移jump) | 戻り値の型を持つラベルの中の `jump`。`name` は、そのラベル |
| `unknown_position` | `position` | 警告 | [4](04-seen.md) | `seen` に渡した文字列リテラルが、台本にある停止点の位置でない |
| `embed_not_allowed` | なし | エラー | [1.8](01-lines.md#18-コア言語のファイルへの埋め込み) | ブロックの埋め込み（`script 方言の名前 {`・`script {`）を、埋め込みの中身か、台本DSLのファイルに書いた |
