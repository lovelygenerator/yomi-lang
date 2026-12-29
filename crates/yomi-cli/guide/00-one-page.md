# 0. 早見表

Yomi の書き方を 1 ページにまとめた台本。人が初めて読むときにも、生成 AI に渡すときにも使える。`main.yomi` に置けば、このまま `yomi check main.yomi` と `yomi run main.yomi` で動く。続きは [1. はじめに](01-getting-started.md)。

```yomi
use std::flow
use std::input

// 型: int float bool str list<T> map<K, V> Option<T> Result<T, E> (A, B) fn(A) -> B
// Rust と違う点: i32・usize・as・unwrap()・マクロ（format! など）・#[derive] はない
struct Item { name: str, price: int }

enum Mood {
    Calm,
    Angry(int),
}

// 全部のラベルで使う変数。セーブに入る
save var gold: int = 50

// fn は値を計算して返すだけ。表示・待ち・選択は label に書く
fn describe(m: Mood) -> str {
    match m {
        Mood::Calm => "穏やか"
        Mood::Angry(n) => "怒り ${n}"  // 埋め込みは ${…}。{…} ではない
    }
}

fn discount(item: &mut Item, by: int) {
    item.price = (item.price - by).max(0)
}

fn parse_age(s: str) -> Result<int, str> {
    let Ok(n) = s.parse::<int>() else { return Err("数ではない: ${s}") }
    Ok(n)
}

fn largest<T>(xs: list<T>, score: fn(T) -> int) -> Option<T> {
    let mut best = None
    for x in xs {
        let Some(b) = best else {
            best = Some(x)
            continue
        }
        if score(x) > score(b) { best = Some(x) }
    }
    best
}

// label は表示・待ち・選択ができる手続き。call で呼び、値を返せる
label shop(item: Item) -> bool {
    @ui::say("${item.name}を買いますか？")  // 問いは choice の前に出す
    let mut bought = false
    choice {
        "買う" if gold >= item.price => {
            gold -= item.price
            bought = true
        }
        "やめる"                     => {
            @ui::say("またどうぞ")
        }
    }
    return bought
}

label ticker(count: int) {
    for i in 1..=count {
        @flow::wait(1)
        @ui::say("${i} 秒")
    }
}

label start {
    let mut rope = Item { name: "ロープ", price: 30 }
    discount(&mut rope, 10)
    let bought = call shop(rope)
    @ui::say("${bought} ${gold}")

    // 入力（止まるコマンドは @ を付ける）
    let name = @input::text("名前は？", "ボブ", 8)  // 問い, 既定, 最大の文字数
    let age = @input::integer("年齢は？", 20, 0, 120)  // 問い, 既定, 最小, 最大
    let sure = @input::confirm("よいですか？")  // bool
    @ui::say("${name} ${age} ${sure} ${describe(Mood::Angry(2))}")

    // 並行：spawn で始め、join で終わりを待つ（t.join() とも書く）
    let t = spawn ticker(2)
    @ui::say("先に進む")
    join t

    let xs = [5, 3, 8]
    let big = xs.filter(|x| x > 3).map(|x| x * 2).sorted()
    @ui::say(big.map(|x| "${x}").join(", "))
    @ui::say("平均 ${(to_float(xs.sum()) / to_float(xs.len())).round()}")
    if let Some(n) = largest(xs, |x| x) {
        @ui::say("最大 ${n}")
    }

    let mut count = map {}
    for w in "a b a".split(" ") {
        count.insert(w, count.get(w).unwrap_or(0) + 1)
    }
    for (_, v) in &mut count { v *= 10 }  // &mut で要素をその場で書き換える（* は付けない。本体では止まれない）
    for (k, v) in count {
        @ui::say("${k}: ${v}")
    }
    match parse_age("abc") {
        Ok(n) => {
            @ui::say("${n}")
        }
        Err(e) => {
            @ui::say(e)
        }
    }
}

#[test]
fn describes_calm() {
    assert_eq(describe(Mood::Calm), "穏やか")
}
```

書いたら `yomi check`（検査）、直し方の決まる誤りは `yomi fix`（自動の直し）、形は `yomi fmt`（整形）。
