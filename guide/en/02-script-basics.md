# 02 Script basics

This chapter goes through what the approval flow's script uses, with small examples. Every example here passes `yomi check` as it is. The detailed rules are in the specification ([language/](../../spec/language/01-lexical.md)).

## Kinds of files

The file name decides which syntax a file can use.

- `name.yomi`: the core language. Only the body of the language: variables, types, functions, labels, commands (`@`), `choice` and so on.
- `name.script.yomi`: a script. The core language plus the script syntax (plain lines, quote lines (`name "text"`, or `名前「本文」` in Japanese), stable IDs at the ends of lines, options written in `"…"` or `「」`, and `jump`).

In a core language file, a call statement does not need `@` (`heal(&mut hero, 30)`, `hero.give("薬草")`, as in Rust). Calls of stop commands (`@ui::say(…)`, `@flow::wait(1)`) are still written with `@`, so that you can see where the script stops (without it, the warning `stop_call_without_at`; `yomi fmt` and `yomi fix` add it). In a script, a line without `@` is a plain line, so calls take `@` (`@heal(&mut hero, 30)`, `@assert(hero.hp > 0)`).

In both, the module name is the part of the file name before its first `.` (`intro.script.yomi` is `intro`). A module name (and the name of a directory) cannot be a reserved word (`label` and the like): that is the error `invalid_module_name`. Inside a module, its own module name is not written: write names alone (`score`, `jump back`), or with `self::` to say plainly that they are of this module (`self::score`). `main::score` inside `main` is the error `own_module_path`, which `yomi fix` rewrites. A module can have the name of a built-in type, such as `fixed.yomi`: inside it, `fixed::MAX` is the built-in one, and other files `use` it with another name, such as `use fixed as fx` (without one, it is the error `import_hides_builtin_type`). Script syntax in a core language file is the error `script_syntax_in_core`. The examples in this chapter that use plain lines or quote lines are written as scripts (`.script.yomi`).

## Labels and `jump`

A script is a set of `label`s. `jump` moves to another label, and `end` finishes. Moving with `jump` drops the `let` variables of the current label. `jump` is script syntax: a core language file moves to another label with `call`.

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

## Variables

There are three kinds of variables.

| Written as | Lifetime |
| --- | --- |
| `save var name: type = value` | The whole script. **Goes into saves** |
| `persistent var name: type = value` | Shared by all saves. Goes into separate data (persistent data) |
| `let name = value` | Only inside the label. Dropped by `jump` |

A `let` variable cannot be rewritten (as in Rust). Declare a variable you rewrite with `let mut name = value`. Parameters and `for` variables are the same: put `mut` on the ones you rewrite (`fn f(mut n: int)`, `for mut x in xs`). A missing `mut` is an error and a `mut` that is never rewritten is a warning; `yomi fix` fixes them all at once. Writing `let` again with the same name hides the earlier variable with a new one (the type may change, as in `let hp = "${hp}"`; a saved variable `save var` cannot be hidden).

`${expr}` in a string embeds a value.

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

The approval flow keeps the request (`request`) and the amount (`amount`) in `save var`s because, while it waits for the approval, it moves across labels with `jump` and is saved. `let` variables disappear with `jump`.

## Types, `Option`, `match` and `enum`

Types are static: `int` (`i64`), `float` (`f64`), `fixed` (fixed point, for positions and speeds that must come out the same on every machine), `bool`, `char` (one character), `str`, `list<T>`, `map<K, V>`, `Option<T>`, tuples `(T, U)`, and the `struct`s and `enum`s you declare. `int` and `i64`, and `float` and `f64`, are the same types, and either name can be written. A long type can be given an alias: `type Handler = fn(int) -> int`. The type of a `let` with an empty `[]`, an empty `map {}` or `None` is decided by how later lines use it, so it need not be written (`let mut names = []` and then `names.push("sword")` is a `list<str>`). There is no `null`. A value that may be missing is an `Option<T>` (`Some(x)` or `None`), taken out with `match`.

Choosing between `float` and `fixed`: when a game runs on one machine and only saves and resumes there, `float` is enough (with the same version of Yomi, `float` also gives the same results everywhere). `fixed` is needed when results are compared between machines or versions of Yomi (games that send only inputs to each other, replays played on another device, comparing hashes of the state). `fixed` computes with integers only, so unlike the math functions of `float` (`sin` and the like, whose values come from the `libm` implementation) its values do not change between versions. On microcontrollers without double-precision float instructions it still uses integer instructions. For positions, angles, random numbers and noise there are `geom::FxVec2`, `geom::Angle`, `rand::between` and `noise::perlin2`. A decimal with the suffix `fx` (`1.5fx`) is a `fixed` without writing the type, and `a.lerp(b, 0.25fx)` takes the ratio of an interpolation as a `fixed` too (`lerp`, `noise::perlin2` and the like have the same names for `float` and `fixed`).

`char` is one Unicode scalar value, as in Rust (`'a'`, `'あ'`, `'\n'`). `s.chars()` gives `char`s one by one, with methods such as `is_alphabetic`, `to_digit` and `to_ascii_uppercase`, and range patterns such as `'a'..='z'`. The code point is `to_int(c)`, and `char::from_u32(n)` goes back (Yomi has no `as`). To count or take the characters seen on screen (`"👍🏽"` is two `char`s), use `s.graphemes()`.

The length and positions in a string count UTF-8 bytes, as in Rust (`"あい".len()` is 6). Slice at the position `s.find("=")` gives with `s[..i]` and `s[i + 1..]`; cutting inside a character is a runtime error. To count the characters seen on screen, use `s.graphemes().count()`, or `text::len` and `text::find` from `std::text`. Running `yomi fix --migrate` once on scripts written for earlier versions rewrites them to keep their meaning.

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

As in Rust, a `fn` returns the expression on the last line of its body (without `;` at the end). When the last statement is an `if … else` or a `match`, the last line of each branch is the value. `return` works too.

A `match` that does not cover every case is a compile error. In the approval flow, `json::get_int(request, "amount")` returns an `Option<int>`, so a request whose amount cannot be read (`None`) is always handled in the `match`.

An `enum` value is written from its type name (`Mood::Good`), but where the type is known (a `Mood` argument, `return`, a `let` with a type annotation, the other side of `==` and so on), the name alone also works (`Mood::Good` in `fn mood_of` can be written `Good`). A variable or other name of the same name takes priority.

A `struct` value is made with `Type { field: value }`. Writing `..value` at the end takes the fields not written from that value (`Quest { done: true, ..q }`). Field names can also be reserved words such as `end` and `label`. To use a reserved word for another name, write it as a raw identifier `r#jump`, as in Rust (`fn r#jump(…)` is called as `r#jump(…)` or `body::jump(…)`).

## Constants, `if` and `match` expressions, patterns

`const` is a constant written at the top level of a module. Its right-hand side is a constant expression (literals, other `const`s and their fields, operations, constant commands such as `color::hex("#3366ff")`), and its type can be left out. It does not go into saves.

`if` and `match` can also be written where an expression goes, such as the right-hand side of `let`. A branch is "statements, then a last expression", and the last expression is its value. An `if` expression needs an `else`. A branch can also leave with `return`, `break`, `continue`, `end` or `jump` instead of giving a value (`let n = match r { Ok(n) => n, Err(e) => return "failed: ${e}" }`); the other branches give the value.

Patterns of `match` can be nested (`Some(Item(n, _))`), guarded (`pattern if condition`), struct patterns (`Quest { done: true, name }`; fields not written match anything), alternatives (`A | B`), lists (`[first, rest @ ..]`, `[]`) and bindings (`n @ 1..=5`).

The bodies of the `if`, `else`, `while`, `for` and `each` statements can be written on one line when short (`if hp <= 0 { hp = 0; jump game_over }`, `} else { hp -= 1 }`). Statements are separated by `;`. A nested `if`, `for` or `match` can be written there too when it ends on the same line (`choice` and `select` always take several lines). The one-line blocks of options are the same.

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

Fields can have default values (`struct Timer { left: int = 0, looping: bool = false }`). A bare `..` at the end of a literal fills the fields not written with them (`Timer { left: 60, .. }`); `..expression` takes them from another value (`Timer { left: 60, ..t }`). Both work in the initial value of a `save var`. A field with a variable of the same name can be written as just the name (`Timer { left, .. }` is `Timer { left: left, .. }`).

With `impl Display for Money { fn fmt(self) -> str { … } }`, `${m}` and `m.to_string()` give that text (also inside lists and the like).

Traits can also have associated `fn`s without `self` (`fn make() -> Self`), called as `Point::make()` or, from a constrained type parameter, `T::make()`. The built-in trait `Default` makes the default value of a type (`int::default()` is `0`; `T::default()` inside `fresh<T: Default>() -> T`). A struct whose fields all have default values has `Default` without an `impl` (`Timer::default()` is `Timer { .. }`).

`enum` variants can have named fields too (`enum Msg { Move { x: int, y: int = 0 }, Quit }`). Their values are written `Msg::Move { x: 1, y: 2 }` and their patterns `Move { x, y: 0 }`, as for structs.

A `fn` declared `const fn` can be called in constant expressions (`const START: Timer = after(60)`, `save var t: Timer = Timer::every(30)`). Its value is computed at compile time. Its body cannot use other `fn`s that are not `const fn`, commands that are not constant, `random`, module variables and the like.

## Tuples

`(int, str)` is a type that groups values without naming them. A value is written `(1, "a")`. A tuple has 0 to 12 elements. One element is written with a comma, `(x,)`, and `()` without elements is the same type as the return value of a `fn` without one (used as in `Result<(), str>`). `p.0` and `p.1` read them, and `p.0 = value` assigns one. `let (a, b) = p`, `for (n, s) in ps`, lambda parameters `|(n, _)|` and `match` patterns take them apart. Writing `.N` on one variable in three or more places gives a warning; take the tuple apart or use a `struct` instead.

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
    ${lo} to ${hi}
    let scores = [("Ao", 30), ("Midori", 50)]
    for (name, score) in scores {
        ${name}: ${score}
    }
    let total = scores.map(|(_, s)| s).sum()
    Total ${total}
    end
}
```

## `fn` and `call`

`fn` is a function for computing. It cannot contain stop points. `approver_for` in the approval flow is one.

A flow that contains stop points is a label with parameters and a return value, called with `call`. It returns to the caller, so unlike `jump`, the caller's `let` variables stay.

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

A label can also be held as a value. Its type is `label(parameter types) -> return type`. With the conversation of each character in a table, you can call them without a `match`.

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

`fn` can be written as in Rust. A body can be on one line. `fn` and `use` can be written inside functions and blocks, and are seen in that block. Besides `//`, comments can be `/* */`, and `///` and `//!` are descriptions that the LSP's hover shows. A string can go over several lines.

```yomi
/// The total. Shown on hover
fn total(xs: &list<int>) -> int {
    /* A nested function. It does not capture outer variables */
    fn add(a: int, b: int) -> int { a + b }
    xs.iter().fold(0, add)
}

fn report(xs: &list<int>) -> str {
    let half = |x: int| -> Option<int> {
        let n = if x % 2 == 0 { Some(x / 2) } else { None }?;
        Some(n)
    };
    "total ${total(xs)}
half ${half(total(xs))}"
}
```

A `?` inside a lambda returns from the lambda.

## Parameters that rewrite the caller's place (`&mut`)

Values are passed as copies, so changing an ordinary parameter inside a `fn` does not change the caller. To let a `fn` change a variable of the caller, give the parameter the type `&mut T` and pass `&mut variable` in the call. Fields and elements (`&mut party[0]`) can be passed too. In method form (`hero.heal(5)`), the receiver is passed without writing `&mut`.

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
    @hero.give("herb")
    let mut party = [hero, hero]
    @heal(&mut party[1], 50)
    end
}
```

One call cannot pass overlapping places (such as `&mut a` and `&mut a.hp`) twice.

To rewrite the elements of a `list` or a `map`, or what an `Option` or an `enum` holds, write `&mut place` at the head of a `for`, `if let`, `while let` or `match`. Writes to the bound names go straight into the original (unlike Rust, without `*`).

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

- The body cannot stop (`@ui::say`, `call`; `stop_in_mut_head`). Move what stops out of the body.
- The body of a `for` cannot change the `list` being iterated itself (`mut_ref_conflict`). Inside `match &mut st { … }`, you can put the next state in with `st = …` if the bound names are not used after it.
- `for mut e in enemies` rewrites only a copy, and the original stays the same (warning `lost_update`).

## List methods and ways to write `Option`

`list` has methods that take functions (`map`, `filter`, `find`, `min_by_key`, `sum` and others), to which you pass lambdas (`|x| expr`). A longer body can be a block, `|x| { let y = x + 1; y * 2 }` or `|x| {` over several lines (the last expression is the value, and `return` returns from the lambda). To sort, compare keys with `xs.sort_by_key(|u| u.hp)` or compare two elements with `xs.sort_by(|a, b| b.hp.cmp(a.hp))` (descending); these sort the receiver in place, as in Rust (so do `sort`, `reverse` and `dedup`). For a new `list` that leaves the original alone, use `sorted`, `sorted_by_key`, `sorted_by` and `reversed`. Methods written one after another run as one loop, without making the `list`s in between. There are also methods to take elements (`first`, `last`, `get`, `position`), to cut lists (`take`, `skip`, `take_while`, `chunks`, `windows`), to pair them (`enumerate`, `zip`, `partition`) and to gather them (`group_by`, `unique`, `min`, `max`). Methods that change a list (`push`, `extend`, `retain`, `pop` and others) rewrite their receiver, so the receiver is a variable, a field or an element. The value `pop` and `remove` give can be used in expressions, as in `let x = xs.pop()`.

A `fn` can also be called as `x.f()` from a value of the type of its first parameter (`item.describe()` is the same as `describe(item)`). Yomi has no null: a value that may be missing is an `Option`. `Option` has methods such as `unwrap_or` and `map`. When the fallback is costly to make, `unwrap_or_else(|| …)` calls it only when the value is missing. Numbers have methods too, such as `x.min(y)`, `x.max(y)`, `x.clamp(0, 10)`, `x.abs()`, `x.round()`, `i.rem_euclid(n)` (a remainder that is never negative), `hp.checked_add(n)` (`None` on overflow) and `gold.saturating_add(n)` (stops at the limit) (no need to write your own `min`; the specification lists them in [12.1](../../spec/language/12-builtins/01-numbers.md)), and so do strings: `s.len()`, `s.contains("x")`, `s.split(",")`, `s.lines()`, `s.trim()` and others (lengths count UTF-8 bytes), and a `list` of strings joins with `parts.join(", ")`. To build a string in a loop, write `s.push_str(x)` rather than `s = "${s}${x}"` (which copies the whole string each time). Besides `match`, these take the value out:

| Written as | Meaning |
| --- | --- |
| `e?` | If `None`, returns `None` from the enclosing `fn`. Only inside a `fn` that returns an `Option` |
| `if let Some(x) = e { … } else { … }` | Uses `x` only when there is a value |
| `if let Some(x) = e && x > 0 { … }` | Joins `let` and other conditions with `&&`. The `x` of an earlier `let` can be used in the later conditions and the body |
| `while let Some(x) = next() { … }` | Repeats while there is a value (it can be joined with `&&` too) |
| `let Some(x) = e else { … }` | Without a value, leaves through the `else` block (`jump`, `end`, `return` and so on). With a value, `x` can be used after it |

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

## Ranges, `loop` and iterators

`a..b` is the `int` range from `a` up to but not including `b`, and `a..=b` includes `b` (the type is `Range`). `for i in 0..3` counts without building a `list`. `xs[1..3]` takes a part of a `list` (an end can be left out: `xs[2..]`, `xs[..n]`), and `match` patterns can be written `1..=5` or `10..`. When you want a `list`, write `(0..3).collect()` (`range(a, b)` is deprecated and gives a warning).

`loop { … }` repeats until `break`. Put `'name:` before a loop, and `break 'name` / `continue 'name` leave the outer loop or go on to its next round. A `loop` written where a value is expected is an expression, and `break value` gives its value (`let i = loop { … break i … }`; it cannot have stop points inside).

`xs.iter()` and `(0..10).iter()` make a lazy iterator `Iter<T>`. `map`, `filter`, `take` and the like chain stages without making elements; the elements flow one at a time only when `collect`, `sum`, `count`, `find` and the like or a `for` go through them. Combined with `take` or `find`, which stop early, elements that are not needed are never computed. An iterator in a variable can be advanced with `it.next()` and `it.nth(n)`, as in Rust, so `while let Some(x) = it.next() { … }` takes the elements one by one (`find`, `any` and the like also advance it past the elements they used). Iterators cannot be put in a `save var`. An iterator can have at most 64 steps, so do not keep stacking them in a loop (`it = it.chain(…)`): add to a `list` instead ([07 Running safely](07-running-safely.md)). `list` methods still build a `list` right away.

```yomi script
label start {
    let mut total = 0
    for i in 1..=3 {
        total += i
    }
    The total is ${total}.
    let mut n = 0
    loop {
        n += 1
        if n >= 3 { break }
    }
    Looped ${n} times.
    'outer: for y in 0..3 {
        for x in 0..3 {
            if x + y == 3 { break 'outer }
        }
    }
    let squares = (1..100).iter().map(|x| x * x).filter(|x| x % 2 == 1).take(3).collect()
    ${squares.len()} odd squares: ${squares[0]}, ${squares[2]}.
    let rank = match total {
        0..=5 => "few",
        _ => "many",
    }
    ${rank}.
    end
}
```

## Block arguments

`{ … }` after the `( )` of a call is its last argument. The type of the last parameter decides what it means.

- For `list<T>`, it is a **collecting block**: it passes the `list` of the values of its expression lines, from top to bottom. Lines inside `for` and `if` are collected too. The functions of the module that declares `T` can be written without the module name.
- For a function type, it is a **function block**: `{ x, y =>` takes the parameters, and the last line is the value. As with lambdas, it cannot stop.

The lines of a block are not plain lines (they are read as expressions). A collecting block runs as code of the caller, so in a label it can stop at `choice` and the like (when it is the whole right-hand side of `let` or an assignment, or an `@` statement).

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

There is more:

- To collect values of any type, use the built-in function `collect()` (`let xs = collect() { … }`).
- A line `..xs` collects every element of the list `xs`.
- In a script file, a collecting block can also have quote lines. A quote line only stops; it collects nothing (it can stop where the rules above allow).
- At the end of a function block, an `if` with `else` or a `match` written as a statement gives its value as the block's value.
- In the conditions of `if`, `while`, `for` and `match`, a block argument closed on its line can be written as it is when the body's `{` follows it right away. Over several lines, put the call in `( )`.
- When there are no other arguments, `( )` can be left out (`column { … }`, `xs.map { x => x * 2 }`). If the name is a type, it is a struct literal; if it is a `fn`, it is a block argument. It cannot be left out in conditions. As a statement in a script file, write `@column { … }`.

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

## Labels that take blocks

A label declared with `yields` takes a **block** from its caller, and `yield` in the label runs the caller's block. Use it to wrap the caller's stopping lines with something before and after, such as fading out, showing a conversation, and fading in.

- The block is the caller's code. It reads and writes the caller's variables and can stop at quote lines, `choice` and `call`. It can be saved too.
- `yields(type, …)` and `yield(value, …)` pass values, and the block takes them with `{ name, … =>`.
- `jump`, `return`, and `break` / `continue` to a loop outside cannot be written in the block.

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

## `Result`, type parameters and `pub`

To return why something failed, use `Result<T, E>` (`Ok(value)` or `Err(reason)`). In a `fn` that returns a `Result`, `e?` returns a failure to the caller as it is.

`fn`, `struct` and `enum` can have type parameters (`fn first<T>(xs: list<T>) -> Option<T>`, `struct Slot<T> { item: T, count: int }`). The types come from the arguments of the call and the values of the fields. To compare values of a type parameter with `==`, sort them, or use them as `map` keys, add the constraints `Eq`, `Ord` and `Key` (`fn has<T: Eq>(…)`).

A declaration can be used only in its own module and the modules under it (`story::ch1` for `story`) (private). Write `pub` before a declaration that other modules use (as in Rust). Only the labels of script DSL files can be jumped to and called from other scripts without `pub`. Struct fields and the `fn`s of an inherent `impl` are also usable from other modules only with `pub`. To limit something to its own crate, write `pub(crate)`, as in Rust. `use inner::Item` brings one item of another module in by name. `pub use inner::Item` re-exports it, so other modules can write `facade::Item` (a name brought in by a `use` without `pub` does not leave the module). Modules, packages and variants can be re-exported too (`pub use inner`, `pub use colors::Color::Red`): other modules write `facade::inner::f()` (or `inner::f()` after `use facade::inner`) and `facade::Red`. In expressions, a path can go through two or more modules, such as `story::ch1::f()`. `use std::text::len` brings one command of a package in by name (`len(s)`). `pub use std::text::len` or `pub use std::text::*` re-exports a package's commands, and `pub use std::f64::consts::PI` a constant. A re-exported package can be followed too, as in `facade::probe::get()`. `use` can also be written inside the body of a `fn` or label; its names are usable only in that block (`use inner::f` and `use inner::*` too, also in a `{ … }` that gives a value and in a lambda's block).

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

## Inherent `impl`

`impl Type { … }` adds methods and associated functions to a type without a trait. A `fn` that takes `self` is called as `x.name()`, and one that does not as `Type::name()`. `Self` in the bodies means that type, also in the patterns of a `match` (`Self::Rare(n) => …`). A `fn` without `pub` can be used only in the same module. It can be written only in the module that declares the type.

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
        return "${self.name} (HP ${self.hp})"
    }
}

label start {
    let hero = Hero::new("Alice")
    ${hero.caption()}
    end
}
```

## Traits

`trait` decides a set of methods a type has, and `impl` implements them for each type. A method with a body is the default implementation. An implementation is written in the module that declares the type or the one that declares the trait.

- `x.name()` can be called when the trait is in your module, or when you `use` the trait's module.
- Traits can be constraints on type parameters (`fn show<T: Describe>(x: T)`).
- `dyn Describe` is a type that holds a value of any type that implements the trait. Values of different types can go into one `list` or one saved variable. The type pattern of `match` (`i: Item =>`) gives back the original type.
- `impl Eq` decides what `==` means, and `impl Ord` (`fn cmp(self, other: Self) -> Ordering`) the sort order and how `<` and the like compare. `str` and `bool` can be compared with `<` too.
- Implementing an operator trait (`Add`, `Sub`, `Mul`, `Div`, `Rem`, `Neg`, and for bits `BitAnd`, `BitOr`, `BitXor`, `Shl`, `Shr`, `Not`) gives your type `+`, `|` and the like. `int` has the bit operators (`&`, `|`, `^`, `<<`, `>>`, `!`) and literals such as `0xFF` and `0b1010`. `type Output = Type` decides the type of the result. When the right-hand side is another type, write `impl Mul<float> for Vec2`. Unary `+` is decided by `Pos` in the same way. A function declared with `infix fn` can be called in the infix form, such as `a times b`. There is no function overloading, but numbers (`int`, `float`, `fixed`) have methods such as `x.abs()`, `x.max(y)` and `x.sqrt()`, with the same names for every number type.
- As in Rust, traits can have supertraits (`trait Solid: Shape`), methods with type parameters (`fn convert<U: Show>(&self, x: U) -> str`), associated constants (`const MAX: int`, read as `T::MAX`) and associated types (`type Item`, written `Self::Item` and `T::Item`, constrained as `T: Container<Item = int>`). Implementing the built-in `Iterator` (`type Item` and `fn next(&mut self) -> Option<Self::Item>`) lets a `for` loop walk your type and gives it `map`, `filter`, `collect` and the other iterator methods.
- `impl Describe for Labeled by self.inner { … }` passes the methods not written in the `impl` on to the same methods of the field `inner` (delegation, as in Kotlin; Rust has none). A method you write is used instead. An associated type such as `type Item` of `Iterator`, if not written, is taken from the field's type. A `Self` argument passes its field, and a `Self` result is wrapped back into the field, so `Eq`, `Ord` and operator traits such as `Add` can be delegated too (`impl Add for Meters by self.v {}`).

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

## Quote lines and choices

`name「text」` is a quote line (a line someone says), and `choice { }` gives choices. In English scripts, you can write them with `"…"` too. `「」` are passed to the host as part of the text, and `"` are not. For both, the stable ID at the end of the line is the key of the texts table (translations).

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

**Bodies and the text of choices cannot have escapes for line breaks such as `\n`** (they are `invalid_escape`). The escapes in a body are only `\「` `\」` `\"` `\$` `\\` `\=` `\#`. To break a line on the screen, do one of these:

- **Write `[br]` in the text** (recommended): `"Take the request[br]Reward: 100 gold"`. Yomi does not read `[br]` and passes it to the host as it is; the host (or package) that shows the text turns `[br]` into a line break. Translations in a texts table use `[br]` the same way.
- **Write the choice as an expression**: an expression that is not one `"…"`, such as `("Take the request\n(reward: 100)")`, can use `\n` of string literals. Choices written as expressions are not translated by texts tables, so use this for choices that are not translated.

When a quote line is written across several lines, the newlines in the source and the spaces at the start of the next lines are removed (they do not become line breaks).

## Stable IDs

At the end of a line that is a stop point (text, a command line and so on), you can write `#id`, like `#waiting` and `#wait_decision` in the approval flow. Stable IDs are optional. Without them, resuming from a save still finds the position where it stopped, even after the script was edited ([04 Saving and resuming](04-save-and-resume.md)). On lines whose text you will rewrite a lot, or lines you want to point at from outside (such as what a run waits for), an ID pins the line. You do not have to write them by hand: `yomi assign-ids` adds them.

## Commands

`@name(args)` calls a command. Commands are registered by the Rust host, and what a script can do is only what the registered commands do. `@event::wait(...)` in the approval flow is a command of the standard package `event`; it stops until the host gives it a value ([05 Waiting for events](05-waiting-for-events.md)). To use a standard package, write `use std::event` at the top of the script.

Many standard packages only compute. For example, `heap` keeps a priority queue in a `list`, `text` truncates to a display width, wraps lines (keeping Japanese line-breaking rules) and fills `{name}` templates, `rand` shuffles from a named stream, `noise` gives smooth values decided by coordinates (Perlin noise), and `hash` gives a hash of a value's contents that is the same on every machine.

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
    let s = text::fill("Here is your reward of {gold} gold, {name}. Rest at the inn before you go.", map { "name": name, "gold": gold.to_string() })
    return text::wrap(s, 24)
}

fn deal() -> list<str> {
    let mut deck = ["sword", "shield", "herb", "key"]
    @rand::shuffle(&mut deck, stream: "deck")
    return deck
}

fn wind(t: float) -> float {
    return noise::fbm(t * 0.5, octaves: 3)
}
```

`text::wrap` counts wide characters as 2. Passing `stream` to `rand::shuffle` draws from a separate stream, so shuffling a deck does not change the sequence of the battle's random numbers. When you write the rules of a game as `fn`s that take a state and return it, keep a generator in the state as a value, `rand::Rng` (`rand::Rng::new(seed)`), and draw with `s.rng.between(1, 6)`. To make a sequence for each use from one seed, move a copy on with `jump()`. To draw the same values as rules written in Rust, use `rng.next_bits().unsigned_rem(6)` (`rng.next_u64() % 6` in Rust). The functions of each package are listed in the specification, `spec/packages/`.

## Next

[03 Embedding in Rust](03-embedding.md) writes the host that runs this script.
