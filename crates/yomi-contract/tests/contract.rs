//! Contracts: reading, checking names, `uses` and `modifies`, and invariants while exploring.

use std::collections::HashMap;

use yomi_contract::{
    BreachKind, Contract, ContractHost, ErrorKind, InputValues, LabelRules, ProtocolKind, RuleKind,
    check_static, input_values, parse, validate,
};
use yomi_core::tools::explore::{Arrived, ExploreConfig, ExploreHost, explore_with};
use yomi_core::{CompileOptions, Program, Registry, Source, Value, Yield, compile};

struct Tax;

impl yomi_core::Package for Tax {
    const NAME: &'static str = "tax";
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut yomi_core::PackageReg<'_, Self>) {
        reg.query("tax::rate", |_: &yomi_core::Ctx<Tax>, _n: i64| 1i64);
    }
}

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(i64,), i64>("shop::ask_amount").unwrap();
    r.stop::<(i64,), bool>("shop::approve").unwrap();
    r.stop::<(i64,), ()>("shop::pay").unwrap();
    r.package::<Tax>().unwrap();
    r
}

const SHOP: &str = "\
use tax

save var amount: int = 0
save var approved: bool = false
save var notes: int = 0

fn record(n: int) -> int {
    return tax::rate(n)
}

label start {
    amount = @shop::ask_amount(0)
    if amount > 100 {
        approved = @shop::approve(amount)
    } else {
        approved = true
    }
    call checkout()
}

label checkout {
    if approved {
        @shop::pay(amount)
        notes += record(amount)
    }
    end
}
";

fn program(reg: &Registry) -> Program {
    let (p, _) = compile(
        &[Source::core("shop", SHOP)],
        reg,
        &CompileOptions::default(),
    )
    .unwrap();
    p
}

const CONTRACT: &str = "\
// purchase rules
contract purchase for shop {
    invariant amount >= 0
    invariant !approved || amount <= 1000
    protocol @shop::approve before shop::pay
    protocol shop::pay at most 1
    protocol @shop::ask_amount never after @shop::pay
    uses shop::*, tax::rate
    modifies amount, approved, notes

    label checkout {
        uses @shop::pay, tax::rate
        modifies notes
    }

    input shop::ask_amount in -5..=2000
    input shop::approve = true
    event done = {\"x\": \"//\"}
}
";

// @spec: contract-api.parse contract-file.items contract-file.one-per-line contract-file.block
#[test]
fn parse_reads_every_kind_of_line() {
    let cs = parse(CONTRACT).unwrap();
    assert_eq!(cs.len(), 1);
    let c = &cs[0];
    assert_eq!(
        (c.name.as_str(), c.module.as_str(), c.line),
        ("purchase", "shop", 2)
    );
    assert_eq!(c.invariants.len(), 2);
    assert_eq!(c.invariants[1].expr, "!approved || amount <= 1000");
    let uses: Vec<&str> = c.uses.iter().flatten().map(|n| n.text.as_str()).collect();
    assert_eq!(uses, ["shop::*", "tax::rate"]);
    assert_eq!(c.labels[0].label, "checkout");
    assert_eq!(c.labels[0].uses.as_ref().unwrap()[0].text, "shop::pay");
    assert_eq!(c.inputs[0].values, InputValues::IntRange(-5, 2000));
    assert_eq!(c.inputs[1].values, InputValues::Json("true".into()));
    assert_eq!(
        c.events,
        [("done".to_string(), "{\"x\": \"//\"}".to_string())]
    );
}

fn built() -> Contract {
    Contract::new("purchase", "shop")
        .with_invariant("amount >= 0")
        .with_invariant("!approved || amount <= 1000")
        .with_protocol(ProtocolKind::Before {
            first: "shop::approve".into(),
            returns: None,
            then: "shop::pay".into(),
        })
        .with_protocol(ProtocolKind::AtMost {
            command: "shop::pay".into(),
            returns: None,
            times: 1,
        })
        .with_protocol(ProtocolKind::NeverAfter {
            command: "shop::ask_amount".into(),
            after: "shop::pay".into(),
            returns: None,
        })
        .with_uses(["shop::*", "tax::rate"])
        .with_modifies(["amount", "approved", "notes"])
        .with_label(
            LabelRules::new("checkout")
                .with_uses(["shop::pay", "tax::rate"])
                .with_modifies(["notes"]),
        )
        .with_input("shop::ask_amount", InputValues::IntRange(-5, 2000))
        .with_input("shop::approve", InputValues::Json("true".into()))
        .with_event("done", "{\"x\": \"//\"}")
}

// @spec: contract-api.builders contract-api.to-source
#[test]
fn a_contract_built_in_code_equals_the_one_read_from_text_and_writes_back() {
    let c = built();
    assert_eq!(c, parse(CONTRACT).unwrap().remove(0).without_lines());
    let text = c.to_source();
    assert!(
        text.starts_with("contract purchase for shop {\n    invariant amount >= 0\n"),
        "{text}"
    );
    assert_eq!(parse(&text).unwrap().remove(0).without_lines(), c);
    let empty = Contract::new("none", "shop")
        .with_uses(Vec::<String>::new())
        .with_event("go", "");
    assert_eq!(
        empty.to_source(),
        "contract none for shop {\n    uses -\n    event go\n}\n"
    );
    assert_eq!(
        parse(&empty.to_source()).unwrap().remove(0).without_lines(),
        empty
    );
    let reg = registry();
    assert!(validate(&program(&reg), &reg, &c).is_empty());
}

// @spec: contract-error.position
#[test]
fn parse_reports_wrong_lines_and_unclosed_blocks() {
    let errs =
        parse("contract a for b {\n    invariant\n    nonsense here\n    label x {\n").unwrap_err();
    let kinds: Vec<(u32, &str)> = errs.iter().map(|e| (e.line, e.kind.code())).collect();
    assert_eq!(
        kinds,
        [
            (2, "contract_syntax"),
            (3, "contract_syntax"),
            (4, "contract_unclosed"),
            (1, "contract_unclosed"),
        ]
    );
    let errs = parse("label x {\n}\n").unwrap_err();
    assert_eq!(errs[0].kind, ErrorKind::Expected("contract"));
}

// @spec: contract-api.validate contract-file.command-names contract-file.variable-names
#[test]
fn validate_accepts_the_contract_and_reports_unknown_names() {
    let reg = registry();
    let p = program(&reg);
    let c = &parse(CONTRACT).unwrap()[0];
    assert_eq!(validate(&p, &reg, c), []);
    let bad = parse(
        "contract x for shop {\n    invariant amount + 1\n    invariant nope > 0\n    uses audio::*, shop::nope\n    modifies gold\n    label nowhere {\n    }\n    input shop::approve = 5\n    input shop::approve in 0..=1\n    input tax::rate = 1\n}\ncontract y for nowhere {\n}\n",
    )
    .unwrap();
    let codes: Vec<(u32, &str)> = bad
        .iter()
        .flat_map(|c| validate(&p, &reg, c))
        .map(|e| (e.line, e.kind.code()))
        .collect();
    assert_eq!(
        codes,
        [
            (2, "contract_not_bool"),
            (3, "contract_invalid_expression"),
            (4, "contract_unknown_command"),
            (4, "contract_unknown_command"),
            (5, "contract_unknown_variable"),
            (6, "contract_unknown_label"),
            (8, "contract_bad_value"),
            (9, "contract_not_int_command"),
            (10, "contract_not_stop_command"),
            (12, "contract_unknown_module"),
        ]
    );
}

// @spec: contract-api.check-static contract-uses.label contract-modifies.label contract-uses.module contract-modifies.module contract-modifies.both
#[test]
fn check_static_finds_calls_and_writes_outside_the_lists() {
    let reg = registry();
    let p = program(&reg);
    assert_eq!(check_static(&p, &parse(CONTRACT).unwrap()[0]), []);
    let c = &parse(
        "contract tight for shop {\n    uses shop::ask_amount, shop::approve, shop::pay\n    modifies amount\n    label checkout {\n        uses shop::pay\n        modifies -\n    }\n}\n",
    )
    .unwrap()[0];
    let breaches = check_static(&p, c);
    let found: Vec<(Option<&str>, BreachKind, u32)> = breaches
        .iter()
        .map(|b| (b.label.as_deref(), b.kind.clone(), b.line))
        .collect();
    assert_eq!(
        found,
        [
            (None, BreachKind::Uses("tax::rate".into()), 8),
            (None, BreachKind::Modifies("shop::approved".into()), 14),
            (None, BreachKind::Modifies("shop::approved".into()), 16),
            (None, BreachKind::Modifies("shop::notes".into()), 24),
            // `record` is a `fn` the label calls
            (Some("checkout"), BreachKind::Uses("tax::rate".into()), 8),
            (
                Some("checkout"),
                BreachKind::Modifies("shop::notes".into()),
                24
            ),
        ]
    );
}

/// Answers every stop command that the contract does not with nothing.
struct Nothing;

impl ExploreHost for Nothing {
    fn answers(&mut self, _: &Yield) -> Option<Vec<Value>> {
        None
    }
}

// @spec: contract-api.contract-host contract-invariant.shortest-path contract-invariant.violation
#[test]
fn contract_host_reports_a_shortest_path_to_a_false_invariant() {
    let reg = registry();
    let p = program(&reg);
    let contracts = parse(CONTRACT).unwrap();
    let inputs = input_values(&p, &reg, &contracts);
    assert_eq!(
        inputs["shop::ask_amount"],
        [0, 1, -1, -4, -5, 1999, 2000].map(Value::Int)
    );
    let mut inner = Nothing;
    let mut host = ContractHost::new(&p, &reg, &contracts, inputs, &mut inner);
    let report = explore_with(&p, &reg, &ExploreConfig::default(), &mut host).unwrap();
    let rules = host.rules().to_vec();
    let broken: Vec<(usize, &str, Arrived, Vec<Value>)> = report
        .violations
        .iter()
        .map(|v| {
            (
                rules[v.violation.rule].index,
                v.violation.message.as_str(),
                v.arrived,
                v.steps.iter().map(|s| s.answer.clone()).collect(),
            )
        })
        .collect();
    assert_eq!(
        broken,
        [
            // `pay` without `approve` (the protocol in the contract)
            (0, "before", Arrived::Stop, vec![Value::Int(0)]),
            // A negative amount: at the stop point of `pay`
            (0, "false", Arrived::Stop, vec![Value::Int(-1)]),
            // Approved over 1000
            (
                1,
                "false",
                Arrived::Stop,
                vec![Value::Int(1999), Value::Bool(true)]
            ),
        ]
    );
    let amount = report.violations[1]
        .variables
        .iter()
        .find(|v| v.name == "amount")
        .unwrap();
    assert_eq!(amount.value, Value::Int(-1));
}

#[test]
fn contract_host_finds_nothing_when_the_invariants_hold() {
    let reg = registry();
    let p = program(&reg);
    let contracts = parse(
        "contract ok for shop {\n    invariant notes <= 1\n    input shop::ask_amount = 5\n}\n",
    )
    .unwrap();
    let inputs: HashMap<String, Vec<Value>> = input_values(&p, &reg, &contracts);
    let mut inner = Nothing;
    let mut host = ContractHost::new(&p, &reg, &contracts, inputs, &mut inner);
    let report = explore_with(&p, &reg, &ExploreConfig::default(), &mut host).unwrap();
    assert!(report.violations.is_empty());
    assert_eq!(report.paths.len(), 1);
}

const LOOP: &str = "\
label start {
    loop {
        let a = @shop::ask_amount(0)
        if a == 1 {
            let ok = @shop::approve(0)
        }
        if a == 2 {
            @shop::pay(0)
        }
    }
}
";

/// The rule kinds, codes and answers of the violations of `contract` on `LOOP`.
fn protocol_violations(contract: &str) -> Vec<(RuleKind, String, Vec<Value>)> {
    violations_of(LOOP, contract)
}

fn violations_of(source: &str, contract: &str) -> Vec<(RuleKind, String, Vec<Value>)> {
    let reg = registry();
    let (p, _) = compile(
        &[Source::core("shop", source)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let contracts = parse(contract).unwrap();
    assert!(validate(&p, &reg, &contracts[0]).is_empty());
    let inputs = input_values(&p, &reg, &contracts);
    let mut inner = Nothing;
    let mut host = ContractHost::new(&p, &reg, &contracts, inputs, &mut inner);
    let report = explore_with(&p, &reg, &ExploreConfig::default(), &mut host).unwrap();
    let rules = host.rules().to_vec();
    report
        .violations
        .iter()
        .map(|v| {
            (
                rules[v.violation.rule].kind,
                v.violation.message.clone(),
                v.steps.iter().map(|s| s.answer.clone()).collect(),
            )
        })
        .collect()
}

// @spec: contract-protocol.checked-when
#[test]
fn protocols_report_the_shortest_path_that_breaks_the_order_or_the_count() {
    let inputs = "    input shop::ask_amount in 1..=2\n    input shop::approve = true\n";
    let broken = protocol_violations(&format!(
        "contract c for shop {{\n    protocol shop::approve before shop::pay\n{inputs}}}\n"
    ));
    assert_eq!(
        broken,
        [(
            RuleKind::Protocol,
            "before".to_string(),
            vec![Value::Int(2)]
        )]
    );
    // The same state of the VM is told apart by the record, so the second `pay` is found
    let broken = protocol_violations(&format!(
        "contract c for shop {{\n    protocol shop::pay at most 1\n{inputs}}}\n"
    ));
    assert_eq!(
        broken,
        [(
            RuleKind::Protocol,
            "at_most".to_string(),
            vec![Value::Int(2), Value::Unit, Value::Int(2)]
        )]
    );
    let broken = protocol_violations(&format!(
        "contract c for shop {{\n    protocol shop::approve never after shop::pay\n{inputs}}}\n"
    ));
    assert_eq!(
        broken,
        [(
            RuleKind::Protocol,
            "never_after".to_string(),
            vec![Value::Int(2), Value::Unit, Value::Int(1)]
        )]
    );
    let held = protocol_violations(
        "contract c for shop {\n    protocol shop::ask_amount never after shop::approve\n    protocol shop::approve before shop::approve\n    input shop::ask_amount = 3\n}\n",
    );
    assert!(held.is_empty(), "{held:?}");
}

// @spec: contract-protocol.names
#[test]
fn validate_reports_protocols_on_commands_that_are_not_stop_commands() {
    let reg = registry();
    let p = program(&reg);
    let c = parse("contract c for shop {\n    protocol tax::rate before shop::pay\n    protocol nowhere::x at most 0\n}\n").unwrap();
    let kinds: Vec<ErrorKind> = validate(&p, &reg, &c[0])
        .into_iter()
        .map(|e| e.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            ErrorKind::NotStopCommand("tax::rate".into()),
            ErrorKind::UnknownCommand("nowhere::x".into())
        ]
    );
    assert!(parse("contract c for shop {\n    protocol shop::pay at most -1\n}\n").is_err());
}

const FLOW: &str = "\
save var amount: int = 0
save var paid: bool = false

label start {
    amount = @shop::ask_amount(0)
    if amount > 100 {
        call review(amount)
    } else {
        call pay(amount)
    }
    end
}

label review(n: int) {
    let ok = @shop::approve(n) #ask
    if ok {
        call pay(n)
    }
}

label pay(price: int) {
    @shop::pay(price)
    paid = true
}
";

/// Explores `FLOW` (or `src`) with `contract`: the report and the rules.
fn check_flow(
    src: &str,
    contract: &str,
    all: bool,
) -> (
    yomi_core::tools::explore::ExploreReport,
    Vec<yomi_contract::Rule>,
    Vec<(usize, yomi_contract::ReachOutcome)>,
    usize,
) {
    let reg = registry();
    let (p, _) = compile(
        &[Source::script("shop", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let contracts = parse(contract).unwrap();
    assert_eq!(validate(&p, &reg, &contracts[0]), []);
    let inputs = input_values(&p, &reg, &contracts);
    let mut inner = Nothing;
    let mut host = ContractHost::new(&p, &reg, &contracts, inputs, &mut inner);
    let mut config = ExploreConfig::default();
    config.stop_on_violation = !all;
    let report = explore_with(&p, &reg, &config, &mut host).unwrap();
    let reaches = host.reach_outcomes(&report);
    let dead = host.dead_end_violations(&report).len();
    (report, host.rules().to_vec(), reaches, dead)
}

/// The kinds, codes, places and answers of the violations of a report.
fn broken(
    report: &yomi_core::tools::explore::ExploreReport,
    rules: &[yomi_contract::Rule],
) -> Vec<(RuleKind, String, Option<String>, Vec<Value>)> {
    report
        .violations
        .iter()
        .map(|v| {
            (
                rules[v.violation.rule].kind,
                v.violation.message.clone(),
                v.at.clone(),
                v.steps.iter().map(|s| s.answer.clone()).collect(),
            )
        })
        .collect()
}

#[test]
fn the_new_lines_are_read_and_written_back() {
    let text = "\
contract flow for shop {
    ensures paid
    reach review#ask where n > 100
    reach pay
    terminates within 3
    can always end
    label pay {
        requires price > 0
    }
}
";
    let c = parse(text).unwrap().remove(0);
    assert_eq!(c.ensures[0].expr, "paid");
    assert_eq!(c.reaches[0].target, "review#ask");
    assert_eq!(c.reaches[0].condition.as_deref(), Some("n > 100"));
    assert_eq!(c.reaches[1].condition, None);
    assert_eq!(c.terminates.as_ref().map(|t| t.answers), Some(3));
    assert_eq!(c.can_always_end, Some(6));
    assert_eq!(c.labels[0].requires[0].expr, "price > 0");
    let built = Contract::new("flow", "shop")
        .with_ensures("paid")
        .with_reach("review#ask", Some("n > 100".into()))
        .with_reach("pay", None)
        .with_terminates_within(3)
        .with_can_always_end()
        .with_label(LabelRules::new("pay").with_requires("price > 0"));
    assert_eq!(c.clone().without_lines(), built);
    assert_eq!(
        parse(&built.to_source()).unwrap().remove(0).without_lines(),
        built
    );
    let errs = parse(
        "contract a for b {\n    can always end\n    can always end\n    terminates within x\n}\n",
    )
    .unwrap_err();
    let codes: Vec<(u32, &str)> = errs.iter().map(|e| (e.line, e.kind.code())).collect();
    assert_eq!(codes, [(3, "contract_duplicate"), (4, "contract_syntax")]);
}

#[test]
fn validate_checks_the_targets_and_the_conditions() {
    let reg = registry();
    let (p, _) = compile(
        &[Source::script("shop", FLOW)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let c = parse(
        "contract flow for shop {\n    ensures amount\n    reach nowhere\n    reach review#none\n    reach review where ok\n    label pay {\n        requires missing > 0\n    }\n}\n",
    )
    .unwrap()
    .remove(0);
    let errs: Vec<(u32, &str)> = validate(&p, &reg, &c)
        .iter()
        .map(|e| (e.line, e.kind.code()))
        .collect();
    assert_eq!(
        errs,
        [
            (2, "contract_not_bool"),
            (3, "contract_unknown_target"),
            (4, "contract_unknown_target"),
            // `ok` is a local of `review`, not a parameter
            (5, "contract_invalid_expression"),
            (7, "contract_invalid_expression"),
        ]
    );
    // A stop point sees the locals of its label
    let ok =
        parse("contract flow for shop {\n    reach review#ask where n > 0 && !ok\n}\n").unwrap();
    assert_eq!(validate(&p, &reg, &ok[0]), []);
}

// @spec: contract-ensures.at-end
#[test]
fn ensures_is_checked_only_at_the_end() {
    let (report, rules, _, _) = check_flow(
        FLOW,
        "contract flow for shop {\n    ensures paid\n    input shop::ask_amount = 5\n    input shop::ask_amount = 500\n    input shop::approve = false\n}\n",
        false,
    );
    assert_eq!(
        broken(&report, &rules),
        [(
            RuleKind::Ensures,
            "false".to_string(),
            None,
            vec![Value::Int(500), Value::Bool(false)]
        )]
    );
}

// @spec: contract-requires.at-entry contract-requires.violation explore-watch.labels
#[test]
fn requires_is_checked_when_the_label_is_entered_with_its_parameters() {
    let (report, rules, _, _) = check_flow(
        FLOW,
        "contract flow for shop {\n    label pay {\n        requires price > 0\n    }\n    input shop::ask_amount in -1..=200\n    input shop::approve = true\n}\n",
        true,
    );
    let found = broken(&report, &rules);
    assert_eq!(
        found,
        [
            // `call pay(0)` with the first answer
            (
                RuleKind::Requires,
                "false".to_string(),
                Some("shop::pay".to_string()),
                vec![Value::Int(0)]
            ),
        ]
    );
    assert_eq!(report.violations[0].arrived, Arrived::Entered);
}

// @spec: contract-reach.target contract-reach.where contract-reach.judged-after contract-input.value contract-input.only-candidates
#[test]
fn reach_gives_a_shortest_path_or_says_why_there_is_none() {
    let contract = "\
contract flow for shop {
    reach review#ask where n > 150
    reach pay where price > 1000
    reach review
    input shop::ask_amount = 5
    input shop::ask_amount = 200
    input shop::approve = true
}
";
    let (report, _, reaches, _) = check_flow(FLOW, contract, false);
    assert!(report.violations.is_empty());
    use yomi_contract::ReachOutcome;
    match &reaches[0].1 {
        ReachOutcome::Reached(w) => {
            assert_eq!(w.at.as_deref(), Some("shop::review#ask"));
            assert_eq!(
                w.steps.iter().map(|s| s.answer.clone()).collect::<Vec<_>>(),
                [Value::Int(200)]
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(reaches[1].1, ReachOutcome::Unreachable);
    match &reaches[2].1 {
        ReachOutcome::Reached(w) => {
            assert_eq!(w.at.as_deref(), Some("shop::review"));
            assert_eq!(w.arrived, Arrived::Entered);
        }
        other => panic!("{other:?}"),
    }
    // Cut off by the depth: not known
    let reg = registry();
    let (p, _) = compile(
        &[Source::script("shop", FLOW)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let contracts = parse(contract).unwrap();
    let inputs = input_values(&p, &reg, &contracts);
    let mut inner = Nothing;
    let mut host = ContractHost::new(&p, &reg, &contracts, inputs, &mut inner);
    let mut config = ExploreConfig::default();
    config.max_depth = 1;
    let report = explore_with(&p, &reg, &config, &mut host).unwrap();
    assert_eq!(host.reach_outcomes(&report)[1].1, ReachOutcome::Unknown);
}

// @spec: contract-liveness.terminates-within
#[test]
fn terminates_within_reports_the_first_state_that_has_not_ended() {
    let contract = "contract flow for shop {\n    terminates within 2\n    input shop::ask_amount = 5\n    input shop::ask_amount = 500\n    input shop::approve = true\n}\n";
    let (report, rules, _, _) = check_flow(FLOW, contract, false);
    assert_eq!(
        broken(&report, &rules),
        [(
            RuleKind::Terminates,
            "within".to_string(),
            Some("shop::pay:22".to_string()),
            vec![Value::Int(500), Value::Bool(true)]
        )]
    );
    let (report, _, _, _) = check_flow(FLOW, &contract.replace("within 2", "within 3"), false);
    assert!(report.violations.is_empty());
}

const STUCK: &str = "\
label start {
    let a = @shop::ask_amount(0)
    if a == 1 {
        loop {
            let ok = @shop::approve(0) #wait
        }
    }
    end
}
";

// @spec: contract-liveness.can-always-end
#[test]
fn can_always_end_reports_the_states_from_which_no_way_ends() {
    let contract = "contract flow for shop {\n    can always end\n    input shop::ask_amount = 0\n    input shop::ask_amount = 1\n    input shop::approve = true\n}\n";
    let (report, _, _, dead) = check_flow(STUCK, contract, false);
    assert_eq!(dead, 1);
    assert_eq!(report.dead_ends.len(), 1);
    assert_eq!(report.dead_ends[0].at, "shop::start#wait");
    assert_eq!(
        report.dead_ends[0]
            .steps
            .iter()
            .map(|s| s.answer.clone())
            .collect::<Vec<_>>(),
        [Value::Int(1)]
    );
    // Without the way into the loop, every state can end
    let (report, _, _, dead) = check_flow(
        STUCK,
        &contract.replace("    input shop::ask_amount = 1\n", ""),
        false,
    );
    assert_eq!((dead, report.dead_ends.len()), (0, 0));
}

// @spec: contract-protocol.recorded
#[test]
fn protocols_with_answers_and_at_the_end() {
    let inputs = "    input shop::ask_amount = 5\n    input shop::ask_amount = 500\n    input shop::approve = true\n    input shop::approve = false\n}\n";
    let run = |rule: &str| {
        let contract = format!("contract flow for shop {{\n    protocol {rule}\n{inputs}");
        let (report, rules, _, _) = check_flow(FLOW, &contract, true);
        broken(&report, &rules)
            .into_iter()
            .map(|(k, code, _, answers)| (k, code, answers))
            .collect::<Vec<_>>()
    };
    let p = RuleKind::Protocol;
    // `pay` without a `true` from `approve`: the small amount
    assert_eq!(
        run("@shop::approve returns true before @shop::pay"),
        [(p, "before".to_string(), vec![Value::Int(5)])]
    );
    // Counted only when answered `true`; broken at the arrival after the answer
    assert_eq!(
        run("@shop::approve returns true at most 0"),
        [(
            p,
            "at_most".to_string(),
            vec![Value::Int(500), Value::Bool(true)]
        )]
    );
    // Refused: the path ends without paying
    assert_eq!(
        run("@shop::pay eventually"),
        [(
            p,
            "eventually".to_string(),
            vec![Value::Int(500), Value::Bool(false)]
        )]
    );
    assert_eq!(
        run("@shop::ask_amount leads to @shop::pay"),
        [(
            p,
            "leads_to".to_string(),
            vec![Value::Int(500), Value::Bool(false)]
        )]
    );
    assert_eq!(
        run("@shop::pay never after @shop::approve returns false"),
        []
    );
}

#[test]
fn protocol_lines_with_returns_are_read_written_and_checked() {
    let text = "contract flow for shop {\n    protocol @shop::approve returns true before @shop::pay\n    protocol @shop::pay eventually\n    protocol @shop::ask_amount leads to @shop::approve returns false\n    protocol @shop::approve returns 3 at most 1\n}\n";
    let c = parse(text).unwrap().remove(0);
    assert_eq!(
        c.protocols[0].kind,
        ProtocolKind::Before {
            first: "shop::approve".into(),
            returns: Some("true".into()),
            then: "shop::pay".into(),
        }
    );
    assert_eq!(
        parse(&c.to_source()).unwrap().remove(0).without_lines(),
        c.clone().without_lines()
    );
    let reg = registry();
    let (p, _) = compile(
        &[Source::script("shop", FLOW)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let errs: Vec<(u32, &str)> = validate(&p, &reg, &c)
        .iter()
        .map(|e| (e.line, e.kind.code()))
        .collect();
    // `3` is not a bool
    assert_eq!(errs, [(5, "contract_bad_value")]);
}

// @spec: contract-input.range contract-input.declared-ranges
#[test]
fn inputs_out_of_the_range_of_the_answer_are_errors_and_not_tried() {
    let mut reg = registry();
    reg.returns_range("shop::ask_amount", 0..=1000).unwrap();
    let p = program(&reg);
    let c = &parse(
        "contract x for shop {\n    input shop::ask_amount in -5..=5\n    input shop::ask_amount = 2000\n    input shop::ask_amount = 10\n}\n",
    )
    .unwrap()[0];
    let codes: Vec<(u32, &str)> = validate(&p, &reg, c)
        .iter()
        .map(|e| (e.line, e.kind.code()))
        .collect();
    assert_eq!(
        codes,
        [
            (2, "contract_input_out_of_range"),
            (3, "contract_bad_value")
        ]
    );
    let values = input_values(&p, &reg, std::slice::from_ref(c));
    let ints: Vec<Value> = [0, 1, 4, 5, 10].into_iter().map(Value::Int).collect();
    assert_eq!(values["shop::ask_amount"], ints);
}

// @spec: contract-protocol.stopped
#[test]
fn a_protocol_counts_a_stop_once_while_other_fibers_are_answered() {
    let source = "\
label ask() {
    let ok = @shop::approve(0)
}
label start {
    let h = spawn ask()
    @shop::pay(0)
    @shop::pay(1)
    let done = h.join()
}
";
    let contract = |rule: &str| {
        format!("contract c for shop {{\n    protocol {rule}\n    input shop::approve = true\n}}\n")
    };
    assert_eq!(
        violations_of(source, &contract("shop::approve at most 1")),
        []
    );
    assert_eq!(violations_of(source, &contract("shop::pay at most 2")), []);
    assert!(!violations_of(source, &contract("shop::pay at most 1")).is_empty());
}

// @spec: explore-state.numbers explore-inspect.world-key
#[test]
fn a_loop_that_spawns_ends_with_a_protocol_to_check() {
    let source = "\
label ask() {
    let ok = @shop::approve(0)
}
label start {
    loop {
        let h = spawn ask()
        join h
    }
}
";
    let reg = registry();
    let sources = [Source::core("shop", source)];
    let (p, _) = compile(&sources, &reg, &CompileOptions::default()).unwrap();
    let contracts = parse(
        "contract c for shop {\n    protocol shop::pay at most 1\n    input shop::approve = true\n}\n",
    )
    .unwrap();
    let inputs = input_values(&p, &reg, &contracts);
    let mut inner = Nothing;
    let mut host = ContractHost::new(&p, &reg, &contracts, inputs, &mut inner);
    let mut config = ExploreConfig::default();
    config.max_states = 100;
    let report = explore_with(&p, &reg, &config, &mut host).unwrap();
    assert!(!report.truncated, "{} states", report.states);
}

// @spec: contract-file.empty-list
#[test]
fn a_dash_is_an_empty_list_and_repeated_lines_are_joined() {
    let cs = parse(
        "contract quiet for shop {\n    uses -\n    modifies amount\n    modifies approved\n\n    label checkout {\n        modifies -\n    }\n}\n",
    )
    .unwrap();
    let c = &cs[0];
    assert_eq!(c.uses.as_ref().map(Vec::len), Some(0));
    let modifies: Vec<&str> = c
        .modifies
        .iter()
        .flatten()
        .map(|n| n.text.as_str())
        .collect();
    assert_eq!(modifies, ["amount", "approved"]);
    assert_eq!(c.labels[0].modifies.as_ref().map(Vec::len), Some(0));
    assert!(c.labels[0].uses.is_none());
}

// @spec: contract-modifies.mut-ref contract-uses.spawn-blocks
#[test]
fn a_variable_passed_by_mut_is_written_there_and_a_spawned_block_belongs_to_its_label() {
    let src = "\
save var total: int = 0
save var log: list<int> = []

fn look(xs: &mut list<int>) -> int {
    return xs.len()
}

label start {
    let n = look(&mut log)
    let f = spawn {
        @shop::pay(n)
    }
    f.join()
    call other()
}

label other {
    total += 1
}
";
    let reg = registry();
    let (p, _) = compile(
        &[Source::core("shop", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let c = &parse(
        "contract tight for shop {\n    modifies total, log\n    label start {\n        uses -\n        modifies -\n    }\n    label other {\n        uses -\n        modifies total\n    }\n}\n",
    )
    .unwrap()[0];
    let found: Vec<(Option<String>, BreachKind, u32)> = check_static(&p, c)
        .into_iter()
        .map(|b| (b.label, b.kind, b.line))
        .collect();
    assert_eq!(
        found,
        [
            // The call inside `spawn { … }` is a call of `start`
            (
                Some("start".to_string()),
                BreachKind::Uses("shop::pay".into()),
                11
            ),
            // `look` does not write `xs`, but `&mut log` counts as a write where it is passed
            (
                Some("start".to_string()),
                BreachKind::Modifies("shop::log".into()),
                9
            ),
        ]
    );
}

// @spec: contract-requires.environment contract-invariant.environment
#[test]
fn conditions_see_the_module_and_requires_also_the_parameters() {
    let src = "\
save var price: int = 500
save var paid: bool = false

fn within(n: int) -> bool {
    return n <= limit()
}

fn limit() -> int {
    return 100
}

label start {
    let n = @shop::ask_amount(0)
    call pay(n)
}

label pay(cost: int) {
    @shop::pay(cost)
    paid = true
}
";
    let (report, rules, _, _) = check_flow(
        src,
        "contract flow for shop {\n    invariant !paid || within(price - 400)\n    label pay {\n        requires within(cost) && price == 500\n    }\n    input shop::ask_amount = 7\n    input shop::ask_amount = 300\n}\n",
        true,
    );
    // Both call a `fn` of the module and read its variable `price`; `requires` reads the parameter too
    let found = broken(&report, &rules);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, RuleKind::Requires);
    assert_eq!(found[0].3, [Value::Int(300)]);
}

const JOINING: &str = "\
label start {
    call choose()
    @shop::pay(1)
    end
}

label choose() {
    let a = @shop::ask_amount(0)
    if a == 1 {
        let ok = @shop::approve(0)
    }
}
";

// @spec: contract-protocol.state
#[test]
fn two_ways_to_the_same_stop_are_two_states_when_their_records_differ() {
    // Both ways wait at `pay` with the same variables; the shorter one comes first and has no `approve`
    let contract = "contract flow for shop {\n    protocol @shop::pay never after @shop::approve returns true\n    input shop::ask_amount = 0\n    input shop::ask_amount = 1\n    input shop::approve = true\n}\n";
    let (report, rules, _, _) = check_flow(JOINING, contract, true);
    let found = broken(&report, &rules);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, RuleKind::Protocol);
    assert_eq!(found[0].1, "never_after");
    assert_eq!(found[0].3[..2], [Value::Int(1), Value::Bool(true)]);
}

const WAITING: &str = "\
label start {
    loop {
        let ok = @shop::approve(0) #wait
        if ok {
            end
        }
    }
}
";

// @spec: contract-liveness.state
#[test]
fn the_number_of_answers_tells_states_apart_up_to_the_limit() {
    // Refusing comes back to the same stop with the same variables; only the count differs
    let contract = "contract flow for shop {\n    terminates within 2\n    input shop::approve = false\n    input shop::approve = true\n}\n";
    let (report, rules, _, _) = check_flow(WAITING, contract, true);
    let found = broken(&report, &rules);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, RuleKind::Terminates);
    assert_eq!(found[0].3, [Value::Bool(false), Value::Bool(false)]);
    // The search still ends: past the limit the count stays, and the states are the same again
    assert!(!report.truncated);
}

// @spec: contract-uses.sugar-calls
#[test]
fn a_call_made_from_a_plain_line_is_not_checked_by_uses() {
    let mut reg = registry();
    reg.stop::<(String,), ()>("ui::say").unwrap();
    reg.bind(yomi_core::Sugar::Plain, "ui::say").unwrap();
    let src = "label start {\n    いらっしゃい\n    @shop::pay(1)\n    end\n}\n";
    let (p, _) = compile(
        &[Source::script("shop", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let c = &parse("contract tight for shop {\n    uses shop::pay\n}\n").unwrap()[0];
    assert_eq!(check_static(&p, c), []);
    // The same command written as a call is checked
    let (p, _) = compile(
        &[Source::script(
            "shop",
            &src.replace("いらっしゃい", "@ui::say(\"いらっしゃい\")"),
        )],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let breaches = check_static(&p, c);
    assert_eq!(breaches.len(), 1, "{breaches:?}");
    assert_eq!(breaches[0].kind, BreachKind::Uses("ui::say".into()));
}

/// The rules of `contract` never tried when `FLOW` (or `src`) is explored with `config`, as (kind, index in the kind).
fn untried(src: &str, contract: &str, config: &ExploreConfig) -> Vec<(RuleKind, usize)> {
    let reg = registry();
    let (p, _) = compile(
        &[Source::script("shop", src)],
        &reg,
        &CompileOptions::default(),
    )
    .unwrap();
    let contracts = parse(contract).unwrap();
    assert_eq!(validate(&p, &reg, &contracts[0]), []);
    let inputs = input_values(&p, &reg, &contracts);
    let mut inner = Nothing;
    let mut host = ContractHost::new(&p, &reg, &contracts, inputs, &mut inner);
    let report = explore_with(&p, &reg, config, &mut host).unwrap();
    host.untried(&report)
        .into_iter()
        .map(|i| (host.rules()[i].kind, host.rules()[i].index))
        .collect()
}

/// A search that goes on after a broken rule.
fn whole() -> ExploreConfig {
    let mut config = ExploreConfig::default();
    config.stop_on_violation = false;
    config
}

// @spec: contract-untried.when-tried contract-untried.returns contract-untried.not-covered
#[test]
fn rules_that_no_path_puts_to_the_test_are_untried() {
    // Only `ask_amount` and `pay` are met: `review` is never entered
    let rules = "\
contract flow for shop {
    invariant amount >= 0
    ensures paid
    label review {
        requires n > 100
    }
    label pay {
        requires price > 0
    }
    protocol shop::ask_amount before shop::approve
    protocol shop::ask_amount before shop::pay
    protocol shop::approve at most 1
    protocol shop::approve at most 0
    protocol shop::pay at most 1
    protocol shop::approve never after shop::pay
    protocol shop::ask_amount never after shop::approve
    protocol shop::ask_amount never after shop::pay
    protocol shop::ask_amount returns 7 at most 1
    protocol shop::ask_amount returns 5 at most 1
    protocol shop::pay eventually
    protocol shop::approve leads to shop::pay
    protocol shop::ask_amount leads to shop::pay
    reach pay
    terminates within 9
    can always end
    input shop::ask_amount = 5
    input shop::approve = true
}
";
    let protocol = |i| (RuleKind::Protocol, i);
    let wanted = vec![
        (RuleKind::Requires, 0),
        protocol(0),
        protocol(2),
        protocol(5),
        protocol(6),
        protocol(8),
        protocol(11),
    ];
    assert_eq!(untried(FLOW, rules, &whole()), wanted);
    let mut deep = whole();
    deep.strategy = yomi_core::tools::explore::SearchStrategy::IterativeDeepening;
    assert_eq!(untried(FLOW, rules, &deep), wanted);
    // With an amount to review, every one is tried but the answer that is never given
    let allowed = rules.replace("approve at most 0", "approve at most 2");
    let more = allowed.replace(
        "    input shop::approve = true\n",
        "    input shop::ask_amount = 500\n    input shop::approve = true\n",
    );
    assert_eq!(untried(FLOW, &more, &whole()), [protocol(8)]);
}

// @spec: contract-untried.when-tried contract-protocol.state
#[test]
fn leads_to_is_tried_only_by_a_path_that_stops_there_and_ends() {
    // The path that stops at `approve` never ends, the one that ends does not stop there
    let src = "\
label start {
    let a = @shop::ask_amount(0)
    if a == 1 {
        @shop::approve(1)
        loop {
            @shop::pay(1)
        }
    }
    end
}
";
    let contract = "\
contract flow for shop {
    protocol shop::approve leads to shop::pay
    protocol shop::ask_amount leads to shop::pay
    input shop::ask_amount = 0
    input shop::ask_amount = 1
    input shop::approve = true
}
";
    // The second is broken by the path that ends, so it is tried
    assert_eq!(untried(src, contract, &whole()), [(RuleKind::Protocol, 0)]);
    // One that ends after both is enough
    let ends = src.replace(
        "        loop {\n            @shop::pay(1)\n        }\n",
        "        @shop::pay(1)\n",
    );
    assert_eq!(untried(&ends, contract, &whole()), []);
}

// @spec: contract-untried.broken contract-untried.halted
#[test]
fn a_broken_rule_is_tried_and_hides_the_others_of_that_state() {
    let contract = "\
contract flow for shop {
    invariant amount == 0
    ensures paid
    protocol shop::pay at most 1
    input shop::ask_amount = 5
}
";
    assert_eq!(
        untried(FLOW, contract, &whole()),
        [(RuleKind::Ensures, 0), (RuleKind::Protocol, 0)]
    );
    // Stopped at the first broken rule: nothing is said about the rest
    let mut first = whole();
    first.stop_on_violation = true;
    assert_eq!(untried(FLOW, contract, &first), []);
}
