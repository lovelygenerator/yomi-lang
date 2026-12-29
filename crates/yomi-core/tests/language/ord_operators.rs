//! `<` `<=` `>` `>=` on the types that have an order: `str`, `bool`, `impl Ord` and type parameters `T: Ord`.

use yomi_core::{
    CompileOptions, Diagnostic, Input, Program, Registry, Source, Value, Vm, VmConfig, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("game::show").unwrap();
    r
}

fn compile(src: &str) -> Result<Program, Vec<Diagnostic>> {
    yomi_core::compile(
        &[Source::core("main", src)],
        &registry(),
        &CompileOptions::default(),
    )
    .map(|(p, _)| p)
}

fn shown(src: &str) -> Vec<String> {
    let reg = registry();
    let p = compile(src).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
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
    match compile(src) {
        Ok(_) => Vec::new(),
        Err(ds) => ds.iter().map(|d| d.code.as_str().to_string()).collect(),
    }
}

// @spec: op.compare
#[test]
fn strings_and_booleans_compare_in_the_order_of_sorting() {
    let out = shown(concat!(
        "const EARLY = \"a\" < \"b\"\n",
        "label start {\n",
        "  let a = \"apple\"\n",
        "  let b = \"banana\"\n",
        "  @game::show(\"${a < b} ${a <= a} ${a > b} ${b >= a} ${\"Z\" < \"a\"} ${\"あ\" > \"z\"}\")\n",
        "  let t = true\n",
        "  @game::show(\"${false < t} ${t <= false} ${t > false} ${t >= t} ${EARLY}\")\n",
        "  if a < b && !(b < a) {\n",
        "    @game::show(\"順\")\n",
        "  }\n",
        "}\n",
    ));
    assert_eq!(
        out,
        [
            "true true false true true true",
            "true false true true true",
            "順"
        ]
    );
}

// @spec: constraint.ord builtin-trait.ord
#[test]
fn types_that_implement_ord_compare_with_their_cmp() {
    let out = shown(concat!(
        "struct Rank { level: int, name: str }\n",
        "impl Ord for Rank {\n",
        "    fn cmp(self, other: Rank) -> Ordering {\n",
        "        if self.level < other.level { return Ordering::Less }\n",
        "        if self.level > other.level { return Ordering::Greater }\n",
        "        return Ordering::Equal\n",
        "    }\n",
        "}\n",
        "fn largest<T: Ord>(xs: list<T>) -> Option<T> {\n",
        "    let mut best: Option<T> = None\n",
        "    for x in xs {\n",
        "        if best.is_none() || x > best.unwrap_or(x) {\n",
        "            best = Some(x)\n",
        "        }\n",
        "    }\n",
        "    return best\n",
        "}\n",
        "label start {\n",
        "  let a = Rank { level: 1, name: \"a\" }\n",
        "  let b = Rank { level: 3, name: \"b\" }\n",
        "  @game::show(\"${a < b} ${a >= b} ${b <= b}\")\n",
        "  @game::show(\"${(1, b) < (1, a)} ${(0, b) < (1, a)} ${(true, 2) <= (true, 2)}\")\n",
        "  let m = largest([\"b\", \"c\", \"a\"])\n",
        "  let name = m.unwrap_or(\"\")\n",
        "  @game::show(\"${name}\")\n",
        "}\n",
    ));
    assert_eq!(out, ["true false true", "false true true", "c"]);
}

// @spec: op.compare
#[test]
fn types_without_an_order_and_mixed_types_are_errors() {
    assert_eq!(
        codes("label start {\n  let x = [1] < [2]\n}\n"),
        ["invalid_operation"]
    );
    assert_eq!(
        codes("struct P { x: int }\nlabel start {\n  let p = P { x: 1 }\n  let b = p < p\n}\n"),
        ["invalid_operation"]
    );
    assert_eq!(
        codes("label start {\n  let b = \"a\" < true\n}\n"),
        ["type_mismatch"]
    );
    assert_eq!(
        codes("fn f<T>(a: T, b: T) -> bool {\n    return a < b\n}\nlabel start {\n}\n"),
        ["invalid_operation"]
    );
}
