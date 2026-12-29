//! Built-in methods and functions, and the declarations of chapter 3: `char`, `str` and `Option` methods, `assert`
//! written with `@`, `variant_name`, function values of an `impl`, constants and type aliases
//! (`spec/language/12-builtins/`, `03-items/`).

use crate::util::{compile_modules, error_codes, run_all, ui_registry};
use yomi_core::{Registry, Vm, VmConfig};

fn registry() -> Registry {
    ui_registry(&[], |_| {})
}

fn outcome(body: &str, decls: &str) -> Vec<String> {
    let src = format!("{decls}\nlabel start {{\n{body}\n    @ui::say(\"ok\")\n}}\n");
    let reg = registry();
    let prog = compile_modules(&[("main", &src)], &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    run_all(&mut vm, 20)
}

fn passes(body: &str, decls: &str) {
    assert_eq!(outcome(body, decls), ["ok", "<end>"], "{body}");
}

fn errors(src: &str) -> Vec<&'static str> {
    error_codes(src, &registry())
}

// @spec: char-method.code-point char-method.to-string
#[test]
fn a_char_gives_its_code_point_and_code_points_and_digits_give_chars() {
    passes(
        r#"    assert('7'.to_digit(10) == Some(7))
    assert('z'.to_digit(36) == Some(35))
    assert(to_int('a') == 97)
    assert(char::from_u32(97) == Some('a'))
    assert(char::from_u32(0xD800) == None)
    assert(char::from_digit(7, 10) == Some('7'))
    assert(char::from_digit(10, 10) == None)
    assert("${'a'}" == "a")"#,
        r#""#,
    );
}

// @spec: str.find-predicate str.get-open-range str.pattern-args list.join
#[test]
fn str_methods_take_a_char_a_predicate_and_open_ranges() {
    passes(
        r#"    assert("a,b".find(|ch| ch == ',') == Some(1))
    let pick = is_comma
    assert("a,b".find(pick) == Some(1))
    assert("a,b".find(',') == Some(1))
    assert("a,b".rfind("b") == Some(2))
    assert("abc".get(1..) == Some("bc"))
    assert("abc".get(..2) == Some("ab"))
    assert("abc".get(..) == Some("abc"))
    assert("a-b".contains('-') && "a-b".starts_with('a') && "a-b".ends_with('b'))
    assert("a-b".split('-').collect::<list<str>>() == ["a", "b"])
    assert("a-b".replace('-', "+") == "a+b")
    assert("a-b".strip_prefix('a') == Some("-b"))
    assert(["a", "b"].join(", ") == "a, b")"#,
        r#"fn is_comma(ch: char) -> bool { ch == ',' }"#,
    );
}

// @spec: builtin.variant-name tuple-struct.to-string-and-save type-alias.shown-as-original
#[test]
fn variant_name_names_any_variant_and_a_tuple_struct_shows_its_name() {
    passes(
        r#"    assert(variant_name(Shape::Dot) == "Dot")
    assert(variant_name(Shape::Circle(1.0)) == "Circle")
    assert(variant_name(Shape::Rect { w: 1, h: 2 }) == "Rect")
    assert("${Id(5)}" == "Id(5)")
    let s: Score = 3
    assert("${s}" == "3")"#,
        r#"enum Shape { Dot, Circle(float), Rect { w: int, h: int } }
struct Id(int)
type Score = int"#,
    );
}

// @spec: impl.fn-value const.fn-and-label-names num.pi-constants
#[test]
fn functions_of_an_impl_are_values_and_a_const_holds_a_fn_name() {
    passes(
        r#"    let mk = Len::make
    let dbl = Len::double
    assert(dbl(mk(3)) == 6)
    let grow = Len::grow
    let mut len = mk(1)
    grow(&mut len)
    assert(len.n == 2 && ONE() == 1)
    assert(float::PI > 3.14 && float::PI < 3.15)
    assert(std::f64::consts::PI == float::PI)"#,
        r#"struct Len { n: int }
impl Len {
    fn make(n: int) -> Len { Len { n: n } }
    fn double(&self) -> int { self.n * 2 }
    fn grow(&mut self) { self.n += 1 }
}
const ONE: fn() -> int = one
fn one() -> int { 1 }"#,
    );
}

// @spec: assert.at-statement assert.eval-order option.fn-args mut-ref.in-expr
#[test]
fn asserts_take_an_at_sign_and_messages_and_fallbacks_run_only_when_needed() {
    passes(
        r#"    @assert(BIG == 8)
    @assert_eq(1, 1)
    @assert_ne(1, 2)
    let some: Option<int> = Some(1)
    assert(some.unwrap_or_else(boom) == 1)
    assert(some.or_else(|| Some(boom())) == Some(1))
    let none: Option<int> = None
    assert(none.unwrap_or_else(|| 9) == 9)
    assert(none.map_or(4, |v| v + 1) == 4)
    let mut log: list<str> = []
    assert(1 == 1, note(&mut log, "not evaluated"))
    assert(log.is_empty())
    let mut bag: list<int> = []
    let left = take(&mut bag, 3) + bag.len()
    assert(left == 2)"#,
        r#"fn boom() -> int { assert(false, "called"); 0 }
fn note(log: &mut list<str>, s: str) -> str { log.push(s); s }
fn take(bag: &mut list<int>, n: int) -> int { bag.push(n); bag.len() }
const fn twice(n: int) -> int { n * 2 }
const BIG = twice(4)"#,
    );
}

// @spec: char-method.invalid-radix
#[test]
fn a_radix_out_of_range_is_a_runtime_error() {
    let out = outcome(
        "    let r = 40\n    let d = '7'.to_digit(r)\n    assert(d == None)",
        "",
    );
    assert_eq!(out, ["<invalid_radix>"]);
}

// @spec: const.name-table const.type assert.unit type-alias.cyclic
#[test]
fn constants_share_the_table_of_names_and_need_a_type_that_can_be_told() {
    for other in [
        "fn A() -> int { 1 }",
        "label A { end }",
        "struct A { x: int }",
        "save var A: int = 1",
    ] {
        let found = errors(&format!("const A = 1\n{other}\n"));
        assert_eq!(found, ["duplicate_name"], "{other}");
    }
    assert_eq!(
        errors("struct A { x: int }\nconst A = 1\n"),
        ["duplicate_name"]
    );
    assert_eq!(
        errors("const E = []\nconst N = None\nconst X = assert(true)\n"),
        ["cannot_infer_type", "cannot_infer_type", "not_constant"]
    );
    assert_eq!(
        errors("const F: float = 1\nconst H: fn() -> int = h\nfn h() -> int { 1 }\n"),
        [""; 0]
    );
    assert_eq!(
        errors("const H = h\nfn h() -> int { 1 }\n"),
        ["cannot_infer_type"]
    );
    assert_eq!(
        errors("type A = B\ntype B = list<A>\n"),
        ["cyclic_type_alias"]
    );
}

// @spec: impl.only-fn-and-const impl.not-from-dyn option.type-errors
#[test]
fn an_impl_holds_fns_only_and_dyn_and_option_refuse_other_methods() {
    assert_eq!(
        errors("struct P { x: int }\nimpl P {\n    type T = int\n}\n"),
        ["unexpected_token"]
    );
    assert_eq!(
        errors(
            "trait Named { fn name(&self) -> str }\nstruct P { x: int }\nimpl P { fn only(&self) -> int { self.x } }\nimpl Named for P { fn name(&self) -> str { \"p\" } }\nlabel start {\n    let d: dyn Named = P { x: 1 }\n    let n = d.only()\n    end\n}\n"
        ),
        ["unknown_method"]
    );
    assert_eq!(
        errors(
            "label start {\n    let o: Option<int> = Some(1)\n    let a = o.unwrap_or(\"x\")\n    let b = o.or(Some(\"x\"))\n    let c = o.map_or(\"d\", |v| v)\n    let d = o.nothing()\n    end\n}\n"
        ),
        [
            "type_mismatch",
            "type_mismatch",
            "type_mismatch",
            "unknown_method"
        ]
    );
    assert_eq!(
        errors(
            "struct H { n: int }\nimpl H { fn gen<U>(u: U) -> U { u } }\nlabel start {\n    let f = H::gen\n    end\n}\n"
        ),
        ["generic_fn_value"]
    );
}

// @spec: fn.multi-line-params
#[test]
fn parameters_go_over_lines_in_every_declaration_that_takes_them() {
    passes(
        "    let p = P { n: 1 }\n    assert(add(\n        1,\n        2,\n    ) == 3 && p.plus(2) == 3 && p.show() == \"1\")\n    call greet(\n        \"a\",\n    )",
        "fn add(\n    a: int,\n    b: int,\n) -> int {\n    a + b\n}\nfn pick<T>(\n    a: T,\n) -> T\nwhere\n    T: Eq,\n{\n    a\n}\ntrait Show {\n    fn show(\n        &self,\n    ) -> str\n}\nstruct P { n: int }\nimpl P {\n    fn plus(\n        &self,\n        k: int,\n    ) -> int {\n        self.n + k\n    }\n}\nimpl Show for P {\n    fn show(\n        &self,\n    ) -> str {\n        \"${pick(self.n)}\"\n    }\n}\nlabel greet(\n    name: str,\n) {\n    assert(name == \"a\")\n}",
    );
    assert_eq!(errors("fn none(\n    ,\n) -> int {\n    1\n}\n").len(), 1);
    assert_eq!(
        errors("fn open(\n    a: int,\nfn next() -> int {\n    1\n}\n")[0],
        "unclosed_bracket"
    );
}

// @spec: ordering.no-stop ordering.runtime-error ordering.name num.no-float-signum iter.as-value
#[test]
fn eq_and_cmp_do_not_stop_and_their_errors_are_the_comparison_s() {
    assert_eq!(
        errors(
            "struct P { n: int }\nimpl Ord for P {\n    fn cmp(&self, other: &P) -> Ordering {\n        @ui::say(\"x\")\n        self.n.cmp(other.n)\n    }\n}\nimpl Eq for P {\n    fn eq(&self, other: &P) -> bool {\n        self.n == other.n\n    }\n}\n"
        ),
        ["not_allowed_in_fn"]
    );
    let out = outcome(
        "    let a = P { n: 1 }\n    let b = P { n: 1 }\n    assert(a == b)",
        "struct P { n: int }\nimpl Eq for P {\n    fn eq(&self, other: &P) -> bool {\n        1 / (self.n - other.n) == 0\n    }\n}",
    );
    assert_eq!(out, ["<division_by_zero>"]);
    assert_eq!(
        errors(
            "struct Ordering { n: int }\nstruct P { n: int }\nimpl Ord for P {\n    fn cmp(&self, other: &P) -> Ordering {\n        Ordering { n: 0 }\n    }\n}\n"
        )
        .len(),
        1
    );
    assert_eq!(
        errors("label start {\n    let x = 1.5\n    let s = x.signum()\n    end\n}\n"),
        ["unknown_method"]
    );
    assert_eq!(
        errors("save var IT: Iter<int> = [1].iter()\n"),
        ["fn_not_saveable"]
    );
}

// @spec: builtin-trait.iterator-name from-into.names option.question.binding result.save
#[test]
fn built_in_trait_names_give_way_to_declared_ones_and_a_question_mark_binds_like_a_call() {
    passes(
        "    let p = P { n: 1 }\n    assert(p.tag() == \"mine\" && p.tag2() == \"from\")\n    assert(first([Item { name: \"a\" }]) == Some(\"a\") && first([]) == None)\n    assert(at(map { \"k\": 1 }) == Some(2))\n    R = Err(\"bad\")",
        "trait Iterator { fn tag(&self) -> str }\ntrait From { fn tag2(&self) -> str }\nstruct P { n: int }\nimpl Iterator for P { fn tag(&self) -> str { \"mine\" } }\nimpl From for P { fn tag2(&self) -> str { \"from\" } }\nstruct Item { name: str }\nfn first(xs: list<Item>) -> Option<str> {\n    let n = xs.iter().find(|i| i.name == \"a\")?.name\n    Some(n)\n}\nfn at(m: map<str, int>) -> Option<int> { Some(m.get(\"k\")? + 1) }\nsave var R: Result<int, str> = Ok(1)",
    );
}

// @spec: const-fn.no.trait-methods
#[test]
fn a_const_fn_does_not_use_trait_implementations() {
    let found = errors(
        "trait Scale { fn scale(&self) -> int }\nstruct P { n: int }\nimpl Scale for P { fn scale(&self) -> int { self.n } }\nimpl Add for P {\n    type Output = P\n    fn add(self, rhs: P) -> P {\n        P { n: self.n + rhs.n }\n    }\n}\nimpl Eq for P { fn eq(&self, other: &P) -> bool { self.n == other.n } }\nconst fn a(p: P) -> int { p.scale() }\nconst fn b(p: P, q: P) -> P { p + q }\nconst fn c(p: P, q: P) -> bool { p == q }\n",
    );
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(found.iter().all(|c| *c == found[0]), "{found:?}");
    assert_eq!(found[0], "const_fn_violation");
}

// @spec: type-decl.other-module type-alias.pub
#[test]
fn types_and_public_aliases_of_another_module_are_written_with_its_name() {
    let data = "pub struct Hero { pub name: str }\npub enum Kind { Big, Small }\npub type Score = int\ntype Hidden = int\n";
    let main = "use data\nlabel start {\n    let h: data::Hero = data::Hero { name: \"a\" }\n    let k = data::Kind::Big\n    let s: data::Score = 3\n    assert(h.name == \"a\" && k == data::Kind::Big && s == 3)\n    @ui::say(\"ok\")\n}\n";
    let reg = registry();
    let prog = compile_modules(&[("main", main), ("data", data)], &reg).unwrap();
    let config = VmConfig::default().start("main::start");
    let mut vm = Vm::new(&prog, &reg, config).unwrap();
    assert_eq!(run_all(&mut vm, 5), ["ok", "<end>"]);

    let hidden = main.replace("data::Score", "data::Hidden");
    let found = compile_modules(&[("main", &hidden), ("data", data)], &reg).unwrap_err();
    assert_eq!(found[0].code.as_str(), "private_item");
}
