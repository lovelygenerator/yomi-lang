## 3.1 関数

`fn` は、引数から値を計算して返す関数を宣言する。Rust の `fn` と同じ形で書く。本体は止まらない計算だけで、停止点（停止型コマンド・`choice` など）を持たない。止まる処理は、ラベル（[10 章](../10-labels.md)）に書く。引数には、既定値・名前つきの引数・書き換える引数（`&mut`）を使える。型引数は [4.4](../04-types/04-generics.md)、関数の値とラムダ式は [6.4](../06-expressions/04-lambdas.md) で定める。

```yomi
pub fn damage(attack: int, defense: int, bonus: int = 0) -> int {
    (attack - defense + bonus).max(1)
}

pub fn heal(hp: &mut int, amount: int) {
    hp = (hp + amount).min(100)
}

fn demo() -> int {
    let mut hp = 40
    heal(&mut hp, 30)
    damage(12, 5, bonus: 2) + hp
}
```

```ebnf
fn_decl = [ "const" ] [ "infix" ] "fn" identifier [ type_params ] "(" [ param { "," param } [ "," ] ] ")" [ "->" type ] [ where_clause ] block ;
type_params = "<" type_param { "," type_param } ">" ;
where_clause = "where" where_item { "," where_item } [ "," ] ;   (* 下の「where 句」 *)
where_item  = identifier ":" constraint { "+" constraint } ;
type_param  = identifier [ ":" constraint { "+" constraint } ] [ "=" type ] ;   (* `= type` は既定の型。`fn` の型引数にだけ書ける（下） *)
constraint  = "Eq" | "Ord" | "Key" | "Lerp" | op_constraint | trait_path [ "<" trait_arg { "," trait_arg } ">" ] ;   (* トレイトの名前と型引数（3.6） *)
trait_path  = ( identifier | "self" "::" any_name ) { "::" any_name } ;   (* トレイト、モジュール::トレイト、self::トレイト（自分のモジュール。9.4） *)
trait_arg   = type | identifier "=" type ;   (* `Item = int` は関連型の型（3.6） *)
op_constraint = op_trait [ "<" [ type "," ] "Output" "=" type ">" ] ;   (* 演算子のトレイト。`Output` は必須（下） *)
op_trait    = "Add" | "Sub" | "Mul" | "Div" | "Rem" | "BitAnd" | "BitOr" | "BitXor" | "Shl" | "Shr" | "Neg" | "Not" | "Pos" ;
param   = ( [ "mut" ] identifier | "_" ) ":" [ "&" ] type [ "=" expression ]   (* 既定値。定数式（3.2）。`&` は下の「読むだけの参照の形」 *)
        | ( identifier | "_" ) ":" "&" "mut" type ;   (* 下の「書き換える引数」。既定値は書けない *)
```

### 宣言と呼び出し

- `fn` は、モジュールの最上位と、本体（`fn`・ラベル・メソッド）の中のブロックに宣言できる。本体の中の `fn`（Rust の入れ子の関数と同じ）は、それを書いたブロックの中から、ブロックの最初の文から（宣言より前からも）呼べる。外側のローカル変数・引数は捕捉しない（使うと `unknown_name`。捕捉するときはラムダ式）。同じブロックの `use` と `fn`、外側のブロックの `use` と `fn` は、その本体からも見える（自分自身を呼ぶ再帰もできる）。ブロックの外・ほかの本体からは見えない。名前が同じブロックの `fn` と重なると `duplicate_name`（1 つの本体の別々のブロックには、同じ名前の `fn` を書ける）。値の位置のブロック（`if`・`match` の式の中など）にも書ける。ラベルの集めるブロック（[10.3](../10-labels.md#103-ブロックを受け取るラベル)）の中には書けない。引数と戻り値の型注釈は必須（戻り値がなければ省略。引数がなくても `( )` は要る）。名前は、同じモジュールの変数・ラベル・identity・型・ほかの `fn`・直接登録したコマンドと重ならない（`duplicate_name`）。宣言の順は問わず、前からも後ろからも呼べる。 <!-- rule: fn.where-declared -->
- **呼び出し**：式の中で `名前(式, …)` と書く（`let y = double(x)`・`"${double(x)}"`・条件式・引数・`match` の対象など）。ほかのモジュールの `fn` は `モジュール名::名前(…)`（`use` の規則は、変数・ラベルと同じ。[9.3](../09-modules/03-use.md)）。`@名前(…)`（`@モジュール名::名前(…)`）の形でも呼べる。文として書けば戻り値を捨て、`let`・`=` の右辺に書けば戻り値を受ける（[2.2](../02-lines.md#22-コマンド行)）。戻り値のない `fn` の戻り値は `()`（[4.1](../04-types/01-overview.md)）で、その値を受けると警告（`call_without_value`）。宣言されていない `fn` は `unknown_function`（近い名前があれば `suggestions`。[12.8](../12-builtins/08-functions.md)、[13.4](../13-diagnostics/04-suggestions.md)）。 <!-- rule: fn.call -->

- **複数行の引数**：宣言の引数の `( )` は、複数の行にまたがって書ける（Rust と同じ）。モジュールの最上位・本体の中の `fn`、`impl`・トレイトの `fn`、ラベルのどれでも同じである。最後の引数の後ろの `,` は、あってもよい。`where` 句は、次の行から書ける。引数のない `( )` に `,` は書けない。`)` が閉じないまま次の宣言かファイルの終わりに達すると、`unclosed_bracket`（[2.7](../02-lines.md#27-式の継続複数行の式)）。 <!-- rule: fn.multi-line-params -->
  ```
  pub fn damage(
      attack: int,
      defense: int,
      bonus: int = 0,  // 会心のときの上乗せ
  ) -> int {
      (attack - defense + bonus).max(1)
  }
  ```

### 本体

- **本体に書けるもの**は、計算のための文だけ：`let`・代入・`if`・`while`・`for`・`match`・`break`・`continue`・`return`・書き換えるメソッドの文（`xs.push(x)`・`@hero.damage(3)` など）・`fn` の呼び出し。値を返す最後の行（下の「末尾の式」）も書ける。書けない文は、コンパイルエラー（`not_allowed_in_fn`。引数 `what` は、`choice`・`call`・`end`、副作用型・停止型のコマンドは `@` を付けた名前）。副作用のない問い合わせコマンド（乱数つき問い合わせ型を含む。[host の 2.3](../../host/02-registry.md#23-コマンドの種類)）と組み込み関数（`random`・`random_float`・`visited` を含む）は、式の中で呼べる。`random` は PRNG の状態を進めるが、その状態は、いつもの `random` と同じく、セーブ・ロールバックの対象であり、決定的に同じ列を返すので、`fn` の中で呼んでよい。 <!-- rule: fn.body-statements -->
- **変数の見え方**：`fn` の中から、モジュール変数（`save var`・`persistent var`）とホスト宣言の変数を**読める**。**書けない**（代入・複合代入・フィールド・添字・`push` などの更新・`&mut` で渡すこと。エラー `assign_in_fn`。引数 `name` は書かれた変数の名前）。書けるのは、`fn` 自身のローカル変数と引数（書き換える引数を通して、呼び出し元の場所）だけ。呼び出し元のローカル変数は見えない（`unknown_name`）。 <!-- rule: fn.visible-variables -->
- **`infix fn`**：`infix fn 名前(a: A, b: B) -> R` と宣言した `fn` は、`a 名前 b` と中置でも呼べる（[6.3](../06-expressions/03-calls.md) の「中置の呼び出し」）。引数は既定値のない 2 つで、戻り値の型が要る（違えば `invalid_infix_fn`。引数 `name`）。名前に文脈つきの語（[1.5](../01-lexical.md#15-予約語と名前の種類)）は使えない（`invalid_infix_fn`）。型引数は持てる。`pub const infix fn` の順に書く。ふつうの呼び出し・メソッドの形でも呼べる。 <!-- rule: fn.infix -->
- **メソッド形式と `?`**：`fn` は、第 1 引数の型の値から `x.f(…)` の形でも呼べる（[6.1](../06-expressions/01-overview.md)）。戻り値が `Option<U>` の `fn` の本体では、`?` で `None` を早く返せる（[6.1](../06-expressions/01-overview.md)）。 <!-- rule: fn.method-form -->

### 引数

- **引数**は値で渡す（[4.1](../04-types/01-overview.md) の値セマンティクス）。引数は書き換えられない。`mut` を付けた引数（`fn f(mut n: int)`。[5.2](../05-statements/02-let.md) の「書き換えられる名前（`mut`）」）は、`fn` の中で書き換えられるが、更新するのは `fn` の中の引数だけで、呼び出し元に影響しない。呼び出し元の場所を書き換えるのは、書き換える引数（`&mut`。下の「書き換える引数」）である。`mut` と `&mut` は同じ引数に書けない（`unexpected_token`）。 <!-- rule: fn.args-by-value -->
- **読むだけの参照の形**：Rust のシグネチャと呼び出しをそのまま書けるように、引数の型の頭の `&`（`name: &str`・`xs: &list<int>`・`other: &Self`）、メソッドの `&self`（[3.6](06-traits.md)）、呼び出しの引数の `&式`（`f(&xs)`・`a.cmp(&b)`）、`for` の `in` の後ろの `&式`（`for x in &xs`。[5.1](../05-statements/01-overview.md)）を書ける。意味は、`&` を書かないときと同じ（値を渡す。引数は書き換えられない）。`&` は引数の型の一番外だけで、`list<&T>`・戻り値・フィールド・`let` の型には書けない（`unexpected_token`）。関数の型の `fn(&T)` は `fn(T)` と同じ（標準書式は `fn(T)`）。ほかの位置の `&式` は書けない（`unexpected_token`）。参照の型・借用の検査は持たない（[付録 A](../appendix-omitted.md)）。 <!-- rule: fn.read-only-ref-form -->

### 本体の形と戻り値

- **1 行の本体**：`fn`・メソッド・トレイトの既定の本体は、`{` の後ろに続けて 1 行に書ける（`fn get(&self) -> int { self.x }`・`fn new(x: int) -> Self { Self { x } }`。Rust と同じ）。項目は `;` で区切り、最後の項目が末尾の式になる（`fn add(a: int, b: int) -> int { let c = a + b; c }`）。1 行の本体の `;` は区切りなので、最後の項目の後ろに付けても値になる（`{ 5; }` は `{ 5 }` と同じ。標準書式は付けない）。`if`・`while` などのブロックを持つ文は、その行の中で閉じるときだけ書け、その `}` の後ろは `;` なしで次の項目を続けられる（`fn sign(x: int) -> int { if x > 0 { return 1 } 0 }`。Rust と同じ。[5.1](../05-statements/01-overview.md) の「1 行の文のブロック」）。`}` の後ろには何も書けない（`unexpected_token`）。標準書式は 1 行のまま出す。 <!-- rule: fn.one-line-body -->
- **末尾の式**：`fn`・メソッド・トレイトの既定の本体（[3.6](06-traits.md)・[3.7](07-impl.md)）で、本体の最後の行が式（行末に `;` がない）なら、その値を返す（Rust と同じ）。最後の文が `else` のある `if`（`if let` を含む）・`match` なら、その分岐の最後の行も同じに値になる（入れ子も同じ）。呼び出し（`f(x)`）・メソッドの呼び出し（`p.len()`・`xs.pop()`）の行も、最後の行なら値になる。値の型は戻り値の型と同じでなければならない（`type_mismatch`）。 <!-- rule: fn.tail.value -->
  ```
  fn damage(atk: int, def: int) -> int {
      let d = atk - def
      if d > 0 {
          d
      } else {
          1
      }
  }
  ```
  - 本体の行のうち、文（`let`・代入・`if` などの行・呼び出し）でない行は、式として読む。最後でない行に、呼び出しでない式を書くと `unused_block_value`。 <!-- rule: fn.tail.expr-lines -->
  - 戻り値の型が `()` の `fn` では、最後の行は文のまま（呼び出しの値は捨てる。呼び出しでない式は `unused_block_value`）。 <!-- rule: fn.tail.unit -->
  - 末尾の式の行末に `;` を付けると、値にならない（文になる。Rust と同じ。1 行の本体の `;` は、上の「1 行の本体」）。ラベル（[10 章](../10-labels.md)）の本体には、末尾の式はない（`return` で返す）。 <!-- rule: fn.tail.semicolon -->
- **戻り値**：戻り値の型があれば、すべての経路で `return` か末尾の式で値を返さなければならない（末尾に達しうると `missing_return`。引数 `name`。末尾に達しうるかの判定は [10.2](../10-labels.md#102-呼び出しcall) と同じ）。`return` の値の型は `type_mismatch`、値のない `return` は `missing_return_value`、戻り値のない `fn` の値つき `return` は `unexpected_return_value`（[10.2](../10-labels.md#102-呼び出しcall)）。`return` のあとの、到達しない文は、診断にしない。 <!-- rule: fn.return-required -->
- **戻らない関数（`!`）**：戻り値の型に `!` と書いた `fn`（`fn fail(msg: str) -> ! { todo(msg) }`）は、呼び出し元へ戻らない（Rust の `!` と同じ）。
  - 本体は、末尾に達してはならず、`return` も書けない（どちらも `never_returns`。引数 `name`）。抜け方は、文として書いた `todo()`・ほかの戻らない関数の呼び出し・抜け道のない `while true` など（[10.2](../10-labels.md#102-呼び出しcall) の判定と同じ）。 <!-- rule: fn.never.no-return -->
  - 呼び出しの型は、`todo()` と同じく、その位置で求められる型（`let n: int = if ok { 1 } else { fail("…") }`）。求められる型がない位置では `()`。 <!-- rule: fn.never.call-type -->
  - 文として 1 行に書いた呼び出し（`fail("…")`・`m::fail("…")`。末尾の行を含む）は、`return` と同じく抜けるものとして数える（`missing_return`・`let_else_not_diverging`・`label_falls_through` の判定。[10.2](../10-labels.md#102-呼び出しcall)）。式の途中の呼び出し・メソッドの形の呼び出しは、数えない。 <!-- rule: fn.never.statement-call -->
  - 関数の値（[6.4](../06-expressions/04-lambdas.md) の「関数の値とラムダ式」）にすると、`fn(…) -> ()` の型になる。 <!-- rule: fn.never.fn-value -->
  - `!` は、`fn`（固有の `fn`。[3.7](07-impl.md) を含む）とラベル（[10.2](../10-labels.md#102-呼び出しcall)）の戻り値の型にだけ書ける。引数・変数・フィールド・型引数・関数の型・ラムダ式・トレイトの関数の戻り値には書けない（`misplaced_never_type`）。 <!-- rule: fn.never.where -->

### 再帰と実行の量

- **再帰**（相互再帰を含む）を許す。呼び出しの深さは、ラベルの `call` と合わせて数え、`max_call_depth`（既定 256。[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）を超えると、実行時エラー（`CallDepthExceeded`）。`fn` の中の命令も、仕事の量の上限（`max_cost_per_run`）に数える。`fn` の中のローカル変数も、変数の大きさの合計の上限（`max_total_bytes`）に数える（`mut` でも `&mut` でもない引数は数えない。[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）。 <!-- rule: fn.recursion -->
- `fn` の呼び出しは、1 回の `run` の中で終わる（停止点を持てない）。そのため、`fn` の呼び出しの途中の状態（フレーム・ローカル変数）は、セーブ・スナップショットに入らない。`fn` の宣言や本体を変えても、セーブの位置の解決（ハッシュ・指紋の突き合わせ。[host の 4.4](../../host/04-save/04-position.md)）には影響しない。停止点の引数の中の `fn` の呼び出しは、ロードで引数を作り直すときに、いまの台本の `fn` で再び呼ばれる。 <!-- rule: fn.no-stops -->

### 既定値と名前つきの引数

- **既定値**：引数に `= 式` を付けると、呼び出しで省いたときの値になる（`fn give(item: str, count: int = 1)`）。式は定数式（[3.2](02-constants.md) の「定数」）だけで、型は引数の型に合わなければならない（`type_mismatch`。定数でなければ `not_constant`）。既定値のある引数のあとに、既定値のない引数は書けない（`required_after_default`。引数 `name`・`arg`）。 <!-- rule: fn.args.default -->
- **名前つきの引数**：呼び出しで `名前: 式` と書くと、その名前の引数に渡す（`give("薬草", count: 3)`）。位置で渡す引数を先に、名前つきの引数をあとに書く。名前つきの引数は、宣言の順に並べる（途中を飛ばしてよい）。 <!-- rule: fn.args.named -->
- 誤りは、次の診断になる（引数 `name` は呼び出し先、`arg` は引数の名前）：ない名前（`unknown_argument`）、同じ引数を 2 度（`duplicate_argument`）、宣言の順でない（`argument_out_of_order`）、名前つきのあとに位置の引数（`positional_after_named`）、既定値のない引数を省いた（`missing_argument`）。省いた引数がなく、名前つきの引数もない呼び出しで、数が合わなければ、これまでどおり `arg_count`。 <!-- rule: fn.args.errors -->
- 使える呼び出しは、`fn`、引数を持つラベルの `call`（[10.2](../10-labels.md#102-呼び出しcall)）、ホストのコマンド（`@` の副作用型・停止型と、式の中の問い合わせ型。既定値と引数の名前は、登録で付ける。[host/02-registry.md](../../host/02-registry.md)）。組み込み関数（[12.8](../12-builtins/08-functions.md)）・メソッド・糖衣構文には、名前つきの引数を渡せない（`unknown_argument`）。 <!-- rule: fn.args.where-usable -->
- 省いた引数は、呼び出しのときに既定値で埋めてから渡す。呼ばれる側から見ると、すべての引数が渡されたのと同じ。 <!-- rule: fn.args.filled-at-call -->

### 書き換える引数（`&mut`）

```yomi
struct Hero {
    name: str,
    hp: int,
}

fn damage(h: &mut Hero, n: int) {
    h.hp = (h.hp - n).max(0)
}

label start {
    let mut hero = Hero { name: "勇者", hp: 10 }
    @damage(&mut hero, 3)       // hero.hp は 7
    @hero.damage(2)             // メソッドの形。hero.hp は 5
}
```

- **宣言**：引数の型の前に `&mut` を付けると、**書き換える引数**になる（`h: &mut Hero`）。トレイトのメソッドの第 1 引数は `&mut self`（[3.6](06-traits.md)）。`&mut` は、`fn` とトレイトのメソッドの引数、関数の型の引数（[6.4](../06-expressions/04-lambdas.md) の「書き換える引数を持つ関数の値」）、ラムダ式の引数の型の注釈（`|p: &mut Pen| …`）にだけ書ける（`for`・`if let`・`while let`・`match` の先頭の `&mut 場所` は [5.4](../05-statements/04-conditions.md)）。型ではなく、引数の渡し方である（変数・フィールド・戻り値・型引数の型には、関数の型の引数としてでなければ書けない。`unexpected_token`）。ラベルの引数には書けない（`invalid_mut_ref`。引数 `what` は `label`）。書き換える引数には、既定値を付けられない（`invalid_mut_ref`。`what` は `default`）。 <!-- rule: mut-ref.decl -->
- **呼び出し**：書き換える引数には、`&mut 場所` を渡す（`@damage(&mut hero, 3)`。文として書くときは、ほかの `fn` の呼び出しと同じく、`@` は付けなくてもよい。[2.2](../02-lines.md#22-コマンド行)・[2.4](../02-lines.md#24--なしの呼び出しの文)）。場所は、代入の左辺と同じ（[5.3](../05-statements/03-assign.md) の `target`：変数・フィールド・添字・タプルの要素を連ねたもの。`&mut party[i].hp`）。`&mut` を書かずに渡すと `mut_ref_required`、書き換える引数でない引数に `&mut` を書くと `unexpected_mut_ref`（どちらも引数 `name` は呼び出し先、`arg` は引数の名前か位置）。名前つきの引数でも同じ（`f(target: &mut hero)`）。メソッドの形（[6.1](../06-expressions/01-overview.md)）では、受け手に `&mut` を書かない。 <!-- rule: mut-ref.call -->
- **渡せる場所**：ローカル変数・引数（書き換える引数を含む）と、それらのフィールド・添字・タプルの要素。ラベルからは、モジュール変数（`save var`・`persistent var`）とホスト宣言の変数も渡せる。代入できない場所は、代入と同じ診断になる（`const` は `assign_to_const`、`fn` の中のモジュール変数は `assign_in_fn`、ラムダ式の引数（書き換える引数を除く）と捕捉した変数は `assign_in_lambda`、読むだけのホスト変数は、代入と同じ診断）。式の値（`&mut make()`・`&mut (a + b)`）は渡せない（`mut_ref_not_place`）。 <!-- rule: mut-ref.places -->
- **意味**：呼ばれた側は、書き換える引数を、その型のふつうの引数と同じに読み書きする。書き込みは、そのまま呼び出し元の場所に入る（呼ばれた側が戻る前に、呼び出し元の場所が変わっている）。実行時エラーで止まったときも、それまでの書き込みは残る。場所の添字・キーは、呼ぶ前に 1 度だけ、左から順に評価する（範囲外は `IndexOutOfRange`、無いキーは `KeyNotFound`。入れ子の更新と同じ。[5.3](../05-statements/03-assign.md)）。引数は、いつもどおり左から順にすべて評価してから呼ぶ。書き換える引数を、さらにほかの `fn` に `&mut` で渡せる。 <!-- rule: mut-ref.meaning -->
- **排他**：1 つの呼び出しで、`&mut` で渡す場所（メソッドの形の受け手を含む）どうしが重なると `mut_ref_conflict`（引数 `name` は場所の始まりの変数、`what` は `call`）。`&mut` で渡す場所と重なる場所を、同じ呼び出しのほかの引数（と場所の添字）の中で `&mut` で渡すのも、同じエラー（`f(&mut a, g(&mut a))`）。ほかの引数でその場所を読むのはよい（`xs.push(xs.len())`。読みは呼ぶ前に終わる）。
  - **重なり**：2 つの場所が同じ変数から始まり、一方の道筋がもう一方の先頭の部分であるとき（`a` と `a.hp`、`a.items` と `a.items[0]`）。違うフィールド（`a.hp` と `a.mp`）・違うタプルの要素は重ならない。添字は、どちらも整数のリテラルで値が違うとき（`xs[0]` と `xs[1]`）だけ重ならないとみなし、ほかは重なるとみなす（`xs[i]` と `xs[j]`）。リストのパターンで束縛した名前（[5.4](../05-statements/04-conditions.md) の先頭の `&mut`）は、後ろから数えた要素も含めて、同じパターンの中では互いに重ならない（`[a, .., b]`）。 <!-- rule: mut-ref.overlap -->
- **持ち出せない**：書き換える引数は型ではないので、変数・フィールド・戻り値・`list` などに入れても、入るのはその時点の値のコピーである。ラムダ式が書き換える引数を捕捉すると、値を写す（[6.4](../06-expressions/04-lambdas.md) の「捕捉」）。 <!-- rule: mut-ref.no-escape -->
- **関数の値**：書き換える引数を持つ `fn`（`impl` の `&mut self` のメソッドを含む）も、関数の値にできる。型は、書き換える引数の位置に `&mut` を付けた関数の型になる（`damage` は `fn(&mut Hero, int)`）。関数の値を呼ぶときも、その位置に `&mut 場所` を渡し、この節の規則（渡せる場所・排他・意味）がそのままかかる（[6.4](../06-expressions/04-lambdas.md) の「書き換える引数を持つ関数の値」）。 <!-- rule: mut-ref.fn-value -->
- **式の中**：書き換える引数を取る呼び出しも、式のどこにでも書ける（`let left = take(&mut bag, 3) + 1`）。式は左から右へ評価するので、同じ式の中のほかの読み書きの順は決まっている。 <!-- rule: mut-ref.in-expr -->
- **補足**：`fn` は停止点を持たないので、書き換える引数は、停止点・セーブ・スナップショットをまたがない（セーブの形式に影響しない）。
- **組み込みのメソッド**：`list`・`map` の書き換えるメソッド（`push`・`pop`・`remove` など。[5.1](../05-statements/01-overview.md)）も、受け手を `&mut self` で受けるメソッドで、この節の規則に従う。 <!-- rule: mut-ref.builtin-methods -->
- **コマンド**：ホストの副作用型・問い合わせ型のコマンドも、書き換える引数を持てる（[host の 2.4](../../host/02-registry.md#24-登録の書き方)）。呼び出しの規則は `fn` と同じ。 <!-- rule: mut-ref.commands -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](../13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`arg_type_mismatch`](../13-diagnostics/05-codes.md) | エラー | 呼び出しの引数の型が合わない |
| [`argument_out_of_order`](../13-diagnostics/05-codes.md) | エラー | 名前つきの引数が宣言の順に並んでいない |
| [`assign_in_fn`](../13-diagnostics/05-codes.md) | エラー | `fn` の中での、モジュール変数・永続変数・ホスト変数への書き込み（`&mut` で渡すことを含む） |
| [`assign_in_lambda`](../13-diagnostics/06-codes-types-exprs.md) | エラー | ラムダ式の値のブロックで、引数（書き換える引数を除く）か捕捉した変数に代入・更新した |
| [`assign_to_const`](../13-diagnostics/05-codes.md) | エラー | `const` に代入・更新した |
| [`call_without_value`](../13-diagnostics/05-codes.md) | 警告 | 戻り値のないラベル・`fn`・メソッド・コマンドの値を受け取っている（受けた値は `()`） |
| [`cannot_infer_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`const_fn_violation`](../13-diagnostics/05-codes.md) | エラー | `const fn` の本体に、定数のときに計算できないものを書いた |
| [`constraint_not_met`](../13-diagnostics/05-codes.md) | エラー | 型引数に入る型が、制約（`Eq`・`Ord`・`Key`・トレイト）を満たさない |
| [`duplicate_argument`](../13-diagnostics/05-codes.md) | エラー | 同じ引数を 2 度渡している |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`fn_not_saveable`](../13-diagnostics/05-codes.md) | エラー | モジュールの変数・REPL の `let` に置けない値（ラムダ式・反復子など。[3.3](03-module-variables.md) の「置ける値」） |
| [`generic_fn_value`](../13-diagnostics/05-codes.md) | エラー | 型引数を持つ `fn`・トレイトのメソッドを、型引数を書かずに関数の値にした（`fn` はターボフィッシュで型引数をすべて書けば値にできる） |
| [`invalid_const_fn`](../13-diagnostics/05-codes.md) | エラー | `const fn` を書けない場所（トレイトの宣言）に書いた、または型引数を持たせた |
| [`invalid_count`](../13-diagnostics/08-runtime-codes.md) | エラー | メソッドに、使えない数を渡した |
| [`invalid_infix_fn`](../13-diagnostics/05-codes.md) | エラー | `infix fn` の引数が既定値のない 2 つでない・戻り値の型がない・名前が文脈つきの語 |
| [`invalid_mut_ref`](../13-diagnostics/05-codes.md) | エラー | `&mut` を書けない引数に書いた |
| [`label_falls_through`](../13-diagnostics/07-codes-modules.md) | 警告 | どこからも `call` されず、開始ラベルでもないラベルが、末尾へ達しうる |
| [`legacy_sort_value`](../13-diagnostics/05-codes.md) | エラー | その場で並べ替える `sort` などの値を受けた（値を返す版は `new`） |
| [`let_else_not_diverging`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `let … else` の `else` に、抜けない経路がある |
| [`misplaced_never_type`](../13-diagnostics/05-codes.md) | エラー | `!` を、`fn`・ラベルの戻り値の型でない所に書いた |
| [`missing_argument`](../13-diagnostics/05-codes.md) | エラー | 既定値のない引数を渡していない |
| [`missing_return`](../13-diagnostics/05-codes.md) | エラー | 戻り値の型があるラベル・`fn` が、`return`（`fn` では末尾の式も）で返さずに末尾へ達しうる |
| [`missing_return_value`](../13-diagnostics/05-codes.md) | エラー | 戻り値の型があるラベル・`fn` の、値のない `return` |
| [`mut_ref_conflict`](../13-diagnostics/05-codes.md) | エラー | 1 つの呼び出しで、重なる場所を `&mut` で 2 回渡した（`name` は場所の始まりの変数） |
| [`mut_ref_not_place`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `&mut` のあとや、書き換える受け手（`&mut self`）の位置に、場所（変数・フィールド・添字・タプルの要素）でない式を書いた（`name` は呼び出し先） |
| [`mut_ref_required`](../13-diagnostics/05-codes.md) | エラー | 書き換える引数（`&mut`）に、`&mut` を付けずに渡した（`name` は呼び出し先、`arg` は引数の名前か、名前がなければ 1 から数えた位置） |
| [`never_returns`](../13-diagnostics/05-codes.md) | エラー | 戻り値の型が `!` の `fn`・ラベルに、`return` があるか、末尾に達しうる |
| [`not_allowed_in_fn`](../13-diagnostics/05-codes.md) | エラー | `fn` の本体に書けない文（`choice`・`call`・`spawn`・`join`・`recv`・`end`・`yield`・副作用型か停止型のコマンド。[3.1](../03-items/01-functions.md)・[11.4](../11-stops-fibers/04-fibers.md)） |
| [`not_callable`](../13-diagnostics/05-codes.md) | エラー | 関数の型でない式の値を `(…)` で呼んだ |
| [`not_constant`](../13-diagnostics/05-codes.md) | エラー | 定数式でない初期値・`const` の右辺・引数の既定値 |
| [`operator_trait_constraint`](../13-diagnostics/05-codes.md) | エラー | 型引数の制約に書いた演算子のトレイト（`Add` など）に、結果の型 `Output` を書いていない |
| [`positional_after_named`](../13-diagnostics/05-codes.md) | エラー | 名前つきの引数のあとに位置で渡す引数がある |
| [`required_after_default`](../13-diagnostics/05-codes.md) | エラー | 既定値のある引数のあとに、既定値のない引数を宣言している |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unexpected_mut_ref`](../13-diagnostics/05-codes.md) | エラー | 書き換える引数でない引数に、`&mut` を付けて渡した |
| [`unexpected_return_value`](../13-diagnostics/05-codes.md) | エラー | 戻り値の型がないラベル・`fn` の、値のある `return` |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`unknown_argument`](../13-diagnostics/05-codes.md) | エラー | 呼び出し先にない名前の引数 |
| [`unknown_function`](../13-diagnostics/05-codes.md) | エラー | 宣言されていない関数（`fn`・組み込み関数）の呼び出し |
| [`unknown_name`](../13-diagnostics/05-codes.md) | エラー | 宣言されていない変数の名前 |
| [`unclosed_bracket`](../13-diagnostics/05-codes.md) | エラー | 式の括弧が、閉じないまま、次の宣言かファイルの終わりに達した |
| [`unknown_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 知らない型の名前（宣言されていないトレイトの名前、宣言の型引数でない `where` 句の名前も） |
| [`unsupported_element_type`](../13-diagnostics/05-codes.md) | エラー | 要素の型（キーを返す関数では、キーの型）がメソッドに合わない |
| [`unused_block_value`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 関数のブロック・`fn` の本体・ブロック式で、最後でない項目に式を書いた（末尾の式でない式の行。[3.1](../03-items/01-functions.md)） |
| [`unused_type_param`](../13-diagnostics/05-codes.md) | エラー | `struct`・`enum` の型引数がフィールド・引数の型に現れない（`impl` の型の型引数を書かないときも） |

### Rust との違い

- 本体は止まらない計算だけで、停止点を持てない（止まる処理はラベル。[10 章](../10-labels.md)）。
- 引数に既定値と名前つきの引数（`f(x: 1)`）がある（Rust にはない）。
- `&T`・`&self`・`&式` は値と同じ意味で、参照の型・借用の検査はない。書き換えは `&mut` の引数で、呼び出し元の場所を書き換える（付録 A）。
- 関数の多重定義はない（Rust と同じ）。
