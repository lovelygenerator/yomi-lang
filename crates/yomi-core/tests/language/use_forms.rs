//! Every way to write the path of a `use`, in every place a `use` can be: all reach the same items
//! (`spec/language/09-modules/03-use.md`), and the same identities for the speakers of the script DSL
//! (`spec/dsl/script/01-lines.md`).

use std::collections::BTreeMap;

use yomi_core::{CompileOptions, Registry, Source, Sugar, Value, Vm, VmConfig, Yield, compile};

use crate::util::{args_of, compile_modules, resume, run_all, ui_registry};

/// What the module holds. Every item leads to 5.
const LIB: &str = "\
pub const C: int = 5
pub save var v: int = 5
pub type L = int
pub fn f() -> int { 5 }
pub struct S { pub n: int }
impl S {
    pub const K: int = 5
    pub fn new(n: int) -> S { S { n: n } }
    pub fn get(&self) -> int { self.n }
}
pub enum E { A, B(int) }
";

/// The items used from the module, each with an expression with `@` for its name.
const USES: [(&str, &str); 9] = [
    ("C", "@"),
    ("v", "@"),
    ("f", "@()"),
    ("f", "(|| @())()"),
    ("S", "@ { n: 5 }.get()"),
    ("S", "@::new(5).n + @::K - 5"),
    ("E", "match @::B(5) { @::A => 0, @::B(n) => n }"),
    ("E", "if let @::B(n) = @::B(5) { n } else { 0 }"),
    ("L", "{ let x: @ = 5; x }"),
];

/// Where the module is from the module that uses it: `(user, module)`.
const PLACES: [(&str, &str); 6] = [
    ("main", "lib"),
    ("main", "a::lib"),
    ("a::user", "lib"),
    ("a::user", "a::lib"),
    ("a::user", "a::user::lib"),
    ("a::b::user", "a::lib"),
];

/// The paths that lead from `user` to `module`.
fn paths(user: &str, module: &str) -> Vec<String> {
    let mut out = vec![
        module.to_string(),
        format!("crate::{module}"),
        "facade::lib".to_string(),
        "crate::facade::lib".to_string(),
    ];
    let user: Vec<&str> = user.split("::").collect();
    let module: Vec<&str> = module.split("::").collect();
    if module.starts_with(&user) {
        out.push(format!("self::{}", module[user.len()..].join("::")));
    }
    for up in 1..user.len() {
        let parent = &user[..user.len() - up];
        if module.starts_with(parent) {
            let rest = module[parent.len()..].join("::");
            out.push(format!("{}{rest}", "super::".repeat(up)));
        }
    }
    out
}

/// The `use`s of the items named `items` of the module at `path`, with what then names an item (`@` for its own name).
fn forms(path: &str, items: &[&str]) -> Vec<(String, &'static str)> {
    let each = |f: &dyn Fn(&str) -> String| -> String {
        let all: Vec<String> = items.iter().map(|i| f(i)).collect();
        all.join("\n")
    };
    let list = |f: &dyn Fn(&str) -> String| -> String {
        let all: Vec<String> = items.iter().map(|i| f(i)).collect();
        all.join(", ")
    };
    vec![
        (format!("use {path}"), "lib::@"),
        (format!("use {path} as other"), "other::@"),
        (format!("use {path}::{{self as other}}"), "other::@"),
        (format!("use {path}::*"), "@"),
        (each(&|i| format!("use {path}::{i}")), "@"),
        (each(&|i| format!("use {path}::{i} as O{i}")), "O@"),
        (format!("use {path}::{{{}}}", list(&|i| i.to_string())), "@"),
        (
            format!(
                "use {path}::{{self, {}}}",
                list(&|i| format!("{i} as O{i}"))
            ),
            "O@",
        ),
    ]
}

/// The modules `modules` (a module is a file of the script DSL when `script` names it), run from
/// `main::start`, or the codes of the errors.
fn outcome(modules: &[(&str, &str)], script: &str, reg: &Registry) -> String {
    let sources: Vec<Source<'_>> = modules
        .iter()
        .map(|(name, text)| {
            if *name == script {
                Source::script(*name, text)
            } else {
                Source::core(*name, text)
            }
        })
        .collect();
    match compile(&sources, reg, &CompileOptions::default()) {
        Ok((program, _)) => {
            let cfg = VmConfig::default().start("main::start");
            let mut vm = Vm::new(&program, reg, cfg).unwrap();
            let mut out = Vec::new();
            loop {
                match vm.run().unwrap() {
                    y @ Yield::Stop { .. } => {
                        let args: Vec<String> = args_of(&y).iter().map(Value::to_text).collect();
                        out.push(args.join(":"));
                        resume(&mut vm);
                    }
                    _ => return out.join(" "),
                }
            }
        }
        Err(d) => {
            let codes: Vec<&str> = d.iter().map(|d| d.code.as_str()).collect();
            codes.join(" ")
        }
    }
}

/// `failures` by what happened, with a few of the programs of each.
fn shown(failures: &BTreeMap<String, Vec<String>>) -> String {
    failures
        .iter()
        .map(|(what, uses)| {
            let some = uses[..uses.len().min(5)].concat();
            format!("{what} ({} programs)\n{some}", uses.len())
        })
        .collect()
}

/// `value()` made with the `use` written in each place, for the expression `expr`.
fn bodies(uses: &str, expr: &str) -> Vec<(&'static str, String)> {
    vec![
        (
            "top",
            format!("{uses}\n\npub fn value() -> int {{ {expr} }}\n"),
        ),
        (
            "fn",
            format!("pub fn value() -> int {{\n{uses}\n{expr}\n}}\n"),
        ),
        (
            "block",
            format!(
                "pub fn value() -> int {{\nif true {{\n{uses}\n{expr}\n}} else {{\n0\n}}\n}}\n"
            ),
        ),
        (
            "lambda",
            format!("pub fn value() -> int {{\nlet g = || {{\n{uses}\n{expr}\n}}\ng()\n}}\n"),
        ),
        (
            "inner fn",
            format!(
                "pub fn value() -> int {{\n{uses}\nfn inner() -> int {{ {expr} }}\ninner()\n}}\n"
            ),
        ),
        (
            "method",
            format!(
                "struct M\nimpl M {{\nfn m(&self) -> int {{\n{uses}\n{expr}\n}}\n}}\npub fn value() -> int {{ M.m() }}\n"
            ),
        ),
    ]
}

// @spec: use.module use.braces use.self-in-braces use.self-super-crate use.in-body use.last-segment use.alias
// @spec: use.item.unknown-or-private use.glob.module
#[test]
fn every_form_of_use_reaches_the_items_of_a_module() {
    let reg = ui_registry(&[], |_| {});
    let mut items: Vec<&str> = USES.iter().map(|(item, _)| *item).collect();
    items.dedup();
    let mut failures = BTreeMap::<String, Vec<String>>::new();
    for (user, module) in PLACES {
        let facade = format!("pub use crate::{module}\n");
        for path in paths(user, module) {
            for (uses, named) in forms(&path, &items) {
                let exprs: Vec<String> = USES
                    .iter()
                    .map(|(item, expr)| {
                        format!("({})", expr.replace('@', &named.replace('@', item)))
                    })
                    .collect();
                for (place, source) in bodies(&uses, &exprs.join(" + ")) {
                    let start = |value: &str| {
                        format!("label start {{\n@ui::say(\"${{{value}}}\")\nend\n}}\n")
                    };
                    let (main, other) = if user == "main" {
                        (format!("{source}\n{}", start("value()")), None)
                    } else {
                        let last = user.rsplit("::").next().unwrap();
                        let call = start(&format!("{last}::value()"));
                        (
                            format!("use {user}\n\n{call}"),
                            Some((user, source.as_str())),
                        )
                    };
                    let mut modules =
                        vec![("main", main.as_str()), (module, LIB), ("facade", &facade)];
                    modules.extend(other);
                    let got = outcome(&modules, "", &reg);
                    if got != format!("{}", 5 * USES.len()) {
                        let at = format!("  in {user}: {}\n", uses.lines().next().unwrap());
                        failures
                            .entry(format!("{place}: {got}"))
                            .or_default()
                            .push(at);
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", shown(&failures));
}

// @spec: script-identity.use-forms script-identity.usable script-identity.ambiguous script-identity.re-exported identity.scope.used-module
#[test]
fn every_form_of_use_makes_an_identity_a_speaker() {
    let reg = ui_registry(&[Sugar::Quote], |_| {});
    let mut failures = BTreeMap::<String, Vec<String>>::new();
    for (user, module) in PLACES {
        let facade = format!("pub use crate::{module}\n");
        for path in paths(user, module) {
            // (a speaker is written `name` or `module::name`)
            for (uses, speaker) in [
                (format!("use {path}"), "門番"),
                (format!("use {path}"), "lib::門番"),
                (format!("use {path} as other"), "門番"),
                (format!("use {path} as other"), "other::門番"),
                (format!("use {path}::{{self as other}}"), "other::門番"),
                (format!("use {path}::*"), "門番"),
                (format!("use {path}::門番"), "門番"),
                (format!("use {path}::門番 as 番"), "番"),
                (format!("use {path}::{{門番}}"), "門番"),
            ] {
                let say = format!("{speaker}「やあ」");
                for (place, source) in [
                    (
                        "top",
                        format!("{uses}\n\npub label go {{\n{say}\nreturn\n}}\n"),
                    ),
                    (
                        "label",
                        format!("pub label go {{\n{uses}\n{say}\nreturn\n}}\n"),
                    ),
                    (
                        "block",
                        format!("pub label go {{\nif true {{\n{uses}\n{say}\n}}\nreturn\n}}\n"),
                    ),
                ] {
                    let (main, other) = if user == "main" {
                        (
                            format!("{source}\nlabel start {{\ncall go()\nend\n}}\n"),
                            None,
                        )
                    } else {
                        let last = user.rsplit("::").next().unwrap();
                        let main =
                            format!("use {user}\n\nlabel start {{\ncall {last}::go()\nend\n}}\n");
                        (main, Some((user, source.as_str())))
                    };
                    let lib = "pub identity 門番 = \"もんばん\"\n";
                    let mut modules =
                        vec![("main", main.as_str()), (module, lib), ("facade", &facade)];
                    modules.extend(other);
                    let got = outcome(&modules, user, &reg);
                    if got != "Some(もんばん):「やあ」" {
                        let at = format!("  in {user}: {uses}\n");
                        failures
                            .entry(format!("{place}, {speaker}: {got}"))
                            .or_default()
                            .push(at);
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", shown(&failures));
}

// @spec: use.in-body
#[test]
fn a_name_used_in_a_body_ends_with_it() {
    let reg = ui_registry(&[], |_| {});
    let result = |src: &str| outcome(&[("main", src), ("lib", LIB)], "", &reg);
    // The `use`, an expression with the name, and the error of the expression without the `use`
    let mut wrong = Vec::new();
    for (used, expr, missing) in [
        ("lib", "lib::f()", "module_not_imported"),
        ("lib::f", "f()", "unknown_function"),
        ("lib::C", "C", "unknown_name"),
        ("lib::S", "S { n: 5 }.get()", "unknown_type"),
        (
            "lib::E::B",
            "match B(5) { B(n) => n, _ => 0 }",
            "unknown_function",
        ),
        ("std::f64::consts::PI", "to_int(PI) + 2", "unknown_name"),
    ] {
        let program = |top: &str, after: &str| {
            format!(
                "{top}fn go(deep: bool) -> int {{\nuse {used}\nif deep {{\nuse {used}\nlet x = {expr}\nreturn x\n}}\nlet x = {expr}\nx\n}}\nfn after() -> int {{\nlet x = {after}\nx\n}}\nlabel start {{\n@ui::say(\"${{go(true)}}${{go(false)}}${{after()}}\")\nend\n}}\n"
            )
        };
        for (top, after, want) in [
            ("", "5", "555"),
            ("", expr, missing),
            (&*format!("use {used}\n"), expr, "555"),
        ] {
            let got = result(&program(top, after));
            if !got.split(' ').any(|g| g == want) {
                wrong.push(format!("{used} (at the top: {top:?}), then {after}: {got}"));
            }
        }
    }
    for path in [
        "std::f64::consts::NOPE",
        "std::f64::consts::PI::X",
        "lib::nope",
        "nope",
    ] {
        let got = result(&format!(
            "fn f() {{\nuse {path}\n}}\nlabel start {{\nf()\nend\n}}\n"
        ));
        if !got.starts_with("unknown_") {
            wrong.push(format!("{path}: {got}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What the calls below reach through `use`.
const INNER: &str = "pub const K: int = 100\n\npub fn dbl(n: int) -> int { n * 2 }\n\npub fn raise(n: &mut int) { n += 1 }\n\npub trait Tr {\n    fn tr(&self) -> int\n    fn twice(&self) -> int { self.tr() * 2 }\n}\n\nimpl Tr for int {\n    fn tr(&self) -> int { self + 5 }\n}\n\npub trait Mk {\n    fn mk() -> Self\n}\n\nimpl Mk for int {\n    fn mk() -> Self { 8 }\n}\n\npub trait Conv<T> {\n    fn conv(&self) -> T\n}\n\nimpl Conv<int> for int {\n    fn conv(&self) -> int { self + 1 }\n}\n\nimpl Conv<str> for int {\n    fn conv(&self) -> str { \"x\" }\n}\n";

// @spec: method-call.ambiguous
#[test]
fn a_declaration_that_several_uses_reach_is_one_candidate() {
    let all = "dbl, raise, Tr, Mk, Conv";
    // The `use`s, and the part of them that is written in the body
    let uses = [
        ("use inner\n".to_string(), ""),
        (format!("use inner::{{{all}}}\n"), ""),
        ("use inner::*\n".to_string(), ""),
        (format!("use inner\nuse inner::{{{all}}}\n"), ""),
        ("use inner\nuse inner::*\n".to_string(), ""),
        (format!("use inner::*\nuse inner::{{{all}}}\n"), ""),
        ("use inner\nuse facade\n".to_string(), ""),
        ("use facade\nuse facade::*\n".to_string(), ""),
        ("use facade::*\n".to_string(), ""),
        ("use inner as other\nuse inner\n".to_string(), ""),
        (
            format!("use inner::{{{all}}}\nuse inner::{{Tr as Tr2, Mk as Mk2, Conv as Conv2}}\n"),
            "",
        ),
        (
            "use inner\n".to_string(),
            "use inner::{dbl, raise, Tr, Mk, Conv}",
        ),
        (format!("use inner::{{{all}}}\n"), "use inner"),
    ];
    let calls = "let mut n = 3.dbl()\n    n.raise()\n    let c: int = 1.conv()\n    let s: str = 1.conv()\n    let d: dyn Tr = 1\n";
    let sum = "\"${n} ${1.tr()} ${1.twice()} ${d.tr()} ${over(1)} ${int::mk()} ${c} ${s}\"";
    for (outside, body) in &uses {
        let bound = if body.contains("Tr") || !outside.contains("Tr") && !outside.contains('*') {
            // The bound is written with its module
            let module = outside.trim_start_matches("use ").split(['\n', ' ']).next();
            format!("{}::Tr", module.unwrap())
        } else {
            "Tr".to_string()
        };
        let own = if bound == "Tr" {
            calls.to_string()
        } else {
            calls.replace("dyn Tr", &format!("dyn {bound}"))
        };
        let main = format!(
            "{outside}\nfn over<T: {bound}>(x: T) -> int {{ x.tr() }}\n\nfn f() -> str {{\n    {body}\n    {own}    {sum}\n}}\n\nlabel start {{\n    @ui::say(f())\n    end\n}}\n"
        );
        let reg = ui_registry(&[], |_| {});
        let facade = format!("pub use inner\npub use inner::{{{all}}}\n");
        let modules = [
            ("main", main.as_str()),
            ("inner", INNER),
            ("facade", &facade),
        ];
        let p = compile_modules(&modules, &reg).unwrap_or_else(|d| panic!("{d:?}\nfor\n{main}"));
        let mut vm = Vm::new(&p, &reg, VmConfig::default().start("main::start")).unwrap();
        assert_eq!(
            run_all(&mut vm, 10),
            ["7 6 12 6 6 8 2 x", "<end>"],
            "{main}"
        );
    }
}

// @spec: use.item.unused
#[test]
fn a_function_called_only_as_a_method_uses_its_use() {
    let reg = ui_registry(&[], |_| {});
    for (item, call) in [
        ("dbl", "3.dbl()"),
        ("Tr", "1.tr()"),
        ("Mk", "int::mk()"),
        ("Conv", "take(1.conv())"),
    ] {
        let main = format!(
            "use inner::{item}\n\nfn take(n: int) -> int {{ n }}\n\nlabel start {{\n    @ui::say(\"${{take({call})}}\")\n    end\n}}\n"
        );
        let sources = [Source::core("main", &main), Source::core("inner", INNER)];
        let (_, diags) = compile(&sources, &reg, &CompileOptions::default()).unwrap();
        assert!(
            diags.iter().all(|d| d.module != "main"),
            "{item}: {diags:?}"
        );
    }
}
