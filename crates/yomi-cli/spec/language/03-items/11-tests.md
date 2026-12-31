## 3.11 テスト（`#[test]`）

`#[test]` を付けた `fn` とラベルはテストである。`yomi test`（[host の 6.17](../../host/06-cli/17-test.md)）が、分岐の探索の前に走らせる。中では組み込み関数 `assert`・`assert_eq`・`assert_ne`（[12.8](../12-builtins/08-functions.md)）で値を確かめる。`fn` は、停止点のない計算（当たり判定・ダメージの式・盤の操作など）を、例を挙げて確かめるために使う。ラベルは、毎フレーム動くゲームを始め、入力を与えて進め、時点ごとの状態を確かめるために使う。

```yomi
fn toggle(on: list<bool>, i: int) -> list<bool> {
    let mut b = on
    b[i] = !b[i]
    b
}

#[test]
fn toggle_flips_one_cell() {
    let b = toggle([false, false], 1)
    assert_eq(b, [false, true])
    assert(!b[0], "左のマスは変わらない")
}
```

```yomi
use sketch::frame
use sketch::play

save var x: int = 0

label start {
    loop {
        let { input } = @frame::tick()
        if input.keys_down.contains("ArrowRight") {
            x = (x + 2).min(100)
        }
    }
}

#[test]
label the_player_stops_at_the_wall {
    spawn start()
    @play::frames(10, frame::Input { keys_down: ["ArrowRight"], .. })
    assert_eq(x, 20)
    @play::frames(600, frame::Input { keys_down: ["ArrowRight"], .. })
    assert_eq(x, 100)
}
```

```ebnf
test_attr = "test" [ "(" "seed" "=" int_literal ")" ] ;
```

構文は [3.9 属性](09-attributes.md) の `attribute` の一つである。

### 規則

- `#[test]` は、モジュールの最上位の `fn` とラベルにだけ付けられる。`impl`・`trait` の中の `fn`・ほかの宣言に付けると `misplaced_attribute`（引数 `name` は `test`）。 <!-- rule: test-attr.where -->
- `#[test(seed = 7)]` は、テストの乱数の種を決める。種は 0 以上の整数のリテラル（10 進。`_` で区切れる）で、書かなければ `0`。ほかの引数を書くと `invalid_attribute`。 <!-- rule: test-attr.seed -->
- テストの `fn` とラベルは、引数・型引数を持たず、戻り値の型を書かない（`()` を返す）。`const fn` でもなく、ブロックを受け取るラベル（`yields`）でもない。違えば `invalid_test_fn`（引数 `name` は `fn` かラベルの名前、`reason` は `params`・`type_params`・`return`・`const`・`yields` のどれか）。 <!-- rule: test-attr.shape -->
- テストの `fn` は、ふつうの `fn` と同じく、ほかの `fn` から呼べる。`pub` を付けてもよい。どこからも呼ばれなくても、使われていない項目の警告は出さない。 <!-- rule: test-attr.fn-callable -->
- テストのラベルも、ふつうのラベルと同じく呼べる。どこからも呼ばれなくても、`label_falls_through`（[10.4](../10-labels.md)）の警告を出さない。 <!-- rule: test-attr.label-callable -->
- 走らせ方（[host の 6.17](../../host/06-cli/17-test.md)）：
  - プロジェクトのモジュール（依存のパッケージ（[9.5](../09-modules/05-visibility.md)）のモジュールを除く）の、すべてのテストを、モジュールの名前の順、同じモジュールの中では宣言の順に走らせる。 <!-- rule: test-attr.which-run -->
  - どのテストも、自分の種の乱数の状態から始める。モジュール変数は初期値である。`fn` のテストの中では書き換えられず（`fn` の規則のまま。[3.1](01-functions.md)）、ラベルのテストの中では書き換えられる。テストの間で状態は残らない。 <!-- rule: test-attr.fresh-state -->
  - 実行時エラーなく戻れば成功、実行時エラー（`assertion_failed` を含む）で止まれば失敗。`fn` は停止点を持たない（[3.1](01-functions.md)）ので、`fn` のテストはいつも 1 回の実行で終わる。 <!-- rule: test-attr.result -->
  - ラベルのテストは、末尾か `return`・`end` に着けば成功で、始めた流れが動いていても終わる。始めた流れの実行時エラー（[11.4](../11-stops-fibers/04-fibers.md) の「失敗」）も、`join` していなくても失敗にする。 <!-- rule: test-attr.label-result -->
  - ラベルのテストの間に、コマンドが警告（[host の 1.4](../../host/01-execution/04-run-resume.md) の `command_warnings`）を残したら、失敗にする。 <!-- rule: test-attr.command-warning -->
  - ラベルのテストの停止点には、[packages/play.md](../../packages/play.md) の決まりで答える。`sketch::play` のコマンドでゲームのフレームを進め、`flow::wait` は実際には待たずに仮想の時計で終わらせ（残りの短いものから）、答えられない停止点に着けば失敗にする。 <!-- rule: test-attr.label-answers -->
  - `#![invariant]`（[3.10](10-contracts.md)）は、テストの間も停止点ごとに確かめる。 <!-- rule: test-attr.invariant -->
  - 仕事の量・呼び出しの深さ・値の大きさの上限（[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）は、テストごとに数える。 <!-- rule: test-attr.limits -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`invalid_attribute`](../13-diagnostics/07-codes-modules.md) | エラー | `#[test]` に、`seed = 整数` のほかの引数を書いた |
| [`invalid_test_fn`](../13-diagnostics/07-codes-modules.md) | エラー | テストの `fn` かラベルが、引数・型引数・戻り値の型を持つか、`const fn` か、ブロックを受け取る |
| [`misplaced_attribute`](../13-diagnostics/07-codes-modules.md) | エラー | `#[test]` をモジュールの最上位の `fn` とラベル以外に付けた |

### Rust との違い

- Rust の `#[test]` の関数は、`cargo test` のときだけコンパイルされる。Yomi では、いつもコンパイルし、ふつうの `fn` としても呼べる。`#[cfg(test)]` はない。
- `Result<(), E>` を返すテスト、`#[should_panic]`・`#[ignore]` はない。
- ラベルのテストと種の指定は Rust にない（止まる処理のテストは、Rust では `#[tokio::test]` などのライブラリの属性で書く）。
- テストは、並べて走らせず、決まった順に 1 本ずつ走らせる（乱数も決まった種から）。

### 関連

- 組み込み関数 `assert`・`assert_eq`・`assert_ne`：[12.8](../12-builtins/08-functions.md)
- 属性の書き方：[3.9](09-attributes.md)
- 契約（入るとき・戻るときの条件）：[3.10](10-contracts.md)
- ゲームのフレームを進めるコマンド：[packages/play.md](../../packages/play.md)
- `yomi test`：[host の 6.17](../../host/06-cli/17-test.md)
