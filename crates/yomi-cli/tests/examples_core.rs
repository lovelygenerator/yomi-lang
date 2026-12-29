//! Runs the samples of the core language in `examples/core/`: each directory's `main.yomi` passes `yomi check` without
//! warnings and `yomi fmt --check`, and `yomi run` (with no input) prints the directory's `expected.txt`.
//!
//! If `examples/core/` is missing (such as when only the package is extracted), it finishes without checking anything.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn samples() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/core");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .map(|e| e.unwrap().path())
        .filter(|p| p.join("main.yomi").is_file())
        .collect();
    out.sort();
    out
}

fn yomi(args: &[&str], dir: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .current_dir(dir)
        .env("YOMI_CLI_LANG", "en")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn core_samples_check_format_and_run_as_expected() {
    for dir in samples() {
        let name = dir.display().to_string();
        let check = yomi(&["check", "main.yomi"], &dir);
        let text = String::from_utf8_lossy(&check.stdout).to_string()
            + &String::from_utf8_lossy(&check.stderr);
        assert!(check.status.success(), "{name}: {text}");
        assert!(!text.contains("warning"), "{name}: {text}");

        let fmt = yomi(&["fmt", "--check", "."], &dir);
        assert!(
            fmt.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&fmt.stdout)
        );

        let run = yomi(&["run", "main.yomi"], &dir);
        assert!(
            run.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        let expected = std::fs::read_to_string(dir.join("expected.txt")).unwrap();
        assert_eq!(String::from_utf8_lossy(&run.stdout), expected, "{name}");
    }
}
