//! Every built-in method, from the table of the compiler (`reference::builtin_methods`): random calls of each go on the same
//! after saving and loading, and a value made again and again by the same method never brings the host down

#![cfg(feature = "reference")]

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use super::*;
use yomi_core::reference::{BuiltinMethod, builtin_methods};

/// Methods that no random script here calls, with the reason. The list may only shrink.
const UNUSED: &[(&str, &str, &str)] = &[];

#[derive(Clone, Debug, PartialEq)]
pub(super) enum T {
    /// A type by name, with its arguments (`int`, `list<T>`, `Ordering`).
    Named(String, Vec<T>),
    Tuple(Vec<T>),
    Fn(Vec<T>, Box<T>),
}

pub(super) fn named(name: &str) -> T {
    T::Named(name.into(), vec![])
}

pub(super) fn of(name: &str, args: Vec<T>) -> T {
    T::Named(name.into(), args)
}

impl T {
    /// A type variable of a signature (one capital letter).
    fn var(&self) -> Option<&str> {
        match self {
            T::Named(n, a) if a.is_empty() && n.len() == 1 => Some(n),
            _ => None,
        }
    }

    pub(super) fn is_unit(&self) -> bool {
        matches!(self, T::Tuple(ts) if ts.is_empty())
    }

    fn has(&self, name: &str) -> bool {
        match self {
            T::Named(n, ts) => n == name || ts.iter().any(|t| t.has(name)),
            T::Tuple(ts) => ts.iter().any(|t| t.has(name)),
            T::Fn(..) => name == "fn",
        }
    }

    pub(super) fn with(&self, vars: &Vars) -> T {
        if let Some((_, t)) = self.var().and_then(|v| vars.iter().find(|(n, _)| n == v)) {
            return t.clone();
        }
        let all = |ts: &[T]| ts.iter().map(|t| t.with(vars)).collect();
        match self {
            T::Named(n, ts) => T::Named(n.clone(), all(ts)),
            T::Tuple(ts) => T::Tuple(all(ts)),
            T::Fn(ts, r) => T::Fn(all(ts), Box::new(r.with(vars))),
        }
    }

    /// Binds the variables of `self` so that it becomes `t`.
    pub(super) fn bind(&self, t: &T, vars: &mut Vars) -> bool {
        if let Some(v) = self.var() {
            if let Some((_, old)) = vars.iter().find(|(n, _)| n == v) {
                return old == t;
            }
            vars.push((v.into(), t.clone()));
            return true;
        }
        let mut all =
            |a: &[T], b: &[T]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.bind(b, vars));
        match (self, t) {
            (T::Named(n, a), T::Named(m, b)) => n == m && all(a, b),
            (T::Tuple(a), T::Tuple(b)) => all(a, b),
            _ => false,
        }
    }
}

pub(super) type Vars = Vec<(String, T)>;

impl std::fmt::Display for T {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let list = |ts: &[T]| ts.iter().map(T::to_string).collect::<Vec<_>>().join(", ");
        match self {
            T::Named(n, ts) if ts.is_empty() => write!(f, "{n}"),
            T::Named(n, ts) => write!(f, "{n}<{}>", list(ts)),
            T::Tuple(ts) => write!(f, "({})", list(ts)),
            T::Fn(ts, r) => write!(f, "fn({}) -> {r}", list(ts)),
        }
    }
}

/// Reads the types of a signature.
struct Read<'a>(&'a str);

impl Read<'_> {
    fn eat(&mut self, s: &str) -> bool {
        self.0 = self.0.trim_start();
        let rest = self.0.strip_prefix(s);
        self.0 = rest.unwrap_or(self.0);
        rest.is_some()
    }

    fn word(&mut self) -> String {
        self.0 = self.0.trim_start();
        let end = self.0.find(|c: char| !c.is_alphanumeric() && c != '_');
        let (w, rest) = self.0.split_at(end.unwrap_or(self.0.len()));
        self.0 = rest;
        w.into()
    }

    fn list(&mut self, end: &str, mut one: impl FnMut(&mut Self) -> T) -> Vec<T> {
        let mut out = vec![];
        while !self.eat(end) {
            out.push(one(self));
            self.eat(",");
        }
        out
    }

    fn ty(&mut self) -> T {
        if self.eat("(") {
            return T::Tuple(self.list(")", Self::ty));
        }
        let name = self.word();
        assert!(!name.is_empty(), "a type at {:?}", self.0);
        if name == "fn" {
            assert!(self.eat("("));
            let params = self.list(")", Self::ty);
            let to = if self.eat("->") {
                self.ty()
            } else {
                T::Tuple(vec![])
            };
            return T::Fn(params, Box::new(to));
        }
        let args = if self.eat("<") {
            self.list(">", Self::ty)
        } else {
            vec![]
        };
        T::Named(name, args)
    }
}

pub(super) struct Method {
    pub(super) ty: &'static str,
    pub(super) name: &'static str,
    pub(super) recv: T,
    pub(super) params: Vec<T>,
    pub(super) to: T,
}

impl Method {
    fn new(m: BuiltinMethod) -> Self {
        let mut r = Read(m.signature);
        assert!(r.eat("("), "{m:?}");
        let params = r.list(")", |r| {
            r.word();
            assert!(r.eat(":"));
            r.ty()
        });
        let to = if r.eat("->") {
            r.ty()
        } else {
            T::Tuple(vec![])
        };
        assert_eq!(r.0, "", "{m:?}");
        let var = |s: &str| named(s);
        let recv = match (m.ty, m.name) {
            // Methods for elements of a certain shape, which the signature does not say
            ("list", "join") => of("list", vec![named("str")]),
            ("list", "flatten") => of("list", vec![of("list", vec![var("T")])]),
            ("list", "concat") => of("list", vec![of("list", vec![var("U")])]),
            ("list", "unzip") => of("list", vec![T::Tuple(vec![var("A"), var("B")])]),
            ("list", "join_next") => of("list", vec![of("Fiber", vec![var("U")])]),
            ("list" | "Option" | "Iter" | "Fiber" | "Sender" | "Receiver", _) => {
                of(m.ty, vec![var("T")])
            }
            ("map", _) => of("map", vec![var("K"), var("V")]),
            ("Result", _) => of("Result", vec![var("T"), var("E")]),
            _ => named(m.ty),
        };
        Method {
            ty: m.ty,
            name: m.name,
            recv,
            params,
            to,
        }
    }

    pub(super) fn all() -> Vec<Method> {
        builtin_methods().map(Method::new).collect()
    }
}

/// An iterator written in the script, whose `next` fails at some lengths.
const ITEMS: &str = "struct Steps {
    n: int,
}
impl Iterator for Steps {
    type Item = int
    fn next(&mut self) -> Option<int> {
        self.n -= 1
        if self.n < 0 { None } else { Some(12 / (self.n - 3)) }
    }
}
";

struct Gen<'a> {
    rng: Rng,
    methods: &'a [Method],
    /// The variables in scope, with their types.
    vars: Vec<(String, T)>,
    names: usize,
}

impl Gen<'_> {
    fn name(&mut self) -> String {
        self.names += 1;
        format!("v{}", self.names)
    }

    /// A type for a variable of a signature. Mostly `int`, which every method takes.
    fn elem(&mut self) -> T {
        let names = ["int", "int", "int", "str", "char", "bool", "fixed"];
        let name = *self.rng.pick(&names);
        named(name)
    }

    fn fill(&mut self, ty: &T, vars: &mut Vars) {
        if let Some(v) = ty.var() {
            if !vars.iter().any(|(n, _)| n == v) {
                let t = self.elem();
                vars.push((v.into(), t));
            }
            return;
        }
        match ty {
            T::Named(_, ts) | T::Tuple(ts) => ts.iter().for_each(|t| self.fill(t, vars)),
            T::Fn(ts, r) => {
                ts.iter().for_each(|t| self.fill(t, vars));
                self.fill(r, vars);
            }
        }
    }

    /// The types of the variables of `m`, with those already chosen.
    fn choose(&mut self, m: &Method, mut vars: Vars) -> Vars {
        self.fill(&m.recv, &mut vars);
        m.params.iter().for_each(|p| self.fill(p, &mut vars));
        self.fill(&m.to, &mut vars);
        vars
    }

    fn call(&mut self, recv: &str, m: &Method, vars: &Vars, depth: usize) -> String {
        let args: Vec<String> = m
            .params
            .iter()
            .map(|p| self.expr(&p.with(vars), depth))
            .collect();
        format!("{recv}.{}({})", m.name, args.join(", "))
    }

    fn expr(&mut self, ty: &T, depth: usize) -> String {
        if let T::Fn(params, to) = ty {
            let from = self.vars.len();
            let names: Vec<String> = params
                .iter()
                .map(|p| {
                    let n = self.name();
                    self.vars.push((n.clone(), p.clone()));
                    n
                })
                .collect();
            let body = self.expr(to, depth.min(1));
            self.vars.truncate(from);
            return format!("|{}| {body}", names.join(", "));
        }
        let held: Vec<String> = self
            .vars
            .iter()
            .filter(|(_, t)| t == ty)
            .map(|(n, _)| n.clone())
            .collect();
        if !held.is_empty() && self.rng.chance(2, 3) {
            return self.rng.pick(&held).clone();
        }
        if depth > 0 && self.rng.chance(1, 2) {
            let methods = self.methods;
            let m = self.rng.pick(methods);
            let mut vars = Vars::new();
            // `parse` and the like take their type from around them
            let waits = ["Fiber", "Sender", "Receiver"].contains(&m.ty) || m.name == "join_next";
            if !waits && m.to.bind(ty, &mut vars) {
                let vars = self.choose(m, vars);
                let recv = self.expr(&m.recv.with(&vars), depth - 1);
                return self.call(&format!("({recv})"), m, &vars, depth - 1);
            }
        }
        self.literal(ty, depth.saturating_sub(1))
    }

    fn literal(&mut self, ty: &T, depth: usize) -> String {
        let (name, args) = match ty {
            T::Tuple(ts) => {
                let parts: Vec<String> = ts.iter().map(|t| self.expr(t, depth)).collect();
                return format!("({})", parts.join(", "));
            }
            T::Named(n, args) => (n.as_str(), args),
            T::Fn(..) => unreachable!(),
        };
        let some = |g: &mut Self, t: &T| -> Vec<String> {
            (0..g.rng.below(4)).map(|_| g.expr(t, depth)).collect()
        };
        match name {
            "int" => {
                let edges = ["9223372036854775807", "-9223372036854775807", "-1", "64"];
                if self.rng.chance(1, 8) {
                    return (*self.rng.pick(&edges)).into();
                }
                self.rng.below(5).to_string()
            }
            "float" => (*self.rng.pick(&["0.0", "1.5", "-2.25", "1e300"])).into(),
            "fixed" => format!("to_fixed({})", self.rng.pick(&["0.0", "1.5", "-2.25"])),
            "str" => (*self.rng.pick(&["\"\"", "\"a b\"", "\"あx\"", "\"12\""])).into(),
            "bool" => (*self.rng.pick(&["true", "false"])).into(),
            "char" => (*self.rng.pick(&["'a'", "'Z'", "'7'", "'あ'"])).into(),
            "Ordering" => {
                (*self
                    .rng
                    .pick(&["Ordering::Less", "Ordering::Equal", "Ordering::Greater"]))
                .into()
            }
            "Range" => format!("(0..{})", self.rng.below(5)),
            "list" => format!("[{}]", some(self, &args[0]).join(", ")),
            "map" => {
                let n = self.rng.below(3);
                let pairs: Vec<String> = (0..n)
                    .map(|_| {
                        let (k, v) = (self.expr(&args[0], 0), self.expr(&args[1], depth));
                        format!("{k}: {v}")
                    })
                    .collect();
                format!("map {{ {} }}", pairs.join(", "))
            }
            "Option" if self.rng.chance(1, 4) => "None".into(),
            "Option" => format!("Some({})", self.expr(&args[0], depth)),
            "Result" if self.rng.chance(1, 2) => format!("Ok({})", self.expr(&args[0], depth)),
            "Result" => format!("Err({})", self.expr(&args[1], depth)),
            "Iter" if args[0] == named("int") && self.rng.chance(1, 3) => {
                format!("Steps {{ n: {} }}.take(9)", self.rng.below(6))
            }
            "Iter" => format!("[{}].iter()", some(self, &args[0]).join(", ")),
            other => panic!("no literal of {other}"),
        }
    }

    /// The lines that make the receiver `r` of type `ty`.
    fn receiver(&mut self, ty: &T, depth: usize) -> String {
        let T::Named(name, args) = ty else {
            unreachable!("{ty}")
        };
        let inner = args.first().map(T::to_string).unwrap_or_default();
        match name.as_str() {
            "Sender" | "Receiver" => {
                let (tx, rx) = if name == "Sender" {
                    ("r", "o")
                } else {
                    ("o", "r")
                };
                let v = self.expr(&args[0], 0);
                format!(
                    "    let ({tx}, {rx}): (Sender<{inner}>, Receiver<{inner}>) = channel()\n    let sent = {tx}.try_send({v})\n"
                )
            }
            "Fiber" => {
                let v = self.expr(&args[0], 0);
                format!("    let r: {ty} = spawn {{\n        return {v}\n    }}\n")
            }
            "list" if ty.has("Fiber") => {
                "    let h = spawn {\n        return 1\n    }\n    let mut r = [h]\n".to_string()
            }
            _ => format!("    let mut r: {ty} = {}\n", self.expr(ty, depth)),
        }
    }
}

/// `${…}` of a value, if it can be shown.
fn shown(name: &str, ty: &T) -> String {
    match ty {
        T::Named(n, args) if n == "Iter" && !args[0].has("Iter") => {
            format!("後 ${{{name}.collect()}}")
        }
        t if t.is_unit()
            || ["Iter", "fn", "Fiber", "Sender", "Receiver", "JoinError"]
                .iter()
                .any(|n| t.has(n)) =>
        {
            "後".into()
        }
        _ => format!("後 ${{{name}}}"),
    }
}

/// A script that calls `m` once between stop points.
fn script(methods: &[Method], m: &Method, seed: u64) -> String {
    let mut g = Gen {
        rng: Rng::new(seed),
        methods,
        vars: vec![],
        names: 0,
    };
    let vars = g.choose(m, vec![]);
    let (recv, to) = (m.recv.with(&vars), m.to.with(&vars));
    let head = g.receiver(&recv, 2);
    let call = g.call("r", m, &vars, 2);
    let line = if to.is_unit() {
        call
    } else {
        format!("let out: {to} = {call}")
    };
    let after = if to.is_unit() {
        "後".into()
    } else {
        shown("out", &to)
    };
    let left = shown("r", &recv);
    format!(
        "{ITEMS}label start {{\n{head}    前\n    {line}\n    {after}\n    {left}\n    end\n}}\n"
    )
}

/// The results of the runs, with the VM saved and loaded at every stop point if `load`.
fn run(prog: &Program, reg: &Registry, load: bool) -> Vec<String> {
    let mut vm = Vm::new(prog, reg, config()).unwrap();
    let mut out = vec![];
    for _ in 0..20 {
        let s = step(&mut vm);
        out.push(format!("{s:?}"));
        let Ok(y @ Yield::Stop { .. }) = s else { break };
        if load {
            let bytes = vm.save().unwrap();
            vm = Vm::load(prog, reg, config(), &bytes).unwrap().0;
        }
        vm.resume(Input::Return(answer(reg, &y))).unwrap();
    }
    out
}

/// Runs `check` for each item on a few threads with the stack that the spec asks of a host.
pub(super) fn on_threads<I: Sync>(items: &[I], check: impl Fn(&I) + Sync) {
    // Builds without optimization use many times more stack (`SECURITY.md`)
    let stack = if cfg!(debug_assertions) {
        16 << 20
    } else {
        1 << 20
    };
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            std::thread::Builder::new()
                .stack_size(stack)
                .spawn_scoped(s, || {
                    while let Some(i) = items.get(next.fetch_add(1, Relaxed)) {
                        check(i);
                    }
                })
                .unwrap();
        }
    });
}

#[test]
fn every_builtin_method_goes_on_the_same_after_loading() {
    let methods = Method::all();
    let reg = registry();
    let unused = Mutex::new(vec![]);
    on_threads(&methods, |m| {
        let id = m.ty.len() * 1000 + m.name.bytes().map(usize::from).sum::<usize>();
        let wanted = case_count().div_ceil(75);
        let mut ran = 0;
        for i in 0..wanted * 40 {
            let seed = base_seed() + 0xF00_0000 + (id * 100_000 + i) as u64;
            let src = script(&methods, m, seed);
            // Not every choice of types and arguments fits every method
            let Ok(prog) = compile(&src, "main", &reg) else {
                continue;
            };
            let r = catch_unwind(AssertUnwindSafe(|| {
                assert_eq!(run(&prog, &reg, false), run(&prog, &reg, true));
            }));
            if let Err(p) = r {
                eprintln!("--- 失敗した台本（{}.{} seed={seed}）\n{src}", m.ty, m.name);
                std::panic::resume_unwind(p);
            }
            ran += 1;
            if ran == wanted {
                break;
            }
        }
        if ran == 0 {
            unused.lock().unwrap().push((m.ty, m.name));
        }
    });
    let mut unused = unused.into_inner().unwrap();
    unused.sort_unstable();
    let mut listed: Vec<_> = UNUSED.iter().map(|(t, n, _)| (*t, *n)).collect();
    listed.sort_unstable();
    assert_eq!(unused, listed, "methods that no script here calls");
}

/// Values that grow without a built-in method: the declarations, the first value, and the next one from `r`.
const GROWN: &[(&str, &str, &str)] = &[
    (
        "",
        "let mut r: fn(int) -> int = |x| x",
        "let f = r\n        r = |x| f(x) + 1",
    ),
    (
        "enum Node {\n    Leaf,\n    Next(Node),\n}\n",
        "let mut r = Node::Leaf",
        "r = Node::Next(r)",
    ),
    (
        "enum Node {\n    Leaf,\n    Two(Node, Node),\n}\n",
        "let mut r = Node::Leaf",
        "r = Node::Two(r, r)",
    ),
    (
        "struct Tree {\n    kids: list<Tree>,\n}\n",
        "let mut r = Tree { kids: [] }",
        "r = Tree { kids: [r, r] }",
    ),
];

/// The scripts that make a value again and again: `(what, script)`.
fn repeated(methods: &[Method]) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut add = |what: String, items: &str, first: &str, next: &str, last: &str| {
        let src = format!(
            "{items}label start {{\n    {first}\n    for _i in 0..5000 {{\n        {next}\n    }}\n    {last}\n    end\n}}\n"
        );
        out.push((what, src));
    };
    for (items, first, next) in GROWN {
        add(next.to_string(), items, first, next, "後");
    }
    let reg = registry();
    for m in methods {
        if ["Fiber", "Sender", "Receiver"].contains(&m.ty) || m.name == "join_next" {
            continue;
        }
        let mut vars: Vars = vec![];
        for v in ["T", "U", "K", "V", "A", "B", "E", "F"] {
            vars.push((v.into(), named("int")));
        }
        let recv = m.recv.with(&vars);
        let to = m.to.with(&vars);
        if to != recv && !to.is_unit() {
            continue;
        }
        for of_itself in [false, true] {
            if of_itself && !m.params.iter().any(|p| p.with(&vars) == recv) {
                continue;
            }
            // The first choice of arguments that compiles
            for seed in 0..60 {
                let mut g = Gen {
                    rng: Rng::new(seed),
                    methods,
                    vars: vec![],
                    names: 0,
                };
                let first = format!("let mut r: {recv} = {}", g.literal(&recv, 0));
                let args: Vec<String> = m
                    .params
                    .iter()
                    .map(|p| p.with(&vars))
                    .map(|p| match of_itself && p == recv {
                        true => "r".into(),
                        false => g.expr(&p, 0),
                    })
                    .collect();
                let call = format!("r.{}({})", m.name, args.join(", "));
                let next = match to.is_unit() {
                    true => call,
                    false => format!("r = {call}"),
                };
                let last = shown("r", &recv);
                let src = format!(
                    "{ITEMS}label start {{\n    {first}\n    {next}\n    {last}\n    end\n}}\n"
                );
                if compile(&src, "main", &reg).is_ok() {
                    add(format!("{}: {next}", m.ty), ITEMS, &first, &next, &last);
                    break;
                }
            }
        }
    }
    out
}

/// A stack overflow would end the whole test run, so it cannot pass unseen.
#[test]
fn a_value_made_again_and_again_never_brings_the_host_down() {
    let methods = Method::all();
    let scripts = repeated(&methods);
    // The lazy steps are what grow without end
    let lazy = scripts
        .iter()
        .filter(|(w, _)| w.starts_with("Iter: "))
        .count();
    assert!(lazy >= 10, "{lazy}");
    let running = Mutex::new(Vec::<String>::new());
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::scope(|s| {
        s.spawn(|| {
            let done = Mutex::new(done);
            on_threads(&scripts, |(what, src)| {
                running.lock().unwrap().push(what.clone());
                let reg = registry();
                let prog = compile(src, "main", &reg)
                    .unwrap_or_else(|d| panic!("{}\n{src}", show_diags(&d)));
                let cfg = VmConfig::default().start("main::start");
                let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
                if vm.run().is_ok() {
                    let _ = vm.save();
                }
                drop(vm);
                running.lock().unwrap().retain(|w| w != what);
                done.lock().unwrap().send(()).unwrap();
            });
        });
        for _ in &scripts {
            if wait.recv_timeout(Duration::from_secs(120)).is_err() {
                eprintln!("終わらない: {:?}", running.lock().unwrap());
                std::process::abort();
            }
        }
    });
}
