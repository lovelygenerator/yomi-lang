//! `yomi run`: what `:reload` and a compiled program refuse, the clock of the waits, a declaration file's other
//! commands, and a store that cannot be opened.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

const TWO_LINES: &str = "label start {\n    一行目\n    二行目\n}\n";

fn fixture(name: &str) -> String {
    format!("{}/tests/fixtures/host/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// Runs `yomi` in `dir` with `input` on standard input; the exit code, standard output and standard error.
fn yomi(dir: &Path, args: &[&str], input: &str) -> (Option<i32>, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // The process may end before it has read everything
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let out = child.wait_with_output().unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, source) in files {
        std::fs::write(dir.path().join(name), source).unwrap();
    }
    dir
}

// @spec: cli-run.reload.after-end cli-run.reload.back cli-run.commands.reload-no-args
#[test]
fn reload_is_read_at_any_stop_point_drops_the_way_back_and_is_not_read_after_the_end() {
    let dir = project(&[("a.script.yomi", TWO_LINES)]);
    let (code, out, err) = yomi(dir.path(), &["run", "a.script.yomi"], "\n\n:reload\n");
    assert_eq!(code, Some(0));
    assert_eq!(out, "一行目\n二行目\n(end)\n");
    assert_eq!(err, "");

    let (code, out, err) = yomi(
        dir.path(),
        &["run", "a.script.yomi"],
        "\n:reload\n:back\n\n",
    );
    assert_eq!(code, Some(0));
    assert_eq!(
        out,
        "一行目\n二行目\n二行目\nthere is no previous stop point\n(end)\n"
    );
    assert_eq!(err, "[reload] reloaded (stop point found by hash)\n");

    let (_, out, err) = yomi(
        dir.path(),
        &["run", "a.script.yomi"],
        ":repl\n:reload\n:exit\n\n\n",
    );
    assert_eq!(out.lines().last(), Some("(end)"), "{out}");
    assert!(err.contains("unknown command: :reload"), "{err}");
    assert!(!err.contains("[reload]"), "{err}");

    // A stop point that reads a value takes the command as the others do
    let ask = "use std::input\n\nlabel start {\n    let name = @input::text(\"名前は？\", \"ゆみ\", 4)\n    @ui::say(name)\n    end\n}\n";
    let dir = project(&[("ask.yomi", ask)]);
    let (code, out, err) = yomi(dir.path(), &["run", "ask.yomi"], ":reload\nたろう\n\n");
    assert_eq!(code, Some(0), "{err}");
    assert!(err.contains("[reload] reloaded"), "{err}");
    assert_eq!(out.lines().last(), Some("(end)"), "{out}");
    assert!(out.contains("たろう"), "{out}");
}

// @spec: cli-run.compiled.no-repl-reload
#[test]
fn a_compiled_program_refuses_repl_and_reload_and_stays_at_the_stop_point() {
    let dir = project(&[("a.script.yomi", TWO_LINES)]);
    let (code, _, err) = yomi(dir.path(), &["build", "a.script.yomi", "-o", "a.bin"], "");
    assert_eq!(code, Some(0), "{err}");
    let (code, out, err) = yomi(dir.path(), &["run", "a.bin"], ":repl\n:reload\n\n\n");
    assert_eq!(code, Some(0));
    assert_eq!(out, "一行目\n二行目\n(end)\n");
    assert_eq!(err.lines().count(), 2, "{err}");
    assert!(
        err.contains(":repl cannot be used with a compiled program"),
        "{err}"
    );
    assert!(err.lines().nth(1).unwrap().starts_with(":reload "), "{err}");
}

// @spec: cli-run.decls.other-commands cli-run.decls.save
#[test]
fn other_host_commands_give_initial_values_and_saves_work_with_the_added_registry() {
    let script = "use game\n\nlabel start {\n    game::give(\"potion\")\n    let g = game::gold()\n    @game::say(\"gold ${g} level ${game::level}\")\n    game::level = 9\n    @game::say(\"second\")\n    @game::say(\"level ${game::level}\")\n    end\n}\n";
    let dir = project(&[("h.yomi", script)]);
    let decls = fixture("game.decls.json");
    let (code, out, err) = yomi(
        dir.path(),
        &["run", "h.yomi", "--decls", &decls],
        ":save s.bin\n\n\n:load s.bin\n\n\n\n",
    );
    assert_eq!(code, Some(0), "{err}");
    let say = |text: &str| format!("[host] game::say(\"{text}\")\n");
    let all = format!(
        "{}{}{}",
        say("gold 0 level 3"),
        say("second"),
        say("level 9")
    );
    assert_eq!(
        out,
        format!(
            "{}saved to s.bin\n{}{}loaded from s.bin\n{all}(end)\n",
            say("gold 0 level 3"),
            say("second"),
            say("level 9")
        )
    );

    let (code, out, err) = yomi(
        dir.path(),
        &["run", "h.yomi", "--decls", &decls, "--persistent", "p.bin"],
        "\n\n\n",
    );
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(out, format!("{all}(end)\n"));
    assert!(dir.path().join("p.bin").is_file());
}

const WAITS: &str = "use std::event\nuse std::flow\n\nlabel start {\n    spawn timer()\n    let got = @event::wait([\"go\"], Some(1.0))\n    @ui::say(\"after ${got}\")\n    @ui::say(\"next\")\n    @flow::wait(20)\n    end\n}\n\nlabel timer() {\n    @flow::wait(5)\n    @ui::say(\"timer over\")\n}\n";

// @spec: cli-run.clock.event-deadline cli-run.clock.waited-saved
#[test]
fn the_clock_does_not_end_an_event_wait_and_the_seconds_waited_go_into_saves() {
    let dir = project(&[("w.yomi", WAITS)]);
    let event = "[event] go (time limit 1.0 s)\n";
    let over = "[fiber 1] (wait 5.0 seconds: the time is over)\n";
    let (code, out, err) = yomi(
        dir.path(),
        &["run", "w.yomi"],
        ":wait 3\n:wait 3\n\n\n:quit\n",
    );
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(
        out,
        format!(
            "{event}(3.0 seconds pass)\n{event}(3.0 seconds pass)\n{over}{event}[fiber 1] timer over\nafter Outcome::TimedOut\n"
        )
    );

    // Three seconds are in the save: two more end the wait of five
    let (code, out, err) = yomi(
        dir.path(),
        &["run", "w.yomi"],
        ":wait 3\n:save s.bin\n:wait 3\n:load s.bin\n:wait 1\n:wait 1\n:quit\n",
    );
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(
        out,
        format!(
            "{event}(3.0 seconds pass)\n{event}saved to s.bin\n(3.0 seconds pass)\n{over}{event}loaded from s.bin\n{event}(1.0 seconds pass)\n{event}(1.0 seconds pass)\n{over}{event}"
        )
    );

    // And in the snapshots of `:back`
    let (code, out, err) = yomi(
        dir.path(),
        &["run", "w.yomi"],
        ":wait 3\n\n:back\n:wait 1\n:wait 1\n:quit\n",
    );
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(
        out,
        format!(
            "{event}(3.0 seconds pass)\n{event}after Outcome::TimedOut\n{event}(1.0 seconds pass)\n{event}(1.0 seconds pass)\n{over}{event}"
        )
    );
}

// @spec: cli-run.clock.steps-per-second
#[test]
fn waits_that_end_in_the_same_step_end_in_the_order_they_stopped() {
    let script = "use std::flow\n\nlabel start {\n    spawn timer(\"a\", 0.7)\n    spawn timer(\"b\", 0.2)\n    @flow::wait(3)\n    end\n}\n\nlabel timer(name: str, seconds: float) {\n    @flow::wait(seconds)\n    @ui::say(\"over ${name}\")\n}\n";
    let dir = project(&[("main.yomi", script)]);
    let order = |out: &str| -> Vec<String> {
        out.lines()
            .filter(|l| l.contains("over a") || l.contains("over b"))
            .map(str::to_string)
            .collect()
    };
    let (_, out, _) = yomi(dir.path(), &["run", "main.yomi"], "\n\n\n\n\n\n");
    assert_eq!(order(&out), ["[fiber 2] over b", "[fiber 1] over a"]);
    std::fs::write(
        dir.path().join("yomi.toml"),
        "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"main.yomi\"\n\n[time]\nsteps-per-second = 1\n",
    )
    .unwrap();
    let (code, out, err) = yomi(dir.path(), &["run"], "\n\n\n\n\n\n");
    assert_eq!(code, Some(0), "{err}");
    assert_eq!(order(&out), ["[fiber 1] over a", "[fiber 2] over b"]);
}

// @spec: cli-run.store.open-failure
#[test]
fn a_store_that_cannot_be_opened_or_migrated_ends_with_one_before_running() {
    let dir = project(&[("a.script.yomi", TWO_LINES)]);
    std::fs::create_dir(dir.path().join("d")).unwrap();
    for store in ["d", "nodir/x.db"] {
        let (code, out, err) = yomi(dir.path(), &["run", "a.script.yomi", "--store", store], "");
        assert_eq!(code, Some(1), "{store}");
        assert_eq!(out, "", "{store}");
        assert!(err.contains("cannot open the store"), "{err}");
    }
    let toml = "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"a.script.yomi\"\n\n[store]\npath = \"db.sqlite\"\nmigrations = [\"store/001.sql\"]\n";
    std::fs::write(dir.path().join("yomi.toml"), toml).unwrap();
    let (code, out, _) = yomi(dir.path(), &["run"], "");
    assert_eq!((code, out.as_str()), (Some(1), ""));
    std::fs::create_dir(dir.path().join("store")).unwrap();
    std::fs::write(dir.path().join("store/001.sql"), "CREATE TABLE (\n").unwrap();
    let (code, out, err) = yomi(dir.path(), &["run"], "");
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(err.contains("syntax error"), "{err}");
}
