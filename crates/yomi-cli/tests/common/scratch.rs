//! Working directories for the tests.
//!
//! Each test process works under `<temp>/yomi-cli-tests/<pid>` and holds a lock on `<pid>.lock` until it exits. A process
//! starting later removes the directories whose lock it can take (their process has ended), so the directories of earlier
//! runs do not pile up.

#![allow(
    dead_code,
    reason = "テストの実行ファイルごとに、使う部分が違う（expect にすると、全部を使う実行ファイルで外れる）"
)]

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

fn root() -> &'static Path {
    static ROOT: OnceLock<(PathBuf, File)> = OnceLock::new();
    let (dir, _lock) = ROOT.get_or_init(|| {
        let base = std::env::temp_dir().join("yomi-cli-tests");
        fs::create_dir_all(&base).unwrap();
        remove_ended(&base);
        let pid = std::process::id();
        // The lock is taken before the directory is made, so another process never removes a directory in use
        let lock = File::create(base.join(format!("{pid}.lock"))).unwrap();
        lock.lock().unwrap();
        let dir = base.join(pid.to_string());
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        (dir, lock)
    });
    dir
}

/// Removes the directories of the processes that have ended.
fn remove_ended(base: &Path) {
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "lock") {
            continue;
        }
        let Ok(file) = File::open(&path) else {
            continue;
        };
        if file.try_lock().is_ok() {
            let _ = fs::remove_dir_all(path.with_extension(""));
            drop(file);
            let _ = fs::remove_file(&path);
        }
    }
}

/// The working directory `name` of this process (the same one on every call).
pub fn scratch(name: &str) -> PathBuf {
    let dir = root().join(name);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// The path of a copy of `tests/fixtures/<name>` in a directory of its own (because all `.yomi` in the directory of the
/// entry file are read as modules). The same path on every call.
pub fn fixture(name: &str) -> PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let to = scratch(&format!("fixture-{name}")).join(name);
    // Tests using the same sample run in parallel. Only one of them may put the file there, and it is renamed into place,
    // so that no test sees a partial file or a file being replaced
    static CREATING: Mutex<()> = Mutex::new(());
    let _guard = CREATING.lock().unwrap_or_else(|e| e.into_inner());
    if !to.exists() {
        let tmp = root().join(format!("fixture-{name}.tmp"));
        fs::copy(&from, &tmp).unwrap();
        fs::rename(&tmp, &to).unwrap();
    }
    to
}

/// How the CLI shows `path` in diagnostics and reports: `/` as the separator on every OS.
pub fn shown(path: &Path) -> String {
    path.display()
        .to_string()
        .replace(std::path::MAIN_SEPARATOR, "/")
}
