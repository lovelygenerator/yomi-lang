//! Runs the approval flows (`examples/approval/`) through the host example (`examples/approval_runs.rs`).
//!
//! If the script is missing (a public repository exported with only the crate), it finishes without checking anything.

#[expect(dead_code)]
#[path = "../examples/approval_runs.rs"]
mod approval_runs;

#[test]
fn requests_end_by_approval_or_time_limit() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/approval/approval.script.yomi");
    let Ok(source) = std::fs::read_to_string(path) else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let states = approval_runs::run(&source, dir.path()).unwrap();
    assert_eq!(states, ["req-1: Ended", "req-2: Ended", "req-3: Ended"]);
    assert!(dir.path().join("runs").exists());
}
