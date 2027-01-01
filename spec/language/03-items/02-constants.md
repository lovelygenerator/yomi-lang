## 3.2 定数と定数の関数

`const` は、コンパイルのときに値が決まる名前（定数）を宣言する。`const fn` は、定数式の中でも呼べる関数を宣言する。どちらも Rust と同じ書き方である。

```yomi
const MAX_HP: int = 100

const fn half(x: int) -> int {
    x / 2
}

const WARN_HP: int = half(MAX_HP)
```

### 定数（const）

```ebnf
const_decl = "const" identifier [ ":" type ] "=" expression ;   (* 定数式 *)
```

```
const MAX_HP = 100
const HALF = MAX_HP / 2
const ORIGIN = Point { x: 0.0, y: 0.0 }
const NAMES: list<str> = ["a", "b"]
```

- `const` は、モジュールの最上位にだけ書ける（ラベル・`fn` の中は `declaration_not_allowed`）。値は、コンパイルのときに 1 度だけ計算する。セーブには入らない（台本を書き換えて値が変われば、ロードのあとは新しい値になる）。 <!-- rule: const.top-level -->
- 右辺は**定数式**：リテラル、ほかの `const`（同じモジュールは名前、ほかのモジュールは `モジュール名::名前`、`use` したパッケージのソースの `const` は `パッケージ名::名前`）、`const fn` の呼び出し（引数も定数式。[3.1](01-functions.md)）、定数の問い合わせ型コマンドの呼び出し（`color::hex("#3366ff")` など。引数も定数式。下の「定数のコマンド」）、`const` の値のフィールドの読み出し（`P.fg`・`P.pad.1`。下）、単項・二項の演算子（組み込みの型どうしの演算と、`const fn` で書いた演算子のトレイトの `impl` の演算。`const` のない `fn` の演算子のトレイトの実装・ホストの演算子・`impl Ord` の `cmp` を使う演算、`impl Eq` のある型（中に持つ型も）の `==`・`!=` は `not_constant`。[3.6](06-traits.md)）、文字列の `${}`（中も定数式。`impl Display` のある型（中に持つ型も）の値は `not_constant`）、`list`・`map`・`struct`（タプルの構造体の `Dim(8.0)` も）・`enum`・`Some`・`None`・`Ok`・`Err` の組み立て、式の `if`（[6.1](../06-expressions/01-overview.md)。条件と値は定数式で、値のブロックには式だけを書ける。`if let` は書けない。選ばれなかった分岐は、型を確かめるためだけに評価し、その実行時のエラーは報告しない）。左の値で結果の決まる `&&`・`||` の右も、確かめるだけで、その実行時のエラーは報告しない。変数・`const fn` でない `fn`・定数でないコマンド・組み込み関数・ラムダ式・メソッド（上の定数のコマンドのメソッドの形を除く）は書けない（`not_constant`）。 <!-- rule: const.constant-expr -->
- 計算が実行時エラーになるとき（0 での割り算・桁あふれ・値の大きさの上限など）は、コンパイルエラー（`const_eval_failed`。引数 `error` は、実行時エラーのコード。[13.8](../13-diagnostics/08-runtime-codes.md)）。`const` どうしが循環するときは、`const_cycle`（引数 `names` は、循環する名前の並び）。 <!-- rule: const.eval-error -->
- 型注釈は省ける（右辺から決める）。右辺の `const`・フィールド・`const fn` の呼び出し・定数のコマンドの型は、宣言の型である（`const X: list<int> = []` のあとの `const Y = X` は `list<int>`）。空の `[]`・`map {}`・`None` などで決まらないときは、`cannot_infer_type`。注釈を書けば、`float` が求められる位置の整数リテラルの規則（[4.1](../04-types/01-overview.md)）に従う。関数の型を含む値には、型注釈が要る（`cannot_infer_type`）。 <!-- rule: const.type -->
- `const` は、式の中のどこでも、引数の既定値（[3.1](01-functions.md)）、`save var`・`persistent var` の初期値に使える。`struct`・タプルの値の `const` は、`名前.フィールド`・`名前.0` と書いてフィールドを読める。定数式の中でも読め、入れ子もたどれる（`P.fg.r`）。ほかのモジュールの非公開のフィールドは、ふつうの式と同じく読めない。代入・更新はできない（`assign_to_const`。引数 `name`）。パターンには書けない。 <!-- rule: const.where-usable -->
- **`fn`・ラベルの名前**：関数の型・ラベルの型（[10.6](../10-labels.md#106-ラベルの値)）の決まっている位置（型注釈のある `const`・`save var`、引数・フィールドの既定値、`list`・`map`・struct のリテラルの中）には、`fn`・ラベルの名前を書ける（同じモジュールは `half`、ほかのモジュールは `util::half`、固有の `impl` の `fn` は `Rule::twice`）。値は、式に書いた関数の値と同じ（[6.4](../06-expressions/04-lambdas.md)）で、`const` の名前のまま `HALF(8)`・`call ASK(8)` と呼べる。型が決まっていなければ `cannot_infer_type`、型が違えば `type_mismatch`、型引数を持つ `fn` は `generic_fn_value`。ラムダ式と、ラムダ式を返す `const fn` の呼び出しは定数式ではない（`not_constant`）。 <!-- rule: const.fn-and-label-names -->
  ```yomi
  fn half(n: int) -> int { return n / 2 }
  fn double(n: int) -> int { return n * 2 }

  const EFFECTS: map<str, fn(int) -> int> = map { "半減": half, "倍増": double }
  save var effect: fn(int) -> int = half
  ```
- 名前は、同じモジュールの変数・ラベル・`fn`・型などと、同じ表に入る（`duplicate_name`）。 <!-- rule: const.name-table -->
- **定数のコマンド**：ホストが定数の問い合わせ型コマンドとして登録したコマンド（[host の 2.4](../../host/02-registry.md#24-登録の書き方)）は、定数式の中で呼べる。呼べる形は `パッケージ名::名前(…)` と、`use パッケージ名::*` のあとの `名前(…)` と、最初の引数をレシーバーにしたメソッドの形の `値.名前(…)`（`c.mix(color::WHITE, 0.5)`。同じ名前の `fn`・メソッド・トレイトの関数が見えるときは、メソッドの形は使えない）。引数は定数式で、名前つきの引数と既定値はふつうの呼び出しと同じに使える。コマンドが失敗すれば `const_eval_failed`（引数 `error` は、コマンドのエラーのコード。`color.invalid_hex` など）。結果は、値の大きさと入れ子の深さの上限（[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）を確かめる（超えれば `const_eval_failed`。`error` は `value_too_large`・`value_too_deep`）。std では、`color` の大部分のコマンドが定数（[packages/color.md](../../packages/color.md)）。 <!-- rule: const.const-commands -->

### 定数の関数（`const fn`）

```
struct Timer { left: int, looping: bool = false }

const fn after(frames: int) -> Timer {
    return Timer { left: frames, .. }
}

impl Timer {
    const fn every(frames: int) -> Timer {
        return Timer { left: frames, looping: true }
    }
}

const START: Timer = after(60)
save var t: Timer = Timer::every(30)
fn wait(t: Timer = after(10)) { … }
```

- `const fn` と宣言した `fn` は、**定数式**（[3.2](02-constants.md)）の中で呼べる：`const` の右辺、`save var`・`persistent var` の初期値、引数とフィールドの既定値。値は、コンパイルのときに計算する。呼べる形は、`名前(…)`・`モジュール名::名前(…)`・`型::名前(…)`（固有の `impl` の関連関数。[3.7](07-impl.md)）。引数は定数式で、名前つきの引数と既定値はふつうの呼び出しと同じに使える。書き換える引数（`&mut`）を持つ `const fn` は、定数式の中では呼べない（`not_constant`）。 <!-- rule: const-fn.where-callable -->
- ふつうの式の中では、ふつうの `fn` と同じく呼べる（実行のときに計算する）。どちらで呼んでも、同じ引数なら同じ値になる。 <!-- rule: const-fn.runtime-call -->
- 書ける場所：モジュールの最上位、固有の `impl 型 { }`（[3.7](07-impl.md)。関連関数とメソッド）、`impl トレイト for 型` の `fn`、パッケージのソース。トレイトの宣言の中には書けない（`invalid_const_fn`。引数 `name`、`reason` は `trait`）。演算子のトレイト（`Add` など。[3.6](06-traits.md)）の `impl` の `fn` を `const fn` にすると、その型の値どうしの演算子を定数式に書ける（`impl Add for V { type Output = V\n    const fn add(self, o: V) -> V { … } }` のあと `const C: V = A + B`）。型引数は持てない（`invalid_const_fn`。`reason` は `type_params`。型引数を持つ固有の `impl` の `fn` も同じ）。 <!-- rule: const-fn.where-declared -->
- `pub`・`infix`・既定値・書き換える引数は、ふつうの `fn` と同じに持てる。順は `pub const infix fn`。 <!-- rule: const-fn.modifiers -->
- **本体の決まり**：ふつうの `fn` の決まり（上）に加えて、次のものは書けない（`const_fn_violation`。引数 `what`・`name`）：
  - `const fn` でない `fn`・メソッド・関連関数の呼び出し（`what` は `fn`。`name` は呼んだ名前）。 <!-- rule: const-fn.no.plain-fn -->
  - ホストのコマンド（問い合わせ型を含む。`what` は `command`）。ただし、定数の問い合わせ型コマンド（[3.2](02-constants.md)）は呼べる。失敗したときの `const_eval_failed` の `error` は、コマンドのエラーのコード。 <!-- rule: const-fn.no.commands -->
  - 組み込み関数の `random`・`random_float`・`visited` と、`list` の `choose`（`what` は `builtin`）。ほかの組み込み関数と、組み込みの型のメソッド（[5.1](../05-statements/01-overview.md)）は使える。 <!-- rule: const-fn.no.builtins -->
  - モジュール変数・ホスト宣言の変数を読むこと（`what` は `variable`）。`const` は読める。 <!-- rule: const-fn.no.variables -->
  - トレイトのメソッドの呼び出し、演算子のトレイトの実装（[12.9](../12-builtins/09-traits.md)）、`impl Eq` の `eq`・`impl Ord` の `cmp` を使う比較の演算子（`==`・`<` など。`what` は `trait`）。組み込みの型のメソッド（`contains`・`sort`・`max` など）と文字列の `${}` は、中の値の型に `impl Eq`・`impl Ord`・`impl Display` があっても使え、その実装で計算する（定数式での計算では、実装の読むモジュール変数は初期値になる）。 <!-- rule: const-fn.no.trait-methods -->
  - `fn` の値（ラムダ式、`fn` の名前を値として使うこと。`what` は `fn_value`。ラムダ式の `name` は `|…|`）。 <!-- rule: const-fn.no.fn-values -->
- ローカル変数・代入・`if`・`match`・`while`・`for`・`loop`・`break`・`continue`・`return`・再帰は使える。 <!-- rule: const-fn.allowed -->
- **定数式での計算**：コンパイルのときの計算は、実行と同じ意味で行う。上限は `VmConfig` の既定値（仕事の量・呼び出しの深さ・1 つの値の大きさ。[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）と同じ。仕事の量は、1 回のコンパイルの中のすべての呼び出しの合計で数え（同じ引数の同じ呼び出しは 1 回と数える）、ほかは呼び出しごとに数える。実行時エラーになれば、コンパイルエラー（`const_eval_failed`。引数 `error` は実行時エラーのコード。`cost_limit_exceeded`・`call_depth_exceeded` を含む。[13.8](../13-diagnostics/08-runtime-codes.md)）。`const` が `const fn` を通して自分自身を読むときは、`const_cycle`（[3.3](03-module-variables.md)）。`const fn` の呼び出しの入れ子と、`const fn` の結果を使う `const` の連なりが 64 段を超えると、`const_eval_failed`（`error` は `too_deep`）。 <!-- rule: const-fn.eval -->
- **定数の大きさの合計**：1 回のコンパイルで、定数と初期値のために作る値の大きさは、合わせて 64 MiB（67,108,864 バイト）まで。超えると、エラー（`const_too_large`）。大きさは値の論理の大きさ（[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）で、`const` の値と、定数式の中で名前か呼び出しが表す値を、使うたびに数える。変数の合計の上限（`max_total_bytes`）の既定値と同じ数である。 <!-- rule: const.total-size -->
- **補足**：`const fn` の本体を変えると、それを使う `const`・初期値・既定値も変わる（`const` と同じ。セーブに入った `save var` の値は変わらない）。

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`assign_to_const`](../13-diagnostics/05-codes.md) | エラー | `const` に代入・更新した |
| [`call_depth_exceeded`](../13-diagnostics/08-runtime-codes.md) | エラー | 呼び出しの深さ（`call` の入れ子・再帰）が上限を超えた |
| [`cannot_infer_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`const_cycle`](../13-diagnostics/05-codes.md) | エラー | `const` どうしが循環している |
| [`const_eval_failed`](../13-diagnostics/05-codes.md) | エラー | `const` の計算（`const fn` の呼び出しを含む。[3.1](../03-items/01-functions.md)）が実行時エラーになる |
| [`const_fn_violation`](../13-diagnostics/05-codes.md) | エラー | `const fn` の本体に、定数のときに計算できないものを書いた |
| [`const_too_large`](../13-diagnostics/05-codes.md) | エラー | 定数と初期値の値が、合わせて大きすぎる |
| [`cost_limit_exceeded`](../13-diagnostics/08-runtime-codes.md) | エラー | 仕事の量の上限を超えた |
| [`declaration_not_allowed`](../13-diagnostics/07-codes-modules.md) | エラー | ラベルの中に書けない宣言（`save var`・`persistent var`・`label` など）、型引数を持つ `impl` の関連定数 |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`invalid_const_fn`](../13-diagnostics/05-codes.md) | エラー | `const fn` を書けない場所（トレイトの宣言）に書いた、または型引数を持たせた |
| [`not_constant`](../13-diagnostics/05-codes.md) | エラー | 定数式でない初期値・`const` の右辺・引数の既定値 |
| [`too_deep`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 式の入れ子が深すぎる |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`value_too_deep`](../13-diagnostics/08-runtime-codes.md) | エラー | 値の入れ子が上限（64 段）を超えた |
| [`value_too_large`](../13-diagnostics/08-runtime-codes.md) | エラー | 値（文字列・`list`・`struct` など）が大きさの上限を超えた |

### Rust との違い

- `const fn` は型引数を持てない。定数式で呼べるコマンド（`const` のコマンド）がある。
