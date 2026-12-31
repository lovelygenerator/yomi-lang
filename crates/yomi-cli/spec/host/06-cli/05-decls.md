## 6.5 `yomi decls`

```
yomi decls
```

組み込みの登録表（標準パッケージ。[6.1](01-common.md)）の宣言ファイル（JSON）を、標準出力に書く。形式は [2.8](../02-registry.md#28-宣言ファイル)。同じ版なら、出力は毎回同じ。`doc` は、表示言語（[6.1](01-common.md) の `--lang`）のリファレンスの文面（[host/19-reference.md](../19-reference.md)）の説明。終了コード 0（標準出力に書けなければ 1）。

書いたファイルは、`yomi check --decls`・`yomi assign-ids --decls` に渡せる。ホスト独自のコマンドを持つ登録表の宣言ファイルは、ホスト（Rust）が `Registry::export_decls` で書き出す。
