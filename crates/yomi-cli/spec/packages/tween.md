# パッケージ `tween`（yomi-std）

時間とともに変わる `float` の値（トゥイーン）と、名前のついたトゥイーンを時間の上に並べたもの（タイムライン）を、値として作って読む。すべて、問い合わせ型コマンド（副作用・乱数・状態の変更なし）。`use std::tween` のあと、`tween::from(0)` のように呼ぶ。メソッドの形（language/03-statements/ の 3.2）でつないで書ける（`tween::from(0).to(100, 0.5).at(t)`）。

```
use std::tween

fn intro() -> tween::Timeline {
  return tween::seq() {
    par() {
      track("x", from(20).to(300, 0.8, ease: tween::Ease::OutCubic))
      track("alpha", from(0).to(1, 0.4))
    }
    track("size", from(10).to(24, 0.3))
    wait(0.2)
    track("x", from(300).to(20, 0.5))
  }
}

// 時刻 t の位置・大きさ・濃さ（スケッチなら、gfx の図形の引数に渡す）
fn ball(t: float) -> str {
  let tl = intro()
  let pulse = tween::from(1).to(1.2, 0.3, ease: tween::Ease::InOutSine).yoyo().forever()
  return "x=${tl.get("x", t)} size=${tl.get("size", t) * pulse.at(t)} alpha=${tl.get("alpha", t)}"
}
```

## 規則

- 時刻と長さの単位は秒。時刻 `t` は、そのトゥイーン・タイムラインの始まりからの経過時間で、負なら始まりの値を返す。始まりをずらすには、`at(t - 始めた時刻)` と書く。
- 値は状態を持たない。同じ引数なら、同じ値を返す（セーブ・ホットリロード・`yomi test` でもそのまま使える）。`float` の結果は、環境によらず同じである（イージングの計算は、`math` と同じソフトウェアの計算で求める）。
- 長さ・時間が負なら実行時エラー（`tween.negative_time`）。結果が有限でなければ `NonFiniteFloat`（language/03-statements/ の 3.2）。
- 型の多重定義がないので、トゥイーンとタイムラインで同じ働きの関数は、別の名前にする（長さは `length` と `span`、終わったかは `done` と `finished`、繰り返しは `repeat`・`forever` と `cycle`・`cycle_forever`）。
- 状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。`RULES_VERSION` は 1。

## 型

| 型 | 種類 | 中身 |
| --- | --- | --- |
| `tween::Ease` | `enum` | `Linear`・`InQuad`・`OutQuad`・`InOutQuad`・`InCubic`・`OutCubic`・`InOutCubic`・`InSine`・`OutSine`・`InOutSine`・`InBack`・`OutBack`・`InOutBack`・`OutElastic`・`OutBounce` |
| `tween::Step` | `struct` | `to: float`, `secs: float`, `ease: tween::Ease`（区間：`secs` 秒かけて `to` へ） |
| `tween::Track` | `struct` | `start: float`, `steps: list<tween::Step>`, `plays: int`, `yoyo: bool`, `reverse: bool`（トゥイーン。`plays` は繰り返しの回数で、0 は終わらない。`reverse` は終わりから逆に再生する） |
| `tween::Entry` | `struct` | `name: str`, `at: float`, `track: tween::Track`（タイムラインの中の 1 本。`at` は始まる時刻） |
| `tween::Timeline` | `struct` | `entries: list<tween::Entry>`, `span: float`, `endless: bool`, `looped: bool`（タイムライン。`span` は 1 回分の長さ） |

フィールドは読めるが、組み立ては下のコマンドで行う（直接作った値の意味は、下の規則に従う）。イージングの式は、[easings.net](https://easings.net/) の同じ名前のもの（`InBack`・`OutBack`・`InOutBack` の係数は 1.70158、`OutElastic` の周期は 2π/3）。

## トゥイーン（`tween::Track`）

| コマンド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `tween::from` | `value: float` | `tween::Track` | `value` から始まり、区間のないトゥイーン |
| `tween::to` | `track: tween::Track`, `value: float`, `secs: float`, `ease: tween::Ease = Linear` | `tween::Track` | 区間を足す：`secs` 秒かけて `value` へ |
| `tween::by` | `track: tween::Track`, `delta: float`, `secs: float`, `ease: tween::Ease = Linear` | `tween::Track` | 区間を足す：`secs` 秒かけて、いまの終わりの値から `delta` だけ動く |
| `tween::hold` | `track: tween::Track`, `secs: float` | `tween::Track` | 区間を足す：`secs` 秒、いまの終わりの値のまま止まる |
| `tween::repeat` | `track: tween::Track`, `n: int` | `tween::Track` | 全体を `n` 回（1 以上）繰り返す。1 未満は実行時エラー（`tween.bad_count`） |
| `tween::forever` | `track: tween::Track` | `tween::Track` | 全体を、終わりなく繰り返す |
| `tween::yoyo` | `track: tween::Track` | `tween::Track` | 1 回を「進んでから、同じ道を戻る」にする（1 回の長さは 2 倍） |
| `tween::at` | `track: tween::Track`, `t: float` | `float` | 時刻 `t` の値 |
| `tween::length` | `track: tween::Track` | `float` | 全体の長さ。終わらないトゥイーンは実行時エラー（`tween.endless`） |
| `tween::done` | `track: tween::Track`, `t: float` | `bool` | `t` が全体の長さ以上か（終わらないトゥイーンは `false`） |
| `tween::ease` | `e: tween::Ease`, `x: float` | `float` | イージングの関数の値（`x` は 0〜1 に収めてから計算する） |
| `tween::lerp` | `a: float`, `b: float`, `x: float` | `float` | `a + (b − a) × x`（`x` は収めない）。点・色は、`x` を動かすトゥイーン 1 本と、`gfx::pt`・`gfx::lerp_color` で作る |

`at(t)` の値：

- 区間の長さの和を `L` とする。1 回の長さ `C` は、`yoyo` なら `2L`、そうでなければ `L`。全体の長さは `C × plays`（`plays` が 0 なら終わらない）。
- `t < 0` なら `start`。`L` が 0 なら、最後の区間の `to`（区間がなければ `start`）。`t` が全体の長さ以上なら、終わりの値（`yoyo` なら `start`、そうでなければ最後の区間の `to`）。
- `reverse` のトゥイーンは、全体の長さを `T` として、`reverse` でないときの `at(T − t)` を返す（`T` が求まらない、終わらないトゥイーンには付けられない）。
- それ以外は、`u = t mod C`。`yoyo` で `u ≥ L` なら `u` を `2L − u` にする。区間を順にたどり、`u` を含む区間の値 `前の値 + (to − 前の値) × ease((u − 区間の始まり) ÷ secs)` を返す（`secs` が 0 の区間は、すぐ `to` になる）。

## タイムライン（`tween::Timeline`）

| コマンド | 引数 | 戻り値 | 意味 |
| --- | --- | --- | --- |
| `tween::track` | `name: str`, `track: tween::Track` | `tween::Timeline` | 名前をつけたトゥイーン 1 本の、時刻 0 に始まるタイムライン（長さはトゥイーンの全体の長さ。終わらないトゥイーンなら、終わらないタイムライン） |
| `tween::wait` | `secs: float` | `tween::Timeline` | 何も動かない、長さ `secs` のタイムライン |
| `tween::seq` | `items: list<tween::Timeline> = []` | `tween::Timeline` | 順に並べる：次の要素は、前の要素が終わった時刻に始まる |
| `tween::par` | `items: list<tween::Timeline> = []` | `tween::Timeline` | 同時に始める：長さは、いちばん長い要素の長さ |
| `tween::stagger` | `step: float`, `items: list<tween::Timeline> = []` | `tween::Timeline` | `i` 番目（0 から）の要素を、時刻 `i × step` に始める：長さは、要素の終わりのいちばん遅い時刻 |
| `tween::then` | `a: tween::Timeline`, `b: tween::Timeline` | `tween::Timeline` | `seq([a, b])` と同じ |
| `tween::with` | `a: tween::Timeline`, `b: tween::Timeline` | `tween::Timeline` | `par([a, b])` と同じ |
| `tween::cycle` | `tl: tween::Timeline`, `n: int` | `tween::Timeline` | 全体を `n` 回（1 以上）繰り返す。1 未満は `tween.bad_count` |
| `tween::cycle_forever` | `tl: tween::Timeline` | `tween::Timeline` | 全体を、終わりなく繰り返す。終わらないタイムラインは `tween.endless` |
| `tween::get` | `tl: tween::Timeline`, `name: str`, `t: float` | `float` | 時刻 `t` の、名前 `name` の値 |
| `tween::span` | `tl: tween::Timeline` | `float` | 全体の長さ。終わらないタイムラインは実行時エラー（`tween.endless`） |
| `tween::finished` | `tl: tween::Timeline`, `t: float` | `bool` | `t` が全体の長さ以上か（終わらないタイムラインは `false`） |
| `tween::mirror` | `tl: tween::Timeline` | `tween::Timeline` | 往復：`tl` を再生したあと、終わりから逆に再生する（長さは 2 倍）。終わらないタイムラインは `tween.endless` |
| `tween::names` | `tl: tween::Timeline` | `list<str>` | 使っている名前の一覧（重複なし。最初に足した順） |

- `seq`・`par`・`stagger`・`cycle` に、終わらないタイムライン（終わらないトゥイーンを含むもの、`cycle_forever` したもの）を入れるのは、`seq` の最後の要素と、`par`・`stagger` の要素（ただし `cycle_forever` したものは除く）だけ。ほかは実行時エラー（`tween.endless`）。
- 同じ名前を何度使ってもよい（時刻の違う、同じ値の別の動き）。
- `mirror(tl)`：`tl` の長さを `S` とする。`tl` の要素のあとに、各要素の写し（始まる時刻は `2S − (始まる時刻 + トゥイーンの全体の長さ)`、トゥイーンの `reverse` を反転したもの）を、元の要素と逆の順に足す。長さは `2S`。
- `get(name, t)`：`cycle_forever` したタイムラインでは、`t ≥ 0` のとき `t` を `t mod span` にする。名前が `name` の要素のうち、始まる時刻が `t` 以下で、いちばん遅いもの（同じ時刻なら後に足したもの）のトゥイーンの、`at(t − 始まる時刻)` を返す。そういう要素がなければ（`t` が最初の要素より前）、始まる時刻がいちばん早い要素のトゥイーンの、始まる前の値（`at(−1)`。`reverse` でなければ `start`）を返す。名前の要素が 1 つもなければ、実行時エラー（`tween.unknown_channel`）。
- `seq`・`par`・`stagger` は、集めるブロック（language/03-statements/ の 3.11）で書ける。ブロックの中では、`tween` の関数を `tween.` を付けずに書ける。

## エラーコード

コマンドの実行時エラーは、コード（`パッケージ名.エラー名`）と、名前つきの引数を持つ（packages/math.md の「エラーコード」と同じ形）。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `tween.negative_time` | `command`, `arg`, `value` | 長さ・時間（`secs`・`step`）が負 |
| `tween.bad_count` | `command`, `n` | 繰り返しの回数が 1 未満 |
| `tween.endless` | `command` | 終わらないトゥイーン・タイムラインの長さを求めた、または、置けない場所に置いた |
| `tween.unknown_channel` | `name` | `get` の名前の要素がない |
