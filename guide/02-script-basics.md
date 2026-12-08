# 02 台本の基本

承認フローの台本に出てくる書き方を、小さな例で順に見ます。ここの例は、どれもそのまま `yomi check` に通ります。細かい決まりは、仕様書（[language/](../spec/language/01-lexical.md)）にあります。

## ファイルの種類

ファイル名で、書ける構文が決まります。

- `名前.yomi`：コア言語。変数・型・関数・ラベル・コマンド（`@`）・`choice` など、言語の本体だけを書きます。
- `名前.script.yomi`：台本。コア言語に加えて、台本の構文（素の行・引用行・行末の安定 ID・`「」` で書く選択肢）を書けます。

どちらも、モジュール名はファイル名の最初の `.` より前です（`intro.script.yomi` は `intro`）。コア言語のファイルに台本の構文を書くと、エラー `script_syntax_in_core` になります。この章の例のうち、素の行や引用行を使うものは台本（`.script.yomi`）として書いています。

## ラベルと `jump`

台本は、`label` の集まりです。`jump` で別のラベルへ移り、`end` で終わります。`jump` で移ると、いまのラベルの `let` の変数は捨てられます。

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

型は静的で、`int`・`float`・`fixed`（固定小数点。どの環境でも同じ結果になる座標や速度に）・`bool`・`str`・`list<T>`・`map<K, V>`・`Option<T>`・タプル `(T, U)` と、自分で宣言する `struct`・`enum` があります。`null` はありません。ないかもしれない値は `Option<T>`（`Some(x)` か `None`）で、`match` で取り出します。

```yomi script
enum Mood { Good, Bad }

fn mood_of(level: int) -> Mood {
    if level >= 3 {
        return Mood::Good
    }
    return Mood::Bad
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

`match` は、すべての場合を書かないと、コンパイルエラーになります。承認フローの `json::get_int(request, "amount")` は `Option<int>` を返し、金額が読めない申請（`None`）を、`match` で必ず扱うことになります。

`enum` の値は `Mood::Good` と型の名前から書きますが、型が決まっている所（`Mood` の引数・`return`・型注釈のある `let`・`==` の相手など）では、`Good` と名前だけでも書けます（`fn mood_of` の `return Good`）。同じ名前の変数などがあれば、そちらが優先します。

`struct` の値は `型 { フィールド: 値 }` で作ります。最後に `..元の値` を書くと、書かなかったフィールドを元の値から取ります（`Quest { done: true, ..q }`）。フィールドの名前には、`end`・`label` などの予約語も使えます。

## 定数・式の `if` と `match`・パターン

`const` は、モジュールの最上位に書く定数です。右辺は、リテラル・ほかの `const`・演算などの定数式で、型は省けます。セーブには入りません。

`if` と `match` は、`let` の右辺などの式の位置にも書けます。分岐の中身は「文の並び＋最後の式」で、最後の式が値になります。式の `if` には `else` が要ります。

`match` のパターンは、入れ子（`Some(Item(n, _))`）・条件つき（`パターン if 条件`）・構造体（`Quest { done: true, name }`。書かないフィールドは何でもよい）・いずれか（`A | B`）を書けます。

文の `if`・`else`・`while`・`for`・`each` の本体は、短ければ 1 行に書けます（`if hp <= 0 { hp = 0; jump game_over }`・`} else { hp -= 1 }`）。文は `;` で区切ります。選択肢の 1 行のブロックと同じく、入れ子の `if` などは書けません（複数行にします）。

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

## タプル

`(int, str)` は、名前を付けずに値を組にする型です。値は `(1, "a")` と書きます。要素は 2〜12 個で、`p.0`・`p.1` で取り出し、`p.0 = 値` で代入できます。`let (a, b) = p`・`for (n, s) in ps`・ラムダ式の引数 `|(n, _)|`・`match` のパターンで分解できます。同じ変数に `.番号` を 3 か所以上書くと警告が出ます。そのときは分解するか、`struct` にします。

```yomi script
fn min_max(xs: list<int>) -> (int, int) {
    let lo = xs[0]
    let hi = xs[0]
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
    let hero = Hero { hp: 40, items: [] }
    @heal(&mut hero, 30)
    @hero.give("薬草")
    let party = [hero, hero]
    @heal(&mut party[1], 50)
    end
}
```

`&mut` は `fn` とトレイトのメソッド（`&mut self`）の引数にだけ書けます。1 つの呼び出しで、重なる場所（`&mut a` と `&mut a.hp` など）を 2 回渡すことはできません。

## list のメソッドと Option の書き方

`list` には、関数を受け取るメソッド（`map`・`filter`・`find`・`min_by`・`sum` など）があり、ラムダ式（`|x| 式`）を渡せます。続けて書いたメソッドは、途中の `list` を作らずに、1 つのループで実行されます。ほかに、取り出し（`first`・`last`・`get`・`position`）、切り出し（`take`・`skip`・`take_while`・`chunks`・`windows`）、組（`enumerate`・`zip`・`partition`）、集計（`group_by`・`unique`・`min`・`max`）などがあります。列を変えるメソッド（`push`・`extend`・`retain`・`pop` など）は受け手を書き換えるので、受け手は変数・フィールド・要素にします。`pop`・`remove` が返す値は、`let x = xs.pop()` のように式の中で使えます。

`fn` は、第 1 引数の型の値から、`x.f()` の形でも呼べます（`item.describe()` は `describe(item)` と同じ）。`Option` には、`unwrap_or`・`map` などのメソッドがあります。数にも、`x.abs()`・`x.clamp(0, 10)`・`x.round()` などのメソッドがあります。`match` のほかに、次の書き方でも取り出せます。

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
    let item = items.min_by(|x| x.price)?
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
        for k in range(0, 2) {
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
- 台本のファイルなら、集めるブロックの中に引用行も書けます。引用行は止まるだけで、値は集めません（止まれる位置は上と同じです）。
- 関数のブロックの最後に、`else` のある `if` や `match` を文の形で書くと、その値がブロックの値になります。
- `if`・`while`・`for`・`match` の条件では、1 行で閉じるブロック引数のすぐ後ろに本体の `{` が続くなら、そのまま書けます。複数行にするときは、呼び出しを `( )` で囲みます。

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
    let met = 0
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

## `Result`・型引数・`private`

失敗の理由を返すときは `Result<T, E>`（`Ok(値)` か `Err(理由)`）を使います。`Result` を返す `fn` の中では、`e?` で、失敗をそのまま呼び出し元へ返せます。

`fn`・`struct`・`enum` は型引数を持てます（`fn first<T>(xs: list<T>) -> Option<T>`・`struct Slot<T> { item: T, count: int }`）。型は、呼び出しの引数や、フィールドの値から決まります。型引数の値を `==` で比べる・並べ替える・`map` のキーにするときは、制約 `Eq`・`Ord`・`Key` を付けます（`fn has<T: Eq>(…)`）。

宣言の前に `private` を書くと、ほかのモジュールからは使えなくなります。

```yomi script
enum QuestError { NotFound, Locked(str) }

private fn find(name: str) -> Result<int, QuestError> {
    if name == "" {
        return Err(QuestError::NotFound)
    }
    if name == "扉" {
        return Err(QuestError::Locked("鍵がない"))
    }
    return Ok(3)
}

fn reward(name: str) -> Result<int, QuestError> {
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

## トレイト

`trait` で、型が持つメソッドの組を決め、`impl` で型ごとに実装します。本体を書いたメソッドは、既定の実装になります。実装は、型を宣言したモジュールか、トレイトを宣言したモジュールに書きます。

- `x.name()` のように呼べるのは、そのトレイトが自分のモジュールにあるか、トレイトのモジュールを `use` しているときです。
- 型引数の制約にもトレイトを書けます（`fn show<T: Describe>(x: T)`）。
- `dyn Describe` は、そのトレイトを実装したどの型の値も入る型です。種類の違う値を、1 つの `list` やセーブの変数に入れられます。`match` の型のパターン（`i: Item =>`）で、元の型に戻せます。
- `impl Eq` で `==` の意味を、`impl Ord`（`fn cmp(self, other: Self) -> Ordering`）で並べ替えの順と `<` などの比べ方を決められます。`str` と `bool` も `<` で比べられます。
- 演算子のトレイト（`Add`・`Sub`・`Mul`・`Div`・`Rem`・`Neg`、ビットの `BitAnd`・`BitOr`・`BitXor`・`Shl`・`Shr`・`Not`）を実装すると、自分の型に `+` や `|` などを使えます。`int` には、ビットの演算子（`&`・`|`・`^`・`<<`・`>>`・`!`）と、`0xFF`・`0b1010` のような書き方があります。`type Output = 型` で結果の型を決めます。右辺が別の型なら `impl Mul<float> for Vec2` と書きます。単項の `+` も `Pos` で決められます。`infix fn` で宣言した関数は、`a times b` のように中置で呼べます。関数の多重定義はありませんが、数（`int`・`float`・`fixed`）には `x.abs()`・`x.max(y)`・`x.sqrt()` などのメソッドがあり、型によらず同じ名前で使えます。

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
    ${first} ${[sword, herb].sort()[0].title}
    let purse = Gold { n: 50 } + Gold { n: 20 }
    ${purse.n} ${sword > herb}
    end
}
```

## 安定 ID

停止点にあたる行（本文・コマンドの行など）の終わりに、`#id` を付けられます。承認フローの `#waiting` や `#wait_decision` です。安定 ID は任意です。付けなくても、セーブから再開するときは、台本を書き換えたあとでも、停止した位置を探し当てます（[04 保存して再開する](04-save-and-resume.md)）。本文を大きく直す行や、待ち条件のように外から指したい行に付けると、その行に固定できます。手で付けなくても、`yomi assign-ids` が付けてくれます。

## コマンド

`@名前(引数)` は、コマンドの呼び出しです。コマンドは、Rust のホストが登録したもので、台本ができることは、登録されたコマンドだけです。承認フローの `@event::wait(...)` は、標準パッケージ `event` のコマンドで、ホストに値を返してもらうまで止まります（[05 外部イベントを待つ](05-waiting-for-events.md)）。標準パッケージを使うには、台本の先頭で `use std::event` のように書きます。

## 次へ

[03 Rust に組み込む](03-embedding.md)で、この台本を動かすホストを書きます。
