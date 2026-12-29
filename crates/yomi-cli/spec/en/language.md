# The core language: an English summary

This is a summary of [`spec/language/`](../language/README.md), the specification of the core language (Yomi scripts, `name.yomi`), which is written in Japanese. The chapters below have the same numbers as the full text, and each links to it. Where this summary and the full text differ, the full text is right.

Yomi is a subset of Rust with one thing added: a running script can **stop** in the middle, have its whole state **saved** as bytes, and **resume** later, in another process or after the script was edited. Features that Rust also has are written with Rust's words and syntax, and the specification follows the order of the Rust Reference. Each section of the full text ends with "Rust との違い" (differences from Rust).

```yomi
use std::flow

pub save var gold: int = 0

struct Item { name: str, price: int }

fn cheapest(items: list<Item>) -> Option<Item> {
    items.iter().min_by_key(|i| i.price)
}

pub label start {
    let items = [Item { name: "Potion", price: 30 }, Item { name: "Antidote", price: 20 }]
    let Some(item) = cheapest(items) else { return }
    gold -= item.price
    @flow::wait(1.0)
    end
}
```

`fn` computes values and never stops; a `label` is a procedure that may stop (here at `@flow::wait`, a stop command of the host). While it is stopped, the host can save it; `gold` and the local variables of `start` go into the save.

## 0. Introduction

[Full text](../language/00-intro.md). How to read the specification, the EBNF notation, and the terms. Some terms used below:

| Term | Meaning |
| --- | --- |
| host | The Rust application that embeds Yomi and runs scripts |
| module | One file |
| item | A declaration at the top level of a module |
| command | A function that the host registered: an effect, a query or a stop command |
| stop command | A command that stops the script until the host gives an input |
| stop point | A place where a script stops: a `choice` or a call of a stop command |
| fiber | A flow of execution running alongside others; the one the host started is the main flow |
| save | The state of a stopped script as bytes |
| persistent data | Values kept apart from saves (`persistent var`) |

## 1. Lexical structure

[Full text](../language/01-lexical.md). Sources are UTF-8. Comments are `//` to the end of the line and `/* … */`; `///` and `//!` are doc comments. Identifiers are Unicode identifiers (UAX #31), so names can be Japanese. Literals are written as in Rust (`1_000`, `0xFF`, `2.5`, `"text"`, `r"raw"`, `'c'`, suffixes such as `1i64`), plus the fixed-point suffix `fx` (`1.5fx`). Statements are separated by line breaks; a `;` at the end of a statement or an item line may be written and changes nothing, and `;` separates statements written on one line.

## 2. Lines

[Full text](../language/02-lines.md). Each line is classified by how it starts: a line starting with `@` is a command line (`@audio::play("bgm")`); a line starting with a reserved word, `}` or an assignment is a statement line; a line starting with a name followed by `(`, `.`, `[` or a block is a call statement without `@`. Any other line is an error in a core language file (it may be valid in a DSL, see [the script DSL](script-dsl.md)). A call of a stop command must be written with `@`, so that every place where the script may stop can be seen. The value of a command is received with `let` (`let name = @ui::ask("Name?")`). An expression continues on the next lines while a bracket is open.

## 3. Items

[Full text](../language/03-items/README.md).

- **Functions** ([3.1](../language/03-items/01-functions.md)): `fn` as in Rust, with default values (`count: int = 1`), named arguments at the call (`give("potion", count: 2)`), and parameters that rewrite the caller's place (`hp: &mut int`, called as `heal(&mut hp, 30)`). `&mut place` can also head a `for`, `if let`, `while let` or `match` statement, to rewrite elements and contents in place (`for e in &mut enemies { e.hp -= 1 }`; [5.4](../language/05-statements/04-conditions.md)). The last line is the value. A body can be written on one line (`fn get(&self) -> int { self.x }`); as in Rust, a statement ending with its block needs no `;` before the next one (`{ if x > 0 { return 1 } 0 }`). A `fn` cannot stop.
- **Constants** ([3.2](../language/03-items/02-constants.md)): `const N: int = 3` and `const fn`, as in Rust.
- **Module variables** ([3.3](../language/03-items/03-module-variables.md)): `save var gold: int = 0` keeps its value between labels and goes into saves; `persistent var` goes into persistent data instead. Only labels can rewrite them.
- **`struct` and `enum`** ([3.4](../language/03-items/04-structs-enums.md)): as in Rust, including tuple structs, unit structs and variants with named fields. Fields can have default values (`struct Config { volume: int = 5 }`, then `Config { .. }`).
- **Type aliases** ([3.5](../language/03-items/05-type-aliases.md)): `type Id = int`.
- **Traits** ([3.6](../language/03-items/06-traits.md)): `trait`, `impl Trait for Type`, default bodies, supertraits, associated constants and types, `dyn Trait`. Trait type parameters can have bounds and `where` clauses (`trait Fill<T: Make>`). A default body of such a trait can call the trait's own methods, an `impl` can name its own type parameters in the trait's arguments (`impl<T> Convert<T> for Wrap<T>`), and a constraint can name another type parameter (`C: Convert<T>`). A `trait` or `impl` body can be written on one line (`impl Size for One { fn size(&self) -> int { 1 } }`). `list<T>`, `map<K, V>`, `Option<T>` and `Result<T, E>` can have an `impl` written with the `impl`'s own type parameters (`impl<T: Describe> Describe for list<T>`), not with concrete type arguments. `T::f()` of an `impl`'s type parameter works in methods that take `self` too, also through a constraint or a `dyn` value: such a `dyn` value carries the table of its type's methods (like Rust's vtable).
- **Inherent `impl`** ([3.7](../language/03-items/07-impl.md)): methods, associated functions and constants (`impl Item { fn new(…) -> Self { … } }`).

```yomi
pub struct Hero { name: str, hp: int = 10 }

pub fn heal(hp: &mut int, amount: int = 5) {
    hp = (hp + amount).min(100)
}

impl Hero {
    pub fn is_down(&self) -> bool { self.hp == 0 }
}
```

## 4. Types

[Full text](../language/04-types/README.md). Types are checked statically; `let` infers them locally (an empty `[]` or `None` from the first later use that tells the type, [5.2](../language/05-statements/02-let.md)), and parameters and return types are written. The types are a small subset of Rust's, plus `fixed` and `Identity`:

| Yomi | Rust | Notes |
| --- | --- | --- |
| `int` (alias `i64`) | `i64` | The only integer type |
| `float` (alias `f64`) | `f64` | Finite values only |
| `fixed` | — | Fixed-point numbers that compute the same on every machine |
| `bool`, `char`, `str` | `bool`, `char`, `String` | `str` lengths and positions count UTF-8 bytes |
| `list<T>` | `Vec<T>` | |
| `map<K, V>` | `HashMap<K, V>` | Iterates in insertion order |
| `Option<T>`, `Result<T, E>` | same | |
| tuples, `fn(A) -> B` | same | Function values go into saves by name, not as code |
| `Identity` | — | A speaker declared with `identity` |

Numbers are never converted implicitly; write `to_int`, `to_float` or `to_fixed` ([4.2](../language/04-types/02-numbers.md)). An integer literal is read as `float` or `fixed` where one of them is expected. Values are copied on assignment, as if Rust called `clone()` each time; nothing is shared ([4.3](../language/04-types/03-values.md)). `fn`, `struct`, `enum` and traits take type parameters with bounds and `where` clauses, and the turbofish (`parse::<int>()`) gives them explicitly ([4.4](../language/04-types/04-generics.md)). As in Rust, a `fn`'s type parameter need not appear in its parameters (`total::<One>()` decides it), and `total::<One>` is a function value.

## 5. Statements

[Full text](../language/05-statements/README.md). `let` (immutable unless `mut`, with shadowing, `let … else` and destructuring), assignment and compound assignment, methods that update in place (`xs.push(x)`), `if`, `if let` and `let` chains in conditions, `while`, `for`, `loop`, loop labels (`'outer:`), `break`, `continue`, `return` and `match`, as in Rust. The bodies of `if`, `else`, `while`, `for` and `match` arms can be written on one line (`if hp <= 0 { return }`). `defer` schedules a statement to run when the block is left (not in Rust).

```yomi
fn total(prices: list<int>, limit: int) -> int {
    let mut sum = 0
    for p in prices {
        if sum + p > limit { break }
        sum += p
    }
    sum
}

fn first_rare(ranks: list<Option<int>>) -> int {
    let Some(Some(stars)) = ranks.first() else { return 0 }
    match stars { 4 | 5 => stars * 10, _ => stars }
}
```

## 6. Expressions

[Full text](../language/06-expressions/README.md). The syntax, precedence and associativity of operators are Rust's ([6.1](../language/06-expressions/01-overview.md)). Literals build lists (`[1, 2]`), maps (`map { "a": 1 }`), tuples, structs (with the shorthand `P { x, y }` and the update `P { x: 1, ..p }`) and enum values; `"${expr}"` interpolates a value into a string ([6.2](../language/06-expressions/02-literals.md)). A `fn` can be called in method form with its first argument in front (`x.f(…)`, like Kotlin's extension functions), and an `infix fn` between its two arguments ([6.3](../language/06-expressions/03-calls.md)). Lambdas are written `|x| expr` or `|x| { … }`; function values can be passed, and go into saves by name with the values they captured ([6.4](../language/06-expressions/04-lambdas.md)). `if`, `match`, `loop` (with `break value`) and blocks are expressions, and a branch of an `if` or `match` expression can leave instead of giving a value (`None => return 0`) ([6.5](../language/06-expressions/05-control.md)). Ranges `a..b` and `a..=b` are used by `for`, slicing (`xs[1..]`, `s[a..b]`) and patterns ([6.6](../language/06-expressions/06-ranges.md)). The `?` operator works on `Option` and `Result`.

## 7. Patterns

[Full text](../language/07-patterns.md). Patterns are Rust's: literals, ranges, `_`, bindings, `name @ pattern`, `|`, tuples, lists with `..`, `Some`/`None`/`Ok`/`Err`, enum variants (`Rank::Rare(n)`, `Msg::Move { x, .. }`) and structs. They are written in `match` (which must be exhaustive), `if let`, `while let`, `let … else` and conditions; irrefutable tuple patterns also in `let`, `for` and lambda parameters. A `match` whose arms close on the line can be written on one line.

## 8. Block arguments

[Full text](../language/08-block-args.md). A block written after a call (`f(args) { … }`, or `f { … }` without arguments) is passed as the last argument, like Kotlin's trailing lambdas. If the parameter is a function, the block is a function (`names.map { n => "${n}!" }`); if it is a `list`, the block **collects** the values of its lines, also inside `for` and `if`. In a collecting block, the names of the module of the element type need no prefix, so drawings and timelines read like small languages:

```yomi
fn shout(names: list<str>) -> list<str> {
    let loud = names.map { n => "${n}!" }
    loud
}
```

## 9. Modules and names

[Full text](../language/09-modules/README.md). One file is one module, named by its path (`story/ch1.yomi` is `story::ch1`) ([9.1](../language/09-modules/01-modules.md)). The file name decides the kind of file: `name.yomi` is the core language and `name.DSL.yomi` a DSL file such as the script DSL; `name.contract.yomi` is a contract, which is not a source ([9.2](../language/09-modules/02-file-kinds.md)). `use` is Rust's (`use a::b`, `use a::{b, c}`, `use a::*`, `pub use`, `self::`) ([9.3](../language/09-modules/03-use.md)); `::` walks packages, modules and types, and `.` reads fields and methods ([9.4](../language/09-modules/04-paths.md)). Items are private by default; `pub` and `pub(crate)` open them as in Rust ([9.5](../language/09-modules/05-visibility.md)).

## 10. Labels and flow

[Full text](../language/10-labels.md). A `label` is a unit of flow that can contain stop points. `call` runs a label and comes back to the next line, with arguments and a return value; `return` goes back to the caller, and `end` ends the whole script. A label declared with `yields` takes the block written after its `call` and runs it at `yield`, so a scene can wrap the caller's lines (and stop inside them). The host chooses the label to start from. Labels have no counterpart in Rust.

```yomi
use std::log

pub save var gold: int = 0

pub label start {
    call shop(10)
    log::info("gold: ${gold}")
    end
}

label shop(price: int) {
    gold -= price
}
```

## 11. Stopping and running side by side

[Full text](../language/11-stops-fibers/README.md).

- **`choice`** ([11.1](../language/11-stops-fibers/01-choice.md)) shows options, stops, and branches on the option the host returns. Options can have conditions (`"Buy" if gold >= 10 => { … }`).
- **Stop commands** ([11.2](../language/11-stops-fibers/02-stop-commands.md)) stop the script until the host's input (`@flow::wait(1.0)`, `@input::text("Name?")`). They can only be called from labels.
- **`visited`** ([11.3](../language/11-stops-fibers/03-seen.md)) tells whether a label was entered; it reads the state in the save.
- **Fibers** ([11.4](../language/11-stops-fibers/04-fibers.md)): cooperative flows corresponding to coroutines in languages such as Unity or Kotlin. `spawn label(args)` starts a flow that runs alongside the others and returns a `Fiber<T>`; `h.join()` (or `join h`) waits for it (a `Result<T, JoinError>`) and `cancel` stops it. A runtime error in a flow other than the main one ends only that flow: the host is told, and `join` gives `Err(JoinError::Failed(code))`. Flows switch automatically at stop points, `join`, `recv`, `select`, and their ends (never at the same time), and the save holds every flow. Unlike Lua/Python coroutines, fibers are not suspended manually with `yield` (`yield` is only for labels that take a block); pass values with channels or `join`.
- **Channels** ([11.5](../language/11-stops-fibers/05-channels.md)): `channel()` gives a `Sender<T>` and a `Receiver<T>`; `rx.recv()` (or `recv rx`) stops until a value comes, so `while let Some(v) = recv rx { … }` reads until the channel is closed.

```yomi
pub save var gold: int = 50

pub label start {
    choice {
        "Herb (10 G)" if gold >= 10 => {
            gold -= 10
        }
        "Leave"                     => end
    }
    end
}
```

## 12. Built-in types, functions and traits

[Full text](../language/12-builtins/README.md). The methods of the built-in types have the names of their Rust counterparts: numbers ([12.1](../language/12-builtins/01-numbers.md); `abs`, `clamp`, `checked_add`, `int::MAX`, …), `char` ([12.2](../language/12-builtins/02-char.md)), `str` ([12.3](../language/12-builtins/03-str.md); `len`, `trim`, `split`, `parse`, …), `list` ([12.4](../language/12-builtins/04-list.md); like `Vec` and slices), `map` ([12.5](../language/12-builtins/05-map.md); `get`, `insert`, `contains_key`, …), `Option` and `Result` ([12.6](../language/12-builtins/06-option-result.md); without `unwrap` and `expect`), and `Iter<T>` ([12.7](../language/12-builtins/07-iter.md); lazy adapters such as `map`, `filter`, `enumerate`, then `collect`). Built-in functions such as `to_int`, `random` and `channel` need no `use` ([12.8](../language/12-builtins/08-functions.md)). The built-in traits are `Eq`, `Ord`, `Key`, `Lerp`, `Display`, `Default`, `Iterator` and the operator traits (`Add`, …) ([12.9](../language/12-builtins/09-traits.md)).

## 13. Type checking and diagnostics

[Full text](../language/13-diagnostics/README.md). Every diagnostic has a stable code (such as `type_mismatch`), named arguments, a severity (error or warning) and a position; the message texts are separate and translated (English and Japanese). Unknown names get suggestions of close spellings. The chapter lists every code of compilation, runtime errors, loading saves, text tables, declaration files and registration; `yomi codes` prints them.

## 14. Migrating saves

[Full text](../language/14-migrate.md). When a new version of a script changes the shape of saved variables, a `name.migrations.yomi` module describes how to move old saves forward (`migrate N { … }`), using frozen schemas of earlier versions (`v1::game::Item`). `rename fn` and `rename label` carry renamed functions and labels over, in saved values and in the position where a save stopped. Saves remember the version they were made with.

## 15. Formatting

[Full text](../language/15-format.md). `yomi fmt` writes the standard form: four spaces per level, one statement per line, redundant brackets and the `;` at the end of lines dropped, one-line blocks kept when they fit, and long expressions laid out by width. Formatting never changes the meaning, and formatting twice gives the same result.

## Appendix A. Features Yomi does not have

[Full text](../language/appendix-omitted.md). Integer types other than `int` and `f32`; `as` casts (use `to_int` and the like); indexing a `str` by one position; set types (use `map<T, ()>`); lifetimes, references as values and borrow checking (values are copied; `&mut` parameters rewrite the caller's place); declarations without a value; macros; `async`, threads and shared mutable state (use stop commands and fibers); `unsafe`; classes and inheritance; `unwrap` and `expect`; exceptions; implicit conversions; overloading; advanced type features; runtime reflection. Rust-only forms (`mod`, `static`, `extern crate`, attributes, macros such as `println!`, `unsafe`, lifetimes, `Box`) are reported as `rust_only_syntax`, whose text shows the Yomi way.

## Appendix B. Grammar

[Full text](../language/appendix-grammar.md). The whole grammar in EBNF, gathered from the sections.
