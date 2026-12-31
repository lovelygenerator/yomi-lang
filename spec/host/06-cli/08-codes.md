## 6.8 `yomi codes`

```
yomi codes [--json] [--packages]
```

コード（診断・実行時エラー・ロードエラー・差し替え表・宣言ファイルのコード）の一覧を、標準出力に書く。形式は [language の 13.13](../../language/13-diagnostics/13-codes-command.md)。終了コード 0。

- 既定：1 コードを 1 行に、TAB 区切りで、組・コード・重大度・引数の名前（`,` 区切り）・表示言語での 1 行の説明。 <!-- rule: cli-codes.default -->
- `--json`：表示言語によらない、機械可読の形。 <!-- rule: cli-codes.json -->
- `--packages`：上の一覧に続けて、コマンドのエラーコード（標準パッケージのもの、続けてコアのもの）を足す。組の列は `package`・`core`、重大度は `error`。コードは `パッケージ名.エラー名`、引数の名前と説明は、言語のコードと同じ列に並ぶ（説明の文面は `std-error-<コード>`。[2.4](../02-registry.md#24-登録の書き方)）。`--json` と合わせると、項目ごとに `kind`（`language`・`package`・`core`）を持つ形になる（[language の 13.13](../../language/13-diagnostics/13-codes-command.md)）。`--packages` を付けないときの出力は、変わらない。 <!-- rule: cli-codes.packages -->
