//! Isolated execution of scripts. Starts itself as a child process (`yomi run --auto`, `yomi test --json` or
//! `yomi verify --json`) and limits
//! time, output and memory.
//!
//! The core has no time limit (only the limit on the number of steps per `run`), so stopping it is done on the parent
//! side.

#![cfg_attr(
    not(test),
    expect(
        clippy::disallowed_methods,
        reason = "writes into a new temporary directory and starts `yomi` itself"
    )
)]

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

/// Limits of isolated execution.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Execution time. When exceeded, the child process is killed.
    pub timeout: Duration,
    /// The total size of scripts and input (bytes).
    pub max_input_bytes: usize,
    /// The size of each of standard output and standard error (bytes). The excess is discarded.
    pub max_output_bytes: usize,
    /// The memory of the child process (KiB). The virtual address space on unix, the commit limit on Windows.
    pub memory_kib: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            timeout: Duration::from_secs(5),
            max_input_bytes: 1 << 20,
            max_output_bytes: 1 << 20,
            memory_kib: 1 << 20,
        }
    }
}

/// The settings of an exploration (`yomi test --json`).
#[derive(Debug, Clone)]
pub struct TestArgs {
    /// The number of random seeds to explore (`0..seeds`).
    pub seeds: u64,
    /// The upper bound of the number of states to visit.
    pub max_states: usize,
    /// The upper bound of the cost of one `run`.
    pub max_cost: Option<u64>,
    /// The data of events to try at `event::wait` (name and data; each becomes `--event name=data`).
    pub events: Vec<(String, String)>,
    /// The contents of a declaration file (`--decls`).
    pub decls: Option<String>,
    /// Answers to try at the host's stop commands (command name and JSON; each becomes `--answer name=json`).
    pub answers: Vec<(String, String)>,
    /// The number of frames (`--frames`).
    pub frames: Option<usize>,
    /// The candidates for the arguments of each frame, each a JSON array (`--frame-arg`).
    pub frame_args: Vec<String>,
    /// Runs only the `#[test]` fns and labels whose path contains this (`--filter`).
    pub filter: Option<String>,
    /// The recordings for `play::recorded`: the name and the text.
    pub recordings: Vec<(String, String)>,
    /// `--orders` (`all` or `stopped`).
    pub orders: String,
}

/// The settings of a contract check (`yomi verify --json`).
#[derive(Debug, Clone)]
pub struct VerifyArgs {
    /// The contract files: the path relative to the temporary directory (ending in `.contract.yomi`) and the text.
    pub contracts: Vec<(String, String)>,
    /// The number of random seeds to explore (`0..seeds`).
    pub seeds: u64,
    /// The upper bound of the number of states to visit.
    pub max_states: usize,
    /// The upper bound of the number of answers on one path (0 for no limit).
    pub max_depth: usize,
    /// The upper bound of the cost of one `run`.
    pub max_cost: Option<u64>,
    /// The data of events to try at `event::wait` (each becomes `--event name=data`).
    pub events: Vec<(String, String)>,
    /// The contents of a declaration file (`--decls`).
    pub decls: Option<String>,
    /// Answers to try at the host's stop commands (each becomes `--answer name=json`).
    pub answers: Vec<(String, String)>,
    /// Goes on after the first broken invariant (`--all`).
    pub all: bool,
    /// `--search` (`bfs` or `iddfs`).
    pub search: String,
    /// `--jobs`.
    pub jobs: u64,
    /// `--fuzz-runs`.
    pub fuzz_runs: usize,
    /// `--orders` (`all` or `stopped`).
    pub orders: String,
}

/// A request to run.
#[derive(Debug, Clone)]
pub struct Request {
    /// Modules (names and sources). The one named `entry` is the entry file.
    pub modules: Vec<(String, String)>,
    /// The DSL of the modules that are not in the core language (written as `name.<dsl>.yomi`; the others as `name.yomi`):
    /// `script`, or the name of a dialect.
    pub dsls: Vec<(String, String)>,
    /// The name of the module of the entry file (`main` for scripts passed as text).
    pub entry: String,
    /// What to feed to standard input (responses to choices and input).
    pub input: String,
    /// The random seed.
    pub seed: Option<u64>,
    /// The label to start from (the same as `yomi run --start`).
    pub start: Option<String>,
    /// The arguments of the start label, as JSON (the same as `yomi run --arg`).
    pub args: Vec<String>,
    /// Explore the branches (`yomi test --json`) instead of running with `--auto`. `input` and `seed` are not used.
    pub test: Option<TestArgs>,
    /// Check contracts (`yomi verify --json`) instead of running with `--auto`. `input` and `seed` are not used.
    pub verify: Option<VerifyArgs>,
    /// A job of the play tools (the hidden `mcp-play` subcommand; the job is `input`).
    pub play: Option<PlayArgs>,
    /// The settings of the project written to the child's `yomi.toml`.
    pub settings: crate::project::SandboxSettings,
}

/// The settings of a play job.
#[derive(Debug, Clone)]
pub struct PlayArgs {
    /// The declaration file (its text).
    pub decls: Option<String>,
    /// The display language of the server, for the messages of the child process.
    pub lang: String,
}

/// The result of running.
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    /// Standard output.
    pub stdout: String,
    /// Standard error.
    pub stderr: String,
    /// The exit code (`None` when it was killed for timing out or ended by a signal).
    pub exit_code: Option<i32>,
    /// Whether it was killed for timing out.
    pub timed_out: bool,
    /// Whether the output exceeded the limit and the rest was discarded.
    pub truncated: bool,
}

/// An error from validating a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Invalid {
    /// The total of scripts and input is too large.
    TooLarge { limit: usize },
    /// A module name cannot be used.
    ModuleName(String),
    /// There is no entry file (`main`).
    NoEntry,
    /// A contract name cannot be used.
    ContractName(String),
    /// Two modules have the same name.
    Duplicate(String),
}

/// Checks a module name (in the form `a::b`; each part is alphanumerics and `_`).
pub fn valid_module_name(name: &str) -> bool {
    !name.is_empty()
        && name.split("::").all(|part| {
            !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// Checks the relative path of a contract file (`a/b.contract.yomi`; each directory is alphanumerics, `_` and `-`).
fn valid_contract_path(path: &str) -> bool {
    let Some(stem) = path.strip_suffix(CONTRACT_EXT) else {
        return false;
    };
    let ok = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    stem.split('/').all(ok)
}

/// The extension of contract files.
pub const CONTRACT_EXT: &str = ".contract.yomi";

/// Validates a request.
pub fn validate(request: &Request, limits: &Limits) -> Result<(), Invalid> {
    let decls = request
        .test
        .as_ref()
        .and_then(|t| t.decls.as_ref())
        .or(request.play.as_ref().and_then(|p| p.decls.as_ref()))
        .or(request.verify.as_ref().and_then(|v| v.decls.as_ref()))
        .map_or(0, String::len);
    let contracts: usize = request
        .verify
        .iter()
        .flat_map(|v| &v.contracts)
        .map(|(_, s)| s.len())
        .sum();
    let total: usize = request.modules.iter().map(|(_, s)| s.len()).sum::<usize>()
        + request.input.len()
        + decls
        + contracts;
    if total > limits.max_input_bytes {
        return Err(Invalid::TooLarge {
            limit: limits.max_input_bytes,
        });
    }
    let mut seen = std::collections::BTreeSet::new();
    for (name, _) in &request.modules {
        if !valid_module_name(name) {
            return Err(Invalid::ModuleName(name.clone()));
        }
        if !seen.insert(name.as_str()) {
            return Err(Invalid::Duplicate(name.clone()));
        }
    }
    if !seen.contains(request.entry.as_str()) {
        return Err(Invalid::NoEntry);
    }
    let mut files = std::collections::BTreeSet::new();
    for (path, _) in request.verify.iter().flat_map(|v| &v.contracts) {
        if !valid_contract_path(path) || !files.insert(path.as_str()) {
            return Err(Invalid::ContractName(path.clone()));
        }
    }
    Ok(())
}

/// The output read (up to the limit), and whether anything beyond the limit was discarded.
type Captured = std::sync::Arc<std::sync::Mutex<(Vec<u8>, bool)>>;

/// Reads output up to the limit. Anything beyond the limit is read and discarded (so the child process does not block).
///
/// What is read is put into `captured` right away. Even if cut off by a timeout before finishing, the output so far can be
/// returned.
async fn read_capped<R: tokio::io::AsyncRead + Unpin>(
    mut reader: R,
    max: usize,
    captured: Captured,
) {
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                let mut guard = captured.lock().unwrap_or_else(|e| e.into_inner());
                let room = max.saturating_sub(guard.0.len());
                if n > room {
                    guard.1 = true;
                }
                guard.0.extend_from_slice(&buf[..n.min(room)]);
            }
        }
    }
}

/// After killing, even if grandchild processes keep holding the output pipes, give up after waiting this long.
const DRAIN_GRACE: Duration = Duration::from_millis(500);

/// The relative path of a module's file (`story/ch1.yomi`, or `story/ch1.script.yomi` for a script).
fn file_of(request: &Request, module: &str) -> String {
    let path = module.replace("::", "/");
    match request.dsls.iter().find(|(m, _)| m == module) {
        Some((_, dsl)) => format!("{path}.{dsl}.yomi"),
        None => format!("{path}.yomi"),
    }
}

/// Runs scripts in isolation. Validate the request first with [`validate`].
pub async fn run(exe: &Path, request: &Request, limits: &Limits) -> std::io::Result<Outcome> {
    let dir = tempfile::tempdir()?;
    for (name, source) in &request.modules {
        let path = dir.path().join(file_of(request, name));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, source)?;
    }

    // The child finds this `yomi.toml` first, so it neither searches above the temporary directory nor misses the
    // project's settings
    std::fs::write(
        dir.path().join(crate::project::FILE_NAME),
        request.settings.to_toml(),
    )?;

    // Not a `.yomi` file, so it cannot be taken for a module
    const DECLS_FILE: &str = "decls.json";
    let entry_file = file_of(request, &request.entry);
    let mut cmd = Command::new(exe);
    cmd.env_clear();
    match (&request.test, &request.verify, &request.play) {
        (_, Some(v), None) => {
            for (path, source) in &v.contracts {
                let path = dir.path().join(path);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&path, source)?;
            }
            cmd.arg("verify")
                .arg(&entry_file)
                .arg("--json")
                .arg("--seeds")
                .arg(v.seeds.to_string())
                .arg("--max-states")
                .arg(v.max_states.to_string())
                .arg("--max-depth")
                .arg(v.max_depth.to_string());
            if let Some(steps) = v.max_cost {
                cmd.arg("--max-cost").arg(steps.to_string());
            }
            for (name, data) in &v.events {
                cmd.arg("--event").arg(format!("{name}={data}"));
            }
            if let Some(decls) = &v.decls {
                std::fs::write(dir.path().join(DECLS_FILE), decls)?;
                cmd.arg("--decls").arg(DECLS_FILE);
            }
            for (name, value) in &v.answers {
                cmd.arg("--answer").arg(format!("{name}={value}"));
            }
            if v.all {
                cmd.arg("--all");
            }
            cmd.arg("--search")
                .arg(&v.search)
                .arg("--jobs")
                .arg(v.jobs.to_string())
                .arg("--fuzz-runs")
                .arg(v.fuzz_runs.to_string())
                .arg("--orders")
                .arg(&v.orders);
        }
        (_, _, Some(p)) => {
            cmd.arg("mcp-play").arg(&entry_file);
            if let Some(decls) = &p.decls {
                std::fs::write(dir.path().join(DECLS_FILE), decls)?;
                cmd.arg("--decls").arg(DECLS_FILE);
            }
            cmd.env("YOMI_CLI_LANG", &p.lang);
        }
        (None, None, None) => {
            cmd.arg("run").arg(&entry_file).arg("--auto");
        }
        (Some(t), None, None) => {
            cmd.arg("test")
                .arg(&entry_file)
                .arg("--json")
                .arg("--seeds")
                .arg(t.seeds.to_string())
                .arg("--max-states")
                .arg(t.max_states.to_string())
                .arg("--orders")
                .arg(&t.orders);
            if let Some(steps) = t.max_cost {
                cmd.arg("--max-cost").arg(steps.to_string());
            }
            for (name, data) in &t.events {
                cmd.arg("--event").arg(format!("{name}={data}"));
            }
            if let Some(decls) = &t.decls {
                std::fs::write(dir.path().join(DECLS_FILE), decls)?;
                cmd.arg("--decls").arg(DECLS_FILE);
            }
            for (name, value) in &t.answers {
                cmd.arg("--answer").arg(format!("{name}={value}"));
            }
            if let Some(n) = t.frames {
                cmd.arg("--frames").arg(n.to_string());
            }
            for a in &t.frame_args {
                cmd.arg(format!("--frame-arg={a}"));
            }
            for (name, text) in &t.recordings {
                let file = dir
                    .path()
                    .join(crate::commands::testcmd::RECORDINGS_DIR)
                    .join(format!("{name}.json"));
                if let Some(parent) = file.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(file, text)?;
            }
            if let Some(filter) = &t.filter {
                cmd.arg("--filter").arg(filter);
            }
        }
    }
    cmd.arg("--root").arg(".");
    if request.test.is_none()
        && request.verify.is_none()
        && request.play.is_none()
        && let Some(seed) = request.seed
    {
        cmd.arg("--seed").arg(seed.to_string());
    }
    if request.play.is_none()
        && let Some(start) = &request.start
    {
        cmd.arg("--start").arg(start);
    }
    if request.play.is_none() {
        for a in &request.args {
            cmd.arg(format!("--arg={a}"));
        }
    }
    cmd.current_dir(dir.path());
    let outcome = spawn_and_wait(&mut cmd, request.input.clone(), limits).await;
    drop(dir);
    outcome
}

/// Runs `yomi <args>` in `cwd` with the limits of `limits`, keeping the environment empty (for `runs_*`, which work on a
/// store on this machine, not in a temporary directory).
#[cfg(feature = "runs")]
pub async fn run_in(
    exe: &Path,
    args: &[String],
    cwd: &Path,
    limits: &Limits,
) -> std::io::Result<Outcome> {
    let mut cmd = Command::new(exe);
    cmd.env_clear().args(args).current_dir(cwd);
    spawn_and_wait(&mut cmd, String::new(), limits).await
}

async fn spawn_and_wait(
    cmd: &mut Command,
    input: String,
    limits: &Limits,
) -> std::io::Result<Outcome> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let (mut child, guard) = job_limits::Limits::new()
        .process_memory(limits.memory_kib.saturating_mul(1024))
        .spawn_tokio(cmd)?;

    let mut stdin = child.stdin.take();
    let input = input.into_bytes();
    let feed = tokio::spawn(async move {
        if let Some(stdin) = stdin.as_mut() {
            // Ignore write failures when the child has already exited and closed
            let _ = stdin.write_all(&input).await;
            let _ = stdin.shutdown().await;
        }
    });
    let max = limits.max_output_bytes;
    let out_buf = Captured::default();
    let err_buf = Captured::default();
    let mut readers = Vec::new();
    if let Some(r) = child.stdout.take() {
        readers.push(tokio::spawn(read_capped(r, max, out_buf.clone())));
    }
    if let Some(r) = child.stderr.take() {
        readers.push(tokio::spawn(read_capped(r, max, err_buf.clone())));
    }

    let mut outcome = Outcome::default();
    match tokio::time::timeout(limits.timeout, child.wait()).await {
        Ok(status) => outcome.exit_code = status?.code(),
        Err(_) => {
            outcome.timed_out = true;
            let _ = child.kill().await;
        }
    }
    // Clean up before finishing reading, so grandchild processes do not keep holding the output pipes
    drop(guard);
    feed.abort();
    for reader in readers {
        let abort = reader.abort_handle();
        if tokio::time::timeout(DRAIN_GRACE, reader).await.is_err() {
            abort.abort();
        }
    }
    let take = |c: &Captured| {
        let guard = c.lock().unwrap_or_else(|e| e.into_inner());
        (String::from_utf8_lossy(&guard.0).into_owned(), guard.1)
    };
    let (out, out_cut) = take(&out_buf);
    let (err, err_cut) = take(&err_buf);
    outcome.stdout = out;
    outcome.stderr = err;
    outcome.truncated = out_cut || err_cut;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(modules: &[(&str, &str)]) -> Request {
        Request {
            modules: modules
                .iter()
                .map(|(n, s)| (n.to_string(), s.to_string()))
                .collect(),
            entry: "main".into(),
            dsls: Vec::new(),
            input: String::new(),
            seed: None,
            start: None,
            args: Vec::new(),
            test: None,
            verify: None,
            play: None,
            settings: Default::default(),
        }
    }

    #[test]
    fn contract_paths_stay_inside_the_directory() {
        assert!(valid_contract_path("rules.contract.yomi"));
        assert!(valid_contract_path("flows/check-out.contract.yomi"));
        for bad in [
            "../x.contract.yomi",
            "/x.contract.yomi",
            "a//b.contract.yomi",
            "x.yomi",
            ".contract.yomi",
            "a\\b.contract.yomi",
        ] {
            assert!(!valid_contract_path(bad), "{bad}");
        }
    }

    #[test]
    fn module_names_must_be_identifiers_separated_by_double_colon() {
        for ok in ["main", "story::ch1", "a_1"] {
            assert!(valid_module_name(ok), "{ok}");
        }
        for bad in ["", "..", "a/b", "a::", "::a", "a b", "../x", "日本"] {
            assert!(!valid_module_name(bad), "{bad}");
        }
    }

    #[test]
    fn request_validation_checks_size_names_duplicates_and_entry_file() {
        let limits = Limits {
            max_input_bytes: 10,
            ..Limits::default()
        };
        assert_eq!(validate(&request(&[("main", "x")]), &limits), Ok(()));
        assert_eq!(
            validate(&request(&[("main", "0123456789ab")]), &limits),
            Err(Invalid::TooLarge { limit: 10 })
        );
        assert_eq!(
            validate(&request(&[("main", ""), ("../x", "")]), &limits),
            Err(Invalid::ModuleName("../x".into()))
        );
        assert_eq!(
            validate(&request(&[("main", ""), ("main", "")]), &limits),
            Err(Invalid::Duplicate("main".into()))
        );
        assert_eq!(
            validate(&request(&[("other", "")]), &limits),
            Err(Invalid::NoEntry)
        );
    }

    #[tokio::test]
    async fn output_over_limit_is_truncated_without_blocking_child() {
        let data = vec![b'a'; 100_000];
        let captured = Captured::default();
        read_capped(&data[..], 1000, captured.clone()).await;
        let guard = captured.lock().unwrap();
        assert!(guard.1);
        assert_eq!(guard.0.len(), 1000);
    }
}

#[cfg(all(test, unix))]
mod unix_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// Makes an sh script that ignores its arguments and runs `body`.
    fn fake_exe(dir: &Path, body: &str) -> std::path::PathBuf {
        let path = dir.join("fake-yomi");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn main_only() -> Request {
        Request {
            modules: vec![("main".into(), String::new())],
            entry: "main".into(),
            dsls: Vec::new(),
            input: "abc\n".into(),
            seed: None,
            start: None,
            args: Vec::new(),
            test: None,
            verify: None,
            play: None,
            settings: Default::default(),
        }
    }

    #[tokio::test]
    async fn child_process_over_time_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let exe = fake_exe(dir.path(), "/bin/sleep 30");
        let limits = Limits {
            timeout: Duration::from_millis(300),
            ..Limits::default()
        };
        let started = std::time::Instant::now();
        let out = run(&exe, &main_only(), &limits).await.unwrap();
        assert!(out.timed_out);
        assert_eq!(out.exit_code, None);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn output_is_cut_at_limit_and_stdin_and_exit_code_are_passed() {
        let dir = tempfile::tempdir().unwrap();
        let exe = fake_exe(
            dir.path(),
            "read line; echo \"got:$line\"; /usr/bin/head -c 100000 /dev/zero | /usr/bin/tr '\\0' a; exit 3",
        );
        let limits = Limits {
            max_output_bytes: 1000,
            ..Limits::default()
        };
        let out = run(&exe, &main_only(), &limits).await.unwrap();
        assert!(out.stdout.starts_with("got:abc\n"), "{:?}", out.stdout);
        assert_eq!(out.stdout.len(), 1000);
        assert!(out.truncated);
        assert_eq!(out.exit_code, Some(3));
        assert!(!out.timed_out);
    }

    #[tokio::test]
    async fn child_environment_is_empty_and_working_directory_is_scripts_temp_dir() {
        let dir = tempfile::tempdir().unwrap();
        let exe = fake_exe(dir.path(), "/usr/bin/env | /usr/bin/wc -l; ls main.yomi");
        let out = run(&exe, &main_only(), &Limits::default()).await.unwrap();
        let mut lines = out.stdout.lines();
        let env_count: u32 = lines.next().unwrap().trim().parse().unwrap();
        // Only what sh adds, such as PWD (the parent's environment variables are not passed)
        assert!(env_count <= 4, "{env_count}");
        assert_eq!(lines.next(), Some("main.yomi"));
    }
}
