//! `&mut place` at the head of `for`, `if let`, `while let` and `match`: the names are the parts of the place.

use super::*;

fn run_script(src: &str) -> Vec<String> {
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    run_all(&mut vm)
}

/// Runs `body` in a `fn` of a program with `types`, and gives what it returns as text.
fn eval(types: &str, body: &str) -> String {
    let src = format!("{types}\nfn f() -> str {{\n{body}\n}}\nlabel start {{\n  ${{f()}}\n}}\n");
    run_script(&src).remove(0)
}

fn codes(body: &str) -> Vec<&'static str> {
    let mut codes = warning_codes(&format!(
        "struct P {{ hp: int, in_it: Option<int> }}\nlabel start {{\n  let mut xs = [P {{ hp: 1, in_it: Some(1) }}]\n  let mut o = Some(1)\n{body}\n  ${{xs}} ${{o}}\n}}\n"
    ));
    codes.retain(|c| *c != "unused_mut");
    codes
}

// @spec: mut-bind.places
#[test]
fn nested_heads_reach_the_outermost_place() {
    let types = "enum Item { Pair(int, int), Bag { xs: list<Option<int>> } }";
    let body = "  let mut all = map { \"a\": [Item::Pair(1, 2)], \"b\": [Item::Bag { xs: [Some(1), None, Some(3)] }] }\n  for (_, items) in &mut all {\n    for i, item in &mut items {\n      match &mut item {\n        Item::Pair(a, _) => { a += 10 + i }\n        Item::Bag { xs } => {\n          for x in &mut xs {\n            if let Some(n) = &mut x { n *= 2 } else { x = Some(0) }\n          }\n          xs.push(Some(9))\n        }\n      }\n    }\n  }\n  return \"${all}\"";
    assert_eq!(
        eval(types, body),
        "map { a: [Item::Pair(11, 2)], b: [Item::Bag { xs: [Some(2), Some(0), Some(6), Some(9)] }] }"
    );
}

#[test]
fn indices_of_the_head_are_evaluated_once() {
    let body = "  let mut xs = [[1], [2], [3]]\n  let mut i = 0\n  for x in &mut xs[i + 1] {\n    i = 2\n    x += 40\n  }\n  if let [a] = &mut xs[i] {\n    i = 0\n    a += 60\n  }\n  return \"${xs} ${i}\"";
    assert_eq!(eval("", body), "[[1], [42], [63]] 0");
}

// @spec: mut-bind.no-escape
#[test]
fn names_can_be_kept_as_copies() {
    let body = "  let mut xs = [1, 2]\n  let mut seen: list<int> = []\n  for x in &mut xs {\n    let before = x\n    let get = || x\n    x += 10\n    seen.push(before + get())\n  }\n  return \"${xs} ${seen}\"";
    assert_eq!(eval("", body), "[11, 12] [2, 4]");
}

// @spec: pattern.mut-match
#[test]
fn patterns_with_alternatives_whole_names_and_guards() {
    let types = "enum S { A(int), B(int), C((int, int)) }";
    let body = "  let mut xs = [S::A(1), S::B(2), S::C((3, 4)), S::A(50)]\n  for s in &mut xs {\n    match &mut s {\n      S::A(n) | S::B(n) if n < 9 => { n += 100 }\n      S::C(p @ (a, _)) => {\n        p.1 += 1\n        a += 1\n      }\n      other @ _ => { other = S::B(0) }\n    }\n  }\n  return \"${xs}\"";
    assert_eq!(
        eval(types, body),
        "[S::A(101), S::B(102), S::C((4, 5)), S::B(0)]"
    );
}

#[test]
fn loops_leave_the_changes_made_so_far() {
    let body = "  let mut xs = [1, 2, 3, 4]\n  'out: for x in &mut xs {\n    while x < 10 {\n      if x == 7 { break 'out }\n      x += 2\n    }\n  }\n  return \"${xs}\"";
    assert_eq!(eval("", body), "[7, 2, 3, 4]");
    let early = "  let mut xs = [1, 2]\n  for x in &mut xs {\n    x += 1\n    if x == 2 { return \"${xs}\" }\n  }\n  return \"\"";
    assert_eq!(eval("", early), "[2, 2]");
}

#[test]
fn compiled_programs_keep_the_places() {
    let reg = registry();
    let src = "save var o: Option<list<int>> = Some([1])\nlabel start {\n  if let Some(xs) = &mut o { xs.push(2) }\n  ${o}\n}\n";
    let bytes = compile_ok(src).to_bytes(&reg).unwrap();
    let prog = Program::from_bytes(&bytes, &reg).unwrap();
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(run_all(&mut vm), ["Some([1, 2])", "<end>"]);
}

#[test]
fn clashing_writes_are_found_along_the_ways_the_body_goes() {
    let clash = ["mut_ref_conflict"];
    let none: [&str; 0] = [];
    let head = |b: &str| codes(&format!("  if let Some(n) = &mut o {{\n{b}\n  }}"));
    assert_eq!(head("    o = None\n    n += 1"), clash);
    assert_eq!(head("    n += 1\n    o = None"), none);
    assert_eq!(head("    if n > 1 { o = None } else { n += 1 }"), none);
    assert_eq!(
        head("    if n > 1 {\n      o = None\n      return\n    }\n    n += 1"),
        none
    );
    assert_eq!(
        head("    while n < 5 {\n      n += 1\n      if n == 3 { o = None }\n    }"),
        clash
    );
    assert_eq!(
        codes("  while let Some(n) = &mut o {\n    n += 1\n    if n > 5 { o = None }\n  }"),
        none
    );
    assert_eq!(codes("  for x in &mut xs {\n    xs.clear()\n  }"), clash);
    assert_eq!(
        codes("  for x in &mut xs {\n    x.hp += xs.len()\n  }"),
        none
    );
    // Another part of the same value, and the same part under another name
    assert_eq!(
        codes("  if let Some(n) = &mut xs[0].in_it {\n    xs[0].hp = 1\n    n += 1\n  }"),
        none
    );
    assert_eq!(
        codes("  if let Some(n) = &mut xs[0].in_it {\n    xs[0].in_it = None\n    n += 1\n  }"),
        clash
    );
    assert_eq!(
        codes(
            "  for x in &mut xs {\n    if let Some(n) = &mut x.in_it {\n      x.in_it = None\n      n += 1\n    }\n  }"
        ),
        clash
    );
}

#[test]
fn changes_to_copies_that_nothing_reads_are_warned() {
    let lost = ["lost_update"];
    let none: [&str; 0] = [];
    assert_eq!(codes("  for mut x in xs { x.hp -= 1 }"), lost);
    assert_eq!(codes("  if let Some(mut n) = o { n += 1 }"), lost);
    assert_eq!(codes("  let mut x = xs[0]\n  x.hp -= 1"), lost);
    assert_eq!(codes("  let mut x = xs[0]\n  x.hp -= 1\n  xs[0] = x"), none);
    assert_eq!(
        codes("  for mut x in xs {\n    x.hp -= 1\n    ${x.hp}\n  }"),
        none
    );
    // Read in the next round
    assert_eq!(
        codes("  let mut x = xs[0].hp\n  while x > 0 { x -= 1 }"),
        none
    );
    assert_eq!(
        codes("  let mut x = xs[0].hp\n  for i in 0..3 { x -= 1 }"),
        lost
    );
    // The value taken out is used
    assert_eq!(
        codes(
            "  let mut ys = [[1]]\n  let mut y = ys[0]\n  let last = y.pop()\n  ys.clear()\n  ${last}"
        ),
        none
    );
}

// @spec: mut-bind.no-stop
#[test]
fn bodies_cannot_stop_but_can_leave() {
    let stop = ["stop_in_mut_head"];
    let none: [&str; 0] = [];
    assert_eq!(codes("  for x in &mut xs {\n    本文\n  }"), stop);
    assert_eq!(
        codes("  if let Some(n) = &mut o {\n    @ui::say(\"${n}\")\n  }"),
        stop
    );
    assert_eq!(
        codes("  if let Some(n) = &mut o {\n    n += 1\n  } else {\n    本文\n  }"),
        none
    );
    assert_eq!(
        codes("  if let Some(n) = &mut o {\n    n += 1\n    end\n  }"),
        none
    );
}

#[test]
fn trait_fns_reached_by_a_type_parameter_rewrite_the_place() {
    let types = "trait Draw { fn draw(from: &mut list<int>) -> Self }\nimpl Draw for int {\n  fn draw(from: &mut list<int>) -> int { return from.pop().unwrap_or(0) }\n}\nstruct Two<T> { a: T, b: T }\nimpl<T: Draw> Draw for Two<T> {\n  fn draw(from: &mut list<int>) -> Two<T> { return Two { a: T::draw(&mut from), b: T::draw(&mut from) } }\n}\nfn take<T: Draw>(from: &mut list<int>) -> T { return T::draw(&mut from) }";
    let body = "  let mut xs = [1, 2, 3, 4]\n  let a: int = take(&mut xs)\n  let b: Two<int> = take(&mut xs)\n  return \"${a} ${b} ${xs}\"";
    assert_eq!(eval(types, body), "4 Two { a: 3, b: 2 } [1]");
}

// @spec: method-call.statement
#[test]
fn methods_named_like_built_in_ones_are_called_as_statements() {
    let types = "struct Deck { cards: list<int>, moves: int }\nimpl Deck {\n  fn push(&mut self, n: int) {\n    self.cards.push(n)\n    self.moves += 1\n  }\n  fn shuffle(&mut self) { self.moves += 10 }\n}\nstruct Table { deck: Deck }";
    let body = "  let mut t = Table { deck: Deck { cards: [], moves: 0 } }\n  t.deck.push(5)\n  t.deck.shuffle()\n  return \"${t.deck}\"";
    assert_eq!(eval(types, body), "Deck { cards: [5], moves: 11 }");
}

#[test]
fn dyn_values_with_a_table_are_rewritten_in_place() {
    let types = "trait Mk { fn mk() -> int }\nimpl Mk for int {\n  fn mk() -> int { return 1 }\n}\ntrait Step {\n  fn bump(&mut self, by: int) -> int\n  fn twice(&mut self) { self.bump(2) }\n}\nstruct W<T> { x: T, log: list<int> }\nimpl<T: Mk> Step for W<T> {\n  fn bump(&mut self, by: int) -> int {\n    self.log.push(by + T::mk())\n    return self.log.len()\n  }\n}\nstruct P { n: int }\nimpl Step for P {\n  fn bump(&mut self, by: int) -> int {\n    self.n += by\n    return self.n\n  }\n}\nstruct Room { all: list<dyn Step>, by_name: map<str, dyn Step> }\nfn next(i: &mut int) -> int {\n  i += 1\n  return i - 1\n}\nfn poke(d: &mut dyn Step) -> int { return d.bump(100) }";
    let body = "  let mut d: dyn Step = W { x: 5, log: [] }\n  let a = d.bump(7)\n  d.twice()\n  let mut r = Room { all: [d, P { n: 1 }], by_name: map { \"p\": P { n: 2 } } }\n  let mut i = 0\n  let b = r.all[next(&mut i)].bump(10)\n  let c = r.all[next(&mut i)].bump(10)\n  @r.by_name[\"p\"].bump(20)\n  for x in &mut r.all {\n    @x.bump(30)\n  }\n  let e = poke(&mut r.all[1])\n  return \"${a} ${b} ${c} ${e} ${i} ${d} ${r}\"";
    assert_eq!(
        eval(types, body),
        "1 3 11 141 2 W { x: 5, log: [8, 3] } Room { all: [W { x: 5, log: [8, 3, 11, 31] }, P { n: 141 }], by_name: map { p: P { n: 22 } } }"
    );
}
