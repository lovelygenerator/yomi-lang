## 12.3 `str` のメソッド

`str` は、Rust の `str` と同じ名前のメソッド（`len`・`trim`・`split`・`replace`・`parse` など）を持つ。長さと位置は UTF-8 のバイトで数える。

```yomi
fn tidy(line: str) -> str {
    let t = line.trim()
    if t.starts_with("#") {
        return ""
    }
    t.replace("  ", " ").to_uppercase()
}
```

`str` は、次の組み込みのメソッドを持つ。名前と働きは Rust の `str` に合わせる。長さと位置は、Rust と同じく UTF-8 のバイトで数え（`"あ".len()` は 3）、探す・比べるのは、コードポイントの並びとして行う（正規化しない）。見た目の文字（書記素クラスタ）で数えるときは、`s.graphemes().count()` か、`std::text` の `text::len`・`text::find`・`text::rfind`・`text::slice`（[packages/text.md](../../packages/text.md)）を使う。

| メソッド | 戻り値 | 働き |
| --- | --- | --- |
| `s.len()` | `int` | UTF-8 のバイト数 |
| `s.is_empty()` | `bool` | 空の文字列か |
| `s.contains(x)` / `s.starts_with(x)` / `s.ends_with(x)` | `bool` | `x` を含むか・`x` で始まるか・`x` で終わるか |
| `s.find(x)` | `Option<int>` | `x` が最初に現れる位置（先頭からのバイト数。文字の境目）。なければ `None`。`x` が空なら `Some(0)` |
| `s.trim()` / `s.trim_start()` / `s.trim_end()` | `str` | 両端・先頭・末尾の空白（Unicode の `White_Space`。全角スペースを含む）を除く |
| `s.split(sep)` | `list<str>` | `sep` で区切った一覧。`sep` が空なら実行時エラー（`empty_pattern`。引数 `method`） |
| `s.splitn(n, sep)` | `list<str>` | `sep` で、多くて `n` 個に区切る（最後の要素は残りの全体）。`n` が 0 なら `[]`。`n` が負なら `invalid_count`、`sep` が空なら `empty_pattern` |
| `s.split_whitespace()` | `list<str>` | 空白（`trim` と同じ空白）の続きで区切った一覧。空の要素は入れない（空白だけの文字列は `[]`） |
| `s.lines()` | `list<str>` | 行の一覧。`\n` か `\r\n` で区切る（区切りは含めない）。`s` が区切りで終われば、最後の空の行は入れない。空の文字列は `[]`（Rust の `lines` と同じ） |
| `s.strip_prefix(x)` / `s.strip_suffix(x)` | `Option<str>` | `x` で始まる・終わるなら、それを 1 回だけ除いた残りの `Some`。そうでなければ `None`（`x` が空なら `Some(s)`） |
| `s.parse()` | `Result<T, ()>` | `s` を `T` の値として読む。`T` は `int`・`float`・`fixed`・`bool` のどれかで、呼び出しの位置で求められる型（`let r: Result<int, ()> = s.parse()`、`?` を付けた呼び出しは [3.1](../03-items/01-functions.md) の規則）か、受け手のメソッド `unwrap_or`・`unwrap_or_else`・`unwrap_or_default`（結果が `T`）・`ok`（結果が `Option<T>`）の結果の型（`let n: int = s.parse().unwrap_or(0)`）から決める。決まらない・ほかの型なら `cannot_infer_type`。`int` は先頭に `+`・`-` を 1 つまでと ASCII の数字（`int` の範囲の外は `Err`）、`float` は `text::to_float` と同じ書き方、`fixed` は 10 進（最も近い値に丸める）、`bool` は `true`・`false` だけ。読めなければ `Err(())` |
| `s.rfind(x)` | `Option<int>` | `x` が最後に現れる位置（`find` と同じバイトの位置）。なければ `None`。`x` が空なら `Some(s.len())` |
| `s.find(f)` / `s.rfind(f)` | `Option<int>` | `f` が `true` を返す最初・最後の `char` の位置（バイト）。`f` は `char` を受け取って `bool` を返す関数（ラムダ式か、関数の値の変数。`s.find(\|c\| c.is_ascii_digit())`。Rust と同じ） |
| `s.get(r)` | `Option<str>` | 範囲 `r`（`a..b`・`a..=b`・`a..`・`..b`・`..`）の部分の `Some`。範囲が外れる・端が文字の境目でないときは `None`（切り出し `s[r]` のエラーの代わり。Rust と同じ） |
| `s.split_at(i)` | `(str, str)` | バイトの位置 `i` の前と後ろ。`i` が `0..=s.len()` の外か、文字の境目でなければ `str_index`（Rust と同じ） |
| `s.char_indices()` | `Iter<(int, char)>` | 文字（`char`）と、その位置（バイト）の組を 1 つずつ返す反復子（[12.7](07-iter.md)。Rust と同じ） |
| `s.is_char_boundary(i)` | `bool` | バイトの位置 `i` が文字（`char`）の境目か。`0` と `s.len()` は境目。負・`s.len()` より大きければ `false`（Rust と同じ） |
| `s.replace(from, to)` | `str` | `from` をすべて `to` にする。`from` が空なら `empty_pattern` |
| `s.repeat(n)` | `str` | `n` 回繰り返す。`n` が負なら `invalid_count` |
| `s.to_ascii_uppercase()` / `s.to_ascii_lowercase()` | `str` | ASCII の英字だけを大文字・小文字にする |
| `s.to_uppercase()` / `s.to_lowercase()` | `str` | 文字を Unicode の規則で大文字・小文字にする（Rust の `str::to_uppercase` と同じ。`"ß"` は `"SS"` のように、1 文字が複数になることがある）。結果が値の大きさの上限を超えるなら `value_too_large` |
| `s.chars()` | `Iter<char>` | 文字（Unicode のスカラー値、`char`）を 1 つずつ返す反復子（[12.7](07-iter.md)。Rust の `chars` と同じ） |
| `s.graphemes()` | `Iter<str>` | 見た目の文字（書記素クラスタ。`"👍🏽"` は 1 つ）を 1 つずつ返す反復子（[12.7](07-iter.md)。数え方は `text::len` と同じ） |
| `s.push_str(x)` | なし | `x` を末尾に足す（受け手を書き換える。下） |
| `s.push(c)` | なし | 文字 `c`（`char`）を末尾に足す（受け手を書き換える。`push_str` と同じ規則） |
| `s.cmp(t)` | `Ordering` | 文字コード（Unicode のスカラー値）の順に比べる（`<` と同じ順。[3.6](../03-items/06-traits.md)） |

- `find`・`rfind` の引数が、ラムダ式か関数の型の変数なら、文字を選ぶ関数として読む（上の表）。そのほかの式は、文字列・`char` の探す値として読む。 <!-- rule: str.find-predicate -->
- `get` の引数に書く範囲は、端を省いた形（`a..`・`..b`・`..`）も書ける（切り出しの添字と同じ）。 <!-- rule: str.get-open-range -->
- 探す・区切る・比べるメソッド（`contains`・`starts_with`・`ends_with`・`find`・`rfind`・`split`・`splitn`・`strip_prefix`・`strip_suffix`・`replace` の `from`）の引数には、`str` のほか `char` も渡せる（`s.split(',')`。その 1 文字の文字列と同じ）。 <!-- rule: str.pattern-args -->
- **切り出し**：`s[a..b]`・`s[a..=b]`・`s[a..]`・`s[..b]`・`s[..]` は、バイトの位置 `a` から `b` の手前（`..=` は `b` まで）の部分の `str`（Rust と同じ。範囲の書き方はリストの切り出しと同じ。[6.6](../06-expressions/06-ranges.md)）。両端が `0 <= a <= b <= s.len()` にあり、文字の境目（`s.is_char_boundary`）でなければ、実行時エラー（`str_index`。引数 `index` は外れた端、`len` は `s.len()`）。`s[i]`（1 つの添字）は持たない（Rust と同じ。`invalid_operation`。1 文字は `s.chars()` で取る）。`find` の結果で切るのが基本の形（`let Some(i) = s.find("=") else { … }` のあと `s[..i]`・`s[i + 1..]`）。 <!-- rule: str.slice -->
- 結果が値の大きさの上限（[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）を超える `replace`・`repeat` は、作る前に `value_too_large` にする。 <!-- rule: str.size-limit -->
- `push_str` は、受け手を書き換える組み込みのメソッド（`&mut self`。[3.1](../03-items/01-functions.md) の「書き換える引数」）で、受け手は代入できる場所（変数・フィールド・添字。場所でなければ `mut_ref_not_place`）。`x` は `str`（違えば `type_mismatch`。数などは `"${n}"` で渡す）。文の書き方は、`list` を更新するメソッドと同じ（[5.3](../05-statements/03-assign.md)）。値を返さないので、値を受ける位置に書くと `call_without_value`。受け手の文字列をほかの値と共有していなければ、写さずに末尾へ足す。共有していれば写してから足す（ほかの値は変わらない）。足したあとの大きさが値の大きさの上限を超えるなら、足す前に `value_too_large`。仕事の量は、足した部分の大きさに応じて加える（[host の 1.9](../../host/01-execution/09-limits.md#19-実行の上限)）。ループで文字列を組み立てるときは、`s = "${s}${x}"`（毎回全体を写す）でなく、`s.push_str(x)` か、`list<str>` に `push` して `join` する。 <!-- rule: str.push-str -->
- ほかの型のメソッドと同じく、組み込みのメソッドは、同じ名前の `fn`（メソッド形式の呼び出し）より先に選ぶ。 <!-- rule: str.shadowed-by-fn -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`call_without_value`](../13-diagnostics/05-codes.md) | 警告 | 戻り値のないラベル・`fn`・メソッド・コマンドの値を受け取っている（受けた値は `()`） |
| [`cannot_infer_type`](../13-diagnostics/06-codes-types-exprs.md) | エラー | 空の `[]`・`None`・ラムダ式の引数・`fn` の型引数の型が決まらない |
| [`empty_pattern`](../13-diagnostics/08-runtime-codes.md) | エラー | `str` の `split`・`splitn`・`replace` に空の文字列を渡した |
| [`invalid_count`](../13-diagnostics/08-runtime-codes.md) | エラー | メソッドに、使えない数を渡した |
| [`invalid_operation`](../13-diagnostics/06-codes-types-exprs.md) | エラー | この型には使えない演算 |
| [`mut_ref_not_place`](../13-diagnostics/06-codes-types-exprs.md) | エラー | `&mut` のあとや、書き換える受け手（`&mut self`）の位置に、場所（変数・フィールド・添字・タプルの要素）でない式を書いた（`name` は呼び出し先） |
| [`str_index`](../13-diagnostics/08-runtime-codes.md) | エラー | `str` の切り出し（`s[a..b]`）の端が、範囲の外か文字の途中 |
| [`type_mismatch`](../13-diagnostics/07-codes-modules.md) | エラー | 型が合わない |
| [`value_too_large`](../13-diagnostics/08-runtime-codes.md) | エラー | 値（文字列・`list`・`struct` など）が大きさの上限を超えた |

### Rust との違い

- `len` はバイト数で、`s[i]` の添字はない（Rust と同じ）。`parse` は `Result<T, ()>` を返す（エラーの型がない）。
- `push_str` は受け手の場所を書き換える（`&mut` の借用はない）。
