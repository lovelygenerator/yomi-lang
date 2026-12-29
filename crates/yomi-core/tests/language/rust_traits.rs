//! Traits as Rust has them: supertraits, associated types, associated constants, generic methods and user iterators.

use yomi_core::{
    CompileOptions, DiagCode, Diagnostic, Input, Program, Registry, Severity, Source, Value, Vm,
    VmConfig, Yield,
};

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    r
}

fn compile(src: &Source) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    yomi_core::compile(
        std::slice::from_ref(src),
        &registry(),
        &CompileOptions::default(),
    )
}

/// Runs a core language file to the end and returns what was said.
fn said(src: &str) -> Vec<String> {
    let reg = registry();
    let (p, diags) = compile(&Source::core("main", src)).unwrap_or_else(|d| panic!("{d:?}"));
    assert!(
        diags.iter().all(|d| d.severity != Severity::Error),
        "{diags:?}"
    );
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run().unwrap() {
            Yield::Stop { args, .. } => {
                out.push(args[0].to_text());
                vm.resume(Input::Return(Value::Unit)).unwrap();
            }
            _ => return out,
        }
    }
}

/// The codes of the errors of a core language file.
fn errors(src: &str) -> Vec<DiagCode> {
    let diags = match compile(&Source::core("main", src)) {
        Ok((_, d)) | Err(d) => d,
    };
    diags
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code)
        .collect()
}

// @spec: trait.super.constraint
#[test]
fn a_supertrait_method_is_seen_through_the_subtrait() {
    let src = r#"
trait Named {
    fn name(&self) -> str
}
trait Shape: Named + Display {
    fn area(&self) -> int
    fn describe(&self) -> str {
        "${self.name()} ${self.area()} ${self}"
    }
}
struct Sq {
    side: int
}
impl Named for Sq {
    fn name(&self) -> str { "sq" }
}
impl Display for Sq {
    fn fmt(&self) -> str { "<${self.side}>" }
}
impl Shape for Sq {
    fn area(&self) -> int { self.side * self.side }
}
fn need_named<T: Named>(x: T) -> str { x.name() }
fn show<T: Shape>(x: T) -> str { "${x.describe()} ${need_named(x)}" }
label start {
    let s = Sq { side: 3 }
    @ui::say(show(s))
    let d: dyn Shape = s
    @ui::say("${d.name()} ${d.area()}")
}
"#;
    assert_eq!(said(src), ["sq 9 <3> sq", "sq 9"]);
}

#[test]
fn an_impl_needs_its_supertraits() {
    let src = r#"
trait A {
    fn a(&self) -> int
}
trait B: A {
    fn b(&self) -> int
}
struct X {}
impl B for X {
    fn b(&self) -> int { 1 }
}
"#;
    assert_eq!(errors(src), [DiagCode::MissingSupertraitImpl]);
}

#[test]
fn a_trait_cannot_be_its_own_supertrait() {
    let src = r#"
trait C: D {
    fn c(&self) -> int
}
trait D: C {
    fn d(&self) -> int
}
"#;
    assert!(errors(src).contains(&DiagCode::CyclicSupertrait));
}

#[test]
fn empty_trait_and_impl_bodies_fit_on_one_line() {
    let src = r#"
trait M {}
struct Z {}
impl M for Z {}
impl Z {}
fn h<T: M>(x: T) -> int { 1 }
label start {
    @ui::say("${h(Z {})}")
}
"#;
    assert_eq!(said(src), ["1"]);
}

// @spec: trait.method-type-params
#[test]
fn a_trait_method_can_have_its_own_type_parameters() {
    let src = r#"
trait Show {
    fn show(&self) -> str
}
struct Q {
    n: int
}
impl Show for Q {
    fn show(&self) -> str { "q${self.n}" }
}
trait Conv {
    fn wrap<T: Show>(&self, x: T) -> str
    fn twice<T>(&self, x: T) -> list<T> {
        [x, x]
    }
    fn make<T: Default>(&self) -> T {
        T::default()
    }
}
struct P {
    tag: str
}
impl Conv for P {
    fn wrap<U: Show>(&self, x: U) -> str { "${self.tag}(${x.show()})" }
}
struct D {
    v: int = 4
}
fn go<C: Conv>(c: C) -> str { c.wrap(Q { n: 7 }) }
fn mk<C: Conv>(c: C) -> D { c.make() }
label start {
    let p = P { tag: "p" }
    let d: D = p.make()
    @ui::say("${p.wrap(Q { n: 1 })} ${p.twice(2).len()} ${go(p)} ${d.v} ${mk(p).v}")
}
"#;
    assert_eq!(said(src), ["p(q1) 2 p(q7) 4 4"]);
}

#[test]
fn a_trait_with_a_generic_method_cannot_be_dyn() {
    let src = r#"
trait Conv {
    fn twice<T>(&self, x: T) -> list<T>
}
fn bad(c: dyn Conv) {}
"#;
    assert_eq!(errors(src), [DiagCode::InvalidDyn]);
    let src = r#"
trait Show {
    fn show(&self) -> str
}
trait Conv {
    fn wrap<T: Show>(&self, x: T) -> str
}
struct P {}
impl Conv for P {
    fn wrap<T: Show + Eq>(&self, x: T) -> str { "" }
}
"#;
    assert_eq!(errors(src), [DiagCode::ImplSignatureMismatch]);
}

// @spec: trait.assoc-const
#[test]
fn a_trait_can_have_associated_constants() {
    let src = r#"
trait Limit {
    const MAX: int
    const NAME: str = "limit"
    fn show(&self) -> str {
        "${Self::NAME}=${Self::MAX}"
    }
}
struct A {}
struct B {}
impl Limit for A {
    const MAX: int = 3
}
impl Limit for B {
    const MAX: int = 7
    const NAME: str = "b"
}
fn top<T: Limit>(x: T) -> int { T::MAX * 10 }
label start {
    @ui::say("${A::MAX} ${B::NAME} ${top(B {})} ${A {}.show()} ${B {}.show()}")
}
"#;
    assert_eq!(said(src), ["3 b 70 limit=3 b=7"]);
    let src = r#"
trait L {
    const MAX: int
}
struct A {}
impl L for A {
    const MAX: str = "x"
}
struct B {}
impl L for B {}
"#;
    assert_eq!(
        errors(src),
        [DiagCode::ImplSignatureMismatch, DiagCode::MissingImplMethod]
    );
}

// @spec: trait.assoc-type.paths
#[test]
fn a_trait_can_have_associated_types() {
    let src = r#"
trait Show {
    fn show(&self) -> str
}
impl Show for int {
    fn show(&self) -> str { "i${self}" }
}
trait Container {
    type Item: Show
    fn get(&self) -> Self::Item
    fn twice(&self) -> list<Self::Item> {
        [self.get(), self.get()]
    }
}
struct Box1 { v: int }
impl Container for Box1 {
    type Item = int;
    fn get(&self) -> Self::Item { self.v }
}
struct W<T> { x: T }
impl<T: Show> Container for W<T> {
    type Item = T
    fn get(&self) -> T { self.x }
}
fn first<C: Container>(c: C) -> C::Item { c.get() }
fn again<C: Container>(c: C) -> C::Item {
    let y: C::Item = first(c)
    y
}
fn plus<C: Container<Item = int>>(c: C) -> int { c.get() + 1 }
label start {
    let b = Box1 { v: 3 }
    @ui::say("${first(b)} ${plus(b)} ${again(W { x: 9 }).show()} ${b.twice().len()}")
}
"#;
    assert_eq!(said(src), ["3 4 i9 2"]);
    let src = r#"
trait Show {
    fn show(&self) -> str
}
trait Container {
    type Item: Show
    fn get(&self) -> Self::Item
}
struct A { v: int }
impl Container for A {
    type Item = int
    fn get(&self) -> int { self.v }
}
struct B { v: int }
impl Container for B {
    fn get(&self) -> int { self.v }
}
struct C { v: int }
impl Container for C {
    type Other = str
}
fn bad<T: Container>(c: T) -> T::Nope { c.get() }
"#;
    assert_eq!(
        errors(src),
        [
            DiagCode::ConstraintNotMet,
            DiagCode::MissingImplMethod,
            DiagCode::MissingImplMethod,
            DiagCode::MissingImplMethod,
            DiagCode::UnknownImplMethod,
            DiagCode::UnknownType,
        ]
    );
    let src = r#"
trait Container {
    type Item
    fn get(&self) -> Self::Item
}
struct A { v: str }
impl Container for A {
    type Item = str
    fn get(&self) -> str { self.v }
}
fn plus<C: Container<Item = int>>(c: C) -> int { c.get() + 1 }
fn use_it() -> int { plus(A { v: "x" }) }
fn d(x: dyn Container) {}
"#;
    assert_eq!(
        errors(src),
        [DiagCode::ConstraintNotMet, DiagCode::InvalidDyn]
    );
}

// @spec: builtin-trait.iterator iter.user-iterator
#[test]
fn a_script_type_can_implement_iterator() {
    let src = r#"
struct Counter { n: int, max: int }
impl Iterator for Counter {
    type Item = int
    fn next(&mut self) -> Option<int> {
        if self.n >= self.max {
            return None
        }
        self.n += 1
        Some(self.n)
    }
}
fn total<I: Iterator<Item = int>>(it: I) -> int {
    let mut s = 0
    for x in it {
        s += x
    }
    s
}
fn firsts<I: Iterator>(it: I) -> list<I::Item> {
    it.take(2).collect()
}
label start {
    let mut c = Counter { n: 0, max: 5 }
    let a = c.next()
    let three = Counter { n: 0, max: 3 }
    let mut out = ""
    for x in three {
        out = "${out}${x},"
    }
    let ys: list<int> = c.map(|x| x * 10).filter(|x| x > 20).collect()
    let mut w = Counter { n: 0, max: 2 }
    let mut got = 0
    while let Some(v) = w.next() {
        got += v
    }
    @ui::say("${a} ${out} ${ys} ${c.count()} ${total(Counter { n: 0, max: 4 })} ${firsts(Counter { n: 5, max: 9 })} ${got}")
}
"#;
    assert_eq!(said(src), ["Some(1) 1,2,3, [30, 40, 50] 4 10 [6, 7] 3"]);
    let src = r#"
struct A { n: int }
impl Iterator for A {
    fn next(&mut self) -> Option<int> { None }
}
struct B { n: int }
impl Iterator for B {
    type Item = int
    fn next(&self) -> Option<int> { None }
}
fn f(x: dyn Iterator) {}
"#;
    assert_eq!(
        errors(src),
        [
            DiagCode::MissingImplMethod,
            DiagCode::ImplSignatureMismatch,
            DiagCode::InvalidDyn,
        ]
    );
}

#[test]
fn a_trait_with_an_associated_type_can_be_dyn_with_the_type_given() {
    let src = r#"
trait Bag {
    type Item
    fn first(&self) -> Option<Self::Item>
    fn count(&self) -> int
}
trait Named: Bag {
    fn title(&self) -> str
}
struct Ints { xs: list<int> }
impl Bag for Ints {
    type Item = int
    fn first(&self) -> Option<int> { self.xs.get(0) }
    fn count(&self) -> int { self.xs.len() }
}
impl Named for Ints {
    fn title(&self) -> str { "ints" }
}
struct Boxed<T> { x: T }
impl<T> Bag for Boxed<T> {
    type Item = T
    fn first(&self) -> Option<T> { Some(self.x) }
    fn count(&self) -> int { 1 }
}
fn total<B: Bag<Item = int>>(b: B) -> int { b.first().unwrap_or(0) + b.count() }
fn heads<B: Bag>(b: B) -> Option<B::Item> { b.first() }
fn wrap<B: Bag<Item = int>>(b: B) -> dyn Bag<Item = int> { b }
label start {
    let bags: list<dyn Bag<Item = int>> = [Ints { xs: [3, 4] }, Boxed { x: 9 }, wrap(Boxed { x: 1 })]
    let mut out = ""
    for b in bags {
        out = "${out}${b.count()}${b.first()}${total(b)}${heads(b)},"
    }
    let n: dyn Named<Item = int> = Ints { xs: [7] }
    @ui::say("${out} ${n.title()} ${n.first()}")
}
"#;
    assert_eq!(
        said(src),
        ["2Some(3)5Some(3),1Some(9)10Some(9),1Some(1)2Some(1), ints Some(7)"]
    );
    let src = r#"
trait Bag {
    type Item: Eq
    fn first(&self) -> Option<Self::Item>
}
struct Words { ws: list<str> }
impl Bag for Words {
    type Item = str
    fn first(&self) -> Option<str> { self.ws.get(0) }
}
struct Hidden { f: fn() }
fn a(x: dyn Bag) {}
fn b() -> dyn Bag<Item = int> { Words { ws: [] } }
fn c(x: dyn Bag<Size = int>) {}
fn d(x: dyn Bag<Item = int, Item = str>) {}
fn e(x: dyn Bag<Item = Hidden>) {}
fn f(x: dyn Bag<Item = str>) -> Option<int> { x.first() }
"#;
    assert_eq!(
        errors(src),
        [
            DiagCode::InvalidDyn,
            DiagCode::TypeMismatch,
            DiagCode::UnknownImplMethod,
            DiagCode::DuplicateName,
            DiagCode::ConstraintNotMet,
            DiagCode::TypeMismatch,
        ]
    );
}

// @spec: trait.dyn-save
#[test]
fn a_dyn_value_with_associated_types_is_saved_and_loaded() {
    let src = r#"
trait Bag {
    type Item
    fn first(&self) -> Option<Self::Item>
}
struct Ints { xs: list<int> }
impl Bag for Ints {
    type Item = int
    fn first(&self) -> Option<int> { self.xs.get(0) }
}
label start {
    let b: dyn Bag<Item = int> = Ints { xs: [5] }
    @ui::say("before")
    @ui::say("${b.first()}")
}
"#;
    let reg = registry();
    let (p, _) = compile(&Source::core("main", src)).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let bytes = vm.save().unwrap();
    let (mut vm, _) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => assert_eq!(args[0].to_text(), "Some(5)"),
        other => panic!("{other:?}"),
    }
}

// @spec: trait.assoc-type.in-fields
#[test]
fn a_struct_can_hold_associated_types_of_its_type_parameters() {
    let src = r#"
trait Bag {
    type Item
    fn first(&self) -> Option<Self::Item>
}
trait Keyed {
    type Key
    fn key(&self) -> Self::Key
}
struct Ints { xs: list<int> }
impl Bag for Ints {
    type Item = int
    fn first(&self) -> Option<int> { self.xs.get(0) }
}
struct Words { ws: list<str> }
impl Bag for Words {
    type Item = str
    fn first(&self) -> Option<str> { self.ws.get(0) }
}
struct Boxed<T> { x: T }
impl<T> Bag for Boxed<T> {
    type Item = T
    fn first(&self) -> Option<T> { Some(self.x) }
}
struct Holder<B: Bag> { bag: B, last: Option<B::Item> }
enum Slot<B: Bag> { Empty, Full(B::Item) }
fn fill<B: Bag>(b: B) -> Holder<B> {
    Holder { bag: b, last: b.first() }
}
fn slot<B: Bag>(b: B) -> Slot<B> {
    match b.first() {
        Some(x) => Slot::Full(x),
        None => Slot::Empty,
    }
}
fn peek<B: Bag>(h: Holder<B>) -> Option<B::Item> { h.last }
struct Pair { k: str }
impl Keyed for Pair {
    type Key = str
    fn key(&self) -> str { self.k }
}
trait Shelf {
    type Item: Keyed
    fn top(&self) -> Self::Item
}
struct Ps { ps: list<Pair> }
impl Shelf for Ps {
    type Item = Pair
    fn top(&self) -> Pair { self.ps[0] }
}
struct Index<S: Shelf> { shelf: S, key: S::Item::Key }
label start {
    let h = fill(Ints { xs: [3, 4] })
    let n: int = h.last.unwrap_or(0) + 1
    let w = fill(Words { ws: ["a"] })
    let s: str = w.last.unwrap_or("")
    let bx = fill(Boxed { x: 2.5 })
    let f: float = bx.last.unwrap_or(0.0)
    let d: Holder<dyn Bag<Item = int>> = Holder { bag: Ints { xs: [8] }, last: Some(8) }
    let sl = slot(Words { ws: ["z"] })
    let got = match sl {
        Slot::Full(x) => x,
        Slot::Empty => "-",
    }
    let ix = Index { shelf: Ps { ps: [Pair { k: "q" }] }, key: "q" }
    @ui::say("${n} ${s} ${f} ${d.last} ${got} ${ix.key} ${peek(h)}")
    @ui::say("${h.last} ${w.last}")
}
"#;
    assert_eq!(
        said(src),
        ["4 a 2.5 Some(8) z q Some(3)", "Some(3) Some(a)"]
    );
    // Saved and loaded with the associated types decided by the type arguments
    let reg = registry();
    let (p, _) = compile(&Source::core("main", src)).unwrap_or_else(|d| panic!("{d:?}"));
    let mut vm = Vm::new(&p, &reg, VmConfig::default()).unwrap();
    assert!(matches!(vm.run().unwrap(), Yield::Stop { .. }));
    let bytes = vm.save().unwrap();
    let (mut vm, _) = Vm::load(&p, &reg, VmConfig::default(), &bytes).unwrap();
    vm.resume(Input::Return(Value::Unit)).unwrap();
    match vm.run().unwrap() {
        Yield::Stop { args, .. } => assert_eq!(args[0].to_text(), "Some(3) Some(a)"),
        other => panic!("{other:?}"),
    }
    let src = r#"
trait Bag {
    type Item
    fn first(&self) -> Option<Self::Item>
}
struct Ints { xs: list<int> }
impl Bag for Ints {
    type Item = int
    fn first(&self) -> Option<int> { self.xs.get(0) }
}
struct Plain {}
struct Holder<B: Bag> { bag: B, last: Option<B::Item> }
struct Bad<B: Bag> { x: B::Nope }
struct Fixed<B: Bag<Item = str>> { b: B }
fn make() -> Holder<Ints> {
    Holder { bag: Ints { xs: [] }, last: Some("x") }
}
fn other(h: Holder<Plain>) {}
fn fixed(f: Fixed<Ints>) {}
"#;
    assert_eq!(
        errors(src),
        [
            DiagCode::UnknownType,
            DiagCode::TypeMismatch,
            DiagCode::ConstraintNotMet,
            DiagCode::ConstraintNotMet,
        ]
    );
}
