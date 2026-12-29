## 12.2 `char` のメソッド

`char` は、Rust の `char` と同じ名前のメソッド（`is_alphabetic`・`to_ascii_uppercase` など）を持つ。

```yomi
fn initial(name: str) -> char {
    let c = name.chars().next().unwrap_or('?')
    if c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c }
}
```

`char` は、次の組み込みのメソッドを持つ。名前と働きは Rust の `char` に合わせる。`use` は要らない。比べる演算子と `cmp`・`min`・`max`・`clamp` は、コードポイントの順（`clamp` の `lo > hi` は `invalid_clamp_range`）。

| メソッド | 戻り値 | 働き |
| --- | --- | --- |
| `c.is_alphabetic()` / `c.is_numeric()` / `c.is_alphanumeric()` | `bool` | Unicode の `Alphabetic`・数字（`Nd`・`Nl`・`No`）・そのどちらか |
| `c.is_whitespace()` / `c.is_uppercase()` / `c.is_lowercase()` / `c.is_control()` | `bool` | Unicode の `White_Space`・`Uppercase`・`Lowercase`・`Cc` |
| `c.is_ascii()` と `c.is_ascii_alphabetic()`・`is_ascii_digit`・`is_ascii_alphanumeric`・`is_ascii_whitespace`・`is_ascii_uppercase`・`is_ascii_lowercase`・`is_ascii_punctuation`・`is_ascii_hexdigit`・`is_ascii_graphic`・`is_ascii_control` | `bool` | ASCII の範囲の分類（Rust の同じ名前のメソッドと同じ） |
| `c.is_digit(radix: int)` | `bool` | `radix` 進の数字か |
| `c.to_digit(radix: int)` | `Option<int>` | `radix` 進の数字としての値。数字でなければ `None` |
| `c.to_ascii_uppercase()` / `c.to_ascii_lowercase()` | `char` | ASCII の英字だけを大文字・小文字にする |
| `c.to_uppercase()` / `c.to_lowercase()` | `Iter<char>` | Unicode の規則で大文字・小文字にした文字の列（`'ß'` の大文字は `'S'`・`'S'`）。`str` に集められる（[6.6](../06-expressions/06-ranges.md)） |
| `c.eq_ignore_ascii_case(d)` | `bool` | ASCII の英字の大文字・小文字を区別せずに等しいか |
| `c.len_utf8()` / `c.len_utf16()` | `int` | UTF-8 のバイト数（1〜4）・UTF-16 の単位の数（1〜2） |
| `c.min(d)` / `c.max(d)` / `c.clamp(lo, hi)` / `c.cmp(d)` | `char`・`Ordering` | 数の型と同じ（コードポイントの順） |

- `radix` が 2〜36 の外なら、実行時エラー（`invalid_radix`。引数 `radix`）。 <!-- rule: char-method.invalid-radix -->
- コードポイントは `to_int(c)`（[12.8](08-functions.md)）。`char::from_u32(n: int)`（`Option<char>`。スカラー値でなければ `None`）と `char::from_digit(n: int, radix: int)`（`Option<char>`。`n` が `radix` 進の 1 桁でなければ `None`。英字は小文字）で作る。定数 `char::MAX`（`'\u{10FFFF}'`）・`char::REPLACEMENT_CHARACTER`（`'\u{FFFD}'`）を持つ。Rust の `as` の変換（`c as u32`・`n as char`）は持たない（[12.8](08-functions.md) の変換の関数で書く）。 <!-- rule: char-method.code-point -->
- `${c}` は、その 1 文字。REPL とデバッガーの値の表示は、リテラルの形（`'a'`）。 <!-- rule: char-method.to-string -->

### 診断

この節の規則で出るコード（引数と詳しい意味は 13 章の一覧）。

| コード | 重大度 | 意味 |
| --- | --- | --- |
| [`invalid_clamp_range`](../13-diagnostics/08-runtime-codes.md) | エラー | `x.clamp(lo, hi)` の `lo` が `hi` より大きい |
| [`invalid_radix`](../13-diagnostics/08-runtime-codes.md) | エラー | `char` の `is_digit`・`to_digit`、`char::from_digit` に渡した基数が 2〜36 の外 |

### Rust との違い

- 名前と働きは Rust の `char` のメソッドと同じ。
