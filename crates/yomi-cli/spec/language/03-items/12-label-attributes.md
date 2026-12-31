## 3.12 ラベルの属性（`#[history(local)]`・`#[explore(skip)]`）

ラベルの扱いを、道具とホストに伝える属性である。どちらも、会話の途中で開く小さなゲームのように、停止点を何度も通るラベルに付ける。`#[history(local)]` を付けたラベルの中で通った停止点は、ラベルを抜けると履歴から消える。`#[explore(skip)]` を付けたラベルには、分岐の探索（[host/08-test.md](../../host/08-test.md)）が中へ入らず、戻り値の候補を順に試す。ふつうの実行の進み方は、どちらを付けても変わらない。

```yomi
use std::log
use std::flow

enum Prize {
    Coin,
    Gem,
}

label start {
    @log::info("どの箱を開ける？")
    let prize = call open_box()
    match prize {
        Prize::Coin => @log::info("銅貨だった。")
        Prize::Gem => @log::info("宝石だ！")
    }
}

/// 錠前を開ける小さなゲーム。
#[history(local)]
#[explore(skip)]
label open_box() -> Prize {
    for _ in 0..3 {
        @flow::wait_input()
    }
    return if random(1, 2) == 1 { Prize::Coin } else { Prize::Gem }
}
```

```ebnf
label_attr = "history" "(" "local" ")" | "explore" "(" "skip" ")" ;
```

構文は [3.9 属性](09-attributes.md) の `attribute` の一つである。

### 書き方

- どちらも、ラベルにだけ付けられる。ほかの宣言に付けると `misplaced_attribute`（引数 `name` は `history` か `explore`）。2 つを同じラベルに付けてよい。 <!-- rule: label-attr.where -->
- かっこの中は、`local`・`skip` だけ。省くか、ほかのものを書くと `invalid_attribute`。 <!-- rule: label-attr.argument -->

### `#[history(local)]` の規則

- ラベルにいる間（そこから `call` した先のラベルを含む）に通った停止点は、ふつうに履歴（[host の 4.3](../../host/04-save/03-body.md)）に残る。ラベルを抜けたときに、その記録を履歴から取り除く。 <!-- rule: history-local.dropped-on-leave -->
- 抜けるのは、`return` か末尾で戻るとき、`jump` でほかのラベルへ移るとき、流れが終わるとき（取り消し・実行時エラーを含む）、台本が `end` で終わるとき、ホストがほかのラベルを始めるとき。もう一度入れば、新しく数え直す。 <!-- rule: history-local.leaving -->
- 入れ子のときは、内側のラベルを抜けると、内側の記録だけが消える。 <!-- rule: history-local.nested -->
- `select`（[11.4](../11-stops-fibers/04-fibers.md)）の腕の停止点は、その `select` を書いた流れのものとして扱う。ラベルの中で `spawn` した流れの停止点は、対象にしない（その流れの履歴として残る）。 <!-- rule: history-local.select-arms -->
- 履歴が上限の件数に達したら、`#[history(local)]` のラベルの中の記録を、古いものから先に捨てる。それがなければ、最も古い記録を捨てる。いま通った停止点の記録は、いつも残す。そのため、中で何度止まっても、入る前の記録は、上限に達したときの 1 件のほかは消えない。 <!-- rule: history-local.limit -->
- ホストが戻るために積むスナップショット（[host/04-save/](../../host/04-save/README.md) の [4.7](../../host/04-save/07-rollback.md) の `SnapshotLog`）も、同じ決まりで捨てる。 <!-- rule: history-local.snapshots -->

### `#[explore(skip)]` の規則

- 探索（`yomi test`・`yomi verify` など）は、このラベルに入ると、本体を実行せずに、戻り値の候補の数だけ分かれて、呼び出しの次へ進む。`call`・`spawn`・`jump` のどれで入っても同じである。 <!-- rule: explore-skip.not-run -->
- 候補は、戻り値の型で決まる。 <!-- rule: explore-skip.candidates -->

  | 戻り値の型 | 候補 |
  | --- | --- |
  | なし（`()`） | `()` の 1 つ |
  | `bool` | `true`・`false` |
  | データを持つバリアントのない `enum` | 宣言の順に、すべてのバリアント |

  ほかの型のラベルに付けると `explore_skip_return`（引数 `name` はラベルの名前、`type` は戻り値の型）。
- 本体が書き換えるはずのモジュール変数は、変わらない。結果は戻り値で返す。 <!-- rule: explore-skip.variables-unchanged -->
- 本体の契約（[3.10](10-contracts.md)）は確かめない。 <!-- rule: explore-skip.contracts -->
- ラベルには入ったものとして数える。中の停止点と選択肢は、着かなかったもの・選ばれなかったものに数えず、飛ばしたラベルとして報告する。 <!-- rule: explore-skip.coverage -->
- 探索の開始のラベルに付いているときと、`#[test]`（[3.11](11-tests.md)）・ふつうの実行では、中へ入る。 <!-- rule: explore-skip.not-applied -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`explore_skip_return`](../13-diagnostics/07-codes-modules.md) | エラー | `#[explore(skip)]` のラベルの戻り値の型から、候補を作れない |
| [`invalid_attribute`](../13-diagnostics/07-codes-modules.md) | エラー | `history(local)`・`explore(skip)` の形でない |
| [`misplaced_attribute`](../13-diagnostics/07-codes-modules.md) | エラー | ラベル以外に付けた |

### Rust との違い

- どちらも Rust にはない（履歴と探索は Yomi の働き）。書き方は Rust の属性に合わせている。

### 関連

- 属性の書き方：[3.9](09-attributes.md)
- ラベル：[10 章](../10-labels.md)
- 履歴：[host の 4.3](../../host/04-save/03-body.md)
- 探索：[host/08-test.md](../../host/08-test.md)、`yomi test`（[host の 6.17](../../host/06-cli/17-test.md)）
