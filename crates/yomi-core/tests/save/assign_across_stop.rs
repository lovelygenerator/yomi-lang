//! `place[index] = <a call that can stop>`: the index is evaluated before the call, and a save made while it waits goes on
//! writing to the same place.

use crate::util::{compile_ok, text_of};
use yomi_core::*;

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r.stop::<(String,), i64>("ui::ask").unwrap();
    r
}

/// The variables of `start`, and what it calls. `$LINE` runs in `start`, and what it wrote is shown after it.
const SCRIPT: &str = r#"
enum Color { Red, Blue }
struct Box { ns: list<int>, by: map<str, int> }
const K: int = 1
save var g: int = 1
save var all: Box = Box { ns: [0, 0, 0], by: map { "a": 0 } }

fn next(n: &mut int) -> int {
    n += 1
    n
}

label five() -> int {
    @ui::say("in five")
    g = 2
    @ui::say("still in five")
    return 5
}

label maybe(n: int) -> Option<int> {
    @ui::say("in maybe")
    return if n > 0 { Some(n) } else { None }
}

label each() -> int yields(int) {
    yield(2)
    return 5
}

label work(xs: list<int>) -> Option<str> {
    let mut ns = xs
    let mut by = map { "a": 0 }
    let mut colors: map<Color, int> = map {}
    let mut rows = [[0, 0], [0, 0]]
    let mut ends: list<Result<int, JoinError>> = [Ok(0), Ok(0)]
    let mut got: list<Option<int>> = [None, None]
    let mut k = 0
    let name = "a"
    let color = Color::Blue
    let h = spawn five()
    let (tx, rx) = channel::<int>()
    $LINE
    return Some("${ns} ${by} ${colors} ${rows} ${ends} ${got} ${k} ${g} ${all}")
}

label start {
    let shown = call work([0, 0, 0])
    @ui::say("${shown}")
}
"#;

/// Runs to the end, giving 5 to every `ui::ask`, and going through a save and a load at each stop if `reload`: twice, so that
/// a save of the loaded state is read too.
fn run(src: &str, reload: bool) -> String {
    let reg = registry();
    let prog = compile_ok(src, &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    loop {
        let y = vm.run().unwrap_or_else(|e| panic!("{e:?}\n{src}"));
        let Yield::Stop { command, .. } = &y else {
            panic!("ended without the line\n{src}");
        };
        let text = text_of(&y);
        if text.starts_with("Some(") || text == "None" {
            return text;
        }
        let asks = reg.command(*command).ret == Ty::Int;
        if reload {
            for _ in 0..2 {
                let save = vm.save().unwrap();
                let (loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &save)
                    .unwrap_or_else(|e| panic!("{e:?}\n{src}"));
                vm = loaded;
            }
        }
        let back = if asks { Value::Int(5) } else { Value::Unit };
        vm.resume(Input::Return(back)).unwrap();
    }
}

// @spec: load.result-binding call.frames-saved
#[test]
fn the_index_is_kept_while_the_value_waits() {
    const INTS: [&str; 5] = [
        "call five()",
        "@ui::ask(\"n\")",
        "call maybe(5)?",
        "call each() { n =>\n        k += n\n        @ui::say(\"in the block\")\n    }",
        "call each() { n =>\n        g += n\n    }",
    ];
    // The place, and what it makes of the variables: `ns by colors rows` and the `ns` and `by` of `all`
    let places: [(&str, [&str; 4], &str); 15] = [
        ("ns[2]", ["[0, 0, 5]", "", "", ""], ""),
        ("ns[K]", ["[0, 5, 0]", "", "", ""], ""),
        ("ns[k]", ["[5, 0, 0]", "", "", ""], ""),
        ("ns[k + 1]", ["[0, 5, 0]", "", "", ""], ""),
        ("ns[g]", ["[0, 5, 0]", "", "", ""], ""),
        ("ns[g - K]", ["[5, 0, 0]", "", "", ""], ""),
        ("ns[xs[k]]", ["[5, 0, 0]", "", "", ""], ""),
        ("ns[xs.len() - 1]", ["[0, 0, 5]", "", "", ""], ""),
        ("by[\"b\"]", ["", "map { a: 0, b: 5 }", "", ""], ""),
        ("by[name]", ["", "map { a: 5 }", "", ""], ""),
        (
            "by[\"${name}${g}\"]",
            ["", "map { a: 0, a1: 5 }", "", ""],
            "",
        ),
        (
            "colors[Color::Red]",
            ["", "", "map { Color::Red: 5 }", ""],
            "",
        ),
        ("colors[color]", ["", "", "map { Color::Blue: 5 }", ""], ""),
        ("rows[g][k]", ["", "", "", "[[0, 0], [5, 0]]"], ""),
        (
            "all.ns[g + k]",
            ["", "", "", ""],
            "Box { ns: [0, 5, 0], by: map { a: 0 } }",
        ),
    ];
    let start = ["[0, 0, 0]", "map { a: 0 }", "map {}", "[[0, 0], [0, 0]]"];
    for value in INTS {
        for (place, wrote, all) in places {
            let src = SCRIPT.replace("$LINE", &format!("{place} = {value}"));
            let shown = run(&src, false);
            let vars: Vec<&str> = (0..4)
                .map(|i| {
                    if wrote[i].is_empty() {
                        start[i]
                    } else {
                        wrote[i]
                    }
                })
                .collect();
            let head = format!("Some({} [Ok(0)", vars.join(" "));
            assert!(shown.starts_with(&head), "{place} = {value}: {shown}");
            assert!(shown.contains(all), "{place} = {value}: {shown}");
            assert_eq!(run(&src, true), shown, "{place} = {value}");
        }
    }
}

// @spec: load.result-binding
#[test]
fn an_index_that_writes_is_evaluated_once() {
    for (line, want) in [
        ("ns[next(&mut k)] = call five()", "[0, 5, 0]"),
        ("ns[next(&mut k)] = @ui::ask(\"n\")", "[0, 5, 0]"),
        ("ns[k] = call maybe(next(&mut k))?", "[1, 0, 0]"),
        ("ends[next(&mut k)] = h.join()", "[0, 0, 0]"),
        (
            "tx.try_send(4)\n    got[next(&mut k)] = rx.recv()",
            "[0, 0, 0]",
        ),
        (
            "let mut hs = [h]\n    let mut firsts: map<int, Option<Result<int, JoinError>>> = map {}\n    firsts[g] = hs.join_next()\n    ns[1] = firsts.keys()[0] + 4",
            "[0, 5, 0]",
        ),
    ] {
        let src = SCRIPT.replace("$LINE", line);
        let shown = run(&src, false);
        assert!(
            shown.starts_with(&format!("Some({want} ")),
            "{line}: {shown}"
        );
        let k = if line.contains("next(&mut") {
            " 1 "
        } else {
            " 0 "
        };
        assert!(shown.contains(&format!("]{k}")), "{line}: {shown}");
        assert_eq!(run(&src, true), shown, "{line}");
    }
}

// @spec: load.result-binding
#[test]
fn the_error_of_an_index_comes_before_the_call() {
    for (line, code) in [
        ("ns[ns[9]] = call five()", "index_out_of_range"),
        ("ns[k - 1 / k] = @ui::ask(\"n\")", "division_by_zero"),
    ] {
        let reg = registry();
        let prog = compile_ok(&SCRIPT.replace("$LINE", line), &reg);
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        assert_eq!(vm.run().unwrap_err().kind.code(), code, "{line}");
    }
    // A place that is not there is an error of the assignment, after the call
    let reg = registry();
    let prog = compile_ok(&SCRIPT.replace("$LINE", "ns[9] = call five()"), &reg);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "in five");
}
