## 3.5 型の別名

`type` は、型に別の名前（型の別名）を付ける。Rust の `type` と同じで、新しい型は作らない（別名と元の型は同じ型である）。

```yomi
type Hp = int
type Handler<M> = fn(M) -> M

fn twice(h: Handler<Hp>, x: Hp) -> Hp {
    h(h(x))
}
```

```ebnf
type_alias = "type" identifier [ "<" identifier { "," identifier } ">" ] "=" type ;
```

- モジュールの最上位に `[pub] type 名前[<型引数>] = 型` を書ける（`type Hp = int`・`type Handler<M> = fn(M) -> M`・`type Pair<A, B> = (A, B)`）。別名は、右の型と同じ型を指す（別の型を作らない。取り違えを防ぐ型はタプル構造体で作る）。 <!-- rule: type-alias.decl -->
- 型を書く位置ならどこでも使える。型引数を持つ別名は、使うときに型引数をすべて書く（`Handler<int>`。数が違えば `arg_count`）。型引数に制約は書けない（`unexpected_token`）。 <!-- rule: type-alias.use -->
- 右の型が型引数のない `struct`・`enum` の別名（`type P = Pos`）は、その型の名前としても使える（構造体のリテラル `P { x: 1, y: 2 }`・パターン・`impl P`）。 <!-- rule: type-alias.as-type-name -->
- `pub` を付けると、ほかのモジュールから `モジュール名::名前` で使える（付けなければ使えない。[9.5](../09-modules/05-visibility.md)）。同じモジュールの型・トレイト・ほかの宣言と同じ名前は `duplicate_name`。組み込みの型の名前は、`struct` と同じく隠せる（[1.5](../01-lexical.md#15-予約語と名前の種類)）。 <!-- rule: type-alias.pub -->
- 診断・`${}`・宣言ファイルの型は、別名でなく元の型の名前で書く。 <!-- rule: type-alias.shown-as-original -->
- 別名が、ほかの別名を通して自分自身を指すと `cyclic_type_alias`（引数 `name`）。 <!-- rule: type-alias.cyclic -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](../13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`cyclic_type_alias`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 型の別名が、ほかの別名を通して自分自身を指している |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |

### Rust との違い

- Rust と同じ（新しい型を作らない別名）。
