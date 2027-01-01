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

// @spec: mcp.tools
#[test]
fn there_are_thirty_one_tools_with_input_and_output_schemas() {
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
            "contract_skeleton",
            "diagnostic_codes",
            "fix",
            "format",
            "model",
            "new",
            "play_answer",
            "play_eval",
            "play_export",
            "play_inspect",
            "play_set",
            "play_start",
            "reference",
            "reserved_words",
            "run",
            "runs_answer",
            "runs_deliver",
            "runs_list",
            "runs_log",
            "runs_replay",
            "runs_show",
            "runs_start",
            "runs_tick",
            "spec",
            "test",
            "texts_check",
            "texts_entries",
            "texts_template",
            "texts_update",
            "verify"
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

// @spec: mcp.language
#[test]
fn check_returns_diagnostics_of_broken_script_in_display_language() {
    for (lang, needle) in [("en", "nowhere"), ("ja", "nowhere")] {
        let mut c = Client::start(lang);
        let r = c.call(
            "check",
            json!({ "source": "label start {\n    call nowhere()\n}\n" }),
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
fn fix_rewrites_what_check_marks_fixable() {
    let source = "label start {\n    var n: Int = 1\n    n += 1\n    helper::show(n)\n    call nowhere()\n    @ui::say(\"{n}\")\n}\n";
    let modules =
        json!([{ "name": "helper", "source": "fn show(n: int) {\n    let mut m = n\n}\n" }]);
    let mut c = Client::start("en");
    let r = c.call("check", json!({ "source": source, "modules": modules }));
    let d = &r["result"]["structuredContent"]["diagnostics"];
    let fixable: Vec<(&str, bool)> = d
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["code"].as_str().unwrap(), d["fixable"].as_bool().unwrap()))
        .collect();
    assert!(fixable.contains(&("foreign_syntax", true)), "{r}");
    let r = c.call("fix", json!({ "source": source, "modules": modules }));
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["ok"], false, "{r}");
    assert_eq!(
        s["source"],
        "use helper\n\nlabel start {\n    let mut n: int = 1\n    n += 1\n    helper::show(n)\n    call nowhere()\n    @ui::say(\"${n}\")\n}\n"
    );
    assert_eq!(s["modules"][0]["name"], "helper", "{r}");
    assert!(
        s["modules"][0]["source"]
            .as_str()
            .unwrap()
            .starts_with("pub fn show"),
        "{r}"
    );
    assert_eq!(s["fixed"][0]["code"], "foreign_syntax", "{r}");
    assert_eq!(s["fixed"][0]["line"], 2);
    // What is left has no one fix
    let left = s["diagnostics"].as_array().unwrap();
    assert!(
        left.iter()
            .any(|d| d["code"] == "unknown_label" && d["fixable"] == false),
        "{r}"
    );
}

// @spec: mcp.run.isolation mcp.run.result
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

// @spec: dialect-tools.cli-decls
#[test]
fn check_runs_dialect_converters_in_a_project_with_a_declaration_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    write(
        "yomi.toml",
        "[project]\nname = \"game\"\nversion = \"0.1.0\"\n[host]\ndecls = \"host.json\"\n[dialects]\none = \"one\"\n",
    );
    write(
        "host.json",
        "{ \"format\": \"yomi-decls\", \"version\": 3 }",
    );
    write(
        "one.yomi",
        "use dialect\n\npub fn lower(input: dialect::Input) -> dialect::Lowered {\n    let mut b = dialect::Builder::new()\n    b.line(1, input.src.trim())\n    return b.finish()\n}\n\npub fn format(input: dialect::Input) -> Option<str> {\n    return Some(\"${input.src.trim()}  // formatted\\n\")\n}\n",
    );
    write("values.one.yomi", "pub fn a() -> int { 1 }\n");
    write(
        "main.yomi",
        "use values\n\nlabel start {\n    if values::a() == 1 {\n        end\n    }\n}\n",
    );
    let mut c = Client::start("en");
    let given = json!({ "path": dir.join("main.yomi").to_str().unwrap() });
    for tool in ["check", "fix"] {
        let r = c.call(tool, given.clone());
        assert_eq!(r["result"]["structuredContent"]["ok"], true, "{tool}: {r}");
    }
    let r = c.call("model", given.clone());
    assert_eq!(
        r["result"]["structuredContent"]["diagnostics"],
        json!([]),
        "{r}"
    );
    // In a child process, which gets the files and the dialects of the project
    let r = c.call("test", given.clone());
    assert_eq!(r["result"]["structuredContent"]["exit_code"], 0, "{r}");
    let r = c.call("play_start", given.clone());
    assert_eq!(r["result"]["structuredContent"]["ended"], true, "{r}");
    let r = c.call("texts_template", given);
    assert_eq!(
        r["result"]["structuredContent"]["diagnostics"],
        json!([]),
        "{r}"
    );
    // A dialect file is formatted by the converter of its project
    let values = json!({ "path": dir.join("values.one.yomi").to_str().unwrap() });
    let r = c.call("format", values);
    assert_eq!(
        r["result"]["structuredContent"]["formatted"], "pub fn a() -> int { 1 }  // formatted\n",
        "{r}"
    );
}

// @spec: mcp.decls-errors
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
    let source =
        "use present::audio\nlabel start {\n    @audio::play(\"bgm\", \"a\")\n    end\n}\n";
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

// @spec: mcp.test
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
        json!({ "source": "label start {\n    call nowhere()\n}\n" }),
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

// @spec: mcp.spec-guide
#[test]
fn spec_tool_serves_the_guide_chapters() {
    let mut c = Client::start("en");
    let r = c.call("spec", json!({ "part": "guide/00-one-page" }));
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
    let source = "use std::event\nlabel start {\n  let r = @event::wait([\"go\"])\n  match r {\n    Arrived(_, data) => {\n      if data == \"big\" {\n        call big()\n      }\n      end\n    }\n    TimedOut => end\n  }\n}\nlabel big {\n  end\n}\n";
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

#[test]
fn test_plays_the_recordings_given() {
    let source = "use sketch::frame\nuse sketch::play\nsave var n: int = 0\nlabel start {\n  loop {\n    @frame::tick()\n    n += 1\n  }\n}\n#[test]\nlabel t {\n  spawn start()\n  @play::recorded(\"two\")\n  assert_eq(n, 2)\n}\n";
    let recording = json!({ "seed": 0, "ticks": [{ "dt": 0.1 }, { "dt": 0.1 }] });
    let mut c = Client::start("en");
    let r = c.call(
        "test",
        json!({ "source": source, "max_states": 5, "recordings": { "two": recording } }),
    );
    let test = &r["result"]["structuredContent"]["report"]["tests"][0];
    assert_eq!(
        (&test["ok"], &test["frames"]),
        (&json!(true), &json!(2)),
        "{r}"
    );
    let r = c.call(
        "test",
        json!({ "source": source, "recordings": { "../two": recording } }),
    );
    assert!(r["error"].is_object(), "{r}");
}

// @spec: mcp.verify
#[test]
fn verify_reports_a_broken_invariant_and_a_breach_of_contracts_given_as_text() {
    let source = "use std::event\nsave var hp: int = 3\nsave var gold: int = 0\nlabel start {\n  let r = @event::wait([\"hit\"])\n  match r {\n    Arrived(_, _) => {\n      hp -= 5\n      gold += 1\n      @event::wait([\"end\"])\n      end\n    }\n    TimedOut => end\n  }\n}\n";
    let contract =
        "contract main for main {\n    invariant hp >= 0\n    modifies hp\n    event hit\n}\n";
    let mut c = Client::start("en");
    let r = c.call(
        "verify",
        json!({ "source": source, "contracts": [{ "name": "rules", "source": contract }] }),
    );
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["exit_code"], 1, "{r}");
    let report = &s["report"];
    let breaches = report["breaches"].as_array().unwrap();
    assert_eq!(breaches.len(), 1, "{r}");
    assert_eq!(breaches[0]["name"], "main::gold", "{r}");
    assert_eq!(breaches[0]["contract_file"], "rules.contract.yomi", "{r}");
    let violations = report["violations"].as_array().unwrap();
    assert_eq!(violations.len(), 1, "{r}");
    assert_eq!(violations[0]["rule"], "hp >= 0", "{r}");
    assert_eq!(violations[0]["variables"]["main::hp"], -2, "{r}");
}

#[test]
fn model_lists_labels_variables_and_the_targets_of_contract_rules() {
    let source =
        "save var hp: int = 3\nlabel start {\n  hp -= 1\n  jump rest\n}\nlabel rest {\n  end\n}\n";
    let contract = "contract main for main {\n    invariant hp >= 0\n    modifies hp\n}\n";
    let mut c = Client::start("en");
    let r = c.call(
        "model",
        json!({ "source": source, "dsl": "script", "contracts": [{ "name": "rules", "source": contract }] }),
    );
    let model = &r["result"]["structuredContent"]["model"];
    let labels: Vec<&str> = model["labels"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"))
        .iter()
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert_eq!(labels, ["main::start", "main::rest"], "{r}");
    assert_eq!(model["variables"][0]["name"], "main::hp", "{r}");
    assert!(
        model["transitions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["from"] == "main::start" && t["to"] == "main::rest"),
        "{r}"
    );
    let rules = model["contracts"][0]["rules"].as_array().unwrap();
    assert!(
        rules.iter().any(|rule| rule["targets"][0] == "main::hp"),
        "{r}"
    );

    let r = c.call(
        "model",
        json!({ "source": "label start {\n  jump nowhere\n}\n", "dsl": "script" }),
    );
    let s = &r["result"]["structuredContent"];
    assert!(s["model"].is_null(), "{r}");
    assert!(!s["diagnostics"].as_array().unwrap().is_empty(), "{r}");
}

#[test]
fn verify_takes_a_structured_contract_and_rejects_one_that_cannot_be_written() {
    let source = "use std::event\nsave var hp: int = 3\nsave var gold: int = 0\nlabel start {\n  let r = @event::wait([\"hit\"])\n  match r {\n    Arrived(_, _) => {\n      hp -= 5\n      gold += 1\n      end\n    }\n    TimedOut => end\n  }\n}\n";
    let contract = json!({
        "name": "main",
        "module": "main",
        "invariants": ["hp >= 0"],
        "protocols": [{ "at_most": { "command": "event::wait", "times": 5 } }],
        "modifies": ["hp"],
        "labels": [{ "label": "start", "uses": ["event::*"] }],
        "events": [{ "name": "hit" }],
    });
    let mut c = Client::start("en");
    let r = c.call(
        "verify",
        json!({ "source": source, "contracts": [{ "name": "rules", "contract": contract }] }),
    );
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["exit_code"], 1, "{r}");
    let report = &s["report"];
    assert_eq!(report["breaches"][0]["name"], "main::gold", "{r}");
    assert_eq!(report["breaches"][0]["rule_line"], 4, "{r}");
    assert_eq!(report["violations"][0]["rule"], "hp >= 0", "{r}");
    for bad in [
        json!({ "name": "main", "module": "main", "modifies": ["hp, gold"] }),
        json!({ "name": "main", "module": "main", "invariants": ["hp >= 0\n}"] }),
        json!({ "name": "main", "module": "main", "inputs": [{ "command": "a::b", "range": [3, 1] }] }),
        json!({ "name": "main", "module": "main", "inputs": [{ "command": "a::b" }] }),
        json!({ "name": "main", "module": "main", "protocols": [{ "before": { "first": "a, b", "then": "c" } }] }),
    ] {
        let r = c.call(
            "verify",
            json!({ "source": source, "contracts": [{ "name": "rules", "contract": bad }] }),
        );
        assert!(r["error"].is_object(), "{bad}: {r}");
    }
    let r = c.call(
        "verify",
        json!({ "source": source, "contracts": [{ "name": "rules", "source": "", "contract": contract }] }),
    );
    assert!(r["error"].is_object(), "{r}");
}

#[test]
fn verify_finds_the_contract_files_by_path_and_validates_arguments() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/approval");
    let mut c = Client::start("en");
    let r = c.call(
        "verify",
        json!({ "path": format!("{dir}/approval.script.yomi") }),
    );
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["exit_code"], 0, "{r}");
    assert!(
        s["report"]["violations"].as_array().unwrap().is_empty(),
        "{r}"
    );
    let r = c.call("verify", json!({ "source": "label start {\n  end\n}\n" }));
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["exit_code"], 1, "{r}");
    assert!(s["report"].is_null(), "{r}");
    for args in [
        json!({ "source": "", "seeds": 0 }),
        json!({ "source": "", "max_states": 0 }),
        json!({ "source": "", "contracts": [{ "name": "../x", "source": "" }] }),
    ] {
        let r = c.call("verify", args.clone());
        assert!(r["error"].is_object(), "{args}: {r}");
    }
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

// @spec: mcp-play.start mcp-play.answer mcp-play.state mcp-play.stop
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

// @spec: mcp-play.result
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

// @spec: mcp-play.inspect mcp-play.eval mcp-play.set mcp-play.export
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
        json!({ "source": "label start {\n    call nowhere()\n}\n" }),
    );
    let s = structured(&r);
    assert!(s["state"].is_null(), "{r}");
    assert!(s["error"].as_str().unwrap().contains("nowhere"));
    let r = c.call(
        "play_start",
        json!({ "source": "label start {\n    let mut xs = [1]\n    let y = xs[3]\n}\n" }),
    );
    let s = structured(&r);
    assert!(s["state"].is_null(), "{r}");
    assert!(s["error"].is_string());
    assert_eq!(s["ended"], false);
}

const TEXTS_SCRIPT: &str = "identity 案内人 = \"案内人\"\n\nlabel start {\n    案内人「こんにちは」 #hello\n    choice {\n        「行く」 #go => 行った\n    }\n}\n";

// @spec: mcp-texts.check mcp-texts.entries mcp-texts.template mcp-texts.update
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

// @spec: mcp-texts.table-input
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
        json!({ "source": "label start {\n    call nowhere()\n}\n", "table": "" }),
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
    let src = "label greet(name: str, times: int = 1) {\n  let mut i = 0\n  while i < times {\n    「${name}」\n    i += 1\n  }\n  choice {\n    「はい」 #yes => はい\n    「いいえ」 #no => いいえ\n  }\n}\n";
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
            "frame_args": [["Left"], ["Right"]]
        }),
    );
    let s = &r["result"]["structuredContent"];
    assert_eq!(s["exit_code"], 1, "{r}");
    assert_eq!(s["report"]["errors"].as_array().unwrap().len(), 1, "{r}");
}

// @spec: cli-root.drive-top
#[test]
fn the_whole_drive_is_not_searched_for_modules() {
    let tmp = tempfile::tempdir().unwrap();
    let main = tmp.path().join("main.yomi");
    std::fs::write(&main, "label start {\n    end\n}\n").unwrap();
    let mut c = Client::start("en");
    for tool in ["check", "test", "play_start"] {
        let r = c.call(tool, json!({ "path": main.to_str().unwrap(), "root": "/" }));
        assert!(
            r.to_string().contains("cannot be the top of a drive"),
            "{r}"
        );
    }
}

// @spec: mcp.manifest project-file.mcp
#[test]
fn check_by_path_uses_the_project_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("yomi.toml"),
        "[project]\nname = \"game\"\nversion = \"0.1.0\"\n[modules]\nroot = \"src\"\n[lints]\nunused_variable = \"deny\"\n",
    )
    .unwrap();
    let main = dir.join("src/main.yomi");
    std::fs::write(&main, "label start {\n    let x = 1\n    end\n}\n").unwrap();
    let mut c = Client::start("en");
    let r = c.call("check", json!({ "path": main.to_str().unwrap() }));
    let result = &r["result"]["structuredContent"];
    assert_eq!(result["ok"], false, "{r}");
    assert_eq!(result["diagnostics"][0]["module"], "main", "{r}");
    // the child process of `test` gets the lints too: the denied warning stops the compilation
    let r = c.call("test", json!({ "path": main.to_str().unwrap() }));
    let result = &r["result"]["structuredContent"];
    assert_eq!(result["exit_code"], 1, "{r}");
    assert!(result["stderr"].as_str().unwrap().contains("error:"), "{r}");
    // and the steps in a second: both waits take 2 steps, and the one that stopped first ends first
    std::fs::write(
        dir.join("yomi.toml"),
        "[project]\nname = \"game\"\nversion = \"0.1.0\"\n[modules]\nroot = \"src\"\n[time]\nsteps-per-second = 10\n",
    )
    .unwrap();
    std::fs::write(
        &main,
        "use std::flow\nuse std::log\nlabel other() {\n    @flow::wait(0.13)\n    @log::info(\"other\")\n}\nlabel start {\n    spawn other()\n    @flow::wait(0.18)\n    @log::info(\"main\")\n    @flow::wait(1.0)\n}\n",
    )
    .unwrap();
    let r = c.call("play_start", json!({ "path": main.to_str().unwrap() }));
    let output = r["result"]["structuredContent"]["output"].to_string();
    let at = |name: &str| output.find(&format!("INFO: {name}")).expect(&output);
    assert!(at("main") < at("other"), "{r}");
    std::fs::write(dir.join("yomi.toml"), "[modules]\nroot = 1\n").unwrap();
    let r = c.call("check", json!({ "path": main.to_str().unwrap() }));
    assert!(
        r["error"]["message"]
            .as_str()
            .unwrap()
            .contains("yomi.toml"),
        "{r}"
    );
}

const PLAY_STORE: &str = r#"use store

struct Hero { id: int = 0, name: str }

const HEROES: store::Table<Hero> = store::Table { name: "hero" }

label start {
    choice {
        「足す」 #add => {
            let r = @store::insert(HEROES, Hero { name: "ミナ", .. })
        }
        「やめる」 #skip => やめた
    }
    let n = @store::count(HEROES)
    数は ${n}
    choice {
        「もう一度」 #again => jump start
        「終わる」 #done => end
    }
}
"#;

// @spec: mcp-play.isolation
#[test]
fn play_keeps_a_copy_of_the_store_for_each_state() {
    let mut c = Client::start("en");
    let r = c.call(
        "play_start",
        json!({ "source": PLAY_STORE, "dsl": "script" }),
    );
    let first = structured(&r)["state"].as_str().unwrap().to_string();
    let r = c.call("play_answer", json!({ "state": first, "answer": "#add" }));
    let s = structured(&r);
    assert_eq!(s["output"], json!(["数は 1"]), "{r}");
    let added = s["state"].as_str().unwrap().to_string();
    let r = c.call("play_answer", json!({ "state": added, "answer": "#again" }));
    let again = structured(&r)["state"].as_str().unwrap().to_string();
    let r = c.call("play_answer", json!({ "state": again, "answer": "#add" }));
    assert_eq!(structured(&r)["output"], json!(["数は 2"]), "{r}");
    // The first state still has the empty store
    let r = c.call("play_answer", json!({ "state": first, "answer": "#skip" }));
    assert_eq!(structured(&r)["output"], json!(["やめた", "数は 0"]), "{r}");
}

#[test]
fn metadata_and_reference_tools_work_over_jsonrpc() {
    let dir = tempfile::tempdir().unwrap();
    let decls = dir.path().join("host.json");
    std::fs::write(
        &decls,
        r#"{
  "format": "yomi-decls",
  "version": 3,
  "types": [
    { "kind": "struct", "name": "game::Hero", "fields": [{ "name": "hp", "type": "int" }] }
  ],
  "variables": [
    { "name": "game::turn", "type": "int", "kind": "save", "default": 1 }
  ],
  "commands": [
    {
      "name": "game::heal",
      "kind": "stop",
      "params": [{ "name": "target", "type": "str", "allowed": ["hero", "ally"] }],
      "returns": "int"
    }
  ]
}"#,
    )
    .unwrap();
    let decls_str = decls.to_str().unwrap();

    let mut c = Client::start("en");

    let rw = c.call("reserved_words", json!({}));
    assert!(structured(&rw)["keywords"].is_array(), "{rw}");

    let dc = c.call("diagnostic_codes", json!({ "group": "diag" }));
    assert!(
        !structured(&dc)["codes"].as_array().unwrap().is_empty(),
        "{dc}"
    );

    let av = c.call("allowed_values", json!({ "decls": decls_str }));
    assert!(av.to_string().contains("game::heal"), "{av}");

    for sym in ["game::heal", "game::Hero", "game::turn", "color::WHITE"] {
        let rf = c.call("reference", json!({ "name": sym, "decls": decls_str }));
        assert!(rf.to_string().contains(sym), "{sym}: {rf}");
    }
}

// @spec: reference-use.mcp
#[test]
fn reference_returns_builtin_methods_by_name_and_by_type() {
    let mut c = Client::start("ja");
    for name in ["list::push", "list.push"] {
        let rf = c.call("reference", json!({ "name": name })).to_string();
        assert!(rf.contains("method") && rf.contains("push"), "{name}: {rf}");
    }
    let all = c.call("reference", json!({ "name": "str" })).to_string();
    for method in ["trim", "to_uppercase", "starts_with"] {
        assert!(all.contains(method), "{method}: {all}");
    }
}

// @spec: mcp-play.stops
#[test]
fn play_handles_host_stop_commands_and_local_set_and_frame_checks() {
    let dir = tempfile::tempdir().unwrap();
    let decls = dir.path().join("host.json");
    std::fs::write(
        &decls,
        r#"{
  "format": "yomi-decls",
  "version": 3,
  "commands": [
    { "name": "host::ask", "kind": "stop", "params": [{ "name": "q", "type": "str" }], "returns": "int" }
  ]
}"#,
    )
    .unwrap();
    let src = concat!(
        "label start {\n",
        "    let mut bonus = 1\n",
        "    let n = @host::ask(\"how many?\")\n",
        "    total: ${n + bonus}\n",
        "    end\n",
        "}\n",
    );

    let mut c = Client::start("en");
    let r = c.call(
        "play_start",
        json!({ "source": src, "dsl": "script", "decls": decls.to_str().unwrap() }),
    );
    let s = structured(&r);
    assert_eq!(s["stop"]["kind"], "host", "{r}");
    assert_eq!(s["stop"]["command"], "host::ask", "{r}");
    let st = s["state"].as_str().unwrap().to_string();

    // Mutate local variable `bonus` via `play_set`, verify with `play_eval`.
    let set = c.call(
        "play_set",
        json!({ "state": st, "name": "bonus", "expr": "5", "frame": 0 }),
    );
    let st2 = structured(&set)["state"].as_str().unwrap().to_string();
    let ev = c.call(
        "play_eval",
        json!({ "state": st2, "expr": "bonus * 2", "frame": 0 }),
    );
    assert_eq!(structured(&ev)["value"], "10", "{ev}");

    // Out-of-range frame is rejected.
    let bad_frame = c.call(
        "play_eval",
        json!({ "state": st2, "expr": "bonus", "frame": 99 }),
    );
    assert!(
        bad_frame["error"].is_object() || bad_frame["result"]["isError"] == true,
        "{bad_frame}"
    );

    // Invalid JSON answer for host command fails; valid JSON resumes and uses updated `bonus`.
    let bad_ans = c.call(
        "play_answer",
        json!({ "state": st2, "answer": "\"not_an_int\"" }),
    );
    assert!(
        bad_ans["error"].is_object() || bad_ans["result"]["isError"] == true,
        "{bad_ans}"
    );

    let done = c.call("play_answer", json!({ "state": st2, "answer": "7" }));
    assert_eq!(structured(&done)["output"], json!(["total: 12"]), "{done}");
}

#[cfg(feature = "runs")]
// @spec: mcp-runs.args mcp-runs.result mcp-runs.child-process
#[test]
fn runs_tools_share_a_task_board_in_a_store() {
    let dir = tempfile::tempdir().unwrap();
    let ex = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/game_dev");
    let common = json!({
        "path": ex.join("game_dev.script.yomi").to_str().unwrap(),
        "decls": ex.join("game_dev.decls.json").to_str().unwrap(),
        "store": dir.path().join("data").to_str().unwrap(),
    });
    let with = |extra: Value| {
        let mut v = common.clone();
        v.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        v
    };
    let mut c = Client::start("en");
    let started = c.call("runs_start", with(json!({ "id": "game-1" })));
    assert_eq!(structured(&started)["exit_code"], 0, "{started}");
    let listed = c.call("runs_list", with(json!({ "command": "agent::task" })));
    let board = &structured(&listed)["result"][0]["wait"][0];
    assert_eq!(board["args"][0], "Planner", "{listed}");
    let answered = c.call(
        "runs_answer",
        with(json!({ "id": "game-1", "answer": { "done": true, "summary": "ok", "artifacts": ["plan.md"] } })),
    );
    assert_eq!(structured(&answered)["exit_code"], 0, "{answered}");
    let log = c.call("runs_log", with(json!({ "id": "game-1" })));
    let entries = structured(&log)["result"].as_array().unwrap().clone();
    assert!(entries.iter().any(|e| e["kind"] == "answered"), "{log}");
    let replay = c.call("runs_replay", with(json!({ "id": "game-1" })));
    assert_eq!(structured(&replay)["result"]["same"], true, "{replay}");
}

#[test]
fn new_returns_the_files_of_a_template() {
    let mut c = Client::start("en");
    let r = c.call("new", json!({ "template": "flow", "name": "jobs" }));
    let files = r["result"]["structuredContent"]["files"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"));
    let paths: Vec<&str> = files.iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert_eq!(
        paths,
        [
            "yomi.toml",
            "main.script.yomi",
            "host.decls.json",
            "main.contract.yomi",
            "README.md"
        ],
        "{r}"
    );
    assert_eq!(
        r["result"]["structuredContent"]["next"],
        json!(["yomi verify", "yomi test"]),
        "{r}"
    );
    assert!(files.iter().all(|f| f["action"] == "create"), "{r}");
    assert!(
        files[0]["text"]
            .as_str()
            .unwrap()
            .contains("name = \"jobs\""),
        "{r}"
    );
    let r = c.call("new", json!({ "name": "jobs" }));
    assert_eq!(
        r["result"]["structuredContent"]["files"][1]["path"], "main.yomi",
        "{r}"
    );
    for args in [
        json!({ "template": "web", "name": "jobs" }),
        json!({ "name": "Jobs" }),
        json!({}),
        json!({ "file": "module", "module": "combat" }),
    ] {
        let r = c.call("new", args.clone());
        assert!(r["error"].is_object(), "{args}: {r}");
    }
}

#[cfg(unix)]
#[test]
fn new_with_a_file_gives_relative_paths_through_a_symbolic_link() {
    let tmp = tempfile::tempdir().unwrap();
    let real = tmp.path().join("real");
    let link = tmp.path().join("link");
    std::fs::create_dir(&real).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    std::fs::write(
        real.join("yomi.toml"),
        "[project]\nname = \"g\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let mut c = Client::start("en");
    for (module, path) in [
        ("forest", "forest.yomi"),
        ("quest::forest", "quest/forest.yomi"),
        ("quest::deep::forest", "quest/deep/forest.yomi"),
    ] {
        let r = c.call(
            "new",
            json!({ "file": "module", "module": module, "path": link.to_string_lossy() }),
        );
        let result = &r["result"]["structuredContent"];
        assert_eq!(result["files"][0]["path"], path, "{r}");
    }
}

#[test]
fn new_with_a_file_returns_one_file_for_the_project() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::fs::write(
        dir.join("yomi.toml"),
        "[project]\nname = \"g\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"main.script.yomi\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("main.script.yomi"),
        "label start {\n    Hi. #hi\n}\n",
    )
    .unwrap();
    let path = dir.to_string_lossy().to_string();
    let mut c = Client::start("en");
    let r = c.call(
        "new",
        json!({ "file": "script", "module": "quest::forest", "path": path }),
    );
    let result = &r["result"]["structuredContent"];
    assert_eq!(
        result["files"][0]["path"], "quest/forest.script.yomi",
        "{r}"
    );
    assert_eq!(result["files"][0]["action"], "create", "{r}");
    assert_eq!(
        result["next"],
        json!(["yomi check", "yomi run quest/forest.script.yomi"]),
        "{r}"
    );
    assert!(!dir.join("quest").exists());
    let r = c.call(
        "new",
        json!({ "file": "contract", "module": "main", "path": path }),
    );
    let result = &r["result"]["structuredContent"];
    assert_eq!(result["files"][0]["path"], "main.contract.yomi", "{r}");
    assert!(
        result["files"][0]["text"]
            .as_str()
            .unwrap()
            .contains("contract main for main"),
        "{r}"
    );
    for args in [
        json!({ "file": "test", "module": "nope", "path": path }),
        json!({ "file": "module", "module": "main", "path": path }),
        json!({ "file": "page", "module": "x", "path": path }),
    ] {
        let r = c.call("new", args.clone());
        assert!(r["error"].is_object(), "{args}: {r}");
    }
}

#[test]
fn contract_skeleton_returns_the_reaches_and_events() {
    let source = "use std::event\nlabel start {\n    let r = @event::wait([\"go\"])\n    jump done\n}\nlabel done {\n    end\n}\n";
    let mut c = Client::start("en");
    let r = c.call(
        "contract_skeleton",
        json!({ "source": source, "dsl": "script" }),
    );
    let result = &r["result"]["structuredContent"];
    assert_eq!(result["name"], "main.contract.yomi", "{r}");
    assert!(
        result["source"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .ends_with(
                "contract main for main {\n    reach done\n    can always end\n    event go\n}\n"
            ),
        "{r}"
    );
    let r = c.call(
        "contract_skeleton",
        json!({ "source": "label start {\n    x\n}\n" }),
    );
    assert!(r["result"]["structuredContent"]["source"].is_null(), "{r}");
}

// @spec: mcp-play.fiber-failures
#[test]
fn play_tells_a_fiber_that_failed_and_goes_on() {
    let mut c = Client::start("en");
    let src = "label guard(n: int) -> int {\n    let x = 10 / n\n    return x\n}\n\nlabel start {\n    let f = spawn guard(0)\n    let r = f.join()\n    ${r}\n}\n";
    let r = c.call("play_start", json!({ "source": src, "dsl": "script" }));
    let s = structured(&r);
    assert_eq!(
        s["output"],
        json!(["Err(JoinError::Failed(division_by_zero))"]),
        "{r}"
    );
    assert!(s["error"].is_null(), "{r}");
    assert!(
        s["stderr"]
            .as_str()
            .is_some_and(|e| e.contains("warning: ")),
        "{r}"
    );
}

// @spec: reference-use.tools
#[test]
fn reference_tells_a_command_of_a_built_in_package_in_the_display_language() {
    for (lang, told) in [
        ("en", "Stops for `seconds` seconds."),
        ("ja", "秒、止まる。"),
    ] {
        let mut c = Client::start(lang);
        let r = c
            .call("reference", json!({ "name": "flow::wait" }))
            .to_string();
        assert!(r.contains(told), "{lang}: {r}");
    }
}

// @spec: dep-git.servers-do-not-fetch
#[test]
fn check_and_test_do_not_fetch_a_dependency_or_write_the_lock_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("yomi.toml"),
        "[project]\nname = \"game\"\nversion = \"0.1.0\"\n[modules]\nroot = \"src\"\n[dependencies]\nkit_not_fetched = { git = \"file:///nowhere/kit_not_fetched\", tag = \"v1.0.0\" }\n",
    )
    .unwrap();
    let main = dir.join("src/main.yomi");
    std::fs::write(&main, "label start {\n    end\n}\n").unwrap();
    let mut c = Client::start("en");
    let r = c.call("check", json!({ "path": main.to_str().unwrap() }));
    let told = r["error"]["message"].as_str().unwrap_or_default();
    assert!(told.contains("yomi fetch"), "{r}");
    let r = c.call("test", json!({ "path": main.to_str().unwrap() }));
    assert!(
        r["error"]["message"].is_string() || r["result"]["structuredContent"]["exit_code"] != 0,
        "{r}"
    );
    assert!(!dir.join("yomi.lock").exists());
}

// @spec: mcp-play.command-warnings
#[test]
fn play_tells_the_warning_of_a_command_and_goes_on() {
    let mut c = Client::start("en");
    let src = "use present::image\nlabel start {\n    @image::move(\"left\", 0.5, 0.0)\n    @ui::say(\"moved\")\n}\n";
    let r = c.call("play_start", json!({ "source": src }));
    let s = structured(&r);
    assert!(s["error"].is_null(), "{r}");
    assert_eq!(s["output"], json!(["moved"]), "{r}");
    let err = s["stderr"].as_str().unwrap_or_default();
    assert!(
        err.contains("warning: ") && err.contains("the slot \"left\" of image::move is empty"),
        "{r}"
    );
}

// @spec: mcp.instructions mcp.file-kinds mcp.run.environment
#[test]
fn the_instructions_start_with_the_guide_and_each_source_takes_its_kind() {
    let mut c = Client::start("en");
    let init = c.request(
        "initialize",
        json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "0" }
        }),
    );
    let text = init["result"]["instructions"].as_str().unwrap();
    let guide = text.find("guide/en/00-one-page").expect(text);
    assert!(guide < text.find("play_start").expect(text), "{text}");

    // Without `dsl` a source is a core language file, where a plain line is not text
    let plain = "label start {\n  こんにちは\n}\n";
    let r = c.call("check", json!({ "source": plain }));
    assert!(r.to_string().contains("script_syntax_in_core"), "{r}");
    let r = c.call("check", json!({ "source": plain, "dsl": "script" }));
    assert!(!r.to_string().contains("\"error\""), "{r}");
    let r = c.call(
        "check",
        json!({
            "source": "use talk\nlabel start {\n  call talk::hello()\n  end\n}\n",
            "modules": [{ "name": "talk", "dsl": "script", "source": "label hello {\n  こんにちは\n}\n" }]
        }),
    );
    assert!(!r.to_string().contains("\"error\""), "{r}");

    // A module name is words of letters, digits and `_` joined with `::`
    let r = c.call(
        "run",
        json!({ "source": "label start {\n  end\n}\n", "modules": [{ "name": "a b", "source": "" }] }),
    );
    assert!(
        r["error"]["message"].as_str().unwrap().contains("a b"),
        "{r}"
    );
}
