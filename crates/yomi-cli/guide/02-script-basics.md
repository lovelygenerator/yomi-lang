# 02 台本の基本

承認フローの台本に出てくる書き方を、小さな例で順に見ます。ここの例は、どれもそのまま `yomi check` に通ります。細かい決まりは、仕様書（[language/](../spec/language/01-lexical.md)）にあります。

## ファイルの種類

ファイル名で、書ける構文が決まります。

- `名前.yomi`：コア言語。変数・型・関数・ラベル・コマンド（`@`）・`choice` など、言語の本体だけを書きます。
- `名前.script.yomi`：台本DSL。コア言語に加えて、台本DSLの構文（素の行・引用行（`名前「本文」`、英語なら `name "text"`）・行末の安定 ID・`「」`（英語なら `"…"`）で書く選択肢・`jump`）を書けます。

コア言語のファイルでは、呼び出しの文に `@` を付けなくても構いません（`heal(&mut hero, 30)`・`hero.give("薬草")`。Rust と同じ書き方です）。ただし、止まるコマンド（`@ui::say(…)`・`@flow::wait(1)` など）は、止まる場所が見えるように `@` を付けて書きます（付けないと警告 `stop_call_without_at`。`yomi fmt`・`yomi fix` が付けます）。台本DSLのファイルでは、`@` のない行は素の行になるので、`@` を付けます（`@heal(&mut hero, 30)`・`@assert(hero.hp > 0)`）。

どちらも、モジュール名はファイル名の最初の `.` より前です（`intro.script.yomi` は `intro`）。モジュール名（ディレクトリの名前も）には、予約語（`label` など）は使えません（エラー `invalid_module_name`）。モジュールの中では、自分のモジュール名は書かず、名前だけで書きます（`score`・`jump back`）。自分のモジュールを指すことをはっきり書くときは `self::score` のように `self::` を付けます（`main` の中の `main::score` はエラー `own_module_path` で、`yomi fix` で直せます）。`fixed.yomi` のように組み込みの型と同じ名前のモジュールも作れます。その中の `fixed::MAX` は組み込みの型を指し、ほかのファイルからは `use fixed as fx` のように別名を付けて使います（別名なしはエラー `import_hides_builtin_type`）。コア言語のファイルに台本DSLの構文を書くと、エラー `script_syntax_in_core` になります。この章の例のうち、素の行や引用行を使うものは台本DSL（`.script.yomi`）として書いています。

## ラベルと `jump`

台本は、`label` の集まりです。`jump` で別のラベルへ移り、`end` で終わります。`jump` で移ると、いまのラベルの `let` の変数は捨てられます。`jump` は台本DSLの構文で、コア言語のファイルでは `call` でほかのラベルへ移ります。

```yomi script
label start {
    宿屋の主人が、にこやかに迎えてくれた。
    jump room
}

label room {
    部屋は静かだった。
    end
}
```

## 変数

変数は 3 種類です。

| 書き方 | 寿命 |
| --- | --- |
| `save var 名前: 型 = 値` | 台本の全体。**セーブに入る** |
| `persistent var 名前: 型 = 値` | 全セーブで共通。別のデータ（永続データ）に入る |
| `let 名前 = 値` | そのラベルの中だけ。`jump` で捨てられる |

`let` の変数は書き換えられません（Rust と同じです）。書き換える変数は `let mut 名前 = 値` と宣言します。引数・`for` の変数も同じで、書き換えるものに `mut` を付けます（`fn f(mut n: int)`・`for mut x in xs`）。`mut` を付け忘れるとエラー、付けたのに書き換えないと警告になり、`yomi fix` でまとめて直せます。同じ名前の `let` を書き直すと、前の変数を隠して新しい変数になります（`let hp = "${hp}"` のように型を変えてもよい。保存する変数 `save var` は隠せません）。

文字列の中の `${式}` は、値を埋め込みます。

```yomi script
save var gold: int = 100
persistent var visits: int = 0

label start {
    let name = "旅人"
    visits += 1
    gold -= 30
    ${name}は、残りの所持金${gold}ゴールドを数えた。
    end
}
```

承認フローが、申請（`request`）と金額（`amount`）を `save var` に置いているのは、承認を待つあいだに、`jump` でラベルをまたぎ、セーブされるからです。`let` の変数は、`jump` で消えます。

## 型・`Option`・`match`・`enum`

型は静的で、`int`（`i64`）・`float`（`f64`）・`fixed`（固定小数点。どの環境でも同じ結果になる座標や速度に）・`bool`・`char`（1 文字）・`str`・`list<T>`・`map<K, V>`・`Option<T>`・タプル `(T, U)` と、自分で宣言する `struct`・`enum` があります。`int` と `i64`、`float` と `f64` は同じ型で、どちらの名前でも書けます。長い型には `type Handler = fn(int) -> int` で別名を付けられます。空の `[]`・`map {}`・`None` を入れる `let` の型は、後の行の使い方から決まるので、書かなくてかまいません（`let mut names = []` のあとに `names.push("剣")` とすると `list<str>`）。`null` はありません。ないかもしれない値は `Option<T>`（`Some(x)` か `None`）で、`match` で取り出します。

`float` と `fixed` の使い分け：1 台の中で動かし、その中でセーブ・再開するだけなら `float` で足ります（同じ版の Yomi なら、`float` も環境によらず同じ結果です）。`fixed` が要るのは、別の機械や別の版の Yomi の間で結果を比べるときです（入力だけを送り合う対戦、別の端末で再生するリプレイ、状態のハッシュの比べ）。`fixed` の計算は整数だけなので、`float` の数学の関数（`sin` など。`libm` の実装で値が決まります）と違い、版をまたいでも値が変わりません。倍精度の浮動小数の命令を持たないマイコンでも、整数の命令で計算します。座標・角度・乱数・ノイズには `geom::FxVec2`・`geom::Angle`・`rand::between`・`noise::perlin2` があります。小数に接尾辞 `fx` を付けると（`1.5fx`）、型を書かなくても `fixed` になります。補間の割合も `a.lerp(b, 0.25fx)` で `fixed` のまま渡せます（`lerp`・`noise::perlin2` などは、`float` と `fixed` で同じ名前です）。

`char` は Rust と同じく、Unicode のスカラー値 1 つです（`'a'`・`'あ'`・`'\n'`）。`s.chars()` は `char` を 1 つずつ返し、`is_alphabetic`・`to_digit`・`to_ascii_uppercase` などのメソッドと、`'a'..='z'` の範囲のパターンが使えます。コードポイントは `to_int(c)`、逆は `char::from_u32(n)` です（Yomi に `as` はありません）。画面に見える 1 文字（`"👍🏽"` は `char` 2 つ）を数える・取り出すときは、`s.graphemes()` を使います。

文字列の長さと位置は、Rust と同じく UTF-8 のバイトで数えます（`"あい".len()` は 6）。`s.find("=")` の位置で `s[..i]`・`s[i + 1..]` と切り出せます。文字の途中で切ると実行時エラーです。画面の文字で数えるときは `s.graphemes().count()` か、`std::text` の `text::len`・`text::find` を使います。前の版で書いた台本は、`yomi fix --migrate` を一度かけると、同じ働きの書き方に直ります。

```yomi
fn initials(name: str) -> str {
    let mut out = ""
    for c in name.chars() {
        match c {
            'A'..='Z' => out.push(c),
            _ => {}
        }
    }
    out
}
```

```yomi script
enum Mood { Good, Bad }

fn mood_of(level: int) -> Mood {
    if level >= 3 {
        Mood::Good
    } else {
        Mood::Bad
    }
}

label start {
    let found: Option<int> = Some(3)
    match found {
        Some(n) => {
            見つかった：${n}
        }
        None => {
            見つからなかった。
        }
    }
    match mood_of(5) {
        Good => {
            機嫌がよさそうだ。
        }
        Bad => {
            機嫌が悪そうだ。
        }
    }
    end
}
```

`fn` は、Rust と同じく、本体の最後の行の式（行末に `;` を付けない）が戻り値になります。最後が `if … else`・`match` なら、各分岐の最後の行が値です。`return` でも返せます。

`match` は、すべての場合を書かないと、コンパイルエラーになります。承認フローの `json::get_int(request, "amount")` は `Option<int>` を返し、金額が読めない申請（`None`）を、`match` で必ず扱うことになります。

`enum` の値は `Mood::Good` と型の名前から書きますが、型が決まっている所（`Mood` の引数・`return`・型注釈のある `let`・`==` の相手など）では、`Good` と名前だけでも書けます（`fn mood_of` の `Mood::Good` は `Good` とも書けます）。同じ名前の変数などがあれば、そちらが優先します。

`struct` の値は `型 { フィールド: 値 }` で作ります。最後に `..元の値` を書くと、書かなかったフィールドを元の値から取ります（`Quest { done: true, ..q }`）。フィールドの名前には、`end`・`label` などの予約語も使えます。ほかの名前に予約語を使うときは、Rust と同じ生の識別子 `r#jump` で書きます（`fn r#jump(…)` は、`r#jump(…)`・`body::jump(…)` で呼べます）。

## 定数・式の `if` と `match`・パターン

`const` は、モジュールの最上位に書く定数です。右辺は、リテラル・ほかの `const`（とそのフィールド）・演算・`color::hex("#3366ff")` のような定数のコマンドなどの定数式で、型は省けます。セーブには入りません。

`if` と `match` は、`let` の右辺などの式の位置にも書けます。分岐の中身は「文の並び＋最後の式」で、最後の式が値になります。式の `if` には `else` が要ります。値の代わりに、`return`・`break`・`continue`・`end`・`jump` で抜ける分岐も書けます（`let n = match r { Ok(n) => n, Err(e) => return "失敗：${e}" }`）。残りの分岐の値が、式の値になります。

`match` のパターンは、入れ子（`Some(Item(n, _))`）・条件つき（`パターン if 条件`）・構造体（`Quest { done: true, name }`。書かないフィールドは何でもよい）・いずれか（`A | B`）・list（`[first, rest @ ..]`・`[]`）・束縛（`n @ 1..=5`）を書けます。

文の `if`・`else`・`while`・`for`・`each` の本体は、短ければ 1 行に書けます（`if hp <= 0 { hp = 0; jump game_over }`・`} else { hp -= 1 }`）。文は `;` で区切ります。その行の中で閉じるなら、入れ子の `if`・`for`・`match` なども書けます（`choice` と `select` は、いつも複数行に書きます）。選択肢の 1 行のブロックも同じです。

```yomi script
const MAX_HP = 100
const HALF = MAX_HP / 2

enum Reward { Gold(int), Item(str), Nothing }
struct Quest { name: str, done: bool, reward: Reward }

fn summary(q: Quest) -> str {
    return match q {
        Quest { done: false, name } => "${name}：未達成"
        Quest { reward: Gold(n), name } if n >= 100 => "${name}：大金 ${n}"
        Quest { reward: Gold(_) | Nothing, name } => "${name}：達成"
        Quest { reward: Item(it), name } => {
            let text = "${name}：${it}"
            text
        }
    }
}

label start {
    let hp = 30
    let state = if hp < HALF { "弱っている" } else { "元気" }
    ${state}
    ${summary(Quest { name: "薬草集め", done: true, reward: Reward::Item("薬") })}
    end
}
```

フィールドには既定値を書けます（`struct Timer { left: int = 0, looping: bool = false }`）。リテラルの最後に `..` だけを書くと、書かなかったフィールドが既定値になります（`Timer { left: 60, .. }`）。`..式` と書けば、ほかの値から取ります（`Timer { left: 60, ..t }`）。どちらも `save var` の初期値に書けます。フィールドと同じ名前の変数があれば、名前だけを書けます（`Timer { left, .. }` は `Timer { left: left, .. }` と同じ）。

`impl Display for Money { fn fmt(self) -> str { … } }` と書くと、`${m}` や `m.to_string()` がその文字列になります（`list` の中などでも）。

トレイトには `self` を取らない関連関数も書けます（`fn make() -> Self`）。`Point::make()` や、制約を付けた型引数から `T::make()` と呼びます。組み込みのトレイト `Default` で、型の既定の値を作れます（`int::default()` は `0`、`fresh<T: Default>() -> T` の中の `T::default()`）。すべてのフィールドに既定値がある struct は、`impl` を書かずに `Default` を持ちます（`Timer::default()` は `Timer { .. }`）。

`enum` のバリアントにも、名前つきのフィールドを持たせられます（`enum Msg { Move { x: int, y: int = 0 }, Quit }`）。値は `Msg::Move { x: 1, y: 2 }`、パターンは `Move { x, y: 0 }` と、struct と同じに書きます。

`const fn` と宣言した `fn` は、定数式の中で呼べます（`const START: Timer = after(60)`・`save var t: Timer = Timer::every(30)`）。値はコンパイルのときに計算します。本体では、`const fn` でない `fn`・定数でないコマンド・`random`・モジュール変数などは使えません。

## タプル

`(int, str)` は、名前を付けずに値を組にする型です。値は `(1, "a")` と書きます。要素は 0〜12 個です。1 要素は `(x,)` と `,` を付けて書き、要素なしの `()` は戻り値のない `fn` の戻り値と同じ型です（`Result<(), str>` などに使います）。`p.0`・`p.1` で取り出し、`p.0 = 値` で代入できます。`let (a, b) = p`・`for (n, s) in ps`・ラムダ式の引数 `|(n, _)|`・`match` のパターンで分解できます。同じ変数に `.番号` を 3 か所以上書くと警告が出ます。そのときは分解するか、`struct` にします。

```yomi script
fn min_max(xs: list<int>) -> (int, int) {
    let mut lo = xs[0]
    let mut hi = xs[0]
    for x in xs {
        if x < lo { lo = x }
        if x > hi { hi = x }
    }
    return (lo, hi)
}

label start {
    let (lo, hi) = min_max([3, 9, 1])
    ${lo}〜${hi}
    let scores = [("アオ", 30), ("ミドリ", 50)]
    for (name, score) in scores {
        ${name}：${score}
    }
    let total = scores.map(|(_, s)| s).sum()
    合計 ${total}
    end
}
```

## `fn` と `call`

`fn` は、計算のための関数です。停止点を含められません。承認フローの `approver_for` が、これです。

停止点を含む流れは、ラベルに引数と戻り値をつけて、`call` で呼びます。呼び出し元へ戻れるので、`jump` と違って、呼び出し元の `let` は残ります。

```yomi script
label start {
    let ok = call pay(30)
    if ok {
        支払いを済ませた。
    }
    end
}

label pay(price: int) -> bool {
    if price > 50 {
        return false
    }
    return true
}
```

ラベルは値としても持てます。型は `label(引数の型) -> 戻り値の型` です。人物ごとの会話を表に持たせると、`match` で書き分けずに呼べます。

```yomi
struct Npc { name: str, talk: label(int) }

label elder(favor: int) { @ui::say("よく来た（${favor}）"); return }
label smith(favor: int) { @ui::say("いらっしゃい（${favor}）"); return }

const NPCS: list<Npc> = [
    Npc { name: "長老", talk: elder },
    Npc { name: "鍛冶屋", talk: smith },
]

label start {
    for npc in NPCS {
        call npc.talk(3)
    }
    end
}
```

`fn` は Rust と同じ書き方ができます。本体は 1 行にも書けます。関数やブロックの中にも `fn` と `use` を書けて、そのブロックの中から使えます。コメントは `//` のほかに `/* */` も書けて、`///` と `//!` は LSP の hover に出る説明になります。文字列は、行をまたいで書けます。

```yomi
/// 合計点。hover に出る
fn total(xs: &list<int>) -> int {
    /* 入れ子の関数。外の変数は捕捉しない */
    fn add(a: int, b: int) -> int { a + b }
    xs.iter().fold(0, add)
}

fn report(xs: &list<int>) -> str {
    let half = |x: int| -> Option<int> {
        let n = if x % 2 == 0 { Some(x / 2) } else { None }?;
        Some(n)
    };
    "合計 ${total(xs)}
半分 ${half(total(xs))}"
}
```

ラムダ式の中の `?` は、ラムダ式から返ります。

## 書き換える引数（`&mut`）

値はコピーで渡るので、ふつうの引数を `fn` の中で変えても、呼び出し元は変わりません。呼び出し元の変数を `fn` に変えさせたいときは、引数を `&mut 型` にして、呼び出しで `&mut 変数` を渡します。フィールドや要素（`&mut party[0]`）も渡せます。メソッドの形（`hero.heal(5)`）では、`&mut` を書かずに受け手が渡ります。

```yomi
struct Hero {
    hp: int,
    items: list<str>,
}

fn heal(h: &mut Hero, n: int) {
    h.hp = (h.hp + n).min(100)
}

fn give(h: &mut Hero, item: str) {
    h.items.push(item)
}

label start {
    let mut hero = Hero { hp: 40, items: [] }
    @heal(&mut hero, 30)
    @hero.give("薬草")
    let mut party = [hero, hero]
    @heal(&mut party[1], 50)
    end
}
```

1 つの呼び出しで、重なる場所（`&mut a` と `&mut a.hp` など）を 2 回渡すことはできません。

`list` や `map` の要素、`Option` や `enum` の中身を書き換えるときは、`for`・`if let`・`while let`・`match` の先頭に `&mut 場所` と書きます。束縛した名前への書き込みが、そのまま元に入ります（Rust と違い `*` は付けません）。

```yomi
struct Enemy { hp: int, stun: Option<int> }

fn step(enemies: &mut list<Enemy>) {
    for e in &mut enemies {
        e.hp -= 1
        if let Some(t) = &mut e.stun {
            t -= 1
        }
    }
    enemies.retain(|e| e.hp > 0)
}
```

- 本体では止まれません（`@ui::say` や `call`。`stop_in_mut_head`）。止まる処理は本体の外に出します。
- `for` の本体では、回している `list` そのものを変えられません（`mut_ref_conflict`）。`match &mut st { … }` の中で次の状態を `st = …` と入れるのは、その後に束縛した名前を使わなければ書けます。
- `for mut e in enemies` は写しを書き換えるだけで、元は変わりません（警告 `lost_update`）。

## list のメソッドと Option の書き方

`list` には、関数を受け取るメソッド（`map`・`filter`・`find`・`min_by_key`・`sum` など）があり、ラムダ式（`|x| 式`）を渡せます。本体が長いときは `|x| { let y = x + 1; y * 2 }` や、`|x| {` で行を終えて複数行のブロックにできます（最後の式が値、`return` はラムダ式から返ります）。並べ替えは、キーで比べる `xs.sort_by_key(|u| u.hp)` か、2 つを比べる `xs.sort_by(|a, b| b.hp.cmp(a.hp))`（降順）と書き、受け手をその場で並べ替えます（Rust と同じ。`sort`・`reverse`・`dedup` も同じ）。元を変えずに新しい `list` がほしいときは `sorted`・`sorted_by_key`・`sorted_by`・`reversed` を使います。続けて書いたメソッドは、途中の `list` を作らずに、1 つのループで実行されます。ほかに、取り出し（`first`・`last`・`get`・`position`）、切り出し（`take`・`skip`・`take_while`・`chunks`・`windows`）、組（`enumerate`・`zip`・`partition`）、集計（`group_by`・`unique`・`min`・`max`）などがあります。列を変えるメソッド（`push`・`extend`・`retain`・`pop` など）は受け手を書き換えるので、受け手は変数・フィールド・要素にします。`pop`・`remove` が返す値は、`let x = xs.pop()` のように式の中で使えます。

`fn` は、第 1 引数の型の値から、`x.f()` の形でも呼べます（`item.describe()` は `describe(item)` と同じ）。Yomi に null はなく、値がないことは `Option` で表します。`Option` には、`unwrap_or`・`map` などのメソッドがあります。既定の値を作るのが重いときは、値がないときだけ呼ばれる `unwrap_or_else(|| …)` を使います。数にも、`x.min(y)`・`x.max(y)`・`x.clamp(0, 10)`・`x.abs()`・`x.round()`、負の数でも 0 以上の余りを返す `i.rem_euclid(n)`、あふれを `None` にする `hp.checked_add(n)`・上限で止める `gold.saturating_add(n)` などのメソッドがあります（`min` などを自分で書く必要はありません。一覧は仕様書の [12.1](../spec/language/12-builtins/01-numbers.md)）。文字列にも、`s.len()`・`s.contains("x")`・`s.split(",")`・`s.lines()`・`s.trim()` などのメソッドがあり、文字列の `list` は `parts.join(", ")` でつなげます（長さは UTF-8 のバイトで数えます）。ループで文字列を組み立てるときは、`s = "${s}${x}"` でなく `s.push_str(x)` と書きます（`${}` は毎回全体を写します）。`match` のほかに、次の書き方でも取り出せます。

| 書き方 | 意味 |
| --- | --- |
| `e?` | `None` なら、囲んでいる `fn` から `None` を返す。`Option` を返す `fn` の中だけで使える |
| `if let Some(x) = e { … } else { … }` | 値があるときだけ、`x` を使う |
| `if let Some(x) = e && x > 0 { … }` | `let` とほかの条件を `&&` でつなぐ。前の `let` の `x` を、後ろの条件と本体で使える |
| `while let Some(x) = next() { … }` | 値があるあいだ繰り返す（`&&` でつなぐ形も書ける） |
| `let Some(x) = e else { … }` | 値がなければ、`else` のブロックで抜ける（`jump`・`end`・`return` など）。値があれば、続きで `x` を使える |

```yomi script
struct Item { name: str, price: int }

fn cheapest(items: list<Item>) -> Option<str> {
    let item = items.min_by_key(|x| x.price)?
    return Some(item.describe())
}

fn describe(item: Item) -> str {
    return "${item.name}（${item.price}ゴールド）"
}

label start {
    let items = [
        Item { name: "薬草", price: 30 },
        Item { name: "毒消し", price: 50 },
        Item { name: "地図", price: 120 },
    ]
    let total = items.filter(|x| x.price < 100).map(|x| x.price).sum()
    手ごろな品の合計は${total}ゴールドだ。
    if let Some(text) = cheapest(items) {
        いちばん安いのは${text}。
    } else {
        品物がない。
    }
    let Some(chart) = items.find(|x| x.name == "地図") else {
        地図は売り切れだった。
        end
    }
    ${chart.name}は${chart.price}ゴールド。
    let discount = items.find(|x| x.price > 200).map(|x| x.price / 2).unwrap_or(0)
    値引きは${discount}ゴールド。
    end
}
```

## 範囲・`loop`・反復子

`a..b` は `a` から `b` の手前まで、`a..=b` は `b` までの `int` の範囲です（型は `Range`）。`for i in 0..3` は `list` を作らずに数えます。`xs[1..3]` で `list` の一部を取り出せ（端を省いて `xs[2..]`・`xs[..n]` とも書けます）、`match` のパターンにも `1..=5`・`10..` と書けます。`list` が欲しいときは `(0..3).collect()` と書きます（`range(a, b)` は非推奨で、警告が出ます）。

`loop { … }` は、`break` で抜けるまで繰り返します。`'名前:` をループの前に付けると、`break '名前`・`continue '名前` で外側のループを抜けたり、次へ進んだりできます。値を受ける位置に書いた `loop` は式になり、`break 値` で値を返します（`let i = loop { … break i … }`。中に停止点は書けません）。

`xs.iter()`・`(0..10).iter()` は、遅延の反復子 `Iter<T>` を作ります。`map`・`filter`・`take` などは要素を作らずに段をつなぎ、`collect`・`sum`・`count`・`find` などや `for` で、初めて 1 つずつ流れます。途中で止める `take`・`find` と組み合わせると、要らない要素を計算しません。変数に入れた反復子は、Rust と同じく `it.next()`・`it.nth(n)` で進められ、`while let Some(x) = it.next() { … }` で 1 つずつ取り出せます（`find`・`any` なども、使った要素の後ろまで進めます）。反復子は `save var` に入れられません。重ねられる手順は 64 段までなので、ループの中で `it = it.chain(…)` のように重ね続けず、`list` に足します（[07 安全に動かす](07-running-safely.md)）。`list` のメソッドは、今までどおりその場で `list` を作ります。

```yomi script
label start {
    let mut total = 0
    for i in 1..=3 {
        total += i
    }
    合計は${total}。
    let mut n = 0
    loop {
        n += 1
        if n >= 3 { break }
    }
    ${n}回まわった。
    'outer: for y in 0..3 {
        for x in 0..3 {
            if x + y == 3 { break 'outer }
        }
    }
    let squares = (1..100).iter().map(|x| x * x).filter(|x| x % 2 == 1).take(3).collect()
    奇数の平方は${squares.len()}個：${squares[0]}・${squares[2]}。
    let rank = match total {
        0..=5 => "少ない",
        _ => "多い",
    }
    ${rank}。
    end
}
```

## ブロック引数

呼び出しの `( )` の後ろに `{ … }` を書くと、その中身が最後の引数になります。最後の引数の型で、意味が決まります。

- `list<T>` なら**集めるブロック**です。中の式の行の値を、上から順に集めた `list` を渡します。`for`・`if` の中の行も集めます。`T` を定義したモジュールの関数は、モジュール名を付けずに書けます。
- 関数の型なら**関数のブロック**です。`{ x, y =>` で引数を受け、最後の行が値になります。ラムダ式と同じく、中では止まれません。

ブロックの中の行は、素の行にはなりません（式として読みます）。集めるブロックは呼び出し元のコードとして動くので、ラベルの中なら `choice` などで止まれます（`let`・代入の右辺の全体か、`@` の文に書いたとき）。

```yomi script
struct Step { text: str, cost: int }

fn route(name: str, steps: list<Step>) -> str {
    let total = steps.map(|s| s.cost).sum()
    return "${name}：${steps.len()}か所・${total}歩"
}

label start {
    let rest = true
    let plan = route("森の道") {
        Step { text: "入口", cost: 3 }
        for k in 0..2 {
            Step { text: "分かれ道${k}", cost: 5 }
        }
        choice {
            「近道」   => Step { text: "崖", cost: 2 }
            「回り道」 => Step { text: "川", cost: 8 }
        }
        if rest {
            Step { text: "休憩所", cost: 1 }
        }
    }
    ${plan}
    let longest = [3, 8, 5].fold(0) { best, x => if x > best { x } else { best } }
    いちばん長いのは${longest}歩。
    end
}
```

ほかにも、次の書き方があります。

- 任意の型の値を集めるときは、組み込み関数 `collect()` を使います（`let xs = collect() { … }`）。
- `..xs` の行は、列 `xs` の要素をすべて集めます。
- 台本DSLのファイルなら、集めるブロックの中に引用行も書けます。引用行は止まるだけで、値は集めません（止まれる位置は上と同じです）。
- 関数のブロックの最後に、`else` のある `if` や `match` を文の形で書くと、その値がブロックの値になります。
- `if`・`while`・`for`・`match` の条件では、1 行で閉じるブロック引数のすぐ後ろに本体の `{` が続くなら、そのまま書けます。複数行にするときは、呼び出しを `( )` で囲みます。
- ほかに引数がなければ、`( )` を省けます（`column { … }`・`xs.map { x => x * 2 }`）。名前が型なら struct のリテラル、`fn` ならブロック引数として読みます。条件の中では省けません。台本DSLのファイルで文として書くときは `@column { … }` と書きます。

```yomi script
identity 案内人 = "あんないにん"

label start {
    let found = ["地図", "鍵"]
    let bag = collect() {
        "剣"
        ..found
        案内人「荷物をまとめました」
    }
    let sizes = [1, 5, 9].map() { n =>
        if n > 6 {
            "大"
        } else {
            "小"
        }
    }
    持ち物は${bag}、大きさは${sizes}。
    if bag.any() { b => b == "鍵" } {
        鍵がある。
    }
    end
}
```

## ブロックを受け取るラベル

宣言に `yields` を書いたラベルは、呼び出し元から**ブロック**を受け取ります。ラベルの中の `yield` が、呼び出し元のブロックを実行します。暗転してから会話を流して明転する、のように、前後の処理で呼び出し元の止まる処理を包むときに使います。

- ブロックは呼び出し元のコードです。呼び出し元の変数を読み書きでき、引用行・`choice`・`call` で止まれます。セーブもできます。
- `yields(型, …)` と `yield(値, …)` で値を渡し、ブロックは `{ 名前, … =>` で受け取ります。
- ブロックの中には `jump`・`return` と、外のループへの `break`・`continue` を書けません。

```yomi script
identity 案内人 = "あんないにん"

label scene(title: str) yields {
    「── ${title} ──」
    yield
    「── 場面の終わり ──」
}

label each_name(names: list<str>) yields(str) {
    for n in names {
        yield(n)
    }
}

label start {
    let mut met = 0
    call scene("夜の森") {
        案内人「足もとに気をつけて」
        call each_name(["ミナ", "ソラ"]) { name =>
            「${name}が来た」
            met += 1
        }
    }
    ${met}人と会った。
    end
}
```

## `Result`・型引数・`pub`

失敗の理由を返すときは `Result<T, E>`（`Ok(値)` か `Err(理由)`）を使います。`Result` を返す `fn` の中では、`e?` で、失敗をそのまま呼び出し元へ返せます。

`fn`・`struct`・`enum` は型引数を持てます（`fn first<T>(xs: list<T>) -> Option<T>`・`struct Slot<T> { item: T, count: int }`）。型は、呼び出しの引数や、フィールドの値から決まります。Rust と同じく `::<型>` で明示もできます（`first::<int>([])`・`"42".parse::<int>()`・`Vec::<str>::new()`）。型引数の値を `==` で比べる・並べ替える・`map` のキーにするときは、制約 `Eq`・`Ord`・`Key` を付けます（`fn has<T: Eq>(…)`）。

宣言は、そのモジュールと、その下のモジュール（`story` に対する `story::ch1`）の中だけで使えます（非公開）。ほかのモジュールから使う宣言には、前に `pub` を書きます（Rust と同じです）。台本DSLのファイルのラベルだけは、`pub` がなくても、ほかの台本から `jump`・`call` できます。struct のフィールドと固有の `impl` の `fn` も、`pub` を付けたものだけが、ほかのモジュールから使えます。使えるところをクレートの中に限るときは、Rust と同じく `pub(crate)` と書きます。ほかのモジュールの項目は、`use inner::Item` で 1 つずつ名前だけで使えます。`pub use inner::Item` と書くと、そのモジュールから再公開され、ほかのモジュールは `facade::Item` と書けます（`pub` のない `use` で入れた名前は、そのモジュールの外へは渡りません）。モジュール・パッケージ・バリアントも `pub use inner`・`pub use colors::Color::Red` で再公開でき、ほかのモジュールは `facade::inner::f()`（`use facade::inner` のあとは `inner::f()`）、`facade::Red` と書けます。式の中では、`story::ch1::f()` のように、2 つ以上のモジュールをたどって書けます。`use std::text::len` でパッケージのコマンドを 1 つ名前だけで使え（`len(s)`）、`pub use std::text::len` や `pub use std::text::*` でパッケージのコマンドを、`pub use std::f64::consts::PI` で定数を再公開することもできます。再公開したパッケージも `facade::probe::get()` とたどれます。`use` は `fn` やラベルの本体の中にも書け、その名前はそのブロックの中だけで使えます（`use inner::f`・`use inner::*` も。値を返す `{ … }` やラムダ式のブロックの中にも書けます）。

```yomi script
enum QuestError { NotFound, Locked(str) }

fn find(name: str) -> Result<int, QuestError> {
    if name == "" {
        return Err(QuestError::NotFound)
    }
    if name == "扉" {
        return Err(QuestError::Locked("鍵がない"))
    }
    return Ok(3)
}

pub fn reward(name: str) -> Result<int, QuestError> {
    let level = find(name)?
    return Ok(level * 100)
}

fn first<T>(xs: list<T>) -> Option<T> {
    if xs.is_empty() {
        return None
    }
    return Some(xs[0])
}

struct Slot<T> {
    item: T,
    count: int,
}

fn has<T: Eq>(xs: list<T>, x: T) -> bool {
    return xs.any(|y| y == x)
}

label start {
    let text = match reward("扉") {
        Ok(gold) => "${gold} ゴールド"
        Err(Locked(why)) => "開かない：${why}"
        Err(NotFound) => "見つからない"
    }
    ${text}
    ${first(["薬草", "毒消し"])} ${reward("洞窟").unwrap_or(0)}
    let slot = Slot { item: "薬草", count: 3 }
    ${slot.item}×${slot.count} ${has(["剣", "盾"], "盾")}
    end
}
```

## 固有の `impl`

`impl 型 { … }` で、トレイトを介さずに、型にメソッドと関連関数を足せます。`self` を取る `fn` は `x.名前()` で、取らない `fn` は `型::名前()` で呼びます。本体の中の `Self` は、その型を指し、`match` のパターンにも書けます（`Self::Rare(n) => …`）。`pub` を付けない `fn` は、同じモジュールの中だけで使えます。書けるのは、型を宣言したモジュールだけです。

```yomi script
struct Hero {
    name: str,
    hp: int,
}

impl Hero {
    fn new(name: str) -> Self {
        return Self { name: name, hp: 10 }
    }
    fn caption(self) -> str {
        return "${self.name}（HP ${self.hp}）"
    }
}

label start {
    let hero = Hero::new("アリス")
    ${hero.caption()}
    end
}
```

## トレイト

`trait` で、型が持つメソッドの組を決め、`impl` で型ごとに実装します。本体を書いたメソッドは、既定の実装になります。実装は、型を宣言したモジュールか、トレイトを宣言したモジュールに書きます。

- `x.name()` のように呼べるのは、そのトレイトが自分のモジュールにあるか、トレイトのモジュールを `use` しているときです。
- 型引数の制約にもトレイトを書けます（`fn show<T: Describe>(x: T)`）。
- `dyn Describe` は、そのトレイトを実装したどの型の値も入る型です。種類の違う値を、1 つの `list` やセーブの変数に入れられます。`match` の型のパターン（`i: Item =>`）で、元の型に戻せます。
- `impl Eq` で `==` の意味を、`impl Ord`（`fn cmp(self, other: Self) -> Ordering`）で並べ替えの順と `<` などの比べ方を決められます。`str` と `bool` も `<` で比べられます。
- 演算子のトレイト（`Add`・`Sub`・`Mul`・`Div`・`Rem`・`Neg`、ビットの `BitAnd`・`BitOr`・`BitXor`・`Shl`・`Shr`・`Not`）を実装すると、自分の型に `+` や `|` などを使えます。`int` には、ビットの演算子（`&`・`|`・`^`・`<<`・`>>`・`!`）と、`0xFF`・`0b1010` のような書き方があります。`type Output = 型` で結果の型を決めます。右辺が別の型なら `impl Mul<float> for Vec2` と書きます。単項の `+` も `Pos` で決められます。`infix fn` で宣言した関数は、`a times b` のように中置で呼べます。関数の多重定義はありませんが、数（`int`・`float`・`fixed`）には `x.abs()`・`x.max(y)`・`x.sqrt()` などのメソッドがあり、型によらず同じ名前で使えます。
- Rust と同じく、親トレイト（`trait Solid: Shape`）、型引数を持つメソッド（`fn convert<U: Show>(&self, x: U) -> str`）、関連定数（`const MAX: int`。`T::MAX` で読む）、関連型（`type Item`。`Self::Item`・`T::Item`、制約は `T: Container<Item = int>`）を書けます。組み込みの `Iterator`（`type Item` と `fn next(&mut self) -> Option<Self::Item>`）を実装すると、自分の型を `for` で回し、`map`・`filter`・`collect` などを使えます。
- `impl Describe for Labeled by self.inner { … }` と書くと、`impl` に書かなかったメソッドを、フィールド `inner` の同じメソッドに任せられます（委譲。Kotlin と同じで、Rust にはありません）。書いたメソッドは、書いたほうが使われます。`Iterator` の `type Item` のような関連型も、書かなければフィールドの型のものを使います。引数の `Self` はフィールドを渡し、戻り値の `Self` は結果をフィールドに入れ直して包むので、`Eq`・`Ord`・`Add` などの演算子のトレイトも `impl Add for Meters by self.v {}` と任せられます。

```yomi script
trait Describe {
    fn name(self) -> str
    fn tag(self) -> str {
        return "[${self.name()}]"
    }
}

struct Item {
    title: str,
    price: int,
}

impl Describe for Item {
    fn name(self) -> str {
        return self.title
    }
}

impl Describe for int {
    fn name(self) -> str {
        return "${self} ゴールド"
    }
}

impl Ord for Item {
    fn cmp(self, other: Self) -> Ordering {
        if self.price < other.price {
            return Ordering::Less
        }
        if self.price > other.price {
            return Ordering::Greater
        }
        return Ordering::Equal
    }
}

struct Gold {
    n: int,
}

impl Add for Gold {
    type Output = Gold
    fn add(self, rhs: Gold) -> Gold {
        return Gold { n: self.n + rhs.n }
    }
}

label start {
    let sword = Item { title: "剣", price: 300 }
    let herb = Item { title: "薬草", price: 10 }
    let loot: list<dyn Describe> = [sword, 50]
    for x in loot {
        ${x.tag()}
    }
    let first = match loot[0] {
        i: Item => "道具の ${i.title}",
        _ => "ほか",
    }
    ${first} ${[sword, herb].sorted()[0].title}
    let purse = Gold { n: 50 } + Gold { n: 20 }
    ${purse.n} ${sword > herb}
    end
}
```

## 引用行と選択肢

`名前「本文」` は引用行（せりふ）、`choice { }` は選択肢です。英語の台本では、`"…"` でも書けます。`「」` は本文に含めて、`"` は含めずにホストへ渡します。どちらも、行末の安定 ID が差し替え表（翻訳）の鍵になります。

```yomi script
identity guide = "案内係"

label start {
    guide「ようこそ。」
    guide "Welcome!"
    choice {
        「話を聞く」 #listen => jump listen
        "Come back later" #leave => end
    }
}

label listen {
    guide「依頼は掲示板にあります。」
    end
}
```

**本文と選択肢の文には、`\n` などの改行のエスケープを書けません**（書くと `invalid_escape`）。本文で書けるエスケープは `\「` `\」` `\"` `\$` `\\` `\=` `\#` だけです。表示の上で改行したいときは、次のどちらかにします。

- **本文に `[br]` と書く**（推奨）：`「依頼を受ける[br]（報酬 100）」`。Yomi は `[br]` を解釈せず、そのままホストへ渡します。表示するホスト（またはパッケージ）が、`[br]` を改行に置き換えます。差し替え表の訳文でも、同じく `[br]` で書きます。
- **選択肢を式で書く**：`("依頼を受ける\n（報酬 100）")` のように、`"…"` 1 つだけでない式にすると、文字列リテラルの `\n` が使えます。ただし、式の選択肢は差し替え表の対象になりません（翻訳しない選択肢に使います）。

引用行を複数の行に分けて書いても、ソース上の改行と次の行の行頭の空白は取り除かれます（改行にはなりません）。

## 安定 ID

停止点にあたる行（本文・コマンドの行など）の終わりに、`#id` を付けられます。承認フローの `#waiting` や `#wait_decision` です。安定 ID は任意です。付けなくても、セーブから再開するときは、台本を書き換えたあとでも、停止した位置を探し当てます（[04 保存して再開する](04-save-and-resume.md)）。本文を大きく直す行や、待ち条件のように外から指したい行に付けると、その行に固定できます。手で付けなくても、`yomi assign-ids` が付けてくれます。

## コマンド

`@名前(引数)` は、コマンドの呼び出しです。コマンドは、Rust のホストが登録したもので、台本ができることは、登録されたコマンドだけです。承認フローの `@event::wait(...)` は、標準パッケージ `event` のコマンドで、ホストに値を返してもらうまで止まります（[05 外部イベントを待つ](05-waiting-for-events.md)）。標準パッケージを使うには、台本の先頭で `use std::event` のように書きます。

標準パッケージには、計算だけをする関数も多くあります。たとえば、`heap` は `list` で持つ優先度つきの待ち行列、`text` は表示幅での切り詰めや禁則処理つきの折り返しと `{名前}` のテンプレート、`rand` は系列を選べる混ぜ合わせ、`noise` は座標から決まるなめらかな値（パーリンノイズ）、`hash` は値の内容から決まるハッシュ（どの機械でも同じ）を返します。

```yomi
use std::heap
use std::noise
use std::rand
use std::text

fn quest_board(quests: list<(int, str)>) -> list<str> {
    let mut q = []
    for t in quests {
        @heap::push(&mut q, t)
    }
    let mut lines = []
    while let Some((_, name)) = heap::pop(&mut q) {
        lines.push(text::truncate(name, 12))
    }
    return lines
}

fn greeting(name: str, gold: int) -> list<str> {
    let s = text::fill("{name}さん、報酬の{gold}ゴールドです。宿屋で休んでいってください。", map { "name": name, "gold": gold.to_string() })
    return text::wrap(s, 20)
}

fn deal() -> list<str> {
    let mut deck = ["剣", "盾", "薬草", "鍵"]
    @rand::shuffle(&mut deck, stream: "deck")
    return deck
}

fn wind(t: float) -> float {
    return noise::fbm(t * 0.5, octaves: 3)
}
```

`text::wrap` は全角の文字を幅 2 と数え、`。` で行を始めないように折り返します。`rand::shuffle` に `stream` を渡すと、ほかの乱数と別の系列から引くので、山札を混ぜても戦闘の乱数の並びが変わりません。状態を受け取って返す `fn` でゲームの規則を書くときは、生成器を値として持つ `rand::Rng`（`rand::Rng::new(種)`）を状態に入れ、`s.rng.between(1, 6)` のように引きます。1 つの種から用途ごとの列を作るときは、写しを `jump()` で進めます。Rust の規則と同じ値を引くときは、`rng.next_bits().unsigned_rem(6)`（Rust の `rng.next_u64() % 6`）を使います。各パッケージの関数の一覧は、仕様書の `spec/packages/` にあります。

## 次へ

[03 Rust に組み込む](03-embedding.md)で、この台本を動かすホストを書きます。
