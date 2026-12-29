//! Traits: where `pub` and an `impl` may be written, which associated function a name means, generic impls,
//! delegation and `dyn` values of generic impls (`spec/language/03-items/06-traits.md`).

use crate::util::{compile_modules, run_all, ui_registry};
use yomi_core::{Registry, Severity, Vm, VmConfig};

fn registry() -> Registry {
    ui_registry(&[], |_| {})
}

fn errors(src: &str) -> Vec<&'static str> {
    match compile_modules(&[("main", src)], &registry()) {
        Ok(_) => Vec::new(),
        Err(d) => d
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.code.as_str())
            .collect(),
    }
}

fn texts(src: &str) -> Vec<String> {
    let reg = registry();
    let prog = compile_modules(&[("main", src)], &reg).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    run_all(&mut vm, 20)
}

// @spec: trait.visibility
#[test]
fn pub_is_not_written_on_trait_methods_or_impls() {
    let d = yomi_core::compile(
        &[yomi_core::Source::core(
            "main",
            "trait Named {\n    pub fn name(&self) -> str\n}\nstruct Hero { n: str }\nimpl Named for Hero {\n    pub fn name(&self) -> str { self.n }\n}\npub impl Named for int {\n    fn name(&self) -> str { \"int\" }\n}\nlabel start {\n}\n",
        )],
        &registry(),
        &Default::default(),
    )
    .unwrap_err();
    let what: Vec<String> = d
        .iter()
        .filter(|d| d.code.as_str() == "pub_not_allowed")
        .filter_map(|d| d.arg_str("what").map(str::to_string))
        .collect();
    assert_eq!(what, ["trait_method", "trait_impl_method", "impl"]);
}

// @spec: trait.impl-where
#[test]
fn an_impl_is_written_in_the_module_of_the_type_or_of_the_trait() {
    let types = "pub struct Hero { pub n: str }\n";
    let traits = "use types::Hero\npub trait Named { fn name(&self) -> str }\nimpl Named for int { fn name(&self) -> str { \"int\" } }\nimpl Named for Hero { fn name(&self) -> str { \"hero\" } }\n";
    let ok = "label start {\n}\n";
    let reg = registry();
    assert!(compile_modules(&[("main", ok), ("types", types), ("traits", traits)], &reg).is_ok());

    let elsewhere = "use types::Hero\nuse traits::Named\nimpl Named for Hero {\n    fn name(&self) -> str { \"h\" }\n}\nlabel start {\n}\n";
    let traits = "pub trait Named { fn name(&self) -> str }\n";
    let d = compile_modules(
        &[("main", elsewhere), ("types", types), ("traits", traits)],
        &reg,
    )
    .unwrap_err();
    let errors: Vec<_> = d.iter().filter(|d| d.severity == Severity::Error).collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].code.as_str(), "orphan_impl");
    assert_eq!(errors[0].arg_str("type"), Some("Hero"));
}

// @spec: trait.assoc-fn.name-priority
#[test]
fn a_variant_and_an_inherent_function_win_over_a_trait_function_and_two_traits_are_ambiguous() {
    let decls = "trait A { fn make() -> int }\ntrait B { fn make() -> int }\nstruct S {}\nimpl A for S { fn make() -> int { 1 } }\nimpl B for S { fn make() -> int { 2 } }\nstruct F {}\nimpl F { fn make() -> int { 9 } }\nimpl A for F { fn make() -> int { 1 } }\nenum E { make, other }\nimpl A for E { fn make() -> int { 1 } }\n";
    let src = format!(
        "{decls}label start {{\n    let f: int = F::make()\n    let e: E = E::make\n    @ui::say(\"${{f}} ${{e}}\")\n}}\n"
    );
    assert_eq!(texts(&src), ["9 E::make", "<end>"]);
    let src = format!("{decls}label start {{\n    let x = S::make()\n}}\n");
    assert!(errors(&src).contains(&"ambiguous_method"));
}

// @spec: trait.generic.impl-params
#[test]
fn an_impl_with_type_parameters_is_the_impl_for_every_matching_type() {
    let decls = "trait Convert<T> {\n    fn conv(&self) -> T\n}\nstruct Wrap<T> { v: T }\nimpl<T> Convert<T> for Wrap<T> {\n    fn conv(&self) -> T { self.v }\n}\n";
    let src = format!(
        "{decls}label start {{\n    let w = Wrap {{ v: \"a\" }}\n    let s: str = w.conv()\n    let n: int = Wrap {{ v: 3 }}.conv()\n    @ui::say(\"${{s}} ${{n}}\")\n}}\n"
    );
    assert_eq!(texts(&src), ["a 3", "<end>"]);
    let src = format!(
        "{decls}impl<T> Convert<int> for Wrap<T> {{\n    fn conv(&self) -> int {{ 0 }}\n}}\nlabel start {{\n}}\n"
    );
    assert_eq!(errors(&src), ["duplicate_impl"]);
}

const COUNT: &str = "struct Count { n: int }\nimpl Iterator for Count {\n    type Item = int\n    fn next(&mut self) -> Option<int> {\n        if self.n >= 3 { return None }\n        self.n += 1\n        Some(self.n)\n    }\n}\n";

// @spec: trait.delegate.not-possible
#[test]
fn methods_with_a_mut_parameter_and_constants_are_not_delegated() {
    let src = "trait Counted {\n    const LIMIT: int\n    fn add_to(&self, total: &mut int)\n}\nstruct In {}\nimpl Counted for In {\n    const LIMIT: int = 2\n    fn add_to(&self, total: &mut int) {\n        *total += 1\n    }\n}\nstruct Out { i: In }\nimpl Counted for Out by self.i {\n}\nlabel start {\n}\n";
    let d = compile_modules(&[("main", src)], &registry()).unwrap_err();
    let reasons: Vec<_> = d
        .iter()
        .filter(|d| d.code.as_str() == "cannot_delegate")
        .map(|d| (d.arg_str("name"), d.arg_str("reason")))
        .collect();
    assert_eq!(
        reasons,
        [
            (Some("LIMIT"), Some("const")),
            (Some("add_to"), Some("mut_param"))
        ]
    );
}

// @spec: trait.delegate.assoc-type
#[test]
fn a_delegating_impl_takes_the_associated_type_of_the_field() {
    let steps = "struct Steps { c: Count }\nimpl Iterator for Steps by self.c {\n    fn next(&mut self) -> Option<int> { self.c.next() }\n}\n";
    let src = format!(
        "{COUNT}{steps}label start {{\n    let mut s = Steps {{ c: Count {{ n: 0 }} }}\n    let x: Option<int> = s.next()\n    @ui::say(\"${{x}}\")\n}}\n"
    );
    assert_eq!(texts(&src), ["Some(1)", "<end>"]);

    // The type of the field is a type parameter: the type is written in the impl
    let src = format!(
        "{COUNT}struct Gen<T> {{ c: T }}\nimpl<T> Iterator for Gen<T> by self.c {{\n    fn next(&mut self) -> Option<int> {{ None }}\n}}\nlabel start {{\n}}\n"
    );
    assert_eq!(errors(&src), ["missing_impl_method"]);
}

// @spec: trait.dyn-method-table
#[test]
fn a_dyn_value_of_a_generic_impl_calls_the_function_of_its_own_type_argument() {
    let src = "trait Make { fn make() -> Self }\nimpl Make for int { fn make() -> int { 7 } }\nimpl Make for str { fn make() -> str { \"s\" } }\ntrait Fill { fn fill(&self) -> str }\nstruct B<T> { v: T }\nimpl<T: Make> Fill for B<T> {\n    fn fill(&self) -> str {\n        let m = T::make()\n        \"${m}\"\n    }\n}\nlabel start {\n    let a: dyn Fill = B { v: 1 }\n    let b: dyn Fill = B { v: \"x\" }\n    @ui::say(a.fill())\n    @ui::say(b.fill())\n    @ui::say(\"${a}\")\n}\n";
    assert_eq!(texts(src), ["7", "s", "B { v: 1 }", "<end>"]);
}

#[test]
fn the_words_of_function_types_are_not_traits() {
    for ty in ["dyn fn", "dyn label", "list<dyn fn<int>>", "impl fn"] {
        let src = format!("fn f(x: {ty}) -> int {{\n  1\n}}\n\nlabel start {{\n}}\n");
        assert_eq!(errors(&src), ["unexpected_token"], "{ty}");
        // (it was a panic)
        #[cfg(feature = "fmt")]
        assert!(
            yomi_core::tools::format::format_source(
                &[yomi_core::Source::core("main", &src)],
                "main"
            )
            .is_err()
        );
    }
}

#[test]
fn a_function_called_through_self_in_a_method_takes_all_its_arguments() {
    assert_eq!(
        texts(
            "trait Price {\n    fn scaled(n: int, by: int) -> int\n    fn total(&self) -> str { \"${Self::scaled(3, 7)} ${Self::scaled(n: 5, by: 2)}\" }\n}\nstruct Shop { n: int }\nstruct Fair { n: int }\nimpl Price for Shop {\n    fn scaled(n: int, by: int) -> int { n * 10 + by }\n}\nimpl Price for Fair {\n    fn scaled(n: int, by: int) -> int { n - by }\n}\nlabel start {\n    @ui::say(Shop { n: 1 }.total())\n    @ui::say(Fair { n: 1 }.total())\n}\n"
        )[..2],
        ["37 52", "-4 3"]
    );
}
