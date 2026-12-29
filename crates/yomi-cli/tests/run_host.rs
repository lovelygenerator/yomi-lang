//! `yomi run --decls` and `yomi repl --decls`: the host's stop commands are answered by hand (section 6.3 of
//! `spec/host/06-cli/`).

use std::io::Write;
use std::process::{Command, Stdio};

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/host/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// Runs `yomi` with `input` on standard input; the exit code, standard output and standard error.
fn yomi(args: &[&str], input: &str) -> (Option<i32>, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

// @spec: cli-run.decls.stop-commands
#[test]
fn run_shows_host_commands_and_reads_their_values_as_json() {
    let main = fixture("main.script.yomi");
    let decls = fixture("game.decls.json");
    // say (unit): Enter; ask: a wrong value, then true; say ×2; mood; say; name; say
    let input = "\nyes\ntrue\n\n\n\"Happy\"\n\n\"Mio\"\n\n";
    let (code, out, err) = yomi(&["run", &main, "--decls", &decls], input);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(
        out.contains("[host] game::ask(\"買う？\") -> bool"),
        "{out}"
    );
    assert!(out.contains("[host] game::say(\"Mioさん\")"), "{out}");
    assert!(
        err.contains("cannot read 'yes' as the return value"),
        "{err}"
    );
}

// @spec: cli-run.decls.stop-commands
#[test]
fn auto_reads_only_values_and_fails_on_a_wrong_one() {
    let main = fixture("main.script.yomi");
    let decls = fixture("game.decls.json");
    let input = "false\n\"Angry\"\n\"Mio\"\n";
    let (code, out, err) = yomi(&["run", &main, "--decls", &decls, "--auto"], input);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(out.contains("[host] game::say(\"怒った\")"), "{out}");
    let (code, _, err) = yomi(&["run", &main, "--decls", &decls, "--auto"], "maybe\n");
    assert_eq!(code, Some(1));
    assert!(err.contains("'maybe'"), "{err}");
    let (code, _, err) = yomi(&["run", &main, "--decls", &decls, "--auto"], "");
    assert_eq!(code, Some(1));
    assert!(err.contains("the input ended"), "{err}");
}

#[test]
fn repl_uses_host_commands_without_a_script() {
    let decls = fixture("game.decls.json");
    let input = "use game\nlet a = @game::ask(\"ok?\")\n3\nfalse\na\n";
    let (code, out, err) = yomi(&["repl", "--decls", &decls], input);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(out.contains("a = false"), "{out}");
    assert!(err.contains("cannot read '3'"), "{err}");
}

#[test]
fn run_takes_the_declaration_file_from_the_project_file() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["main.script.yomi", "game.decls.json"] {
        std::fs::copy(fixture(name), dir.path().join(name)).unwrap();
    }
    std::fs::write(
        dir.path().join("yomi.toml"),
        "[project]\nname = \"game\"\nversion = \"0.1.0\"\n[modules]\nentry = \"main.script.yomi\"\n[host]\ndecls = \"game.decls.json\"\n",
    )
    .unwrap();
    let manifest = dir.path().join("yomi.toml");
    let input = "false\n\"Happy\"\n\"Mio\"\n";
    let (code, out, err) = yomi(
        &[
            "run",
            "--auto",
            "--manifest-path",
            manifest.to_str().unwrap(),
        ],
        input,
    );
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(out.contains("[host] game::say(\"笑った\")"), "{out}");
}
