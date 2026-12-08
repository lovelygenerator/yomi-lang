//! Checks `yomi mcp` by actually running it with JSON-RPC over standard input and output.

#![cfg(feature = "mcp")]

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Client {
    fn start(lang: &str) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
            .arg("mcp")
            .env("YOMI_CLI_LANG", lang)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("yomi mcp を起動できる");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut c = Client {
            child,
            stdin,
            stdout,
            next_id: 1,
        };
        let init = c.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "test", "version": "0" }
            }),
        );
        assert!(init["result"]["serverInfo"]["name"] == "yomi", "{init}");
        c.send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
        c
    }

    fn send(&mut self, v: Value) {
        writeln!(self.stdin, "{v}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let mut line = String::new();
            assert!(
                self.stdout.read_line(&mut line).unwrap() > 0,
                "サーバーが閉じた"
            );
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["id"] == json!(id) {
                return v;
            }
        }
    }

    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.request(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        )
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn there_are_eighteen_tools_with_input_and_output_schemas() {
    let mut c = Client::start("en");
    let list = c.request("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().unwrap();
    let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "allowed_values",
            "check",
            "diagnostic_codes",
            "format",
            "play_answer",
            "play_eval",
            "play_export",
            "play_inspect",
            "play_set",
            "play_start",
            "reserved_words",
            "run",
            "spec",
            "test",
            "texts_check",
            "texts_entries",
            "texts_template",
            "texts_update"
        ]
    );
    assert!(tools.iter().all(|t| t["inputSchema"].is_object()));
    // The same tools as the table of the spec (section 6.11)
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../spec/host/06-cli/11-mcp.md"
    );
    if let Ok(text) = std::fs::read_to_string(path) {
        let start = text.find("## 6.11").unwrap();
        let section = &text[start..];
        let table = &section[section.find("| ツール | 内容 |").unwrap()..];
        let mut in_spec: Vec<&str> = table
            .lines()
            .skip(2)
            .map_while(|l| l.strip_prefix("| `"))
            .map(|l| &l[..l.find('`').unwrap()])
            .collect();
        in_spec.sort_unstable();
        assert_eq!(names, in_spec);
    }
}

#[test]
fn check_returns_diagnostics_of_broken_script_in_display_language() {
    for (lang, needle) in [("en", "nowhere"), ("ja", "nowhere")] {
        let mut c = Client::start(lang);
        let r = c.call(
            "check",
            json!({ "source": "label start {\n    jump nowhere\n}\n" }),
        );
        let s = &r["result"]["structuredContent"];
        assert_eq!(s["ok"], false, "{r}");
        let msg = s["diagnostics"][0]["message"].as_str().unwrap();
        assert!(msg.contains(needle), "{lang}: {msg}");
        if lang == "ja" {
            assert!(!msg.is_ascii(), "{msg}");
        }
    }
}

#[test]
fn run_executes_script_in_isolation_and_reads_choice_answers_from_stdin() {
    let mut c = Client::start("en");
    let r = c.call(
        "run",
        json!({
            "dsl": "script",
            "source": "label start {\n  こんにちは\n  choice {\n    「はい」 #yes => yes\n    「いいえ」 #no => no\n  }\n  end\n}\n",
            "input": "1\n",
            "seed": 1
        }),
    );
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["timed_out"], false, "{r}");
    assert_eq!(s["exit_code"], 0, "{r}");
    let out = s["stdout"].as_str().unwrap();
    assert!(out.contains("こんにちは") && out.contains("yes"), "{out}");
}

#[test]
fn run_rejects_invalid_module_names_and_missing_entry_file() {
    let mut c = Client::start("en");
    let r = c.call(
        "run",
        json!({ "source": "", "modules": [{ "name": "../x", "source": "" }] }),
    );
    assert!(
        r["error"]["message"].as_str().unwrap().contains("../x"),
        "{r}"
    );
}

#[test]
fn format_returns_the_standard_form_or_the_syntax_errors() {
    let mut c = Client::start("en");
    let r = c.call("format", json!({ "source": "label start {\n  end\n}\n" }));
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["ok"], true, "{r}");
    assert_eq!(s["changed"], true);
    assert_eq!(s["formatted"], "label start {\n    end\n}\n");
    let r = c.call(
        "format",
        json!({ "source": "label start {\n  let x = (1 +\n}\n" }),
    );
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["ok"], false, "{r}");
    assert!(s["formatted"].is_null());
    assert!(!s["diagnostics"].as_array().unwrap().is_empty());
}

#[test]
fn check_with_decls_uses_the_registry_of_the_declaration_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let full = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/std.decls.json");
    // The same declarations without the `audio` package
    let mut reduced: Value = serde_json::from_str(&std::fs::read_to_string(full).unwrap()).unwrap();
    for key in ["commands", "packages"] {
        let list = reduced[key].as_array_mut().unwrap();
        list.retain(|x| x["package"] != "audio" && x["name"] != "audio");
    }
    let empty = dir.join("no-audio.decls.json");
    std::fs::write(&empty, reduced.to_string()).unwrap();
    let source = "use std::audio\nlabel start {\n    @audio::play(\"bgm\", \"a\")\n    end\n}\n";
    let mut c = Client::start("en");
    let r = c.call("check", json!({ "source": source }));
    assert_eq!(r["result"]["structuredContent"]["ok"], true, "{r}");
    let r = c.call("check", json!({ "source": source, "decls": full }));
    assert_eq!(r["result"]["structuredContent"]["ok"], true, "{r}");
    let r = c.call(
        "check",
        json!({ "source": source, "decls": empty.to_str().unwrap() }),
    );
    assert_eq!(r["result"]["structuredContent"]["ok"], false, "{r}");
    let r = c.call(
        "check",
        json!({ "source": source, "decls": dir.join("missing.json").to_str().unwrap() }),
    );
    assert!(
        r["error"]["message"]
            .as_str()
            .unwrap()
            .contains("declaration file"),
        "{r}"
    );
}

#[test]
fn test_explores_the_branches_and_leaves_out_the_golden_section() {
    let mut c = Client::start("en");
    let r = c.call(
        "test",
        json!({
            "dsl": "script",
            "source": "label start {\n  choice {\n    「はい」 #yes => yes\n    「いいえ」 #no => no\n  }\n}\nlabel yes {\n  end\n}\nlabel no {\n  end\n}\n",
        }),
    );
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["exit_code"], 0, "{r}");
    assert_eq!(s["timed_out"], false);
    let report = &s["report"];
    assert_eq!(report["paths"].as_array().unwrap().len(), 2, "{r}");
    assert!(report["golden"].is_null(), "{r}");
    assert!(report["errors"].as_array().unwrap().is_empty());
}

#[test]
fn test_reports_compile_errors_in_stderr_and_validates_arguments() {
    let mut c = Client::start("en");
    let r = c.call(
        "test",
        json!({ "source": "label start {\n    jump nowhere\n}\n" }),
    );
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["exit_code"], 1, "{r}");
    assert!(s["report"].is_null(), "{r}");
    assert!(s["stderr"].as_str().unwrap().contains("nowhere"), "{r}");
    for args in [
        json!({ "source": "", "seeds": 0 }),
        json!({ "source": "", "max_states": 0 }),
        json!({ "source": "", "max_states": 100001 }),
    ] {
        let r = c.call("test", args.clone());
        assert!(r["error"].is_object(), "{args}: {r}");
    }
}

#[test]
fn spec_tool_serves_the_guide_chapters() {
    let mut c = Client::start("en");
    let r = c.call("spec", json!({ "part": "guide/01-getting-started" }));
    let s = &r["result"]["structuredContent"];
    assert!(s["text"].as_str().unwrap().contains("yomi"), "{r}");
    assert!(
        s["parts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "guide/README"),
        "{r}"
    );
}

#[test]
fn test_tries_the_event_data_given_in_events() {
    let source = "use std::event\nlabel start {\n  let r = @event::wait([\"go\"])\n  match r {\n    Arrived(_, data) => {\n      if data == \"big\" {\n        jump big\n      }\n      end\n    }\n    TimedOut => end\n  }\n}\nlabel big {\n  end\n}\n";
    let mut c = Client::start("en");
    let r = c.call("test", json!({ "source": source }));
    let report = &r["result"]["structuredContent"]["report"];
    assert!(
        report["unreached_labels"]
            .as_array()
            .unwrap()
            .contains(&json!("main::big")),
        "{r}"
    );
    let r = c.call(
        "test",
        json!({ "source": source, "events": { "go": ["big", "small"] } }),
    );
    let report = &r["result"]["structuredContent"]["report"];
    assert_eq!(report["paths"].as_array().unwrap().len(), 2, "{r}");
    assert!(
        report["unreached_labels"].as_array().unwrap().is_empty(),
        "{r}"
    );
    let r = c.call(
        "test",
        json!({ "source": source, "events": { "a=b": ["x"] } }),
    );
    assert!(r["error"].is_object(), "{r}");
}

#[test]
fn test_reads_a_script_by_path_with_the_host_declarations_and_answers() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/host");
    let mut c = Client::start("en");
    let r = c.call(
        "test",
        json!({
            "path": format!("{dir}/main.script.yomi"),
            "decls": format!("{dir}/game.decls.json"),
            "answers": { "game::name": ["ミオ"] },
        }),
    );
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["exit_code"], 0, "{r}");
    assert_eq!(s["report"]["paths"].as_array().unwrap().len(), 4, "{r}");
    let r = c.call(
        "test",
        json!({ "path": format!("{dir}/main.script.yomi"), "decls": format!("{dir}/missing.json") }),
    );
    assert!(r["error"].is_object(), "{r}");
}

const PLAY: &str = r#"use std::event
use std::input

save var gold: int = 10

label start {
    いらっしゃい
    choice {
        「買う」 #buy => {
            gold -= 3
            残り ${gold}
        }
        「見る」 #look => 見るだけ
    }
    let name = @input::text("名前", "旅人", 10) #name
    let r = @event::wait(["ok"], Some(5.0)) #wait
    match r {
        Arrived(_, data) => 届いた ${data}
        TimedOut => 期限切れ
    }
    おわり ${name}
}
"#;

fn structured(v: &Value) -> &Value {
    &v["result"]["structuredContent"]
}

#[test]
fn play_steps_through_stops_and_branches_from_older_states() {
    let mut c = Client::start("en");
    let r = c.call(
        "play_start",
        json!({ "source": PLAY, "dsl": "script", "seed": 1 }),
    );
    let s = structured(&r);
    assert_eq!(s["output"], json!(["いらっしゃい"]), "{r}");
    assert_eq!(s["stop"]["kind"], "choice");
    assert_eq!(s["stop"]["choices"][0]["id"], "buy");
    assert_eq!(s["stop"]["choices"][1]["number"], 2);
    let first = s["state"].as_str().unwrap().to_string();

    let r = c.call("play_answer", json!({ "state": first, "answer": "#buy" }));
    let s = structured(&r);
    assert_eq!(s["output"], json!(["残り 7"]), "{r}");
    assert_eq!(s["stop"]["kind"], "input");
    let named = s["state"].as_str().unwrap().to_string();
    assert_ne!(named, first);

    // The older state is still there: try the other branch
    let r = c.call("play_answer", json!({ "state": first, "answer": "2" }));
    assert_eq!(structured(&r)["output"], json!(["見るだけ"]), "{r}");

    let r = c.call("play_answer", json!({ "state": named, "answer": "勇者" }));
    let s = structured(&r);
    assert_eq!(s["stop"]["kind"], "event", "{r}");
    let waiting = s["state"].as_str().unwrap().to_string();

    let r = c.call(
        "play_answer",
        json!({ "state": waiting, "answer": "ok 荷物" }),
    );
    let s = structured(&r);
    assert_eq!(s["output"], json!(["届いた 荷物", "おわり 勇者"]), "{r}");
    assert_eq!(s["ended"], true);
    assert!(s["state"].is_null());

    let r = c.call("play_answer", json!({ "state": waiting, "answer": "" }));
    assert_eq!(structured(&r)["output"][0], "期限切れ", "{r}");
}

#[test]
fn play_rejects_answers_that_do_not_fit_and_unknown_states() {
    let mut c = Client::start("en");
    let r = c.call(
        "play_start",
        json!({ "source": PLAY, "dsl": "script", "seed": 1 }),
    );
    let state = structured(&r)["state"].as_str().unwrap().to_string();
    for answer in ["3", "#nope", "x"] {
        let r = c.call("play_answer", json!({ "state": state, "answer": answer }));
        assert!(
            r["error"].is_object() || r["result"]["isError"] == true,
            "{answer}: {r}"
        );
    }
    let r = c.call("play_answer", json!({ "state": state, "answer": "1" }));
    assert!(structured(&r)["state"].is_string(), "{r}");
    let r = c.call("play_inspect", json!({ "state": "p999" }));
    assert!(
        r["error"].is_object() || r["result"]["isError"] == true,
        "{r}"
    );
}

#[test]
fn play_inspects_evaluates_sets_and_exports() {
    let mut c = Client::start("en");
    let r = c.call(
        "play_start",
        json!({ "source": PLAY, "dsl": "script", "seed": 1 }),
    );
    let first = structured(&r)["state"].as_str().unwrap().to_string();
    let r = c.call("play_answer", json!({ "state": first, "answer": "1" }));
    let state = structured(&r)["state"].as_str().unwrap().to_string();

    let r = c.call("play_inspect", json!({ "state": state }));
    let s = structured(&r);
    assert_eq!(s["stop"]["command"], "input::text", "{r}");
    assert_eq!(s["frames"][0]["name"], "start");
    let gold = s["globals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == "gold")
        .unwrap();
    assert_eq!(gold["value"], "7");

    let r = c.call("play_eval", json!({ "state": state, "expr": "gold * 2" }));
    assert_eq!(structured(&r)["value"], "14", "{r}");
    assert_eq!(structured(&r)["type"], "int");
    let r = c.call("play_eval", json!({ "state": state, "expr": "gold +" }));
    assert!(structured(&r)["error"].is_string(), "{r}");

    let r = c.call(
        "play_set",
        json!({ "state": state, "name": "gold", "expr": "100" }),
    );
    let changed = structured(&r)["state"].as_str().unwrap().to_string();
    assert_ne!(changed, state, "{r}");
    let r = c.call("play_eval", json!({ "state": changed, "expr": "gold" }));
    assert_eq!(structured(&r)["value"], "100", "{r}");
    let r = c.call("play_eval", json!({ "state": state, "expr": "gold" }));
    assert_eq!(structured(&r)["value"], "7", "{r}");
    for (name, expr) in [("nothing", "1"), ("gold", "\"x\"")] {
        let r = c.call(
            "play_set",
            json!({ "state": state, "name": name, "expr": expr }),
        );
        assert!(
            r["error"].is_object() || r["result"]["isError"] == true,
            "{name}: {r}"
        );
    }

    let r = c.call("play_export", json!({ "state": changed }));
    let s = structured(&r);
    assert!(!s["save"].as_str().unwrap().is_empty(), "{r}");
    assert!(s["persistent"].is_string());
}

#[test]
fn play_reports_compile_errors_and_runtime_errors() {
    let mut c = Client::start("en");
    let r = c.call(
        "play_start",
        json!({ "source": "label start {\n    jump nowhere\n}\n" }),
    );
    let s = structured(&r);
    assert!(s["state"].is_null(), "{r}");
    assert!(s["error"].as_str().unwrap().contains("nowhere"));
    let r = c.call(
        "play_start",
        json!({ "source": "label start {\n    let xs = [1]\n    let y = xs[3]\n}\n" }),
    );
    let s = structured(&r);
    assert!(s["state"].is_null(), "{r}");
    assert!(s["error"].is_string());
    assert_eq!(s["ended"], false);
}

const TEXTS_SCRIPT: &str = "identity 案内人 = \"案内人\"\n\nlabel start {\n    案内人「こんにちは」 #hello\n    choice {\n        「行く」 #go => 行った\n    }\n}\n";

#[test]
fn texts_tools_make_check_update_and_list_tables() {
    let mut c = Client::start("en");
    let r = c.call(
        "texts_template",
        json!({ "source": TEXTS_SCRIPT, "dsl": "script", "language": "en" }),
    );
    let template = structured(&r)["table"].as_str().unwrap().to_string();
    assert!(template.starts_with("@lang en"), "{r}");
    assert!(template.contains("main::start#hello"));

    let r = c.call(
        "texts_check",
        json!({ "source": TEXTS_SCRIPT, "dsl": "script", "table": template }),
    );
    let s = structured(&r);
    assert_eq!(s["issues"], json!([]), "{r}");
    assert_eq!(s["errors"], 0);

    let partial = "@lang en\nmain::start#hello\t「Hello」\nmain::gone#x\tOld\n";
    let r = c.call(
        "texts_check",
        json!({ "source": TEXTS_SCRIPT, "dsl": "script", "table": partial }),
    );
    let s = structured(&r);
    let codes: Vec<&str> = s["issues"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["code"].as_str().unwrap())
        .collect();
    assert!(
        codes.contains(&"missing") && codes.contains(&"unused"),
        "{r}"
    );
    assert!(s["warnings"].as_u64().unwrap() >= 2);

    let r = c.call(
        "texts_entries",
        json!({ "source": TEXTS_SCRIPT, "dsl": "script", "table": partial }),
    );
    let s = structured(&r);
    assert_eq!(s["language"], "en", "{r}");
    let hello = s["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["key"] == "main::start#hello")
        .unwrap();
    assert_eq!(hello["translation"], "「Hello」");
    assert_eq!(hello["status"], "ok");
    assert!(
        s["entries"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["status"] == "missing" && e["translation"].is_null())
    );
    assert_eq!(s["unused"], json!(["main::gone#x"]));

    let r = c.call(
        "texts_update",
        json!({ "source": TEXTS_SCRIPT, "dsl": "script", "table": partial }),
    );
    let s = structured(&r);
    assert_eq!(s["changed"], true, "{r}");
    assert!(!s["added"].as_array().unwrap().is_empty());
    assert!(
        s["table"]
            .as_str()
            .unwrap()
            .contains("main::start#hello\t「Hello」")
    );
    let r = c.call(
        "texts_update",
        json!({ "source": TEXTS_SCRIPT, "dsl": "script", "table": template }),
    );
    assert_eq!(structured(&r)["changed"], false, "{r}");
}

#[test]
fn texts_tools_reject_bad_tables_and_report_compile_errors() {
    let mut c = Client::start("en");
    for args in [
        json!({ "source": TEXTS_SCRIPT }),
        json!({ "source": TEXTS_SCRIPT, "dsl": "script", "table": "", "table_path": "x.texts" }),
        json!({ "source": TEXTS_SCRIPT, "dsl": "script", "table_path": "/nonexistent/x.texts" }),
        json!({ "source": TEXTS_SCRIPT, "dsl": "script", "table": "no tab here\n" }),
    ] {
        let r = c.call("texts_check", args.clone());
        assert!(
            r["error"].is_object() || r["result"]["isError"] == true,
            "{args}: {r}"
        );
    }
    let r = c.call(
        "texts_check",
        json!({ "source": "label start {\n    jump nowhere\n}\n", "table": "" }),
    );
    let s = structured(&r);
    assert!(!s["diagnostics"].as_array().unwrap().is_empty(), "{r}");
    let r = c.call(
        "texts_template",
        json!({ "source": TEXTS_SCRIPT, "dsl": "script", "keys_only": true }),
    );
    let table = structured(&r)["table"].as_str().unwrap().to_string();
    assert!(table.contains("main::start#hello\t\t@"), "{r}");
}

#[test]
fn run_test_and_play_start_take_arguments_of_the_start_label() {
    let src = "label greet(name: str, times: int = 1) {\n  let i = 0\n  while i < times {\n    「${name}」\n    i += 1\n  }\n  choice {\n    「はい」 #yes => はい\n    「いいえ」 #no => いいえ\n  }\n}\n";
    let mut c = Client::start("en");
    let r = c.call(
        "run",
        json!({ "source": src, "dsl": "script", "start": "greet", "args": ["勇者", 2], "input": "1\n" }),
    );
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["exit_code"], 0, "{r}");
    assert_eq!(
        s["stdout"].as_str().unwrap().matches("勇者").count(),
        2,
        "{r}"
    );
    let r = c.call(
        "test",
        json!({ "source": src, "dsl": "script", "start": "greet", "args": ["勇者"] }),
    );
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["report"]["paths"].as_array().unwrap().len(), 2, "{r}");
    let r = c.call(
        "play_start",
        json!({ "source": src, "dsl": "script", "start": "greet", "args": ["勇者"] }),
    );
    let s = structured(&r);
    assert_eq!(s["stop"]["kind"], "choice", "{r}");
    let r = c.call(
        "play_start",
        json!({ "source": src, "dsl": "script", "start": "greet", "args": [1] }),
    );
    assert!(structured(&r)["error"].as_str().is_some(), "{r}");
}

#[test]
fn test_explores_frames_with_frame_args() {
    let src = "enum Pad { Left, Right }\nsave var x: int = 0\n\nlabel update(p: Pad) {\n  if p == Right {\n    x += 1\n  }\n  if x > 1 {\n    let xs = [1]\n    x = xs[5]\n  }\n}\n";
    let mut c = Client::start("en");
    let r = c.call(
        "test",
        json!({
            "source": src,
            "start": "update",
            "frames": 2,
            "frame_args": [[{ "variant": "Left", "args": [] }], [{ "variant": "Right", "args": [] }]]
        }),
    );
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["exit_code"], 1, "{r}");
    assert_eq!(s["report"]["errors"].as_array().unwrap().len(), 1, "{r}");
}
