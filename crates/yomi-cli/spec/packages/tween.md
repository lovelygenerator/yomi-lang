# パッケージ `tween`（yomi-std）

安定度：`experimental`（[host の 21.6](../host/21-stability.md#216-パッケージの安定度)）。

時間とともに変わる値（トゥイーン）と、名前のついたトゥイーンを時間の上に並べたもの（タイムライン）を、値として作って読む。動かせる値は、組み込みのトレイト `Lerp`（[language の 3.6](../language/03-items/06-traits.md)）を実装した型すべて：`int`・`float`・`fixed`、`geom::Vec2`・`geom::Rect`、`color::Color`・`color::Matrix`、利用者が `impl Lerp` を書いた型。関数は、すべて、副作用・乱数・状態の変更がない。`use std::tween` のあと、`tween::from(0.0)` のように呼ぶ。メソッドの形（[language の 6.3](../language/06-expressions/03-calls.md)）でつないで書ける（`tween::from(0.0).to(100.0, 0.5).at(t)`）。

## 例

```yomi
use std::geom
use std::tween

fn intro() -> tween::Timeline<float> {
    return tween::seq() {
        par() {
            track("x", from(20.0).to(300.0, 0.8, ease: tween::Ease::OutCubic))
            track("alpha", from(0.0).to(1.0, 0.4))
        }
        mark("landed")
        track("size", from(10.0).to(24.0, 0.3))
        wait(0.2)
        track("x", from(300.0).to(20.0, 0.5, ease: tween::Ease::CubicBezier(0.25, 0.1, 0.25, 1.0)))
    }
}

// 点を、そのまま動かす
fn path(t: float) -> geom::Vec2 {
    let a = geom::Vec2 { x: 0.0, y: 0.0 }
    let b = geom::Vec2 { x: 120.0, y: 40.0 }
    return tween::from(a).to(b, 1.0, ease: tween::Ease::InOutSine).yoyo().forever().at(t)
}

// 前のフレームの時刻 t0 から、いまの時刻 t1 までに通った目印
fn passed(t0: float, t1: float) -> list<str> {
    return intro().marks(t0, t1).map(|m| m.name)
}
```

## 規則

- 時刻と長さの単位は秒（`float`）。時刻 `t` は、そのトゥイーン・タイムラインの始まりからの経過時間で、負なら始まりの値を返す。始まりをずらすには、`at(t - 始めた時刻)` と書く。 <!-- rule: pkg-tween.seconds -->
- 値は状態を持たない。同じ引数なら、同じ値を返す（セーブ・ホットリロード・`yomi test` でもそのまま使える）。`float` の結果は、環境によらず同じである（イージングの計算は、`math` と同じソフトウェアの計算で求める）。 <!-- rule: pkg-tween.pure -->
- 値の型 `T` は、トゥイーンを作る `from` の引数の型で決まる。数のリテラルは、型が決まらない位置では `int` なので、`float` で動かすときは `from(20.0)` と書く（`from(20)` は `tween::Track<int>`。`int` の補間は、最も近い整数に丸める）。続く `to` などの値は、決まった `T` の位置なので、`to(300, 0.8)` の `300` は `float` になる（[language の 4.1](../language/04-types/01-overview.md)）。 <!-- rule: pkg-tween.value-type -->
- 1 つのタイムラインの中のトゥイーンは、すべて同じ型 `T`。違う型をまとめて動かすときは、それらをフィールドに持つ `struct` に `Lerp` を実装する（[language の 3.6](../language/03-items/06-traits.md) の例）か、タイムラインを型ごとに分ける。 <!-- rule: pkg-tween.same-type -->
- 引数に `T` の値がない関数（`wait`・`mark`）の `T` は、置かれた位置の型から決まる（[language の 4.4](../language/04-types/04-generics.md)。`seq` の集めるブロックの中なら、ほかの要素の型）。 <!-- rule: pkg-tween.type-without-value -->
- 長さ・時間が負なら実行時エラー（`tween.negative_time`）。結果が有限でなければ `NonFiniteFloat`（[language の 6.1](../language/06-expressions/01-overview.md)）。 <!-- rule: pkg-tween.negative-time -->
- **補足**：型の多重定義がないので、トゥイーンとタイムラインで同じ働きの関数は、別の名前にする（長さは `length` と `span`、終わったかは `done` と `finished`、繰り返しは `repeat`・`forever` と `cycle`・`cycle_forever`）。
- **補足**：型と関数は、パッケージのソース（[host の 3.1a](../host/03-packages.md#31a-パッケージのソース)）にある。時刻から「どの区間の、どこまで進んだか」を求める計算（遅れ・繰り返し・往復・逆再生・イージング）は Rust のコマンドで行い、値の補間（`lerp`）だけを台本の側で行う。ホストは、同じ計算を Rust から VM を動かさずに使える（下の「ホスト（Rust）」）。状態スライス・永続スライスは、持たない（`State = ()`、`Persistent = ()`）。`RULES_VERSION` は 2。

## 型

| 型 | 種類 | 中身 |
| --- | --- | --- |
| `tween::Ease` | `enum` | `Linear`・`InQuad`・`OutQuad`・`InOutQuad`・`InCubic`・`OutCubic`・`InOutCubic`・`InQuart`・`OutQuart`・`InOutQuart`・`InQuint`・`OutQuint`・`InOutQuint`・`InSine`・`OutSine`・`InOutSine`・`InExpo`・`OutExpo`・`InOutExpo`・`InCirc`・`OutCirc`・`InOutCirc`・`InBack`・`OutBack`・`InOutBack`・`InElastic`・`OutElastic`・`InOutElastic`・`InBounce`・`OutBounce`・`InOutBounce`・`CubicBezier(float, float, float, float)`・`Steps(int)` |
| `tween::Timing` | `struct` | `secs: list<float>`, `eases: list<tween::Ease>`, `delay: float`, `plays: int`, `yoyo: bool`, `reverse: bool`（トゥイーンの時間の割り振り：区間ごとの長さとイージング、始まるまでの遅れ、繰り返しの回数（0 は終わらない）、往復、逆再生） |
| `tween::Track<T>` | `struct` | `start: T`, `ends: list<T>`, `timing: tween::Timing`（トゥイーン。`ends` は区間ごとの終わりの値） |
| `tween::Mark` | `struct` | `name: str`, `at: float`（時刻の目印。`marks` の結果では、タイムラインの始まりからの時刻） |
| `tween::Slot` | `struct` | `name: str`, `at: float`, `track: int`, `flip: bool`, `length: Option<float>`（タイムラインの中の名前つきのトゥイーン 1 本。`track` はタイムラインの `tracks` の番号、`flip` は逆に再生すること） |
| `tween::Layout` | `struct` | `slots: list<tween::Slot>`, `marks: list<tween::Mark>`, `tracks: int`, `span: float`, `endless: bool`, `looped: bool`（タイムラインの時間の上の並び。`span` は 1 回分の長さ） |
| `tween::Timeline<T>` | `struct` | `tracks: list<tween::Track<T>>`, `layout: tween::Layout`（タイムライン） |

- `T` には、制約 `Lerp` が付く（`tween::Track<T: Lerp>`。`Lerp` を実装しない型を入れると `constraint_not_met`）。 <!-- rule: pkg-tween.track.lerp -->
- フィールドは読めるが、組み立ては下の関数で行う（直接作った値の意味は、下の規則に従う）。`Timing`・`Layout` の計算（下の規則の時刻の割り振り）は、Rust のコマンドで行う。 <!-- rule: pkg-tween.track.fields -->
- イージングの式は、[easings.net](https://easings.net/) の同じ名前のもの（`Back` の係数は 1.70158、`InOutBack` は 1.70158 × 1.525。`InElastic`・`OutElastic` の周期は 2π/3、`InOutElastic` は 2π/4.5。`Bounce` は 7.5625 と 2.75。`InExpo` は `x = 0` で 0、`OutExpo` は `x = 1` で 1、`InOutExpo` は両端で 0 と 1）。 <!-- rule: pkg-tween.ease.formulas -->
- `CubicBezier(x1, y1, x2, y2)` は、CSS の `cubic-bezier()` と同じ：点 `(0, 0)`・`(x1, y1)`・`(x2, y2)`・`(1, 1)` の 3 次ベジェ曲線で、横の値が `x` になるパラメータを二分法（区間 [0, 1] を 64 回半分にする）で求め、その縦の値を返す。`x1`・`x2` が 0〜1 の外なら、実行時エラー（`tween.bad_ease`）。`y1`・`y2` は 0〜1 の外でもよい（行き過ぎて戻る動き）。 <!-- rule: pkg-tween.ease.cubic-bezier -->
- `Steps(n)` は、CSS の `steps(n, jump-end)` と同じ：`x < 1` なら `floor(x × n) ÷ n`、`x = 1` なら 1。`n` が 1 未満なら `tween.bad_ease`。 <!-- rule: pkg-tween.ease.steps -->

## トゥイーン（`tween::Track<T>`）

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `from<T: Lerp>(value: T)` | `tween::Track<T>` | `value` から始まり、区間のないトゥイーン |
| `to<T: Lerp>(track: tween::Track<T>, value: T, secs: float, ease: tween::Ease = tween::Ease::Linear)` | `tween::Track<T>` | 区間を足す：`secs` 秒かけて `value` へ |
| `by<T: Lerp + Add<Output = T>>(track: tween::Track<T>, delta: T, secs: float, ease: tween::Ease = tween::Ease::Linear)` | `tween::Track<T>` | 区間を足す：`secs` 秒かけて、いまの終わりの値 `e` から `e + delta` へ（足し算は、作るときに 1 回だけ行う） |
| `hold<T: Lerp>(track: tween::Track<T>, secs: float)` | `tween::Track<T>` | 区間を足す：`secs` 秒、いまの終わりの値のまま止まる |
| `repeat<T: Lerp>(track: tween::Track<T>, n: int)` | `tween::Track<T>` | 全体を `n` 回（1 以上）繰り返す。1 未満は実行時エラー（`tween.bad_count`） |
| `forever<T: Lerp>(track: tween::Track<T>)` | `tween::Track<T>` | 全体を、終わりなく繰り返す |
| `yoyo<T: Lerp>(track: tween::Track<T>)` | `tween::Track<T>` | 1 回を「進んでから、同じ道を戻る」にする（1 回の長さは 2 倍） |
| `at<T: Lerp>(track: tween::Track<T>, t: float)` | `T` | 時刻 `t` の値 |
| `length<T: Lerp>(track: tween::Track<T>)` | `float` | 全体の長さ。終わらないトゥイーンは実行時エラー（`tween.endless`） |
| `done<T: Lerp>(track: tween::Track<T>, t: float)` | `bool` | `t` が全体の長さ以上か（終わらないトゥイーンは `false`） |
| `delay<T: Lerp>(track: tween::Track<T>, secs: float)` | `tween::Track<T>` | 始まるまでの遅れを `secs` 秒にする（繰り返しの前に 1 回だけ。全体の長さに含む） |
| `ease<T: tween::Ratio = float>(e: tween::Ease, x: T)` | `T` | イージングの関数の値（`x` は 0〜1 に収めてから計算する）。`T` は `float` か `fixed`（`x` で決まり、`x` が接尾辞のない数のリテラルなら `float`）。`fixed` は、`x` を `float` にして同じ計算をし、最も近い `fixed`（ちょうど中間は内部の整数が偶数のほう）に丸める。`float` の計算（`libm`）を通すので、結果は同じ版の Yomi なら環境によらず同じ（[language の 12.1](../language/12-builtins/01-numbers.md) の `float` の計算と同じ）。`fixed` の値を `lerp`（割合が `fixed`）で補間する割合に使う |
| `ease_named(name: str)` | `Option<tween::Ease>` | 名前からイージングを引く（下の「イージングの名前」）。名前が違えば `None` |
| `ease_name(e: tween::Ease)` | `str` | イージングの名前。`ease_named(ease_name(e))` は `Some(e)` |

`at(t)` の値：

- 値の並びを `v`（`v[0]` は `start`、`v[i]` は `ends[i − 1]`）、区間 `i` の長さとイージングを `secs[i]`・`eases[i]` とする。 <!-- rule: pkg-tween.at.values -->
- 区間の長さの和を `L` とする。1 回の長さ `C` は、`yoyo` なら `2L`、そうでなければ `L`。再生の長さ `P` は `C × plays`（`plays` が 0 なら終わらない）。全体の長さは `delay + P`。 <!-- rule: pkg-tween.at.cycle-length -->
- まず `t` から `delay` を引く。`reverse` のトゥイーンは、さらに `t` を `P − t` にする（終わらないトゥイーンでは、`reverse` は効かない）。 <!-- rule: pkg-tween.at.delay -->
- `t < 0` なら `start`。`L` が 0 なら、`ends` の最後（`ends` が空なら `start`）。`t ≥ P` なら、終わりの値（`yoyo` なら `start`、そうでなければ `ends` の最後）。 <!-- rule: pkg-tween.at.edges -->
- それ以外は、`u = t mod C`。`yoyo` で `u ≥ L` なら `u` を `2L − u` にする。区間を順にたどり、`u` を含む区間 `i` の値 `v[i].lerp(v[i + 1], eases[i]((u − 区間の始まり) ÷ secs[i]))` を返す（`secs` が 0 の区間は、すぐ終わりの値になる）。 <!-- rule: pkg-tween.at.repeat -->

## トレイト `tween::Ratio`

`ease` の型引数の制約。パッケージのソースで宣言し、`float` と `fixed` に実装する。

```
trait Ratio {
    fn eased(e: tween::Ease, x: Self) -> Self    // イージングの関数の値
}
```

## イージングの名前

台本・設定ファイルに文字列で書くための名前。`tween::Ease` の列挙子の名前を snake_case にしたもの（`linear`・`in_quad`・`out_back`・`in_out_elastic` など）と、`steps(n)`・`cubic_bezier(x1, y1, x2, y2)`。

- 数は、`int`・`float` のリテラルと同じ書き方（`steps(4)`・`cubic_bezier(0.25, 0.1, 0.25, 1)`）。カンマのあとの空白はあってもなくてもよい。名前の前後に空白は置けない。大文字は使えない。 <!-- rule: pkg-tween.ease-name.numbers -->
- `ease_name` は、空白を 1 つずつ置き、`float` は最短で元の値に戻る 10 進の表記で書く。 <!-- rule: pkg-tween.ease-name.format -->
- `steps` の数が 1 未満、`cubic_bezier` の `x1`・`x2` が 0〜1 の外なら、`None`（`tween.bad_ease` にはしない）。 <!-- rule: pkg-tween.ease-name.invalid -->

## タイムライン（`tween::Timeline<T>`）

| 関数 | 戻り値 | 意味 |
| --- | --- | --- |
| `track<T: Lerp>(name: str, track: tween::Track<T>)` | `tween::Timeline<T>` | 名前をつけたトゥイーン 1 本の、時刻 0 に始まるタイムライン（長さはトゥイーンの全体の長さ。終わらないトゥイーンなら、終わらないタイムライン） |
| `wait<T: Lerp>(secs: float)` | `tween::Timeline<T>` | 何も動かない、長さ `secs` のタイムライン |
| `mark<T: Lerp>(name: str)` | `tween::Timeline<T>` | 時刻 0 に目印 `name` だけを置いた、長さ 0 のタイムライン（`seq` の中では、置いた位置の時刻の目印になる） |
| `seq<T: Lerp>(items: list<tween::Timeline<T>>)` | `tween::Timeline<T>` | 順に並べる：次の要素は、前の要素が終わった時刻に始まる |
| `par<T: Lerp>(items: list<tween::Timeline<T>>)` | `tween::Timeline<T>` | 同時に始める：長さは、いちばん長い要素の長さ |
| `stagger<T: Lerp>(step: float, items: list<tween::Timeline<T>>)` | `tween::Timeline<T>` | `i` 番目（0 から）の要素を、時刻 `i × step` に始める：長さは、要素の終わりのいちばん遅い時刻 |
| `then<T: Lerp>(a: tween::Timeline<T>, b: tween::Timeline<T>)` | `tween::Timeline<T>` | `seq([a, b])` と同じ |
| `with<T: Lerp>(a: tween::Timeline<T>, b: tween::Timeline<T>)` | `tween::Timeline<T>` | `par([a, b])` と同じ |
| `cycle<T: Lerp>(tl: tween::Timeline<T>, n: int)` | `tween::Timeline<T>` | 全体を `n` 回（1 以上）繰り返す。1 未満は `tween.bad_count` |
| `cycle_forever<T: Lerp>(tl: tween::Timeline<T>)` | `tween::Timeline<T>` | 全体を、終わりなく繰り返す。終わらないタイムライン・長さ 0 のタイムラインは `tween.endless` |
| `get<T: Lerp>(tl: tween::Timeline<T>, name: str, t: float)` | `T` | 時刻 `t` の、名前 `name` の値 |
| `marks<T: Lerp>(tl: tween::Timeline<T>, t0: float, t1: float)` | `list<tween::Mark>` | 時刻 `t0` より後・`t1` 以下にある目印を、時刻の順に（同じ時刻なら置いた順に）返す。`at` は、タイムラインの始まりからの時刻 |
| `span<T: Lerp>(tl: tween::Timeline<T>)` | `float` | 全体の長さ。終わらないタイムラインは実行時エラー（`tween.endless`） |
| `finished<T: Lerp>(tl: tween::Timeline<T>, t: float)` | `bool` | `t` が全体の長さ以上か（終わらないタイムラインは `false`） |
| `mirror<T: Lerp>(tl: tween::Timeline<T>)` | `tween::Timeline<T>` | 往復：`tl` を再生したあと、終わりから逆に再生する（長さは 2 倍）。終わらないタイムラインは `tween.endless` |
| `names<T: Lerp>(tl: tween::Timeline<T>)` | `list<str>` | トゥイーンに使っている名前の一覧（重複なし。最初に足した順。目印の名前は含まない） |

- `seq`・`par`・`stagger`・`cycle` に、終わらないタイムライン（終わらないトゥイーンを含むもの、`cycle_forever` したもの）を入れるのは、`seq` の最後の要素と、`par`・`stagger` の要素（ただし `cycle_forever` したものは除く）だけ。ほかは実行時エラー（`tween.endless`）。 <!-- rule: pkg-tween.timeline.endless -->
- 同じ名前を何度使ってもよい（時刻の違う、同じ値の別の動き）。目印の名前も、何度使ってもよい。 <!-- rule: pkg-tween.timeline.mark-names -->
- 目印の時刻は、トゥイーンの始まる時刻と同じに、`seq`・`stagger`・`cycle` で後ろへずれる。`mirror(tl)` は、各目印の写し（時刻 `2S − 時刻`）も足す。 <!-- rule: pkg-tween.timeline.mark-time -->
- `mirror(tl)`：`tl` の長さを `S` とする。`tl` の要素のあとに、各要素の写し（始まる時刻は `2S − (始まる時刻 + トゥイーンの全体の長さ)`、逆に再生するもの（`flip` を反転したもの））を、元の要素と逆の順に足す。長さは `2S`。 <!-- rule: pkg-tween.timeline.mirror -->
- `get(name, t)`：`cycle_forever` したタイムラインでは、`t ≥ 0` のとき `t` を `t mod span` にする。名前が `name` の要素のうち、始まる時刻が `t` 以下で、いちばん遅いもの（同じ時刻なら後に足したもの）のトゥイーンの、`at(t − 始まる時刻)` を返す。そういう要素がなければ（`t` が最初の要素より前）、始まる時刻がいちばん早い要素のトゥイーンの、始まる前の値（`at(−1)`。`reverse` でなければ `start`）を返す。名前の要素が 1 つもなければ、実行時エラー（`tween.unknown_channel`）。 <!-- rule: pkg-tween.timeline.get -->
- `marks(t0, t1)`：`cycle_forever` したタイムラインでは、`span` ごとの繰り返しの目印をすべて数える（`at` は、繰り返しを足した時刻）。`t1 ≤ t0` なら空の `list`。巻き戻し（`t1 < t0`）で目印を数え直すときは、台本が `t0` を選び直す。 <!-- rule: pkg-tween.timeline.marks -->
- `seq`・`par`・`stagger` は、集めるブロック（[language の 8.1](../language/08-block-args.md)）で書ける（`items` に既定値はない。要素のないタイムラインは `wait(0.0)`）。ブロックの中では、`tween` の関数を `tween::` を付けずに書ける。 <!-- rule: pkg-tween.timeline.blocks -->
- コスト：`cycle_forever` したタイムラインの `marks` は、`t0` から `t1` までの繰り返し 1 回ごとに、目印の大きさ（1 つにつき、40 + 名前のバイト数）の合計 ÷ 16 を、`run` の仕事の量に足す（[host の 1.9](../host/01-execution/09-limits.md#19-実行の上限)）。`cycle` と `marks` の結果が `max_value_bytes` を超えるときは、全部を作らずに実行時エラー（`ValueTooLarge`）になる。目印のないタイムラインの `marks` と、トゥイーンも目印もないタイムライン（`wait` だけのもの）の `cycle` は、回数によらずすぐに終わる。 <!-- rule: pkg-tween.timeline.cost -->

## 旧い関数

| 旧い関数 | 新しい書き方 |
| --- | --- |
| `tween::lerp` | `Lerp` のメソッド `a.lerp(b, x)`（点・色も同じ） |

## ホスト（Rust）

ホストは、トゥイーン・タイムラインを、VM を動かさずに Rust から評価し、`serde` で保存できる。

- 型は `yomi_std::tween::{Ease, Timing, Track<T>, Timeline<T>, Layout, Mark, Player<A>, TweenError}` と、トレイト `yomi_std::tween::Lerp`（`serde` で保存できる）。組み立ては台本と同じ名前のメソッド（`Track::from(0.0).to(1.0, 0.5, Ease::OutBack)?.yoyo()`・`Timeline::seq(vec![…])?`）で、規則を破れば `TweenError`（`code()` が台本のエラーコード）。`Lerp` は `f64`・`i64`・`Fixed`・`geom::Vec2`・`geom::Rect`・`color::Color`・`color::Matrix` が実装し、ホストの型にも実装できる。計算は台本と同じ（同じ時刻なら、同じ値）。 <!-- rule: pkg-tween.rust.types -->
- 台本の `tween::Track<T>`・`tween::Timeline<T>` の値は、コマンドの引数として受け取ると、Rust の `Track<T>`・`Timeline<T>` に変わる（コマンドの型は `tween::Track<float>` など。[host の 2.5](../host/02-registry.md#25-rust-の型と-yomi-の型の対応) のソースの型。`std::tween` を先に登録する。戻り値にも使える。Rust の型の決まりを満たさない値（直接作った値）は受け取らず、コマンドのエラー `core.bad_args`。`T` が Rust の `Lerp` と値の変換を持つ型のとき。台本の `struct` に `impl Lerp` を書いた型は、Rust の側に同じ `Lerp` がないので、受け取れない）。`Ease` は、`FromStr`・`Display` で「イージングの名前」と行き来できる。 <!-- rule: pkg-tween.rust.conversion -->
- `Player<A>` は、トゥイーン（`Player<Track<T>>`）またはタイムライン（`Player<Timeline<T>>`）と経過時間を持つ：`advance(dt)` で進め、`value()`（タイムラインは `get(name)`）で今の値、`finished()` で終わったか、`advance_marks(dt)` で進めて通った目印。経過時間も `serde` で保存する（セーブ・巻き戻しで、同じ位置に戻す）。 <!-- rule: pkg-tween.rust.player -->

## エラーコード

コマンドの実行時エラーは、コード（`パッケージ名.エラー名`）と、名前つきの引数を持つ（[packages/math.md](math.md) の「エラーコード」と同じ形）。

| コード | 引数 | 意味 |
| --- | --- | --- |
| `tween.negative_time` | `command`, `arg`, `value` | 長さ・時間（`secs`・`step`）が負 |
| `tween.bad_count` | `command`, `n` | 繰り返しの回数が 1 未満 |
| `tween.bad_ease` | `command`, `ease` | `CubicBezier` の `x1`・`x2` が 0〜1 の外、`Steps` の数が 1 未満 |
| `tween.endless` | `command` | 終わらないトゥイーン・タイムラインの長さを求めた、置けない場所に置いた、または、長さ 0 のタイムラインを `cycle_forever` した |
| `tween.unknown_channel` | `name` | `get` の名前の要素がない |
