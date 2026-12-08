//! `yomi dap` as an actual command: framed requests in, framed messages out.

use super::*;
use serde_json::{Value, json};
use std::io::Read;
use std::sync::mpsc;
use std::time::Duration;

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

/// A running `yomi dap`. A real client waits for events before sending the next request, so this does too.
struct Dap {
    child: std::process::Child,
    messages: mpsc::Receiver<Value>,
    seen: Vec<Value>,
    seq: i64,
    path: String,
}

impl Dap {
    fn start(test: &str) -> Dap {
        Dap::start_with(test, SCRIPT)
    }

    fn start_with(test: &str, source: &str) -> Dap {
        let dir = scratch(test);
        let script = dir.join("a.script.yomi");
        std::fs::write(&script, source).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
            .args(["--lang", "en", "dap"])
            .env_remove("YOMI_CLI_LANG")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let n = match stdout.read(&mut chunk) {
                    Ok(0) | Err(_) => return,
                    Ok(n) => n,
                };
                buf.extend_from_slice(&chunk[..n]);
                while let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let head = String::from_utf8_lossy(&buf[..i]).to_string();
                    let length: usize = head
                        .trim()
                        .trim_start_matches("Content-Length:")
                        .trim()
                        .parse()
                        .unwrap();
                    if buf.len() < i + 4 + length {
                        break;
                    }
                    let message = serde_json::from_slice(&buf[i + 4..i + 4 + length]).unwrap();
                    buf.drain(..i + 4 + length);
                    if tx.send(message).is_err() {
                        return;
                    }
                }
            }
        });
        Dap {
            child,
            messages: rx,
            seen: Vec::new(),
            seq: 0,
            path: script.to_str().unwrap().to_string(),
        }
    }

    fn send(&mut self, command: &str, args: Value) -> i64 {
        self.seq += 1;
        // The path goes into JSON text, so backslashes (Windows) and quotes must be escaped
        let escaped = serde_json::to_string(&self.path).unwrap();
        let args = args
            .to_string()
            .replace("$PATH", &escaped[1..escaped.len() - 1]);
        let body = format!(
            r#"{{"seq":{},"type":"request","command":"{command}","arguments":{args}}}"#,
            self.seq
        );
        let stdin = self.child.stdin.as_mut().unwrap();
        stdin
            .write_all(format!("Content-Length: {}\r\n\r\n{body}", body.len()).as_bytes())
            .unwrap();
        stdin.flush().unwrap();
        self.seq
    }

    /// Reads messages until `found` accepts one (and returns it). Fails after 10 seconds.
    fn wait(&mut self, found: impl Fn(&Value) -> bool) -> Value {
        loop {
            let m = self
                .messages
                .recv_timeout(Duration::from_secs(10))
                .unwrap_or_else(|_| {
                    panic!(
                        "no message in time; seen: {:#?}",
                        self.seen.iter().rev().take(6).collect::<Vec<_>>()
                    )
                });
            self.seen.push(m.clone());
            if found(&m) {
                return m;
            }
        }
    }

    fn request(&mut self, command: &str, args: Value) -> Value {
        let seq = self.send(command, args);
        self.wait(|m| m["type"] == "response" && m["request_seq"] == seq)
    }

    fn event(&mut self, name: &str) -> Value {
        self.wait(|m| m["type"] == "event" && m["event"] == name)
    }

    fn output(&self) -> String {
        self.seen
            .iter()
            .filter(|m| m["event"] == "output")
            .map(|m| m["body"]["output"].as_str().unwrap().to_string())
            .collect()
    }

    fn finish(mut self) -> i32 {
        self.request("disconnect", json!({}));
        self.child.stdin.take();
        self.child.wait().unwrap().code().unwrap()
    }

    /// Launches and runs to the first stop.
    fn launch(&mut self, args: Value) {
        self.request("initialize", json!({}));
        self.request("launch", args);
    }
}

#[test]
fn it_stops_on_entry_and_reports_the_stack_and_variables() {
    let mut d = Dap::start("dap_entry");
    let init = d.request("initialize", json!({}));
    assert_eq!(init["body"]["supportsConfigurationDoneRequest"], true);
    d.event("initialized");
    assert!(
        d.request("launch", json!({ "program": "$PATH" }))["success"]
            .as_bool()
            .unwrap()
    );
    d.request("configurationDone", json!({}));
    assert_eq!(d.event("stopped")["body"]["reason"], "entry");
    let frame = &d.request("stackTrace", json!({ "threadId": 1 }))["body"]["stackFrames"][0];
    assert_eq!(frame["name"], "start");
    assert_eq!(frame["line"], 7);
    let scopes = d.request("scopes", json!({ "frameId": 0 }));
    assert_eq!(scopes["body"]["scopes"][0]["name"], "Locals");
    assert!(
        d.request("variables", json!({ "variablesReference": 1 }))["success"]
            .as_bool()
            .unwrap()
    );
    assert_eq!(d.finish(), 0);
}

#[test]
fn breakpoints_are_verified_moved_and_hit() {
    let mut d = Dap::start("dap_break");
    d.launch(json!({ "program": "$PATH", "stopOnEntry": false }));
    let r = d.request(
        "setBreakpoints",
        json!({ "source": { "path": "$PATH" }, "breakpoints": [{ "line": 2 }, { "line": 4 }, { "line": 99 }, { "line": 3, "hitCondition": "x ==" }] }),
    );
    let b = &r["body"]["breakpoints"];
    assert_eq!(b[0]["verified"], true);
    assert_eq!(b[1]["line"], 6);
    assert_eq!(b[2]["verified"], false);
    assert_eq!(b[3]["verified"], false);
    d.request("configurationDone", json!({}));
    assert_eq!(d.event("stopped")["body"]["reason"], "breakpoint");
    let frame = &d.request("stackTrace", json!({}))["body"]["stackFrames"][0];
    assert_eq!(frame["name"], "twice");
    assert_eq!(d.finish(), 0);
}

#[test]
fn steps_answers_a_stop_point_and_ends() {
    let mut d = Dap::start("dap_stop");
    d.launch(json!({ "program": "$PATH", "stopOnEntry": false }));
    d.request(
        "setBreakpoints",
        json!({ "source": { "path": "$PATH" }, "breakpoints": [{ "line": 9 }] }),
    );
    d.request("configurationDone", json!({}));
    assert_eq!(d.event("stopped")["body"]["reason"], "breakpoint");
    // Running the plain line shows it and waits for an answer at the stop point.
    d.request("next", json!({}));
    let stop = d.event("stopped");
    assert_eq!(stop["body"]["reason"], "step");
    assert!(d.output().contains("あいさつ"), "{}", d.output());
    assert_eq!(
        d.request(
            "evaluate",
            json!({ "expression": "x", "context": "watch", "frameId": 0 })
        )["body"]["result"],
        "1"
    );
    assert!(d.request("continue", json!({}))["success"] == false);
    assert!(
        d.request("evaluate", json!({ "expression": "", "context": "repl" }))["success"]
            .as_bool()
            .unwrap()
    );
    // The answer resumes with `next`, which pauses on the following line.
    assert_eq!(d.event("stopped")["body"]["reason"], "step");
    d.request("continue", json!({}));
    // The last plain line is a stop point too; answering it with `continue` as the motion runs to the end.
    assert_eq!(
        d.event("stopped")["body"]["description"],
        "waiting for an answer at a stop point"
    );
    d.request("evaluate", json!({ "expression": "", "context": "repl" }));
    d.event("terminated");
    assert_eq!(d.event("exited")["body"]["exitCode"], 0);
    assert!(d.output().contains("(end)"));
    assert_eq!(d.finish(), 0);
}

#[test]
fn unknown_requests_and_bad_launch_fail() {
    let mut d = Dap::start("dap_bad");
    d.request("initialize", json!({}));
    assert_eq!(d.request("frobnicate", json!({}))["success"], false);
    assert_eq!(d.request("launch", json!({}))["success"], false);
    d.event("terminated");
    assert_eq!(d.request("stackTrace", json!({}))["success"], false);
    assert_eq!(d.finish(), 0);
}

#[test]
fn it_exits_with_two_when_given_arguments() {
    let o = yomi(&["dap", "extra"], "");
    assert_eq!(o.code, 2);
}

/// Sets one conditional breakpoint inside `twice` (where `n` is 1) and runs.
fn run_with_condition(test: &str, condition: &str) -> (Dap, Value) {
    let mut d = Dap::start(test);
    d.launch(json!({ "program": "$PATH", "stopOnEntry": false }));
    let r = d.request(
        "setBreakpoints",
        json!({ "source": { "path": "$PATH" }, "breakpoints": [{ "line": 2, "condition": condition }] }),
    );
    assert_eq!(r["body"]["breakpoints"][0]["verified"], true);
    d.request("configurationDone", json!({}));
    let stopped = d.event("stopped");
    (d, stopped)
}

#[test]
fn a_true_condition_stops_at_the_breakpoint() {
    let (mut d, stopped) = run_with_condition("dap_cond_true", "n == 1");
    assert_eq!(stopped["body"]["reason"], "breakpoint");
    let frame = &d.request("stackTrace", json!({}))["body"]["stackFrames"][0];
    assert_eq!(frame["name"], "twice");
    assert_eq!(d.finish(), 0);
}

#[test]
fn a_false_condition_runs_on_to_the_stop_point() {
    let (d, stopped) = run_with_condition("dap_cond_false", "n > 1");
    assert_eq!(stopped["body"]["reason"], "step");
    assert!(stopped["body"]["description"].is_string());
    assert_eq!(d.finish(), 0);
}

#[test]
fn a_condition_that_cannot_be_decided_stops_and_says_why() {
    let (d, stopped) = run_with_condition("dap_cond_error", "nothing == 1");
    assert_eq!(stopped["body"]["reason"], "breakpoint");
    assert!(d.output().contains("nothing"), "{}", d.output());
    assert_eq!(d.finish(), 0);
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

/// Breaks inside `twice` (called with 1, 2 and 3) and returns the value of `n` at the first stop.
fn first_stop_n(test: &str, breakpoint: Value) -> Option<String> {
    let mut d = Dap::start_with(test, THRICE);
    d.launch(json!({ "program": "$PATH", "stopOnEntry": false }));
    let r = d.request(
        "setBreakpoints",
        json!({ "source": { "path": "$PATH" }, "breakpoints": [breakpoint] }),
    );
    assert_eq!(r["body"]["breakpoints"][0]["verified"], true);
    d.request("configurationDone", json!({}));
    let stopped = d.event("stopped");
    let n = (stopped["body"]["reason"] == "breakpoint").then(|| {
        let frames = d.request("stackTrace", json!({}));
        let id = frames["body"]["stackFrames"][0]["id"].clone();
        let v = d.request("evaluate", json!({ "expression": "n", "frameId": id }));
        v["body"]["result"].as_str().unwrap().to_string()
    });
    d.request("disconnect", json!({}));
    n
}

#[test]
fn a_hit_condition_stops_on_the_counted_hit() {
    assert_eq!(
        first_stop_n("dap_hit_eq", json!({ "line": 2, "hitCondition": "2" })).as_deref(),
        Some("2")
    );
    assert_eq!(
        first_stop_n("dap_hit_ge", json!({ "line": 2, "hitCondition": ">= 3" })).as_deref(),
        Some("3")
    );
    assert_eq!(
        first_stop_n("dap_hit_mod", json!({ "line": 2, "hitCondition": "% 2" })).as_deref(),
        Some("2")
    );
}

#[test]
fn hits_are_counted_only_while_the_condition_is_true() {
    let bp = json!({ "line": 2, "condition": "n > 1", "hitCondition": "2" });
    assert_eq!(first_stop_n("dap_hit_and_cond", bp).as_deref(), Some("3"));
}

#[test]
fn a_malformed_hit_condition_is_not_verified() {
    let mut d = Dap::start("dap_hit_bad");
    d.launch(json!({ "program": "$PATH", "stopOnEntry": false }));
    let r = d.request(
        "setBreakpoints",
        json!({ "source": { "path": "$PATH" }, "breakpoints": [{ "line": 2, "hitCondition": "% 0" }] }),
    );
    assert_eq!(r["body"]["breakpoints"][0]["verified"], false);
    assert_eq!(d.finish(), 0);
}

/// Sets a logpoint inside `twice` (called with 1, 2 and 3) and runs to the end. Returns the whole `console` output.
fn run_logpoint(test: &str, breakpoint: Value) -> (Value, String) {
    let mut d = Dap::start_with(test, THRICE);
    d.launch(json!({ "program": "$PATH", "stopOnEntry": false }));
    let r = d.request(
        "setBreakpoints",
        json!({ "source": { "path": "$PATH" }, "breakpoints": [breakpoint] }),
    );
    let verified = r["body"]["breakpoints"][0].clone();
    d.request("configurationDone", json!({}));
    let stopped = d.event("stopped");
    assert_eq!(
        stopped["body"]["reason"], "step",
        "a logpoint does not stop"
    );
    let console: String = d
        .seen
        .iter()
        .filter(|m| m["event"] == "output" && m["body"]["category"] == "console")
        .map(|m| m["body"]["output"].as_str().unwrap_or("").to_string())
        .collect();
    d.request("disconnect", json!({}));
    (verified, console)
}

#[test]
fn a_logpoint_prints_the_message_and_does_not_stop() {
    let (bp, out) = run_logpoint(
        "dap_log",
        json!({ "line": 2, "logMessage": "n={n}, y={nothing}" }),
    );
    assert_eq!(bp["verified"], true);
    assert_eq!(
        out,
        "n=1, y=<nothing: undefined>\nn=2, y=<nothing: undefined>\nn=3, y=<nothing: undefined>\n"
    );
}

#[test]
fn a_logpoint_follows_condition_and_hit_condition() {
    let bp =
        json!({ "line": 2, "condition": "n > 1", "hitCondition": ">= 2", "logMessage": "n={n}" });
    let (_, out) = run_logpoint("dap_log_cond", bp);
    assert_eq!(out, "n=3\n");
}

#[test]
fn a_malformed_log_message_is_not_verified() {
    let mut d = Dap::start("dap_log_bad");
    d.launch(json!({ "program": "$PATH", "stopOnEntry": false }));
    let r = d.request(
        "setBreakpoints",
        json!({ "source": { "path": "$PATH" }, "breakpoints": [{ "line": 2, "logMessage": "{n" }] }),
    );
    assert_eq!(r["body"]["breakpoints"][0]["verified"], false);
    assert_eq!(d.finish(), 0);
}

const THREE_LINES: &str = "label start {
    一番目
    二番目
    三番目
}
";

/// Runs to the first stop point of `THREE_LINES`.
fn at_first_line(test: &str) -> Dap {
    let mut d = Dap::start_with(test, THREE_LINES);
    d.launch(json!({ "program": "$PATH", "stopOnEntry": false }));
    d.request("configurationDone", json!({}));
    d.event("stopped");
    d
}

/// Answers the stop point and waits for the next one.
fn answer(d: &mut Dap) {
    d.request("evaluate", json!({ "expression": "", "context": "repl" }));
    d.event("stopped");
}

fn shown(d: &Dap, text: &str) -> usize {
    d.output().matches(text).count()
}

#[test]
fn step_back_returns_to_the_stop_point_before() {
    let mut d = at_first_line("dap_back");
    // There is nothing before the first stop point.
    assert_eq!(d.request("stepBack", json!({}))["success"], false);
    answer(&mut d);
    assert_eq!(shown(&d, "二番目"), 1);
    assert_eq!(d.request("stepBack", json!({}))["success"], true);
    assert_eq!(d.event("stopped")["body"]["reason"], "step");
    assert_eq!(shown(&d, "一番目"), 2, "{}", d.output());
    // It waits for an answer again, and going forward shows the second line once more.
    answer(&mut d);
    assert_eq!(shown(&d, "二番目"), 2);
    assert_eq!(d.finish(), 0);
}

#[test]
fn reverse_continue_goes_back_to_the_oldest_stop_point() {
    let mut d = at_first_line("dap_reverse");
    answer(&mut d);
    answer(&mut d);
    assert_eq!(shown(&d, "三番目"), 1);
    assert_eq!(d.request("reverseContinue", json!({}))["success"], true);
    d.event("stopped");
    assert_eq!(shown(&d, "一番目"), 2, "{}", d.output());
    assert_eq!(d.request("reverseContinue", json!({}))["success"], false);
    assert_eq!(d.finish(), 0);
}

#[test]
fn step_back_from_a_paused_line_goes_to_the_stop_point_just_passed() {
    let mut d = Dap::start_with("dap_back_paused", THREE_LINES);
    d.launch(json!({ "program": "$PATH", "stopOnEntry": false }));
    d.request(
        "setBreakpoints",
        json!({ "source": { "path": "$PATH" }, "breakpoints": [{ "line": 3 }] }),
    );
    d.request("configurationDone", json!({}));
    d.event("stopped");
    // Answer the first stop point with `next`, which pauses before the second line.
    d.request("evaluate", json!({ "expression": "", "context": "repl" }));
    assert_eq!(d.event("stopped")["body"]["reason"], "breakpoint");
    assert_eq!(d.request("stepBack", json!({}))["success"], true);
    d.event("stopped");
    assert_eq!(shown(&d, "一番目"), 2, "{}", d.output());
    assert_eq!(d.finish(), 0);
}

#[test]
fn set_variable_writes_a_local_and_refuses_bad_requests() {
    let mut d = Dap::start_with("dap_set_variable", THRICE);
    d.launch(json!({ "program": "$PATH", "stopOnEntry": false }));
    d.request(
        "setBreakpoints",
        json!({ "source": { "path": "$PATH" }, "breakpoints": [{ "line": 8 }] }),
    );
    d.request("configurationDone", json!({}));
    d.event("stopped");
    let set = |d: &mut Dap, name: &str, value: &str| {
        d.request(
            "setVariable",
            json!({ "variablesReference": 1, "name": name, "value": value }),
        )
    };
    let ok = set(&mut d, "a", " 100 ");
    assert_eq!(ok["success"], true, "{ok}");
    assert_eq!(ok["body"]["value"], "100");
    let vars = d.request("variables", json!({ "variablesReference": 1 }));
    let shown = vars["body"]["variables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "a")
        .unwrap()
        .clone();
    assert_eq!(shown["value"], "100");
    assert_eq!(set(&mut d, "a", "abc")["success"], false);
    assert_eq!(set(&mut d, "a", "1.5")["success"], false);
    assert_eq!(set(&mut d, "nothing", "1")["success"], false);
    assert_eq!(d.finish(), 0);
}

#[test]
fn restart_runs_the_script_again_from_the_start() {
    let mut d = at_first_line("dap_restart");
    answer(&mut d);
    assert_eq!(shown(&d, "二番目"), 1);
    assert_eq!(d.request("restart", json!({}))["success"], true);
    d.event("stopped");
    // The first line is shown again, and going on shows the second line once more.
    assert_eq!(shown(&d, "一番目"), 2, "{}", d.output());
    answer(&mut d);
    assert_eq!(shown(&d, "二番目"), 2);
    assert_eq!(d.finish(), 0);
}

#[test]
fn evaluate_takes_an_expression_for_a_watch_and_a_hover() {
    let mut d = Dap::start_with("dap_evaluate_expr", THRICE);
    d.launch(json!({ "program": "$PATH", "stopOnEntry": false }));
    d.request(
        "setBreakpoints",
        json!({ "source": { "path": "$PATH" }, "breakpoints": [{ "line": 8 }] }),
    );
    d.request("configurationDone", json!({}));
    d.event("stopped");
    let eval = |d: &mut Dap, text: &str| {
        d.request(
            "evaluate",
            json!({ "expression": text, "context": "watch", "frameId": 0 }),
        )
    };
    // A name is looked up as before; an expression is evaluated.
    assert_eq!(eval(&mut d, "a")["body"]["result"], "2");
    assert_eq!(eval(&mut d, "a + 1")["body"]["result"], "3");
    assert_eq!(eval(&mut d, "[a, a * 2]")["body"]["result"], "[2, 4]");
    assert_eq!(eval(&mut d, "nothing")["success"], false);
    assert_eq!(eval(&mut d, "a +")["success"], false);
    assert_eq!(d.finish(), 0);
}

const FAILING: &str = "fn share(total: int, people: int) -> int {
    let each = total / people
    return each
}

label start {
    let gold = 120
    最初の行
    let n = share(gold, 0)
    n
}
";

/// Runs `FAILING` to its runtime error, answering the stop point on the way.
fn at_error(test: &str, filters: Option<Value>) -> Dap {
    let mut d = Dap::start_with(test, FAILING);
    let init = d.request("initialize", json!({}));
    assert_eq!(init["body"]["supportsExceptionInfoRequest"], true);
    assert_eq!(
        init["body"]["exceptionBreakpointFilters"][0]["filter"],
        "error"
    );
    assert_eq!(
        init["body"]["exceptionBreakpointFilters"][0]["default"],
        true
    );
    d.request(
        "launch",
        json!({ "program": "$PATH", "stopOnEntry": false }),
    );
    if let Some(f) = filters {
        d.request("setExceptionBreakpoints", json!({ "filters": f }));
    }
    d.request("configurationDone", json!({}));
    d.event("stopped");
    d.request("continue", json!({}));
    d.request("evaluate", json!({ "expression": "", "context": "repl" }));
    d
}

#[test]
fn a_runtime_error_stops_and_can_be_inspected() {
    let mut d = at_error("dap_error", Some(json!(["error"])));
    let stop = d.event("stopped");
    assert_eq!(stop["body"]["reason"], "exception");
    assert!(d.output().contains("division by zero"), "{}", d.output());
    let info = d.request("exceptionInfo", json!({ "threadId": 1 }));
    assert_eq!(info["body"]["exceptionId"], "division_by_zero");
    let frames = d.request("stackTrace", json!({}));
    let frames = frames["body"]["stackFrames"].as_array().unwrap();
    assert_eq!(frames[0]["name"], "share");
    assert_eq!(frames[0]["line"], 2);
    assert_eq!(
        d.request(
            "evaluate",
            json!({ "expression": "total + 1", "context": "watch", "frameId": 0 })
        )["body"]["result"],
        "121"
    );
    assert_eq!(
        d.request(
            "setVariable",
            json!({ "variablesReference": 1, "name": "people", "value": "1" })
        )["success"],
        false
    );
    // Going back to the stop point before is allowed; running on is not
    assert_eq!(d.request("stepBack", json!({}))["success"], true);
    d.event("stopped");
    assert_eq!(d.finish(), 0);
}

#[test]
fn continuing_after_a_runtime_error_ends_the_script() {
    let mut d = at_error("dap_error_continue", None);
    assert_eq!(d.event("stopped")["body"]["reason"], "exception");
    assert_eq!(d.request("continue", json!({}))["success"], true);
    d.event("terminated");
    assert_eq!(d.event("exited")["body"]["exitCode"], 1);
    assert_eq!(d.finish(), 0);
}

#[test]
fn without_the_error_filter_a_runtime_error_ends_the_script() {
    let mut d = at_error("dap_error_off", Some(json!([])));
    d.event("terminated");
    assert_eq!(d.event("exited")["body"]["exitCode"], 1);
    assert!(!d.seen.iter().any(|m| m["body"]["reason"] == "exception"));
    assert_eq!(d.finish(), 0);
}

/// The text of a section of the CLI spec (from its heading to the next `## `), or `None` when the spec is not there.
fn cli_spec_section(heading: &str) -> Option<String> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../spec/host/06-cli/19-dap.md"
    );
    let text = std::fs::read_to_string(path).ok()?;
    let start = text.find(heading)?;
    let rest = &text[start + heading.len()..];
    Some(rest[..rest.find("\n## ").unwrap_or(rest.len())].to_string())
}

#[test]
fn the_capabilities_of_initialize_are_those_in_the_spec() {
    let Some(section) = cli_spec_section("## 6.19") else {
        return;
    };
    let row = section
        .lines()
        .find(|l| l.starts_with("| `initialize` |"))
        .expect("the spec has a row for initialize");
    let listed = &row[..row.find("ほかは持たない").unwrap_or(row.len())];
    let mut in_spec: Vec<String> = listed
        .split('`')
        .filter(|w| w.starts_with("supports"))
        .map(str::to_string)
        .collect();
    in_spec.sort();
    let mut d = Dap::start("dap_spec_caps");
    let init = d.request("initialize", json!({}));
    let mut actual: Vec<String> = init["body"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(k, v)| k.starts_with("supports") && **v == true)
        .map(|(k, _)| k.clone())
        .collect();
    actual.sort();
    assert_eq!(actual, in_spec);
    assert!(listed.contains("exceptionBreakpointFilters"));
    for f in init["body"]["exceptionBreakpointFilters"]
        .as_array()
        .unwrap()
    {
        assert!(
            listed.contains(&format!("`{}`", f["filter"].as_str().unwrap())),
            "{f}"
        );
    }
    assert_eq!(d.finish(), 0);
}

#[test]
fn launch_starts_the_label_with_args() {
    let mut d = Dap::start_with(
        "dap_args",
        "label greet(n: int, m: int = 5) {\n    let s = n + m\n    end\n}\n",
    );
    d.request("initialize", json!({}));
    let ok = d.request(
        "launch",
        json!({ "program": "$PATH", "start": "greet", "args": [2] }),
    );
    assert_eq!(ok["success"], true, "{ok}");
    d.request("configurationDone", json!({}));
    assert_eq!(d.event("stopped")["body"]["reason"], "entry");
    let frame = &d.request("stackTrace", json!({ "threadId": 1 }))["body"]["stackFrames"][0];
    assert_eq!(frame["name"], "greet");
    assert_eq!(d.finish(), 0);

    let mut d = Dap::start_with("dap_args_bad", "label greet(n: int) {\n    end\n}\n");
    d.request("initialize", json!({}));
    let bad = d.request(
        "launch",
        json!({ "program": "$PATH", "start": "greet", "args": ["x"] }),
    );
    assert_eq!(bad["success"], false, "{bad}");
    let bad = d.request(
        "launch",
        json!({ "program": "$PATH", "start": "greet", "args": 3 }),
    );
    assert_eq!(bad["success"], false, "{bad}");
}
