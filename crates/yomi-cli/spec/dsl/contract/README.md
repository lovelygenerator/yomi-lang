# 契約ファイル

契約ファイル（`名前.contract.yomi`）は、台本を書き換えずに、台本の外から「守ること」を書く DSL である。モジュールを 1 つ名前で指し、そのモジュールが呼んでよいコマンド（`uses`）・書いてよいモジュール変数（`modifies`）・停止点と終わりのたびに成り立つ式（`invariant`）・終わりで成り立つ式（`ensures`）・ラベルに入るときに成り立つ式（`requires`）・停止型コマンドの順序と回数（`protocol`）・着けること（`reach`）・終わるまでの長さ（`terminates within`）・進行不能がないこと（`can always end`）を書く。`uses` と `modifies` は台本を動かさずに確かめ、ほかは分岐の探索（[host の 8 章](../../host/08-test.md)）で確かめて、破れたときは、そこへの最短の経路（種と答えの列）を返す。`reach` は、着いた経路（証拠）を返す。

契約は、モジュール・ラベル・モジュール変数・コマンド・停止点という、コンパイルした後にも残る名前だけで対象を指す。そのため、コア言語・台本DSL・方言（[host の 20 章](../../host/20-dialects.md)）のどのファイルで書いたモジュールにも、同じ契約が掛けられる。条件は Yomi の式（[language の 6 章](../../language/06-expressions/README.md)）で書く。

1 つの関数・ラベルの局所の条件は、台本の中に契約の属性（`#[requires]`・`#[ensures]`・`#![invariant]`。[language の 3.10](../../language/03-items/10-contracts.md)）でも書ける。属性は実行のたびに VM が確かめ、契約ファイルは `yomi verify`（[host の 6.27](../../host/06-cli/27-verify.md)）が確かめる。モジュール全体の規則（順序・着けること・呼べるコマンドなど）は契約ファイルに書く。読み書きの API は、クレート `yomi-contract`（[host の 22 章](../../host/22-contract.md)）にある。

- [1. 契約ファイル](01-file.md)
  - [1.1 書き方](01-file.md#11-書き方)
  - [1.2 ファイルとモジュール](01-file.md#12-ファイルとモジュール)
- [2. `uses` と `modifies`](02-static.md)
- [3. 不変条件と順序](03-explore.md)
- [4. 答えの候補](04-answers.md)
- [5. 契約ファイルのエラー](05-errors.md)
- [6. 標準書式](06-format.md)
- [付録. 契約ファイルの文法のまとめ](appendix-grammar.md)
