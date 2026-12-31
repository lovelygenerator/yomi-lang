## 3.8 ブロックの埋め込み（`script`）

コア言語のファイルの項目の位置に、ほかの構文で書いた行の並びを、`script 名前 { … }` で埋め込む。中身は Yomi の字句として読まない。名前の付いた中身は、その名前の方言の変換（[host/20-dialects.md](../../host/20-dialects.md)）がコア言語のソースにし、その位置の項目として入れる。Rust に同じものはない。

```
use ui

script quiz {
    ? 日本でいちばん高い山は？
    - 北岳
    * 富士山
}

label start {
    let score = call play()
}
```

この例の `quiz` は、`? 問い`・`- 選択肢`・`* 正しい選択肢` を、`label play() -> int` に変換する方言（[host/20-dialects.md](../../host/20-dialects.md)）である。変換の設定がないと通らないので、`yomi check` で確かめる例にはしていない。

```ebnf
embed_decl    = "script" [ identifier ] "{" embed_content "}" ;   (* { で行を終え、同じ字下げの } だけの行で閉じる *)
embed_content = { ? 行 ? } ;
```

### 書き方

- `script` の行は、`script`・方言の名前（識別子）・`{` の順に書き、`{` で行を終える。`{` の後ろに書けるのは、空白と `//` のコメントだけ。名前を省いた `script {` も書ける（中身の読み方は、DSL の仕様で定める）。ほかの形の `script` の行は `invalid_embed_head`。 <!-- rule: embed.head-line -->
- **中身**は、`script` の行の次の行から、終わりの行の前の行まで。**終わりの行**は、`script` の行と同じ字下げ（行頭の空白とタブの並びが同じ）で、`}` だけ（後ろの空白を除く）の行のうち、最初のもの。中身の `{`・`}`・`"`・`/*` は数えない。中身の行は、どれも Yomi の字句として読まない（ブロックコメント（[1.3](../01-lexical.md#13-コメント)）も中身の中では始まらない）。 <!-- rule: embed.body-and-end -->
- 終わりの行がないときは `unclosed_embed`。ファイルの終わりまでを中身とみなす（後ろの行を誤って読まないため）。 <!-- rule: embed.unclosed -->
- 書けるのは、コア言語のファイルの項目の位置（モジュールの最上位）だけ。ラベル・`fn` などの本体の中は `declaration_not_allowed`（`what` は `script`。中身は、同じ規則の終わりの行まで読まない）。`pub` は付けられない（`pub_not_allowed`）。 <!-- rule: embed.where -->
- 1 つのファイルに、いくつでも書ける。同じ名前の方言を何度書いてもよい。 <!-- rule: embed.any-number -->

### 意味

- 名前の付いた埋め込みの中身は、その名前の方言の変換が、コア言語のソースにする（[host の 20.9](../../host/20-dialects.md#209-ブロックの埋め込み)）。変換に渡す前に、中身の各行から、いちばん浅い行の字下げを除く。空白だけの行は、字下げの計算に入れず、空の行にして渡す。 <!-- rule: embed.converted -->
- 変換したソースの宣言は、`script` の行の位置に書いた宣言として、このモジュールの項目になる。名前の重なり（`duplicate_name`）・`pub` の規則も、その位置に書いたものとして当てはまる。 <!-- rule: embed.decls-at-position -->
- 変換したソースの `use` は、ファイルの先頭の `use` と同じに、このモジュールの全体で使える。`script` の行の前にほかの宣言があってもよい。位置の規則（`import_not_first`）は、1 つの埋め込みの変換したソースの中だけで見る。変換したソースの `use` と、このモジュールのほかの `use` が、同じ名前で同じものを指し、見える範囲（`pub`）も同じときは、1 つと数える（`duplicate_import` にしない）。ほかの重なりは `duplicate_import`。 <!-- rule: embed.use -->
- 変換したソースには、ブロックの埋め込みを書けない（[host の 20.9](../../host/20-dialects.md#209-ブロックの埋め込み)）。 <!-- rule: embed.no-nested -->
- **補足**：方言の名前の探し方・変換を使えないときの診断・位置の対応は、[host の 20.9](../../host/20-dialects.md#209-ブロックの埋め込み) で定める。

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`declaration_not_allowed`](../13-diagnostics/07-codes-modules.md) | エラー | ラベルの中に書けない宣言（`save var`・`persistent var`・`label` など）、型引数を持つ `impl` の関連定数 |
| [`invalid_embed_head`](../13-diagnostics/05-codes.md) | エラー | `script` の行が、`script 方言の名前 {`・`script {` の形でない |
| [`pub_not_allowed`](../13-diagnostics/07-codes-modules.md) | エラー | `pub` を付けられない宣言に `pub` を付けた |
| [`unclosed_embed`](../13-diagnostics/05-codes.md) | エラー | ブロックの埋め込みに、`script` の行と同じ字下げの `}` だけの行がない |

### Rust との違い

- Rust に同じものはない。近いのは、別の構文を受け取る手続きマクロ（`html! { … }`）である。Rust のマクロの中身は Rust の字句の木で、括弧の対応を数える。Yomi の埋め込みは、中身を字句に分けず、行のまま渡し、終わりを字下げで決める。中身の構文が Yomi の字句に縛られないようにするため。

### 関連

- [9.2 ファイルの種類](../09-modules/02-file-kinds.md)
- [15.14 ブロックの埋め込み](../15-format.md#1514-ブロックの埋め込み)（整形）
