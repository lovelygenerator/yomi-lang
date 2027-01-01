//! `dyn` values that are a `list`, a `map`, an `Option` or a `Result` go through a save.

use yomi_core::{ResolvedBy, Vm, VmConfig};

use crate::util::{compile_modules, resume, text_of, ui_registry};

// @spec: trait.dyn-save trait.dyn
#[test]
fn a_dyn_value_of_a_built_in_container_is_loaded_again() {
    let reg = ui_registry(&[], |_| {});
    for (value, impl_for, want) in [
        ("[4]", "<T> D for list<T>", "[4]"),
        ("[]", "<T> D for list<T>", "[]"),
        ("Some(4)", "<T> D for Option<T>", "Some(4)"),
        (
            "map { 1: \"a\" }",
            "<K: Key, V> D for map<K, V>",
            "map { 1: a }",
        ),
        ("Ok(4)", "<T, E> D for Result<T, E>", "Ok(4)"),
    ] {
        let ty = match impl_for.split(" for ").nth(1).unwrap() {
            "list<T>" => "list<int>",
            "Option<T>" => "Option<int>",
            "map<K, V>" => "map<int, str>",
            _ => "Result<int, str>",
        };
        let src = format!(
            "trait D {{\n    fn d(&self) -> int\n}}\nimpl{impl_for} {{\n    fn d(&self) -> int {{\n        7\n    }}\n}}\n\
             struct Box {{ v: dyn D }}\n\
             label start {{\n    let x: {ty} = {value}\n    let d: dyn D = x\n    let b = Box {{ v: d }}\n    @ui::say(\"a\")\n    @ui::say(\"${{d.d()}} ${{b.v.d()}} ${{x}}\")\n    end\n}}\n"
        );
        let prog =
            compile_modules(&[("main", &src)], &reg).unwrap_or_else(|e| panic!("{e:?}\n{src}"));
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        let saved = vm.save().unwrap();
        let (mut again, report) = Vm::load(&prog, &reg, VmConfig::default(), &saved)
            .unwrap_or_else(|e| panic!("{value}: {e:?}"));
        let position = report.resolved_by;
        assert_eq!(position, ResolvedBy::Hash, "{value}: {report:?}");
        resume(&mut again);
        let y = again.run().unwrap();
        assert_eq!(text_of(&y), format!("7 7 {want}"), "{value}");
    }
}

// @spec: trait.dyn-save builtin-trait.by-value.constraints
#[test]
fn a_dyn_value_whose_impl_has_constraints_is_loaded_again() {
    let reg = ui_registry(&[], |_| {});
    for (constraint, ty, value) in [
        ("Key", "str", "\"a\""),
        ("Key", "(int, bool)", "(1, true)"),
        ("Ord", "Own", "Own { n: 1 }"),
        ("Eq", "Option<list<int>>", "None"),
        ("Eq", "Own", "Own { n: 1 }"),
        ("Serializable", "map<str, float>", "map { \"a\": 1.5 }"),
        ("Display", "list<Own>", "[Own { n: 1 }]"),
        ("Default", "(int, str)", "(1, \"a\")"),
        ("Add<Output = T>", "Own", "Own { n: 1 }"),
        ("Add<Output = T>", "W<W<float>>", "W { v: W { v: 1.5 } }"),
        ("Mul<int, Output = T>", "int", "1"),
        ("Bag<Item = int>", "Own", "Own { n: 1 }"),
        ("Bag<Item = str>", "W<str>", "W { v: \"a\" }"),
    ] {
        let src = format!(
            "trait D {{\n    fn d(&self) -> int\n}}\ntrait Bag {{\n    type Item\n    fn first(self) -> Self::Item\n}}\n\
             struct Own {{ n: int }}\nimpl Eq for Own {{ fn eq(self, o: Self) -> bool {{ self.n == o.n }} }}\n\
             impl Ord for Own {{ fn cmp(self, o: Self) -> Ordering {{ self.n.cmp(o.n) }} }}\n\
             impl Add for Own {{\n    type Output = Own\n    fn add(self, o: Own) -> Own {{ self }}\n}}\n\
             impl Bag for Own {{\n    type Item = int\n    fn first(self) -> int {{ self.n }}\n}}\n\
             struct W<A> {{ v: A }}\nimpl<A: Add<Output = A>> Add for W<A> {{\n    type Output = W<A>\n    fn add(self, o: W<A>) -> W<A> {{ self }}\n}}\n\
             impl<A> Bag for W<A> {{\n    type Item = A\n    fn first(self) -> A {{ self.v }}\n}}\n\
             struct G<T> {{ v: T }}\nimpl<T: {constraint}> D for G<T> {{\n    fn d(&self) -> int {{\n        7\n    }}\n}}\n\
             label start {{\n    let x: {ty} = {value}\n    let d: dyn D = G {{ v: x }}\n    @ui::say(\"a\")\n    @ui::say(\"${{d.d()}}\")\n    end\n}}\n"
        );
        let prog =
            compile_modules(&[("main", &src)], &reg).unwrap_or_else(|e| panic!("{e:?}\n{src}"));
        let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
        vm.run().unwrap();
        let saved = vm.save().unwrap();
        let (mut again, report) = Vm::load(&prog, &reg, VmConfig::default(), &saved)
            .unwrap_or_else(|e| panic!("{constraint} {value}: {e:?}"));
        let position = report.resolved_by;
        assert_eq!(
            position,
            ResolvedBy::Hash,
            "{constraint} {value}: {report:?}"
        );
        resume(&mut again);
        assert_eq!(text_of(&again.run().unwrap()), "7", "{constraint} {value}");
    }
}
