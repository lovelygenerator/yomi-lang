## 3.7 固有のメソッド

固有の `impl`（トレイトの名前を書かない `impl 型 { … }`）は、型にメソッド・関連関数・関連定数を足す。Rust の固有の `impl` と同じである。

```yomi
use std::log

struct Item {
    title: str,
    price: int,
}

impl Item {
    fn new(title: str) -> Self {
        return Item { title: title, price: 0 }
    }
    fn caption(self) -> str {
        return "[${self.title}]"
    }
    fn discount(&mut self, n: int) {
        self.price -= n
    }
}

label 店 {
    let mut it = Item::new("薬草")
    @it.discount(3)
    @log::info(it.caption())
}
```

```ebnf
inherent_impl = "impl" [ type_params ] impl_target [ where_clause ] "{" { { attribute } ( inherent_fn | inherent_const ) } "}" ;   (* impl_target は 3.6、attribute は 3.9、type_params・where_clause は 3.1 *)
inherent_fn   = [ visibility ] [ "const" ] "fn" identifier [ type_params ] "(" [ ( self_param | param ) { "," param } [ "," ] ] ")" [ "->" type ] [ where_clause ] block [ ";" ] ;   (* self_param は 3.6、const fn は 3.2 *)
inherent_const = [ visibility ] "const" identifier [ ":" type ] "=" expression [ ";" ] ;   (* 関連定数。1 行で書く *)
```

**固有の `impl`**（トレイトの名前を書かない `impl`）は、型にメソッドと関連関数を直接付ける。

- **書ける型**：同じモジュール（パッケージのソースを含む。[host の 3.1a](../../host/03-packages.md#31a-パッケージのソース)）で宣言した `struct`・`enum`。組み込みの型・ホストが登録した型・ほかのモジュールの型には書けない（`invalid_impl_target`。引数 `type`、`reason` は `inherent`）。それらの型には、トレイトの `impl`（[3.6](06-traits.md)）か、メソッド形式の呼び出し（[6.3](../06-expressions/03-calls.md)）で書く。 <!-- rule: impl.types -->
- `impl` は、モジュールの最上位にだけ書ける（`declaration_not_allowed`）。1 つの型に、固有の `impl` を複数書いてよい。 <!-- rule: impl.top-level -->
- **型引数**：型引数を持つ型には、`impl<T> Stack<T> { … }` と、型の型引数をすべて名前で書く（[3.6](06-traits.md) の `impl_target` と同じ）。制約は `impl<T: Ord> Stack<T>` と書き、中のすべての `fn` に掛かる。`fn` は、さらに自分の型引数を持てる（[4.4](../04-types/04-generics.md)）。 <!-- rule: impl.type-params -->
- **1 行の本体**：`impl Point { fn x(&self) -> int { self.x } const ZERO: int = 0 }` のように、本体を 1 行に書ける。項目の区切りはトレイトの `impl` と同じ（[3.6](06-traits.md) の「1 行の本体」）。 <!-- rule: impl.one-line-body -->
- **メソッド**：第 1 引数が `self` か `&mut self` の `fn`。`値.名前(…)` で呼ぶ。`self` と `&mut self` の意味は、トレイトのメソッドと同じ（[3.6](06-traits.md)、[3.1](01-functions.md) の「書き換える引数」）。 <!-- rule: impl.method -->
- **関連関数**：第 1 引数が `self` でない（引数のない場合を含む）`fn`。`型::名前(…)` で呼ぶ。ほかのモジュールの型は `モジュール::型::名前(…)`、`impl` の中では `Self::名前(…)` とも書ける（[9.4](../09-modules/04-paths.md)）。 <!-- rule: impl.assoc-fn -->
- **パスでのメソッドの呼び出し**：メソッドも `型::名前(値, …)` で呼べる（`Item::caption(it)`）。`&mut self` のメソッドは `Item::discount(&mut it, 3)` と書く。 <!-- rule: impl.method-by-path -->
- **`Self`**：`impl` の中では、`Self` は実装する型（型引数を含む）を指す（[3.6](06-traits.md) と同じ）。型を書く位置のほか、値（`Self::Rare(3)`・`Self { x: 1, y: 2 }`・`Self(5)`）とパターン（[7.1](../07-patterns.md)）にも書ける。トレイトの `impl` の中でも同じ。 <!-- rule: impl.self-type -->
- **名前**：同じ型の固有の `impl` の `fn` どうしと、`enum` のバリアントとで、名前が重なれば `duplicate_name`。トレイトのメソッドと同じ名前は書いてよい（呼び出しの解決は [6.1](../06-expressions/01-overview.md)）。 <!-- rule: impl.names -->
- **可視性**：`fn` と関連定数は、既定で、同じモジュールとその下のモジュールの中だけで使える（[9.5](../09-modules/05-visibility.md)。Rust と同じ）。`pub` を付けると、型を使えるところから使える。`pub(crate)` で、使えるところをクレートの中に限れる。ほかのモジュールから非公開のものを使うと `private_item`。トレイトの `impl`（[3.6](06-traits.md)）のメソッドには `pub` を書かない（トレイトと同じ公開範囲。`pub_not_allowed`）。 <!-- rule: impl.visibility -->
- **関連定数**：`const 名前[: 型] = 定数式` を書ける（`impl Vec2 { const ZERO: Vec2 = Vec2 { x: 0.0, y: 0.0 } }`）。使うときは `型::名前`（ほかのモジュールの型は `モジュール名::型::名前`）、`impl` の `fn` の本体では `Self::名前` とも書ける。右辺・型の決め方・計算の時期は、モジュールの `const`（[3.3](03-module-variables.md)）と同じ（`const fn` も呼べる。ほかの定数式から `型::名前` で使える）。`pub` を付けなければ、同じモジュールの中だけで使える（`private_item`）。同じ型の `fn`・関連定数・`enum` のバリアントと同じ名前は `duplicate_name`。型引数を持つ `impl` には書けない（`declaration_not_allowed`。引数 `what` は `impl_const`）。トレイトには書けない。 <!-- rule: impl.assoc-const -->
- **関数の値**：関連関数とメソッドは、`型::名前` と書いて関数の値にできる（`fn` と同じ規則。[3.1](01-functions.md)）。型引数を持つものは値にできない（`generic_fn_value`）。`&mut self` のメソッドの値の型は、第 1 引数が `&mut 型` の関数の型（`Item::discount` は `fn(&mut Item, int)`）。 <!-- rule: impl.fn-value -->
- **`dyn`**：固有のメソッドは、`dyn トレイト` の値からは呼べない（呼べるのはトレイトのメソッドだけ。[3.6](06-traits.md)）。 <!-- rule: impl.not-from-dyn -->
- 固有の `impl` の中には、`fn` と関連定数のほかは書けない（`type` は `unexpected_token`）。 <!-- rule: impl.only-fn-and-const -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`declaration_not_allowed`](../13-diagnostics/07-codes-modules.md) | エラー | ラベルの中に書けない宣言（`save var`・`persistent var`・`label` など）、型引数を持つ `impl` の関連定数 |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`generic_fn_value`](../13-diagnostics/05-codes.md) | エラー | 型引数を持つ `fn`・トレイトのメソッドを、型引数を書かずに関数の値にした（`fn` はターボフィッシュで型引数をすべて書けば値にできる） |
| [`invalid_impl_target`](../13-diagnostics/05-codes.md) | エラー | `type`：実装できない型（`Iter`・関数の型・`dyn`・タプル・`Range`）に `impl` を書いた |
| [`private_item`](../13-diagnostics/07-codes-modules.md) | エラー | 使えないところから、非公開の（`pub` のない、または `pub(…)` で使えるところを限った）宣言を使った |
| [`pub_not_allowed`](../13-diagnostics/07-codes-modules.md) | エラー | `pub` を書けないところに書いた（`what` は `reexport`（再公開できない `use`。`std::f64::consts` そのもの）・`impl`・`trait_method`・`trait_impl_method`・`variant`（enum のバリアント）・`variant_field`（バリアントのフィールド）・`script`（ブロックの埋め込み。[3.8](../03-items/08-embed.md)）） |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |

### Rust との違い

- Rust と同じ。固有の `impl` は、同じパッケージ・モジュールで宣言した型にだけ書ける。
