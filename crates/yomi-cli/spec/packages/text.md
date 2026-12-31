# パッケージ `text`（yomi-std）

安定度：`stable`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

文字列の操作。`fill` のほかは、問い合わせ型コマンド（`fill` は、パッケージのソースの `fn`。下の「コスト」）。`use std::text` のあと、`text::len(s)` のように呼ぶ。パッケージ名は、`str`（型名で予約語）を避けて `text` とする。状態スライス・永続スライスは、持たない。よく使う操作（長さ・含むか・区切る・置き換えるなど）は、`str` の組み込みのメソッド（[language の 6.1](../language/06-expressions/01-overview.md)）で書く（同じ働きの関数は非推奨。下の「関数」）。ただし、`str` のメソッドの長さと位置は Rust と同じくバイトで数えるので、見た目の文字（書記素クラスタ）で数える `len`・`find`・`rfind`・`slice` は非推奨にしない。

## 例

```
use std::text

label start {
  ${text::pad_left("7", 3, "0")}
  ${text::slice("あいうえお", 1, 3)}
  ${text::format_int(1234567)}
  ${text::to_int("42")}
}
```

表示は、順に `007`・`いう`・`1,234,567`・`Some(42)`。

`use std::text` のあとは、第 1 引数を前に出した、メソッドの形でも呼べる（[language の 6.1](../language/06-expressions/01-overview.md)）。次の 2 つは同じ意味になる。

```
use std::text

label start {
  let name = "ゆみ"
  ${text::pad_left(name, 4, "・")}
  ${name.pad_left(4, "・")}
}
```

表示は、どちらも `・・ゆみ`。

## 規則

- **定数式**：`text::repeat`（旧い名前）を除く関数は、定数の問い合わせ型（[host の 2.4](../host/02-registry.md#24-登録の書き方)）で、`const` の右辺などの定数式と `const fn` の本体でも呼べる（[language の 3.2](../language/03-items/02-constants.md)）。 <!-- rule: pkg-text.const-expr -->

### 「文字」の数え方

1 文字は、**書記素クラスタ**（見た目の 1 文字。異体字・結合文字・ZWJ の絵文字・国旗を、1 文字とする）。

外部の依存を足さないため、数え方は、Unicode の書記素クラスタの規則（UAX #29）の**近似**を、`yomi-std` の中に持つ。1 文字に数えるのは、次のもの。

- `CR LF`（単独の `CR`・`LF`・制御文字は、1 文字ずつ） <!-- rule: pkg-text.grapheme.crlf -->
- 基底の文字と、それに続く結合文字（U+0300 台・U+1AB0 台・U+1DC0 台・U+20D0 台・U+FE20 台・かなの結合用の濁点 U+3099・半濁点 U+309A）・異体字セレクタ（U+FE00〜FE0F・U+E0100〜E01EF）・肌の色の修飾（U+1F3FB〜1F3FF）・タグ文字（U+E0020〜E007F）・ZWNJ（U+200C） <!-- rule: pkg-text.grapheme.combining -->
- ZWJ（U+200D）は、前の文字にくっつく（前の文字が絵文字かは見ない）。ZWJ の次が、絵文字の範囲の文字のときは、その文字も同じ 1 文字に数える（範囲は、U+00A9・U+00AE・U+203C・U+2049・U+2190〜2BFF・U+3030・U+303D・U+1F000〜1FAFF） <!-- rule: pkg-text.grapheme.zwj -->
- 国旗（地域指標の記号 U+1F1E6〜1F1FF の 2 つ。3 つ目からは、次の旗） <!-- rule: pkg-text.grapheme.flags -->

近似なので、次は、本物の規則どおりには数えない（本物より多く数えることが多い）。

- **持たないもの**：インド系の文字・タイ文字・アラビア文字・ヘブライ文字などの、上の範囲にない結合記号
- **持たないもの**：初声・中声・終声の字母（ハングルの U+1100 台）の並び（現代の合成済みの音節は、1 文字）
- ZWJ の次が、絵文字の範囲の外の記号のとき（その記号は別の 1 文字になり、つながりとは見ない）。前の文字が絵文字でなくても、ZWJ の次が範囲の中の文字なら、つなげて数える <!-- rule: pkg-text.grapheme.not-covered.zwj-symbol -->

数え方の版は、`yomi_std::text::GRAPHEME_RULES_VERSION`（今は 1）で表す。数え方を直すときは、この値を上げる。セーブの形式の版数（`Package::VERSION` など）とは関係しない。`text` の `RULES_VERSION`（[host の 3.1](../host/03-packages.md#31-パッケージ)。今は 2）は、数え方を含む `text` 全体の結果の規則の版で、数え方の版とは別に持つ。数え方を直したときと、ほかの規則（`trim` の空白・`upper`・`lower` の対象・`find` の位置の決め方など）を直したときに上げ、セーブに記録される。版が違うセーブを読むと、`LoadReport::changed_rules` に `text` が出る。

## 関数

文字列の連結は `${…}` で行う（`+` は持たない）。位置・幅・数は、すべて書記素クラスタの単位。

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `len(s: str)` | `int` | 書記素クラスタの数 |
| `to_int(s: str)` | `Option<int>` | 文字列を整数として読む。先頭に `+`・`-` を 1 つまで、あとは ASCII の数字が 1 つ以上。空白・桁の区切り・全角の数字・`int` の範囲の外は、`None` |
| `to_float(s: str)` | `Option<float>` | 文字列を小数として読む。先頭に `+`・`-` を 1 つまで、10 進の数字と小数点（`1.5`・`.5`・`2.`）と指数（`1e3`・`2.5E-2`）。`inf`・`NaN` などの名前、有限でない結果（`1e400`）、空白は `None`。`-0.0` は `0.0` |
| `contains(s: str, part: str)` | `bool` | `part` を含むか。`part` が空なら `true` |
| `starts_with(s: str, prefix: str)` | `bool` | `prefix` で始まるか。`prefix` が空なら `true` |
| `ends_with(s: str, suffix: str)` | `bool` | `suffix` で終わるか。`suffix` が空なら `true` |
| `trim(s: str)` | `str` | 前後の空白（Unicode の `White_Space`。全角スペースを含む）を取り除く |
| `replace(s: str, from: str, to: str)` | `str` | `from` の、重ならない一致を、前から順にすべて `to` に置き換える |
| `split(s: str, sep: str)` | `list<str>` | `sep` で区切る。`s` が空なら `[""]`。区切りが続くと、空の文字列の要素ができる |
| `join(parts: list<str>, sep: str = "")` | `str` | `parts` を `sep` でつなぐ。`parts` が空なら `""` |
| `slice(s: str, start: int, to: int)` | `str` | 書記素の位置 `start` から `to` の手前まで |
| `find(s: str, part: str)` | `Option<int>` | `part` が最初に現れる書記素の位置。なければ `None`。`part` が空なら `Some(0)` |
| `rfind(s: str, part: str)` | `Option<int>` | `part` が最後に現れる書記素の位置。なければ `None`。`part` が空なら `Some(len(s))` |
| `repeat(s: str, n: int)` | `str` | `s` を `n` 回くり返す |
| `pad_left(s: str, width: int, fill: str = " ")` | `str` | 書記素 `width` 個になるまで、左に `fill` をくり返す |
| `pad_right(s: str, width: int, fill: str = " ")` | `str` | 同じく、右に |
| `upper(s: str)` | `str` | ASCII の英字（`a`〜`z`）だけを大文字にする |
| `lower(s: str)` | `str` | ASCII の英字（`A`〜`Z`）だけを小文字にする |
| `format_int(n: int, sep: str = ",", group: int = 3)` | `str` | 整数を 10 進で書き、整数部を右から `group` 桁ごとに `sep` で区切る（`format_int(-1234567)` は `"-1,234,567"`）。`group` が 1 未満なら実行時エラー |
| `format_float(x: float, digits: int, sep: str = "")` | `str` | 小数を、小数点以下 `digits` 桁に四捨五入して書く（下の「数値の書式」）。`sep` が空でなければ、整数部を右から 3 桁ごとに区切る。`digits` が 0〜20 の外なら実行時エラー |
| `format_fixed(x: fixed, digits: int, sep: str = "")` | `str` | `fixed` を、`format_float` と同じ規則で書く。`digits` が 0〜16 の外なら実行時エラー |
| `width(s: str)` | `int` | 表示幅（下の「表示幅と折り返し」）。全角の文字は 2、半角の文字は 1 |
| `wrap(s: str, width: int)` | `list<str>` | 表示幅 `width` で折り返した行の一覧（禁則処理つき。下の「表示幅と折り返し」）。`width` が 1 未満なら実行時エラー |
| `truncate(s: str, width: int, ellipsis: str = "…")` | `str` | 表示幅が `width` を超えるなら、`ellipsis` を足して `width` に収まるところまで切る。収まるならそのまま |
| `to_katakana(s: str)` | `str` | ひらがなをカタカナにする（下の「かなと全角・半角」） |
| `to_hiragana(s: str)` | `str` | カタカナをひらがなにする |
| `to_halfwidth(s: str)` | `str` | 全角の英数字・記号・空白（U+FF01〜FF5E・U+3000）を、ASCII の文字にする |
| `to_fullwidth(s: str)` | `str` | ASCII の英数字・記号・空白（U+0021〜007E・U+0020）を、全角の形にする |
| `fill<T>(template: str, values: map<str, T>)` | `str` | `template` の `{名前}` を `values` の値で置き換える。値はどの型でもよく、`${}` と同じ文字になる（下の「テンプレート」） |

- `= 値` は、引数の既定値。省いた引数は、既定値になる。名前つきで渡せる（`text::pad_left(s, 3, fill: "0")`。[language の 3.1](../language/03-items/01-functions.md)）。 <!-- rule: pkg-text.defaults -->
- **非推奨**：`contains`・`starts_with`・`ends_with`・`trim`・`replace`・`split`・`join`・`repeat`・`upper`・`lower` は、`str`・`list` の組み込みのメソッドと同じ働きなので非推奨。呼ぶと警告 `deprecated_command_name`（引数 `name` はこの関数、`new` は代わりの書き方）を出す。代わりは、順に `s.contains(part)`・`s.starts_with(prefix)`・`s.ends_with(suffix)`・`s.trim()`・`s.replace(from, to)`・`s.split(sep)`・`parts.join(sep)`・`s.repeat(n)`・`s.to_ascii_uppercase()`・`s.to_ascii_lowercase()`（[language の 6.1](../language/06-expressions/01-overview.md)）。働きは変わらない。 <!-- rule: pkg-text.deprecated -->

`contains`・`starts_with`・`ends_with`・`replace`・`split`・`find`・`rfind` は、コードポイントの列として比べる（正規化はしない）。書記素クラスタの途中から始まる一致も、一致とする。`replace` と `split` は、一致の位置でそのまま切るので、結合文字の手前に一致があれば、結合文字は後ろの部分に残る。

`trim` は、Rust の `str::trim` と同じ（Unicode の `White_Space`。U+3000 の全角スペース・U+00A0 は取り除き、U+200B のゼロ幅スペースは取り除かない）。

`upper`・`lower` は、ASCII の英字だけを変え、ほかの文字（全角の英字・`é`・`ß` など）はそのままにする。ロケールにも、Unicode の大文字小文字の規則にも依存しない。

### 数値の書式

- `format_float`・`format_fixed` は、値の**正確な** 10 進の値を、小数点以下 `digits` 桁に四捨五入する（ちょうど半分は 0 から遠いほうへ。`float` の `round` メソッドと同じ。[language の 6.1](../language/06-expressions/01-overview.md)）。`format_float(2.675, 2)` は、`2.675` の `float` の正確な値が `2.67499999…` なので `"2.67"`。結果は環境によらず同じ。 <!-- rule: pkg-text.format-number.exact -->
- 指数の形は使わない（`format_float(1e20, 0)` は `"100000000000000000000"`）。`digits` が 0 なら小数点を書かない。 <!-- rule: pkg-text.format-number.no-exponent -->
- 丸めた結果が 0 なら、`-` を付けない（`format_float(-0.001, 2)` は `"0.00"`）。 <!-- rule: pkg-text.format-number.negative-zero -->
- 区切り `sep` は、整数部にだけ入れる（`format_float(1234.5, 1, ",")` は `"1,234.5"`）。`sep` は任意の文字列（空でもよい）。 <!-- rule: pkg-text.format-number.separator -->

### 表示幅と折り返し

等幅の文字で組む画面（文字の窓・端末）で、行の幅を数えるための関数。幅は、Unicode の East Asian Width（UAX #11）で決める。

- **書記素クラスタの幅**：クラスタの中に、幅 2 の文字（East Asian Width が W・F）があれば 2。国旗（地域指標の記号 2 つ）と、見える文字のあとに絵文字の表示を選ぶ異体字セレクタ U+FE0F があるクラスタ（`❤️`・`1️⃣` など）も 2（多くの端末が 2 桁で表示するので、それに合わせる）。地域指標の記号 1 つだけのクラスタは 1。すべての文字が幅 0（結合文字など）か制御文字（`\n`・`\t` を含む）なら 0。ほかは 1。あいまいな幅の文字（A。`…`・`○` など）は 1。`width(s)` は、クラスタの幅の合計。幅の表は Unicode の版とともに変わることがあり、変わったときは `text` の `RULES_VERSION` を上げる。 <!-- rule: pkg-text.width.cluster -->
- **`wrap`**：
  - `s` を、`s.lines()` と同じ規則で段落に分け（`\n`・`\r\n`。末尾の改行は空の段落を作らない。空の文字列は `[]`）、段落ごとに折り返した行を順に並べる。空の段落は `""` の 1 行。 <!-- rule: pkg-text.wrap.paragraphs -->
  - 行を分けてよいのは、書記素クラスタの間のうち、後ろのクラスタが空白（`trim` と同じ空白）でなく、前のクラスタが空白か、前か後ろのクラスタの幅が 2 で、かつ禁則に当たらないところだけ。空白の前では分けない。 <!-- rule: pkg-text.wrap.break-points -->
  - **禁則**：行頭に置かない文字（下の表の「行頭禁則」）の前と、行末に置かない文字（「行末禁則」）の後ろでは、行を分けない。分けられない並びは前の文字といっしょに次の行へ送る（追い出し）。行の幅を超えて書くこと（ぶら下げ）はしない。 <!-- rule: pkg-text.wrap.kinsoku -->
  - 分けてよいところで切った並びを、前から順に、行に入るだけ詰める（行の幅は、行末の空白を除いて数える）。行末の空白は、行に入れない。段落の先頭の空白（字下げ）は残す。 <!-- rule: pkg-text.wrap.fill -->
  - 1 つの並びだけで `width` を超えるときは、クラスタの間で切る（このときは禁則を守らない）。幅が `width` より大きい 1 つのクラスタ（`width` が 1 のときの全角の文字）は、それだけで 1 行にする。 <!-- rule: pkg-text.wrap.too-long -->
- **`truncate`**：`width(s) <= width` なら `s`。そうでなければ、`width(ellipsis)` を引いた幅に収まる、最も長い先頭のクラスタの並びに `ellipsis` を足す。`width` が負なら実行時エラー。はみ出すのに `width(ellipsis) > width` なら実行時エラー。 <!-- rule: pkg-text.truncate -->

| 種類 | 文字 |
| --- | --- |
| 行頭禁則 | `、。，．,.・：；:;？！?!‼⁇⁈⁉ー‐゠–〜～…‥」』）】〕］｝〉》〙〗〟’”)]}｠»ゝゞヽヾ々〻ぁぃぅぇぉっゃゅょゎゕゖァィゥェォッャュョヮヵヶㇰㇱㇲㇳㇴㇵㇶㇷㇸㇹㇺㇻㇼㇽㇾㇿ｡｣､･ｧｨｩｪｫｬｭｮｯｰ` |
| 行末禁則 | `「『（【〔［｛〈《〘〖〝‘“([{｟«｢` |

### かなと全角・半角

- `to_katakana` は、ひらがな（U+3041〜3096）と、ゝ・ゞ（U+309D・309E）を、同じ音のカタカナ（コードポイントに 0x60 を足したもの）にする。`to_hiragana` はその逆で、カタカナ（U+30A1〜30F6）と、ヽ・ヾ（U+30FD・30FE）をひらがなにする。ヷ〜ヺ・長音記号（ー）・半角カタカナ・ほかの文字は変えない。 <!-- rule: pkg-text.convert.katakana -->
- `to_halfwidth` は、全角の形（U+FF01〜FF5E）を ASCII（U+0021〜007E）に、全角スペース（U+3000）を半角スペース（U+0020）にする。`to_fullwidth` はその逆。かな・漢字・半角カタカナ・ほかの文字は変えない（半角カタカナと全角カタカナの変換はしない）。 <!-- rule: pkg-text.convert.halfwidth -->
- どれも、書記素クラスタではなくコードポイントごとに変える（結合文字はそのまま残る）。 <!-- rule: pkg-text.convert.code-points -->

### テンプレート

`fill(template, values)` は、`template` を前から読み、次のように置き換えた文字列を返す（Rust の `format!` の書き方のうち、名前の置き換えだけ）。

- `{名前}` は、`values` のキー `名前` の値を、`${}` と同じ文字にしたもの（`str` はそのまま。`Display` を実装した型は、その `fmt` の結果。[language の 3.6](../language/03-items/06-traits.md)）。名前は、`{` と `}` の間の文字列そのまま（前後の空白も名前に含む）。 <!-- rule: pkg-text.template.placeholder -->
- `{{` は `{`、`}}` は `}`。 <!-- rule: pkg-text.template.braces -->
- `values` に無い名前は実行時エラー（`text.unknown_placeholder`）。空の `{}`、閉じていない `{`、対になっていない `}` は実行時エラー（`text.bad_template`。`position` は、その `{`・`}` の書記素の位置）。 <!-- rule: pkg-text.template.unknown -->
- 置き換えた値の中の `{`・`}` は、そのまま残す（もう一度読まない）。使わなかったキーがあってもよい。 <!-- rule: pkg-text.template.no-rescan -->

### 書記素の位置

`slice` の `start`・`to` と、`find`・`rfind` の戻り値は、書記素クラスタの位置（先頭が 0。`len` と同じ数え方）。

- `slice` は、`0 <= start <= to <= len(s)` でなければならない。書記素クラスタの境目でだけ切る。`start == to` なら `""`。 <!-- rule: pkg-text.slice -->
- `find` が返すのは、最初の一致を含む書記素クラスタの位置（`rfind` は、最後の一致を含むクラスタの位置）。一致がクラスタの途中から始まるとき（たとえば、`e` に結合文字がついた 1 文字の、`e` の部分）は、そのクラスタの位置を返す。 <!-- rule: pkg-text.find -->

### 実行時エラー

次の場合は、実行時エラー（コードは、末尾の「エラーコード」）。

| 関数 | 条件 |
| --- | --- |
| `replace` | `from` が空 |
| `split` | `sep` が空 |
| `slice` | `start`・`to` が、上の範囲にない |
| `repeat` | `n` が負 |
| `pad_left`・`pad_right` | `width` が負。`fill` が書記素 1 つでない（空・2 つ以上） |
| `wrap` | `width` が 1 未満 |
| `truncate` | `width` が負。はみ出すのに、`ellipsis` の幅が `width` より大きい |
| `fill` | 無い名前・形の誤り（上の「テンプレート」） |
| `replace`・`join`・`repeat`・`pad_left`・`pad_right`・`to_fullwidth`・`fill` | 結果が大きすぎる |

結果の大きさの上限は、16 MiB（UTF-8 のバイト数。コアの `max_value_bytes` の既定と同じ）。`replace`・`join`・`repeat`・`pad_*` は、結果を作る前に大きさを見積もって断るので、巨大な `n`・`width` でも、メモリを使い切らない。`repeat` は、`s` が空なら、`n` がどれだけ大きくても `""`。`pad_*` は、`width` が `len(s)` 以下なら、`s` をそのまま返す（`fill` の検査は、先に行う）。

## コスト

すべての関数（`len`・`to_int`・`to_float`・`contains`・`starts_with`・`ends_with`・`trim`・`replace`・`split`・`join`・`slice`・`find`・`rfind`・`repeat`・`pad_left`・`pad_right`・`upper`・`lower`・`format_int`・`format_float`・`format_fixed`・`width`・`wrap`・`truncate`・`to_katakana`・`to_hiragana`・`to_halfwidth`・`to_fullwidth`）は、`charge_by_size` の印を持ち、引数と結果の大きさに応じたコスト（文字列のバイト数 ÷ 16 と、`list` の要素の数 ÷ 16 の合計）を、`run` の仕事の量に足す（[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限)、[host の 2.4](../host/02-registry.md#24-登録の書き方)）。`fill` は、パッケージのソース（[host の 3.1a](../host/03-packages.md#31a-パッケージのソース)）の `fn` で、値を `${}` で文字にしたあと、同じ印を持つ内部のコマンドで置き換える。コストは、その `fn` の命令と、内部のコマンドの大きさの分。

## ホスト（Rust）

`yomi-std` の `text` モジュールは、上と同じ数え方を、Rust の関数としても公開する。ホストが、台本の `len`・`slice`・`find` の位置を、表示の位置やバイト位置に直すときに使う。

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `grapheme_count(s: &str)` | `usize` | 書記素クラスタの数（`len` と同じ値） |
| `grapheme_offsets(s: &str)` | `Vec<usize>` | 各クラスタの先頭のバイト位置と、最後に `s.len()`。長さは「数 + 1」。`[i]` が台本の位置 `i` に当たる（空の文字列では `[0]`） |
| `graphemes(s: &str)` | `impl Iterator<Item = &str>` | クラスタを先頭から順に返す。連結すると `s` に戻る |

数え方を直すと（`GRAPHEME_RULES_VERSION` が上がると）、これらの結果も変わる。ホストは、この定数で数え方の版を確かめられる。

## エラーコード

コマンドの実行時エラーは、コード（`パッケージ名.エラー名`）と、名前つきの引数を持つ（文面は持たない。表示は、ホストの責務）。VM の実行時エラーとしては、`command_failed`（[language の 13.8](../language/13-diagnostics/08-runtime-codes.md)）で、`VmErrorKind::CommandFailed { code, args }` からコードと引数を取り出せる。位置は VM が付け、状態は変わらない。引数の `command` は、コマンドの名前（`audio::play` など）、`arg` は引数の名前、小数の値は、文字列で渡す。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `text.bad_template` | `command`, `position` | `fill` の `template` に、空の `{}`・閉じていない `{`・対になっていない `}` がある（`position` は、その書記素の位置） |
| `text.empty_arg` | `command`, `arg` | `replace` の `from`、`split` の `sep` が空 |
| `text.fill_not_grapheme` | `command` | `pad_left`・`pad_right` の `fill` が書記素 1 つでない |
| `text.negative` | `command`, `arg` | `repeat` の `n`、`pad_left`・`pad_right`・`truncate` の `width` が負 |
| `text.out_of_range` | `command`, `arg`, `value` | `format_int` の `group` が 1 未満、`format_float`・`format_fixed` の `digits` が範囲の外、`wrap` の `width` が 1 未満、`truncate` の `ellipsis` の幅が `width` より大きい |
| `text.result_too_large` | `command`, `limit` | 結果が大きすぎる。`limit` は上限（バイト） |
| `text.slice_range` | `start`, `end`, `len` | `slice` の範囲が `0 <= start <= to <= len` にない。`end` は `to` に渡された値、`len` は書記素の数 |
| `text.unknown_placeholder` | `command`, `name` | `fill` の `template` の名前が `values` に無い |
