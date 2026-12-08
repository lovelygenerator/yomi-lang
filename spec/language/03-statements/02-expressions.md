## 3.2 式

```ebnf
expression = or_expr ;
or_expr    = and_expr { "||" and_expr } ;
and_expr   = eq_expr  { "&&" eq_expr } ;
eq_expr    = cmp_expr [ ( "==" | "!=" ) cmp_expr ] ;
cmp_expr   = infix_expr [ ( "<" | "<=" | ">" | ">=" ) infix_expr ] ;
infix_expr = bor_expr { identifier bor_expr } ;   (* `infix fn` の呼び出し（下の「中置の呼び出し」）。identifier は予約語・文脈つきの語でない名前 *)
bor_expr   = bxor_expr { "|" bxor_expr } ;
bxor_expr  = band_expr { "^" band_expr } ;
band_expr  = shift_expr { "&" shift_expr } ;
shift_expr = add_expr { ( "<<" | ">>" ) add_expr } ;
add_expr   = mul_expr { ( "+" | "-" ) mul_expr } ;
mul_expr   = unary    { ( "*" | "/" | "%" ) unary } ;
unary      = ( "-" | "!" | "+" ) unary | postfix ;
postfix    = primary { call_args [ block_arg ] | "." identifier | "." tuple_index | "[" expression "]" | "?" } ;
tuple_index = "0" | nonzero_digit { digit } ;   (* タプルの要素（3.1） *)   (* `?` は 3.2 の「Option の `?`」。block_arg は 3.11 *)
call_args  = "(" [ call_arg { "," call_arg } [ "," ] ] ")" ;
call_arg   = [ identifier ":" ] ( expression | mut_arg ) ;   (* 名前つきの引数。3.5 *)
mut_arg    = "&" "mut" target ;   (* 書き換える引数。target は 3.3。3.5 の「書き換える引数」 *)
primary    = int_literal | float_literal | bool_literal | string_literal
           | path | "(" expression ")"   (* path は 4.2b *)
           | "(" expression "," expression { "," expression } [ "," ] ")"   (* タプル（3.1）。要素は 2〜12 個 *)
           | list_literal | map_literal | struct_literal
           | "Some" "(" expression ")" | "None"
           | lambda | if_expr | match_expr ;
if_expr      = "if" condition value_block
               "else" ( if_expr | value_block ) ;                    (* 下の「式の if と match」 *)
match_expr   = "match" expression "{" { expr_arm } "}" ;
expr_arm     = pattern [ "if" expression ] "=>" ( value_block | expression ) [ "," ] ;
value_block  = "{" { statement sep } expression [ sep ] "}" ;          (* sep は改行か ";" *)
lambda       = ( "||" | "|" [ lambda_param { "," lambda_param } ] "|" ) expression ;   (* 3.5 *)
lambda_param = ( identifier | tuple_pat ) [ ":" type ] ;   (* tuple_pat は 3.6 *)
list_literal = "[" [ expression { "," expression } [ "," ] ] "]" ;
map_literal  = "map" "{" [ map_entry { "," map_entry } [ "," ] ] "}" ;
map_entry    = expression ":" expression ;
```

- `list`・`map`・struct のリテラルと、呼び出しの引数は、最後の `,` を付けてもよい（`[1, 2,]`・`f(a, b,)`。意味は変わらない）。複数行に書けるのは、2.8 のとおり。
- map のリテラルは、先頭に `map` を付けて書く（例：`map { "a": 1, "b": 2 }`）。ブロックの `{ }` と区別するため。型名の `map<K, V>` とは、次の字句が `<` か `{` かで区別する。
- 空の map は `map {}` と書く。型は、変数の型注釈・代入先・フィールドの型・引数の型・`==` `!=` の反対側の型から決まるときだけ書ける。決まらないときは、エラー（`cannot_infer_type`）。
- リテラルの要素のキーどうし・値どうしの型は、そろっていなければならない（`type_mismatch`）。同じキーを 2 度書いたときは、あとの値が、最初の位置の値を更新する。
- `m[k]` は、キー `k` の値を読む。無ければ、実行時エラー（`KeyNotFound`。引数 `key` は、キーの `${}` での文字列）。
- `m.len()`（`int`）・`m.is_empty()`（`bool`）・`m.has(k)`（`bool`）・`m.get(k)`（`Option<V>`。無ければ `None`）・`m.keys()`（`list<K>`）・`m.values()`（`list<V>`）・`m.entries()`（`list<(K, V)>`。キーと値の組）は、式の中で使える。`keys`・`values`・`entries` は、挿入順で、コピーを返す。`remove(k)`・`clear()` は文（3.3）。`xs.is_empty()`（`list`）も使える。

- リストのリテラルは `[a, b]`。要素の型はそろっていなければならない（`type_mismatch`）。`xs[i]` は、`i` 番目（0 から）の要素。範囲外は、実行時エラー（`IndexOutOfRange`。引数 `index`・`len`）。
- `xs.len()`（`int`）と `xs.contains(x)`（`bool`）は、式の中で使える。関数を受け取るメソッド（`map`・`filter`・`any`・`all`・`find`・`count`・`fold`・`sort_by`・`min_by`・`max_by`）と、並べ替え・集計・切り出しなどの関数を取らないメソッド（`sort`・`reverse`・`sum` など）も、式の中で使える（3.5 の「list のメソッド」）。`xs.choose()`（`Option<T>`）は、要素を 1 つ乱数で選ぶ（空なら `None`。3.8 の PRNG の主の系列を使い、`random(0, xs.len() - 1)` と同じ割り当てで添字を選ぶ。空のときは乱数を引かない）。式の中・`fn` の中で使える。列を変えるメソッド（`push`・`insert`・`remove`・`clear`・`shuffle`・`extend`・`retain`・`truncate`・`swap`・`pop`）は、受け手を書き換える組み込みのメソッド（`&mut self`。3.5 の「書き換える引数」）で、受け手は場所でなければならない（3.3）。式の中でも使える。型に無いメソッドは、組み込みになく、可視の関数にも無いとき `unknown_method`（関数をメソッドの形で呼ぶ規則は、次の「メソッド形式の呼び出し」）。`str` に組み込みのメソッドはない。文字列の操作（長さ・切り出し・検索・変換など）は、`text` パッケージ（packages/text.md）のコマンドで行い、`use std::text` のあとは `s.len()` のように、メソッドの形でも呼べる。`Option` の組み込みのメソッドは、「Option のメソッドと `?`」。
- `Some(x)` と `None` は、`Option<T>` の値。
- `s.f` は、`struct` のフィールドの読み出し。無いフィールドは、`unknown_field`。struct のリテラルは、3.7。
- `enum` の値は `型名::バリアント`（引数があれば `型名::バリアント(式, …)`）。ほかのモジュールの型は `モジュール名::型名::バリアント`（4.2b）。無いバリアントは、`unknown_variant`。
- **バリアントの名前だけの値**：位置の型（`None`・空の `[]` の型を決める位置と同じ：引数（名前つきの引数・既定値を含む）・型注釈のある `let`・変数とフィールドと添字への代入・`return`・struct のリテラルのフィールド・バリアントの引数・求められる型が決まる `list`・`map` の要素と値・`Some( )`・`Ok( )`・`Err( )` の中・`==` `!=` の反対側）が `enum` のとき、名前だけ（`Left`）か、名前の呼び出し（`Gold(10)`）で、その型のバリアントを書ける（`pad.down(Left)`・`let b: Button = Left`・`if b == Left {`）。名前は、まずふつうに探し（ローカル変数・引数・同じモジュールの名前・`use` した名前・組み込み関数）、見つかればそれを使う。見つからず、位置の型の `enum` にその名前のバリアントがあれば、そのバリアント。どちらでもなければ `unknown_name`（位置の型が `enum` なら、そのバリアントの名前から近い綴りを `suggestions` に入れる。6.4）。定数式（3.4）でも同じ。`a.b` は、いつも値 `a` のフィールドかメソッドとして読む。`a` が変数でなく、モジュール・パッケージ・型の名前なら、`legacy_path_dot`（4.2b）。
- `${式}` に埋め込む `fixed` の値は、正確な 10 進で書く（小数部の末尾の `0` を除く。整数の値は `.0` を付ける：`1.5`・`-0.25`・`3.0`・`0.0000152587890625`）。
- `${式}` に埋め込む複合値の文字列は、決まった書き方になる。`list` は `[a, b]`、`Option` は `Some(x)` と `None`、`Result` は `Ok(x)` と `Err(e)`、`struct` は `Chara { name: 案内人, hp: 10 }`（フィールドは宣言の順）、`enum` は `Dir::North`・`Dir::Item(1, a)`、`map` は `map { a: 1, b: 2 }`（挿入順。空は `map {}`）、`Identity` は表示名（`name`）、関数の値は `<fn>`。要素の文字列は、`${}` に埋め込む書き方のまま（`str` に引用符は付かない）。

### メソッド形式の呼び出し

`x.f(引数, …)` は、組み込みのメソッドのほかに、**関数を、第 1 引数を前に出した形で呼ぶ書き方**として読める。式の中だけの書き方で、`x.f(a, b)` は `f(x, a, b)` と同じ意味になる（受け手 `x` を先に評価し、引数を左から順に評価する）。

- **解決の順**：`a.b(…)` の `a` が、変数でもフィールドの読み出しでもなく、モジュール・パッケージの名前なら、従来どおり、そのモジュールの関数の呼び出し（`text::len(s)`。3.5）。そうでなければ、`a` の型 `T` を静的に決めて、次の順に探す。
  1. `T` の組み込みのメソッド（`list`・`map`・`Option`・`Result`、数の型。3.2）。あれば、それが勝つ。同じ名前の関数があっても、組み込みを使う（診断にしない）。
  2. 可視の関数のうち、名前が `b` で、第 1 引数の型が `T` と同じもの。型は完全に同じでなければならない（暗黙の変換はしない）。あわせて、可視のトレイト（自分のモジュールのものと、`use` したモジュールのもの）のうち、`T` が実装しているもの（`T` が型引数なら制約のトレイト、`dyn` ならそのトレイト）の、名前が `b` のメソッド（3.10）。関数とトレイトのメソッドは同じ順位で、合わせて 2 つ以上なら `ambiguous_method`。
- **可視の関数**：自分のモジュールの `fn` と、`use` したモジュールの `fn`（4.2 で、`モジュール名::名前(…)` と書けるもの）。`use` したパッケージのコマンドのうち、式の中で呼べるもの（問い合わせ型。3.2）。副作用型・停止型のコマンドは、メソッドの形では呼べない（`@` を付けて文として呼ぶ。2.2）。`use` していないモジュール・パッケージの関数は、メソッドの形でも見えない（`unknown_method`）。メソッドの形での解決も、その `use` を使ったものとして数える（`unused_import` の判定。4.2）。
- 解決した関数が複数あれば、`ambiguous_method`（引数 `name`・`candidates`。候補は `モジュール名::名前` の一覧）。受け手の型が `T` でない関数は、候補にならない。
- **引数**：受け手のあとの引数は、通常の呼び出しと同じ規則に従う（既定値・名前つきの引数。3.5）。受け手は第 1 引数なので、名前つきでは渡せない。組み込みのメソッドには、従来どおり、名前つきの引数を渡せない。
- **書き換える受け手**：解決した関数・メソッドの第 1 引数（`self`）が書き換える引数（`&mut T`・`&mut self`。3.5）なら、受け手を `&mut` で渡す（`hero.damage(3)` は `damage(&mut hero, 3)` と同じ）。受け手に `&mut` は書かない。受け手は場所（3.3 の `target`）でなければならない（`mut_ref_not_place`）。
- **文として書くとき**：行頭の `識別子.名前(…)` は、組み込みの書き換えるメソッド（3.3）のほかは、文の行にならない（2.6）。メソッドの形の呼び出しを文として書くときは、`@受け手.名前(…)` と書く（2.2）。
- 例：`use std::text` のあと、`name.trim().len()` は `text::len(text::trim(name))` と同じ。ラムダ式を取る関数も、通常の呼び出しと同じ規則で、引数の型からラムダ式の引数の型が決まる（3.5）。
- 式の標準書式（3.9）は、書かれた形のまま出す（メソッドの形と、通常の呼び出しの形を、相互に書き換えない）。

### 数の型のメソッド

`int`・`float`・`fixed` は、次の組み込みのメソッドを持つ。`use` は要らない。式の中と `fn` の中で使える（定数式には書けない。3.4）。

- 関数の多重定義はない（同じ名前の `fn` は `duplicate_name`。3.5）。型によって働きが同じものは、型によらず同じ名前のメソッドにする。
- 戻り値の型は、表に書いたもののほかは、受け手と同じ型。受け手と同じ型の引数は、暗黙の変換をしない（`int` を `float` のメソッドに渡すと `type_mismatch`）。`float`・`fixed` の位置の整数リテラルは、3.1 のとおり、その型のリテラルとして読む（`x.max(0)`・`x.clamp(0, 1)`）。
- 受け手が整数リテラルなら `int`、小数のリテラルなら `float`（3.1。`2.abs()`・`1.5.floor()`）。単項の `-` は呼び出しより優先順位が低いので、`-2.abs()` は `-(2.abs())`（Rust と同じ）。
- `float` の計算（`powf`・`sqrt`・`hypot`・三角関数・逆三角関数・`exp`・`ln`）は、環境（OS・CPU）によらず同じ値になるよう、どの環境でも同じソフトウェアの計算で求める。`fixed` の `sin`・`cos`・`atan2` は、引数を `float` にして `float` と同じ計算をし、結果を最も近い `fixed`（同じ近さなら内部の整数が偶数のほう）に丸める。

| メソッド | 受け手 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `x.abs()` | `int`・`float`・`fixed` | 同じ型 | 絶対値。`int` の最小値は `integer_overflow`、`fixed` の最小値は `fixed_overflow` |
| `x.min(y)` / `x.max(y)` | `int`・`float`・`fixed` | 同じ型 | 小さいほう・大きいほう |
| `x.clamp(lo, hi)` | `int`・`float`・`fixed` | 同じ型 | `lo` 以上 `hi` 以下に収める。`lo > hi` は実行時エラー（`invalid_clamp_range`。引数 `lo`・`hi` は `${}` の書き方の文字列） |
| `x.pow(exp: int)` | `int` | `int` | べき乗（`0.pow(0)` は `1`）。`exp < 0` は実行時エラー（`negative_exponent`。引数 `exp`）、結果が範囲外なら `integer_overflow` |
| `x.wrapping_add(y)` / `x.wrapping_sub(y)` / `x.wrapping_mul(y)` | `int` | `int` | 足し算・引き算・掛け算。範囲を超えたら、64 ビットの 2 の補数で折り返す（実行時エラーにしない） |
| `x.count_ones()` | `int` | `int` | 1 のビットの数（64 ビットの 2 の補数で数える。`(-1).count_ones()` は `64`） |
| `x.leading_zeros()` / `x.trailing_zeros()` | `int` | `int` | 上の桁から・下の桁から続く 0 のビットの数（`0` は `64`） |
| `x.rotate_left(n: int)` / `x.rotate_right(n: int)` | `int` | `int` | 64 ビットの回転。`n` が 64 以上なら 64 で割った余りだけ回す。負は実行時エラー（`invalid_shift`。引数 `amount`） |
| `x.wrapping_shl(n: int)` / `x.wrapping_shr(n: int)` | `int` | `int` | `<<`・`>>` と同じだが、量は下位 6 ビット（64 で割った余り。負の数も 2 の補数の下位 6 ビット）だけを使う（実行時エラーにしない） |
| `x.unsigned_shr(n: int)` | `int` | `int` | 符号を考えない右シフト（上の桁に 0 を入れる。`(-1).unsigned_shr(60)` は `15`）。`n` が 0〜63 の外なら `invalid_shift` |
| `x.floor()` / `x.ceil()` / `x.round()` | `float`・`fixed` | `int` | 切り下げ・切り上げ・四捨五入（`round` の半分は 0 から遠いほうへ。`2.5.round()` は `3`、`(-2.5).round()` は `-3`）。`float` の結果が `int` の範囲（3.8 の `to_int` と同じ）の外なら `float_out_of_range` |
| `x.sqrt()` | `float`・`fixed` | 同じ型 | 平方根（`fixed` は、正確な値を切り下げたもの）。負の数は実行時エラー（`negative_sqrt`。引数 `x` は `${}` の書き方の文字列） |
| `x.sin()` / `x.cos()` | `float`・`fixed` | 同じ型 | 三角関数（ラジアン） |
| `y.atan2(x)` | `float`・`fixed` | 同じ型 | 点 (x, y) の角度（ラジアン、-π 以上 π 以下。受け手が `y`。Rust と同じ） |
| `a.lerp(b, t)` | `float`・`fixed` | 同じ型 | 線形補間 `a + (b - a) * t`（`t` の範囲は問わない。`fixed` は `fixed` の `*` の丸め。範囲外は `non_finite_float`・`fixed_overflow`） |
| `x.powf(exp: float)` | `float` | `float` | べき乗。結果が有限でなければ `non_finite_float` |
| `x.tan()` | `float` | `float` | 正接 |
| `x.asin()` / `x.acos()` | `float` | `float` | 逆正弦・逆余弦。-1 以上 1 以下の外は `non_finite_float` |
| `x.atan()` | `float` | `float` | 逆正接 |
| `x.exp()` / `x.ln()` | `float` | `float` | e の x 乗・自然対数。結果が有限でないとき（`ln` の 0 以下を含む）は `non_finite_float` |
| `x.hypot(y)` | `float` | `float` | 原点から点 (x, y) までの距離 |
| `x.to_radians()` / `x.to_degrees()` | `float` | `float` | 度をラジアンに・ラジアンを度にする |
| `x.remap(from_lo, from_hi, to_lo, to_hi)` | `float` | `float` | `x` を、`from_lo`〜`from_hi` の範囲から `to_lo`〜`to_hi` の範囲へ写す。`from_lo == from_hi` は実行時エラー（`empty_remap_range`。引数 `from` は `${}` の書き方の文字列） |

- 円周率などの定数は、パッケージ `math` の関数（`math::pi()`・`math::tau()`・`math::pi_fx()`）。packages/math.md。
- 受け手の型にないメソッドは、ほかのメソッドと同じく、可視の関数を探し（上の「メソッド形式の呼び出し」の解決の順）、なければ `unknown_method`。

### 中置の呼び出し

`infix fn`（3.5）と、ホストが中置にした問い合わせ型のコマンド（host/02-registry.md の 2.4）は、`左 名前 右` の形で呼べる（`a dot b`）。`名前(左, 右)` と同じ意味で、左、右の順に評価する。

- **名前**：識別子（`::` を付けない）。予約語と文脈つきの語（1.6）は書けない（`once` などは、それぞれの位置の意味で読む）。
- **解決**：名前は、`名前(左, 右)` と書いたときと同じ規則で探す（3.5。自分のモジュールの `fn`、集めるブロックの中では、いちばん内側の集めるブロックの `T` のモジュールの関数も。3.11 の「名前の省略」）。ほかのモジュール・パッケージの関数は、`use` していても、集めるブロックの名前の省略が効く位置でなければ、中置では呼べない（中置の名前には `::` を付けられないため）。見つかった関数に中置の印がなければ `not_infix`（引数 `name`）、見つからなければ `unknown_function`。引数の型は、ふつうの呼び出しと同じに検査する。組み込みのメソッド（`list`・`map`・`Option`・`Result`・数の型）と組み込み関数（3.8）は、中置では呼べない。
- **右の式**：第 2 引数の型を求められる型として読む（`float` の位置の整数リテラルは `float`。3.1）。型が違えば `type_mismatch`。
- 定数式（3.4）には書けない（`not_constant`）。標準書式（3.9）は `左 名前 右` のまま（呼び出しの形に書き換えない）。
- 優先順位は、算術・ビット演算子（`|` まで）より低く、比べる演算子より高い。左結合（`a dot b dot c` は `(a dot b) dot c`、`a + b dot c` は `(a + b) dot c`、`a dot b < 1` は `(a dot b) < 1`）。

### Option のメソッドと `?`

`Option<T>` には、次のメソッドを足す（式の中で使える）。

| メソッド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `o.is_some()` / `o.is_none()` | なし | `bool` | 値があるか／ないか |
| `o.unwrap_or(d)` | `T` | `T` | 値があればその値、なければ `d`。`d` は、`o` の値の有無にかかわらず評価する |
| `o.or(p)` | `Option<T>` | `Option<T>` | 値があれば `o`、なければ `p`。`p` は、同じく先に評価する |
| `o.map(f)` | `fn(T) -> U` | `Option<U>` | 値があれば `Some(f(値))`、なければ `None` |
| `o.and_then(f)` | `fn(T) -> Option<U>` | `Option<U>` | 値があれば `f(値)`、なければ `None` |
| `o.filter(f)` | `fn(T) -> bool` | `Option<T>` | 値があって `f(値)` が真なら `o`、そうでなければ `None` |
| `o.ok_or(e)` | `E` | `Result<T, E>` | 値があれば `Ok(値)`、なければ `Err(e)`。`e` は、先に評価する |

- `f` は、関数の値の規則に従う（3.5。ラムダ式・`fn` の名前・関数の型の変数）。`f` を呼ぶのは、値があるときだけで、1 回。
- 型の誤りは、`type_mismatch`（`unwrap_or` と `or` の引数の型、`f` の型）。ほかのメソッドの名前は、`unknown_method`。

**`?`**：`e?` は、`e` が `Option<T>` のとき、`Some(v)` なら `v`（型は `T`）、`None` なら、囲んでいる `fn` から `None` を返す。`match e { Some(v) => v, None => return None }` と同じ意味で、`None` のとき、式の残りは評価しない。

- 使えるのは、**戻り値の型が `Option<U>`（`U` は何でもよい）の `fn` の本体**の中だけ。ラベルの中・ラムダ式の本体の中・`save var` などの初期値は、使えない（`question_outside_fn`）。囲んでいる `fn` の戻り値が `Option` でなければ、`question_return_type`（引数 `name` は `fn` の名前）。
- `e` が `Option` でなければ、`type_mismatch`。
- 結合は、呼び出し・フィールド・添字と同じ（`xs.find(f)?.name`、`m.get(k)?`）。
- ラベルの中では、`let` の `else`（3.3）か、`match` で受ける。

### Result と `?`

`Result<T, E>` は、成功の値 `Ok(x)`（型 `T`）か、失敗の値 `Err(e)`（型 `E`）を持つ。`T`・`E` は何の型でもよい（`str`・利用者の `enum` など）。

- **作り方**：`Ok(式)`・`Err(式)`。組み込み関数（3.8）と同じに、名前の直後に `(` を書く。もう一方の型は、`None` と同じに、位置の型（変数の型注釈・代入先・引数・戻り値・`==` の反対側など）から決まる。決まらなければ `cannot_infer_type`。`Ok`・`Err`・`Result` は予約語ではない（1.6）。
- **取り出し**：`match`・`if let`・`let … else` のパターン `Ok(p)`・`Err(p)`（3.6）。
- **メソッド**（式の中で使える）：

| メソッド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `r.is_ok()` / `r.is_err()` | なし | `bool` | 成功か／失敗か |
| `r.unwrap_or(d)` | `T` | `T` | 成功ならその値、失敗なら `d`。`d` は先に評価する |
| `r.map(f)` | `fn(T) -> U` | `Result<U, E>` | 成功なら `Ok(f(値))`、失敗ならそのまま |
| `r.map_err(f)` | `fn(E) -> F` | `Result<T, F>` | 失敗なら `Err(f(値))`、成功ならそのまま |
| `r.and_then(f)` | `fn(T) -> Result<U, E>` | `Result<U, E>` | 成功なら `f(値)`、失敗ならそのまま |
| `r.ok()` | なし | `Option<T>` | 成功なら `Some(値)`、失敗なら `None` |
| `r.err()` | なし | `Option<E>` | 失敗なら `Some(値)`、成功なら `None` |

- `f` は、関数の値の規則に従い（3.5）、呼ぶのは必要なときだけで 1 回。型の誤りは `type_mismatch`、ほかのメソッドの名前は `unknown_method`。
- **`?`**：`e?` は、`e` が `Result<T, E>` のとき、`Ok(v)` なら `v`（型は `T`）、`Err(x)` なら、囲んでいる `fn` から `Err(x)` を返す。使えるのは、戻り値の型が `Result<U, E>`（`E` は `e` と同じ型）の `fn` の本体の中だけ（場所の規則は `Option` の `?` と同じ。`question_outside_fn`）。`E` が違えば `type_mismatch`。`Option` に `?` を使えるのは戻り値が `Option` の `fn`、`Result` に使えるのは戻り値が `Result` の `fn` で、取り違えると `question_return_type`（`Option` と `Result` は、`?` で相互に変換しない。`ok()`・`ok_or(e)` で変える）。
- `${}` の文字列は `Ok(x)`・`Err(e)`。`==`・`!=` は、`T` と `E` が比べられるとき。`map` のキーには、`Option` と同じ規則で使える。
- セーブ・永続データに入れられる（`T`・`E` が入れられる型のとき。host/04-save/）。

### 式の if と match

式の位置（`let`・代入の右辺、`return`、引数、リテラルの要素、ラムダ式の本体、`${}` など）に、`if` と `match` を書ける。行頭の `if`・`match` は、文である（2.1 の③、3.3、3.6）。

```
let label = if hp <= 0 { "倒れた" } else { "元気" }
let speed = match dir {
    North | South => 1.0,
    Item(n, _) if n > 3 => {
        let base = to_float(n)
        base * 0.5
    }
    _ => 0.5,
}
```

- 式の `if` は、`else` が必須（`else if` を続けられる）。`else` がなければ `if_without_else`。`if let パターン = 式 { … } else { … }` も、式に書ける（パターンは 3.6）。
- 分岐の中身は、**値のブロック** `{ 文 … 式 }`：0 個以上の文のあとに、値になる式を 1 つ書く。文の区切りは、改行か `;`。最後が式でなければ、`value_block_without_value`。値のブロックの値は、最後の式の値。
- 値のブロックには、その場所に書ける文のうち、停止点にならない文を書ける。素の行・引用行・`choice`・停止型のコマンド・ラベルの `call`・`jump`・`end` は書けない（`not_allowed_in_value_block`。引数 `what` は、`not_allowed_in_fn` と同じ名前）。`fn`・ラムダ式の中では、その規則（3.5）も重ねてかかる。`return`・`break`・`continue`・`?` は、その場所で書けるなら書け、式の評価を抜ける。値のブロックの中の行は、2.1 の分類をしない（素の行にならない）。値のブロックの `let` は、そのブロックの中だけで使える。
- 式の `match` のアームは、`パターン [if 条件] => 式` か `パターン [if 条件] => { 値のブロック }`。アームの区切りは、改行か `,`。パターン・条件・網羅性は、文の `match` と同じ（3.6）。
- すべての分岐の値の型が、そろっていなければならない（`type_mismatch`）。`float` が求められる位置の整数リテラル（3.1）・空の `[]`・`None` の型は、式の置かれた位置と、ほかの分岐から決める。
- 条件・対象の式の中には、struct のリテラルをそのまま書けない（3.7。`( )` で囲む）。
- 値のブロックの `{` は、2.8 の括弧として数える。行をまたいで書けて、中の改行は文の区切りとして残る。
- **1 行の値のブロック**（`{` と `}` が同じ行）に書ける文は `let` だけ（`{ let n = 1; n + 1 }`）。ほかの文を書くときは、複数行にする。
- **複数行の値のブロック**は、`{` で行を終える（`if 条件 {`・`} else {`・`パターン => {`）。閉じの `}` は行頭に書き、そのあとに `else …`・`,`・式の続きを書ける。中の各行は、ブロックの中と同じく文として読み、最後の項目（最も外側の段で始まる最後の行）を、値の式として読む。最後の項目が `let` 以外の文（代入・`return` など）なら `value_block_without_value`。最後の項目の行は、`let …;` を前に置いてもよい（1 行の値のブロックと同じ）。
- 式の `match` を複数行で書くときは、`match 式 {` で行を終え、アームを 1 行ずつ（`,` で区切って 1 行に並べてもよい）書く。
- **ラムダ式の値のブロック**では、ラムダ式の引数と、捕捉した変数（3.5）に代入できない（`assign_in_lambda`。引数 `name`。メソッドの文・複合代入も同じ）。値のブロックの `let` で宣言した変数には代入できる。
- REPL の入力（host/07-repl/ の 7.5）でも、台本のファイルと同じに、複数行の値のブロックを書ける。

### 優先順位と結合

高いほうから。Rust の順序に合わせる（中置の呼び出しは、Kotlin と同じく、比べる演算子のすぐ上）。

| 順 | 演算子 | 結合 |
| --- | --- | --- |
| 1 | 呼び出し `f(x)`、メソッド形式の呼び出し `x.f()`、フィールド `.`、添字 `[ ]`、`?` | 左 |
| 2 | 単項 `-` `!` `+` | 右 |
| 3 | `*` `/` `%` | 左 |
| 4 | `+` `-` | 左 |
| 5 | `<<` `>>` | 左 |
| 6 | `&` | 左 |
| 7 | `^` | 左 |
| 8 | `\|` | 左 |
| 9 | 中置の呼び出し（`a dot b`） | 左 |
| 10 | `<` `<=` `>` `>=` | なし |
| 11 | `==` `!=` | なし |
| 12 | `&&` | 左 |
| 13 | `\|\|` | 左 |

- 「結合なし」の演算子は、並べて書けない（`a < b < c` はエラー）。
- ラムダ式の本体は、続くかぎりの式である（`|x| x + 1 > 2` の本体は `x + 1 > 2`）。式の途中に書くときは、`( )` で囲むか、呼び出しの引数に書く。
- 代入（`=` `+=` など）は、式ではなく文である（3.3）。
- `&&` と `||` は、左から評価し、結果が決まったら右を評価しない。
- 整数のオーバーフローと、0 での割り算（`/` `%`）は、実行時エラー。
- 浮動小数の演算の結果が `NaN` か `±∞` になるとき（0.0 での割り算を含む）は、実行時エラー。0.0 での割り算は 0 での割り算（`DivisionByZero`）、それ以外は `NonFiniteFloat`。結果の `-0.0` は `0.0` にする（単項の `-` の結果を含む）。
- `+` `-` `*` `/` と、単項の `-` は、`int` と `float`（と `fixed`。3.1）に使える。二項演算の両辺は、同じ型でなければならない。`%` は `int`（と `fixed`）だけに使える（`float` の `%` は持たない）。使えない型への演算は、エラー（`invalid_operation`。引数 `op`・`type`）。複合代入（`+=` など）も同じ（`str += "a"` はエラー）。
- 単項の `+` は、`int`・`float`・`fixed` には、その値をそのまま返す（`+x` は `x`。数のリテラルに付けた `+5` は、`5` と同じく 3.1 の規則で読む）。ほかの型は、演算子のトレイト `Pos`（3.10）を実装したものだけに使える（なければ `invalid_operation`。引数 `op` は `+`）。
- 利用者の型とホストが登録した型は、**演算子のトレイト**（`Add`・`Sub`・`Mul`・`Div`・`Rem`・`Neg`・`BitAnd`・`BitOr`・`BitXor`・`Shl`・`Shr`・`Not`・`Pos`。3.10）を実装すると、`+` `-` `*` `/` `%` `&` `|` `^` `<<` `>>` と単項の `-` `!` `+` を使える。両辺の型から、使う実装を静的に決める（両辺の型が違ってもよい。`v * 2.0`）。結果の型は、その実装の `Output`。組み込みの型どうしの演算は、上のとおりで、実装で変えられない。`a += b` は `a = a + b` と同じ意味で、結果の型が `a` の型と同じ実装だけが使える（違えば `type_mismatch`）。左の項、右の項の順に評価してから、実装のメソッドを呼ぶ。
- `${式}` に埋め込む値の文字列は、`int` は 10 進数、`bool` は `true` / `false`、`str` はそのまま、`float` は、元の値に戻る最短の 10 進表記（`0.30000000000000004`・`2.5`・`0.000001`）。指数表記は使わず、整数値には `.0` を付ける（`3.0`）。
- `int` どうしの `/` は、0 に向かって切り捨てる。`%` の結果は、被除数の符号に従う（`-7 / 2 = -3`、`-7 % 3 = -1`）。`a == (a / b) * b + a % b` が成り立つ。
- `<` `<=` `>` `>=` は、制約 `Ord` を満たす型（`int`・`float`・`fixed`・`str`・`bool` と、`impl Ord` した型。3.5）に使える。両辺は同じ型でなければならない（`type_mismatch`）。順序は並べ替えと同じ（3.5）：数は大きさ、`str` は文字コード（Unicode スカラ値）の辞書順、`bool` は `false < true`、`impl Ord` した型はその `cmp` の結果（`a < b` は `a.cmp(b) == Ordering::Less`。3.10）。ほかの型（`list`・`Option`・`impl Ord` のない `struct` など）は `invalid_operation`。
- `str` の `+` は持たない。文字列の連結は `${式}` で行う（`"a" + "b"` は `invalid_operation`）。
- **ビットの演算**：`&`（論理積）・`|`（論理和）・`^`（排他的論理和）は、`int` どうし（64 ビットの 2 の補数の各ビット）と、`bool` どうしに使える。`bool` の `&` `|` は、`&&` `||` と違い、両辺を必ず評価する（左、右の順）。単項の `!` は、`bool` では否定、`int` ではすべてのビットの反転（`!0` は `-1`）。
- **シフト**：`a << n`・`a >> n` は、`int` どうしに使える。`>>` は符号を保つ（算術シフト。`-8 >> 1` は `-4`）。`<<` で上の桁からあふれたビットは捨てる（`integer_overflow` にしない。`1 << 63` は最小値）。シフトの量 `n` が 0〜63 の外（負・64 以上）なら、実行時エラー（`invalid_shift`。引数 `amount` は渡された量）。量を 64 で折り返すには `wrapping_shl`・`wrapping_shr`、符号を考えない右シフトは `unsigned_shr`（3.2 の数のメソッド）。
- 使えない型へのビットの演算（`float`・`fixed` の `&`、`bool` の `<<`、`int` と `bool` の組など）は `invalid_operation`（引数 `op`・`type`）。両辺の型が違えば `type_mismatch`。
- 副作用のない問い合わせコマンドは、式の中で、`@` を付けずに呼べる（例：`sprite::shown("案内人")`）。`@` は、文として呼ぶときだけ付ける（2.2、3.3）。
