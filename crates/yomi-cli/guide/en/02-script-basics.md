# 02 Script basics

This chapter goes through what the approval flow's script uses, with small examples. Every example here passes `yomi check` as it is. The detailed rules are in the specification ([language/](../../spec/language/01-lexical.md)).

## Kinds of files

The file name decides which syntax a file can use.

- `name.yomi`: the core language. Only the body of the language: variables, types, functions, labels, commands (`@`), `choice` and so on.
- `name.script.yomi`: a script. The core language plus the script syntax (plain lines, quote lines, stable IDs at the ends of lines, and options written in `「」`).

In both, the module name is the part of the file name before its first `.` (`intro.script.yomi` is `intro`). Script syntax in a core language file is the error `script_syntax_in_core`. The examples in this chapter that use plain lines or quote lines are written as scripts (`.script.yomi`).

## Labels and `jump`

A script is a set of `label`s. `jump` moves to another label, and `end` finishes. Moving with `jump` drops the `let` variables of the current label.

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

Types are static: `int`, `float`, `fixed` (fixed point, for positions and speeds that must come out the same on every machine), `bool`, `str`, `list<T>`, `map<K, V>`, `Option<T>`, tuples `(T, U)`, and the `struct`s and `enum`s you declare. There is no `null`. A value that may be missing is an `Option<T>` (`Some(x)` or `None`), taken out with `match`.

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

A `match` that does not cover every case is a compile error. In the approval flow, `json::get_int(request, "amount")` returns an `Option<int>`, so a request whose amount cannot be read (`None`) is always handled in the `match`.

An `enum` value is written from its type name (`Mood::Good`), but where the type is known (a `Mood` argument, `return`, a `let` with a type annotation, the other side of `==` and so on), the name alone also works (`return Good` in `fn mood_of`). A variable or other name of the same name takes priority.

A `struct` value is made with `Type { field: value }`. Writing `..value` at the end takes the fields not written from that value (`Quest { done: true, ..q }`). Field names can also be reserved words such as `end` and `label`.

## Constants, `if` and `match` expressions, patterns

`const` is a constant written at the top level of a module. Its right-hand side is a constant expression (literals, other `const`s, operations), and its type can be left out. It does not go into saves.

`if` and `match` can also be written where an expression goes, such as the right-hand side of `let`. A branch is "statements, then a last expression", and the last expression is its value. An `if` expression needs an `else`.

Patterns of `match` can be nested (`Some(Item(n, _))`), guarded (`pattern if condition`), struct patterns (`Quest { done: true, name }`; fields not written match anything), and alternatives (`A | B`).

The bodies of the `if`, `else`, `while`, `for` and `each` statements can be written on one line when short (`if hp <= 0 { hp = 0; jump game_over }`, `} else { hp -= 1 }`). Statements are separated by `;`. As in the one-line blocks of options, nested statements such as `if` cannot be written there (use several lines).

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

## Tuples

`(int, str)` is a type that groups values without naming them. A value is written `(1, "a")`. A tuple has 2 to 12 elements: `p.0` and `p.1` read them, and `p.0 = value` assigns one. `let (a, b) = p`, `for (n, s) in ps`, lambda parameters `|(n, _)|` and `match` patterns take them apart. Writing `.N` on one variable in three or more places gives a warning; take the tuple apart or use a `struct` instead.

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
    let hero = Hero { hp: 40, items: [] }
    @heal(&mut hero, 30)
    @hero.give("herb")
    let party = [hero, hero]
    @heal(&mut party[1], 50)
    end
}
```

`&mut` can be written only on the parameters of a `fn` and of a trait method (`&mut self`). One call cannot pass overlapping places (such as `&mut a` and `&mut a.hp`) twice.

## List methods and ways to write `Option`

`list` has methods that take functions (`map`, `filter`, `find`, `min_by`, `sum` and others), to which you pass lambdas (`|x| expr`). Methods written one after another run as one loop, without making the `list`s in between. There are also methods to take elements (`first`, `last`, `get`, `position`), to cut lists (`take`, `skip`, `take_while`, `chunks`, `windows`), to pair them (`enumerate`, `zip`, `partition`) and to gather them (`group_by`, `unique`, `min`, `max`). Methods that change a list (`push`, `extend`, `retain`, `pop` and others) rewrite their receiver, so the receiver is a variable, a field or an element. The value `pop` and `remove` give can be used in expressions, as in `let x = xs.pop()`.

A `fn` can also be called as `x.f()` from a value of the type of its first parameter (`item.describe()` is the same as `describe(item)`). `Option` has methods such as `unwrap_or` and `map`. Numbers have methods too, such as `x.abs()`, `x.clamp(0, 10)` and `x.round()`. Besides `match`, these take the value out:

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

There is more:

- To collect values of any type, use the built-in function `collect()` (`let xs = collect() { … }`).
- A line `..xs` collects every element of the list `xs`.
- In a script file, a collecting block can also have quote lines. A quote line only stops; it collects nothing (it can stop where the rules above allow).
- At the end of a function block, an `if` with `else` or a `match` written as a statement gives its value as the block's value.
- In the conditions of `if`, `while`, `for` and `match`, a block argument closed on its line can be written as it is when the body's `{` follows it right away. Over several lines, put the call in `( )`.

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

## `Result`, type parameters and `private`

To return why something failed, use `Result<T, E>` (`Ok(value)` or `Err(reason)`). In a `fn` that returns a `Result`, `e?` returns a failure to the caller as it is.

`fn`, `struct` and `enum` can have type parameters (`fn first<T>(xs: list<T>) -> Option<T>`, `struct Slot<T> { item: T, count: int }`). The types come from the arguments of the call and the values of the fields. To compare values of a type parameter with `==`, sort them, or use them as `map` keys, add the constraints `Eq`, `Ord` and `Key` (`fn has<T: Eq>(…)`).

`private` before a declaration keeps other modules from using it.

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

## Traits

`trait` decides a set of methods a type has, and `impl` implements them for each type. A method with a body is the default implementation. An implementation is written in the module that declares the type or the one that declares the trait.

- `x.name()` can be called when the trait is in your module, or when you `use` the trait's module.
- Traits can be constraints on type parameters (`fn show<T: Describe>(x: T)`).
- `dyn Describe` is a type that holds a value of any type that implements the trait. Values of different types can go into one `list` or one saved variable. The type pattern of `match` (`i: Item =>`) gives back the original type.
- `impl Eq` decides what `==` means, and `impl Ord` (`fn cmp(self, other: Self) -> Ordering`) the sort order and how `<` and the like compare. `str` and `bool` can be compared with `<` too.
- Implementing an operator trait (`Add`, `Sub`, `Mul`, `Div`, `Rem`, `Neg`, and for bits `BitAnd`, `BitOr`, `BitXor`, `Shl`, `Shr`, `Not`) gives your type `+`, `|` and the like. `int` has the bit operators (`&`, `|`, `^`, `<<`, `>>`, `!`) and literals such as `0xFF` and `0b1010`. `type Output = Type` decides the type of the result. When the right-hand side is another type, write `impl Mul<float> for Vec2`. Unary `+` is decided by `Pos` in the same way. A function declared with `infix fn` can be called in the infix form, such as `a times b`. There is no function overloading, but numbers (`int`, `float`, `fixed`) have methods such as `x.abs()`, `x.max(y)` and `x.sqrt()`, with the same names for every number type.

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

## Stable IDs

At the end of a line that is a stop point (text, a command line and so on), you can write `#id`, like `#waiting` and `#wait_decision` in the approval flow. Stable IDs are optional. Without them, resuming from a save still finds the position where it stopped, even after the script was edited ([04 Saving and resuming](04-save-and-resume.md)). On lines whose text you will rewrite a lot, or lines you want to point at from outside (such as what a run waits for), an ID pins the line. You do not have to write them by hand: `yomi assign-ids` adds them.

## Commands

`@name(args)` calls a command. Commands are registered by the Rust host, and what a script can do is only what the registered commands do. `@event::wait(...)` in the approval flow is a command of the standard package `event`; it stops until the host gives it a value ([05 Waiting for events](05-waiting-for-events.md)). To use a standard package, write `use std::event` at the top of the script.

## Next

[03 Embedding in Rust](03-embedding.md) writes the host that runs this script.
