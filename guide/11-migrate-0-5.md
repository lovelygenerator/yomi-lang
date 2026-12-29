# 11 0.4.0 から 0.5.0 へ移す

0.4.0 の台本とホストを 0.5.0 で動かすための手順です。0.5.0 から使い始める人は読まなくてかまいません。すべての変更は [`changelog/0.5.0.md`](https://github.com/lovelygenerator/yomi-lang/blob/main/changelog/0.5.0.md) の「Breaking」にあります。ここでは、多くのプロジェクトで要るものだけを、直す順に並べます。

## 先に決めること：動いているセーブ

**0.4.0 のセーブと永続データは、0.5.0 では読めません**（`Vm::load` は `unsupported_version` を返します）。形式を変換する道具はありません。遊んでいる途中のデータがあるなら、次のどちらかにします。

- 途中の実行を 0.4.0 で終わらせてから、0.5.0 に切り替える。
- 続きに要る値だけを移す。0.4.0 で作ったホストでセーブを読み、`Vm::get_var` で変数の値を取り出して、自分の形式で書き出します。0.5.0 のホストは、新しい `Vm` に `Vm::set_var` で入れます。止まっていた位置は移せないので、始めるラベルは台本の側で選びます。

0.5.0 以降で書いたセーブと永続データは、後の版の Yomi でも読めます。

凍結したスキーマ（`schema/vN.schema.yomi`）は `yomi schema freeze` で書き直します。

## 台本を移す

1. 台本をコミットして、いつでも戻せるようにします。
2. `yomi fix --migrate` を台本のディレクトリに **1 回だけ** 実行します。
3. 残ったエラーを、下の表を見て手で直します。
4. `yomi fix`（`--migrate` なし）をもう一度実行します。エラーが減ったことで、直せる箇所が増えることがあります。
5. `yomi check` が通ったら、`yomi test` で動きを確かめます。

```sh
yomi fix --migrate --diff scripts    # 書かずに、変わる行を見る
yomi fix --migrate scripts
yomi check scripts/main.script.yomi
```

`--migrate` を 1 回だけにするのは、`s.len()` のように、同じ書き方のまま意味が変わったものを書き換えるためです。0.5.0 の意味で新しく書いた `s.len()` も書き換えてしまいます。

### `yomi fix --migrate` が直すもの

| 0.4.0 | 0.5.0 | 理由 |
| --- | --- | --- |
| `let t = 0` のあとで `t += 1` | `let mut t = 0` | 書き換える名前には `mut` が要る（引数・`for`・パターンの名前も） |
| ほかのモジュールから使う `fn`・`struct`・フィールド・変数 | `pub fn` など | 宣言は、既定で非公開になった |
| `private fn` | `fn` | `private` はなくなった |
| `s.len()`・`s.chars()`・`s.find(x)` | `s.graphemes().count()`・`s.graphemes()`・`text::find(s, x)` | `len` と `find` は UTF-8 のバイト数、`chars` は `char` になった |
| `let ys = xs.sort()` | `let ys = xs.sorted()` | `sort`・`reverse` などは、その場で並べ替えて値を返さない |
| `main.yomi` の中の `main::score` | `score` か `self::score` | 自分のモジュールの名前は書かない |
| `use std::audio`・`std::image`・`std::screen` | `use present::audio` など | 別のクレート `yomi-present` に移った |
| コア言語の `ui::say("…")` の文 | `@ui::say("…")` | 止まる呼び出しには `@` を付ける（付けないと警告） |

### 手で直すもの

どれもコンパイルエラーになるので、見落とすことはありません。

| 0.4.0 | 0.5.0 |
| --- | --- |
| `name.yomi` に書いた `jump`・`once` | ファイルの名前を `name.script.yomi` にする（台本DSL の書き方になった） |
| `type`・`loop`・`spawn`・`defer`・`select`・`scope`・`pub` という名前 | 別の名前にする（予約語になった。フィールドとコマンドの名前には使える） |
| `gfx::rgb`・`gray`・`hex`・`with_alpha` など | `use std::color` を足して、`color::rgb` など |
| `gfx::hsv(200, …)`（色相が度） | `color::hsv(200.0.to_radians(), …)`（色相がラジアン） |
| `gfx::lerp_color(a, b, t)`・`geom::lerp(a, b, t)`・`tween::lerp(a, b, t)` | `a.lerp(b, t)` |
| `math::pi()`・`math::tau()`・`math::pi_fx()` | `float::PI`・`float::TAU`・`fixed::PI` |
| `tween::from(0).to(1.5, …)` | `tween::from(0.0).to(1.5, …)`（始めの値の型で動く） |
| 型の注釈の `tween::Timeline`・`tween::Track` | `tween::Timeline<float>`・`tween::Track<float>` |
| `rand::unit_fx()` | `let r: fixed = rand::unit()` |

### エラーにならずに変わるもの

次の 4 つは、エラーも警告も出ません。使っていれば、目で確かめてください。

- `max`・`max_by`・`max_by_key` は、同じ大きさの要素が並ぶとき、**最後**のものを返します（前は最初）。`min` は最初のままです。
- 台本DSL の、行の全体が `"…"` の行（`"Run!"`）は、話者のない引用行になり、`"` は本文から消えます。素の行のままにするには `\"Run!"` と書きます。
- 選択肢の `"…"` は、文字列の式ではなく本文です。翻訳表で差し替わります。
- `tween::from(20).to(40, …)` は、`int` の動きです（途中の値も整数）。小数で動かすには `from(20.0)` と書きます。

`range(0, 3)` は `0..3`、`m.has(k)` は `m.contains_key(k)`、`max_by(|x| …)` は `max_by_key(|x| …)` に改めます。前の書き方も動きますが、警告（`deprecated_builtin`）が出ます。

直した後の形を、1 つの台本にまとめると次のようになります。

```yomi
use std::color

pub struct Hero {
    pub name: str,
    pub hp:   int,
}

pub fn total(xs: list<int>) -> int {
    let mut sum = 0
    for x in xs {
        sum += x
    }
    return sum
}

pub fn hurt(h: &mut Hero, n: int) {
    h.hp -= n
}

pub fn letters(name: str) -> int {
    return name.graphemes().count()
}

pub fn paint(t: float) -> color::Color {
    return color::hsv(200.0.to_radians(), 0.6, 0.9).lerp(color::gray(0.1), t)
}

label start {
}
```

## ホスト（Rust）を移す

Rust 1.95 以上が要ります。コンパイルエラーに従って直せますが、先に `Cargo.toml` を合わせると早く済みます。

### `Cargo.toml`

`yomi-core` の一部は、使うときだけ有効にする feature になりました。

| 使うもの | feature |
| --- | --- |
| 宣言ファイル（`Registry::export_decls`・`from_decls`）・値の JSON（`value_from_json`） | `json` |
| `format_source` | `fmt` |
| `Repl`・`Vm::evaluate` | `repl` |
| `explore`・`Debugger`・安定 ID・スキーマの関数 | `dev` |
| エディタ向けの問い合わせ | `editor` |

`default-features = false` で使っているホストは、`std` を足します。`audio`・`image`・`screen` を使うホストは、`yomi-present` を依存に足し、`yomi_std::register_all` のあとで `yomi_present::register` を呼びます（`yomi-bevy` は自分で登録します）。

### コード

| 0.4.0 | 0.5.0 |
| --- | --- |
| `yomi_core::explore`・`Debugger`・`plan_ids`・`format_source`・`Repl`・`editor` など | `yomi_core::tools::explore`・`debug`・`ids`・`format`・`repl`・`editor` の下に移った |
| `Yield::Stop { command, args }` | `Yield::Stop { command, args, .. }`（フィールドが増えることがある） |
| `Value::Option(Some(v))`・`Value::Result(…)` を作る | `Value::some(v)`・`Value::none()`・`Value::ok(v)`・`Value::err(e)` |
| 同じものを読む | `get()`（`Option<&Value>`・`Result<&Value, &Value>`） |
| `list` の値の `list[0]`・`list.iter().map(Value::to_text)` | `list.get(0)`・`list.iter().map(\|v\| v.to_text())`（要素は値で返る） |
| `vm.history()` をスライスとして使う | `history.iter()`・`last()`・`to_vec()` |
| `vm.save_persistent()` | `vm.save_persistent()?` |
| `Clock` の `SystemTime` | `Timestamp`（`clock(SystemTime::now)` はそのまま書ける） |
| `yomi-runs` の `Handler`（引数が 4 つ） | `\|run: &RunId, stop: &Stop<'_>\|`（`stop.command`・`stop.args`・`stop.id`） |
| `yomi-std` の `LogRecord { … }` などを組み立てる | `LogRecord::new(…)` か `Default` |
| `#[derive(YomiType)]` の、`pub` のないフィールドを台本から使う | フィールドに `pub` を付ける（付けないと台本からは非公開） |
| 値の JSON の `Option`・`enum`・`map` | `serde_json` の既定の形になった（`null` か値、`"Name"` か `{"Name": …}`、オブジェクト） |

### 動きが変わったところ

- ロードで止まっていた位置に戻せないと、既定の `LoadPolicy::Strict` では `position_lost` のエラーです（前は、黙ってラベルの先頭から始めました）。先頭から始めてよいホストは、`Lenient` にします。
- `image::move` などを空の枠に使っても、台本は止まりません。`Vm::command_warnings` に警告が残ります。

セーブの仕組みは [04 章](04-save-and-resume.md)、ホストの書き方の全体は [03 章](03-embedding.md) にあります。
