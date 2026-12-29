## 13.14 一覧と実装の一致

- [13.5](05-codes.md)〜[13.11](11-decls-codes.md) の表（`<!-- codes:… -->` の行の次の表）は、DSL の仕様の診断コードの表と合わせて、コアの `all_codes()`（`DiagCode::ALL` と、各種類の `code()`）と、組ごとに、コードの集合・引数の名前の集合・重大度が一致する。コアのテスト（`tests/spec_docs/spec_codes.rs`）が、表を読んで確かめる。表にあってコードにないもの、コードにあって表にないもの、の両方を失敗にする。 <!-- rule: codes-list.matches-implementation -->
- **補足**：コードを足す・消す・改めるときは、実装（`DiagCode` の一覧・`as_str`・`arg_names`・`severity`、または各種類の `code()` と `yomi-core` の一覧）、`yomi-core` の FTL（`locales/{en,ja}/messages.ftl`）、この表を、同時に直す。FTL に、全コードのキーがそろっていることは、`yomi-core` のテスト（`yomi_core::messages` のテスト）が確かめる。
