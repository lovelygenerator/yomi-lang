# 11 Moving from 0.4.0 to 0.5.0

How to make scripts and hosts written for 0.4.0 run on 0.5.0. Skip this chapter if you start with 0.5.0. Every change is listed under "Breaking" in [`changelog/0.5.0.md`](https://github.com/lovelygenerator/yomi-lang/blob/main/changelog/0.5.0.md); this chapter has the ones most projects meet, in the order to work on them.

## Decide first: saves in use

**0.5.0 cannot read the saves and persistent data of 0.4.0** (`Vm::load` gives `unsupported_version`), and there is no tool that converts them. If you have data of runs in progress, do one of these.

- Finish the runs with 0.4.0, then switch to 0.5.0.
- Move only the values needed to go on. Read the save with a host built on 0.4.0, take the values of the variables with `Vm::get_var`, and write them in a form of your own. The 0.5.0 host puts them into a new `Vm` with `Vm::set_var`. The position where the run had stopped cannot be moved, so the script chooses the label to start from.

Saves and persistent data written by 0.5.0 and later can be loaded by later versions of Yomi.

Write frozen schemas (`schema/vN.schema.yomi`) again with `yomi schema freeze`.

## Moving scripts

1. Commit the scripts, so that you can go back at any time.
2. Run `yomi fix --migrate` **once** on the directory of the scripts.
3. Fix the errors that are left by hand, with the table below.
4. Run `yomi fix` (without `--migrate`) again. With fewer errors, it may find more to fix.
5. When `yomi check` passes, check how the scripts run with `yomi test`.

```sh
yomi fix --migrate --diff scripts    # see the changed lines without writing
yomi fix --migrate scripts
yomi check scripts/main.script.yomi
```

Run `--migrate` only once because it rewrites forms that kept their spelling and changed their meaning, such as `s.len()`. It would also rewrite an `s.len()` you wrote with its 0.5.0 meaning.

### What `yomi fix --migrate` rewrites

| 0.4.0 | 0.5.0 | Why |
| --- | --- | --- |
| `let t = 0`, then `t += 1` | `let mut t = 0` | A name that is rewritten needs `mut` (also parameters, `for` and names in patterns) |
| A `fn`, `struct`, field or variable that other modules use | `pub fn` and so on | Declarations are private by default |
| `private fn` | `fn` | `private` is gone |
| `s.len()`, `s.chars()`, `s.find(x)` | `s.graphemes().count()`, `s.graphemes()`, `text::find(s, x)` | `len` and `find` count UTF-8 bytes, and `chars` gives `char`s |
| `let ys = xs.sort()` | `let ys = xs.sorted()` | `sort`, `reverse` and the like work in place and give no value |
| `main::score` inside `main.yomi` | `score` or `self::score` | A module does not write its own name |
| `use std::audio`, `std::image`, `std::screen` | `use present::audio` and so on | They moved to the crate `yomi-present` |
| The statement `ui::say("…")` in the core language | `@ui::say("…")` | A call that stops takes `@` (without it, a warning) |

### What to fix by hand

All of these are compile errors, so none can be missed.

| 0.4.0 | 0.5.0 |
| --- | --- |
| `jump` or `once` in `name.yomi` | Rename the file to `name.script.yomi` (they belong to the script DSL) |
| The names `type`, `loop`, `spawn`, `defer`, `select`, `scope`, `pub` | Use other names (they are reserved words; fields and commands can still have them) |
| `gfx::rgb`, `gray`, `hex`, `with_alpha` and so on | Add `use std::color` and write `color::rgb` and so on |
| `gfx::hsv(200, …)` (the hue in degrees) | `color::hsv(200.0.to_radians(), …)` (the hue in radians) |
| `gfx::lerp_color(a, b, t)`, `geom::lerp(a, b, t)`, `tween::lerp(a, b, t)` | `a.lerp(b, t)` |
| `math::pi()`, `math::tau()`, `math::pi_fx()` | `float::PI`, `float::TAU`, `fixed::PI` |
| `tween::from(0).to(1.5, …)` | `tween::from(0.0).to(1.5, …)` (the first value decides the type) |
| `tween::Timeline`, `tween::Track` in type annotations | `tween::Timeline<float>`, `tween::Track<float>` |
| `rand::unit_fx()` | `let r: fixed = rand::unit()` |

### What changes without an error

These four give neither an error nor a warning. If you use them, look at them yourself.

- `max`, `max_by` and `max_by_key` give the **last** of equal elements (they gave the first). `min` still gives the first.
- In the script DSL, a line that is a whole `"…"` (`"Run!"`) is a quote line without a speaker, and its text loses the `"`. Write `\"Run!"` to keep it a plain line.
- An option written as `"…"` is a text, not a string expression. Text tables can replace it.
- `tween::from(20).to(40, …)` moves in `int` (the values between are whole numbers too). Write `from(20.0)` to move in fractions.

Change `range(0, 3)` to `0..3`, `m.has(k)` to `m.contains_key(k)` and `max_by(|x| …)` to `max_by_key(|x| …)`. The old forms still work, with a warning (`deprecated_builtin`).

The forms after the move, in one script:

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

## Moving the host (Rust)

You need Rust 1.95 or later. The compile errors lead you through the changes, and it goes faster if `Cargo.toml` is right first.

### `Cargo.toml`

Parts of `yomi-core` are now features that you turn on when you use them.

| What you use | Feature |
| --- | --- |
| Declaration files (`Registry::export_decls`, `from_decls`), values as JSON (`value_from_json`) | `json` |
| `format_source` | `fmt` |
| `Repl`, `Vm::evaluate` | `repl` |
| `explore`, `Debugger`, stable IDs, the schema functions | `dev` |
| The queries for editors | `editor` |

A host with `default-features = false` adds `std`. A host that uses `audio`, `image` or `screen` adds the dependency `yomi-present` and calls `yomi_present::register` after `yomi_std::register_all` (`yomi-bevy` registers them by itself).

### Code

| 0.4.0 | 0.5.0 |
| --- | --- |
| `yomi_core::explore`, `Debugger`, `plan_ids`, `format_source`, `Repl`, `editor` and so on | Moved under `yomi_core::tools::explore`, `debug`, `ids`, `format`, `repl`, `editor` |
| `Yield::Stop { command, args }` | `Yield::Stop { command, args, .. }` (fields may be added) |
| Making `Value::Option(Some(v))`, `Value::Result(…)` | `Value::some(v)`, `Value::none()`, `Value::ok(v)`, `Value::err(e)` |
| Reading them | `get()` (`Option<&Value>`, `Result<&Value, &Value>`) |
| `list[0]`, `list.iter().map(Value::to_text)` on the value of a `list` | `list.get(0)`, `list.iter().map(\|v\| v.to_text())` (elements come by value) |
| `vm.history()` as a slice | `history.iter()`, `last()`, `to_vec()` |
| `vm.save_persistent()` | `vm.save_persistent()?` |
| `SystemTime` in `Clock` | `Timestamp` (`clock(SystemTime::now)` still works) |
| The `Handler` of `yomi-runs` (four parameters) | `\|run: &RunId, stop: &Stop<'_>\|` (`stop.command`, `stop.args`, `stop.id`) |
| Building `LogRecord { … }` and the like of `yomi-std` | `LogRecord::new(…)` or `Default` |
| Using a field without `pub` of a `#[derive(YomiType)]` type from scripts | Write `pub` on the field (without it, scripts cannot see it) |
| `Option`, `enum` and `map` in the JSON of values | The default form of `serde_json` (`null` or the value, `"Name"` or `{"Name": …}`, an object) |

### What behaves differently

- When a load cannot go back to the position where the run had stopped, the default `LoadPolicy::Strict` gives the error `position_lost` (it used to start the label again without telling). A host that accepts starting the label again uses `Lenient`.
- `image::move` and the like on an empty slot do not stop the script. They leave a warning in `Vm::command_warnings`.

[Chapter 04](04-save-and-resume.md) explains saves, and [chapter 03](03-embedding.md) how to write a host.
