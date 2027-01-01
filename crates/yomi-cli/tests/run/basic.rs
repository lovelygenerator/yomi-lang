//! Basics

use super::*;

#[test]
fn without_input_runs_to_end_and_finishes() {
    let o = run("ja", "hello.script.yomi", &[], "");
    assert_eq!(o.code, 0);
    assert_eq!(
        o.stdout,
        "おはよう\nこんにちは 1\nさようなら 2\n（おわり）\n"
    );
    assert_eq!(o.stderr, "");
}

// @spec: cli-lang.option
#[test]
fn can_display_in_english() {
    let o = run("en", "hello.script.yomi", &[], "");
    assert_eq!(o.code, 0);
    assert!(o.stdout.ends_with("(end)\n"), "{}", o.stdout);
}

#[test]
fn empty_line_advances_to_next_stop_point() {
    // `:quit` while stopped at line 1, and line 2 does not appear.
    let o = run("ja", "hello.script.yomi", &[], ":quit\n");
    assert_eq!(o.code, 0);
    assert_eq!(o.stdout, "おはよう\n");
    // One empty line advances to line 2, and `:quit` ends.
    let o = run("ja", "hello.script.yomi", &[], "\n:quit\n");
    assert_eq!(o.stdout, "おはよう\nこんにちは 1\n");
}

#[test]
fn start_label_can_be_specified_and_jump_between_labels_works() {
    let o = run("ja", "labels.script.yomi", &[], "");
    assert_eq!(o.stdout, "最初\n別のラベル\n（おわり）\n");
    let o = run("ja", "labels.script.yomi", &["--start", "other"], "");
    assert_eq!(o.stdout, "別のラベル\n（おわり）\n");
}

#[test]
fn missing_start_label_ends_with_runtime_error() {
    let o = run("ja", "labels.script.yomi", &["--start", "nowhere"], "");
    assert_eq!(o.code, 1);
    assert_eq!(o.stdout, "");
    assert!(
        o.stderr
            .contains("エラー: 開始のラベル 'labels::nowhere' がありません"),
        "{}",
        o.stderr
    );
}

#[test]
fn vars_prints_variables_with_names_and_values() {
    let o = run("ja", "hello.script.yomi", &[], "\n:vars\n:quit\n");
    assert_eq!(o.stdout, "おはよう\nこんにちは 1\nn = 1\n");
}

#[test]
fn vars_prints_compound_variables_in_fixed_notation() {
    let o = run(
        "ja",
        "composite.script.yomi",
        &[],
        ":vars\n\n:vars\n:quit\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(
        o.stdout,
        concat!(
            "はじまり 7\n",
            "c = Chara { name: \"案内人\", hp: 7, items: [\"薬\"] }\n",
            "mode = Mode::Idle\n",
            "best = None\n",
            "n = 0\n",
            "2歩\n",
            "c = Chara { name: \"案内人\", hp: 7, items: [\"薬\"] }\n",
            "mode = Mode::Run(2)\n",
            "best = Some(7)\n",
            "n = 2\n",
        )
    );
}

#[test]
fn compound_variables_restore_with_save_and_load() {
    let dir = scratch("composite-save");
    let save = dir.join("c.sav");
    let save = save.to_str().unwrap();
    // Save at the second stop point (after `mode` and `best` changed)
    let o = run(
        "ja",
        "composite.script.yomi",
        &[],
        &format!("\n:save {save}\n:quit\n"),
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    let o = run(
        "ja",
        "composite.script.yomi",
        &[],
        &format!(":load {save}\n:vars\n:quit\n"),
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.contains(concat!(
            "c = Chara { name: \"案内人\", hp: 7, items: [\"薬\"] }\n",
            "mode = Mode::Run(2)\n",
            "best = Some(7)\n",
        )),
        "{}",
        o.stdout
    );
}

#[test]
fn save_writes_and_load_continues_from_stop_point() {
    let dir = scratch("save-load");
    let save = dir.join("a.sav");
    let save = save.to_str().unwrap();

    // Save at the second stop point (n = 1) and end.
    let o = run(
        "ja",
        "hello.script.yomi",
        &[],
        &format!("\n:save {save}\n:quit\n"),
    );
    assert_eq!(o.code, 0);
    assert_eq!(
        o.stdout,
        format!("おはよう\nこんにちは 1\n{save} に保存しました\n")
    );
    assert!(std::fs::metadata(save).unwrap().len() > 0);

    // Loading at the first stop point of a new run continues from the saved stop point.
    let o = run(
        "ja",
        "hello.script.yomi",
        &[],
        &format!(":load {save}\n:vars\n\n"),
    );
    assert_eq!(o.code, 0);
    assert_eq!(
        o.stdout,
        format!(
            "おはよう\n{save} から読み込みました\nこんにちは 1\nn = 1\nさようなら 2\n（おわり）\n"
        )
    );
}

#[test]
fn loading_broken_save_ends_with_error() {
    let dir = scratch("bad-load");
    let bad = dir.join("bad.sav");
    std::fs::write(&bad, b"not a save file at all").unwrap();
    let o = run(
        "en",
        "hello.script.yomi",
        &[],
        &format!(":load {}\n", bad.display()),
    );
    assert_eq!(o.code, 1);
    assert!(o.stderr.contains(": error: "), "{}", o.stderr);
    assert!(
        o.stderr.contains("this is not a Yomi file") || o.stderr.contains("damaged"),
        "{}",
        o.stderr
    );
}

#[test]
fn loading_unreadable_file_can_continue() {
    let o = run(
        "en",
        "hello.script.yomi",
        &[],
        ":load /nonexistent/x.sav\n:quit\n",
    );
    assert_eq!(o.code, 0);
    assert!(o.stderr.contains("/nonexistent/x.sav"), "{}", o.stderr);
}

#[test]
fn back_returns_to_previous_stop_point_with_variables() {
    let o = run(
        "ja",
        "hello.script.yomi",
        &[],
        "\n\n:vars\n:back\n:vars\n:back\n:vars\n:quit\n",
    );
    assert_eq!(
        o.stdout,
        concat!(
            "おはよう\nこんにちは 1\nさようなら 2\n",
            "n = 2\n",
            "こんにちは 1\n",
            "n = 1\n",
            "おはよう\n",
            "n = 0\n",
        )
    );
}

#[test]
fn advancing_after_back_passes_same_stop_point_again() {
    let o = run("ja", "hello.script.yomi", &[], "\n\n:back\n\n");
    assert_eq!(
        o.stdout,
        "おはよう\nこんにちは 1\nさようなら 2\nこんにちは 1\nさようなら 2\n（おわり）\n"
    );
}

#[test]
fn reports_and_stays_when_there_is_no_stop_point_to_go_back_to() {
    let o = run("ja", "hello.script.yomi", &[], ":back\n:quit\n");
    assert_eq!(o.code, 0);
    assert_eq!(o.stdout, "おはよう\n戻れる停止点がありません\n");
}

#[test]
fn back_with_a_count_goes_back_that_many_stop_points() {
    let o = run(
        "ja",
        "hello.script.yomi",
        &[],
        "\n\n:back 2\n:vars\n:quit\n",
    );
    assert_eq!(
        o.stdout,
        "おはよう\nこんにちは 1\nさようなら 2\nおはよう\nn = 0\n"
    );
}

#[test]
fn back_with_a_count_it_cannot_go_back_stays() {
    let o = run(
        "ja",
        "hello.script.yomi",
        &[],
        "\n\n:back 3\n:vars\n:quit\n",
    );
    assert_eq!(
        o.stdout,
        "おはよう\nこんにちは 1\nさようなら 2\n戻れる停止点は 2 個までです\nn = 2\n"
    );
    for count in ["0", "-1", "x", "1 2"] {
        let input = format!("\n:back {count}\n:vars\n:quit\n");
        let o = run("en", "hello.script.yomi", &[], &input);
        assert_eq!(o.stdout, "おはよう\nこんにちは 1\nn = 1\n", "{count}");
        assert!(
            o.stderr.contains(&format!("or more: {count}")),
            "{}",
            o.stderr
        );
    }
}

// @spec: cli-run.commands.unknown
#[test]
fn unknown_interactive_commands_print_to_stderr_and_continue() {
    let o = run("en", "hello.script.yomi", &[], ":nope\n:quit\n");
    assert_eq!(o.code, 0);
    assert_eq!(o.stdout, "おはよう\n");
    assert!(o.stderr.contains("unknown command: :nope"), "{}", o.stderr);
}

// @spec: cli-output.diagnostic-line cli-output.streams
#[test]
fn diagnostics_print_file_line_column_severity_message_and_exit_1_japanese() {
    let o = run("ja", "broken.script.yomi", &[], "");
    let path = fixture("broken.script.yomi");
    assert_eq!(o.code, 1);
    assert_eq!(o.stdout, "");
    assert_eq!(
        o.stderr,
        format!(
            "{}:3:3: エラー: 存在しないラベルです: 'nowhere'\n",
            shown(&path)
        )
    );
}

#[test]
fn diagnostics_print_file_line_column_severity_message_and_exit_1_english() {
    let o = run("en", "broken.script.yomi", &[], "");
    let path = fixture("broken.script.yomi");
    assert_eq!(o.code, 1);
    assert_eq!(o.stdout, "");
    assert_eq!(
        o.stderr,
        format!("{}:3:3: error: unknown label 'nowhere'\n", shown(&path))
    );
}

#[test]
fn runtime_errors_print_to_stderr_with_location_and_exit_1() {
    let o = run("ja", "divzero.script.yomi", &[], "");
    let path = fixture("divzero.script.yomi");
    assert_eq!(o.code, 1);
    assert_eq!(o.stdout, "あ\n");
    assert_eq!(
        o.stderr,
        format!(
            "{}: エラー: 0 で割りました（divzero::start の 4 行目）\n",
            shown(&path)
        )
    );
}

#[test]
fn missing_script_file_ends_with_error() {
    let o = yomi(&["--lang", "en", "run", "/nonexistent/none.yomi"], "");
    assert_eq!(o.code, 1);
    assert!(
        o.stderr.contains("cannot read /nonexistent/none.yomi"),
        "{}",
        o.stderr
    );
}

#[test]
fn warnings_print_to_stderr_and_script_runs() {
    let o = run("en", "warn.script.yomi", &[], "");
    let path = fixture("warn.script.yomi");
    assert_eq!(o.code, 0);
    assert_eq!(o.stdout, "9\n(end)\n");
    assert_eq!(
        o.stderr,
        format!(
            "{}:1:10: warning: the variable 'to_int' has the same name as a built-in function (the built-in function can no longer be used)\n",
            shown(&path)
        )
    );
    let ja = run("ja", "warn.script.yomi", &[], "");
    assert!(
        ja.stderr
            .contains(":1:10: 警告: 組み込み関数と同じ名前 'to_int'"),
        "{}",
        ja.stderr
    );
}

#[test]
fn diagnostics_get_did_you_mean_for_close_names() {
    let o = run("ja", "typo.yomi", &[], "");
    let path = fixture("typo.yomi");
    assert_eq!(o.code, 1);
    assert_eq!(
        o.stderr,
        format!(
            "{}:4:3: エラー: 宣言されていない名前です: 'gld'（もしかして: gold）\n",
            shown(&path)
        )
    );
}

#[test]
fn scripts_using_floats_and_while_run() {
    let o = run("en", "whilefloat.script.yomi", &[], "");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(o.stdout, "1.0 after 4 steps\n3\n(end)\n");
}

#[test]
fn float_runtime_errors_show_module_label_and_line() {
    let o = run("en", "floatdiv.yomi", &[], "");
    let path = fixture("floatdiv.yomi");
    assert_eq!(o.code, 1);
    assert_eq!(
        o.stderr,
        format!(
            "{}: error: division by zero (in floatdiv::start, line 3)\n",
            shown(&path)
        )
    );
}

#[test]
fn stop_points_of_fibers_are_marked_with_their_number() {
    let o = run("ja", "fibers.script.yomi", &[], "");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(
        o.stdout,
        "話しかける\n[fiber 1] 門番 は見張っている\n[fiber 1] 門番 は交代した\n終わり 1\n（おわり）\n"
    );
}

const FAILING_FIBER: &str = "label guard(n: int) -> int {\n    let x = 10 / n\n    return x\n}\n\nlabel start {\n    let f = spawn guard(0)\n    let r = f.join()\n    ${r}\n}\n";

#[test]
fn a_fiber_that_fails_is_a_warning_and_the_exit_code_is_one() {
    let dir = scratch("fiber_failure");
    let script = dir.join("a.script.yomi");
    std::fs::write(&script, FAILING_FIBER).unwrap();
    let script = script.to_str().unwrap();
    for command in ["run", "debug"] {
        let o = yomi(
            &["--lang", "en", command, script],
            if command == "run" { "" } else { "continue\n\n" },
        );
        assert_eq!(o.code, 1, "{command}: {}{}", o.stdout, o.stderr);
        assert!(
            o.stdout
                .contains("Err(JoinError::Failed(division_by_zero))\n"),
            "{command}: {}",
            o.stdout
        );
        let told = o.stderr.matches("division by zero").count();
        assert_eq!(told, 1, "{command}: {}", o.stderr);
        assert!(o.stderr.contains("warning: "), "{command}: {}", o.stderr);
    }
}

const TIMERS: &str = "use std::flow\n\nlabel start {\n  spawn timer(\"5\", 5)\n  spawn timer(\"1\", 1)\n  spawn timer(\"2\", 2)\n  @ui::say(\"ask\")\n  @flow::wait(6)\n}\n\nlabel timer(name: str, seconds: float) {\n  @flow::wait(seconds)\n  @ui::say(\"over ${name}\")\n}\n";

fn run_timers(name: &str, extra: &[&str], stdin: &str) -> String {
    let dir = scratch(name);
    let file = dir.join("main.yomi");
    std::fs::write(&file, TIMERS).unwrap();
    let mut args = vec!["--lang", "en", "run", file.to_str().unwrap()];
    args.extend_from_slice(extra);
    let o = yomi(&args, stdin);
    assert_eq!(o.code, 0, "{}", o.stderr);
    o.stdout
}

// @spec: cli-run.clock.advance pkg-flow.tools-clock
#[test]
fn waits_end_on_a_virtual_clock_after_the_stop_points_that_need_an_answer() {
    let wait =
        |fiber: &str, n: u32| format!("{fiber}(wait {n}.0 seconds: press Enter to continue)\n");
    let expected = format!(
        "ask\n{}[fiber 2] over 1\n{}[fiber 3] over 2\n{}[fiber 1] over 5\n{}(end)\n",
        wait("[fiber 2] ", 1),
        wait("[fiber 3] ", 2),
        wait("[fiber 1] ", 5),
        wait("", 6)
    );
    assert_eq!(run_timers("clock_eof", &[], ""), expected);
    assert_eq!(run_timers("clock_auto", &["--auto"], ""), expected);
}

#[test]
fn the_command_wait_lets_time_run_out_before_an_answer() {
    let out = run_timers("clock_wait", &[], ":wait\n\n:wait 1.5\n\n:wait x\n:quit\n");
    let over =
        |fiber: u32, n: u32| format!("[fiber {fiber}] (wait {n}.0 seconds: the time is over)\n");
    assert_eq!(
        out,
        format!(
            "ask\n(1.0 seconds pass)\n{}ask\n[fiber 2] over 1\n(1.5 seconds pass)\n{}[fiber 2] over 1\n[fiber 3] over 2\n",
            over(2, 1),
            over(3, 2)
        ),
    );
}

// @spec: cli-run.commands.missing-arg
#[test]
fn save_load_and_texts_without_a_path_are_told_and_stay_at_the_stop_point() {
    let dir = scratch("missing_arg");
    let p = write_file(&dir, "a.script.yomi", "label start {\n    あ\n    い\n}\n");
    let o = yomi(
        &["--lang", "en", "run", p.to_str().unwrap()],
        ":save\n:load\n:texts\n\n\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(o.stdout, "あ\nい\n(end)\n");
    assert_eq!(
        o.stderr,
        ":save needs a file path\n:load needs a file path\n:texts needs a file path\n"
    );
}

// @spec: load.replay.after-edit
#[test]
fn a_load_that_goes_back_to_the_checkpoint_says_so() {
    let dir = scratch("load-checkpoint");
    let file = dir.join("m.yomi");
    let script = |list: &str| {
        format!(
            "label start {{\n    @ui::say(\"one\")\n    let it = {list}.iter()\n    @ui::say(\"two\")\n    @ui::say(\"${{it.sum()}}\")\n}}\n"
        )
    };
    let save = dir.join("a.sav");
    let save = save.to_str().unwrap();
    let path = file.to_str().unwrap();
    std::fs::write(&file, script("[1, 2]")).unwrap();
    let run = |stdin: &str| yomi(&["--lang", "en", "run", path], stdin);
    run(&format!("\n:save {save}\n:quit\n"));
    let o = run(&format!(":load {save}\n:quit\n"));
    assert_eq!(o.stdout, format!("one\nloaded from {save}\ntwo\n"));
    // The line between the two stop points takes another answer: the replay comes to another place
    std::fs::write(
        &file,
        script("[1, 2]").replace("    let it", "    @ui::say(\"new\")\n    let it"),
    )
    .unwrap();
    let o = run(&format!(":load {save}\n:quit\n"));
    assert_eq!(o.code, 0, "{}", o.stderr);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert_eq!(lines.len(), 4, "{}", o.stdout);
    assert!(
        lines[2].contains("goes on from that earlier point"),
        "{}",
        o.stdout
    );
    assert_eq!(lines[3], "one");
}
