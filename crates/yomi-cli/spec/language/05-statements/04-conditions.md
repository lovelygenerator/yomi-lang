## 5.4 条件と `if let`

`if` は条件が真のときにブロックを実行する。条件は `bool` でなければならない。`if let` と、条件の中の `let`（`&&` でつなげる）で、パターンに合ったときだけ実行できる。Rust と同じ書き方である。

```yomi
fn greet(name: Option<str>, level: int) -> str {
    if let Some(n) = name && level >= 3 {
        "ようこそ、${n} さん"
    } else if level >= 3 {
        "ようこそ"
    } else {
        "まだ早い"
    }
}
```

- **`if let`**：`if let パターン = 式 { … } else { … }` は、`match 式 { パターン => { … }, _ => { … } }` と同じ（`else` は省ける。省けば、合わないときは何もしない）。パターンは [7.1](../07-patterns.md) のものと同じ規則で、束縛した名前は、`if` 側のブロックの中だけで使える（`else` 側では使えない）。網羅性は求めない。`else if let …` も書ける。式が `Option` や `enum` などパターンと合う型でなければ、`type_mismatch`。 <!-- rule: if-let.as-match -->
- **条件の let**：`if`・`else if`・式の `if`・`while` の条件は、`let パターン = 式` と `bool` の式を、`&&` でつないで書ける（`if let Some(x) = a && x > 0 && let Ok(y) = f(x) {`・`while let Some(t) = next_task() {`）。
  - 左から順に評価する。`let` は、値がパターンに合えば名前を束縛して次へ進み、合わなければ条件全体が偽になる（後ろは評価しない）。`bool` の式は、偽なら条件全体が偽（後ろは評価しない。ふつうの `&&` と同じ）。 <!-- rule: let-chain.order -->
  - `let` で束縛した名前は、その後ろの条件と、条件が真のときの本体（`if` 側のブロック・`while` の本体）で使える。`else` 側では使えない。名前の重なりは、`match` と同じ（`duplicate_name`）。 <!-- rule: let-chain.scope -->
  - `let` の右辺は、一番外に `&&`・`||` を含まない式。含めるときは `( )` で囲む（`if let true = (a && b) {`）。`if let P = a && b` は、`let P = a` と `b` の 2 つの項と読む。 <!-- rule: let-chain.rhs -->
  - `let` を含む条件では、項を `||` でつなげない。`let` は、条件の一番外の `&&` の項としてだけ書ける（`( )` の中・`||` の項・式の途中は `invalid_let_condition`）。 <!-- rule: let-chain.no-or -->
  - `while` の条件は、繰り返しのたびに、先頭から評価し直す。束縛した名前は、1 回の繰り返しの中のローカル変数（`while` の本体の `let` と同じ）。 <!-- rule: let-chain.while -->
  - `let` の右辺と `bool` の項の型・パターンの規則は、`if let` と同じ。網羅性は求めない。 <!-- rule: let-chain.types -->

### 先頭の `&mut 場所`

`for` の `in` の後ろ、文の `if let`・`while let`（条件の `let` を含む）・文の `match` の対象の全体に、`&mut 場所` を書ける。パターンで束縛した名前は、中身の写しではなく**その場所**になり、書き換えが元に入る。

```yomi
struct Enemy { name: str, hp: int, stun: Option<float> }
enum State { Idle { t: float }, Run(int) }

fn tick(enemies: &mut list<Enemy>, st: &mut State, dt: float) {
    for e in &mut enemies {
        e.hp -= 1
        if let Some(t) = &mut e.stun {
            t -= dt
        }
    }
    enemies.retain(|e| e.hp > 0)
    match &mut st {
        State::Idle { t } => {
            t += dt
            if t > 1.0 { st = State::Run(0) }   // この後 t を使わないので書ける
        }
        State::Run(n) => { n += 1 }
    }
}
```

- **場所**：書き換える引数に渡せる場所と同じ（[3.1](../03-items/01-functions.md) の「渡せる場所」。代入できない場所は代入と同じ診断、場所でない式は `mut_ref_not_place`）。場所の添字・キーは、文を始めるとき（`while` では条件を評価するたび）に 1 度だけ評価する。 <!-- rule: mut-bind.places -->
- **束縛した名前**：`mut` も `*` も付けずに、書き換える引数と同じに読み書きする（`t -= dt`・`e.items.push(1)`）。`&mut e` でほかの `fn` に渡せて、`&mut self` のメソッドを呼べる。使えるのは、`if` 側のブロック・アーム・ループの本体の中（条件の `let` の後ろの条件と、アームの条件では、読める）。`|` の選択肢で束縛する名前は、どの選択肢でも同じ位置（同じ番目のフィールド・要素）の場所でなければならない（`S::C { h } | S::D { h }` で、`h` が `C` では 1 番目、`D` では 2 番目のフィールドなら `mut_ref_conflict`。引数 `what` は `alternatives`）。違う位置なら、アームを分ける。 <!-- rule: mut-bind.name -->
- **持ち出せない**：名前をほかの変数・フィールドに入れると、その時点の値の写しになる。ラムダ式が捕捉しても写しになる。 <!-- rule: mut-bind.no-escape -->
- **止まらない**：本体に、停止点（停止型のコマンド・`choice`・`select` など）・`call`・`spawn`・待ち（`join`・`recv` など）・`yield` を書けない（`stop_in_mut_head`。引数 `what`）。`jump`・`end`・`return` で抜けるのはよい。`else` 側は本体ではないので、止まれる。 <!-- rule: mut-bind.no-stop -->
- **重なる場所への書き込み**：本体で、先頭の場所と重なる場所（[3.1](../03-items/01-functions.md) の「重なり」）を、束縛した名前を通さずに書き換えるときは、次の決まりに従う。読むのはいつでもよい。1 つのパターンで束縛した名前どうし（`[a, .., b]`・`Two(a, b)`）は重ならない。
  - `for` では書けない（`mut_ref_conflict`。引数 `name`、`what` は `head`）。 <!-- rule: mut-bind.not-in-for -->
  - `if let`・`while let`・`match` では、書き換えた後に、束縛した名前を（内側のループの次の周も含めて）使わなければ書ける。使えば `mut_ref_conflict`。 <!-- rule: mut-bind.after-write -->
- **書けない所**：値を返す `match`・`if let` の対象には書けない（`unexpected_mut_ref`。引数 `name` は空、`arg` は `value`）。`let`（`let … else` を含む）の右辺など、ほかの式の位置では `unexpected_token`。 <!-- rule: mut-bind.not-in-value -->

#### 写しへの書き込みの警告

場所の中身を写した名前（`for mut e in es`・`if let Some(mut n) = o`・`let mut e = es[0]`）に書き、その後どこでも読まないと、警告 `lost_update`（引数 `name` は写した名前、`place` は写した元の場所）。書き換えが元に入ると思い違えたときに気づくためのもので、コンパイルは通る。

```yomi
fn weaken(enemies: &mut list<int>) {
    for mut hp in enemies { hp -= 1 }   // lost_update：元の enemies は変わらない
    for hp in &mut enemies { hp -= 1 }  // 元を書き換える
}
```

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`invalid_let_condition`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 条件の `let` を、条件の一番外の `&&` の項でない所（`( )` の中・`||` の項・式の途中）に書いた |
| [`lost_update`](../13-diagnostics/05-codes.md) | 警告 | 場所から写した名前への、後で読まれない書き込み |
| [`mut_ref_conflict`](../13-diagnostics/05-codes.md) | エラー | 先頭の `&mut` の場所と重なる場所を、本体で書き換えた（`what` は `head`）。`|` の選択肢で、同じ名前が違う位置の場所を指した（`what` は `alternatives`） |
| [`mut_ref_not_place`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `&mut` の後ろが場所でない |
| [`stop_in_mut_head`](../13-diagnostics/05-codes.md) | エラー | 先頭に `&mut 場所` を書いた文の本体で止まる |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unexpected_mut_ref`](../13-diagnostics/05-codes.md) | エラー | `&mut` を書けない所に書いた |

### Rust との違い

- 条件は `bool` だけ（Rust と同じ）。書き方も Rust と同じ。
- 先頭の `&mut 場所` で束縛した名前は、`*` を付けずに書き換える（Rust は `*t -= dt`）。参照の値ではないので、変数に入れると写しになる。
