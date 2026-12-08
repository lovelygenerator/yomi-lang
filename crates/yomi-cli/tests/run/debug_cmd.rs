//! `yomi debug` as an actual command.

use super::*;

const SCRIPT: &str = "fn twice(n: int) -> int {
    let m = n * 2
    return m
}

label start {
    let x = 1
    let y = twice(x)
    あいさつ
    let z = x + y
    z
}
";

fn debug(test: &str, stdin: &str) -> Output {
    let dir = scratch(test);
    let script = dir.join("a.script.yomi");
    std::fs::write(&script, SCRIPT).unwrap();
    yomi(&["--lang", "en", "debug", script.to_str().unwrap()], stdin)
}

#[test]
fn stops_at_the_first_line_and_steps_over_a_call() {
    let o = debug("debug_next", "next\nnext\nquit\n");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(
        o.stdout.starts_with("-> a:7 (start)\n7 |     let x = 1\n"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("-> a:8 (start)\n"));
    assert!(o.stdout.contains("-> a:9 (start)\n"));
    assert!(!o.stdout.contains("(twice)"));
}

#[test]
fn step_enters_the_call_and_bt_and_vars_show_it() {
    let o = debug("debug_step", "n\ns\nbt\nvars\nup\np x\ndown\nfin\nq\n");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("-> a:2 (twice)\n"), "{}", o.stdout);
    assert!(
        o.stdout.contains("*#0 a:2 (twice)\n #1 a:8 (start)\n"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("n = 1\n"));
    assert!(o.stdout.contains("x = 1\n"));
}

#[test]
fn breakpoints_can_be_set_listed_moved_and_deleted() {
    let o = debug(
        "debug_break",
        "b 2\nb 4\nb 99\nbreaks\nc\nd 1\nbreaks\nd\nbreaks\nc\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("breakpoint 1 at a:2\n"), "{}", o.stdout);
    assert!(
        o.stdout.contains("breakpoint 2 at a:6 (line 4 has no code"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.contains("1 a:2\n"));
    assert!(o.stdout.contains("-> a:2 (twice)\n"));
    assert!(o.stderr.contains("99"), "{}", o.stderr);
    assert!(o.stdout.contains("no breakpoints\n"));
    assert!(o.stdout.trim_end().ends_with("(end)") || o.stdout.contains("(end)"));
}

#[test]
fn list_marks_the_current_line_and_breakpoints() {
    let o = debug("debug_list", "b 9\nlist 2\nq\n");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("=> 7 |     let x = 1\n"), "{}", o.stdout);
    assert!(o.stdout.contains("*  9 |"), "{}", o.stdout);
}

#[test]
fn a_stop_point_takes_an_answer_and_colon_commands() {
    let o = debug("debug_stop", "b 9\nc\n:vars\n:continue\n\n");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("-> a:9 (start)\n"), "{}", o.stdout);
    assert!(o.stdout.contains("あいさつ\n"));
    assert!(o.stdout.contains("x = 1\n"));
    assert!(o.stdout.trim_end().ends_with("(end)"), "{}", o.stdout);
}

#[test]
fn an_empty_line_repeats_the_last_motion_and_eof_quits() {
    let o = debug("debug_repeat", "s\n\n\n");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("-> a:8 (start)\n"));
    assert!(o.stdout.contains("-> a:2 (twice)\n"));
}

#[test]
fn unknown_commands_are_reported_and_ignored() {
    let o = debug("debug_unknown", "frobnicate\nframe 9\nup\nq\n");
    assert_eq!(o.code, 0);
    assert!(
        o.stderr.contains("unknown command: frobnicate"),
        "{}",
        o.stderr
    );
    assert!(o.stderr.contains("no frame 9"), "{}", o.stderr);
    assert!(o.stderr.contains("outermost"), "{}", o.stderr);
}

#[test]
fn a_runtime_error_exits_with_one() {
    let path = fixture("divzero.script.yomi");
    let o = yomi(&["--lang", "en", "debug", path.to_str().unwrap()], "c\n");
    assert_eq!(o.code, 1);
    assert!(!o.stderr.is_empty());
}

#[test]
fn a_runtime_error_stops_where_it_happened_for_inspection_only() {
    let dir = scratch("debug_error");
    let script = dir.join("a.script.yomi");
    std::fs::write(
        &script,
        "fn share(total: int, people: int) -> int {\n    let each = total / people\n    return each\n}\n\nlabel start {\n    let n = share(120, 0)\n    n\n}\n",
    )
    .unwrap();
    let o = yomi(
        &["--lang", "en", "debug", script.to_str().unwrap()],
        "c\nbt\nprint total + 1\nnext\nset people 1\n\nquit\n",
    );
    assert_eq!(o.code, 1, "{}", o.stderr);
    assert!(o.stderr.contains("division by zero"), "{}", o.stderr);
    assert!(o.stdout.contains("-> a:2 (share)"), "{}", o.stdout);
    assert!(o.stdout.contains("#1 a:7 (start)"), "{}", o.stdout);
    assert!(o.stdout.contains("total + 1 = 121"), "{}", o.stdout);
    assert_eq!(o.stderr.matches("cannot go on").count(), 3, "{}", o.stderr);
}

#[test]
fn missing_script_is_an_argument_error() {
    let o = yomi(&["debug"], "");
    assert_eq!(o.code, 2);
}

#[test]
fn a_variable_read_for_the_last_time_still_shows_its_value() {
    let dir = scratch("debug_keep_vars");
    let script = dir.join("a.script.yomi");
    std::fs::write(
        &script,
        "fn count(xs: list<int>) -> int {\n    let n = xs.len()\n    return n\n}\n\nlabel start {\n    let v = count([1, 2])\n    end\n}\n",
    )
    .unwrap();
    let o = yomi(
        &["--lang", "en", "debug", script.to_str().unwrap()],
        "s\nn\nvars\nq\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("xs = [1, 2]\n"), "{}", o.stdout);
}

const THRICE: &str = "fn twice(n: int) -> int {
    let m = n * 2
    return m
}

label start {
    let a = twice(1)
    let b = twice(2)
    let c = twice(3)
    あいさつ
}
";

fn debug_thrice(test: &str, stdin: &str) -> Output {
    let dir = scratch(test);
    let script = dir.join("a.script.yomi");
    std::fs::write(&script, THRICE).unwrap();
    yomi(&["--lang", "en", "debug", script.to_str().unwrap()], stdin)
}

#[test]
fn a_condition_makes_continue_skip_the_other_hits() {
    let o = debug_thrice(
        "debug_cond",
        "break 2\ncondition 1 n > 1\ncontinue\np n\nquit\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("n = 2\n"), "{}", o.stdout);
    assert!(!o.stdout.contains("n = 1\n"), "{}", o.stdout);
}

#[test]
fn a_hit_condition_stops_on_the_counted_hit() {
    let o = debug_thrice("debug_hits", "break 2\nhits 1 3\ncontinue\np n\nquit\n");
    assert!(o.stdout.contains("n = 3\n"), "{}", o.stdout);
    let o = debug_thrice(
        "debug_hits_mod",
        "break 2\nhits 1 % 2\ncontinue\np n\nquit\n",
    );
    assert!(o.stdout.contains("n = 2\n"), "{}", o.stdout);
}

#[test]
fn a_log_message_prints_and_does_not_stop() {
    let o = debug_thrice("debug_log", "break 2\nlog 1 n={n}\ncontinue\n:quit\n");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("n=1\nn=2\nn=3\n"), "{}", o.stdout);
    assert!(!o.stdout.contains("-> a:2 (twice)"), "{}", o.stdout);
}

#[test]
fn breaks_shows_the_attributes_and_an_empty_text_takes_them_off() {
    let o = debug_thrice(
        "debug_breaks",
        "break 2\ncondition 1 n > 1\nhits 1 >= 2\nlog 1 n={n}\nbreaks\ncondition 1\nhits 1\nlog 1\nbreaks\nquit\n",
    );
    assert!(
        o.stdout
            .contains("1 a:2 condition n > 1 hits >= 2 (0) log n={n}\n"),
        "{}",
        o.stdout
    );
    assert!(o.stdout.ends_with("1 a:2\n"), "{}", o.stdout);
}

#[test]
fn malformed_attributes_and_unknown_numbers_are_reported() {
    let o = debug_thrice(
        "debug_attach_bad",
        "break 2\nhits 1 % 0\nlog 1 {n\ncondition 9 n\ncondition x\nquit\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stderr.contains("hit condition"), "{}", o.stderr);
    assert!(o.stderr.contains("log message"), "{}", o.stderr);
    assert!(o.stderr.contains("numbered 9"), "{}", o.stderr);
    assert!(o.stderr.contains("usage: condition"), "{}", o.stderr);
}

#[test]
fn set_writes_a_local_variable_and_refuses_bad_requests() {
    let o = debug_thrice(
        "debug_set",
        "break 2\ncontinue\nset n 10\np n\nset n abc\nset nothing 1\nset n\nquit\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("n = 10\n"), "{}", o.stdout);
    assert!(
        o.stderr.contains("cannot evaluate as an expression"),
        "{}",
        o.stderr
    );
    assert!(o.stderr.contains("nothing"), "{}", o.stderr);
    assert!(o.stderr.contains("usage: set NAME VALUE"), "{}", o.stderr);
}

const LISTS: &str = "label start {
    let xs = [1, 2]
    let n = 3
    let s = \"a\"
    let f = 1.5
    あいさつ
}
";

fn debug_lists(test: &str, stdin: &str) -> Output {
    let dir = scratch(test);
    let script = dir.join("a.script.yomi");
    std::fs::write(&script, LISTS).unwrap();
    yomi(&["--lang", "en", "debug", script.to_str().unwrap()], stdin)
}

#[test]
fn set_takes_an_expression_for_any_type_and_checks_its_type() {
    let o = debug_lists(
        "debug_set_expr",
        "break 6\ncontinue\nset xs [n, n + 1, 9]\np xs\nset n n * 2\nset s \"b\\n\"\nset f 2\nset xs 5\nset xs [\"a\"]\nquit\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("xs = [3, 4, 9]\n"), "{}", o.stdout);
    assert!(o.stdout.contains("n = 6\n"), "{}", o.stdout);
    assert!(
        o.stdout.contains("f = 2.0\n") || o.stdout.contains("f = 2\n"),
        "{}",
        o.stdout
    );
    // A value of another type is refused and the variable stays.
    assert_eq!(
        o.stderr.matches("the input has the wrong type").count(),
        2,
        "{}",
        o.stderr
    );
}

#[test]
fn print_takes_an_expression_as_well_as_a_name() {
    let o = debug_thrice(
        "debug_print_expr",
        "break 2\ncontinue\np n\np n + 1\np [n, n * 2]\np nothing\np n +\nquit\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("n = 1\n"), "{}", o.stdout);
    assert!(o.stdout.contains("n + 1 = 2\n"), "{}", o.stdout);
    assert!(o.stdout.contains("[n, n * 2] = [1, 2]\n"), "{}", o.stdout);
    assert!(o.stderr.contains("nothing"), "{}", o.stderr);
    assert!(o.stderr.contains("cannot evaluate"), "{}", o.stderr);
}

#[test]
fn a_condition_that_is_not_one_comparison_is_evaluated_as_an_expression() {
    let o = debug_thrice(
        "debug_cond_expr",
        "break 2\ncondition 1 n % 2 == 0 && n > 1\ncontinue\np n\nquit\n",
    );
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert!(o.stdout.contains("n = 2\n"), "{}", o.stdout);
    let o = debug_thrice(
        "debug_cond_expr_bad",
        "break 2\ncondition 1 n + 1\ncontinue\nquit\n",
    );
    // A value that is not a bool is reported, and the run stops there.
    assert!(o.stderr.contains("condition"), "{}", o.stderr);
}

#[test]
fn the_commands_are_those_in_the_spec() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../spec/host/06-cli/18-debug.md"
    );
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let start = text.find("## 6.18").unwrap();
    let section = &text[start..];
    let table = &section[section.find("| コマンド | 略称 | 動作 |").unwrap()..];
    let mut in_spec: Vec<String> = Vec::new();
    for line in table.lines().skip(2) {
        let Some(cell) = line.strip_prefix("| `") else {
            break;
        };
        let name: String = cell
            .chars()
            .take_while(|c| c.is_ascii_lowercase())
            .collect();
        in_spec.push(name);
    }
    in_spec.sort();
    // The message for an unknown command lists every command
    let o = debug("debug_spec_commands", "nosuchcommand\nquit\n");
    let listed = o
        .stderr
        .split("available: ")
        .nth(1)
        .expect("the list of commands");
    let mut actual: Vec<String> = listed
        .trim_end()
        .trim_end_matches(')')
        .split_whitespace()
        .map(str::to_string)
        .collect();
    actual.sort();
    assert_eq!(actual, in_spec, "{}", o.stderr);
}
