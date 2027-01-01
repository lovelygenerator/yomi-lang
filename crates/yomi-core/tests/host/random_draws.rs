//! The places where a `fn` may draw from the random generators of the VM (`Program::random_draws`,
//! `spec/host/01-execution/` 1.4b).

use yomi_core::{CompileOptions, Ctx, Package, PackageReg, Program, Registry, Rngs, Source};

struct Dice;

impl Package for Dice {
    const NAME: &'static str = "dice";
    const DEPENDS: &'static [&'static str] = &[];
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<Self>) {
        reg.query_random(
            "dice::roll",
            |_: &Ctx<Dice>, rngs: &mut Rngs, sides: i64| rngs.main().range_inclusive(1, sides),
        );
        reg.query("dice::sides", |_: &Ctx<Dice>| 6_i64);
        reg.source(
            "use dice\n\npub fn twice(sides: int) -> int {\n    return dice::roll(sides) + dice::roll(sides)\n}\n\npub fn most() -> int {\n    return dice::sides() * 2\n}\n",
        );
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.package::<Dice>().unwrap();
    r
}

fn draws(p: &Program, reg: &Registry, name: &str) -> Vec<String> {
    let f = p.fn_entry(name).expect("fn がある");
    p.random_draws(&f, reg)
        .into_iter()
        .map(|d| format!("{} {}::{}:{}", d.name, d.module, d.unit, d.line))
        .collect()
}

const SRC: &str = r#"use dice

struct Card { cost: int, play: fn(int) -> int }

struct Deck { cards: list<int> }

trait Act {
    fn act(self) -> int
}

struct Wait { n: int }

struct Gamble { n: int }

impl Act for Wait {
    fn act(self) -> int { return self.n }
}

impl Act for Gamble {
    fn act(self) -> int { return random(1, self.n) }
}

impl Deck {
    fn mix(self) -> list<int> {
        let mut xs = self.cards
        xs.shuffle()
        return xs
    }
}

struct Odd { n: int }

impl Display for Odd {
    fn fmt(self) -> str { return "${random(0, 1)}" }
}

const PLAYS: list<fn(int) -> int> = [safe, risky]

fn safe(n: int) -> int { return n + dice::sides() + dice::most() }

fn risky(n: int) -> int {
    if n > 1000 {
        return random(1, n)
    }
    return n
}

fn deep(n: int) -> int { return risky(n) }

fn float() -> float { return random_float() }

fn pick(xs: list<int>) -> Option<int> { return xs.choose() }

fn mixed(d: Deck) -> int { return d.mix().len() }

fn package(n: int) -> int {
    let a = dice::roll(n)
    return a + dice::twice(n)
}

fn mapped(xs: list<int>) -> list<bool> {
    return xs.map { x => x > random(0, 1) }
}

fn plain_map(xs: list<int>) -> list<int> {
    return xs.map { x => x + 1 }
}

fn played(c: Card) -> int { return (c.play)(c.cost) }

fn other(f: fn(str) -> int) -> int { return f("a") }

fn from_table(i: int) -> int { return (PLAYS[i])(3) }

fn acted(a: dyn Act) -> int { return a.act() }

fn shown(o: Odd) -> str { return "${o}" }

struct Coin { left: int }

impl Iterator for Coin {
    type Item = int
    fn next(&mut self) -> Option<int> {
        if self.left == 0 { return None }
        self.left -= 1
        return Some(random(5, 6))
    }
}

fn tossed(n: int) -> int {
    let mut t = 0
    for v in (Coin { left: n }) { t += v }
    return t
}

fn tossed_lazily(n: int) -> list<int> { return (Coin { left: n }).filter { v => v > 5 }.collect() }

save var chosen: fn(int) -> int = safe

fn from_variable(n: int) -> int { return chosen(n) }

fn generic<T: Act>(a: T) -> int { return a.act() }

fn through_generic(n: int) -> int { return generic(Gamble { n: n }) }

fn same(a: Odd, b: Odd) -> bool { return a.n == b.n }

fn sum(n: int) -> int {
    let mut t = 0
    for i in 0..n {
        t += i * 2 % 7
    }
    return t
}
"#;

// @spec: random-draws.reach random-draws.values random-draws.what random-draws.package-line random-draws.order random-draws.registry
#[test]
fn draws_are_found_through_everything_a_fn_calls() {
    let reg = registry();
    let (p, _) = yomi_core::compile(
        &[Source::core("rules", SRC)],
        &reg,
        &CompileOptions::default(),
    )
    .expect("コンパイルできる");
    let line = |text: &str| 1 + SRC.lines().position(|l| l.contains(text)).unwrap();
    let risky = format!("random rules::risky:{}", line("return random(1, n)"));
    let coin = format!("random rules::Coin.Iterator.next:{}", line("random(5, 6)"));
    let gamble = format!("random rules::Gamble.Act.act:{}", line("random(1, self.n)"));
    for name in ["safe", "plain_map", "other", "same", "sum"] {
        assert_eq!(draws(&p, &reg, name), Vec::<String>::new(), "{name}");
    }
    for (name, expected) in [
        ("risky", vec![risky.clone()]),
        ("deep", vec![risky.clone()]),
        (
            "float",
            vec![format!("random_float rules::float:{}", line("fn float"))],
        ),
        (
            "pick",
            vec![format!("choose rules::pick:{}", line("fn pick"))],
        ),
        (
            "mixed",
            vec![format!("shuffle rules::Deck.mix:{}", line("xs.shuffle()"))],
        ),
        (
            "package",
            vec![
                format!("dice::roll rules::package:{}", line("let a = dice")),
                format!("dice::roll rules::package:{}", line("return a + dice")),
            ],
        ),
        (
            "mapped",
            vec![format!("random rules::mapped:{}", line("x > random(0, 1)"))],
        ),
        ("played", vec![risky.clone()]),
        ("from_table", vec![risky.clone()]),
        (
            "acted",
            vec![format!(
                "random rules::Gamble.Act.act:{}",
                line("random(1, self.n)")
            )],
        ),
        (
            "shown",
            vec![format!("random rules::Odd.Display.fmt:{}", line("fn fmt"))],
        ),
        ("tossed", vec![coin.clone()]),
        ("tossed_lazily", vec![coin]),
        ("from_variable", vec![risky.clone()]),
        ("through_generic", vec![gamble]),
    ] {
        assert_eq!(draws(&p, &reg, name), expected, "{name}");
    }
    // A command that the registry does not have may be a random query
    let sides = draws(&p, &Registry::new(), "safe");
    assert_eq!(sides.len(), 1);
    assert!(
        sides[0].starts_with("dice::sides rules::safe:"),
        "{sides:?}"
    );
    // A program read from bytes gives the same
    let bytes = p.to_bytes(&reg).unwrap();
    let q = Program::from_bytes(&bytes, &reg).unwrap();
    assert_eq!(draws(&q, &reg, "deep"), [risky]);
}
