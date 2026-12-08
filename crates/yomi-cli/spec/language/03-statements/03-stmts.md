## 3.3 文

```ebnf
block        = "{" { statement } "}" ;
statement    = let_stmt | let_else_stmt | let_struct_stmt | let_tuple_stmt | assign_stmt | if_stmt | while_stmt | for_stmt
             | match_stmt | "break" | "continue" | return_stmt
             | call_stmt
             | jump_stmt | label_call_stmt | end_stmt | yield_stmt ;    (* 後ろの 4 つは 4 章 *)

call_stmt    = "@" call_target call_args [ block_arg ] [ stable_id ] ;   (* 戻り値は捨てる。2.2。block_arg は 3.11 *)
call_target  = identifier { "." identifier } ;

let_stmt     = "let" identifier [ ":" type ] "=" ( expression | call_stmt ) ;   (* call_stmt は戻り値を受ける。2.2a *)
method_stmt  = target "." ( "push" "(" expression ")"
                          | "insert" "(" expression "," expression ")"
                          | "clear" "(" ")" | "shuffle" "(" ")"
                          | "extend" "(" expression ")" | "retain" "(" expression ")"
                          | "truncate" "(" expression ")" | "swap" "(" expression "," expression ")"
                          | "pop" "(" ")" | "remove" "(" expression ")" ) ;   (* 値は捨てる *)
assign_stmt  = target assign_op expression
             | target "=" call_stmt ;                        (* 戻り値を受ける。`=` だけ。2.2a *)
target       = identifier { "." identifier | "." tuple_index | "[" expression "]" } ;
assign_op    = "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "&=" | "|=" | "^=" | "<<=" | ">>=" ;

let_else_stmt = "let" let_pattern "=" ( expression | call_stmt ) "else" block ;   (* 下の「let … else」 *)
let_pattern  = pattern ;   (* 3.6。名前だけ・`_`・リテラルだけのものを除く *)
let_tuple_stmt = "let" tuple_pat [ ":" type ] "=" ( expression | call_stmt ) ;   (* タプルの分解（3.1）。tuple_pat は 3.6 *)
let_struct_stmt = "let" [ type ] "{" field_bind { "," field_bind } [ "," ] "}" "=" ( expression | call_stmt ) ;   (* 下の「構造体の分解」 *)
field_bind   = field_name [ "as" identifier ] ;   (* 名前だけの形は、予約語を書けない *)
if_stmt      = "if" condition block [ "else" ( if_stmt | block ) ] ;   (* pattern は 3.6 *)
while_stmt   = "while" condition block ;
condition    = cond_term { "&&" cond_term } ;            (* 下の「条件の let」 *)
cond_term    = "let" pattern "=" scrutinee | expression ;
scrutinee    = expression ;                              (* 一番外に && と || を含まない式 *)
for_stmt     = "for" loop_vars "in" expression block
             | postfix "." "each" "{" loop_vars "=>" { statement } "}" ;   (* each。`for` の糖衣 *)
loop_vars    = loop_var [ "," loop_var ] ;
loop_var     = identifier | tuple_pat ;   (* タプルの分解（3.1） *)
return_stmt  = "return" [ expression ] ;
```

- 条件式は `bool` でなければならない（他の型からの暗黙の変換はしない）。
- **1 行の文のブロック**：`if`・`else`・`else if`・`while`・`for`・`each` の本体は、`{` と `}` を同じ行に書き、中に文を `;` で区切って書ける（`if pad.down(Left) { x -= 2 }`・`} else { x = 0; y = 0 }`・`for e in enemies { e.hp -= 1 }`）。書ける文は、選択肢の 1 行のブロック（5.5）と同じ：`let`・代入・更新のメソッドの文・コマンド・`call`・`jump`・`return`・`end`・`break`・`continue`（台本のファイルでは素の行・引用行も）。ブロックを持つ文（`if`・`while`・`for`・`match`・`choice` など）は書けない（`unexpected_token`）。`match` のアームの本体の 1 行のブロック（`パターン => { 文; 文 }`）も同じ規則。`fn` の本体・`label` の本体・ブロックを受け取るラベルのブロック（4.5a）は、1 行に書けない。`{ }`（空）も書ける。
  - `if`・`while`・`for`・`match` の頭（3.11 の「共通の規則」）では、行の中で閉じた `{ … }` は、そのすぐ後ろに `{`（`let … else` では `else`）が続くときだけブロック引数と読み、そうでなければ本体と読む（`if xs.any() { x => x > 0 } { n += 1 }` の 1 つ目はブロック引数、2 つ目は本体）。
  - 集めるブロック・値のブロック・関数のブロック（3.11、3.2）の中の、行頭が `if`・`match` で `{` で行が終わらない行は、今までどおり式と読む（文のブロックを書くときは、複数行にする）。
- `let` で宣言した変数は、同じブロックの中で使える。型注釈は省略でき、右辺から推論する。
- 変数は、宣言したあと、代入で更新できる。
- `for x in 式 { … }` は、`list<T>` の要素を、先頭から順に `x`（`T` 型）に入れて、本体を繰り返す。回すのは、ループを始めたときの**コピー**で、本体で元のリストを変えても、回数と要素は変わらない。`x` は本体の中のローカル変数で、本体の外からは見えない。式が `list` でなければ、`type_mismatch`。`map` は、変数 1 つでは回せない（`type_mismatch`）。`break`・`continue`・`return` は、`while` と同じ。ループの途中でもセーブ・ロードでき、続きから回る（host/04-save/ の 4.6）。
- ループの変数の位置（変数 1 つの `x`、2 つの `i, x` の `x`、`k, v` の `v`）には、タプルのパターン（3.6 の `tuple_pat`）を書ける。`for (a, b) in ps` は、要素 `(A, B)` を `a`・`b` に分けて回す（`for i, (a, b) in ps`・`for k, (a, b) in m` も同じ）。添字 `i`・キー `k` の位置には書けない（`unexpected_token`）。かっこなしの `for k, v in m` は、今までどおり `map` のキーと値の 2 変数で、タプルの分解ではない。
- `for i, x in 式 { … }` は、`list<T>` を、添字 `i`（`int`。0 から）と要素 `x`（`T`）で回す。`for k, v in 式 { … }` は、`map<K, V>` を、挿入順に、キー `k`（`K`）と値 `v`（`V`）で回す。どちらも、回すのはループを始めたときのコピーで、変数 1 つの `for` と同じ規則に従う（本体での変更は反復に影響しない、セーブ・ロードできる）。2 つの名前が同じなら、`duplicate_name`。`list`・`map` 以外なら、`type_mismatch`。
- ループの変数（`for` と `each`。変数 1 つでも 2 つでも）の名前 `_` は、**捨てる名前**で、値を受け取らない。何度書いてもよく（`for _, _ in m`）、本体からは参照できない（`unknown_name`）。キーだけを回すときは `for k, _ in m`、値だけなら `for _, v in m` と書く（`m.keys()` と違い、一覧を作らない）。
- `for i in range(a, b) { … }`（変数 1 つ）は、列を作らずに、`a` から `b - 1` までの整数を順に `i` に入れる。`a`・`b` は、ループを始める前に 1 度だけ、書いた順に評価する。列を作らないので、列の大きさの検査（`max_value_bytes`）は行わない（繰り返しの回数は、仕事の量の上限 `max_cost_per_run` で抑えられる）。
- `式.each { x => … }` は、`for x in 式 { … }` と同じ（`for` の糖衣）。`式.each { k, v => … }` は、`for k, v in 式 { … }` と同じ。`{ x =>` で行を終え、本体を次の行から書く。本体には、`for` の本体と同じく、素の行・引用行・`choice` などの停止点を書ける（ラムダ式ではないので、3.5 の制限を受けない）。`each` は、この位置でだけ意味を持つ語で、予約語ではない（1.6）。
- `while` は、条件を評価し、真のあいだ、本体を繰り返す。条件は、繰り返しのたびに評価する（最初から偽なら、本体は 1 度も実行しない）。本体の `let` は、1 回の繰り返しの中のローカル変数で、本体の外からは見えない。
- `break` は、一番内側のループを抜ける。`continue` は、一番内側のループの条件の評価（`for` では次の要素）へ戻る。`break` / `continue` は、`while` と `for` の中だけで使える。ループの外ではエラー（`outside_loop`。引数 `what`）。ループの中の `jump` は、ループを抜けて、別のラベルへ移る。
- 1 回の `run` の仕事の量（命令と、大きさに応じた加算）には、上限がある（`while` の繰り返しも数える。host/01-execution.md の 1.9）。終わらないループは、実行時エラー（`CostLimitExceeded`）で止まる。
- `return` は、`fn` と、ラベルの中で使える（3.5、4.5）。
- 代入文は、行頭が識別子 + 代入演算子の行になる（2.6）。左辺（`target`）は、変数・フィールド・添字を連ねた場所（`xs[1]`・`c.hp`・`p.members[0].hp`）。複合代入（`+=` など）も同じ。場所の型に合った演算だけができる。
- **map の更新**：`m[k] = v` は、キーが無ければ末尾に足し、あれば位置を変えずに値を替える。`m[k] += v` などの複合代入と、`m[k].f = v` のような入れ子の更新は、キーが無ければ実行時エラー（`KeyNotFound`）。`m.remove(k)` はキーを取り除き、取り除いた値を `Some(v)` で返す（無いキーは何もせず `None`）。`m.clear()` は空にする。`remove`・`clear` は、`list` の更新のメソッドと同じく、受け手を書き換えるメソッド（`&mut self`）である。
- **リストを更新するメソッド**：`push(x)`（末尾に足す）・`insert(i, x)`（`i` 番目に差し込み、元の `i` 番目以降を 1 つ後ろへずらす。`0 <= i <= len` で、`i == len` は `push` と同じ。範囲外は `IndexOutOfRange`）・`remove(i)`（`i` 番目を取り除き、後ろを詰め、取り除いた要素を返す。範囲外は `IndexOutOfRange`）・`clear()`（空にする）・`shuffle()`（要素を、コアの乱数で並べ替える。Fisher–Yates：後ろの位置 `i` から順に、`random(0, i)` の位置と入れ替える）・`extend(ys)`（`ys` の要素を順に末尾に足す。`ys` は同じ型の `list`）・`retain(f)`（`f: fn(T) -> bool` が真の要素だけを残す。要素を先頭から 1 回ずつ渡す）・`truncate(n)`（先頭の `n` 個だけを残す。`n` が長さ以上なら何もしない。負は `invalid_count`）・`swap(i, j)`（`i` 番目と `j` 番目を入れ替える。範囲外は `IndexOutOfRange`）・`pop()`（末尾を取り除き、`Some(要素)` を返す。空なら何もせず `None`）は、受け手を書き換える組み込みのメソッド（`&mut self`。3.5 の「書き換える引数」）である。文としては、行頭の `場所.メソッド(…)` の形（`@` は付けない）か、`@場所.メソッド(…)`（2.2）で書く。式の中でも使える（`let n = xs.pop()`・`f(xs.pop())`）。値を返さないもの（`push` など）を、値を受ける位置に書くと `call_without_value`。受け手は、代入できる場所（変数・フィールド・添字）でなければならない（`mut_ref_not_place`）。`insert` の引数は、`int` と要素の型（違うと `type_mismatch`）。差し込んだ・足したあとの値の大きさは、`push` と同じに検査する（`ValueTooLarge`、合計メモリの上限）。これらの名前以外の `識別子.名前(…)` で始まる行は、素の行のまま。
- **値を返す更新のメソッド**：`pop()`・`list` の `remove(i)`・`map` の `remove(k)` は、値を返す。文として書けば値を捨てる。式のどこにでも書ける（`let last = xs.pop()`・`let Some(t) = queue.pop() else { end }`・`total += costs.remove(0)`・`while let Some(t) = queue.pop() {`）。
- **`if let`**：`if let パターン = 式 { … } else { … }` は、`match 式 { パターン => { … }, _ => { … } }` と同じ（`else` は省ける。省けば、合わないときは何もしない）。パターンは 3.6 のものと同じ規則で、束縛した名前は、`if` 側のブロックの中だけで使える（`else` 側では使えない）。網羅性は求めない。`else if let …` も書ける。式が `Option` や `enum` などパターンと合う型でなければ、`type_mismatch`。
- **条件の let**：`if`・`else if`・式の `if`・`while` の条件は、`let パターン = 式` と `bool` の式を、`&&` でつないで書ける（`if let Some(x) = a && x > 0 && let Ok(y) = f(x) {`・`while let Some(t) = next_task() {`）。
  - 左から順に評価する。`let` は、値がパターンに合えば名前を束縛して次へ進み、合わなければ条件全体が偽になる（後ろは評価しない）。`bool` の式は、偽なら条件全体が偽（後ろは評価しない。ふつうの `&&` と同じ）。
  - `let` で束縛した名前は、その後ろの条件と、条件が真のときの本体（`if` 側のブロック・`while` の本体）で使える。`else` 側では使えない。名前の重なりは、`match` と同じ（`duplicate_name`）。
  - `let` の右辺は、一番外に `&&`・`||` を含まない式。含めるときは `( )` で囲む（`if let true = (a && b) {`）。`if let P = a && b` は、`let P = a` と `b` の 2 つの項と読む。
  - `let` を含む条件では、項を `||` でつなげない。`let` は、条件の一番外の `&&` の項としてだけ書ける（`( )` の中・`||` の項・式の途中は `invalid_let_condition`）。
  - `while` の条件は、繰り返しのたびに、先頭から評価し直す。束縛した名前は、1 回の繰り返しの中のローカル変数（`while` の本体の `let` と同じ）。
  - `let` の右辺と `bool` の項の型・パターンの規則は、`if let` と同じ。網羅性は求めない。
- **`let … else`**：`let Some(x) = 式 else { … }`・`let バリアント(a, b) = 式 else { … }` は、式の値がパターンに合えば、束縛した名前を、同じブロックの残りで使える（ふつうの `let` と同じ。ラベルの中ではラベルのローカル変数）。合わなければ、`else` のブロックを実行する。`else` のブロックは、**かならず抜けなければならない**：どの経路も、`return`・`jump`・`end`・`break`・`continue` のどれかで終わる（判定は `missing_return` と同じ。4.5）。抜けない経路があれば、`let_else_not_diverging`。パターンは 3.6 のもの（入れ子・構造体のパターン・`|` を含む）で、`Some(…)`・`バリアント(…)`・構造体のパターン（型名つきか `{` で始まるもの）と、それらの `|` だけを書ける。名前だけ・`_`・リテラルだけのパターンは、ふつうの `let` と区別できないので書けない（`match` か `if let` を使う）。型の注釈は書けない。右辺には、`let` と同じく、全体が `@` の呼び出しであるものも書ける（2.2a）。束縛した名前の重なりは、`match` と同じ（`duplicate_name`）。
- **構造体の分解**：`let { a, b as c } = 式` は、右辺の `struct` の値から、書いたフィールドを取り出して、変数にする（`a` は同じ名前の変数 `a` へ、`b as c` は変数 `c` へ）。書かないフィールドは受けない。`let 型 { … } = 式`（`let Ball { x } = b`・`let frame::Tick { dt } = …`）と型名を書くと、右辺の型と同じでなければならない（`type_mismatch`）。束縛した名前は、ふつうの `let` と同じ（同じブロックの残りで使える。REPL の最上位では REPL の変数）。構造体はいつも合うので、`else` は持たない。右辺には、`let` と同じく、全体が `@` の呼び出しであるものも書ける（2.2a。`let { dt, input } = @frame::next(shapes)`）。入れ子の分解と、合わない場合があるパターン（`{ hp: 0 }` など）は書けない（`refutable_pattern`。`let … else` か `match` を使う）。1 行に収める。右辺が `struct` でなければ `destructure_not_struct`（引数 `type`）、ないフィールドは `unknown_field`、同じフィールドを 2 回書くと `duplicate_field`、名前の重なりは `duplicate_name`。
- `let` で、コマンドの戻り値として `list`・`map`・`Option`・`Identity` を受けられる（2.2a）。
- `let` と `=` の右辺は、式のほかに、全体が `@` の呼び出し（`call_stmt`）であるものを書ける。コマンドの戻り値を受ける（2.2a）。式の途中の `@` は、`invalid_command_use`。
- 式だけの文は、`@` を付けた呼び出し（`call_stmt`）だけである。呼び出し以外の式（例：`1 + 2`）は、文として書けない。`{ }` の中でも同じ。
