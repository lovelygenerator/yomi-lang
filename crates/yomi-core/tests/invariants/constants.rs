//! One expression computed in different ways gives one value or one error (`spec/language/03-items/02-constants.md`): as a
//! `const`, in a `const fn` called from a `const`, and while running, with its literals and with variables, fields and
//! elements that hold them

use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
enum T {
    Int,
    Float,
    Fixed,
    Bool,
    Str,
    Char,
    List,
    Opt,
    Pair,
    Pos,
}

impl T {
    fn name(self) -> &'static str {
        match self {
            T::Int => "int",
            T::Float => "float",
            T::Fixed => "fixed",
            T::Bool => "bool",
            T::Str => "str",
            T::Char => "char",
            T::List => "list<int>",
            T::Opt => "Option<fixed>",
            T::Pair => "(int, str)",
            T::Pos => "Pos",
        }
    }
}

const ALL: [T; 10] = [
    T::Int,
    T::Float,
    T::Fixed,
    T::Bool,
    T::Str,
    T::Char,
    T::List,
    T::Opt,
    T::Pair,
    T::Pos,
];

const INTS: [&str; 14] = [
    "0",
    "1",
    "2",
    "3",
    "7",
    "-1",
    "-2",
    "-7",
    "62",
    "63",
    "64",
    "1000000007",
    "9223372036854775807",
    "(-9223372036854775807 - 1)",
];
const FLOATS: [&str; 10] = [
    "0.0", "-0.0", "1.0", "0.1", "-2.5", "3.0", "1e300", "-1e300", "1e-300", "7.25",
];
const FIXEDS: [&str; 9] = [
    "0.0fx",
    "1.0fx",
    "0.5fx",
    "-0.25fx",
    "3.0fx",
    "-7.75fx",
    "0.00001fx",
    "100000.0fx",
    "-100000.0fx",
];
const STRS: [&str; 5] = ["\"\"", "\"a\"", "\"ab\"", "\"あ\"", "\"B\""];

struct Gen {
    rng: Rng,
    /// The literals, which `@n@` stands for.
    literals: Vec<(T, &'static str)>,
}

impl Gen {
    fn literal(&mut self, t: T) -> String {
        let text = match t {
            T::Int => *self.rng.pick(&INTS),
            T::Float => *self.rng.pick(&FLOATS),
            T::Fixed => *self.rng.pick(&FIXEDS),
            T::Bool => *self.rng.pick(&["true", "false"]),
            T::Str => *self.rng.pick(&STRS),
            T::Char => *self.rng.pick(&["'a'", "'b'", "'あ'"]),
            _ => unreachable!(),
        };
        self.literals.push((t, text));
        format!("@{}@", self.literals.len() - 1)
    }

    fn expr(&mut self, t: T, depth: usize) -> String {
        let leaf = depth == 0 || self.rng.chance(1, 6);
        let d = depth.saturating_sub(1);
        if !leaf && self.rng.chance(1, 8) {
            let (c, a, b) = (self.expr(T::Bool, d), self.expr(t, d), self.expr(t, d));
            return format!("(if {c} {{ {a} }} else {{ {b} }})");
        }
        match t {
            T::Pos => format!(
                "Pos {{ x: {}, y: {} }}",
                self.expr(T::Int, d),
                self.expr(T::Float, d)
            ),
            T::Pair => format!("({}, {})", self.expr(T::Int, d), self.expr(T::Str, d)),
            T::List => {
                let items: Vec<String> = (0..1 + self.rng.below(3))
                    .map(|_| self.expr(T::Int, d))
                    .collect();
                format!("[{}]", items.join(", "))
            }
            T::Opt => format!("Some({})", self.expr(T::Fixed, d)),
            T::Char => self.literal(t),
            _ if leaf => self.literal(t),
            T::Int => {
                let ops = ["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>", "-", "!"];
                let i = self.rng.below(ops.len());
                let a = self.expr(t, d);
                if i >= 10 {
                    format!("({}({a}))", ops[i])
                } else {
                    format!("({a} {} {})", ops[i], self.expr(t, d))
                }
            }
            T::Float | T::Fixed => {
                let i = self.rng.below(6);
                let a = self.expr(t, d);
                if i == 5 {
                    format!("(-({a}))")
                } else {
                    let op = ["+", "-", "*", "/", "%"][i];
                    format!("({a} {op} {})", self.expr(t, d))
                }
            }
            T::Str => {
                let of = *self.rng.pick(&ALL);
                match self.rng.below(2) {
                    0 => format!("({} + {})", self.expr(t, d), self.expr(t, d)),
                    _ => format!("\"<${{{}}}>\"", self.expr(of, d)),
                }
            }
            T::Bool => match self.rng.below(5) {
                0 => format!("(!{})", self.expr(t, d)),
                1 => format!("({} && {})", self.expr(t, d), self.expr(t, d)),
                2 => format!("({} || {})", self.expr(t, d), self.expr(t, d)),
                3 => {
                    let of = *self.rng.pick(&ALL);
                    let op = *self.rng.pick(&["==", "!="]);
                    format!("({} {op} {})", self.expr(of, d), self.expr(of, d))
                }
                _ => {
                    let of =
                        *self
                            .rng
                            .pick(&[T::Int, T::Float, T::Fixed, T::Str, T::Char, T::Bool]);
                    let op = *self.rng.pick(&["<", "<=", ">", ">="]);
                    format!("({} {op} {})", self.expr(of, d), self.expr(of, d))
                }
            },
        }
    }
}

/// `expr` with `of(n)` for each literal.
fn put(expr: &str, of: impl Fn(usize) -> String) -> String {
    let words = expr.split('@').enumerate();
    words
        .map(|(i, w)| match i % 2 {
            1 => of(w.parse().unwrap()),
            _ => w.to_string(),
        })
        .collect()
}

/// What `start` says, or the code of the error of compiling (the one inside `const_eval_failed`) or running.
fn outcome(decls: &str, body: &str, reg: &Registry) -> String {
    let src = format!(
        "struct Pos {{\n    x: int,\n    y: float,\n}}\n{decls}\nlabel start {{\n{body}\nend\n}}\n"
    );
    let program = match yomi_core::compile(
        &[yomi_core::Source::core("main", &src)],
        reg,
        &Default::default(),
    ) {
        Ok((p, _)) => p,
        Err(all) => {
            let d = &all[0];
            return match d.args.iter().find(|(n, _)| *n == "error") {
                Some((_, yomi_core::DiagArg::Str(code))) => code.to_string(),
                _ => format!("{d:?}\n{src}"),
            };
        }
    };
    match Vm::new(&program, reg, config()).unwrap().run() {
        Ok(Yield::Stop { args, .. }) => format!("= {}", args[0].to_text()),
        Ok(y) => format!("{y:?}"),
        Err(e) => e.kind.code().to_string(),
    }
}

// @spec: const-fn.runtime-call const-fn.eval const.eval-error const.constant-expr
#[test]
fn an_expression_has_one_value_however_it_is_computed() {
    let reg = registry();
    let (mut values, mut errors) = (0, 0);
    for case in 0..case_count() * 4 {
        let seed = base_seed() + 0xc000 + case as u64;
        let mut g = Gen {
            rng: Rng::new(seed),
            literals: Vec::new(),
        };
        let t = *g.rng.pick(&ALL);
        let depth = 1 + g.rng.below(4);
        let e = g.expr(t, depth);
        let (t, all) = (t.name(), &g.literals);
        let list = |f: &dyn Fn(usize) -> String, sep: &str| -> String {
            (0..all.len()).map(f).collect::<Vec<_>>().join(sep)
        };
        let written = put(&e, |n| all[n].1.to_string());
        let named = put(&e, |n| format!("v{n}"));
        let params = list(&|n| format!("v{n}: {}", all[n].0.name()), ", ");
        let args = list(&|n| all[n].1.to_string(), ", ");
        let lets = list(
            &|n| {
                format!(
                    "let mut v{n}: {} = {}\nv{n} = v{n}",
                    all[n].0.name(),
                    all[n].1
                )
            },
            "\n",
        );
        let func = format!("const fn f({params}) -> {t} {{\n{named}\n}}");
        let say = |v: &str| format!("@ui::say(\"${{{v}}}\")");
        let forms = [
            ("const", format!("const A: {t} = {written}"), say("A")),
            (
                "const fn in a const",
                format!("{func}\nconst A: {t} = f({args})"),
                say("A"),
            ),
            (
                "written",
                String::new(),
                format!("let a: {t} = {written}\n{}", say("a")),
            ),
            (
                "variables",
                String::new(),
                format!("{lets}\nlet a: {t} = {named}\n{}", say("a")),
            ),
            (
                "variables of the module",
                list(
                    &|n| format!("save var v{n}: {} = {}", all[n].0.name(), all[n].1),
                    "\n",
                ),
                format!("let a: {t} = {named}\n{}", say("a")),
            ),
            (
                "fields in a method",
                format!(
                    "struct Held {{\n{}\n}}\nimpl Held {{\nfn get(&self) -> {t} {{\nlet s = self\n{}\n}}\n}}",
                    list(&|n| format!("v{n}: {},", all[n].0.name()), "\n"),
                    put(&e, |n| format!("s.v{n}")),
                ),
                format!(
                    "let h = Held {{ {} }}\n{}",
                    list(&|n| format!("v{n}: {}", all[n].1), ", "),
                    say("h.get()")
                ),
            ),
            (
                "elements, references and a generic fn",
                format!(
                    "fn same<T>(x: T) -> T {{\nx\n}}\nfn get({}) -> {t} {{\n{}\n}}",
                    list(&|n| format!("v{n}: &mut list<{}>", all[n].0.name()), ", "),
                    put(&e, |n| format!("same(v{n}[{}])", n % 2)),
                ),
                format!(
                    "{}\nlet a = get({})\n{}",
                    list(
                        &|n| format!(
                            "let mut l{n}: list<{}> = [{1}, {1}]",
                            all[n].0.name(),
                            all[n].1
                        ),
                        "\n"
                    ),
                    list(&|n| format!("&mut l{n}"), ", "),
                    say("a")
                ),
            ),
            (
                "a lambda",
                String::new(),
                format!(
                    "{lets}\nlet f = || {{\nlet a: {t} = {named}\na\n}}\n{}",
                    say("f()")
                ),
            ),
            (
                "const fn while running",
                func.clone(),
                format!("let a: {t} = f({args})\n{}", say("a")),
            ),
        ];
        let got: Vec<(&str, String)> = forms
            .iter()
            .map(|(what, decls, body)| (*what, outcome(decls, body, &reg)))
            .collect();
        assert!(
            got.iter().all(|(_, v)| *v == got[0].1),
            "seed={seed}\n{written}\n{got:#?}"
        );
        match got[0].1.starts_with('=') {
            true => values += 1,
            false => errors += 1,
        }
    }
    assert!(
        values > errors && errors > case_count() / 4,
        "{values} {errors}"
    );
}
