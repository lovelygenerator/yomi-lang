//! Which `impl Display` and `impl Eq` a value gets when the `impl` has constraints: for each constraint and many types, as
//! the compiler answers for the type (`spec/language/12-builtins/09-traits.md`).

use yomi_core::{CompileOptions, Registry, Severity, Source, Value, Vm, VmConfig};

const DECLS: &str = r#"trait Show { fn show(self) -> str }
trait Bag {
    type Item
    fn first(self) -> Self::Item
}
struct Pl { n: int }
struct Fl { f: float }
struct Sh { n: int }
impl Show for Sh { fn show(self) -> str { "sh" } }
impl Bag for Sh {
    type Item = int
    fn first(self) -> int { self.n }
}
impl Bag for Pl {
    type Item = str
    fn first(self) -> str { "p" }
}
impl Add for Sh {
    type Output = Sh
    fn add(self, o: Sh) -> Sh { Sh { n: self.n + o.n } }
}
impl Add for Pl {
    type Output = int
    fn add(self, o: Pl) -> int { self.n + o.n }
}
struct Ce { n: int }
impl Eq for Ce { fn eq(self, o: Self) -> bool { true } }
impl Ord for Ce { fn cmp(self, o: Self) -> Ordering { Ordering::Equal } }
struct Cd { n: int }
impl Default for Cd { fn default() -> Cd { Cd { n: 1 } } }
struct Ad { n: int = 3 }
struct Hf { f: fn(int) -> int }
struct Hd { d: dyn Show }
struct Ho { o: Option<fn(int) -> int> }
struct Hi { i: Option<Identity> }
struct Hm { m: map<fixed, int> }
enum En { A, B(int) }
enum Ef { A, B(float) }
struct G<A> { a: A }
struct Go<A> { a: Option<A>, l: list<int> }
struct Gm<A: Key> { m: map<A, int> }
enum Gn<A> { N, V(int, A) }
struct Gs<A> { a: A }
impl<A: Show> Show for Gs<A> { fn show(self) -> str { "gs" } }
impl<A: Ord> Bag for Gs<A> {
    type Item = A
    fn first(self) -> A { self.a }
}
struct Ge<A> { a: A }
impl<A: Key> Eq for Ge<A> { fn eq(self, o: Self) -> bool { true } }
struct Gr<A> { a: A }
impl<A: Ord> Eq for Gr<A> { fn eq(self, o: Self) -> bool { true } }
impl<A: Ord> Ord for Gr<A> { fn cmp(self, o: Self) -> Ordering { self.a.cmp(o.a) } }
struct Gso<A> { a: A }
impl<A: Ord> Show for Gso<A> { fn show(self) -> str { "gso" } }
struct Gd<A> { a: A }
impl<A: Default> Default for Gd<A> { fn default() -> Gd<A> { Gd { a: A::default() } } }
struct Gl<A> { a: A }
impl<A: Lerp> Lerp for Gl<A> { fn lerp(self, o: Self, t: float) -> Self { self } }
struct Ga<A> { a: A }
impl<A: Add<Output = A>> Add for Ga<A> {
    type Output = Ga<A>
    fn add(self, o: Ga<A>) -> Ga<A> { Ga { a: self.a + o.a } }
}
struct Up { n: int }
impl Iterator for Up {
    type Item = int
    fn next(&mut self) -> Option<int> { None }
}
trait Tag { fn tag(self) -> str }
impl<A: Show> Tag for list<A> { fn tag(self) -> str { "l" } }
impl<A: Key, V: Show> Tag for map<A, V> { fn tag(self) -> str { "m" } }
impl<A: Tag> Tag for Option<A> { fn tag(self) -> str { "o" } }
struct Fr { n: int }
impl From<int> for Fr { fn from(n: int) -> Fr { Fr { n: n } } }
impl Into<str> for Pl { fn into(self) -> str { "p" } }
struct Gi<A> { a: A }
impl<A> Into<A> for Gi<A> { fn into(self) -> A { self.a } }
struct Dp { n: int }
impl Display for Dp { fn fmt(self) -> str { "dp" } }
"#;

const CONSTRAINTS: &[&str] = &[
    "Eq",
    "Ord",
    "Key",
    "Lerp",
    "Lerp<fixed>",
    "Display",
    "Default",
    "Serializable",
    "Show",
    "Bag",
    "Bag<Item = int>",
    "Add<Output = T>",
    "Add<Output = int>",
    "Add<int, Output = T>",
    "Mul<Output = T>",
    "Neg<Output = T>",
    "Iterator",
    "Iterator<Item = int>",
    "Into<str>",
    "From<int>",
    "Show + Eq",
    "Tag",
    "Into<int>",
];

/// Types, each with a value of it.
const TYPES: &[(&str, &str)] = &[
    ("int", "1"),
    ("float", "1.5"),
    ("fixed", "1.5fx"),
    ("bool", "true"),
    ("char", "'a'"),
    ("str", r#""a""#),
    ("()", "()"),
    ("list<int>", "[1]"),
    ("list<float>", "[1.5]"),
    ("Option<int>", "Some(1)"),
    ("Option<int>", "None"),
    ("Result<int, str>", "Ok(1)"),
    ("map<str, int>", r#"map { "a": 1 }"#),
    ("map<bool, int>", "map { true: 1 }"),
    ("(int, str)", r#"(1, "a")"#),
    ("(int, float)", "(1, 1.5)"),
    ("(int, list<int>)", "(1, [1])"),
    ("fn(int) -> int", "|x| x"),
    ("Range", "0..2"),
    ("Ordering", "1.cmp(2)"),
    ("Iter<int>", "[1].iter()"),
    ("list<fn(int) -> int>", "[|x| x]"),
    ("Pl", "Pl { n: 1 }"),
    ("Sh", "Sh { n: 1 }"),
    ("Ce", "Ce { n: 1 }"),
    ("Cd", "Cd { n: 1 }"),
    ("Ad", "Ad { n: 1 }"),
    ("Dp", "Dp { n: 1 }"),
    ("Up", "Up { n: 1 }"),
    ("Fr", "Fr { n: 1 }"),
    ("Fl", "Fl { f: 1.5 }"),
    ("list<Sh>", "[Sh { n: 1 }]"),
    ("Option<list<Sh>>", "Some([Sh { n: 1 }])"),
    ("Option<list<int>>", "Some([1])"),
    ("map<str, Sh>", r#"map { "a": Sh { n: 1 } }"#),
    ("Hf", "Hf { f: |x| x }"),
    ("Hd", "Hd { d: Sh { n: 1 } }"),
    ("Ho", "Ho { o: None }"),
    ("Hi", "Hi { i: None }"),
    ("Hm", "Hm { m: map {} }"),
    ("Hm", "Hm { m: map { 1.5fx: 1 } }"),
    ("En", "En::A"),
    ("En", "En::B(1)"),
    ("Ef", "Ef::A"),
    ("Ef", "Ef::B(1.5)"),
    ("G<int>", "G { a: 1 }"),
    ("G<float>", "G { a: 1.5 }"),
    ("G<str>", r#"G { a: "a" }"#),
    ("G<list<int>>", "G { a: [1] }"),
    ("G<Sh>", "G { a: Sh { n: 1 } }"),
    ("G<Pl>", "G { a: Pl { n: 1 } }"),
    ("G<fixed>", "G { a: 1.5fx }"),
    ("G<bool>", "G { a: true }"),
    ("Gs<int>", "Gs { a: 1 }"),
    ("Gs<float>", "Gs { a: 1.5 }"),
    ("Gs<str>", r#"Gs { a: "a" }"#),
    ("Gs<list<int>>", "Gs { a: [1] }"),
    ("Gs<Sh>", "Gs { a: Sh { n: 1 } }"),
    ("Gs<Pl>", "Gs { a: Pl { n: 1 } }"),
    ("Gs<fixed>", "Gs { a: 1.5fx }"),
    ("Gs<bool>", "Gs { a: true }"),
    ("Ge<int>", "Ge { a: 1 }"),
    ("Ge<float>", "Ge { a: 1.5 }"),
    ("Ge<str>", r#"Ge { a: "a" }"#),
    ("Ge<list<int>>", "Ge { a: [1] }"),
    ("Ge<Sh>", "Ge { a: Sh { n: 1 } }"),
    ("Ge<Pl>", "Ge { a: Pl { n: 1 } }"),
    ("Ge<fixed>", "Ge { a: 1.5fx }"),
    ("Ge<bool>", "Ge { a: true }"),
    ("Gr<int>", "Gr { a: 1 }"),
    ("Gr<float>", "Gr { a: 1.5 }"),
    ("Gr<str>", r#"Gr { a: "a" }"#),
    ("Gr<list<int>>", "Gr { a: [1] }"),
    ("Gr<Sh>", "Gr { a: Sh { n: 1 } }"),
    ("Gr<Pl>", "Gr { a: Pl { n: 1 } }"),
    ("Gr<fixed>", "Gr { a: 1.5fx }"),
    ("Gr<bool>", "Gr { a: true }"),
    ("Gso<int>", "Gso { a: 1 }"),
    ("Gso<float>", "Gso { a: 1.5 }"),
    ("Gso<str>", r#"Gso { a: "a" }"#),
    ("Gso<list<int>>", "Gso { a: [1] }"),
    ("Gso<Sh>", "Gso { a: Sh { n: 1 } }"),
    ("Gso<Pl>", "Gso { a: Pl { n: 1 } }"),
    ("Gso<fixed>", "Gso { a: 1.5fx }"),
    ("Gso<bool>", "Gso { a: true }"),
    ("Gd<int>", "Gd { a: 1 }"),
    ("Gd<float>", "Gd { a: 1.5 }"),
    ("Gd<str>", r#"Gd { a: "a" }"#),
    ("Gd<list<int>>", "Gd { a: [1] }"),
    ("Gd<Sh>", "Gd { a: Sh { n: 1 } }"),
    ("Gd<Pl>", "Gd { a: Pl { n: 1 } }"),
    ("Gd<fixed>", "Gd { a: 1.5fx }"),
    ("Gd<bool>", "Gd { a: true }"),
    ("Gl<int>", "Gl { a: 1 }"),
    ("Gl<float>", "Gl { a: 1.5 }"),
    ("Gl<str>", r#"Gl { a: "a" }"#),
    ("Gl<list<int>>", "Gl { a: [1] }"),
    ("Gl<Sh>", "Gl { a: Sh { n: 1 } }"),
    ("Gl<Pl>", "Gl { a: Pl { n: 1 } }"),
    ("Gl<fixed>", "Gl { a: 1.5fx }"),
    ("Gl<bool>", "Gl { a: true }"),
    ("Ga<int>", "Ga { a: 1 }"),
    ("Ga<float>", "Ga { a: 1.5 }"),
    ("Ga<str>", r#"Ga { a: "a" }"#),
    ("Ga<list<int>>", "Ga { a: [1] }"),
    ("Ga<Sh>", "Ga { a: Sh { n: 1 } }"),
    ("Ga<Pl>", "Ga { a: Pl { n: 1 } }"),
    ("Ga<fixed>", "Ga { a: 1.5fx }"),
    ("Ga<bool>", "Ga { a: true }"),
    ("Gi<int>", "Gi { a: 1 }"),
    ("Gi<float>", "Gi { a: 1.5 }"),
    ("Gi<str>", r#"Gi { a: "a" }"#),
    ("Gi<list<int>>", "Gi { a: [1] }"),
    ("Gi<Sh>", "Gi { a: Sh { n: 1 } }"),
    ("Gi<Pl>", "Gi { a: Pl { n: 1 } }"),
    ("Gi<fixed>", "Gi { a: 1.5fx }"),
    ("Gi<bool>", "Gi { a: true }"),
    ("Go<int>", "Go { a: Some(1), l: [] }"),
    ("Go<float>", "Go { a: Some(1.5), l: [] }"),
    ("Go<str>", r#"Go { a: Some("a"), l: [] }"#),
    ("Go<list<int>>", "Go { a: Some([1]), l: [] }"),
    ("Go<Sh>", "Go { a: Some(Sh { n: 1 }), l: [] }"),
    ("Go<Pl>", "Go { a: Some(Pl { n: 1 }), l: [] }"),
    ("Go<fixed>", "Go { a: Some(1.5fx), l: [] }"),
    ("Go<bool>", "Go { a: Some(true), l: [] }"),
    ("Gn<int>", "Gn::V(1, 1)"),
    ("Gn<float>", "Gn::V(1, 1.5)"),
    ("Gn<Sh>", "Gn::V(1, Sh { n: 1 })"),
    ("Gn<list<int>>", "Gn::V(1, [1])"),
    ("Gm<int>", "Gm { m: map { 1: 1 } }"),
    ("Gm<str>", r#"Gm { m: map { "a": 1 } }"#),
    ("Gm<fixed>", "Gm { m: map { 1.5fx: 1 } }"),
    ("Gm<bool>", "Gm { m: map { true: 1 } }"),
];

/// Compiles `DECLS`, `decls` and `fns`, one line for each of [`TYPES`]. The errors are given by the index of the `fn` and
/// the code.
fn check(
    decls: &str,
    fns: &[Option<String>],
) -> Result<yomi_core::Program, Vec<(usize, &'static str)>> {
    let head = format!("{DECLS}{decls}\n");
    let first = head.lines().count();
    let mut src = head;
    for f in fns {
        src.push_str(f.as_deref().unwrap_or(""));
        src.push('\n');
    }
    let sources = [Source::core("main", &src)];
    match yomi_core::compile(&sources, &Registry::new(), &CompileOptions::default()) {
        Ok((program, _)) => Ok(program),
        Err(ds) => Err(ds
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| {
                let at = (d.line as usize).checked_sub(first + 1);
                (at.unwrap_or_else(|| panic!("{d:?}")), d.code.as_str())
            })
            .collect()),
    }
}

/// Whether each type of [`TYPES`] meets the constraint, as the compiler says for `fn need<T: constraint>`.
fn met(constraint: &str) -> Vec<bool> {
    let calls: Vec<_> = TYPES
        .iter()
        .enumerate()
        .map(|(i, (t, v))| Some(format!("fn c{i}() {{ let x: {t} = {v}; need(x) }}")))
        .collect();
    let decls = format!("fn need<T: {constraint}>(x: T) {{}}");
    let mut met = vec![true; TYPES.len()];
    for (i, code) in check(&decls, &calls).err().unwrap_or_default() {
        let told = ["constraint_not_met", "cannot_infer_type"].contains(&code);
        assert!(told, "{constraint} {:?}: {code}", TYPES[i]);
        met[i] = false;
    }
    met
}

/// What `text`, an expression of a `str` about the value `x`, gives for each type; `None` where it is an error of `refused`.
fn texts(decls: &str, text: &str, refused: &[&str]) -> Vec<Option<String>> {
    let mut fns: Vec<_> = TYPES
        .iter()
        .enumerate()
        .map(|(i, (t, v))| Some(format!("fn c{i}() -> str {{ let x: {t} = {v}; {text} }}")))
        .collect();
    let program = check(decls, &fns).unwrap_or_else(|errors| {
        for (i, code) in errors {
            assert!(refused.contains(&code), "{:?}: {code}", TYPES[i]);
            fns[i] = None;
        }
        check(decls, &fns).unwrap()
    });
    let reg = Registry::new();
    let mut vm = Vm::new(&program, &reg, VmConfig::default().start("")).unwrap();
    let name = |i: usize| format!("main::c{i}");
    let call = |(i, f): (usize, &Option<String>)| {
        f.as_ref()?;
        match vm.call_fn(&name(i), vec![]) {
            Ok(Value::Str(s)) => Some(s.to_string()),
            other => panic!("{:?}: {other:?}", TYPES[i]),
        }
    };
    fns.iter().enumerate().map(call).collect()
}

/// Whether the value tells its type: `None` is a value of every `Option`, so what the type does not meet is not seen.
fn told(value: &str) -> bool {
    value != "None"
}

// @spec: builtin-trait.by-value.constraints trait.impl-types
#[test]
fn a_constrained_display_and_eq_are_chosen_as_the_constraint_says_of_the_type() {
    let mut wrong = Vec::new();
    for constraint in CONSTRAINTS {
        let met = met(constraint);
        let shown = texts(
            &format!(
                "struct Bx<T> {{ v: T }}\nimpl<T: {constraint}> Display for Bx<T> {{ fn fmt(self) -> str {{ \"YES\" }} }}\nfn sh<X>(x: X) -> str {{ \"${{x}} ${{[x]}}\" }}"
            ),
            "let b = Bx { v: x }; \"${b} ${[b]} ${sh(b)} ${b.to_string()} ${Some((1, b))}\"",
            &[],
        );
        let equal = texts(
            &format!(
                "struct Bx<T> {{ v: T, k: int }}\nimpl<T: {constraint}> Eq for Bx<T> {{ fn eq(self, o: Self) -> bool {{ true }} }}\nfn sh<X: Eq>(x: X, y: X) -> bool {{ x == y && [x] == [y] && [x].contains(y) }}"
            ),
            "let b = Bx { v: x, k: 1 }; let c = Bx { v: x, k: 2 }; \"${b == c} ${[b] == [c]} ${sh(b, c)} ${(1, Some(b)) == (1, Some(c))}\"",
            &["invalid_operation", "constraint_not_met"],
        );
        for (i, (ty, value)) in TYPES.iter().enumerate() {
            if !met[i] && !told(value) {
                continue;
            }
            let yes = shown[i]
                .as_deref()
                .unwrap_or_default()
                .matches("YES")
                .count();
            if yes != if met[i] { 6 } else { 0 } {
                wrong.push(format!("{constraint}, {ty} {value}: {:?}", shown[i]));
            }
            let want = if met[i] {
                "true true true true"
            } else {
                "false false false false"
            };
            if equal[i].as_ref().is_some_and(|e| e != want) {
                wrong.push(format!("{constraint}, {ty} {value}: {:?}", equal[i]));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// @spec: builtin-trait.by-value.constraints
#[test]
fn a_value_that_does_not_tell_its_type_counts_as_meeting_the_constraint() {
    let src = "enum Rec<T> { Nil, More(T, list<Rec<T>>) }\nimpl<T: Key> Display for Rec<T> { fn fmt(self) -> str { \"r\" } }\nfn f() -> str {\n  let n: Rec<float> = Rec::Nil\n  \"${n} ${Rec::More(1, [])} ${Rec::More(1.5, [])} ${Rec::More(1.5, [n])}\"\n}\n";
    let reg = Registry::new();
    let (program, _) = yomi_core::compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let mut vm = Vm::new(&program, &reg, VmConfig::default().start("")).unwrap();
    let got = vm.call_fn("main::f", vec![]).unwrap();
    assert_eq!(
        format!("{got:?}"),
        "Str(\"r r Rec::More(1.5, []) Rec::More(1.5, [r])\")"
    );
}
