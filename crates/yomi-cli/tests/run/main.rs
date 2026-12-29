//! Integration tests that run `yomi run` as an actual command.

#[path = "../common/scratch.rs"]
mod common;
use common::{fixture, scratch, shown};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The result of running.
struct Output {
    stdout: String,
    stderr: String,
    code: i32,
}

/// Runs `yomi <args>` with standard input.
fn yomi(args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .env_remove("YOMI_CLI_LANG")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    Output {
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
        code: out.status.code().unwrap(),
    }
}

/// Runs a script file with a given language.
fn run(lang: &str, script: &str, extra: &[&str], stdin: &str) -> Output {
    let path = fixture(script);
    let mut args = vec!["--lang", lang, "run", path.to_str().unwrap()];
    args.extend_from_slice(extra);
    yomi(&args, stdin)
}

mod assign_ids;
mod auto;
mod basic;
mod build;
mod dap_cmd;
mod debug_cmd;
mod decls;
mod event;
mod log;
mod multi_module;
mod persistence;
mod reload;
mod sketch;
mod start_args;
mod test_cmd;
mod texts;
mod ui;

use decls::*;
use texts::*;
