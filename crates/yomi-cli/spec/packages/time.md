# パッケージ `time`（yomi-std）

安定度：`stable`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

日付・日時・時間の長さの計算と、ISO 8601（RFC 3339）の読み書き。関数は、すべて、問い合わせ型コマンド（副作用・乱数・状態の変更なし）。`use std::time` のあと、`time::date(2026, 12, 9)` か、UFCS で `d.add_days(7)` のように呼ぶ。

## 例

```yomi
use std::time

// 締め切りまでの残りの日数と、締め切りの曜日
fn remaining(today: time::Date, due: time::Date) -> str {
    let days = today.days_between(due)
    if days < 0 {
        return "期限切れ（${-days} 日前）"
    }
    return "あと ${days} 日（${due.format_date()}・${due.weekday().number()} 曜日目）"
}

// 次の月の同じ日（なければ月末）の 9 時（日本の時刻）
fn next_billing(now: time::DateTime) -> time::DateTime {
    let d = now.to_offset(540).date.add_months(1)
    return time::datetime(d, 9, 0, 0, offset: 540)
}
```

## 規則

- 暦は、グレゴリオ暦を過去にも延ばしたもの（先発グレゴリオ暦）。年は −9999〜9999。 <!-- rule: pkg-time.calendar -->
- **持たないもの**：**地域のタイムゾーン**（`Asia/Tokyo` など、夏時間の規則を含むもの）は持たない。日時は、UTC からのずれ（分。−1080〜1080、つまり ±18 時間）だけを持つ。地域の規則が要るときは、ホストがずれを求めて渡す。結果は、環境・版によらず同じである。
- **持たないもの**：**今の日時**は、台本から読めない（同じ入力から同じ結果になるように）。ホストが、引数・変数として渡す。
- **持たないもの**：架空の暦（ゲームの中の暦）は対象外。台本の `int` などで持つ。
- 値は `struct`・`enum` で、セーブにそのまま入る。フィールドは読めるが、作るのは下の関数で行う。フィールドを直接書いて範囲の外の値を作り、関数に渡すと、実行時エラー（`time.invalid_date`・`time.invalid_time`・`time.invalid_offset`・`time.invalid_duration`）。 <!-- rule: pkg-time.values -->
- 計算の結果が年の範囲・長さの範囲（下の `Duration`）の外なら、実行時エラー（`time.out_of_range`）。 <!-- rule: pkg-time.out-of-range -->
- 状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。`RULES_VERSION` は 1。 <!-- rule: pkg-time.stateless -->

## 型

| 型 | 種類 | 中身 |
| --- | --- | --- |
| `time::Date` | `struct` | `year: int`, `month: int`（1〜12）, `day: int`（1〜月の日数） |
| `time::DateTime` | `struct` | `date: time::Date`, `hour: int`（0〜23）, `minute: int`（0〜59）, `second: int`（0〜59）, `nanos: int`（0〜999999999）, `offset: int`（UTC からのずれ。分） |
| `time::Duration` | `struct` | `secs: int`, `nanos: int`（時間の長さ。`secs + nanos / 10⁹` 秒。`nanos` は −999999999〜999999999 で、`secs` と同じ符号（どちらかが 0 なら何でもよい）） |
| `time::Weekday` | `enum` | `Monday`・`Tuesday`・`Wednesday`・`Thursday`・`Friday`・`Saturday`・`Sunday` |

- 閏秒は持たない（`second` は 59 まで。読み込みの `60` は 59 に丸める）。 <!-- rule: pkg-time.no-leap-seconds -->
- `Date`・`DateTime`・`Duration` は、`Ord` を実装する（[language の 3.6](../language/03-items/06-traits.md)。`<` などで比べられ、並べ替えのキーにできる）。`Date` は日の順。`Duration` は長さの順。`DateTime` は、まず同じ瞬間か（UTC に直した時刻）の順で、同じ瞬間ならずれの小さい順（`==` は、フィールドがすべて同じときだけ `true` なので、それと食い違わないように）。同じ瞬間かは `same_instant` で比べる。 <!-- rule: pkg-time.ord -->
- `Duration` の `days(1)` は、ちょうど 86400 秒（ずれだけを持つので、1 日はいつも 24 時間）。月・年の長さは一定でないので、`Duration` では表さず、`add_months`・`add_years` で数える。 <!-- rule: pkg-time.day-length -->

## 日付（`time::Date`）

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `date(year: int, month: int, day: int)` | `time::Date` | 日付。無い日付は `time.invalid_date` |
| `is_valid_date(year: int, month: int, day: int)` | `bool` | その日付があるか（入力を確かめるのに使う） |
| `weekday(d: time::Date)` | `time::Weekday` | 曜日 |
| `day_of_year(d: time::Date)` | `int` | 年の何日目か（1 月 1 日が 1） |
| `days_in_month(year: int, month: int)` | `int` | その月の日数 |
| `is_leap_year(year: int)` | `bool` | 閏年か |
| `add_days(d: time::Date, n: int)` | `time::Date` | `n` 日後（負なら前） |
| `add_months(d: time::Date, n: int)` | `time::Date` | `n` か月後。その月に同じ日がなければ、月末（1 月 31 日の 1 か月後は 2 月 28 日か 29 日） |
| `add_years(d: time::Date, n: int)` | `time::Date` | `n` 年後。2 月 29 日で、閏年でなければ 2 月 28 日 |
| `days_between(a: time::Date, b: time::Date)` | `int` | `a` から `b` までの日数（`b` が前なら負） |
| `first_of_month(d: time::Date)` | `time::Date` | その月の 1 日 |
| `last_of_month(d: time::Date)` | `time::Date` | その月の末日 |

## 曜日（`time::Weekday`）

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `number(w: time::Weekday)` | `int` | ISO 8601 の番号（月曜が 1、日曜が 7） |
| `from_number(n: int)` | `Option<time::Weekday>` | 番号から曜日。1〜7 でなければ `None` |
| `next_weekday(d: time::Date, w: time::Weekday)` | `time::Date` | `d` の後（`d` を含まない）の、最初の曜日 `w` の日 |

## 日時（`time::DateTime`）

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `datetime(date: time::Date, hour: int, minute: int, second: int, offset: int = 0)` | `time::DateTime` | 日時（`nanos` は 0）。範囲の外は `time.invalid_time`・`time.invalid_offset` |
| `start_of_day(date: time::Date, offset: int = 0)` | `time::DateTime` | その日の 0 時 |
| `from_unix(secs: int, offset: int = 0)` | `time::DateTime` | UNIX 時間（1970-01-01T00:00:00Z からの秒）の瞬間を、ずれ `offset` で表したもの |
| `unix(dt: time::DateTime)` | `int` | UNIX 時間（秒。端数は負の方へ切り捨てる） |
| `to_offset(dt: time::DateTime, offset: int)` | `time::DateTime` | 同じ瞬間を、ずれ `offset` で表したもの |
| `same_instant(a: time::DateTime, b: time::DateTime)` | `bool` | 同じ瞬間か（ずれが違ってもよい） |

- 時間の足し引きは、演算子で書く（下の「演算子」）。日付の計算（`add_months` など）を日時にかけるときは、`dt.date` に計算して、`datetime` で作り直す（上の例）。 <!-- rule: pkg-time.operators -->

## 長さ（`time::Duration`）

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `millis(n: int)` | `time::Duration` | `n` ミリ秒 |
| `seconds(n: int)` | `time::Duration` | `n` 秒 |
| `minutes(n: int)` | `time::Duration` | `n` 分 |
| `hours(n: int)` | `time::Duration` | `n` 時間 |
| `days(n: int)` | `time::Duration` | `n` 日（`n × 86400` 秒） |
| `from_secs_float(x: float)` | `time::Duration` | `x` 秒（ナノ秒に、最も近い値へ丸める。同じ近さなら 0 から遠いほう） |
| `total_seconds(d: time::Duration)` | `int` | 秒の数（端数は 0 の方へ切り捨てる） |
| `total_millis(d: time::Duration)` | `int` | ミリ秒の数（端数は 0 の方へ切り捨てる） |
| `as_secs_float(d: time::Duration)` | `float` | 秒の数（`float`。`tween` などの秒に渡す） |

- 長さの範囲は、`secs` が −2^63〜2^63 − 1（`int` の範囲）。 <!-- rule: pkg-time.duration-range -->

## 読み書き

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `parse_date(s: str)` | `Option<time::Date>` | `2026-12-09` の形を読む。形が違う・無い日付なら `None` |
| `parse_datetime(s: str)` | `Option<time::DateTime>` | RFC 3339 の形（`2026-12-09T14:30:00+09:00`・`2026-12-09T05:30:00.25Z`）を読む。ずれは必ず書く（`Z` は 0）。区切りの `T` は小文字・空白も読む。形が違う・範囲の外なら `None` |
| `format_date(d: time::Date)` | `str` | `2026-12-09` の形（年が 0〜9999 の外なら、符号つきの 6 桁 `+010000`・`-000001`。ISO 8601 の拡張の形） |
| `format_datetime(dt: time::DateTime)` | `str` | RFC 3339 の形。秒の端数は、`nanos` が 0 でなければ、末尾の 0 を除いて書く。ずれが 0 なら `Z`、それ以外は `+09:00` の形 |

- **持たないもの**：書式を指定する書き方（`strftime` など）は持たない。表示の形は、フィールドと `text` の書式で作る。

## 演算子

ホストが登録する演算子（[host の 2.4](../host/02-registry.md#24-登録の書き方)）。`use` は要らない。

| 式 | 左辺 | 右辺 | 結果 | 意味 |
| --- | --- | --- | --- | --- |
| `dt + d` | `time::DateTime` | `time::Duration` | `time::DateTime` | `d` だけ後（ずれは変えない） |
| `dt - d` | `time::DateTime` | `time::Duration` | `time::DateTime` | `d` だけ前 |
| `a - b` | `time::DateTime` | `time::DateTime` | `time::Duration` | `b` から `a` までの長さ（`a` が前なら負） |
| `a + b` | `time::Duration` | `time::Duration` | `time::Duration` | 足し算 |
| `a - b` | `time::Duration` | `time::Duration` | `time::Duration` | 引き算 |
| `d * n`・`n * d` | `time::Duration`・`int` | `int`・`time::Duration` | `time::Duration` | `n` 倍 |
| `-d` | `time::Duration` | — | `time::Duration` | 符号を逆にする |

- `dt += d`・`dt -= d`・`a += b`・`a -= b`・`d *= n` も使える（[language の 6.1](../language/06-expressions/01-overview.md)）。 <!-- rule: pkg-time.compound-assign -->
- 結果が範囲の外なら `time.out_of_range`。 <!-- rule: pkg-time.compound-assign-range -->

## エラーコード

コードの扱いは、[math.md](math.md) の「エラーコード」と同じ。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `time.invalid_date` | `command`, `year`, `month`, `day` | 無い日付（月が 1〜12 の外、日が月の日数の外、年が −9999〜9999 の外） |
| `time.invalid_time` | `command`, `hour`, `minute`, `second`, `nanos` | 時・分・秒・ナノ秒が範囲の外 |
| `time.invalid_offset` | `command`, `offset` | ずれが −1080〜1080 の外 |
| `time.invalid_duration` | `command`, `secs`, `nanos` | `Duration` の `nanos` が範囲の外か、`secs` と符号が違う |
| `time.out_of_range` | `command` | 計算の結果が、年・長さの範囲の外 |
