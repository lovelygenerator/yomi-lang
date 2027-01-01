# パッケージ `json`（yomi-std）

安定度：`stable`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

JSON の文字列から値を取り出す・書き換える（パスの関数）。また、台本の値を JSON にし、JSON から型の決まった値を作る（型つきの読み書き）。JSON は `str` のまま扱い、`save var` にそのまま置ける。JSON の木構造の型は持たない。

状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。すべて問い合わせ型で、同じ引数なら同じ結果を返す。

## 例

```
use std::event
use std::json

identity 受付 = "受付"

label start {
    let r = @event::wait(["order"], None) #wait_order
    match r {
        Arrived(name, data) => {
            match json::get_str(data, "items[0].name") {
                Some(n) => 受付「${n} を受け付けました。」 #accepted
                None => 受付「注文の形式が正しくありません。」 #invalid
            }
            end
        }
        TimedOut => end
    }
}
```

## 規則

- **定数式**：パスの関数（下の「関数」の表）は、定数の問い合わせ型（[host の 2.4](../host/02-registry.md#24-登録の書き方)）で、`const` の右辺などの定数式と `const fn` の本体でも呼べる（[language の 3.2](../language/03-items/02-constants.md)）。型つきの読み書きは呼べない。 <!-- rule: pkg-json.const-expr -->

## 関数

`s` は JSON の文字列、`path` は下の「パス」。次のときは、すべての `Option` の関数が `None` を返す：`s` が不正な JSON（深さが 128 を超えるものを含む）、パスに当たる値がない、値の型が違う。

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `valid(s: str)` | `bool` | `s` が、ちょうど 1 つの正しい JSON の値か（前後の空白は許す） |
| `has(s: str, path: str)` | `bool` | パスに値がある（`null` も値）。`s` が不正なら `false` |
| `kind(s: str, path: str)` | `Option<str>` | 値の種類。`"null"`・`"bool"`・`"number"`・`"string"`・`"array"`・`"object"` |
| `get_str(s: str, path: str)` | `Option<str>` | 文字列の値 |
| `get_int(s: str, path: str)` | `Option<int>` | 整数の値。`1.0`・`1e3` のように小数点や指数を含む書き方、`int` の範囲の外は `None` |
| `get_float(s: str, path: str)` | `Option<float>` | 数の値（整数も含む）。`float` で有限でないものは `None` |
| `get_bool(s: str, path: str)` | `Option<bool>` | 真偽の値 |
| `get_raw(s: str, path: str)` | `Option<str>` | 値を JSON の文字列にしたもの（出力の形は下）。配列・オブジェクトを取り出して、別の呼び出しの `s` に渡せる |
| `len(s: str, path: str)` | `Option<int>` | 配列の要素数、またはオブジェクトのキーの数。それ以外の種類は `None` |
| `keys(s: str, path: str)` | `Option<list<str>>` | オブジェクトのキー（コードポイント順）。オブジェクト以外は `None` |
| `quote(s: str)` | `str` | `s` を JSON の文字列のリテラルにする（前後の `"` を含む）。`"`・`\`・制御文字（U+0000〜U+001F）だけをエスケープし、ほかはそのまま |
| `set(s: str, path: str, value: str)` | `Option<str>` | パスの値を、JSON の文字列 `value` で置き換えた文書を返す |
| `remove(s: str, path: str)` | `Option<str>` | パスの値を消した文書を返す |

### `set` と `remove` の規則

- `value` は、正しい JSON の値でなければならない（`valid` と同じ）。違えば `None`。文字列を入れるときは、`json::quote` で包む：`json::set(doc, "name", json::quote("太郎"))`。 <!-- rule: pkg-json.set.value -->
- パスの最後の要素が、オブジェクトのキーなら、なければ足す。配列の添字なら、`0 <= 添字 < 長さ` の既存の要素を置き換え、`添字 == 長さ` なら末尾に足す（それより大きい添字は `None`）。途中の要素は、すでにある値でなければならない（途中を自動では作らない）。当てはまらなければ `None`。 <!-- rule: pkg-json.set.last-segment -->
- パスが `""` の `set` は、文書の全体を `value` に置き換える。`remove` は `None`。 <!-- rule: pkg-json.set.whole-document -->
- `remove` は、キーまたは添字の要素を取り除く（配列では、後ろの要素が前へ詰まる）。なければ `None`。 <!-- rule: pkg-json.remove -->

### 出力の形

`get_raw`・`set`・`remove` が返す文書は、コンパクトな形：要素の間に空白と改行を入れない。オブジェクトのキーは、コードポイント順に並べる。キーが重なる入力は、あとのものが勝つ。数は、整数はそのまま、小数は、読み戻して同じ値になる最短の書き方。`u64` を超える整数と、`float` で表せない桁の多い数は、`float` として読む（桁が落ちうる）。`float` の範囲を超える数（`1e400`）も正しい JSON の数で、書いたままの形で返す（`get_int`・`get_float` は `None`）。

## パス

値の場所を、文字列で指定する。

| 書き方 | 意味 |
| --- | --- |
| `""`（空） | 文書の全体 |
| `a`・`a.b` | オブジェクトのキー。`.` でつなぐ。キーは、`.`・`[`・`]`・`"` を含まない、空でない文字列 |
| `[0]` | 配列の添字（0 から。10 進の数字だけ） |
| `["a.b"]` | キーを引用符で書く。`.` などを含むキー・空のキーに使う。中のエスケープは JSON と同じ |

- つなげて書く：`items[0].name`・`a["x.y"][2]`。先頭のキーの前に `.` は付けない。 <!-- rule: pkg-json.path.chaining -->
- 形が正しくないパス（`a..b`・`a[`・`[-1]`・`[x]`）は、どの値にも当たらない（`None`・`false`）。エラーにはしない。 <!-- rule: pkg-json.path.malformed -->

## 型つきの読み書き

`Serializable` を満たす型（[language の 3.1](../language/03-items/01-functions.md)）の値を、JSON にする・JSON から作る。形は Rust の `serde_json` の既定（`#[derive(Serialize, Deserialize)]`）と同じで、Rust のホストの型と JSON でやりとりできる。

### 型

| 型 | 種類 | 中身 |
| --- | --- | --- |
| `json::Error` | `struct` | `kind: json::ErrorKind`, `path: str`（誤りの場所。上の「パス」の書き方。文書の全体なら `""`） |
| `json::ErrorKind` | `enum` | `Syntax`・`TooLarge`・`TooDeep`・`WrongType`・`MissingField`・`UnknownVariant`・`OutOfRange`・`DuplicateKey` |

### 関数

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `to_string<T: Serializable>(value: T)` | `str` | 値を、空白と改行のない JSON にする（下の「形」） |
| `to_string_pretty<T: Serializable>(value: T)` | `str` | 同じ値を、2 つの空白で字下げし、改行 `\n` で区切った JSON にする（`serde_json::to_string_pretty` と同じ形。空の配列・オブジェクトは `[]`・`{}`、キーの後ろは `": "`） |
| `from_str<T: Serializable>(s: str)` | `Result<T, json::Error>` | JSON から型 `T` の値を作る。`T` は位置の型から決める（`let c: Config = json::from_str(s)?`。[host の 2.4b](../host/02-registry.md#24b-型引数を持つコマンド)） |

- `x.to_string()` のメソッドの形では呼べない。`json::to_string(x)` と書く。 <!-- rule: pkg-json.to-string-form -->

### 形

| 型 | 書き出す形 | 読むとき |
| --- | --- | --- |
| `int` | 整数 | 整数の書き方だけ（`1.0`・`1e3` は `WrongType`）。`int` の範囲の外は `OutOfRange` |
| `float` | 数。整数の値も `.0` を付ける（`1.0`）。読み戻して同じ値になる最短の 10 進 | 数（整数の書き方も）。`float` の範囲を超える数（`1e400`）は `OutOfRange` |
| `fixed` | 10 進の文字列（`"1.5"`。`${}` と同じ書き方） | 10 進の文字列か数。いちばん近い `fixed` にする。範囲の外は `OutOfRange` |
| `()` | `null` | `null`（ほかは `WrongType`） |
| `bool`・`str` | そのまま | そのまま |
| `char` | 1 文字の文字列（`"a"`） | ちょうど 1 文字（コードポイント 1 つ）の文字列。ほかは `WrongType` |
| `list<T>`・タプル | 配列 | 配列。タプルは、要素の数が違えば `WrongType` |
| `map<str, V>` | オブジェクト（挿入順） | オブジェクト（文書の順に挿入） |
| `map<int, V>` | オブジェクト。キーは 10 進の文字列（`"-3"`） | キーが整数の書き方（`-` と数字。先頭の余分な `0` なし）でなければ `WrongType`。同じ数になるキーは `DuplicateKey` |
| `Option<T>` | `None` は `null`、`Some(v)` は `v` の形 | `null` は `None`、ほかは `Some`。`Option<Option<T>>` の `Some(None)` は `null` になり、読むと `None`（`serde_json` と同じ） |
| `Result<T, E>` | `{"Ok": 値}`・`{"Err": 値}` | 同じ。キーが 1 つのオブジェクトでなければ `WrongType`、`Ok`・`Err` 以外のキーは `UnknownVariant` |
| `struct` | フィールドの名前をキーにしたオブジェクト（宣言の順） | 足りないフィールドは、既定値（[language の 3.4](../language/03-items/04-structs-enums.md)）があればそれ、`Option` なら `None`、ほかは `MissingField`。知らないキーは無視する |
| タプル構造体 | フィールド 1 つは中の値の形（`struct Id(int)` の `Id(1)` は `1`）、2 つ以上は配列 | 同じ。要素の数が違えば `WrongType` |
| `enum` | 引数なし `"名前"`、引数 1 つ `{"名前": 値}`、2 つ以上 `{"名前": [値, …]}`、名前つきフィールド `{"名前": {"フィールド": 値, …}}` | 同じ。知らない名前は `UnknownVariant`、引数の形が違えば `WrongType`。名前つきフィールドの足りないものは、`Option` なら `None`、ほかは `MissingField` |

- 読むとき、JSON の値の種類が型と合わなければ `WrongType`。`s` が、ちょうど 1 つの正しい JSON の値でなければ `Syntax`（`path` は `""`）。 <!-- rule: pkg-json.typed.wrong-type -->
- オブジェクトに同じキーが 2 つあれば `DuplicateKey`（`path` は 2 つ目のキー）。 <!-- rule: pkg-json.typed.duplicate-key -->
- 深さ：文書の入れ子が 128 段を超えるか、作る値の入れ子が値の深さの上限（[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限)。64 段）を超えると `TooDeep`。作る値が値の大きさの上限（[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限)）を超えると `TooLarge`。 <!-- rule: pkg-json.typed.depth -->
- 書き出す結果が値の大きさの上限を超えると、実行時エラー（`ValueTooLarge`）。 <!-- rule: pkg-json.typed.size-limit -->
- `path` は、誤りの見つかった値の場所（`items[0].price`）。足りないフィールドは、そのフィールドの場所。 <!-- rule: pkg-json.typed.error-path -->
- Rust からは、`yomi_std::json::to_string(&Value) -> String` と `yomi_std::json::from_str(s, &TypeArg, 上限のバイト数) -> Result<Value, json::Error>` で、同じ形の読み書きを使える（型引数を持つコマンドを作るホストのため。[host の 2.4b](../host/02-registry.md#24b-型引数を持つコマンド)・[2.4c](../host/02-registry.md#24c-型引数を持つ停止型)）。 <!-- rule: pkg-json.typed.rust -->

### 例

```
use std::json

struct Item { name: str, price: int, tags: list<str> = [] }
enum Rarity { Common, Rare(int) }
struct Shop { items: list<Item>, rarity: Rarity, note: Option<str> }

fn load(s: str) -> Result<Shop, json::Error> {
    let shop: Shop = json::from_str(s)?
    return Ok(shop)
}

// {"items":[{"name":"薬草","price":10,"tags":[]}],"rarity":{"Rare":2},"note":null}
fn dump() -> str {
    return json::to_string(Shop { items: [Item { name: "薬草", price: 10, .. }], rarity: Rare(2), note: None })
}
```

## コスト

すべての関数（`valid`・`has`・`kind`・`get_str`・`get_int`・`get_float`・`get_bool`・`get_raw`・`len`・`keys`・`quote`・`set`・`remove`・`to_string`・`to_string_pretty`・`from_str`）は、`charge_by_size` の印を持ち、引数と結果の大きさに応じたコスト（文字列のバイト数 ÷ 16 と、`list` の要素の数 ÷ 16 の合計）を、`run` の仕事の量に足す（[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限)、[host の 2.4](../host/02-registry.md#24-登録の書き方)）。

## エラーコード

実行時エラーは、ない（取り出せないときは `None`・`false`、`from_str` は `Err(json::Error)`）。
