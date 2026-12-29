//! The rules of `yomi repl` and of `:apply` in the REPL of `yomi run` (`spec/host/07-repl/`).

use std::io::Write;
use std::process::{Command, Stdio};

const GAME: &str = "save var gold: int = 5\npersistent var best: int = 0\nlabel start {\n  はじまり #a\n  つぎ ${gold} #b\n}\nlabel ask {\n  きいた #q\n  return\n}\n";

/// Runs `yomi <args> game.script.yomi` with `stdin` and returns the exit code, standard output and standard error.
fn yomi(args: &[&str], stdin: &str) -> (Option<i32>, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("game.script.yomi");
    std::fs::write(&file, GAME).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .args(args)
        .arg(&file)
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
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

// @spec: repl.errors-continue repl.streams repl.module repl.registry repl.exit repl.prompt repl-apply.not-in-yomi-repl
#[test]
fn the_repl_goes_on_after_an_error_and_keeps_results_and_errors_apart() {
    let input = "1 + 1\nnope\n1 / 0\nlet x = 3\nuse std::math\n:apply\n:exit\n5\n";
    let (code, stdout, stderr) = yomi(&["repl"], input);
    assert_eq!(code, Some(0), "{stderr}");
    // No prompt when the input is not a terminal, and nothing after `:exit`
    assert_eq!(stdout, "2\nx = 3\n");
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 3, "{stderr}");
    assert!(
        lines[0].starts_with("<repl>:1:1: error: unknown name 'nope'"),
        "{stderr}"
    );
    assert!(
        lines[1].starts_with("<repl>: error: division by zero"),
        "{stderr}"
    );
    assert!(lines[2].starts_with(":apply can only be used"), "{stderr}");
    // The end of the input ends the REPL too
    let (code, stdout, _) = yomi(&["repl"], "gold + 1\n");
    assert_eq!((code, stdout.as_str()), (Some(0), "6\n"));
}

// @spec: repl-apply.where repl-apply.nothing repl-apply.output repl-apply.persistent-rejected repl-apply.continues repl-apply.on-exit repl-in-run.command repl-in-run.environment
#[test]
fn apply_writes_the_changed_variables_back_to_the_stop_of_the_run() {
    let input = ":repl\ngold\n:apply\ngold = 9\nbest = 2\n:apply\n:apply\n:exit\n\n";
    let (code, stdout, stderr) = yomi(&["run"], input);
    assert_eq!(code, Some(0), "{stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines[0], "はじまり");
    assert_eq!(
        lines[2..],
        [
            "5",
            "no variables to apply",
            "gold = 9",
            "no variables to apply",
            // The stop is shown again on the way out, and the script goes on with the new value
            "はじまり",
            "つぎ 9",
            "(end)"
        ]
    );
    assert_eq!(
        stderr,
        "not applied (persistent): game::best\nnot applied (persistent): game::best\n"
    );
}

/// What `yomi repl --dsl script` writes for `input`: the exit code, standard output and the lines of standard error.
fn script_repl(input: &str) -> (Option<i32>, String, Vec<String>) {
    let (code, stdout, stderr) = yomi(&["repl", "--dsl", "script"], input);
    (code, stdout, stderr.lines().map(str::to_string).collect())
}

// @spec: repl-multiline.blank-after repl-multiline.blank-lines-example repl-multiline.cancel-example repl-multiline.completes-on repl-multiline.error.open-quote repl-multiline.open.continuation
#[test]
fn an_input_of_several_lines_ends_with_its_closing_brace() {
    let input = "if gold > 1 {\n  gold = 7\n\n  gold = gold + 1\n}\n\n\n${gold}\n\n「ひらいた\n\n}\nelse\nlet x =\nif true {\n  gold = 99\n:cancel\n${gold}\n\n";
    let (code, stdout, errors) = script_repl(input);
    assert_eq!(code, Some(0), "{errors:?}");
    assert_eq!(stdout, "8\n「ひらいた\n8\n");
    let codes: Vec<&str> = errors
        .iter()
        .map(|l| l.split("error: ").nth(1).unwrap_or(l))
        .collect();
    assert_eq!(
        codes,
        [
            "a closing } has no matching opening brace",
            "'else' without 'if'",
            "the line ends too early"
        ]
    );
}

// @spec: repl-stop.display repl-stop.interactive-commands repl-stop.bad-input repl-stop.not-script-position repl-in-run.stdin
#[test]
fn a_stop_inside_the_repl_is_shown_and_takes_a_few_commands() {
    // `:vars` and `:apply` at the stop, the answer, then `:abort` and `:quit` at two more stops
    let input = "call ask()\n:vars\n:apply\n\n${gold}\n\ncall ask()\n:abort\n${gold}\n\ncall ask()\n:quit\n${gold}\n";
    let (code, stdout, errors) = script_repl(input);
    assert_eq!(code, Some(0), "{errors:?}");
    assert_eq!(stdout, "きいた\ngold = 5\nbest = 0\n5\nきいた\n5\nきいた\n");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].starts_with(":apply cannot be used while"),
        "{errors:?}"
    );

    // A wrong answer cancels the input and the REPL goes on
    let input = "use std::input\nlet n = @input::integer(\"n?\", 1, 0, 9)\nabc\nlet m = @input::integer(\"n?\", 1, 0, 9)\n4\n${m}\n\n";
    let (code, stdout, errors) = script_repl(input);
    assert_eq!(code, Some(0), "{errors:?}");
    assert!(stdout.ends_with("m = 4\n4\n"), "{stdout}");
    assert_eq!(errors, ["<repl>: error: not an integer: abc"]);

    // The label called from the REPL of a run leaves the stops of the script as they were
    let input = ":repl\ncall ask()\n\nseen(\"game::ask#q\")\n:exit\n:repl\nseen(\"game::ask#q\")\nvisited(\"game::ask\")\n:exit\n\n\n";
    let (code, stdout, stderr) = yomi(&["run"], input);
    assert_eq!(code, Some(0), "{stderr}");
    let results: Vec<&str> = stdout
        .lines()
        .filter(|l| matches!(*l, "true" | "false"))
        .collect();
    assert_eq!(results, ["true", "false", "false"], "{stdout}");
}

// @spec: repl-in-run.input-kind repl-in-run.enter-line repl-cancel.in-quote
#[test]
fn the_repl_of_a_run_reads_as_the_file_of_the_stop_does() {
    let (code, stdout, stderr) = yomi(&["run"], ":repl\n:dsl\n\\こんにちは\n\n:exit\n\n\n");
    assert_eq!(code, Some(0), "{stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines[0], "はじまり");
    assert!(lines[1].starts_with("(entering the REPL"), "{stdout}");
    // The stop is not shown again on the way out
    assert_eq!(lines[2..], ["script", "こんにちは", "つぎ 5", "(end)"]);

    // A line that is `:cancel` alone ends a quote that is still open
    let input = "identity 案内人 = \"案内人\"\n案内人「一行目\n:cancel\n${gold}\n\n";
    let (code, stdout, errors) = script_repl(input);
    assert_eq!(code, Some(0), "{errors:?}");
    assert_eq!(stdout, "5\n");
}

/// Runs `yomi <args> game.script.yomi` on `source` in a directory of its own, with the persistent data in `p.bin`.
fn yomi_on(source: &str, args: &[&str], stdin: &str) -> (String, String, Vec<u8>) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("game.script.yomi");
    std::fs::write(&file, source).unwrap();
    let persistent = dir.path().join("p.bin");
    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .args(args)
        .arg("--persistent")
        .arg(&persistent)
        .arg(&file)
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
    assert_eq!(out.status.code(), Some(0));
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        std::fs::read(&persistent).unwrap(),
    )
}

// @spec: repl-input.untyped-expr repl-input.backslash repl-input.no-stable-id repl-stmt.one-per-line repl-stmt.pub repl-display.no-module-name repl-display.fn-values repl-command.unknown
#[test]
fn an_input_is_one_expression_or_statement_and_values_are_shown_without_module_names() {
    let input = "None\nlet m: map<str, int> = map {}\n\\はい\n\n\\:x\n\nはい #id\n\nlet a = 1; let b = 2\npub fn two() -> int { 2 }\ntwo()\nenum Mood { Happy, Sad(int) }\nMood::Sad(2)\nlet f = two\n:nope\n:type\n";
    let (code, stdout, errors) = script_repl(input);
    assert_eq!(code, Some(0), "{errors:?}");
    assert_eq!(stdout, "m = map {}\nはい\n:x\n2\nMood::Sad(2)\n");
    let parts = [
        "<repl>:1:1: error: the type of this expression cannot be inferred",
        "error: a stable #id cannot be used in a REPL input",
        "error: unexpected token ;",
        "cannot be kept in a REPL variable",
        "unknown command: :nope (available: :help",
        ":type needs an argument",
    ];
    assert_eq!(errors.len(), parts.len(), "{errors:?}");
    for (line, part) in errors.iter().zip(parts) {
        assert!(line.contains(part), "{line}");
    }
}

// @spec: repl-copy.cost repl-error.shown repl-error.continues repl-lifetime.not-saved
#[test]
fn a_failed_input_is_cancelled_and_shown_with_its_line_and_the_repl_goes_on() {
    let input = "let mut i = 0\nwhile true {\n  i += 1\n}\ni\n1 / 0\nif gold > 1 {\n  let z = 1 / (gold - gold)\n}\n:save x\n${gold}\n\n";
    let (code, stdout, errors) = script_repl(input);
    assert_eq!(code, Some(0), "{errors:?}");
    // The loop that did not end left `i` as it was
    assert_eq!(stdout, "i = 0\n0\n5\n");
    assert_eq!(errors.len(), 4, "{errors:?}");
    assert!(
        errors[0].starts_with("<repl>: error: the cost limit"),
        "{errors:?}"
    );
    assert_eq!(errors[1], "<repl>: error: division by zero");
    assert_eq!(errors[2], "<repl>: error: division by zero (line 2)");
    assert!(
        errors[3].starts_with(":save cannot be used in the REPL"),
        "{errors:?}"
    );
}

// @spec: repl-copy.rng repl-copy.persistent-file repl-lifetime.dropped repl-command.repl-in-run
#[test]
fn the_repl_of_a_run_changes_neither_the_random_numbers_nor_the_persistent_data() {
    let src = "persistent var best: int = 0\nlabel start {\n  はじまり #a\n  つぎ ${random(1, 1000000)} ${best} #b\n}\n";
    let (plain, _, persistent) = yomi_on(src, &["run", "--seed", "3"], "\n\n");
    let input =
        ":exit\n:repl\nrandom(1, 1000000)\nbest = 9\nbest\nlet x = 1\n:exit\n:repl\nx\n:exit\n\n\n";
    let (stdout, stderr, after) = yomi_on(src, &["run", "--seed", "3"], input);
    // The line after the stop draws the same number and reads the same `best`
    let next = |out: &str| {
        out.lines()
            .find(|l| l.starts_with("つぎ"))
            .unwrap()
            .to_string()
    };
    assert_eq!(next(&stdout), next(&plain));
    assert!(next(&stdout).ends_with(" 0"), "{stdout}");
    assert_eq!(after, persistent);
    // Inside the REPL `best` was 9, and `x` is gone the second time
    assert!(stdout.contains("\n9\nx = 1\n"), "{stdout}");
    let errors: Vec<&str> = stderr.lines().filter(|l| !l.contains("warning")).collect();
    assert_eq!(errors.len(), 2, "{stderr}");
    // `:exit` is not a command of the stop point of a run
    assert!(
        errors[0].starts_with("unknown command: :exit (available: :save"),
        "{stderr}"
    );
    assert!(errors[1].contains("unknown name 'x'"), "{stderr}");
}

// @spec: repl-stop.auto
#[test]
fn the_repl_of_an_automatic_run_still_reads_its_stops() {
    let src = "label start {\n  はじまり #a\n  choice {\n    「進む」 => {\n      進んだ\n    }\n  }\n}\nlabel ask {\n  きいた #q\n  もうひとつ #q2\n  return\n}\n";
    // The line after `call ask()` is read at the stop `きいた`: `:abort` leaves the label there
    let input = ":repl\ncall ask()\n:abort\n1 + 1\n:exit\n1\n";
    let (stdout, stderr, _) = yomi_on(src, &["run", "--auto"], input);
    assert!(stdout.contains("きいた\n2\n"), "{stdout}");
    assert!(!stdout.contains("もうひとつ"), "{stdout}");
    assert!(stdout.ends_with("進んだ\n(end)\n"), "{stdout}{stderr}");
}

// @spec: mut.repl unused-variable.where value-block.repl select.not-in-repl continuation.dot.repl repl-expr.callable repl-names.current-module
#[test]
fn inputs_rewrite_their_lets_span_value_blocks_and_read_the_module_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("game.yomi");
    std::fs::write(
        &file,
        "save var gold: int = 3\n\nfn twice(n: int) -> int {\n    return n * 2\n}\n\nlabel start {\n    end\n}\n",
    )
    .unwrap();
    let input = "let x = 1\nx = x + 1\nx\nlet w = if x > 1 {\n    \"big\"\n} else {\n    \"small\"\n}\nw\ntwice(gold) + (-1).abs()\nlet (tx, rx): (Sender<int>, Receiver<int>) = channel()\nselect {\n    let m = rx.recv() => {}\n}\n\"a\"\n.len()\n:exit\n";
    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .env("YOMI_CLI_LANG", "en")
        .arg("repl")
        .arg(&file)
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
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(
        stdout, "x = 1\n2\nw = \"big\"\n\"big\"\n7\n\"a\"\n",
        "{stderr}"
    );
    let errors: Vec<&str> = stderr.lines().collect();
    assert_eq!(errors.len(), 2, "{stderr}");
    assert!(
        errors[0].contains("'select' cannot be used in a REPL input"),
        "{stderr}"
    );
    // `.len()` after a finished input is an input of its own
    assert!(errors[1].starts_with("<repl>:1:1: error:"), "{stderr}");
    assert!(!stderr.contains("warning"), "{stderr}");
}

const TOWN: &str = "save var guide: str = \"リオ\"\nsave var tags: list<str> = [\"a\"]\nlabel start {\n  ${guide} と ${tags} #a\n  おわり #b\n}\nlabel greet {\n  こんにちは #hello\n  そのままの行\n  return\n}\n";

// @spec: repl-display.shared
#[test]
fn vars_of_a_run_and_of_its_repl_show_values_in_the_same_form() {
    let (stdout, stderr, _) = yomi_on(TOWN, &["run"], ":vars\n:repl\n:vars\n:exit\n\n\n");
    let shown: Vec<&str> = stdout
        .lines()
        .filter(|l| l.contains("guide") || l.contains("tags"))
        .collect();
    // Twice the same lines, with the quotes that the text put in `${}` does not have
    assert_eq!(shown.len(), 4, "{stdout}\n{stderr}");
    assert_eq!(shown[0], shown[2], "{stdout}");
    assert_eq!(shown[1], shown[3], "{stdout}");
    assert!(shown[0].ends_with("guide = \"リオ\""), "{stdout}");
    assert!(shown[1].ends_with("tags = [\"a\"]"), "{stdout}");
    assert!(stdout.starts_with("リオ と [a]\n"), "{stdout}");
}

// @spec: repl-stop.texts
#[test]
fn the_text_table_of_a_run_replaces_the_lines_of_a_called_label_only() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("game.script.yomi");
    std::fs::write(&file, TOWN).unwrap();
    let yomi = |args: &[&str], stdin: &str| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
            .env("YOMI_CLI_LANG", "en")
            .current_dir(dir.path())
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
            .write_all(stdin.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let template = yomi(
        &[
            "texts",
            "template",
            "game.script.yomi",
            "--text-language",
            "en",
        ],
        "",
    );
    let table = template
        .replace("こんにちは", "Hello")
        .replace("そのままの行", "A plain line");
    assert_ne!(table, template);
    std::fs::write(dir.path().join("en.texts"), table).unwrap();
    let stdout = yomi(
        &["run", "game.script.yomi", "--texts", "en.texts"],
        ":repl\n:dsl\ncall greet()\n\n\n\\そのままの行\n\n:exit\n\n\n",
    );
    // The line with an ID and the line found by its derived key are replaced; the same text typed in is not
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(
        lines.contains(&"Hello") && lines.contains(&"A plain line"),
        "{stdout}"
    );
    assert!(lines.contains(&"そのままの行"), "{stdout}");
    assert!(!lines.contains(&"こんにちは"), "{stdout}");
}
