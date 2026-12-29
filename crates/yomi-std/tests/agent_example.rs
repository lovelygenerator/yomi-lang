//! Runs the AI agent (`examples/agent/`) through the host example (`examples/agent.rs`).
//!
//! If the script is missing (a public repository exported with only the crate), the tests that need it finish without
//! checking anything.

use std::time::Duration;

use yomi_core::{InterruptHandle, Vm, VmConfig, VmErrorKind};

#[expect(dead_code)]
#[path = "../examples/agent.rs"]
mod agent;

fn transcript(approval: Option<(&str, &str)>) -> Option<agent::Transcript> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/agent/agent.script.yomi");
    let source = std::fs::read_to_string(path).ok()?;
    let reg = agent::registry().unwrap();
    let program = agent::compile_agent(&source, &reg).unwrap();
    Some(
        agent::run(
            &program,
            &reg,
            "天気を調べて知らせて",
            approval,
            Duration::from_secs(5),
        )
        .unwrap(),
    )
}

#[test]
fn approved_message_is_sent() {
    let Some(t) = transcript(Some(("approve", ""))) else {
        return;
    };
    assert_eq!(
        t.tools,
        ["tool::search: 来週の東京の天気", "tool::calc: 3 * 1200"]
    );
    assert_eq!(t.sent.len(), 1);
    assert_eq!(t.said.len(), 2);
    assert!(t.said[1].contains("知らせました"));
}

#[test]
fn rejected_or_timed_out_message_is_not_sent() {
    for approval in [Some(("reject", "宛先が違う")), None] {
        let Some(t) = transcript(approval) else {
            return;
        };
        assert!(t.sent.is_empty());
        assert_eq!(t.said.len(), 2);
        assert!(t.said[1].contains("取りやめました"));
    }
}

#[test]
fn watchdog_interrupts_a_run_that_does_not_stop() {
    let reg = agent::registry().unwrap();
    let program = agent::compile_agent(
        "label start {\n    let mut n = 0\n    while true {\n        n += 1\n    }\n}\n",
        &reg,
    )
    .unwrap();
    let handle = InterruptHandle::new();
    let config = VmConfig::default()
        .interrupt(handle.clone())
        .max_cost_per_run(None);
    let mut vm = Vm::new(&program, &reg, config).unwrap();
    let err = agent::run_with_deadline(&mut vm, &handle, Duration::from_millis(50)).unwrap_err();
    assert_eq!(err.kind, VmErrorKind::Interrupted);
    assert!(!handle.is_interrupted());
}
