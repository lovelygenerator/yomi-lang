## 3.4 struct と enum

`struct` は名前つきのフィールドの組を、`enum` は決まった種類（バリアント）のどれか 1 つを持つ型を宣言する。Rust と同じ書き方で、フィールドには既定値を書ける。値を作る式は [6.2](../06-expressions/02-literals.md)、型引数を持つ型は [4.4](../04-types/04-generics.md) で定める。

```yomi
pub struct Item {
    pub name: str,
    pub price: int = 0,
}

pub enum Quest {
    NotStarted,
    Active { step: int },
    Done,
}

fn demo() -> Quest {
    let potion = Item { name: "薬草", price: 8 }
    let free = Item { name: "木の棒", .. }
    if potion.price > free.price { Quest::Active { step: 1 } } else { Quest::NotStarted }
}
```

```ebnf
enum_decl   = "enum" identifier [ type_params ] "{" variant { "," variant } [ "," ] "}" ;
variant     = identifier [ "(" type { "," type } ")" | "{" [ vfield { "," vfield } [ "," ] ] "}" | "=" expression ] ;   (* = は判別値（下） *)
vfield      = any_name ":" type [ "=" expression ] ;   (* 名前つきのフィールド。pub は書かない（enum と同じ公開範囲） *)
struct_decl = "struct" identifier [ type_params ]
              [ "{" [ field { "," field } [ "," ] ] "}" | "(" tuple_field { "," tuple_field } [ "," ] ")" ] ;
tuple_field = [ visibility ] type ;   (* タプル構造体 *)
field       = [ visibility ] any_name ":" type [ "=" expression ] ;   (* any_name は 1.5。予約語も使える。= の右辺は定数式 *)
```

- `enum` と `struct` の宣言は、モジュールの最上位にだけ書ける。宣言は、`{ }` の中で複数の行にまたがってよい。型は、宣言より前でも後ろでも使える。ラベルの中に書くと、`declaration_not_allowed`。 <!-- rule: type-decl.top-level -->
- 同じ名前の型は、同じモジュールの中に 2 つ宣言できない（`duplicate_name`）。`struct` の中のフィールドの名前、`enum` の中のバリアントの名前も、重ならない。フィールドの名前には、予約語も使える（`struct Span { start: int, end: int }`。[1.5](../01-lexical.md#15-予約語と名前の種類)）。バリアントの名前には、予約語は使えない。 <!-- rule: type-decl.duplicate -->
- 型は、既定値が作れるなら、自分自身を含んでよい（再帰型。[4.1](../04-types/01-overview.md)）。 <!-- rule: type-decl.recursive -->
- **フィールドのない struct**：`struct Flat` と `struct Flat {}` は同じで、フィールドを持たない struct を宣言する。値は `Flat`・`Flat {}`（ほかのモジュールでは `モジュール名::Flat`。下の「struct の値」）、パターンは `Flat`・`Flat {}`・`{}`（[7.1](../07-patterns.md)）。フィールドのない struct は型引数を持てない（`unused_type_param`）。セーブの型の形は `struct {}`（[host の 4.3](../../host/04-save/03-body.md)）。 <!-- rule: type-decl.fieldless-struct -->
- **フィールドの既定値**：`left: int = 0` のように、フィールドの型の後ろに `= 定数式`（[3.3](03-module-variables.md)）を書くと、そのフィールドの既定値になる。struct のリテラルの最後に `..` だけを書くと、書かなかったフィールドをこの値で埋める（下の「struct の値」）。式は、宣言したモジュールの中で、フィールドの型を求められる型として評価する（型が合わなければ `type_mismatch`、定数式でなければ `not_constant`）。型引数を型に含むフィールドにも書ける。そのとき式は、型引数を「どの型でもよい未知の型」として検査し、どの型引数でも合う定数式だけを受け付ける（`msgs: list<M> = []`・`last: Option<M> = None`。型引数の型の値が要る式は `type_mismatch`）。既定値は、型の形（セーブの `types`。[host の 4.3](../../host/04-save/03-body.md)）には入らない。 <!-- rule: type-decl.field-default -->
- **セーブとの関係**：既定値のあるフィールドを足す・バリアントを足す・フィールドやバリアントの宣言の順を変える変更は、前のセーブを読むときに、値を今の形に合わせる（足したフィールドは既定値で埋める。[host の 4.6](../../host/04-save/06-load.md) の「型の形の合わせ方」）。フィールドを消す・既定値のないフィールドを足す・バリアントを消す・型を変える変更は、`migrate`（[14 章](../14-migrate.md)）で扱わなければ、前のセーブを読めない（`LoadPolicy` による）。 <!-- rule: type-decl.save-compat -->
- ほかのモジュールの型は、`モジュール名::型名` と書いて使う（型注釈・struct のリテラル・enum の値）。 <!-- rule: type-decl.other-module -->
- **判別値**：引数とフィールドを持たないバリアントだけの `enum` では、バリアントに `名前 = 定数式`（[3.3](03-module-variables.md)。`int`）で判別値を書ける（`enum Level { Low = 1, Mid, High = 10 }`）。書かないバリアントの判別値は、前のバリアントの値に 1 を足したもの（最初のバリアントは 0。`int` の範囲を超えれば `const_eval_failed`、`error` は `integer_overflow`）。値が重なれば `duplicate_discriminant`（引数 `name` は後ろのバリアント、`value`）。`int` でなければ `type_mismatch`。引数かフィールドを持つバリアントがある `enum` に書くと `unexpected_token`。判別値は、組み込み関数 `to_int(e)`（[12.8](../12-builtins/08-functions.md)）で読む（`as` は持たない。[付録 A](../appendix-omitted.md)）。判別値を書かなくても、引数とフィールドを持たないバリアントだけの `enum` は `to_int` で読める（宣言の順に 0 から）。バリアントの名前は、組み込み関数 `variant_name(e)`（[12.8](../12-builtins/08-functions.md)）で読む（どの `enum` にも使える）。判別値は値の比べ方・並べ方（宣言の順）を変えない。セーブ・JSON には、今までどおりバリアントの名前で入れる（判別値は入れない）。 <!-- rule: type-decl.discriminant -->

### 非公開のフィールド

struct のフィールドは、既定で、型を宣言したモジュールと、その下のモジュールの中でだけ使える（非公開。Rust と同じ）。フィールドの前に `pub` を書くと、ほかのモジュールからも使える。`pub(crate)` で、使えるところをクレートの中に限れる（[language の 9.5](../09-modules/05-visibility.md)）。

```
pub struct Party {
    members: list<str>,
    pub limit: int,
}

pub fn party(limit: int) -> Party {
    return Party { members: [], limit: limit }
}

impl Party {
    pub fn join(&mut self, name: str) -> bool {
        if self.members.len() >= self.limit || self.members.contains(name) {
            return false
        }
        self.members.push(name)
        return true
    }

    pub fn size(self) -> int {
        return self.members.len()
    }
}
```

- ほかのモジュールでは、非公開のフィールドを、読む（`p.members`）・書く（`p.members = []`・`p.members.push(x)`）・struct のリテラルで与える・パターンで名指す（`{ members }`・`{ members: m }`）ことができない（`private_field`。引数 `type` は型の名前、`field` はフィールドの名前）。非公開のフィールドを持つ型の struct のリテラルは、`..式` で非公開のフィールドを書かずに済ませても、ほかのモジュールでは書けない（`private_field`）。値を作るのは、宣言したモジュールの `fn`・関連関数（[3.7](07-impl.md)）である。 <!-- rule: private-field.other-module -->
- 宣言したモジュールとその下のモジュールの中では、どこでも使える（`fn`・ラベル・固有の `impl`・トレイトの `impl` の中）。それ以外のモジュールに書いたトレイトの `impl`（[3.6](06-traits.md)）の中では使えない。 <!-- rule: private-field.own-module -->
- 非公開のフィールドを持つ型の値も、ほかのモジュールで受け取り、渡し、`==` で比べ（すべてのフィールドを比べる）、変数に入れ、セーブに入れられる。型の名前も、型が `pub` なら書ける。 <!-- rule: private-field.whole-value -->
- ほかのモジュールのパターンでは、非公開のフィールドは、パターンに書かないフィールドと同じに見ない（`{ limit }`。網羅性の検査（[7.1](../07-patterns.md)）でも同じ）。 <!-- rule: private-field.patterns -->
- REPL（[host/07-repl/](../../host/07-repl/README.md)）は、非公開の宣言（[language の 9.5](../09-modules/05-visibility.md)）と同じく、非公開のフィールドも使える。 <!-- rule: private-field.repl -->
- `${}` の文字列（[6.1](../06-expressions/01-overview.md)）は、非公開のフィールドも書く（`Party { members: [戦士], limit: 4 }`。Rust の `{:?}` と同じ）。ホストが隠したフィールド（Rust で `pub` だけを付けていないフィールドと `#[yomi(private)]` のフィールド。[host の 2.5](../../host/02-registry.md#25-rust-の型と-yomi-の型の対応)）は書かず、あれば最後に `..` を書く。 <!-- rule: private-field.to-string -->
- 既定値（[4.1](../04-types/01-overview.md)）は、非公開のフィールドも、ほかのフィールドと同じに作る。 <!-- rule: private-field.default-value -->
- `private` は予約語ではなく、フィールドの名前に使える（`pub private: int`）。フィールドの前に `private` を書くと `private_removed`（[9.5](../09-modules/05-visibility.md)）。 <!-- rule: private-field.not-a-keyword -->
- パッケージのソース（[host の 3.1a](../../host/03-packages.md#31a-パッケージのソース)）は、そのパッケージが登録した型を宣言したモジュールとして扱う。ホストが登録する型のフィールドは、Rust で `pub` だけを付けたものが公開になり、それ以外と `#[yomi(private)]` を付けたものが非公開になる（[host の 2.5](../../host/02-registry.md#25-rust-の型と-yomi-の型の対応)）。 <!-- rule: private-field.package-source -->
- 非公開かどうかは、型の形に含めない。`pub` を付けたり外したりしても、セーブの値（[host/04-save/](../../host/04-save/README.md)）は初期値に戻らない。 <!-- rule: private-field.not-in-shape -->

### タプル構造体

- `struct 名前(型, …)` は、フィールドに名前を付けず、位置で並べる struct（`struct Id(int)`・`struct Pt(float, float)`・`struct Wrap<T>(T)`）。フィールドの名前は、先頭から `0`・`1`・…（タプルの要素と同じ）。各フィールドは、名前つきのフィールドと同じく既定で非公開で、前に `pub` を書くと公開になる（`pub struct Id(pub int)`）。既定値は書けない。 <!-- rule: tuple-struct.decl -->
- 値は `名前(式, …)`（ほかのモジュールの型は `モジュール名::名前(式, …)`）。個数が違えば `arg_count`。要素は `id.0` で読み書きする。 <!-- rule: tuple-struct.value -->
- パターンは `名前(パターン, …)`（[7.1](../07-patterns.md)。網羅性は struct と同じ）。`let Id(raw) = id` で取り出せる。必ず合わないパターン（`enum` のバリアントなど）は `refutable_pattern`。 <!-- rule: tuple-struct.pattern -->
- `${}` では `Id(5)` と書く。セーブの値は、フィールドの名前が `0`・`1`・… の struct の値と同じ（[host/04-save/](../../host/04-save/README.md)）。 <!-- rule: tuple-struct.to-string-and-save -->
- 型の名前は、関数の値として使えない（`xs.map(|n| Id(n))` と書く）。中の型のトレイトの実装は引き継がない。 <!-- rule: tuple-struct.not-fn-value -->
- **補足**：取り違えを防ぐための型（`struct PlayerId(int)`）に使う。同じ型に別の名前を付けるだけなら、型の別名（[3.5](05-type-aliases.md)）を使う。

### 名前つきのフィールドを持つバリアント

- バリアントに `{ フィールド: 型, … }` を書くと、フィールドに名前のあるバリアントになる（`enum Msg { Move { x: int, y: int = 0 }, Quit }`）。フィールドの名前の規則と既定値（`= 定数式`）は、struct のフィールドと同じ。`pub` は書かない（フィールドは enum と同じに見える。書くと `pub_not_allowed`。[9.5](../09-modules/05-visibility.md)）。同じ名前のフィールドは `duplicate_field`。 <!-- rule: named-variant.decl -->
- 値は `型名::バリアント { フィールド: 値, … }` で作る（`Msg::Move { x: 1, y: 2 }`）。書き方は struct のリテラルと同じ：省略形（`Msg::Move { x, y }`）、書かなかったフィールドを既定値で埋める最後の `..`（`Msg::Move { x: 1, .. }`）。フィールドは書いた順に評価する。求められる型がその `enum` なら、型名を省ける（`let m: Msg = Move { x: 1, y: 2 }`。名前が型を指すときは型）。`..式`（ほかの値から写す形）は書けない（`invalid_operation`）。無いフィールドは `unknown_field`、同じフィールドを 2 回書くと `duplicate_field`、足りないフィールドは `missing_field`。 <!-- rule: named-variant.value -->
- 名前つきのバリアントを `型名::バリアント(…)` や名前だけで書くと、`brace_kind_mismatch`（`expected` は `variant_fields`）。逆に、名前のないバリアントを `{ … }` で書くと、`brace_kind_mismatch`（`expected` は `variant_args`）。 <!-- rule: named-variant.brace-kind -->
- フィールドは `m.x` で読めない（`match` で取り出す）。パターンは `Msg::Move { x, y: 0 }`（[7.1](../07-patterns.md)）。 <!-- rule: named-variant.fields -->
- `${}` の形は `Msg::Move { x: 1, y: 2 }`。フィールドは宣言の順に並ぶ。`==` は、型・バリアント・フィールドの値で比べる。 <!-- rule: named-variant.to-string-and-eq -->
- 型の形（セーブの `types`。[host の 4.3](../../host/04-save/03-body.md)）は `Move { x: int, y: int }` の形で、フィールドの名前を含む。値のセーブの形は [host の 4.3](../../host/04-save/03-body.md)。 <!-- rule: named-variant.shape -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`arg_count`](../13-diagnostics/05-codes.md) | エラー | 引数の数が合わない |
| [`brace_kind_mismatch`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `名前 { … }` の中身が、名前の指すものと合わない（型なら struct のリテラル、それ以外ならブロック引数） |
| [`const_eval_failed`](../13-diagnostics/05-codes.md) | エラー | `const` の計算（`const fn` の呼び出しを含む。[3.1](../03-items/01-functions.md)）が実行時エラーになる |
| [`declaration_not_allowed`](../13-diagnostics/07-codes-modules.md) | エラー | ラベルの中に書けない宣言（`save var`・`persistent var`・`label` など）、型引数を持つ `impl` の関連定数 |
| [`duplicate_discriminant`](../13-diagnostics/05-codes.md) | エラー | `enum` の 2 つのバリアントの判別値が同じ（`name` は後ろのバリアント） |
| [`duplicate_field`](../13-diagnostics/05-codes.md) | エラー | 同じフィールドの名前が重なっている（`struct`・バリアントの宣言、struct・バリアントのリテラル、構造体のパターンと分解） |
| [`duplicate_name`](../13-diagnostics/05-codes.md) | エラー | 名前が重なっている（ローカル変数を隠す `let` は除く。[5.2](../05-statements/02-let.md) の「シャドーイング」） |
| [`invalid_operation`](../13-diagnostics/06-codes-types-exprs.md) | エラー | この型には使えない演算 |
| [`missing_field`](../13-diagnostics/05-codes.md) | エラー | `struct` のリテラル・名前つきのフィールドを持つバリアントの値に無いフィールド |
| [`not_constant`](../13-diagnostics/05-codes.md) | エラー | 定数式でない初期値・`const` の右辺・引数の既定値 |
| [`private_field`](../13-diagnostics/05-codes.md) | エラー | 使えないところから、struct の非公開の（`pub` のない、または `pub(…)` の）フィールドを使った（読む・書く・リテラル・パターン・`..式`） |
| [`private_removed`](../13-diagnostics/07-codes-modules.md) | エラー | なくなった `private` を書いた（宣言は `pub` を付けない限り非公開。`yomi fix` が消す） |
| [`pub_not_allowed`](../13-diagnostics/07-codes-modules.md) | エラー | `pub` を書けないところに書いた（`what` は `reexport`（再公開できない `use`。`std::f64::consts` そのもの）・`impl`・`trait_method`・`trait_impl_method`・`variant`（enum のバリアント）・`variant_field`（バリアントのフィールド）・`script`（ブロックの埋め込み。[3.8](../03-items/08-embed.md)）） |
| [`refutable_pattern`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `else` のない分解に、合わない場合があるパターンを書いた（`no_match`）、または、名前と `_` だけを書ける所に、ほかのパターンを書いた（`nested`） |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`unexpected_token`](../13-diagnostics/05-codes.md) | エラー | 思いがけない字句 |
| [`unknown_field`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `struct`・バリアントに無いフィールド（読み出し・代入・リテラル・パターン。[6.1](../06-expressions/01-overview.md)、[6.2](../06-expressions/02-literals.md)） |
| [`unused_type_param`](../13-diagnostics/05-codes.md) | エラー | `struct`・`enum` の型引数がフィールド・引数の型に現れない（`impl` の型の型引数を書かないときも） |

### Rust との違い

- フィールドに既定値を書ける（`hp: int = 10`）。リテラルの `..` で、書かなかったフィールドに既定値を入れる（Rust にはない。`Default` に近い）。
- `#[derive(…)]` は書かない。`==`（`Eq`）・表示（`${}`）・保存は、型の形から決まる。`<` などの比べと並べ替え（`Ord`）は、`impl Ord for 型` を書く（[12.9](../12-builtins/09-traits.md)）。
- 判別値は `as` ではなく `to_int(v)` で読む（[12.8](../12-builtins/08-functions.md)）。
