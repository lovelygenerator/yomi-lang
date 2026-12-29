//! `infix fn` (`a dot b`) and unary `+` (numbers and the operator trait `Pos`).

use yomi_core::{
    CompileOptions, Diagnostic, Input, Program, Registry, Source, Value, Vm, VmConfig, Yield,
};
#[cfg(feature = "json")]
use yomi_core::{Ctx, Package, PackageReg, YomiType};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("game::show").unwrap();
    r
}

fn compile_with(src: &str, reg: &Registry) -> Result<Program, Vec<Diagnostic>> {
    yomi_core::compile(
        &[Source::core("main", src)],
        reg,
        &CompileOptions::default(),
    )
    .map(|(p, _)| p)
}

fn shown_with(src: &str, reg: &Registry) -> Vec<String> {
    let p = compile_with(src, reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run().unwrap() {
            Yield::Stop { args, .. } => {
                let Value::Str(s) = &args[0] else {
                    panic!("{args:?}")
                };
                out.push(s.to_string());
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            Yield::End => return out,
            other => panic!("{other:?}"),
        }
    }
}

fn codes(src: &str) -> Vec<String> {
    match compile_with(src, &registry()) {
        Ok(_) => Vec::new(),
        Err(ds) => ds.iter().map(|d| d.code.as_str().to_string()).collect(),
    }
}

const PAIR: &str = concat!(
    "infix fn to(k: str, v: int) -> (str, int) {\n",
    "    return (k, v)\n",
    "}\n",
    "infix fn times(a: int, b: int) -> int {\n",
    "    return a * b\n",
    "}\n",
    "fn plain(a: int, b: int) -> int {\n",
    "    return a + b\n",
    "}\n",
);

// @spec: infix-call.precedence
#[test]
fn infix_calls_bind_between_addition_and_comparison() {
    let src = format!(
        "{PAIR}label start {{\n{}}}\n",
        concat!(
            "  let p = \"hp\" to 1 + 2\n",
            "  let q = 2 times 3 times 4\n",
            "  let big = 1 + 2 times 3 > 8\n",
            "  @game::show(\"${p.0} ${p.1} ${q} ${big} ${times(2, 5)} ${3.times(3)}\")\n",
        )
    );
    assert_eq!(shown_with(&src, &registry()), ["hp 3 24 true 10 9"]);
}

// @spec: fn.infix infix-call.name
#[test]
fn only_marked_functions_and_valid_declarations_are_infix() {
    let tail = "label start {\n}\n";
    assert_eq!(
        codes(&format!("{PAIR}label start {{\n  let x = 1 plain 2\n}}\n")),
        ["not_infix"]
    );
    assert_eq!(
        codes(&format!(
            "{PAIR}label start {{\n  let x = 1 nothing 2\n}}\n"
        )),
        ["unknown_function"]
    );
    assert_eq!(
        codes(&format!(
            "infix fn one(a: int) -> int {{\n    return a\n}}\n{tail}"
        )),
        ["invalid_infix_fn"]
    );
    assert_eq!(
        codes(&format!(
            "infix fn d(a: int, b: int = 1) -> int {{\n    return a\n}}\n{tail}"
        )),
        ["invalid_infix_fn"]
    );
    assert_eq!(
        codes(&format!(
            "infix fn map(a: int, b: int) -> int {{\n    return a\n}}\n{tail}"
        )),
        ["invalid_infix_fn"]
    );
    assert_eq!(
        codes(&format!("{PAIR}const C = 1 times 2\n{tail}")),
        ["not_constant"]
    );
}

// @spec: op.unary-plus
#[test]
fn unary_plus_keeps_numbers_and_calls_pos_for_other_types() {
    let src = concat!(
        "struct Item { text: str }\n",
        "impl Pos for str {\n",
        "    type Output = Item\n",
        "    fn pos(self) -> Item {\n",
        "        return Item { text: \"[${self}]\" }\n",
        "    }\n",
        "}\n",
        "fn items(xs: list<Item>) -> list<Item> {\n",
        "    return xs\n",
        "}\n",
        "label start {\n",
        "  let x: float = +5\n",
        "  let n = -+3\n",
        "  let xs = items() {\n",
        "    +\"a\"\n",
        "    Item { text: \"b\" }\n",
        "  }\n",
        "  @game::show(\"${x} ${n} ${xs[0].text} ${xs.len()}\")\n",
        "}\n",
    );
    assert_eq!(shown_with(src, &registry()), ["5.0 -3 [a] 2"]);
    assert_eq!(
        codes("label start {\n  let b = +true\n}\n"),
        ["invalid_operation"]
    );
    assert_eq!(
        codes(
            "struct I { n: int }\nimpl Pos for int {\n    type Output = I\n    fn pos(self) -> I {\n        return I { n: self }\n    }\n}\nlabel start {\n}\n"
        ),
        ["orphan_impl"]
    );
}

#[cfg(feature = "json")]
#[derive(YomiType, Clone, Debug, PartialEq)]
#[yomi(namespace = "ui")]
struct Node {
    pub w: i64,
}

#[cfg(feature = "json")]
struct Ui;

#[cfg(feature = "json")]
impl Package for Ui {
    const NAME: &'static str = "ui";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Node>();
        reg.query("ui::beside", |_: &Ctx<Ui>, a: Node, b: Node| Node {
            w: a.w + b.w,
        })
        .infix();
        reg.query("ui::box", |_: &Ctx<Ui>, w: i64| Node { w });
        reg.query("ui::row", |_: &Ctx<Ui>, items: Vec<Node>| {
            items.len() as i64
        });
    }
}

#[cfg(feature = "json")]
// @spec: command-reg.infix
#[test]
fn host_infix_queries_work_where_their_names_need_no_module() {
    let mut reg = registry();
    reg.package::<Ui>().unwrap();
    let src = "use ui\nlabel start {\n  let n = ui::row() {\n    box(1) beside box(2)\n    box(3)\n  }\n  @game::show(\"${n}\")\n}\n";
    assert_eq!(shown_with(src, &reg), ["2"]);
    let decls = reg.export_decls();
    assert!(decls.contains("\"infix\": true"), "{decls}");
    let back = Registry::from_decls(&decls).unwrap();
    assert!(compile_with(src, &back).is_ok());
}

#[cfg(feature = "json")]
// @spec: infix-call.resolve
#[test]
fn infix_names_brought_in_by_globs_resolve_like_calls() {
    let mut reg = registry();
    reg.package::<Ui>().unwrap();
    // A package's infix query, outside a collecting block, after `use ui::*`.
    let src = "use ui::*\nfn pair(a: int, b: int) -> int {\n  return (box(a) beside box(b)).w\n}\nlabel start {\n  @game::show(\"${pair(2, 3)}\")\n}\n";
    assert_eq!(shown_with(src, &reg), ["5"]);
    // Found, but not marked infix.
    let src = "use ui::*\nlabel start {\n  let n = 1 box 2\n}\n";
    let codes: Vec<String> = match compile_with(src, &reg) {
        Ok(_) => Vec::new(),
        Err(ds) => ds.iter().map(|d| d.code.as_str().to_string()).collect(),
    };
    assert_eq!(codes, ["not_infix"]);
}

#[test]
fn infix_fns_brought_in_by_module_globs_work() {
    let reg = registry();
    let p = yomi_core::compile(
        &[
            Source::core(
                "main",
                "use util::*\nlabel start {\n  @game::show(\"${2 times 3}\")\n}\n",
            ),
            Source::core(
                "util",
                "pub infix fn times(a: int, b: int) -> int {\n  return a * b\n}\n",
            ),
        ],
        &reg,
        &CompileOptions::default(),
    )
    .map(|(p, _)| p)
    .unwrap_or_else(|d| panic!("{d:?}"));
    let cfg = VmConfig::default().start("main::start");
    let mut vm = Vm::new(&p, &reg, cfg).unwrap();
    let Yield::Stop { args, .. } = vm.run().unwrap() else {
        panic!()
    };
    assert_eq!(args[0], Value::Str("6".into()));
}

#[cfg(feature = "json")]
struct Pane;

#[cfg(feature = "json")]
impl Package for Pane {
    const NAME: &'static str = "pane";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<PaneNode>();
        reg.query("pane::row", |_: &Ctx<Pane>, items: Vec<PaneNode>| {
            items.iter().map(|n| n.w).sum::<i64>()
        });
        reg.source(
            "use pane\n\npub infix fn beside(a: int, b: int) -> pane::PaneNode {\n    return pane::PaneNode { w: a + b }\n}\n",
        );
    }
}

#[cfg(feature = "json")]
#[derive(YomiType, Clone, Debug, PartialEq)]
#[yomi(namespace = "pane")]
struct PaneNode {
    pub w: i64,
}

#[cfg(feature = "json")]
#[test]
fn infix_fns_of_a_package_source_work_in_its_collecting_blocks() {
    let mut reg = registry();
    reg.package::<Pane>().unwrap();
    // `beside` is an `infix fn` of the package's source, found by the name omission of the collecting block.
    let src = "use pane\nlabel start {\n  let n = pane::row() {\n    1 beside 2\n    3 beside 4\n  }\n  @game::show(\"${n}\")\n}\n";
    assert_eq!(shown_with(src, &reg), ["10"]);
}
