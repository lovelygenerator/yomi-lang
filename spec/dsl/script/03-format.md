# 3. 台本DSLの標準書式

台本DSLのファイルの標準書式は、コア言語の標準書式（[language の 15 章](../../language/15-format.md)）に、次の規則を足したものである。

## 3.1 本文の行

- [language の 15.1](../../language/15-format.md#151-原則) の「意味を変えない」には、安定 ID と本文も含める（整形の前後で同じ）。 <!-- rule: script-fmt.meaning-preserved -->
- **変えないもの**：本文（引用行・素の行・選択肢の文字。`${式}` の中も含む）と、安定 ID（`#id` の値）、identity の名前。 <!-- rule: script-fmt.unchanged -->
- 行の分類（[1.1](01-lines.md#11-行の判定)）と、複数行の引用行の範囲は、解析と同じ規則で決める。分類には、使える identity（[language の 2.5](../../language/02-lines.md#25-identity-の宣言)）が要るので、整形は、台本を集めて、identity を解決する（型検査はしない）。 <!-- rule: script-fmt.line-kinds -->
- 引用行・素の行も、そのブロックの段に置く。素の行の行頭の全角スペースは、本文なので、変えない。 <!-- rule: script-fmt.indent -->
- 複数行の引用行の、2 行目以降は、1 段深くする（行頭の半角スペース・タブは、本文でないので、取り除いて置き直す）。**行末の空白は、本文なので、取り除かない**。引用行の中の空行は、そのまま残す（連続する空行も 1 行にしない）。 <!-- rule: script-fmt.multi-line-quote -->
- 集めるブロック・関数のブロックで、引用行を含むものは、いつも複数行の形にする（引用行は書かれたまま残す）。 <!-- rule: script-fmt.blocks-with-quotes -->
- 行の途中のコメント（引用行の `」`・安定 ID の後ろ。[1.5](01-lines.md#15-本文)）は、行の本体の後ろに、半角スペース 2 つを置いて続ける。素の行の途中の `//` は本文なので、変えない。 <!-- rule: script-fmt.trailing-comments -->
- 素の行と引用行の `#id` は、本文（または `」`）の後ろに、半角スペース 1 つを置く。identity と `「` の間は、空けない。 <!-- rule: script-fmt.stable-id-space -->

## 3.2 選択肢の `=>` のそろえ

- [language の 15.11](../../language/15-format.md#1511-位置のそろえ) の `choice` の `=>` のそろえで、`=>` の前の部分には `「…」`・`once`・`if 条件`・`#id` を含める。`=>` の前の部分が複数の行にまたがる選択肢（複数行の引用行）は、組に入れず、`=>` の前を空白 1 つにする。 <!-- rule: script-fmt.align -->

```
choice {
    「はい」 #yes                 => { jump accept }
    「いいえ、断る」 if brave #no => { jump refuse }
}
```

- そろえるための空白は、本文ではない（`hash` と安定 ID に影響しない）。 <!-- rule: script-fmt.align-not-body -->
