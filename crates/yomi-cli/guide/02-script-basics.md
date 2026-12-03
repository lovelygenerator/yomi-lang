# 02 台本の基本

承認フローの台本に出てくる書き方を、小さな例で順に見ます。ここの例は、どれもそのまま `yomi check` に通ります。細かい決まりは、仕様書（[language/](../spec/language/01-lexical.md)）にあります。

## ラベルと `jump`

台本は、`label` の集まりです。`jump` で別のラベルへ移り、`end` で終わります。`jump` で移ると、いまのラベルの `let` の変数は捨てられます。

```yomi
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

```yomi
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

型は静的で、`int`・`float`・`bool`・`str`・`list<T>`・`map<K, V>`・`Option<T>` と、自分で宣言する `struct`・`enum` があります。`null` はありません。ないかもしれない値は `Option<T>`（`Some(x)` か `None`）で、`match` で取り出します。

```yomi
enum Mood { Good, Bad }

fn mood_of(level: int) -> Mood {
    if level >= 3 {
        return Mood.Good
    }
    return Mood.Bad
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

`match` は、すべての場合を書かないと、コンパイルエラーになります。承認フローの `json.get_int(request, "amount")` は `Option<int>` を返し、金額が読めない申請（`None`）を、`match` で必ず扱うことになります。

## 定数・式の `if` と `match`・パターン

`const` は、モジュールの最上位に書く定数です。右辺は、リテラル・ほかの `const`・演算などの定数式で、型は省けます。セーブには入りません。

`if` と `match` は、`let` の右辺などの式の位置にも書けます。分岐の中身は「文の並び＋最後の式」で、最後の式が値になります。式の `if` には `else` が要ります。

`match` のパターンは、入れ子（`Some(Item(n, _))`）・条件つき（`パターン if 条件`）・構造体（`Quest { done: true, name }`。書かないフィールドは何でもよい）・いずれか（`A | B`）を書けます。

```yomi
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
    ${summary(Quest { name: "薬草集め", done: true, reward: Reward.Item("薬") })}
    end
}
```

## `fn` と `call`

`fn` は、計算のための関数です。停止点を含められません。承認フローの `approver_for` が、これです。

停止点を含む流れは、ラベルに引数と戻り値をつけて、`call` で呼びます。呼び出し元へ戻れるので、`jump` と違って、呼び出し元の `let` は残ります。

```yomi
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

## list のメソッドと Option の書き方

`list` には、関数を受け取るメソッド（`map`・`filter`・`find`・`min_by`・`sum` など）があり、ラムダ式（`|x| 式`）を渡せます。続けて書いたメソッドは、途中の `list` を作らずに、1 つのループで実行されます。

`fn` は、第 1 引数の型の値から、`x.f()` の形でも呼べます（`item.describe()` は `describe(item)` と同じ）。`Option` には、`unwrap_or`・`map` などのメソッドがあります。`match` のほかに、次の書き方でも取り出せます。

| 書き方 | 意味 |
| --- | --- |
| `e?` | `None` なら、囲んでいる `fn` から `None` を返す。`Option` を返す `fn` の中だけで使える |
| `if let Some(x) = e { … } else { … }` | 値があるときだけ、`x` を使う |
| `let Some(x) = e else { … }` | 値がなければ、`else` のブロックで抜ける（`jump`・`end`・`return` など）。値があれば、続きで `x` を使える |

```yomi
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

## `Result`・型引数・`private`

失敗の理由を返すときは `Result<T, E>`（`Ok(値)` か `Err(理由)`）を使います。`Result` を返す `fn` の中では、`e?` で、失敗をそのまま呼び出し元へ返せます。

`fn`・`struct`・`enum` は型引数を持てます（`fn first<T>(xs: list<T>) -> Option<T>`・`struct Slot<T> { item: T, count: int }`）。型は、呼び出しの引数や、フィールドの値から決まります。型引数の値を `==` で比べる・並べ替える・`map` のキーにするときは、制約 `Eq`・`Ord`・`Key` を付けます（`fn has<T: Eq>(…)`）。

宣言の前に `private` を書くと、ほかのモジュールからは使えなくなります。

```yomi
enum QuestError { NotFound, Locked(str) }

private fn find(name: str) -> Result<int, QuestError> {
    if name == "" {
        return Err(QuestError.NotFound)
    }
    if name == "扉" {
        return Err(QuestError.Locked("鍵がない"))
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

- `x.name()` のように呼べるのは、そのトレイトが自分のモジュールにあるか、トレイトのモジュールを `import` しているときです。
- 型引数の制約にもトレイトを書けます（`fn show<T: Describe>(x: T)`）。
- `dyn Describe` は、そのトレイトを実装したどの型の値も入る型です。種類の違う値を、1 つの `list` やセーブの変数に入れられます。`match` の型のパターン（`i: Item =>`）で、元の型に戻せます。
- `impl Eq` で `==` の意味を、`impl Ord`（`fn cmp(self, other: Self) -> Ordering`）で並べ替えの順を決められます。

```yomi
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
            return Ordering.Less
        }
        if self.price > other.price {
            return Ordering.Greater
        }
        return Ordering.Equal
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
    end
}
```

## 安定 ID

停止点にあたる行（本文・コマンドの行など）の終わりに、`#id` を付けられます。承認フローの `#waiting` や `#wait_decision` です。安定 ID は任意です。付けなくても、セーブから再開するときは、台本を書き換えたあとでも、停止した位置を探し当てます（[04 保存して再開する](04-save-and-resume.md)）。本文を大きく直す行や、待ち条件のように外から指したい行に付けると、その行に固定できます。手で付けなくても、`yomi assign-ids` が付けてくれます。

## コマンド

`@名前(引数)` は、コマンドの呼び出しです。コマンドは、Rust のホストが登録したもので、台本ができることは、登録されたコマンドだけです。承認フローの `@event.wait(...)` は、標準パッケージ `event` のコマンドで、ホストに値を返してもらうまで止まります（[05 外部イベントを待つ](05-waiting-for-events.md)）。標準パッケージを使うには、台本の先頭で `import std::event` のように書きます。

## 次へ

[03 Rust に組み込む](03-embedding.md)で、この台本を動かすホストを書きます。
