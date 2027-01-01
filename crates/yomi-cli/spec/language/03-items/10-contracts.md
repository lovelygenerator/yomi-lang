## 3.10 契約（`#[requires]`・`#[ensures]`・`#![invariant]`）

`fn`・ラベル・メソッドに入るときと戻るときに成り立つ条件と、モジュールの停止点ごとに成り立つ条件を、属性で書く。条件は `bool` の Yomi の式で、実行のときに確かめ、`yomi verify`（[host/06-cli/27-verify.md](../../host/06-cli/27-verify.md)）で分岐を探索して確かめる。`#[requires]`・`#[ensures]` は、Rust の（nightly の）contracts と同じ形である。

```yomi
#![invariant(gold >= 0)]

save var gold: int = 100

#[requires(price > 0)]
#[ensures(|r| r == (old(gold) >= price))]
pub fn can_buy(price: int) -> bool {
    gold >= price
}

#[requires(price > 0 && gold >= price)]
#[ensures(|_| gold == old(gold) - price)]
label buy(price: int) {
    gold -= price
}
```

```ebnf
contract_attr    = requires_attr | ensures_attr ;
requires_attr    = "#[" "requires" "(" expression ")" "]" ;
ensures_attr     = "#[" "ensures" "(" "|" ( identifier | "_" ) "|" expression ")" "]" ;
inner_attribute  = "#![" "invariant" "(" expression ")" "]" ;
```

（`contract_attr` は `attribute`（[3.9](09-attributes.md)）の選択肢の 1 つ。`inner_attribute` はモジュールのファイルの先頭に置ける（[9.1](../09-modules/01-modules.md) の `module`）。`old(式)` は、構文では関数の呼び出しと同じ形で、`#[ensures]` の条件の中だけ入口の値を表す。）

### 書き方

- `#[requires(式)]`・`#[ensures(|r| 式)]` は、宣言の直前の行に書く（[3.9](09-attributes.md) の属性と同じ）。1 つの宣言に、それぞれ何個でも書ける（`duplicate_attribute` にならない）。書いた順に確かめる。 <!-- rule: contract.form -->
- `#[ensures]` の中は、引数が 1 つのラムダの形だけ（型の注釈・パターン・`mut`・戻り値の型は書かない）。引数は戻り値で、使わないときは `_`。戻り値のない（`()` の）`fn`・ラベルでも `|_| …` と書く。ほかの形は `invalid_attribute`。 <!-- rule: contract.ensures-lambda -->
- `#![invariant(式)]` は、モジュールのファイルの先頭（`//!` のドキュメントコメントの後、宣言の前）に、字下げせずに書く。何個でも書ける。ほかの位置の `#![invariant]` は `misplaced_attribute`。 <!-- rule: contract.invariant-form -->
- 付けられる宣言：
  - `#[requires]`・`#[ensures]`：`fn`、ラベル、固有の `impl`（[3.7](07-impl.md)）の中の `fn`、`trait`（[3.6](06-traits.md)）の中の `fn`（既定の本体があってもなくても）。 <!-- rule: contract.where -->
  - `impl トレイト for 型` の中の `fn` には付けられない（`misplaced_attribute`）。`trait` の条件を受け継ぐ（下の「`trait`」）。 <!-- rule: contract.not-on-trait-impl -->
  - `const`・型・モジュール変数には付けられない（`misplaced_attribute`）。 <!-- rule: contract.not-on-others -->

### 条件の式

- 条件の型は `bool`。違うと `condition_not_bool`（`if` の条件と同じ）。 <!-- rule: contract.bool -->
- 読める名前：その宣言の引数、`self`、モジュールの宣言（定数・`fn`・型）、モジュール変数（`save var`・`persistent var`）、`use` した名前。`#![invariant]` は引数を持たない。 <!-- rule: contract.readable-names -->
- `#[ensures]` の中では、ラムダの引数（戻り値）と `old(式)` も使える。`old(式)` は、入口（`#[requires]` を確かめた直後）での式の値である。`#[ensures]` の中の `old(…)` は、利用者が `old` という `fn` を宣言していても入口の値を指す。`#[ensures]` の外の `old(…)` は、利用者の `old` がなければ `old_outside_ensures`。 <!-- rule: contract.old -->
- 条件は、確かめても確かめなくても実行の結果が変わらない式でなければならない。書けるのは、`fn` の本体の式（[3.1](01-functions.md)）として書けるもののうち、次を除いたもの。除いたものを使うと `contract_side_effect`（引数 `what`・`name`）。
  - 乱数を進めるもの：`random`・`random_float`・`choose`（`what` は `random`）。条件から呼んだ `fn` の中の乱数は使えるが、条件と `old(…)` を評価したあと、乱数の状態（名前つきの系列も）を評価の前に戻す。 <!-- rule: contract.pure.random -->
  - 定数でない問い合わせ型のコマンド（`what` は `command`）。 <!-- rule: contract.pure.command -->
  - 書き換えるもの：変数への代入（`write`）、`&mut`（`mut_ref`）。 <!-- rule: contract.pure.write -->
  - ブロック式・`loop`（`block`）、呼び出しの引数でない所のラムダ（`lambda`）。呼び出しの引数に渡すラムダは書ける（`xs.iter().all(|x| x > 0)`）。その本体にも、この一覧の決まりが当てはまる。 <!-- rule: contract.pure.block-lambda -->
  - `?`（`question`）。条件を確かめている `fn` から抜けてしまうため。`is_some()`・`unwrap_or(…)`・`match` で書く。呼び出しの引数に渡すラムダの中の `?` は、そのラムダから抜けるだけなので書ける。 <!-- rule: contract.pure.question -->

### 確かめる時

- `#[requires]`：呼ばれるたびに、引数を受け取った直後、本体の最初の文の前。どの方法で入っても確かめる（`fn`・メソッドの呼び出し、関数の値としての呼び出し、ラベルの `call`・`spawn`・開始、ホストからの開始・呼び出し）。 <!-- rule: contract.when.requires -->
- `#[ensures]`：呼んだ側へ戻るとき（`return`、本体の終わり、`?` が `None`・`Err` を返すとき）だけ。`end` で実行全体を終えるとき、ほかのラベルへ移るとき、実行時エラーのときは確かめない。停止点は出口に数えない。 <!-- rule: contract.when.ensures -->
- `#![invariant]`：そのモジュールのコードが停止点で止まる直前（選択肢を出す前を含む）と、終わり（`end`、開始のラベルの本体の終わり）の直前に。モジュールのすべての `#![invariant]` を書いた順に確かめる。 <!-- rule: contract.when.invariant -->
- 確かめるのは、`VmConfig::contracts`（[host/01-execution/](../../host/01-execution/README.md)）が `Check`（既定）のときだけ。`Skip` のときは条件も `old(…)` も評価しない。どちらでも、破れないかぎり実行の結果は同じ（上の「条件の式」の制限による）。 <!-- rule: contract.when.config -->

### 破れたとき

- 条件が偽なら、実行時エラー（`requires_failed`・`ensures_failed`・`invariant_failed`）で止まる。ほかの実行時エラーと同じく、`run`・`resume` が `VmError` を返す。位置は、破れた時点の位置（条件を確かめたフレームのモジュール・ラベル・行。行は条件の属性の行）。呼び出しの列は、ほかの実行時エラーと同じく `VmError` から読める。 <!-- rule: contract.failure -->
- 条件の評価が実行時エラー（`division_by_zero` など）になったときは、そのエラーのまま返す。 <!-- rule: contract.eval-error -->
- 報告には、呼んだ側が判断できる情報を付ける（[13.8](../13-diagnostics/08-runtime-codes.md) の引数。Rust の API では `ContractBreach`）：
  - `name`：`#[requires]`・`#[ensures]` は項目のパス（`main::buy`、メソッドは `main::Sq::scale`）、`#![invariant]` はモジュールの名前。 <!-- rule: contract.failure.name -->
  - `condition`：条件の式の文（書いたまま。`#[ensures]` は `|r|` を除いた本体）。 <!-- rule: contract.failure.condition -->
  - `decl_line`・`decl_col`：条件の属性の位置。 <!-- rule: contract.failure.position -->
  - `values`：条件に関わる値の名前と値。`#[requires]` は引数（`self` を含む）、`#[ensures]` は戻り値（`return`）と、その条件に書いた `old(…)` の値（名前は、その項目の `old(…)` を書いた順に数えた `old#1`・`old#2`…）、`#![invariant]` は条件が読んだモジュール変数。値はデバッグの表示（[host/01-execution/](../../host/01-execution/README.md)）。 <!-- rule: contract.failure.values -->

### `trait`

- `trait` の中の `fn` の条件は、そのトレイトのすべての `impl` のメソッドに掛かる。呼び出しが静的でも `dyn` でも、型引数の制約を通しても、同じに確かめる。 <!-- rule: contract.trait.applies-to-impls -->
- `impl` の側では足せも弱めもできない（上の「書き方」）。条件の引数の名前は `trait` の宣言の名前で読み、`impl` の側の名前が違っても、同じ位置の引数の値を指す。 <!-- rule: contract.trait.impl-cannot-change -->

### セーブ

- 止まっているラベルのフレームは、`old(…)` の値を隠れた局所変数として持ち、セーブ・スナップショットに入る（[host/04-save/](../../host/04-save/README.md)）。セーブの形式は変わらない。 <!-- rule: contract.save.old-values -->
- ロード・ホットリロードで、そのラベルの `#[ensures]` の `old(…)` の数や並びが変わり、値をフレームに戻せないときは、その値を持たない（ロードは失敗しない）。そのフレームの出口では、その `old(…)` を含む `#[ensures]` を確かめない。 <!-- rule: contract.save.old-changed -->

### 道具

- `yomi fmt`（[15 章](../15-format.md)）は、条件を書いたまま保ち、属性の行を宣言と同じ字下げにそろえる。 <!-- rule: contract.fmt -->
- エディタ（[host/17-editor.md](../../host/17-editor.md)）は、宣言のホバーに条件を出し、`#[requires]`・`#[ensures]` の中で宣言の引数を、`#[ensures]` の中で `old` を補完する。 <!-- rule: contract.editor -->
- `yomi verify` は、契約のファイルがなくても、台本に契約の属性があれば動き、破れを探索の実行時エラーとして報告する（[host/06-cli/27-verify.md](../../host/06-cli/27-verify.md)）。 <!-- rule: contract.verify -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`contract_side_effect`](../13-diagnostics/07-codes-modules.md) | エラー | 契約の条件に、乱数を進めるもの・書き換えるもの・定数でないコマンド・ブロック式・ラムダ・`?` を書いた |
| [`old_outside_ensures`](../13-diagnostics/07-codes-modules.md) | エラー | `#[ensures]` の外で `old(…)` を使った |
| [`invalid_attribute`](../13-diagnostics/07-codes-modules.md) | エラー | 属性の引数の形が違う（`#[ensures]` がラムダの形でないなど） |
| [`misplaced_attribute`](../13-diagnostics/07-codes-modules.md) | エラー | 付けられない場所の属性 |
| [`condition_not_bool`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 条件が `bool` でない |
| [`requires_failed`](../13-diagnostics/08-runtime-codes.md) | エラー | 入るときの条件が偽 |
| [`ensures_failed`](../13-diagnostics/08-runtime-codes.md) | エラー | 戻るときの条件が偽 |
| [`invariant_failed`](../13-diagnostics/08-runtime-codes.md) | エラー | モジュールの不変条件が偽 |

### Rust との違い

- `old(…)` は Rust の contracts にない（Rust は入口の値をクロージャの外で取る）。
- `#![invariant]` は Rust にない。
- 条件に書ける式を、結果を変えないものに限る（Rust は副作用を禁じないが、Yomi は確かめる・確かめないで実行が変わらないことを保つ）。
- `impl トレイト for` のメソッドに条件を書けない（`trait` の条件を受け継ぐ）。
- 確かめるかどうかは、ビルドの種類ではなく `VmConfig::contracts` で決める（既定は確かめる）。

### 関連

- [3.9 属性](09-attributes.md)
- [3.6 トレイト](06-traits.md)
- [10 章 ラベル](../10-labels.md)
- [11 章 停止点](../11-stops-fibers/README.md)
