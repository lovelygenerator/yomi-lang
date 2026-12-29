## 6.7 `yomi texts`

本文の差し替え表（host/05-texts.md）の道具。

### `yomi texts check`

```
yomi texts check <台本> <表> [--root <ディレクトリ>]
```

台本と差し替え表を突き合わせる。規則は host/05-texts.md の 5.4（足りない訳・余った訳・古い訳は警告、番号の誤りはエラー）。

- `<台本>` は起動ファイル、`<表>` は差し替え表のファイル（5.7）。`--root` は、モジュールを探すディレクトリ（6.1）。 <!-- rule: cli-texts.check.args -->
- 結果を、標準エラーに 1 件 1 行（`<表>: <重大度>: <文面>`）で出し、標準出力に件数（エラー・警告）か、問題がないことを示す 1 行を出す。 <!-- rule: cli-texts.check.output -->
- 終了コード：番号の誤りなどのエラーがあれば 1、警告だけ・問題なしなら 0。台本のコンパイルエラー（診断は標準エラー）・表を読めない・表の書式の誤り（5.7）も 1。警告の結果は、台本のコンパイルの警告ではなく、表の突き合わせの結果だけを出す。 <!-- rule: cli-texts.check.exit-code -->

### `yomi texts template`

```
yomi texts template <台本> [--root <ディレクトリ>] [--text-language <言語名>] [--keys-only]
```

台本の本文のすべて（安定 ID のない行は導出キー。identity の表示名と、訳せる引数を含む。5.4）について、原文を値にした差し替え表のひな形を、表のファイルの形式（5.7）で、標準出力に書く。そのまま `yomi run --texts` で使える（原文と同じ本文になる）。台本のコンパイルエラーがあるときは、診断を標準エラーに出して、終了コード 1。

| オプション | 内容 |
| --- | --- |
| `--root <ディレクトリ>` | モジュールを探すディレクトリ（6.1） |
| `--text-language <言語名>` | ひな形の `@lang` の行に書く、**本文の言語名**（`en` など）。なければ、`@lang` の行の言語名が空になる |
| `--keys-only` | 値を空にして、キーと原文の指紋だけを書く（資産の対応表のひな形。host/05-texts.md の 5.4a） |

### `yomi texts update`

```
yomi texts update <台本> <表> [--root <ディレクトリ>] [--dry-run]
```

表を、台本に合わせて書き直す（host/05-texts.md の 5.4 の「表の更新」）。台本を直して、導出キーが変わった項目のキーを付け替え、足りない本文を原文で足す。付け替えた項目は、`texts check` で `stale` と出る（訳を見直す）。

- `<台本>`・`<表>`・`--root` は、`texts check` と同じ。 <!-- rule: cli-texts.update.args -->
- `--dry-run`：表を書かず、変更だけを出す。 <!-- rule: cli-texts.update.dry-run -->
- 標準出力に、変更を 1 行ずつ（付け替えは `<旧キー> -> <新キー>`、足したキーは `+ <キー>`）と、件数の 1 行を出す。変更がなければ、表は書き換えない。表は、台本の順に並べ直して書く（表の中のコメントは保たない）。 <!-- rule: cli-texts.update.output -->
- 終了コード：0。台本のコンパイルエラー・表を読めない・書けないときは 1。 <!-- rule: cli-texts.update.exit-code -->

### `--text-language` と `--lang` の違い

| オプション | 何の言語か | どこで使うか |
| --- | --- | --- |
| `texts template --text-language <言語名>` | 差し替え表が持つ**本文の言語名**。表の `@lang` の行に書かれる（5.7）。コアは、この名前の意味を決めない | `yomi texts template` だけ |
| `--lang <言語>` | `yomi` 自身の**表示言語**（`en`・`ja`）。診断やメッセージの文面の言語 | どのサブコマンドでも（6.1） |

たとえば、英訳の表を作るときは、`yomi texts template game.yomi --text-language en > game.en.texts` と書く。表の言語名は `en` になる。`yomi --lang ja texts template game.yomi --text-language en` なら、メッセージ（表示言語）は日本語で、表の言語名は `en` のまま。`--lang` は、表の中身にも、本文の表示にも、影響しない。
