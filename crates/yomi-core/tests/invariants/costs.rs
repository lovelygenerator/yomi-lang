//! Work that grows with the size of a value is part of the cost (`limit.cost.sum`): every built-in method, and the
//! operators and statements, on a value too large for a small limit. An operation that gets through is free of that size
//! (then it is listed here, with the reason) or would let a short script run for hours under the default limit

#![cfg(feature = "reference")]

use super::methods::{Method, T, Vars, named, of, on_threads};
use super::*;
use std::sync::Mutex;

/// Far less than the cost of going through one of the values below (at least 250).
const LIMIT: u64 = 150;

/// Methods whose work does not grow with the number of the elements (or bytes) of the receiver.
const FREE_OF_LENGTH: &[(&str, &[&str])] = &[
    // Read the count or one element, change one place without moving the others, or share the elements
    (
        "list",
        &[
            "len",
            "is_empty",
            "get",
            "first",
            "last",
            "choose",
            "push",
            "pop",
            "swap",
            "swap_remove",
            "binary_search",
            // The elements dropped were counted when they were made; those added are of the other list
            "clear",
            "truncate",
            "extend",
        ],
    ),
    (
        "map",
        &[
            "clear",
            "len",
            "is_empty",
            "get",
            "has",
            "contains_key",
            "insert",
            "remove",
        ],
    ),
    (
        "str",
        &[
            "len",
            "is_empty",
            "is_char_boundary",
            "push",
            "push_str",
            "cmp",
        ],
    ),
    // Two numbers, or an `Iter` over them
    (
        "Range",
        &[
            "len",
            "is_empty",
            "contains",
            "iter",
            "rev",
            "first",
            "map",
            "filter",
            "filter_map",
            "flat_map",
            "take",
            "skip",
            "take_while",
            "skip_while",
            "enumerate",
            "zip",
            "chain",
            "scan",
            "step_by",
        ],
    ),
    // Each element is made, and counted, when it is taken
    (
        "Iter",
        &[
            "map",
            "filter",
            "filter_map",
            "flat_map",
            "take",
            "skip",
            "take_while",
            "skip_while",
            "enumerate",
            "zip",
            "chain",
            "scan",
            "step_by",
            "next",
            "first",
            "iter",
        ],
    ),
];

/// Methods that look inside the elements (or the key), so that a few large elements cost as much as many small ones.
const LOOKS_INSIDE: &[(&str, &[&str])] = &[
    (
        "list",
        &[
            "contains",
            "sort",
            "sort_by_key",
            "sorted",
            "sorted_by_key",
            "min",
            "max",
            "min_by_key",
            "max_by_key",
            "unique",
            "dedup",
            "group_by",
            "binary_search",
            "join",
        ],
    ),
    ("str", &["cmp", "push_str", "contains", "starts_with"]),
    ("map", &["get", "has", "contains_key", "insert", "remove"]),
    (
        "Iter",
        &[
            "min",
            "max",
            "min_by_key",
            "max_by_key",
            "sorted",
            "sorted_by_key",
            "contains",
        ],
    ),
];

/// Types whose methods take a number of steps that does not depend on a size, or wait.
const NOT_SIZED: &[&str] = &[
    "int",
    "float",
    "fixed",
    "bool",
    "char",
    "Ordering",
    "Fiber",
    "Sender",
    "Receiver",
    "Option",
    "Result",
    "JoinError",
];

fn listed(table: &[(&str, &[&str])], m: &Method) -> bool {
    table
        .iter()
        .any(|(ty, names)| *ty == m.ty && names.contains(&m.name))
}

/// The values that the scripts below use, made before the stop: many small elements, or a few large ones.
const VALUES: &[(&str, &str)] = &[
    ("ints", "let mut ints: list<int> = (0..16000).collect()"),
    (
        "strs",
        "let mut strs: list<str> = (0..16000).map(|i| \"a\").collect()",
    ),
    (
        "lists",
        "let mut lists: list<list<int>> = (0..16000).map(|i| [i]).collect()",
    ),
    (
        "pairs",
        "let mut pairs: list<(int, int)> = (0..16000).map(|i| (i, i)).collect()",
    ),
    (
        "table",
        "let mut table: map<int, int> = (0..16000).map(|i| (i, i)).collect()",
    ),
    ("long", "let mut long = \"a\".repeat(64000)"),
    ("same", "let same = \"a\".repeat(64000)"),
    (
        "longs",
        "let mut longs = [\"a\".repeat(64000), \"a\".repeat(64000), \"a\".repeat(64000)]",
    ),
    (
        "by_long",
        "let mut by_long = map { \"a\".repeat(64000): 1 }",
    ),
];

/// Whether what follows the stop goes over the small limit. `None` if the script does not compile.
fn over(items: &str, before: &str, line: &str) -> Option<bool> {
    let used = |name: &str| {
        let word = |c: char| !c.is_alphanumeric() && c != '_';
        before
            .split(word)
            .chain(line.split(word))
            .any(|w| w == name)
    };
    let values: String = VALUES
        .iter()
        .filter(|(name, _)| used(name))
        .map(|(_, made)| format!("    {made}\n"))
        .collect();
    let src = format!(
        "{items}label start {{\n{values}    {before}\n    前\n    {line}\n    後\n    end\n}}\n"
    );
    let reg = registry();
    let program = compile(&src, "main", &reg).ok()?;
    let cfg = VmConfig::default().start("main::start");
    let mut vm = Vm::new(&program, &reg, cfg.clone()).unwrap();
    assert!(matches!(vm.run(), Ok(Yield::Stop { .. })), "{src}");
    // Loaded with the small limit, so the values are not shared with anything
    let bytes = vm.save().unwrap();
    let mut vm = Vm::load(&program, &reg, cfg.max_cost_per_run(Some(LIMIT)), &bytes)
        .unwrap()
        .0;
    vm.resume(Input::Return(Value::Unit)).unwrap();
    match vm.run() {
        Err(e) => {
            // Also in the code that the compiler makes for a method
            assert!(e.line.is_some_and(|l| l > 0), "{line}: {e:?}");
            Some(e.kind == VmErrorKind::CostLimitExceeded)
        }
        // Not the line itself, taken for a line of the text
        Ok(Yield::Stop { args, .. }) if matches!(args.as_slice(), [Value::Str(s)] if s.as_str() == "後") => {
            Some(false)
        }
        r => panic!("{line}: {r:?}"),
    }
}

/// An argument of the type `ty`. `n` is the number to use, `yes` the `bool`, and `long` whether a string is a long one.
fn arg(ty: &T, n: i64, yes: bool, long: bool) -> String {
    let sub = |t: &T| arg(t, n, yes, long);
    let all = |ts: &[T]| ts.iter().map(sub).collect::<Vec<_>>().join(", ");
    match ty {
        T::Tuple(ts) => format!("({})", all(ts)),
        T::Fn(params, to) => {
            let names: Vec<String> = (0..params.len()).map(|i| format!("p{i}")).collect();
            let given = params
                .iter()
                .position(|p| p == &**to)
                .map(|i| names[i].clone());
            format!(
                "|{}| {}",
                names.join(", "),
                given.unwrap_or_else(|| sub(to))
            )
        }
        T::Named(name, args) => match name.as_str() {
            "int" => n.to_string(),
            "float" => "1.0".into(),
            "fixed" => "to_fixed(1.0)".into(),
            "str" if long => "same".into(),
            "str" => "\"b\"".into(),
            "bool" => yes.to_string(),
            "char" => "'b'".into(),
            "Ordering" => "Ordering::Less".into(),
            "Range" => format!("(0..{n})"),
            "list" => format!("[{}]", all(args)),
            "Iter" => format!("[{}].iter()", all(args)),
            "Option" => format!("Some({})", all(args)),
            "map" => "map {}".into(),
            _ => format!("Ok({})", sub(&args[0])),
        },
    }
}

/// Whether some call of `m` on the receiver goes over the limit. `None` if no call compiles.
fn call_over(m: &Method, (recv, ty): &(&str, T), long: bool) -> Option<bool> {
    let mut vars = Vars::new();
    if !m.recv.bind(ty, &mut vars) {
        return None;
    }
    for v in ["T", "U", "K", "V", "A", "B", "E", "F", "S"] {
        if !vars.iter().any(|(n, _)| n == v) {
            vars.push((v.into(), named(if long { "str" } else { "int" })));
        }
    }
    let items = match recv.contains("LONG") {
        true => format!("const LONG: str = \"{}\"\n", "a".repeat(64000)),
        false => String::new(),
    };
    let mut found = None;
    for n in [0, 1, 2, 15_999] {
        for yes in [false, true] {
            let args: Vec<String> = m
                .params
                .iter()
                .map(|p| arg(&p.with(&vars), n, yes, long))
                .collect();
            let call = format!("{recv}.{}({})", m.name, args.join(", "));
            let to = m.to.with(&vars);
            let line = if to.is_unit() {
                call
            } else {
                format!("let out: {to} = {call}")
            };
            match over(&items, "", &line) {
                Some(true) => return Some(true),
                r => found = found.or(r),
            }
        }
    }
    found
}

#[test]
fn every_builtin_method_costs_as_much_as_the_values_it_goes_through() {
    let (int, text) = (|| named("int"), || named("str"));
    let list = |t: T| of("list", vec![t]);
    let many = [
        ("ints", list(int())),
        ("strs", list(text())),
        ("lists", list(list(int()))),
        ("pairs", list(T::Tuple(vec![int(), int()]))),
        ("table", of("map", vec![int(), int()])),
        ("long", text()),
        ("(0..16000)", named("Range")),
        ("(0..16000).iter()", of("Iter", vec![int()])),
        ("(0..16000).map(|i| \"a\")", of("Iter", vec![text()])),
        ("(0..16000).map(|i| [i])", of("Iter", vec![list(int())])),
        (
            "(0..16000).map(|i| (i, i))",
            of("Iter", vec![T::Tuple(vec![int(), int()])]),
        ),
    ];
    let large = [
        ("longs", list(text())),
        ("by_long", of("map", vec![text(), int()])),
        ("long", text()),
        ("(0..3).map(|i| LONG)", of("Iter", vec![text()])),
    ];
    let methods: Vec<Method> = Method::all()
        .into_iter()
        .filter(|m| !NOT_SIZED.contains(&m.ty) && m.name != "join_next")
        .collect();
    let wrong = Mutex::new(vec![]);
    on_threads(&methods, |m| {
        let check = |what: &str, results: Vec<Option<bool>>, free: bool| {
            let results: Vec<bool> = results.into_iter().flatten().collect();
            // On some of the values it may be free (`first` of few elements), but on none only if it is listed
            if results.is_empty() || results.contains(&true) == free {
                let why = if results.is_empty() {
                    "呼べない"
                } else if free {
                    "一覧にあるが、数えている"
                } else {
                    "数えていない"
                };
                wrong
                    .lock()
                    .unwrap()
                    .push(format!("{}.{}（{what}）: {why}", m.ty, m.name));
            }
        };
        let on =
            |values: &[(&str, T)], long| values.iter().map(|v| call_over(m, v, long)).collect();
        check("要素が多い", on(&many, false), listed(FREE_OF_LENGTH, m));
        if listed(LOOKS_INSIDE, m) {
            check("要素が大きい", on(&large, true), false);
        }
    });
    let mut wrong = wrong.into_inner().unwrap();
    wrong.sort();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Operators and statements (what comes before the stop, then what costs).
const OPERATIONS: &[(&str, &str)] = &[
    // The ones no value holds are looked for among all of them
    (
        "let mut rs: list<Receiver<int>> = []
    for _ in 0..1100 {
        let (_tx, rx): (Sender<int>, Receiver<int>) = channel()
        rs.push(rx)
    }",
        "let (_tx, _rx): (Sender<int>, Receiver<int>) = channel()",
    ),
    (
        "let mut fs: list<Fiber<int>> = []
    for i in 0..1100 {
        let f = spawn {
            return i
        }
        let _r = f.join()
        fs.push(f)
    }",
        "let f = spawn {
        return 1
    }",
    ),
    (
        "let (tx, _rx): (Sender<int>, Receiver<int>) = broadcast(1)
    let rs = (0..1000).map(|_| tx.subscribe()).collect()",
        "tx.send(1)",
    ),
    (
        "let (tx, _rx): (Sender<int>, Receiver<int>) = broadcast(1)
    let rs = (0..1000).map(|_| tx.subscribe()).collect()",
        "tx.close()",
    ),
    (
        "let (_tx, rx): (Sender<int>, Receiver<int>) = channel()
    let f = spawn {
        let v = rx.recv()
        return v.unwrap_or(0)
    }
    let mut fs: list<Fiber<int>> = (0..16000).map(|_| f).collect()",
        "select {
        let r = fs.join_next() => {
        }
        else => {
        }
    }",
    ),
    (
        "let other: list<int> = (0..16000).collect()",
        "if ints == other {\n    }",
    ),
    (
        "let a = [ints]\n    let b: list<list<int>> = [(0..16000).collect()]",
        "if a == b {\n    }",
    ),
    (
        "let a = Some(long)\n    let b = Some(same)",
        "if a == b {\n    }",
    ),
    (
        "let a = (1, long)\n    let b = (1, same)",
        "if a != b {\n    }",
    ),
    (
        "let a = Big { text: long }\n    let b = Big { text: same }",
        "if a == b {\n    }",
    ),
    (
        "let a = map { 1: long }\n    let b = map { 1: same }",
        "if a == b {\n    }",
    ),
    ("", "if long == same {\n    }"),
    ("", "if long < same {\n    }"),
    ("", "let o = long.cmp(same)"),
    ("", "let o = (1, long).cmp((1, same))"),
    ("", "let s = long + \"b\""),
    ("", "let s = \"${long}b\""),
    ("", "let s = \"${ints}\""),
    (
        "let e: list<str> = (0..16000).map(|i| \"\").collect()",
        "let s = \"${e}\"",
    ),
    ("", "let v = by_long[same]"),
    ("", "by_long[same] = 2"),
    ("", "by_long[same] += 1"),
    ("", "let m = map { same: 1 }"),
    ("let mut m = map { (1, long): 1 }", "m[(1, same)] = 2"),
    ("let mut m = map { long: [1] }", "m[same][0] = 2"),
    ("let mut m = map { long: [1] }", "m[same].push(2)"),
    ("", "let part = ints[1..]"),
    ("", "let part = long[1..]"),
    ("", "ints.extend(strs.iter().map(|s| 1).collect())"),
    ("", "let a = ints\n    ints.push(1)\n    let c = a"),
    ("", "let a = table\n    table[0] = 1\n    let c = a"),
    // Written through a `&mut` parameter: the copy of a shared list, and the key of the place
    ("", "let a = ints\n    @set(&mut ints[0])\n    let c = a"),
    ("", "@set(&mut by_long[same])"),
    ("", "for k, v in table {\n        break\n    }"),
    ("", "let n = ints.iter().zip(ints.iter()).count()"),
    // The depth of a value of a recursive type is checked when it goes into another
    (
        "let deep = Tree { kids: (0..16000).map(|i| Tree { kids: [] }).collect() }",
        "let t = Tree { kids: [deep] }",
    ),
];

const TYPES: &str = "struct Big {
    text: str,
}
struct Tree {
    kids: list<Tree>,
}
fn set(x: &mut int) {
    x = 1
}
";

#[test]
fn every_operation_costs_as_much_as_the_values_it_goes_through() {
    let wrong = Mutex::new(vec![]);
    on_threads(OPERATIONS, |(before, line)| {
        let r = over(TYPES, before, line);
        if r != Some(true) {
            wrong
                .lock()
                .unwrap()
                .push(format!("{before} / {line}: {r:?}"));
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A type whose methods each run some 50 instructions, and a `fn` that does: each call is under the limit, the sum is over.
const SLOW: &str = "struct Slow {
    n: int,
}
fn work() -> int {
    let mut i = 0
    while i < 12 {
        i += 1
    }
    return i
}
impl Eq for Slow {
    fn eq(self, other: Self) -> bool {
        return work() == 0 || self.n == other.n
    }
}
impl Ord for Slow {
    fn cmp(self, other: Self) -> Ordering {
        return (self.n + work()).cmp(other.n + 12)
    }
}
impl Display for Slow {
    fn fmt(self) -> str {
        return \"${self.n + work()}\"
    }
}
impl Iterator for Slow {
    type Item = int
    fn next(&mut self) -> Option<int> {
        return Some(work())
    }
}
";

/// What runs a `fn` of the script inside one instruction.
const NESTED: &[&str] = &[
    "if a == b {\n    }",
    "if [a] != [b] {\n    }",
    "if Some(a) == Some(b) {\n    }",
    "if (1, a) == (1, b) {\n    }",
    "let r = [a].contains(b)",
    "let mut ys = xs\n    ys.dedup()",
    "if a < b {\n    }",
    "let r = (1, a).cmp((1, b))",
    "let r = [a, b].sorted()",
    "xs.sort()",
    "let r = [a, b].min()",
    "let r = [a, b].max()",
    "let r = [a, b].iter().max()",
    "let r = [a].binary_search(b)",
    "let r = [1, 2].min_by_key(|x| a)",
    "let r = [1, 2].iter().max_by_key(|x| a)",
    "let r = [1, 2].sorted_by_key(|x| a)",
    "let r = \"${a}\"",
    "let r = \"x ${[a]}\"",
    "let r = a.to_string()",
    "let r = a.take(1).count()",
    "for x in a {\n        break\n    }",
    "let r: list<int> = a.take(1).collect()",
];

#[test]
fn a_fn_run_inside_an_instruction_costs_its_instructions() {
    let before = "let a = Slow { n: 1 }\n    let b = Slow { n: 1 }\n    let mut xs = [a, b]";
    let mut wrong = vec![];
    for line in NESTED {
        let r = over(SLOW, before, &repeated(line));
        if r != Some(true) {
            wrong.push(format!("{line}: {r:?}"));
        }
    }
    // Every method that takes a function: it is called for some element
    for m in Method::all() {
        if m.ty == "Fiber" || !m.params.iter().any(|p| matches!(p, T::Fn(..))) {
            continue;
        }
        let results: Vec<bool> = [
            "[1, 2]",
            "[1, 2].iter()",
            "(1..3)",
            "Some(1)",
            "None",
            "Ok(1)",
            "Err(1)",
            "map { 1: 1 }",
        ]
        .iter()
        .filter_map(|recv| slow_call(&m, recv))
        .collect();
        if !results.contains(&true) {
            wrong.push(format!("{}.{}: {results:?}", m.ty, m.name));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn repeated(line: &str) -> String {
    format!("for k in 0..6 {{\n    {line}\n    }}")
}

fn slow_call(m: &Method, recv: &str) -> Option<bool> {
    let vars: Vars = ["T", "U", "K", "V", "A", "B", "E", "F", "S"]
        .map(|v| (v.into(), named("int")))
        .into();
    let args: Vec<String> = m
        .params
        .iter()
        .map(|p| match arg(&p.with(&vars), 1, true, false) {
            f if matches!(p, T::Fn(..)) => {
                let (params, body) = f[1..].split_once('|').unwrap();
                format!("|{params}| {{\n        let w = work()\n        {body}\n    }}")
            }
            a => a,
        })
        .collect();
    let (ty, to) = (m.recv.with(&vars), m.to.with(&vars));
    let call = format!("r.{}({})", m.name, args.join(", "));
    let line = match &to {
        t if t.is_unit() => call,
        // What is made lazily is made when it is taken
        T::Named(n, _) if n == "Iter" => format!("let out = {call}.count()"),
        _ => format!("let out: {to} = {call}"),
    };
    over(
        SLOW,
        "",
        &repeated(&format!("let mut r: {ty} = {recv}\n    {line}")),
    )
}
