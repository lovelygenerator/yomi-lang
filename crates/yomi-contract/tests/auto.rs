//! Answers made from the types of stop commands and the literals of the scripts.

use yomi_contract::{auto_answers, command_auto_answers};
use yomi_core::tools::explore::literals;
use yomi_core::{Program, Registry, Source, Ty};

const HOST: &str = r#"{
  "format": "yomi-decls",
  "version": 3,
  "packages": [ { "name": "judge", "version": 1, "depends": [] } ],
  "commands": [
    { "name": "judge::triage", "kind": "stop", "params": [], "returns": "judge::Triage" },
    { "name": "judge::pick", "kind": "stop", "params": [], "returns": "judge::Pick" },
    { "name": "judge::pair", "kind": "stop", "params": [], "returns": "(bool, judge::Severity)" }
  ],
  "variables": [],
  "types": [
    { "name": "judge::Severity", "kind": "enum", "variants": [
      { "name": "Blocker", "fields": [] }, { "name": "Minor", "fields": [] }, { "name": "Fine", "fields": [] } ] },
    { "name": "judge::Triage", "kind": "struct", "fields": [
      { "name": "severity", "type": "judge::Severity" },
      { "name": "confidence", "type": "int", "range": { "min": 0, "max": 100 } },
      { "name": "reason", "type": "str" } ] },
    { "name": "judge::Pick", "kind": "enum", "variants": [
      { "name": "Skip", "fields": [] },
      { "name": "Rate", "fields": [ { "type": "int" }, { "type": "bool" } ] } ] }
  ]
}"#;

const SCRIPT: &str = "\
use judge

const TRUST = 80

label start {
    let t = @judge::triage()
    if t.confidence >= TRUST {
        match t.severity {
            judge::Severity::Blocker => end
            _ => {}
        }
    }
    let p = @judge::pick()
    let q = @judge::pair()
    end
}
";

fn setup() -> (Program, Registry) {
    let mut reg = Registry::new();
    reg.add_decls(HOST).unwrap();
    let (program, _) =
        yomi_core::compile(&[Source::core("main", SCRIPT)], &reg, &Default::default()).unwrap();
    (program, reg)
}

fn triages(program: &Program, reg: &Registry) -> Vec<(String, i64, String)> {
    command_auto_answers(program, reg, "judge::triage", &literals(program))
        .iter()
        .map(|v| {
            let j: serde_json::Value = serde_json::from_str(&v.to_json()).unwrap();
            (
                j["severity"].as_str().unwrap().to_string(),
                j["confidence"].as_i64().unwrap(),
                j["reason"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

#[test]
fn structs_try_every_answer_of_every_field_starting_with_the_first_ones() {
    let (program, reg) = setup();
    let all = triages(&program, &reg);
    assert_eq!(all[0], ("Blocker".into(), 0, String::new()));
    for c in [0, 1, 79, 80, 81, 100] {
        assert!(all.iter().any(|t| t.1 == c), "{c}: {all:?}");
    }
    for s in ["Blocker", "Minor", "Fine"] {
        assert!(all.iter().any(|t| t.0 == s), "{s}: {all:?}");
    }
    assert!(all.iter().all(|t| (0..=100).contains(&t.1)), "{all:?}");
    assert!(all.len() <= 32);
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), all.len());
}

// @spec: contract-auto.combination contract-api.auto-answers
#[test]
fn pairs_of_answers_of_two_fields_fill_the_room_left() {
    let (program, reg) = setup();
    let all = triages(&program, &reg);
    for s in ["Minor", "Fine"] {
        for c in [80, 100] {
            assert!(all.iter().any(|t| t.0 == s && t.1 == c), "{s} {c}: {all:?}");
        }
    }
}

#[test]
fn every_variant_and_tuple_part_gets_its_answers() {
    let (program, reg) = setup();
    let lits = literals(&program);
    let picks: Vec<String> = command_auto_answers(&program, &reg, "judge::pick", &lits)
        .iter()
        .map(|v| v.to_json())
        .collect();
    assert_eq!(picks[0], r#""Skip""#);
    assert!(
        picks.contains(&r#"{"Rate":[80,false]}"#.to_string()),
        "{picks:?}"
    );
    assert!(
        picks.contains(&r#"{"Rate":[0,true]}"#.to_string()),
        "{picks:?}"
    );
    let ty = Ty::Tuple(
        vec![
            Ty::Bool,
            Ty::Enum("judge::Severity".into(), Vec::new().into()),
        ]
        .into(),
    );
    let pairs: Vec<String> = auto_answers(&program, &reg, &ty, &lits)
        .iter()
        .map(|v| v.to_json())
        .collect();
    assert_eq!(pairs.len(), 6, "{pairs:?}");
}
