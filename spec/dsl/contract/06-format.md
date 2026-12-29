# 6. 標準書式

`yomi fmt`（[host の 6.13](../../host/06-cli/13-fmt.md)）と Language Server の整形（[host の 6.12](../../host/06-cli/12-lsp.md)）は、契約ファイルをこの節の形に整える。行の並び・コメント・式・JSON の値は変えない。

## 例

整える前：

```text
contract shop for shop {
  invariant  gold >= 0


  modifies gold ,debt
  input   shop::ask in 1 ..= 3   // 1 から 3
  label pay {

      uses   @flow::wait
  }
}
contract other for other {
  can   always   end
}
```

整えた後：

```text
contract shop for shop {
    invariant gold >= 0

    modifies gold, debt
    input shop::ask in 1..=3  // 1 から 3
    label pay {
        uses @flow::wait
    }
}

contract other for other {
    can always end
}
```

## 規則

- **字下げ**：`contract` の行は 0、契約の中の行は 4、`label` の中の行は 8 の空白。閉じの `}` は、その開きの行にそろえる。コメントだけの行も、その場所の字下げにする。 <!-- rule: contract-fmt.indent -->
- **語の間**：キーワード・名前・数の間を空白 1 つにする。
  - `uses`・`modifies` の一覧は `, ` で区切る。 <!-- rule: contract-fmt.lists -->
  - `input` の範囲は `<コマンド> in <下限>..=<上限>`（`..=` の前後に空白を置かない）、JSON の値は `<コマンド> = <値>`。 <!-- rule: contract-fmt.input-range -->
  - `event` は `event <名前>` または `event <名前> = <値>`。 <!-- rule: contract-fmt.event -->
  - `reach` は `reach <対象>` または `reach <対象> where <式>`。 <!-- rule: contract-fmt.reach -->
  - `protocol` は、文字列（`"…"`）の外の空白を 1 つにする。 <!-- rule: contract-fmt.protocol -->
- **書いたままのもの**：
  - 行の並び（[1.1](01-file.md#11-書き方) の順に並べ替えない）。 <!-- rule: contract-fmt.order-kept -->
  - 式（`invariant`・`ensures`・`requires`・`where` の後ろ）と JSON の値（`input`・`event` の `=` の後ろ）。前後の空白だけ除く。 <!-- rule: contract-fmt.expressions -->
  - コマンドの名前の先頭の `@`（付けても付けなくてもよい書き方を変えない）。 <!-- rule: contract-fmt.at-sign -->
- **空の行**：2 つ以上続けず 1 つにする。`{` の直後と `}` の直前の空の行は除く。契約と契約の間は空の行 1 つにする。ファイルの始めと終わりの空の行は除き、ファイルは改行 1 つで終える。 <!-- rule: contract-fmt.blank-lines -->
- **行末のコメント**（`//`）：コードとの間を空白 2 つにする。行末の空白は除く。 <!-- rule: contract-fmt.trailing-comments -->
- **読めないファイル**：[5 節](05-errors.md) の読む（`parse`）ときのエラーがあるファイルは整えない。エラーを返す（`yomi fmt` は出して終了コード 1）。名前を確かめる（`validate`）エラーは、整えることを妨げない。 <!-- rule: contract-fmt.unreadable -->

## 関連

- 標準書式の API：`yomi_contract::format`（[host の 22.5](../../host/22-contract.md#225-api)）
- コア言語の標準書式：[language の 15 章](../../language/15-format.md)
