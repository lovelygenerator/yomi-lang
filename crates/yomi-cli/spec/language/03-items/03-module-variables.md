## 3.3 モジュール変数（`save var`・`persistent var`）

モジュール変数は、モジュールの最上位に宣言する、ラベルの間で値を持ち続ける変数である。`save var` の値はセーブに入り、`persistent var` の値はセーブとは別の永続データに入る。Rust の `static mut` に当たるが、書き換えはラベルの中だけでできる（`fn` からは読むだけ）。

```yomi
pub save var gold: int = 0
persistent var cleared_once: bool = false

label reward(amount: int) {
    gold += amount
    cleared_once = true
    return
}
```

```ebnf
save_decl       = "save" "var" identifier ":" type "=" expression ;
persistent_decl = "persistent" "var" identifier ":" type "=" expression ;
```

- ホストが宣言した変数も、同じ種類（セーブ・永続）を持つ（[host の 2.7](../../host/02-registry.md#27-変数の宣言)）。 <!-- rule: module-var.host-kinds -->
- `save var` と `persistent var` は、モジュールの最上位にだけ書ける。型注釈と初期値が必須。初期値は、定数式（下の「定数」）である（`not_constant`）。ラベルの中に書くと、エラー（`declaration_not_allowed`）。 <!-- rule: module-var.top-level -->
- `save var` の値は、セーブに入り、ロールバックで元に戻る。`persistent var` の値は、**永続データ**に入り（[host の 4.5](../../host/04-save/05-persistent.md)）、セーブには入らず、ロールバックでも元に戻らない。台本からは、どちらも同じように読み書きできる（モジュールの外からは、`モジュール名::変数名`）。 <!-- rule: module-var.save-and-persistent -->
- `save var` と `persistent var` は、同じ名前の表に入る。同じモジュールの中で、同じ名前を二度宣言するとエラー（`duplicate_name`。種類が違っても同じ）。ラベルの名前・`let` の名前とも、重ならない。 <!-- rule: module-var.name-table -->
- **同名の宣言**：ローカル変数は同じ名前の `let` で隠せるが、モジュール変数は隠せない。下の「シャドーイング」。 <!-- rule: module-var.no-shadow -->
- ラベルの中の `let` は、ローカル変数である。ラベルを出ると破棄される（[10 章](../10-labels.md)）。 <!-- rule: module-var.label-let-is-local -->

### 変数の参照

- `save var` と `persistent var` は、宣言したモジュールの中では、名前だけで使える。 <!-- rule: module-var.own-module -->
- ほかのモジュールの変数は、`chapter2::favor` のように、名前を付けて使える。代入もできる（`chapter2::favor += 10`）。 <!-- rule: module-var.other-module -->
- ホストが宣言した変数は、`use パッケージ` のあとで、`パッケージ名::変数名` と書いて、読み書きできる（[host の 2.7](../../host/02-registry.md#27-変数の宣言)）。`read_only` の変数への代入は、エラー（`assign_to_read_only`。引数 `name`）。 <!-- rule: module-var.host-variables -->
- 初期値は、定数式（[language の 3.2](02-constants.md)）に限る（モジュールの読み込み順に依存しないようにするため）。 <!-- rule: module-var.constant-init -->
- **置ける値**：型ごとに、次の表のとおり（型がそれを含むときも同じ：`list`・`Option`・型引数・`struct` のフィールド・`enum` のバリアントの引数）。 <!-- rule: module-var.allowed-values -->

  | 値 | ラベルのローカル変数 | `save var` | `persistent var` | `const` |
  | --- | --- | --- | --- | --- |
  | 名前のある `fn`（[6.4](../06-expressions/04-lambdas.md)） | 置ける | 置ける | 置ける | 置ける |
  | ラベルの値（`label(int)`。[10.6](../10-labels.md#106-ラベルの値)） | 置ける | 置ける | 置ける | 置ける |
  | ラムダ式 | 置ける | 置けない | 置けない | 置けない |
  | 流れ・チャネルの手札（`Fiber<T>`・`Sender<T>`・`Receiver<T>`。[11.4](../11-stops-fibers/04-fibers.md)） | 置ける | 置ける | 置けない（1 回の実行のものなので） | 置けない |
  | 反復子（`Iter<T>`） | 置ける | 置けない | 置けない | 置けない |

  - 置けない型の変数を宣言するとエラー（`fn_not_saveable`。`what` は、反復子が `var`、`persistent var` の手札が `persistent`）。 <!-- rule: module-var.not-saveable -->
  - 関数の型の変数の初期値と、代入の右辺に、ラムダ式を書く（`Some(…)`・`list`・`map`・タプル・struct のリテラルの中も）とエラー（`fn_not_saveable`。`what` は `lambda`）。ラムダ式の値が、変数・引数・`push` などのメソッドを通って来たときは、書き込むときの実行時エラー `lambda_not_saveable`（引数 `name`。モジュール名つきの変数の名前）になり、変数は変わらない。`dyn` の値の中のラムダ式も同じ。 <!-- rule: module-var.fn-value-init -->
  - 関数の値は、`fn` の名前でセーブに入る。`fn` の本体を直しても、ロードで新しい本体を指す（ラムダ式は、書いた文から作る名前なので、少し直すと見つからなくなる。置けないのはこのため）。ロードで、その名前の `fn` がない・型が合わないときは、型の変わった変数と同じに扱う（[host の 4.6](../../host/04-save/06-load.md)）。ラベルの値も、`モジュール::ラベル` の名前で、同じ扱い。 <!-- rule: module-var.fn-value-by-name -->
  - 手札を `save var` が持つ間、終わった流れの結果と、チャネルは残る。 <!-- rule: module-var.fiber-handles -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`assign_to_const`](../13-diagnostics/05-codes.md) | エラー | `const` に代入・更新した |
| [`assign_to_immutable`](../13-diagnostics/05-codes.md) | エラー | `mut` のない名前（`let`・引数・ループの変数・パターンの束縛）を書き換えた |
| [`assign_to_read_only`](../13-diagnostics/05-codes.md) | エラー | ホストが宣言した `read_only` の変数への代入 |
| [`const_cycle`](../13-diagnostics/05-codes.md) | エラー | `const` どうしが循環している |
| [`const_eval_failed`](../13-diagnostics/05-codes.md) | エラー | `const` の計算（`const fn` の呼び出しを含む。[3.1](../03-items/01-functions.md)）が実行時エラーになる |
| [`declaration_not_allowed`](../13-diagnostics/07-codes-modules.md) | エラー | ラベルの中に書けない宣言（`save var`・`persistent var`・`label` など）、型引数を持つ `impl` の関連定数 |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`not_constant`](../13-diagnostics/05-codes.md) | エラー | 定数式でない初期値・`const` の右辺・引数の既定値 |
| [`fn_not_saveable`](../13-diagnostics/05-codes.md) | エラー | モジュールの変数に置けない値の型・ラムダ式（上の「置ける値」） |
| [`lambda_not_saveable`](../13-diagnostics/08-runtime-codes.md) | エラー | モジュールの変数に、ラムダ式の値を入れようとした |
| [`unknown_name`](../13-diagnostics/05-codes.md) | エラー | 宣言されていない変数の名前 |
| [`unused_mut`](../13-diagnostics/05-codes.md) | 警告 | `mut` を付けた名前を、書き換えていない（コンパイルエラーがあるときは出さない） |

### Rust との違い

- `save var`・`persistent var` は Yomi に固有（値がセーブ・永続データに入る）。Rust の `static mut` と違い、`unsafe` は要らず、書き換えはラベルの中だけ。
- 関数の値は、名前のある `fn` だけを置ける（Rust の関数ポインタ `fn(i32) -> i32` に、捕捉のないクロージャも入るのと違う）。
