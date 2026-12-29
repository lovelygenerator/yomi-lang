# 0. One page

The way to write Yomi, on one page: for a first look, and to give to an AI that writes scripts. Saved as `main.yomi`, it runs as it is with `yomi check main.yomi` and `yomi run main.yomi`. Go on with [1. Getting started](01-getting-started.md).

```yomi
use std::flow
use std::input

// Types: int float bool str list<T> map<K, V> Option<T> Result<T, E> (A, B) fn(A) -> B
// Unlike Rust, there is no i32, usize, as, unwrap(), macros (format! etc.) or #[derive]
struct Item { name: str, price: int }

enum Mood {
    Calm,
    Angry(int),
}

// A variable for all labels, kept in saves
save var gold: int = 50

// A fn only computes a value. Showing text, waiting and choices go in a label
fn describe(m: Mood) -> str {
    match m {
        Mood::Calm => "calm"
        Mood::Angry(n) => "angry ${n}"  // ${…} puts a value in, not {…}
    }
}

fn discount(item: &mut Item, by: int) {
    item.price = (item.price - by).max(0)
}

fn parse_age(s: str) -> Result<int, str> {
    let Ok(n) = s.parse::<int>() else { return Err("not a number: ${s}") }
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

// A label can show text, wait and offer choices. Run it with call; it can return a value
label shop(item: Item) -> bool {
    @ui::say("Buy the ${item.name}?")  // the question goes before choice
    let mut bought = false
    choice {
        "Buy" if gold >= item.price => {
            gold -= item.price
            bought = true
        }
        "Leave"                     => {
            @ui::say("Come again")
        }
    }
    return bought
}

label ticker(count: int) {
    for i in 1..=count {
        @flow::wait(1)
        @ui::say("${i} s")
    }
}

label start {
    let mut rope = Item { name: "rope", price: 30 }
    discount(&mut rope, 10)
    let bought = call shop(rope)
    @ui::say("${bought} ${gold}")

    // Input (a command that stops is written with @)
    let name = @input::text("Your name?", "Bob", 8)  // question, default, max length
    let age = @input::integer("Your age?", 20, 0, 120)  // question, default, min, max
    let sure = @input::confirm("Are you sure?")  // bool
    @ui::say("${name} ${age} ${sure} ${describe(Mood::Angry(2))}")

    // Concurrency: spawn starts a label, join waits for its end (also t.join())
    let t = spawn ticker(2)
    @ui::say("Going on")
    join t

    let xs = [5, 3, 8]
    let big = xs.filter(|x| x > 3).map(|x| x * 2).sorted()
    @ui::say(big.map(|x| "${x}").join(", "))
    @ui::say("average ${(to_float(xs.sum()) / to_float(xs.len())).round()}")
    if let Some(n) = largest(xs, |x| x) {
        @ui::say("largest ${n}")
    }

    let mut count = map {}
    for w in "a b a".split(" ") {
        count.insert(w, count.get(w).unwrap_or(0) + 1)
    }
    for (_, v) in &mut count { v *= 10 }  // &mut rewrites the elements in place (no *; the body cannot stop)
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
    assert_eq(describe(Mood::Calm), "calm")
}
```

After writing: `yomi check` finds mistakes, `yomi fix` rewrites those with one clear fix, `yomi fmt` formats.
