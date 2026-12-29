//! Rust grammar that core language files take as Rust does: one-line `fn` bodies, block comments, `use self::…` and
//! `use a::{self, …}`, `fn` and `use` inside bodies, `?` in lambdas, string literals over several lines and doc comments.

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

// @spec: fn.one-line-body
#[test]
fn a_fn_body_can_be_written_on_one_line() {
    let src = r#"
struct P {
    x: int
}

trait Twice {
    fn twice(&self) -> int { 2 }
}

impl P {
    fn new(x: int) -> Self { Self { x } }
    fn get(&self) -> int { self.x }
}

impl Twice for P {
}

fn add(a: int, b: int) -> int { let c = a + b; c }

fn sign(a: int) -> int { if a > 0 { 1 } else { 0 } }

label start {
    @ui::say("${P::new(5).get()} ${P::new(1).twice()} ${add(3, 4)} ${sign(2)}")
}
"#;
    assert_eq!(said(src), ["5 2 7 1"]);
    assert_eq!(
        errors("fn f() -> int { 1 } x\n"),
        [DiagCode::UnexpectedToken]
    );
}

// @spec: comment.block-inline
#[test]
fn block_comments_nest_and_can_stand_inside_a_line() {
    let src = r#"
/* A comment
   /* nested */
   over lines */
fn g(a: int /* the value */) -> int {
    a /* plus */ + 1
}

label start {
    /* in a body */
    @ui::say("${g(1)} /* in a string */")
}
"#;
    assert_eq!(said(src), ["2 /* in a string */"]);
    assert_eq!(
        errors("/* open\nfn f() {}\n"),
        [DiagCode::UnterminatedComment]
    );
}

// @spec: use.self-in-braces
#[test]
fn use_self_names_the_module_itself() {
    let src = r#"
use self::Color::Red
use self::Rank::*

enum Color { Red, Green }
enum Rank { Low, High }

label start {
    let c = Red
    let r = High
    @ui::say("${c == Color::Red} ${r == Rank::High}")
}
"#;
    assert_eq!(said(src), ["true true"]);
}

// @spec: use.in-body
#[test]
fn fn_and_use_in_a_body_are_seen_in_its_block() {
    let src = r#"
enum Color { Red, Green }

fn outer(a: int) -> int {
    use Color::*
    fn fact(n: int) -> int {
        if n <= 1 { 1 } else { n * fact(n - 1) }
    }
    fn pick() -> Color { Green }
    fn twice(n: int) -> int { fact(n) * 2 }
    match pick() {
        Red => 0,
        Green => twice(a),
    }
}

fn other() -> int {
    if true {
        use std::f64::consts::PI
        if PI > 3.0 { return 1 }
    }
    0
}

label start {
    @ui::say("${outer(4)} ${other()}")
}
"#;
    assert_eq!(said(src), ["48 1"]);
    // In a value block and in a label body
    let src = r#"
fn f(c: bool) -> int {
    let x = if c {
        fn g() -> int { 1 }
        g()
    } else {
        0
    };
    x
}

label start {
    fn h() -> int { 7 }
    @ui::say("${f(true)} ${h()}")
}
"#;
    assert_eq!(said(src), ["1 7"]);
    // Not outside the block, nor in another `fn`
    assert_eq!(
        errors(
            "fn f() -> int {\n    fn g() -> int { 1 }\n    g()\n}\nfn h() -> int {\n    g()\n}\n"
        ),
        [DiagCode::UnknownFunction]
    );
    assert_eq!(
        errors(
            "enum C { A }\nfn f() -> int {\n    if true {\n        use C::A\n    }\n    let _x = A\n    0\n}\n"
        ),
        [DiagCode::UnknownName]
    );
}

// @spec: lambda.return
#[test]
fn question_mark_leaves_a_lambda() {
    let src = r#"
fn half(n: int) -> Option<int> {
    if n % 2 == 0 { Some(n / 2) } else { None }
}

fn check(n: int) -> Result<int, str> {
    if n > 0 { Ok(n) } else { Err("neg") }
}

label start {
    let f = |n: int| {
        let h = half(n)?
        Some(h + 1)
    }
    let g = |n: int| half(half(n)?)
    let r = |n: int| -> Result<int, str> { Ok(check(n)? * 10) }
    @ui::say("${f(4)} ${f(3)} ${g(8)} ${g(6)} ${r(2)} ${r(-1)}")
}
"#;
    assert_eq!(said(src), ["Some(3) None Some(2) None Ok(20) Err(neg)"]);
    assert_eq!(
        errors(
            "fn half(n: int) -> Option<int> {\n    Some(n)\n}\nlabel start {\n    let f = |n: int| half(n)? + 1\n}\n"
        ),
        [DiagCode::QuestionReturnType]
    );
}

// @spec: string.line-continuation
#[test]
fn a_string_literal_can_go_on_to_later_lines() {
    let src = "
fn poem() -> str {
    let s = \"first
  second // not a comment
}
/* not a comment */ last\"  // a comment
    s
}

fn joined() -> str {
    \"one \\
     two\"
}

fn raw() -> str {
    r#\"a \"quoted\"
b \\n\"#
}

label start {
    @ui::say(poem())
    @ui::say(joined())
    @ui::say(raw())
}
";
    assert_eq!(
        said(src),
        [
            "first\n  second // not a comment\n}\n/* not a comment */ last",
            "one two",
            "a \"quoted\"\nb \\n"
        ]
    );
    let codes = errors("fn f() -> str {\n    let s = \"abc\n    s\n}\n");
    assert!(codes.contains(&DiagCode::UnterminatedString), "{codes:?}");
}

#[cfg(feature = "editor")]
// @spec: comment.doc
#[test]
fn hover_shows_doc_comments() {
    use yomi_core::tools::editor::{Pos, Workspace};
    let story = "//! The story.\n//! Second line.\n\n/// Adds one.\n///\n/// Returns `n + 1`.\nfn inc(n: int) -> int { n + 1 }\n";
    let main = "use story\n\nlabel start {\n    let _x = story::inc(1)\n}\n";
    let mut ws = Workspace::new(registry());
    ws.set_sources(&[Source::core("main", main), Source::core("story", story)]);
    let h = ws.hover("main", Pos::new(4, 22)).expect("hover");
    assert!(h.contains("fn inc(n: int) -> int"), "{h}");
    assert!(h.contains("Adds one.\n\nReturns `n + 1`."), "{h}");
    let h = ws.hover("main", Pos::new(1, 6)).expect("hover");
    assert!(h.contains("The story.\nSecond line."), "{h}");
}

// @spec: symbol.loop-label
#[test]
fn loop_labels_work_in_fn_bodies() {
    let src = r#"
fn sum_until_negative(grid: list<list<int>>) -> int {
    let mut n = 0
    'outer: for row in grid {
        for v in row {
            if v < 0 { break 'outer }
            n += v
        }
    }
    'w: while n > 10 {
        n -= 1
        continue 'w
    }
    'l: loop {
        n += 100
        break 'l
    }
    n
}

label start {
    @ui::say("${sum_until_negative([[1, 2], [3, -1, 50], [7]])}")
}
"#;
    assert_eq!(said(src), ["106"]);
}

// @spec: let.else
#[test]
fn let_else_can_close_its_else_block_on_the_same_line() {
    let src = r#"
fn get(o: Option<int>) -> int {
    let Some(v) = o else { return 0 }
    v
}
fn get2(o: Option<int>) -> int {
    let Some(v) = o else { return 0; };
    v
}
fn get3(o: Option<int>) -> int { let Some(v) = o else { return 0 }; v }
label start {
    @ui::say("${get(Some(1))} ${get2(None)} ${get3(Some(3))}")
}
"#;
    assert_eq!(said(src), ["1 0 3"]);
    let src = "fn f(o: Option<int>) -> int {\n    let Some(v) = o else { 1 }\n    v\n}\n";
    assert!(errors(src).contains(&DiagCode::LetElseNotDiverging));
}

// @spec: match-stmt.one-line
#[test]
fn a_match_statement_can_be_written_on_one_line() {
    let src = r#"
fn pick(o: Option<int>) -> int {
    match o { Some(v) if v > 1 => v * 10, Some(v) => v, None => 0 }
}
fn bump(o: Option<int>) -> int { let mut n = 0; match o { Some(v) => { n = v }, None => return -1, }; n + 1 }
label start {
    let o = Some(2)
    match o { Some(v) => @ui::say("got ${v}"), None => {} }
    @ui::say("${pick(Some(3))} ${pick(Some(1))} ${pick(None)} ${bump(Some(4))} ${bump(None)}")
}
"#;
    assert_eq!(said(src), ["got 2", "30 1 0 5 -1"]);
    let src = "fn f(o: Option<int>) -> int {\n    match o { Some(v) => v }\n}\n";
    assert!(errors(src).contains(&DiagCode::NonExhaustiveMatch));
}

// @spec: stmt.semicolon
#[test]
fn items_can_end_with_a_semicolon() {
    let src = r#"
const N: int = 3;
pub const M: list<int> = [
    1,
    2,
];
type Id = int;
struct Unit;
struct Pair(int, int);
trait Size {
    const K: int;
    fn size(self) -> int;
}
impl Size for Pair {
    const K: int = 10;
    fn size(self) -> int { self.0 + self.1 }
}
struct P { x: int }
impl P {
    const Z: int = 7;
}
label start {
    let id: Id = N + M.len() + P::Z
    @ui::say("${id} ${Pair(1, 2).size()} ${Pair::K}")
}
"#;
    assert_eq!(said(src), ["12 3 10"]);
}

// @spec: stmt.semicolon
#[test]
fn a_statement_ending_with_its_block_needs_no_semicolon_in_a_one_line_body() {
    let src = r#"
fn sign(x: int) -> int { if x > 0 { return 1 } else if x < 0 { return -1 } 0 }
fn sum(n: int) -> int { let mut s = 0; for i in 0..n { s += i } s }
fn half(n: int) -> int { let mut s = 0; while s * 2 < n { s += 1 }; s }
fn pick(o: Option<int>) -> int { let mut n = 0; match o { Some(v) => { n = v }, None => {} } n + 1 }
fn nested(x: int) -> int { let mut n = 0; if x > 0 { if x > 5 { n = 2 } n += 1 } n }
label start {
    @ui::say("${sign(3)} ${sign(-3)} ${sign(0)} ${sum(4)} ${half(5)} ${pick(Some(4))} ${nested(7)}")
}
"#;
    assert_eq!(said(src), ["1 -1 0 6 3 5 3"]);
}

#[test]
fn a_lambda_with_a_generic_return_type_can_have_a_multi_line_body() {
    let src = r#"
label start {
    let next = |x: Option<int>| -> Option<int> {
        let y = x?
        Some(y + 1)
    }
    let pair = |x: int| -> list<int> {
        let y = x + 1
        [x, y]
    }
    @ui::say("${next(Some(1)).unwrap_or(0)} ${next(None).unwrap_or(0)} ${pair(3).len()}")
}
"#;
    assert_eq!(said(src), ["2 0 2"]);
}

// @spec: impl.type-params
#[test]
fn an_associated_fn_of_a_generic_impl_takes_its_type_parameters_from_the_type() {
    let src = r#"
trait Size {
    fn size() -> int
}
struct One
struct Pair<T> { a: T }
impl Size for One {
    fn size() -> int { 1 }
}
impl<T: Size> Size for Pair<T> {
    fn size() -> int { T::size() * 2 }
}
fn total<T: Size>(x: T) -> int { T::size() }
label start {
    let p: Pair<Pair<One>> = Pair { a: Pair { a: One } }
    @ui::say("${Pair::<One>::size()} ${total(Pair { a: One })} ${total(p)} ${just::<Pair<One>>()}")
}
fn just<T: Size>() -> int { T::size() }
"#;
    assert_eq!(said(src), ["2 2 4 2"]);
}

// @spec: trait.generic.default-calls-self trait.generic.constraint-params
#[test]
fn traits_with_type_parameters_have_default_bodies_templates_and_constraints() {
    let src = r#"
trait Convert<T> {
    fn conv(&self) -> T
    fn twice(&self) -> list<T> { [self.conv(), self.conv()] }
}
struct Wrap<T> { v: T }
impl<T> Convert<T> for Wrap<T> {
    fn conv(&self) -> T { self.v }
}
struct Item { price: int }
impl Convert<int> for Item {
    fn conv(&self) -> int { self.price }
}
impl Convert<str> for Item {
    fn conv(&self) -> str { "p${self.price}" }
}
fn get<T, C: Convert<T>>(c: C) -> T { c.conv() }
fn both<T, C: Convert<T>>(c: C) -> list<T> {
    let one = get::<T, C>(c)
    let mut xs = c.twice()
    xs.push(one)
    xs
}
label start {
    let item = Item { price: 2 }
    let a: list<int> = item.twice()
    let b: list<str> = item.twice()
    let c: str = get(Wrap { v: "w" })
    let d: list<int> = both(Wrap { v: 7 })
    let e: dyn Convert<str> = Wrap { v: "x" }
    @ui::say("${a} ${b} ${c} ${d} ${e.twice()}")
}
"#;
    assert_eq!(said(src), ["[2, 2] [p2, p2] w [7, 7, 7] [x, x]"]);
    let src = "trait Convert<T> {\n    fn conv(&self) -> T\n}\nstruct W<T> { v: T }\nimpl<T> Convert<T> for W<T> {\n    fn conv(&self) -> T { self.v }\n}\nimpl<T> Convert<int> for W<T> {\n    fn conv(&self) -> int { 1 }\n}\n";
    assert_eq!(errors(src), [DiagCode::DuplicateImpl]);
}

#[test]
fn methods_chosen_by_self_get_the_tables_of_the_impls_type_parameters() {
    let src = r#"
trait Make {
    fn make() -> Self
}
impl Make for int {
    fn make() -> int { 7 }
}
impl Make for str {
    fn make() -> str { "s" }
}
trait Fill {
    fn fill(&self) -> str
    fn twice(&self) -> str { "${self.fill()}${self.fill()}" }
}
struct B<T> { v: T }
impl<T: Make> Fill for B<T> {
    fn fill(&self) -> str {
        let m: T = T::make()
        "${self.v}/${m}"
    }
}
impl Fill for int {
    fn fill(&self) -> str { "i${self}" }
}
fn use_it<X: Fill>(x: X) -> str { x.twice() }
fn to_dyn<X: Fill>(x: X) -> dyn Fill { x }
label start {
    let b = B { v: 1 }
    let xs: list<dyn Fill> = [b, 3, to_dyn(B { v: "a" })]
    let mut out = ""
    for x in xs {
        out = out + x.fill() + " "
        match x {
            n: int => { out = out + "int${n} " }
            _ => {}
        }
    }
    let d: dyn Fill = 5
    @ui::say("${b.fill()} ${use_it(B { v: "q" })} ${out}${d}")
}
"#;
    assert_eq!(said(src), ["1/7 q/sq/s 1/7 i3 int3 a/s 5"]);
}

#[test]
fn self_calls_and_trait_type_parameters_reach_the_function_of_the_type() {
    let src = r#"
trait Make {
    fn make() -> Self
}
impl Make for int {
    fn make() -> int { 1 }
}
impl Make for str {
    fn make() -> str { "s" }
}
trait Named {
    fn name() -> str { "named" }
    fn shout(&self) -> str { Self::name() + "!" }
}
struct B<T> { v: T }
impl<T> Named for B<T> {}
impl Named for int {
    fn name() -> str { "int" }
}
trait Conv<T: Make> {
    fn get(&self) -> T { T::make() }
}
struct W { }
impl Conv<int> for W {}
impl Conv<str> for W {}
struct N<T> { v: T, k: int }
impl<T: Make> Make for N<T> {
    fn make() -> N<T> { N { v: T::make(), k: 0 } }
}
fn deep<T: Make>(n: int) -> str {
    if n == 0 { return "${T::make()}" }
    deep::<N<T>>(n - 1)
}
label start {
    let w = W {}
    let a: int = w.get()
    let b: str = w.get()
    @ui::say("${B { v: 1 }.shout()} ${3.shout()} ${a} ${b} ${deep::<int>(1)}")
}
"#;
    assert_eq!(said(src), ["named! int! 1 s N { v: 1, k: 0 }"]);
}

// @spec: trait.one-line-body impl.one-line-body
#[test]
fn trait_and_impl_bodies_can_be_written_on_one_line() {
    let src = r#"
trait Size { fn size(&self) -> int; fn twice(&self) -> int { self.size() * 2 } }
struct One
struct P { x: int }
impl Size for One { fn size(&self) -> int { 1 } }
impl P { pub fn new(x: int) -> P { P { x } } fn get(&self) -> int { if self.x > 0 { return self.x } 0 } const Z: int = 3; }
impl Size for P { fn size(&self) -> int { self.x }; }
label start {
    let p = P::new(4)
    @ui::say("${One.twice()} ${p.get()} ${P::Z} ${p.twice()}")
}
"#;
    assert_eq!(said(src), ["2 4 3 8"]);
}

// @spec: generic.where-clause
#[test]
fn trait_type_parameters_can_have_constraints_and_where_clauses() {
    let src = r#"
trait Pick<T: Ord> {
    fn bigger(&self, a: T, b: T) -> T { if a > b { a } else { b } }
}
trait Pick2<T> where T: Ord {
    fn smaller(&self, a: T, b: T) -> T { if a < b { a } else { b } }
}
struct H
impl Pick<int> for H {}
impl Pick2<str> for H {}
label start {
    @ui::say("${H.bigger(2, 5)} ${H.smaller("b", "a")}")
}
"#;
    assert_eq!(said(src), ["5 a"]);
    let src = "trait Make {\n    fn make() -> Self\n}\ntrait Fill<T: Make> {\n    fn fill(&self) -> int\n}\nstruct H\nimpl Fill<str> for H {\n    fn fill(&self) -> int { 1 }\n}\n";
    assert!(errors(src).contains(&DiagCode::ConstraintNotMet));
}

// @spec: turbofish.where
#[test]
fn a_type_parameter_can_be_decided_only_by_a_turbofish() {
    let src = r#"
trait Size {
    fn size() -> int
}
struct One
impl Size for One {
    fn size() -> int { 1 }
}
fn total<T: Size>() -> int { T::size() * 10 }
fn wrap<T>(x: T) -> list<T> { [x] }
label start {
    let g = total::<One>
    let w = wrap::<int>
    @ui::say("${total::<One>()} ${g()} ${w(3)}")
}
"#;
    assert_eq!(said(src), ["10 10 [3]"]);
    let src = "fn plain<T>() -> int { 3 }\nfn f() -> int { plain() }\n";
    assert!(errors(src).contains(&DiagCode::CannotInferType));
}

#[test]
fn built_in_generic_types_can_have_an_impl_with_the_impls_type_parameters() {
    let src = r#"
trait Describe {
    fn describe(&self) -> str
}
impl Describe for int {
    fn describe(&self) -> str { "n${self}" }
}
impl<T: Describe> Describe for list<T> {
    fn describe(&self) -> str {
        let parts: list<str> = self.iter().map(|x| x.describe()).collect()
        "[${parts.join(", ")}]"
    }
}
impl<T: Describe> Describe for Option<T> {
    fn describe(&self) -> str {
        match self {
            Some(x) => "some ${x.describe()}",
            None => "none",
        }
    }
}
impl<K: Key, V> Describe for map<K, V> {
    fn describe(&self) -> str { "map ${self.len()}" }
}
impl<T, E> Describe for Result<T, E> {
    fn describe(&self) -> str { "result" }
}
fn show<T: Describe>(x: T) -> str { x.describe() }
label start {
    let o: Option<int> = None
    let m: map<str, int> = map { "a": 1 }
    let r: Result<int, str> = Ok(1)
    let xs = [1, 2]
    let ds: list<dyn Describe> = [xs, Some(3), m, r]
    @ui::say("${show([[1], [2, 3]])} ${o.describe()}")
    for d in ds {
        @ui::say(d.describe())
    }
}
"#;
    assert_eq!(
        said(src),
        [
            "[[n1], [n2, n3]] none",
            "[n1, n2]",
            "some n3",
            "map 1",
            "result"
        ]
    );
    let src = "trait D {\n    fn d(&self) -> int\n}\nimpl D for list<int> {\n    fn d(&self) -> int { 1 }\n}\n";
    assert!(errors(src).contains(&DiagCode::InvalidImplTarget));
    let src = "impl<T> Display for list<T> {\n    fn fmt(&self) -> str { \"\" }\n}\n";
    assert!(errors(src).contains(&DiagCode::OrphanImpl));
}

#[test]
fn a_string_that_starts_after_the_first_line_of_a_statement_keeps_the_end_of_its_line() {
    let src = "label start {\n    let words = [\n        \"a  \nb\",\n        r#\"c \" // d  \ne\"#,  // note\n    ]\n    for w in words {\n        @ui::say(w)\n    }\n}\n";
    assert_eq!(said(src), ["a  \nb", "c \" // d  \ne"]);
}
