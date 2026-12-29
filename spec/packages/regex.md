# パッケージ `regex`（yomi-std）

安定度：`stable`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

正規表現で、文字列を調べる・取り出す・置き換える・区切る。すべて、問い合わせ型コマンド。`use std::regex` のあと、`regex::is_match(s, "^[0-9]+$")` のように呼ぶ。

## 規則

- パターンの書き方は、Rust の `regex` クレートの構文（RE2 と同じ系統）。Unicode を扱い、`(?i)`（大文字・小文字を区別しない）などの旗を、パターンの中に書ける。後方参照と先読み・後読みは持たない。そのため、照合は文字列の長さに比例する時間で終わる（利用者や AI が書いたパターンでも、止まらなくなることがない）。 <!-- rule: pkg-regex.syntax -->
- パターンは 1024 バイトまで。コンパイルした大きさにも上限がある（1 MiB）。パターンが書き方の誤り・大きすぎるときは、実行時エラー（`regex.bad_pattern`。`reason` は `syntax`・`too_large`）。 <!-- rule: pkg-regex.limits -->
- 結果は、位置ではなく文字列で返す（書記素の位置への変換が要らないように）。 <!-- rule: pkg-regex.string-results -->
- 照合は、重ならない一致を前から順に探す（`regex` クレートの `find_iter` と同じ）。空の一致も一致に数える。 <!-- rule: pkg-regex.non-overlapping -->
- コストは、`charge_by_size` の印を持ち、引数と結果の大きさ（文字列のバイト数 ÷ 16 と、`list`・`map` の要素の数 ÷ 16）を、`run` の仕事の量に足す。 <!-- rule: pkg-regex.cost -->
- 状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。`RULES_VERSION` は 1。 <!-- rule: pkg-regex.stateless -->

## 関数

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `is_match(s: str, pattern: str)` | `bool` | どこかで一致するか |
| `find(s: str, pattern: str)` | `Option<str>` | 最初の一致の文字列 |
| `find_all(s: str, pattern: str)` | `list<str>` | すべての一致の文字列（前から順） |
| `captures(s: str, pattern: str)` | `Option<list<Option<str>>>` | 最初の一致の、グループごとの文字列。0 番目は一致の全体。一致に加わらなかったグループは `None` |
| `named(s: str, pattern: str)` | `Option<map<str, str>>` | 最初の一致の、名前つきグループ（`(?P<名前>…)`・`(?<名前>…)`）の文字列。一致に加わったものだけを、パターンに書いた順に入れる |
| `replace(s: str, pattern: str, to: str, limit: int = 0)` | `str` | 一致を前から `limit` 個（0 ならすべて）、`to` に置き換える。`to` の中の `$1`・`${名前}` は、そのグループの文字列（`$$` は `$`）。`limit` が負なら実行時エラー |
| `split(s: str, pattern: str)` | `list<str>` | 一致で区切る（`text::split` と同じく、`s` が空なら `[""]`、区切りが続くと空の要素ができる） |
| `escape(s: str)` | `str` | `s` をそのまま一致させるパターン（特別な文字の前に `\` を付ける） |

## 例

```yomi
use std::regex
use std::text

fn order_number(message: str) -> Option<int> {
    let groups = regex::captures(message, "注文番号[:：]\\s*([0-9]{6})")?
    let digits = groups[1]?
    return text::to_int(digits)
}
```

## エラーコード

コードの扱いは、math.md の「エラーコード」と同じ。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `regex.bad_pattern` | `command`, `reason` | パターンが書き方の誤り（`syntax`）か、大きすぎる（`too_large`。1024 バイトを超えるときも） |
| `regex.negative_limit` | `limit` | `replace` の `limit` が負 |
