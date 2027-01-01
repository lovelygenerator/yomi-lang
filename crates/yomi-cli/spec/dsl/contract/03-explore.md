# 3. 不変条件と順序

## 3.1 不変条件

- `invariant` の式は、契約のモジュールの環境（モジュール変数と、そのモジュールの宣言。ローカル変数はない）で評価する Yomi の式である（`Vm::evaluate_module`。[host の 9.10](../../host/09-debug.md)）。型は `bool` でなければならない。 <!-- rule: contract-invariant.environment -->
- 探索（[host の 8 章](../../host/08-test.md)）のあいだ、停止点に着くたび・待機中の状態に着くたび・終わりに着くたびに、すべての契約の不変条件を、書いた順に評価する（`ExploreHost::inspect`）。最初の探索の `run` の前の状態は、評価しない。 <!-- rule: contract-invariant.when -->
- 偽になったとき、または評価が実行時エラーになったとき、その状態を**破れた状態**とし、そこへの経路（種と答えの列）・その時点のモジュール変数の値を報告する。破れた状態から先は探索しない。 <!-- rule: contract-invariant.violation -->
- 幅優先の探索なので、報告の経路は、その状態への最短の経路である。同じ不変条件が同じ停止点で破れたときは、最初の 1 つだけを報告する。 <!-- rule: contract-invariant.shortest-path -->
- 探索は、状態の数（`max_states`）と経路の深さ（`max_depth`）で有界である。打ち切ったときは、その先で破れることがある。 <!-- rule: contract-invariant.bounds -->

## 3.2 順序と回数（`protocol`）

`protocol` は、1 つの経路の上で、停止型コマンドに止まる順序と回数を決める。外への入出力は停止型コマンドだけ（[host の 2.3](../../host/02-registry.md)）なので、外から見た振る舞いの順序は、停止型コマンドに止まる順序で書ける。

| 行 | 破れるとき |
| --- | --- |
| `protocol <a> before <b>` | `<b>` に止まったとき、その経路で `<a>` に一度も止まっていない |
| `protocol <a> at most <n>` | `<a>` に止まったとき、その経路で `<a>` に止まった回数（今回を含む）が `<n>` を超える |
| `protocol <a> never after <b>` | `<a>` に止まったとき、その経路で `<b>` に前に止まったことがある |
| `protocol <a> eventually` | （不安定）終わりに着いたとき、その経路で `<a>` に一度も止まっていない |
| `protocol <b> leads to <a>` | （不安定）終わりに着いたとき、その経路で最後に `<b>` に止まった後に、`<a>` に止まっていない |

- コマンドは、`uses` と同じく正式な名前で書き、先頭の `@` は任意。停止型のコマンドでなければならない（`::*` は書けない）。`<n>` は 0 以上の整数。 <!-- rule: contract-protocol.names -->
- 「止まった」は、探索がその停止点に着いたこと（答えの前）を数える。2 つ以上の流れが同時に待つときは、流れごとに、その停止点に止まったときに 1 回だけ数える（ほかの流れに答えても、数え直さない）。1 回の `run` で複数の流れが止まったら、止まった順に数える。台本がどのモジュールから呼んだかも問わない（契約のモジュールは、報告の対象を示すだけ）。 <!-- rule: contract-protocol.stopped -->
- 「起きたこと」として記録する側のコマンド（`before` の前・`never after` の後ろ・`at most`・`eventually`・`leads to` の後ろ）には、`returns <JSON の値>` を付けられる：`protocol @shop::approve returns true before @shop::pay`。付けたコマンドは、止まったときではなく、その値で答えたとき（探索が答えを渡したとき）を数える。値は、コマンドの戻り値の型の値を JSON（[host の 2.8](../../host/02-registry.md#28-宣言ファイル) の値の形）で書く。`<b>`（`before` の後ろ・`never after` の前・`leads to` の前）には付けない（止まった時点では答えがまだない）。 <!-- rule: contract-protocol.recorded -->
- `before`・`at most`・`never after` を確かめる時と報告は、不変条件と同じ（着くたび。破れた状態から先は探索しない。最短の経路を報告し、同じ規則が同じ停止点で破れたときは最初の 1 つだけ）。`eventually` と `leads to` は、終わり（`ensures` と同じ）に着いたときだけ確かめ、終わらない経路は対象にしない（`terminates within`・`can always end` で確かめる）。同じ状態で複数の規則が破れたときは、`invariant`・`ensures`・`protocol`・`terminates within` の順で最初の 1 つを報告する。 <!-- rule: contract-protocol.checked-when -->
- 探索の状態の比べには、`protocol` を確かめるための記録（`before`・`never after`・`eventually` は起きたかどうか、`at most` は `<n> + 1` までの回数、`leads to` は `<b>` にまだ止まっていない・その後の `<a>` がまだ・`<a>` に止まった、の 3 つ）を含める。同じ VM の状態でも、記録が違えば別の状態である。 <!-- rule: contract-protocol.state -->

## 3.3 終わりと入るときの条件（`ensures`・`requires`）

- `ensures <式>` は、終わり（`Yield::End`。`frames` のときは経路の終わり）に着いたときだけ、`invariant` と同じ環境で評価する。停止点と待機中では評価しない。 <!-- rule: contract-ensures.at-end -->
- `label <ラベル> { requires <式> }` は、そのラベルに入るたびに、入った直後（ラベルの最初の命令の前）に評価する。入るとは、開始・`jump`・`call`・`spawn`・ホストの `start_label`（`frames` を含む）でそのラベルの実行を始めることで、`fn` から戻ったときやラベルの中のループで先頭に戻ったときは含めない。 <!-- rule: contract-requires.at-entry -->
- `requires` の式の環境は、そのラベルの引数と、契約のモジュールの環境（`invariant` と同じ）である。 <!-- rule: contract-requires.environment -->
- `spawn` で始めた流れは、その流れが初めて動くときに入ったとする（[host の 9.2](../../host/09-debug.md) の入るイベント）。インラインの `spawn { … }` のブロックは、ラベルではないので対象にならない。 <!-- rule: contract-requires.spawn -->
- 偽になったとき、または評価が実行時エラーになったときに破れたとする。報告と、破れた状態から先を探索しないことは、`invariant` と同じ。`requires` の報告の場所は、ラベルの名前（`モジュール::ラベル`）である。 <!-- rule: contract-requires.violation -->

## 3.4 着けること（`reach`）

- `reach <対象>` は、どれかの種のどれかの経路で、その対象に着けることである。対象は、ラベル（`ラベル`・`モジュール::ラベル`。モジュールを省くと契約のモジュール）か、安定 ID のある停止点（`ラベル#id`・`モジュール::ラベル#id`）。ラベルは入ったとき（[3.3](#33-終わりと入るときの条件ensuresrequires) の「入る」）、停止点は探索がその停止点に着いたときに、着いたとする。 <!-- rule: contract-reach.target -->
- `where <式>` があれば、着いたときに式が真であることも求める。環境は、ラベルなら `requires` と同じ、停止点ならその停止点で止まっている流れのフレーム（0 番目）のローカル変数と、契約のモジュールの環境である。評価が実行時エラーになったときは、着いたとしない。 <!-- rule: contract-reach.where -->
- 判定は、探索が終わってから行う。着いた経路があれば満たす（最初に見つけた経路が証拠で、幅優先なので最短）。なければ、探索が全体を調べ終えていたとき（打ち切り・`max_depth`・最初の違反での停止・破れた状態・実行時エラーの経路・答えられない停止点がない）は**着けない**、そうでなければ**分からない**として破れたとする。 <!-- rule: contract-reach.judged-after -->

## 3.5 終わるまでの長さと進行不能（`terminates within`・`can always end`）

この節の 2 つの条件は不安定で、1.0 の安定の約束に入れない（[1.1](01-file.md#11-書き方)）。

- `terminates within <n>` は、どの経路も、開始から `n` 個以内の答えで終わりに着くことである。答えの数は、`max_depth`（[host の 8.1](../../host/08-test.md#81-探索の-api)）と同じに数える（`()` の答え・選択・フレームの開始を含む）。終わりでない状態（停止点・待機中）に着いたとき、そこまでの答えの数が `n` 以上なら破れたとする。`n` は 0 以上の整数。 <!-- rule: contract-liveness.terminates-within -->
- 探索の状態の比べには、答えの数（`n` で飽和させたもの）を含める。状態の数は、最大で `n + 1` 倍になる。 <!-- rule: contract-liveness.state -->
- `can always end` は、探索で着いたどの状態からも、終わりに着く続きがあることである。探索の報告の `dead_ends`（[host の 8.2](../../host/08-test.md#82-報告)）にある状態を、破れた状態とする。調べていない続き（打ち切り・`max_depth`・答えられない停止点・エラー・破れた状態）がある状態は、破れたとしない。 <!-- rule: contract-liveness.can-always-end -->
- 反復深化の探索（`SearchStrategy::IterativeDeepening`、[host の 8.1](../../host/08-test.md#81-探索の-api)）は状態のつながりを持たないので、`can always end` は**分からない**、`reach` は着いた経路がなければ**分からない**とする。 <!-- rule: contract-liveness.iddfs -->

## 3.6 契約の属性との関係

- 台本の契約の属性（[language の 3.10](../../language/03-items/10-contracts.md)）は、探索の実行の中で VM が確かめ、破れは実行時エラー（`requires_failed`・`ensures_failed`・`invariant_failed`）の経路として報告する（[host の 6.27](../../host/06-cli/27-verify.md)）。契約ファイルの `invariant`・`ensures`・`requires` と同じ条件を、両方に書いてもよい（両方で確かめる）。 <!-- rule: contract-attrs.also-checked -->
- **補足**：契約ファイルの `ensures` はスクリプト全体の終わり、属性の `#[ensures]` は呼んだ側へ戻るとき、と確かめる時が違う。

## 3.7 試さなかった規則

探索の間に一度も確かめる機会のなかった規則は、破れていなくても、成り立つとは言えない。`yomi verify` は、この規則を**試さなかった規則**として知らせる（[host の 6.27](../../host/06-cli/27-verify.md)）。

例：`label never { requires tries > 100 }` は、どの経路も `never` に入らなければ、試さなかった規則である。

- 規則を試したとみなすのは、どれかの種のどれかの経路が、次の表のとおりになったとき。 <!-- rule: contract-untried.when-tried -->

  | 規則 | 試したとみなすとき |
  | --- | --- |
  | `invariant` | 停止点・待機中・終わりのどれかに着いた |
  | `ensures`・`protocol <a> eventually` | 終わりに着いた |
  | `requires` | そのラベルに入った |
  | `protocol <a> before <b>` | `<b>` に止まった |
  | `protocol <a> at most <n>` | `<a>` に止まった。`<n>` が 0 のときは、いつも試したとみなす |
  | `protocol <a> never after <b>` | `<a>` と `<b>` のそれぞれに止まった（同じ経路でなくてよい） |
  | `protocol <b> leads to <a>` | `<b>` に止まった経路が、終わりに着いた |

- `returns` を付けたコマンドは、その値で答えた後に次の停止点・待機中・終わりに着いたときに、止まったとみなす。 <!-- rule: contract-untried.returns -->
- 破れた規則は、試した規則である。破れた状態では、報告した規則だけを試したとみなし、同じ状態のほかの規則は、試したとみなさない（確かめるのは最初に破れた規則までで、その先は探索しないため）。 <!-- rule: contract-untried.broken -->
- 最初に破れた規則で探索をやめたときは、試さなかった規則を知らせない。 <!-- rule: contract-untried.halted -->
- `reach`・`terminates within`・`can always end`・`uses`・`modifies` と、台本の契約の属性は、対象にしない。`reach` は、着かなければ破れになる（[3.4](#34-着けることreach)）。 <!-- rule: contract-untried.not-covered -->
