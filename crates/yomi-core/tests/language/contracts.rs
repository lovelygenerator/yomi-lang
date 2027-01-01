//! Tests of the contract attributes `#[requires]`, `#[ensures]` and `#![invariant]`: checks at entry and exit, `old`,
//! trait conditions, invariants at stops and at the end, the purity diagnostics, skipping and save/load.

use crate::util::{self, *};
use yomi_core::Program;
use yomi_core::*;

fn registry() -> Registry {
    ui_registry(&[], |_| {})
}

fn compile_ok(src: &str) -> Program {
    util::compile_ok(src, &registry())
}

fn breach(src: &str, cfg: VmConfig) -> (VmErrorKind, Vec<String>) {
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
    let mut texts = Vec::new();
    loop {
        match vm.run() {
            Ok(Yield::End) => panic!("no breach: {texts:?}"),
            Ok(y) => {
                texts.push(text_of(&y));
                resume(&mut vm);
            }
            Err(e) => return (e.kind, texts),
        }
    }
}

fn info(kind: &VmErrorKind) -> &ContractBreach {
    match kind {
        VmErrorKind::RequiresFailed(b)
        | VmErrorKind::EnsuresFailed(b)
        | VmErrorKind::InvariantFailed(b) => b,
        k => panic!("not a breach: {k:?}"),
    }
}

const PRICE: &str = "#[requires(price > 0)]\nfn buy(price: int) -> int {\n  price * 2\n}\n\nlabel start {\n  ${buy(3)}\n  ${buy(-1)}\n}\n";

// @spec: contract.when.requires contract.failure contract.failure.values contract.failure.name contract.failure.condition
#[test]
fn requires_failure_names_the_values() {
    let (kind, texts) = breach(PRICE, VmConfig::default());
    assert_eq!(texts, ["6"]);
    assert_eq!(kind.code(), "requires_failed");
    let b = info(&kind);
    assert_eq!(b.name, "main::buy");
    assert_eq!(b.condition, "price > 0");
    assert_eq!(b.line, 1);
    assert_eq!(b.values, [("price".to_string(), "-1".to_string())]);
}

// @spec: contract.when.config
#[test]
fn a_program_says_whether_its_scripts_have_contracts() {
    assert!(compile_ok(PRICE).has_contracts());
    let label = "#[requires(n > 0)]\nlabel start(n: int = 1) {\n  ${n}\n}\n";
    assert!(compile_ok(label).has_contracts());
    let none = "fn buy(price: int) -> int {\n  price * 2\n}\n\nlabel start {\n  ${buy(3)}\n}\n";
    assert!(!compile_ok(none).has_contracts());
}

// @spec: contract.when.config vm-config.contracts
#[test]
fn skipped_contracts_are_not_checked() {
    let cfg = {
        let mut cfg = VmConfig::default();
        cfg.contracts = ContractCheck::Skip;
        cfg
    };
    assert_eq!(
        texts_with(PRICE, &registry(), cfg, 10),
        ["6", "-2", "<end>"]
    );
}

// @spec: contract.when.ensures contract.old
#[test]
fn ensures_sees_the_return_value_and_old() {
    let src = "#[ensures(|r| r == old(n) * 2)]\nfn twice(n: int) -> int {\n  if n > 5 {\n    return n * 2 - 1\n  }\n  n * 2\n}\n\nlabel start {\n  ${twice(2)}\n  ${twice(9)}\n}\n";
    let (kind, texts) = breach(src, VmConfig::default());
    assert_eq!(texts, ["4"]);
    assert_eq!(kind.code(), "ensures_failed");
    let b = info(&kind);
    assert_eq!(b.condition, "r == old(n) * 2");
    let names: Vec<&str> = b.values.iter().map(|(n, _)| n.as_str()).collect();
    assert!(names == ["return", "old#1"], "{names:?}");
}

// @spec: contract.failure.values
#[test]
fn a_failed_ensures_gives_the_old_values_of_its_own_condition() {
    let src = "#[ensures(|r| r >= old(a))]\n#[ensures(|r| r < old(b))]\nfn sum(a: int, b: int) -> int {\n  a + b\n}\n\nlabel start {\n  ${sum(1, 2)}\n}\n";
    let (kind, _) = breach(src, VmConfig::default());
    let b = info(&kind);
    assert_eq!(b.condition, "r < old(b)");
    let values: Vec<String> = b.values.iter().map(|(n, v)| format!("{n}={v}")).collect();
    assert_eq!(values, ["return=3", "old#2=2"]);
}

// @spec: contract.old
#[test]
fn each_ensures_is_checked_with_the_old_values_it_names() {
    // Each condition holds only for its own values, in this order: 1, 20, 300
    let src = "#[ensures(|r| r == old(a) + 320)]\n#[ensures(|r| r == old(b) * 15 + old(c) / 300 + 20)]\n#[ensures(|r| r - old(c) == 21)]\nfn sum(a: int, b: int, c: int) -> int {\n  a + b + c\n}\n\nlabel start {\n  ${sum(1, 20, 300)}\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "321");
}

// @spec: contract.trait.applies-to-impls
#[test]
fn trait_conditions_hold_for_every_impl() {
    let src = "trait Shape {\n  #[requires(k > 0)]\n  fn scale(self, k: int) -> int\n}\n\nstruct Sq {\n  side: int,\n}\n\nimpl Shape for Sq {\n  fn scale(self, factor: int) -> int {\n    self.side * factor\n  }\n}\n\nlabel start {\n  let s = Sq { side: 2 }\n  ${s.scale(3)}\n  ${s.scale(0)}\n}\n";
    let (kind, texts) = breach(src, VmConfig::default());
    assert_eq!(texts, ["6"]);
    assert_eq!(kind.code(), "requires_failed");
    let names: Vec<&str> = info(&kind).values.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["self", "k"]);
}

// @spec: contract.when.invariant
#[test]
fn invariant_is_checked_at_stops_and_end() {
    let at_stop = "#![invariant(gold >= 0)]\n\nsave var gold: int = 5\n\nlabel start {\n  gold -= 3\n  a\n  gold -= 3\n  b\n}\n";
    let (kind, texts) = breach(at_stop, VmConfig::default());
    assert_eq!(texts, ["a"]);
    assert_eq!(kind.code(), "invariant_failed");
    assert_eq!(info(&kind).values, [("gold".to_string(), "-1".to_string())]);

    let at_end = "#![invariant(gold >= 0)]\n\nsave var gold: int = 5\n\nlabel start {\n  a\n  gold = -1\n  end\n}\n";
    let (kind, texts) = breach(at_end, VmConfig::default());
    assert_eq!(texts, ["a"]);
    assert_eq!(kind.code(), "invariant_failed");
}

#[test]
fn label_ensures_is_checked_on_return() {
    let src = "save var hp: int = 10\n\n#[ensures(|r| hp <= old(hp))]\nlabel hurt {\n  hp += 1\n}\n\nlabel start {\n  call hurt()\n  done\n}\n";
    let (kind, _) = breach(src, VmConfig::default());
    assert_eq!(kind.code(), "ensures_failed");
}

// @spec: contract.pure.write contract.bool contract.old
#[test]
fn conditions_must_be_pure() {
    let reg = registry();
    let codes = |src: &str| util::error_codes(src, &reg);
    assert_eq!(
        codes(
            "#[requires(random(1, 6) > 0)]\nfn f() -> int {\n  1\n}\n\nlabel start {\n  let _ = f()\n}\n"
        ),
        ["contract_side_effect"]
    );
    assert_eq!(
        codes(
            "#[requires(old(k) > 0)]\nfn f(k: int) -> int {\n  k\n}\n\nlabel start {\n  let _ = f(1)\n}\n"
        ),
        ["old_outside_ensures"]
    );
    for body in [
        "old(k)",
        "let n = old(k) + 1\n  n",
        "if old(k) > 0 { 1 } else { 2 }",
    ] {
        let src = format!("#[ensures(|r| r > old(k))]\nfn f(k: int) -> int {{\n  {body}\n}}\n");
        assert_eq!(codes(&src), ["old_outside_ensures"], "{body}");
        // A `fn` of the script with that name
        let own = format!("{src}fn old(n: int) -> int {{\n  n\n}}\n");
        assert_eq!(codes(&own), [""; 0], "{body}");
    }
    assert_eq!(
        codes(
            "#[requires(k)]\nfn f(k: int) -> int {\n  k\n}\n\nlabel start {\n  let _ = f(1)\n}\n"
        ),
        ["condition_not_bool"]
    );
}

// @spec: contract.save.old-values
#[test]
fn old_values_survive_save_and_load() {
    let src = "save var gold: int = 10\n\n#[ensures(|r| gold >= old(gold))]\nlabel shop {\n  gold += 1\n  inside\n  gold -= 5\n}\n\nlabel start {\n  call shop()\n  after\n}\n";
    let reg = registry();
    let prog = compile_ok(src);
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "inside");
    let save = vm.save().unwrap();
    let (mut back, _) = Vm::load(&prog, &reg, VmConfig::default(), &save).unwrap();
    resume(&mut back);
    let e = back.run().unwrap_err();
    assert_eq!(e.kind.code(), "ensures_failed");
}

const SHAPES: &str = "#![invariant(gold >= LOW)]\n\nconst LOW: int = 0\n\nsave var gold: int = 5\n\nfn cap() -> int {\n  100\n}\n\nstruct Sq {\n  side: int,\n}\n\nimpl Sq {\n  #[requires(k > 0 && self.side > 0 && gold < cap())]\n  #[ensures(|r| r.side == old(self.side) + k)]\n  fn scale(&self, k: int) -> Sq {\n    Sq { side: self.side * k }\n  }\n}\n\ntrait Shape {\n  #[requires(factor > 0)]\n  fn grow(&self, factor: int) -> int\n\n  #[ensures(|r| r >= 0)]\n  fn area(&self) -> int {\n    1\n  }\n}\n\nimpl Shape for Sq {\n  fn grow(&self, by: int) -> int {\n    self.side * by\n  }\n}\n\n#[requires(n > 0)]\nlabel pay(n: int) {\n  gold -= n\n}\n\n#[requires(10 / n > 0)]\nfn div(n: int) -> int {\n  n\n}\n\n";

// @spec: contract.where contract.readable-names contract.failure.name contract.failure.condition contract.failure.position
#[test]
fn conditions_go_on_fns_labels_and_methods_and_a_failure_names_its_item() {
    let run = |body: &str| {
        breach(
            &format!("{SHAPES}label start {{\n{body}}}\n"),
            VmConfig::default(),
        )
    };
    // Twice the side is not the side and `k`: the condition is told without its `|r|`
    let (kind, texts) =
        run("  ${Sq { side: 2 }.scale(2).side}\n  ${Sq { side: 2 }.scale(3).side}\n");
    assert_eq!(texts, ["4"]);
    assert_eq!(kind.code(), "ensures_failed");
    let b = info(&kind);
    assert_eq!(b.name, "main::Sq::scale");
    assert_eq!(b.condition, "r.side == old(self.side) + k");
    assert_eq!((b.line, b.col), (17, 3));
    let (kind, _) = run("  ${Sq { side: 2 }.scale(0).side}\n");
    assert_eq!(
        info(&kind).condition,
        "k > 0 && self.side > 0 && gold < cap()"
    );
    let (kind, _) = run("  call pay(0)\n");
    assert_eq!(kind.code(), "requires_failed");
    assert_eq!(info(&kind).name, "main::pay");
    let (kind, texts) = run("  call pay(7)\n  ここまで\n");
    assert_eq!(texts, [] as [&str; 0]);
    assert_eq!(kind.code(), "invariant_failed");
    assert_eq!(info(&kind).name, "main");
    assert_eq!((info(&kind).line, info(&kind).col), (1, 1));
}

// @spec: contract.trait.impl-cannot-change contract.eval-error
#[test]
fn a_trait_condition_reads_the_names_of_the_trait_and_an_error_in_a_condition_stays_an_error() {
    let run = |body: &str| {
        breach(
            &format!("{SHAPES}label start {{\n{body}}}\n"),
            VmConfig::default(),
        )
    };
    let (kind, _) = run("  ${Sq { side: 2 }.grow(0)}\n");
    assert_eq!(kind.code(), "requires_failed");
    let values = &info(&kind).values;
    assert!(
        values.contains(&("factor".to_string(), "0".to_string())),
        "{values:?}"
    );
    let (kind, _) = run("  ${div(0)}\n");
    assert_eq!(kind.code(), "division_by_zero");
}

// @spec: contract.not-on-others contract.not-on-trait-impl
#[test]
fn conditions_do_not_go_on_other_declarations() {
    let reg = registry();
    for decl in [
        "#[requires(true)]\nconst LOW: int = 0\n",
        "#[requires(true)]\nsave var gold: int = 5\n",
        "#[ensures(|r| true)]\nstruct Sq {\n  side: int,\n}\n",
        "struct Sq {\n  side: int,\n}\n\ntrait Shape {\n  fn grow(&self, factor: int) -> int\n}\n\nimpl Shape for Sq {\n  #[requires(factor > 0)]\n  fn grow(&self, factor: int) -> int {\n    self.side * factor\n  }\n}\n",
    ] {
        let src = format!("{decl}\nlabel start {{\n  end\n}}\n");
        assert_eq!(
            util::error_codes(&src, &reg),
            ["misplaced_attribute"],
            "{decl}"
        );
    }
}

// @spec: contract.pure.block-lambda
#[test]
fn a_lambda_is_allowed_only_as_an_argument_and_its_body_is_checked_too() {
    let reg = registry();
    let codes = |cond: &str| {
        let src = format!(
            "#[requires({cond})]\nfn f(xs: list<int>) -> int {{\n  xs.len()\n}}\n\nlabel start {{\n  let _ = f([1])\n}}\n\nfn each(xs: list<int>, ok: fn(int) -> bool) -> bool {{\n  xs.all(ok)\n}}\n\nfn any<T>(xs: list<T>, ok: fn(T) -> bool) -> bool {{\n  xs.any(ok)\n}}\n"
        );
        util::error_codes(&src, &reg)
    };
    for cond in [
        "xs.iter().all(|x| x > 0)",
        "each(xs, |x| x > 0)",
        "each(xs: xs, ok: |x: int| x > 0)",
        "xs.each(|x| x > 0)",
        "any(xs, |x| x > 0)",
    ] {
        assert_eq!(codes(cond), [""; 0], "{cond}");
    }
    for cond in [
        "each(xs, |x| x > random(0, 1))",
        "any(xs, |x| x > random(0, 1))",
        "each(xs, if xs == [] { |x| x > 0 } else { |x| x > 1 })",
        "Some(|x: int| x > 0) != None",
    ] {
        assert_eq!(codes(cond)[0], "contract_side_effect", "{cond}");
    }
    assert_eq!(
        codes("xs.iter().all(|x| x > random(0, 1))"),
        ["contract_side_effect"]
    );
    assert_eq!(
        codes("(|n: int| n > 0)(xs.len())"),
        ["contract_side_effect"]
    );
    assert_eq!(codes("{ xs.len() > 0 }"), ["contract_side_effect"]);
}

// @spec: contract.save.old-changed
#[test]
fn a_load_into_a_script_with_other_old_values_drops_them_and_skips_only_their_checks() {
    let shop = |ensures: &str| {
        format!(
            "save var gold: int = 10\nsave var gems: int = 0\n\n{ensures}\nlabel shop {{\n  let bonus = 3\n  gold += 1\n  inside\n  gold -= 5\n  left ${{bonus}}\n}}\n\nlabel start {{\n  call shop()\n  after\n}}\n"
        )
    };
    let reg = registry();
    let old = compile_ok(&shop("#[ensures(|r| gold >= old(gold))]"));
    let mut vm = Vm::new(&old, &reg, VmConfig::default()).unwrap();
    assert_eq!(text_of(&vm.run().unwrap()), "inside");
    let save = vm.save().unwrap();
    // The texts after the load, or the code of the error that ends it
    let after_load = |ensures: &str| -> Vec<String> {
        let new = compile_ok(&shop(ensures));
        let (mut back, report) = Vm::load(&new, &reg, VmConfig::default(), &save).unwrap();
        assert_eq!(report.resolved_by, yomi_core::ResolvedBy::Hash, "{ensures}");
        let mut seen = Vec::new();
        loop {
            resume(&mut back);
            match back.run() {
                Ok(Yield::End) => return seen,
                Ok(y) => seen.push(text_of(&y)),
                Err(e) => {
                    seen.push(e.kind.code().to_string());
                    return seen;
                }
            }
        }
    };
    let passed = ["left 3", "after"];
    // The same condition keeps its value (gold went down, so it fails), and the local variable keeps its own
    assert_eq!(
        after_load("#[ensures(|r| gold >= old(gold))]"),
        ["left 3", "ensures_failed"]
    );
    // More, fewer or other `old(…)`: the load does not fail, and the conditions that lost their values are not checked
    assert_eq!(after_load(""), passed);
    assert_eq!(after_load("#[ensures(|r| gold >= 0)]"), passed);
    assert_eq!(
        after_load("#[ensures(|r| gems >= old(gems) && gold >= old(gold))]"),
        passed
    );
    assert_eq!(
        after_load("#[ensures(|r| gems >= old(gems))]\n#[ensures(|r| gold > old(gold) - 100)]"),
        passed
    );
    // A condition without `old(…)` is still checked beside one that lost its value
    assert_eq!(
        after_load("#[ensures(|r| gold > old(gold) - 100)]\n#[ensures(|r| gems == 1)]"),
        ["left 3", "ensures_failed"]
    );
}

// @spec: contract.save.old-changed
#[test]
fn conditions_added_to_a_label_keep_positions_inside_forms_with_hidden_variables() {
    let bodies = [
        "  let (a, b) = pair()\n  inside\n  left ${a + b}\n",
        "  let c: (Sender<int>, Receiver<int>) = channel()\n  let mut n = 0\n  select {\n    let v = c.1.recv() if gold < 0 => { n = v.unwrap_or(0) }\n    else => { n = 4 }\n  }\n  @assert_eq(n, 4)\n  inside\n  left ${n}\n",
    ];
    let reg = registry();
    for body in bodies {
        let shop = |ensures: &str| {
            compile_ok(&format!(
                "save var gold: int = 10\n\nfn pair() -> (int, int) {{\n  (1, 2)\n}}\n\n{ensures}\nlabel start {{\n{body}}}\n"
            ))
        };
        let (plain, checked) = (shop(""), shop("#[ensures(|r| gold >= old(gold))]"));
        for (from, to) in [(&plain, &checked), (&checked, &plain)] {
            let mut vm = Vm::new(from, &reg, VmConfig::default()).unwrap();
            assert_eq!(text_of(&vm.run().unwrap()), "inside");
            let (mut vm, report) = vm.reload(to).unwrap();
            assert_eq!(report.resolved_by, yomi_core::ResolvedBy::Hash, "{body}");
            resume(&mut vm);
            assert!(text_of(&vm.run().unwrap()).starts_with("left "), "{body}");
        }
    }
}

/// The ways to a body with `$E` (the conditions) and `$B` (what it runs), returning `$R` for `x: $T`: the declarations
/// and the lines of `start` that go through it with `$V`.
const EXITS: [(&str, &str, &str); 6] = [
    ("fn", "$E\nfn f(x: $T) -> $R {\n  $B\n}\n", "${f($V) == $V}"),
    (
        "method",
        "struct S { n: int }\nimpl S {\n  $E\n  fn f(&self, x: $T) -> $R {\n    $B\n  }\n}\n",
        "${S { n: 1 }.f($V) == $V}",
    ),
    (
        "trait contract",
        "struct S { n: int }\ntrait F {\n  $E\n  fn f(&self, x: $T) -> $R\n}\nimpl F for S {\n  fn f(&self, x: $T) -> $R {\n    $B\n  }\n}\n",
        "${S { n: 1 }.f($V) == $V}",
    ),
    (
        "dyn",
        "struct S { n: int }\ntrait F {\n  $E\n  fn f(&self, x: $T) -> $R\n}\nimpl F for S {\n  fn f(&self, x: $T) -> $R {\n    $B\n  }\n}\nfn through(s: dyn F, x: $T) -> $R {\n  s.f(x)\n}\n",
        "${through(S { n: 1 }, $V) == $V}",
    ),
    (
        "generic fn",
        "$E\nfn f<U>(x: $T, u: U) -> $R {\n  $B\n}\n",
        "${f($V, \"u\") == $V}",
    ),
    (
        "label",
        "$E\nlabel f(x: $T) -> $R {\n  $B\n}\n",
        "let got = call f($V)\n  ${got == $V}",
    ),
];

/// Runs `$B` through each of [`EXITS`]: the lines shown and the code of the error.
fn exits(
    ty: &str,
    cond: &str,
    body: &str,
    value: &str,
    contracts: ContractCheck,
) -> Vec<(String, String)> {
    let reg = registry();
    let run = |(name, decls, call): (&str, &str, &str)| {
        let src = format!(
            "fn pass(n: int) -> int {{\n  n\n}}\n{decls}\nlabel start {{\n  {call}\n  end\n}}\n"
        )
        .replace("$E", cond)
        .replace("$B", body)
        .replace("$T", ty)
        .replace("$R", ty)
        .replace("$V", value);
        let prog = compile_ok(&src);
        let mut cfg = VmConfig::default();
        cfg.contracts = contracts;
        let mut vm = Vm::new(&prog, &reg, cfg).unwrap();
        let shown = match vm.run() {
            Ok(y) => text_of(&y),
            Err(e) => format!("{} {:?}", e.kind.code(), info(&e.kind).values),
        };
        (name.to_string(), shown)
    };
    EXITS.map(run).to_vec()
}

// @spec: contract.when.ensures contract.when.config option.question.type result.question
#[test]
fn ensures_is_checked_where_a_question_mark_returns() {
    const OPT: &str = "Option<int>";
    const RES: &str = "Result<int, str>";
    let last = |v: &str| format!("ensures_failed [(\"return\", \"{v}\")]");
    for (ty, cond, body, value, want) in [
        (
            OPT,
            "|r| r != None",
            "let y = x?\n  return Some(y)",
            "None",
            last("None"),
        ),
        (
            OPT,
            "|r| r != None",
            "return Some(pass(x?) + 1 - 1)",
            "None",
            last("None"),
        ),
        (
            OPT,
            "|r| r != None",
            "let y = x?\n  return Some(y)",
            "Some(3)",
            "true".into(),
        ),
        (
            OPT,
            "|r| r == None",
            "let y = x?\n  return Some(y)",
            "None",
            "true".into(),
        ),
        (
            OPT,
            "|r| r != None",
            "for _ in 0..2 {\n    if true {\n      let _ = x?\n    }\n  }\n  return Some(1)",
            "None",
            last("None"),
        ),
        (
            RES,
            "|r| r.is_ok()",
            "let y = x?\n  return Ok(y)",
            "Err(\"no\")",
            last("Err(no)"),
        ),
        (
            RES,
            "|r| r != Err(\"other\")",
            "let y = x?\n  return Ok(y)",
            "Err(\"no\")",
            "true".into(),
        ),
        (
            RES,
            "|r| r.is_ok()",
            "return Ok(x?)",
            "Ok(2)",
            "true".into(),
        ),
    ] {
        let cond = format!("#[ensures({cond})]");
        for (way, got) in exits(ty, &cond, body, value, ContractCheck::Check) {
            assert_eq!(got, want, "{way}: {cond} {body} {value}");
        }
        for (way, got) in exits(ty, &cond, body, value, ContractCheck::Skip) {
            assert_eq!(got, "true", "{way}: {cond} {body} {value}");
        }
    }
}

// @spec: contract.when.ensures contract.old from-into.question
#[test]
fn a_question_mark_checks_old_values_converted_errors_and_before_defers() {
    let src = "struct Low { n: int }
struct Bad { text: str }
impl From<Low> for Bad {
  fn from(e: Low) -> Bad {
    Bad { text: \"low ${e.n}\" }
  }
}
save var gold: int = 5
fn take(n: int) -> Result<int, Low> {
  if n > 9 {
    return Err(Low { n: n })
  }
  Ok(n)
}
#[ensures(|r| r != Err(Bad { text: \"low 11\" }))]
#[ensures(|r| gold == old(gold) || r.is_ok())]
label pay(n: int, m: int) -> Result<int, Bad> {
  defer gold += 100
  gold += m
  let left = take(n)?
  return Ok(left)
}
label start {
  let a = call pay(1, 1)
  @ui::say(\"${a.is_ok()} ${gold}\")
  let b = call pay(10, 0)
  @ui::say(\"${b.is_err()} ${gold}\")
  let _ = call pay(N, M)
  end
}
";
    for (n, m, condition, values) in [
        ("11", "0", "r != Err(Bad { text: \"low 11\" })", 1),
        ("12", "1", "gold == old(gold) || r.is_ok()", 2),
    ] {
        let src = src.replace('N', n).replace('M', m);
        let (kind, texts) = breach(&src, VmConfig::default());
        assert_eq!(texts, ["true 106", "true 206"]);
        assert_eq!(kind.code(), "ensures_failed");
        assert_eq!(info(&kind).condition, condition);
        assert_eq!(info(&kind).values.len(), values);
    }
}

// @spec: contract.pure.random contract.when.config
#[test]
fn what_a_condition_calls_leaves_the_random_numbers_as_they_were() {
    // Each part goes on a declaration of `DECLS`; every condition holds and runs `rr` in its own way
    const DECLS: &str = "fn rr() -> int { random(1, 100) }
fn pick(p: fn(int) -> bool) -> bool { p(1) }
fn big(x: int) -> bool { rr() > x - 100 }
#[requires(rr() > 0)]
#[ensures(|r| r < rr() + 100)]
fn nested(n: int) -> int { n }
struct Coin { n: int }
impl Eq for Coin {
  fn eq(&self, other: &Coin) -> bool { rr() > 0 && self.n == other.n }
}
impl Ord for Coin {
  fn cmp(&self, other: &Coin) -> Ordering { if rr() > 0 { self.n.cmp(other.n) } else { Ordering::Equal } }
}
impl Display for Coin {
  fn fmt(&self) -> str { \"<${rr()}>\" }
}
impl Coin {
  fn rolled(self) -> int { self.n + rr() }
}
";
    let conditions = [
        "rr() > 0",
        "n == 0 || rr() > 0",
        "if rr() > 50 { true } else { rr() > 0 }",
        "nested(rr()) > 0",
        "pick(big)",
        "[1, 2].iter().all(|x| rr() > x - 100)",
        "[3, 1].iter().map(|x| x + rr()).sum() > 0",
        "[Coin { n: 1 }] == [Coin { n: 1 }]",
        "[Coin { n: 1 }].contains(&Coin { n: 1 })",
        "Coin { n: 1 } < Coin { n: 2 }",
        "\"${Coin { n: 1 }}\" != \"\"",
        "\"${[Coin { n: 1 }]}\".len() > 0",
        "Coin { n: 1 }.rolled() > 0",
    ];
    for cond in conditions {
        let bodies = [
            format!("#[requires({cond})]\nfn f(n: int) -> int {{ n + random(1, 1000) }}\n"),
            format!(
                "#[ensures(|r| r > 0 && ({cond}))]\nfn f(n: int) -> int {{ n + random(1, 1000) }}\n"
            ),
            format!(
                "#[ensures(|r| old(({cond})) && r > 0)]\n#[ensures(|_| {cond})]\nfn f(n: int) -> int {{\n  if n > 2 {{\n    return random(1, 1000)\n  }}\n  random(1, 9)\n}}\n"
            ),
            format!(
                "trait Roll {{\n  #[requires({cond})]\n  fn roll(&self, n: int) -> int\n}}\nimpl Roll for Coin {{\n  fn roll(&self, n: int) -> int {{ n + self.n + random(1, 1000) }}\n}}\nfn f(n: int) -> int {{ Coin {{ n: 5 }}.roll(n) }}\n"
            ),
        ];
        for body in bodies {
            let src = format!(
                "{DECLS}{body}fn many() -> int {{\n  let mut t = 0\n  for i in 1..=5 {{\n    t += f(i) * i\n  }}\n  t\n}}\nlabel start {{\n  ${{f(1)}} ${{random(1, 1000000)}}\n  ${{many()}} ${{random(1, 1000000)}}\n  end\n}}\n"
            );
            same_with_and_without_checks(&src);
        }
        let cond = cond.replace("n == 0", "gold == 0");
        same_with_and_without_checks(&format!(
            "#![invariant({cond})]\n{DECLS}save var gold: int = 0\n#[requires({cond})]\n#[ensures(|_| {cond})]\nlabel shop() -> int {{\n  shop ${{random(1, 1000000)}}\n  return random(1, 1000)\n}}\nlabel start {{\n  a ${{random(1, 1000000)}}\n  let n = call shop()\n  b $n ${{random(1, 1000000)}}\n}}\n"
        ));
    }
}

/// Runs `src` with its contracts checked and not checked: the texts are the same.
#[track_caller]
fn same_with_and_without_checks(src: &str) {
    let run = |contracts| {
        let mut cfg = VmConfig::default();
        cfg.contracts = contracts;
        texts_with(src, &registry(), cfg, 10)
    };
    let checked = run(ContractCheck::Check);
    assert_eq!(checked, run(ContractCheck::Skip), "{src}");
    assert!(checked.len() > 2, "{checked:?}\n{src}");
}
