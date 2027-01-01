//! Short scripts whose types, default values or constants double at every line: each is a compile error at a limit, and
//! none takes the memory or the time of what it stands for

use super::*;

const END: &str = "label start {\n  end\n}\n";
const TUPLE_12: &str = "(T, T, T, T, T, T, T, T, T, T, T, T)";

/// `first`, then the lines that `step` makes from their number and the one before (up to 30).
fn doubling(first: &str, step: impl Fn(usize, usize) -> String) -> String {
    let lines: Vec<String> = (1..30).map(|i| step(i, i - 1)).collect();
    format!("{first}\n{}\n", lines.join("\n"))
}

fn top(first: &str, step: impl Fn(usize, usize) -> String) -> String {
    doubling(first, step) + END
}

fn body(before: &str, first: &str, step: impl Fn(usize, usize) -> String) -> String {
    format!(
        "{before}\nlabel start {{\n{}  end\n}}\n",
        doubling(first, step)
    )
}

fn first_error(name: &str, src: &str) -> DiagCode {
    *errors(src)
        .first()
        .unwrap_or_else(|| panic!("no error in {name}"))
}

// @spec: value.type-size
#[test]
fn types_that_double_are_errors() {
    let pair = "struct P<A, B> { a: A, b: B }";
    let cases = [
        (
            "alias of a tuple",
            top("type T0 = (int, int)", |i, p| {
                format!("type T{i} = (T{p}, T{p})")
            }),
        ),
        (
            "alias of a Result",
            top("type T0 = Result<int, int>", |i, p| {
                format!("type T{i} = Result<T{p}, T{p}>")
            }),
        ),
        (
            "alias with a parameter",
            format!(
                "{pair}\n{}",
                top("type T0<A> = P<A, A>", |i, p| format!(
                    "type T{i}<A> = T{p}<T{p}<A>>"
                ))
            ),
        ),
        (
            "tuples of variables",
            body("", "let c0 = (1, 1)", |i, p| {
                format!("let c{i} = (c{p}, c{p})")
            }),
        ),
        (
            "lists of tuples of variables",
            body("", "let c0 = [1]", |i, p| {
                format!("let c{i} = [(c{p}, c{p})]")
            }),
        ),
        (
            "tuples of functions",
            body("", "let c0 = |x: int| x", |i, p| {
                format!("let c{i} = (c{p}, c{p})")
            }),
        ),
        (
            "structs with type parameters",
            body(pair, "let c0 = P { a: 1, b: 1 }", |i, p| {
                format!("let c{i} = P {{ a: c{p}, b: c{p} }}")
            }),
        ),
        (
            "what a generic function returns",
            body(
                "fn d<T>(x: T) -> (T, T) {\n  return (x, x)\n}",
                "let c0 = d(1)",
                |i, p| format!("let c{i} = d(c{p})"),
            ),
        ),
        (
            "constants",
            top("const C0 = (1, 1)", |i, p| {
                format!("const C{i} = (C{p}, C{p})")
            }),
        ),
        (
            "type arguments of fields",
            top("struct S0<T> { a: T }", |i, p| {
                format!("struct S{i}<T> {{ a: list<S{p}<{TUPLE_12}>> }}")
            }),
        ),
        (
            "type arguments of variants",
            top("enum S0<T> { N, A(T) }", |i, p| {
                format!("enum S{i}<T> {{ N, A(S{p}<(T, T)>) }}")
            }),
        ),
    ];
    for (name, src) in cases {
        assert_eq!(first_error(name, &src), DiagCode::TypeTooLarge, "{name}");
    }
}

// @spec: value.type-size
#[test]
fn the_largest_tuple_of_the_largest_tuples_is_allowed() {
    let ints = ["int"; 12].join(", ");
    let wide = vec![format!("({ints})"); 12].join(", ");
    let script = |t: &str| format!("fn f(x: {t}) -> int {{\n  return 1\n}}\n{END}");
    assert_eq!(errors(&script(&format!("({wide})"))), []);
    // 1 + 157 + (1 + 7 * 13 + 5) = 255 parts, and one more for each `list`
    let rows = vec![format!("({ints})"); 7].join(", ");
    let with_lists = |n: usize| {
        let more: String = (0..5)
            .map(|i| if i < n { ", list<int>" } else { ", int" })
            .collect();
        script(&format!("(({wide}), ({rows}{more}))"))
    };
    assert_eq!(errors(&with_lists(1)), []);
    assert_eq!(errors(&with_lists(2)), [DiagCode::TypeTooLarge]);
}

// @spec: value.default-size
#[test]
fn default_values_that_double_are_errors() {
    let cases = [
        (
            "structs",
            top("struct S0 { a: int }", |i, p| {
                format!("struct S{i} {{ a: S{p}, b: S{p} }}")
            }),
        ),
        (
            "structs with defaults",
            top("struct S0 { a: int = 0 }", |i, p| {
                format!("struct S{i} {{ a: S{p} = S{p} {{ .. }}, b: S{p} = S{p} {{ .. }} }}")
            }),
        ),
        (
            "first variants",
            top("enum S0 { A }", |i, p| {
                format!("enum S{i} {{ A(S{p}, S{p}) }}")
            }),
        ),
        (
            "structs with type parameters",
            top("struct S0<T> { a: T }", |i, p| {
                format!("struct S{i}<T> {{ a: S{p}<{TUPLE_12}>, b: T }}")
            }),
        ),
    ];
    for (name, src) in cases {
        assert_eq!(first_error(name, &src), DiagCode::TypeTooLarge, "{name}");
    }
    let script = |n: usize| {
        let ints: String = (0..339).map(|i| format!("a{i}: int, ")).collect();
        let rows: String = (0..12).map(|i| format!("b{i}: A, ")).collect();
        let more: String = (0..n).map(|i| format!("c{i}: int, ")).collect();
        format!("struct A {{ {ints} }}\nstruct B {{ {rows} {more} }}\n{END}")
    };
    // 1 + 12 * 340 = 4,081
    assert_eq!(errors(&script(15)), []);
    assert_eq!(errors(&script(16)), [DiagCode::TypeTooLarge]);
}

// @spec: value.default-size
#[test]
fn a_result_counts_the_default_of_what_it_holds() {
    let script = |n: usize| {
        let rows: String = (0..n).map(|i| format!("b{i}: Result<A, str>, ")).collect();
        let ints: String = (0..338).map(|i| format!("a{i}: int, ")).collect();
        format!("struct A {{ {ints} }}\nstruct B {{ {rows} }}\n{END}")
    };
    // 1 + 12 * (1 + 339) = 4,081
    assert_eq!(errors(&script(12)), []);
    assert_eq!(errors(&script(13)), [DiagCode::TypeTooLarge]);
}

// @spec: value.type-nesting
#[test]
fn type_arguments_that_nest_too_deeply_are_errors_where_the_type_is_written() {
    let types = top("struct S0<T> { a: T }", |i, p| {
        if i < 20 {
            format!("struct S{i}<T> {{ a: S{p}<T> }}")
        } else {
            String::new()
        }
    });
    let script = |t: &str| format!("{types}fn f(x: {t}) -> int {{\n  return 1\n}}\n");
    assert_eq!(errors(&script("S19<S9<int>>")), []);
    assert_eq!(errors(&script("S19<S19<int>>")), [DiagCode::TypeTooDeep]);
}

// @spec: const.total-size
#[test]
fn default_values_in_place_of_wrong_constants_are_counted() {
    let ints: String = (0..4000).map(|i| format!("a{i}: int, ")).collect();
    let script = |n: usize| {
        let vars: String = (0..n).map(|i| format!("save var v{i}: A = 1\n")).collect();
        format!("struct A {{ {ints} }}\n{vars}{END}")
    };
    // A default value of 4,001 values is counted as 96,024 bytes, and 698 of them fit in 64 MiB
    assert!(!errors(&script(698)).contains(&DiagCode::ConstTooLarge));
    let over = errors(&script(699));
    assert!(over.contains(&DiagCode::ConstTooLarge), "{over:?}");
    assert!(over.contains(&DiagCode::TypeMismatch));
}

// @spec: const-fn.eval
#[test]
fn a_wrong_use_of_a_const_fn_is_reported_once_its_value_is_known() {
    let script = |init: &str| {
        format!("const fn two() -> int {{\n  return 2\n}}\nconst C: int = {init}\n{END}")
    };
    assert_eq!(errors(&script("two() + 1")), []);
    assert_eq!(errors(&script("two() / 0")).len(), 1);
    assert_eq!(errors(&script("(two(), 1)")).len(), 1);
}

// @spec: const.total-size
#[test]
fn constants_that_double_are_errors() {
    let cases = [
        (
            "strings",
            top("const C0: str = \"0123456789abcdef\"", |i, p| {
                format!("const C{i}: str = \"${{C{p}}}${{C{p}}}\"")
            }),
        ),
        (
            "lists",
            top("const C0: list<str> = [\"a\", \"b\"]", |i, p| {
                // Joined as strings, so that the type does not grow
                format!("const C{i}: list<str> = [\"${{C{p}}}\", \"${{C{p}}}\"]")
            }),
        ),
        (
            "lists that hold each other",
            top("enum T { N, L(list<T>) }\nconst C0: T = T::N", |i, p| {
                format!("const C{i}: T = T::L([C{p}, C{p}, C{p}, C{p}])")
            }),
        ),
    ];
    for (name, src) in cases {
        assert_eq!(first_error(name, &src), DiagCode::ConstTooLarge, "{name}");
    }
}

// @spec: const-fn.eval
#[test]
fn the_cost_of_constants_is_counted_together() {
    let script = |n: usize| {
        let consts: String = (0..n)
            .map(|i| format!("const C{i}: int = work({i})\n"))
            .collect();
        format!(
            "const fn work(n: int) -> int {{\n  let mut x = n\n  for i in 0..1000000 {{\n    x = x + 1\n  }}\n  return x\n}}\n{consts}{END}"
        )
    };
    assert_eq!(errors(&script(3)), []);
    assert_eq!(
        first_error("many calls", &script(60)),
        DiagCode::ConstEvalFailed
    );
}
