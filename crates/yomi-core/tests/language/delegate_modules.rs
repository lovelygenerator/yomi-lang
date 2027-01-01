//! Delegation (`impl Trait for Type by self.field`) between modules: the trait, the field's type and the types they are
//! written with come from the module that wrote them, whatever has the same names elsewhere
//! (`spec/language/03-items/06-traits.md`).

use yomi_core::{CompileOptions, Registry, Source, Value, Vm, VmConfig, Yield, compile};

use crate::util::{args_of, resume, ui_registry};

/// What module `parts` holds.
const PARTS: &str = "\
pub struct Money {
    pub n: int
}
pub struct Total {
    pub n: int
}
pub type Coins = list<Money>
pub trait Priced {
    type Unit
    fn price(&self) -> Money
    fn with(&self, m: Money, more: Coins) -> Option<Money>
    fn unit(&self) -> Self::Unit
    fn free() -> Money
}
pub trait Named {
    fn name(&self) -> str
}
pub struct Rich {
    pub n: int
}
impl Named for Rich {
    fn name(&self) -> str {
        \"rich\"
    }
}
pub fn rich() -> Rich {
    Rich { n: 1 }
}
pub trait Turn<T> {
    fn turn(&self, x: Option<T>) -> int
    fn named<N: Named>(&self, a: N, b: dyn Named) -> str
}
impl Turn<int> for Item {
    fn turn(&self, x: Option<int>) -> int {
        match x {
            Some(x) => self.n + x
            None => 0
        }
    }
    fn named<N: Named>(&self, a: N, b: dyn Named) -> str {
        \"${a.name()} ${b.name()}\"
    }
}
pub struct Case {
    pub item: Item,
    pub more: int,
}
pub struct Item {
    pub n: int
}
impl Priced for Item {
    type Unit = Coins
    fn price(&self) -> Money {
        Money { n: self.n }
    }
    fn with(&self, m: Money, more: Coins) -> Option<Money> {
        Some(Money { n: self.n + m.n + more.len() })
    }
    fn unit(&self) -> Coins {
        [Money { n: self.n }]
    }
    fn free() -> Money {
        Money { n: 0 }
    }
}
impl Iterator for Item {
    type Item = Money
    fn next(&mut self) -> Option<Money> {
        if self.n == 0 {
            None
        } else {
            self.n -= 1
            Some(Money { n: self.n })
        }
    }
}
impl Add for Item {
    type Output = Total
    fn add(self, rhs: Item) -> Total {
        Total { n: self.n + rhs.n }
    }
}
pub struct Pair<A, B> {
    pub a: A,
    pub b: B,
}
impl<A, B> Iterator for Pair<A, B> {
    type Item = (B, Money)
    fn next(&mut self) -> Option<(B, Money)> {
        None
    }
}
";

/// A module with the names of `parts` for other things.
const OTHER: &str = "\
pub struct Money {
    pub other: str
}
pub struct Total {
    pub other: str
}
pub type Coins = str
pub trait Priced {
    type Unit
    fn other(&self) -> Self::Unit
}
pub struct Item {
    pub other: str
}
pub trait Named {
    fn other(&self) -> str
}
pub trait Turn<T> {
    fn turn(&self) -> T
}
impl Turn<int> for Item {
    fn turn(&self) -> int {
        0
    }
}
pub struct Case {
    pub item: str,
}
impl Priced for Item {
    type Unit = str
    fn other(&self) -> str {
        self.other
    }
}
impl Iterator for Item {
    type Item = str
    fn next(&mut self) -> Option<str> {
        None
    }
}
impl Add for Item {
    type Output = str
    fn add(self, rhs: Item) -> str {
        self.other + rhs.other
    }
}
pub struct Pair<A, B> {
    pub a: A,
    pub b: B,
}
impl<A, B> Iterator for Pair<A, B> {
    type Item = A
    fn next(&mut self) -> Option<A> {
        None
    }
}
pub struct Wrap {
    pub other: Item
}
";

/// The module that delegates, with `@` before each name of `parts`.
const WRAP: &str = "\
pub struct Wrap {
    pub item: @Item
}
impl @Priced for Wrap by self.item {}
impl Iterator for Wrap by self.item {}
impl Add for Wrap by self.item {}
struct Two {
    pair: @Pair<str, int>
}
impl Iterator for Two by self.pair {}
struct Outer {
    wrap: Wrap
}
impl Iterator for Outer by self.wrap {}
struct Holder<A> {
    item: A
}
impl<B: @Turn<int>> @Turn<int> for Holder<B> by self.item {}
trait Local {
    fn twice(&self) -> Self
}
impl Local for @Item {
    fn twice(&self) -> @Item {
        @Item { n: self.n * 2 }
    }
}
impl Local for @Case by self.item {}
fn local() -> int {
    @Case { item: @Item { n: 3 }, more: 1 }.twice().item.n
}
fn sum(o: Outer) -> int {
    let mut o = o
    let mut n = 0
    while let Some(m) = o.next() {
        n += m.n
    }
    n
}
pub fn value() -> str {
    let w = Wrap { item: @Item { n: 4 } }
    let mut two = Two { pair: @Pair { a: \"\", b: 0 } }
    let last: int = match two.next() {
        Some((b, m)) => b + m.n
        None => 9
    }
    let with = match w.with(w.price(), w.unit()) {
        Some(m) => m
        None => return \"none\"
    }
    let h = Holder { item: @Item { n: 5 } }
    let r = @rich()
    \"${w.price().n} ${with.n} ${w.unit()[0].n} ${Wrap::free().n} ${sum(Outer { wrap: w })} ${(w + w).n} ${last} ${h.turn(Some(2))} ${h.named(r, r)} ${local()}\"
}
";

fn outcome(modules: &[(&str, &str)], reg: &Registry) -> String {
    let sources: Vec<Source<'_>> = modules.iter().map(|(n, s)| Source::core(*n, s)).collect();
    match compile(&sources, reg, &CompileOptions::default()) {
        Ok((program, warnings)) => {
            if let Some(w) = warnings.first() {
                return format!("{w:?}");
            }
            let cfg = VmConfig::default().start("main::start");
            let mut vm = Vm::new(&program, reg, cfg).unwrap();
            match vm.run().unwrap() {
                y @ Yield::Stop { .. } => {
                    resume(&mut vm);
                    args_of(&y).iter().map(Value::to_text).collect()
                }
                _ => "<end>".to_string(),
            }
        }
        Err(d) => {
            let all: Vec<String> = d
                .iter()
                .map(|d| format!("{d:?}").chars().take(230).collect())
                .collect();
            all.join("\n")
        }
    }
}

// @spec: trait.delegate.type-scope trait.delegate.assoc-type trait.delegate.eq-ord trait.delegate.field-implements
#[test]
fn delegation_uses_the_types_of_the_module_that_wrote_them() {
    let reg = ui_registry(&[], |_| {});
    let mut failures = Vec::new();
    for parts in ["parts", "a::parts", "b::parts"] {
        let items = format!("pub use {parts}::{{Case, Item, Pair, Priced, Turn, rich}}\n");
        let facade = format!("pub use {parts}\n{items}");
        let own = "struct Money {\n    mine: bool\n}\ntype Coins = bool\ntype Total = bool\n";
        for (uses, prefix) in [
            (format!("use {parts}"), "parts::"),
            (format!("use {parts} as p"), "p::"),
            (format!("use crate::{parts}"), "parts::"),
            (
                format!("use {parts}::{{Case, Item, Pair, Priced, Turn, rich}}"),
                "",
            ),
            (
                format!("use crate::{parts}::{{Case, Item, Pair, Priced, Turn, rich}}"),
                "",
            ),
            (format!("use {parts}::*"), ""),
            (format!("use crate::{parts}::*"), ""),
            ("use facade".to_string(), "facade::"),
            ("use facade".to_string(), "facade::parts::"),
            ("use facade::parts".to_string(), "parts::"),
            (
                "use facade::{Case, Item, Pair, Priced, Turn, rich}".to_string(),
                "",
            ),
            ("use crate::items::*".to_string(), ""),
        ] {
            for own in ["", own] {
                let wrap = format!("{uses}\n\n{own}{}", WRAP.replace('@', prefix));
                let start = "label start {\n@ui::say(wrap::value())\nend\n}\n";
                let main = format!("use wrap\n\n{start}");
                let mut modules = vec![
                    ("main", main.as_str()),
                    ("wrap", &wrap),
                    (parts, PARTS),
                    ("facade", &facade),
                    ("items", &items),
                ];
                let alone = outcome(&modules, &reg);
                modules.insert(0, ("a::other", OTHER));
                let first = outcome(&modules, &reg);
                modules.remove(0);
                modules.push(("z::other", OTHER));
                let last = outcome(&modules, &reg);
                for (what, got) in [
                    ("alone", alone),
                    ("other first", first),
                    ("other last", last),
                ] {
                    if got != "4 9 4 0 6 8 9 7 rich rich 6" {
                        let own = if own.is_empty() { "" } else { ", own names" };
                        failures.push(format!("{uses} ({prefix}{own}), {what}:\n{got}\n"));
                    }
                }
            }
        }
    }
    let n = failures.len();
    assert!(failures.is_empty(), "{n} failures\n{}", failures.concat());
}
