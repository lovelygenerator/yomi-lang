//! Checks `yomi lsp` by actually running it with LSP messages (JSON-RPC with Content-Length).

#![cfg(feature = "lsp")]

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl Client {
    fn start() -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
            .arg("lsp")
            .env("YOMI_CLI_LANG", "en")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("yomi lsp を起動できる");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Client {
            child,
            stdin,
            stdout,
            next_id: 1,
        }
    }

    fn send(&mut self, v: Value) {
        let body = v.to_string();
        write!(self.stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        self.stdin.flush().unwrap();
    }

    fn read(&mut self) -> Value {
        let mut len = 0usize;
        loop {
            let mut line = String::new();
            assert!(
                self.stdout.read_line(&mut line).unwrap() > 0,
                "サーバーが閉じた"
            );
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.strip_prefix("Content-Length: ") {
                len = n.parse().unwrap();
            }
        }
        let mut buf = vec![0u8; len];
        self.stdout.read_exact(&mut buf).unwrap();
        serde_json::from_slice(&buf).unwrap()
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }));
        loop {
            let v = self.read();
            if v["id"] == json!(id) {
                return v;
            }
        }
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    /// Waits for the next `publishDiagnostics` (for the given URI).
    fn diagnostics(&mut self, uri: &str) -> Value {
        loop {
            let v = self.read();
            if v["method"] == "textDocument/publishDiagnostics" && v["params"]["uri"] == uri {
                return v["params"]["diagnostics"].clone();
            }
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The `file://` URI from a path (`file:///C:/…` on Windows; the `\\?\` of `canonicalize` is removed).
fn file_uri(path: &std::path::Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.trim_start_matches("//?/");
    if text.starts_with('/') {
        format!("file://{text}")
    } else {
        format!("file:///{text}")
    }
}

// @spec: lsp.sync
#[test]
fn runs_from_initialize_through_diagnostics_hover_definition_completion_to_shutdown() {
    let dir = tempfile::tempdir().unwrap();
    let root = file_uri(&dir.path().canonicalize().unwrap());
    let uri = format!("{root}/main.yomi");
    let mut c = Client::start();
    let init = c.request(
        "initialize",
        json!({
            "processId": null,
            "capabilities": {},
            "rootUri": root,
        }),
    );
    let caps = &init["result"]["capabilities"];
    assert!(caps["hoverProvider"].as_bool().unwrap(), "{init}");
    assert!(caps["definitionProvider"].as_bool().unwrap());
    assert!(caps["completionProvider"].is_object());
    c.notify("initialized", json!({}));

    let text = "label start {\n  call nowhere()\n}\n\nlabel next {\n  end\n}\n";
    c.notify(
        "textDocument/didOpen",
        json!({ "textDocument": { "uri": uri, "languageId": "yomi", "version": 1, "text": text } }),
    );
    let diags = c.diagnostics(&uri);
    let first = &diags[0];
    assert_eq!(first["severity"], 1, "{diags}");
    assert_eq!(first["range"]["start"]["line"], 1);
    assert_eq!(first["source"], "yomi");

    // Fixing and sending again makes the errors disappear
    let fixed = "label start {\n  call next()\n}\n\nlabel next {\n  end\n}\n";
    c.notify(
        "textDocument/didChange",
        json!({
            "textDocument": { "uri": uri, "version": 2 },
            "contentChanges": [{ "text": fixed }]
        }),
    );
    let diags = c.diagnostics(&uri);
    assert!(
        diags.as_array().unwrap().iter().all(|d| d["severity"] != 1),
        "{diags}"
    );

    let at = json!({ "textDocument": { "uri": uri }, "position": { "line": 1, "character": 8 } });
    let def = c.request("textDocument/definition", at.clone());
    assert_eq!(def["result"]["range"]["start"]["line"], 4, "{def}");
    let hover = c.request("textDocument/hover", at);
    let value = hover["result"]["contents"]["value"].as_str().unwrap();
    assert!(value.contains("label next"), "{value}");
    let comp = c.request(
        "textDocument/completion",
        json!({ "textDocument": { "uri": uri }, "position": { "line": 1, "character": 7 } }),
    );
    let labels: Vec<&str> = comp["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["label"].as_str().unwrap())
        .collect();
    assert!(labels.contains(&"next"), "{labels:?}");

    let shutdown = c.request("shutdown", Value::Null);
    assert!(shutdown["error"].is_null(), "{shutdown}");
    c.notify("exit", Value::Null);
    assert!(c.child.wait().unwrap().success());
}

#[test]
fn migrations_file_is_not_treated_as_a_module() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.yomi"), "label start {\n  end\n}\n").unwrap();
    std::fs::write(
        dir.path().join("save.migrations.yomi"),
        "min_save_version 1\n",
    )
    .unwrap();
    let root = file_uri(&dir.path().canonicalize().unwrap());
    let uri = format!("{root}/main.yomi");
    let mut c = Client::start();
    c.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": root }),
    );
    c.notify("initialized", json!({}));
    c.notify(
        "textDocument/didOpen",
        json!({ "textDocument": { "uri": uri, "languageId": "yomi", "version": 1, "text": "label start {\n  end\n}\n" } }),
    );
    let diags = c.diagnostics(&uri);
    assert!(diags.as_array().unwrap().is_empty(), "{diags}");
}

#[test]
fn formatting_returns_one_edit_for_unformatted_text() {
    let dir = tempfile::tempdir().unwrap();
    let root = file_uri(&dir.path().canonicalize().unwrap());
    let uri = format!("{root}/main.yomi");
    let mut c = Client::start();
    let init = c.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": root }),
    );
    assert!(
        init["result"]["capabilities"]["documentFormattingProvider"]
            .as_bool()
            .unwrap()
    );
    c.notify("initialized", json!({}));
    c.notify(
        "textDocument/didOpen",
        json!({ "textDocument": { "uri": uri, "languageId": "yomi", "version": 1, "text": "label start {\n  end\n}\n" } }),
    );
    let r = c.request(
        "textDocument/formatting",
        json!({ "textDocument": { "uri": uri }, "options": { "tabSize": 4, "insertSpaces": true } }),
    );
    let edits = r["result"].as_array().unwrap();
    assert_eq!(edits.len(), 1, "{r}");
    assert_eq!(edits[0]["newText"], "label start {\n    end\n}\n");
}

/// The text of section 6.12 (`yomi lsp`) of the CLI spec, or `None` when the spec is not there.
fn lsp_spec() -> Option<String> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../spec/host/06-cli/12-lsp.md"
    );
    let text = std::fs::read_to_string(path).ok()?;
    let start = text.find("## 6.12")?;
    let rest = &text[start..];
    Some(rest[..rest.find("\n## 6.13").unwrap_or(rest.len())].to_string())
}

// @spec: lsp.features
#[test]
fn the_capabilities_are_the_requests_in_the_spec() {
    let Some(spec) = lsp_spec() else {
        return;
    };
    let mut in_spec: Vec<String> = spec
        .split('`')
        .filter(|w| w.starts_with("textDocument/") || w.starts_with("workspace/"))
        .filter(|w| {
            // Notifications and requests that come with another capability
            ![
                "textDocument/didOpen",
                "textDocument/didChange",
                "textDocument/didClose",
                "textDocument/publishDiagnostics",
                "textDocument/prepareRename",
            ]
            .contains(w)
        })
        .map(str::to_string)
        .collect();
    in_spec.sort();
    in_spec.dedup();
    let mut c = Client::start();
    let init = c.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": null }),
    );
    let mut actual: Vec<String> = init["result"]["capabilities"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(k, v)| k.ends_with("Provider") && !v.is_null() && **v != false)
        .map(|(k, _)| {
            let base = k.trim_end_matches("Provider");
            match base {
                "documentFormatting" => "textDocument/formatting".to_string(),
                "workspaceSymbol" => "workspace/symbol".to_string(),
                "semanticTokens" => "textDocument/semanticTokens/full".to_string(),
                other => format!("textDocument/{other}"),
            }
        })
        .collect();
    actual.sort();
    assert_eq!(actual, in_spec);
}

// @spec: workspace.lsp project-file.lsp lsp.script-scope
#[test]
fn documents_under_a_project_file_use_its_root_and_lints() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(base.join("game/src")).unwrap();
    std::fs::write(
        base.join("game/yomi.toml"),
        "[project]\nname = \"game\"\nversion = \"0.1.0\"\n[modules]\nroot = \"src\"\n[lints]\nunused_variable = \"deny\"\n[extra]\n",
    )
    .unwrap();
    let text = "label start {\n    let x = 1\n    end\n}\n";
    std::fs::write(base.join("game/src/main.yomi"), text).unwrap();
    let root = file_uri(&base);
    let uri = format!("{root}/game/src/main.yomi");
    let mut c = Client::start();
    c.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": root }),
    );
    c.notify("initialized", json!({}));
    c.notify(
        "textDocument/didOpen",
        json!({ "textDocument": { "uri": uri, "languageId": "yomi", "version": 1, "text": text } }),
    );
    let diags = c.diagnostics(&uri);
    let diags = diags.as_array().unwrap();
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0]["code"], "unused_variable");
    assert_eq!(diags[0]["severity"], 1);
    let toml_diags = c.diagnostics(&format!("{root}/game/yomi.toml"));
    assert_eq!(
        toml_diags[0]["code"], "project_file_unknown_key",
        "{toml_diags}"
    );
}

#[test]
fn store_tables_whose_struct_has_no_id_are_reported_on_the_project_file() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    std::fs::write(
        base.join("yomi.toml"),
        "[project]\nname = \"game\"\nversion = \"0.1.0\"\n[store.tables]\nhero = \"main::Hero\"\n",
    )
    .unwrap();
    let text = "struct Hero { name: str }\n";
    std::fs::write(base.join("main.yomi"), text).unwrap();
    let root = file_uri(&base);
    let uri = format!("{root}/main.yomi");
    let toml = format!("{root}/yomi.toml");
    let mut c = Client::start();
    c.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": root }),
    );
    c.notify("initialized", json!({}));
    c.notify(
        "textDocument/didOpen",
        json!({ "textDocument": { "uri": uri, "languageId": "yomi", "version": 1, "text": text } }),
    );
    let diags = c.diagnostics(&toml);
    assert_eq!(diags.as_array().unwrap().len(), 1, "{diags}");
    assert_eq!(diags[0]["code"], "project_file_store_table");
    assert_eq!(diags[0]["range"]["start"]["line"], 4);
    assert!(
        diags[0]["message"].as_str().unwrap().contains("id: int"),
        "{diags}"
    );
    c.notify(
        "textDocument/didChange",
        json!({
            "textDocument": { "uri": uri, "version": 2 },
            "contentChanges": [{ "text": "struct Hero { id: int, name: str }\n" }]
        }),
    );
    let diags = c.diagnostics(&toml);
    assert_eq!(diags, json!([]));
}

/// A converter for `name = number` lines whose problems carry a fix, with `actions` that doubles a value.
const KV: &str = r#"use dialect

fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut core = ""
    let mut lines: list<int> = []
    let mut problems: list<dialect::Problem> = []
    let mut n = 0
    for line in input.src.lines() {
        n += 1
        let parts = line.split("=")
        if parts.len() != 2 {
            let fix = dialect::Action::new("Add ` = 0`", [dialect::Edit::new(n, line.len() + 1, 0, " = 0")])
            problems.push(dialect::Problem::error(n, 1, "expected name = number").with_fix(fix.title, fix.edits))
            continue
        }
        core = "${core}pub fn ${parts[0].trim()}() -> int {\n    return ${parts[1].trim()}\n}\n"
        lines.push(n)
        lines.push(n)
        lines.push(n)
    }
    let mut b = dialect::Builder::new()
    b.core = core
    b.lines = lines
    b.problems = problems
    return b.finish()
}

fn actions(input: dialect::Input, line: int, col: int) -> list<dialect::Action> {
    let l = input.src.lines()[line - 1]
    return [dialect::Action::new("Double it", [dialect::Edit::new(line, l.len() + 1, 0, " * 2")])]
}
"#;

// @spec: lsp.dialects
#[test]
fn dialect_files_get_the_converters_fixes_and_rewrites() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    std::fs::create_dir_all(base.join("src")).unwrap();
    std::fs::write(
        base.join("yomi.toml"),
        "[project]\nname = \"game\"\nversion = \"0.1.0\"\n[modules]\nroot = \"src\"\n[dialects]\nkv = \"kv\"\n",
    )
    .unwrap();
    std::fs::write(base.join("src/kv.yomi"), KV).unwrap();
    let text = "a = 2\nb\n";
    std::fs::write(base.join("src/values.kv.yomi"), text).unwrap();
    let root = file_uri(&base);
    let uri = format!("{root}/src/values.kv.yomi");
    let mut c = Client::start();
    c.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": root }),
    );
    c.notify("initialized", json!({}));
    c.notify(
        "textDocument/didOpen",
        json!({ "textDocument": { "uri": uri, "languageId": "yomi", "version": 1, "text": text } }),
    );
    let diags = c.diagnostics(&uri);
    assert_eq!(diags[0]["code"], "dialect_error", "{diags}");
    let actions = c.request(
        "textDocument/codeAction",
        json!({
            "textDocument": { "uri": uri },
            "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 0 } },
            "context": { "diagnostics": diags },
        }),
    );
    let found: Vec<(&str, &str)> = actions["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| (a["title"].as_str().unwrap(), a["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(
        found,
        [
            ("Add ` = 0`", "quickfix"),
            ("Double it", "refactor.rewrite")
        ],
        "{actions}"
    );
    let fix = &actions["result"][0];
    assert_eq!(fix["isPreferred"], true);
    let edit = &fix["edit"]["changes"][&uri][0];
    assert_eq!(edit["range"]["start"], json!({ "line": 1, "character": 1 }));
    assert_eq!(edit["newText"], " = 0");
    let sem = c.request(
        "textDocument/semanticTokens/full",
        json!({ "textDocument": { "uri": uri } }),
    );
    assert!(sem["result"]["data"].is_array(), "{sem}");
}

// @spec: lsp.errors dialect-tokens.lsp
#[test]
fn lsp_wire_queries_semantic_tokens_lifecycle_and_unknown_method() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let main_path = base.join("main.yomi");
    let text = concat!(
        "struct Item { count: int }\n",
        "fn add(a: int, b: int) -> int {\n",
        "    return a + b\n",
        "}\n",
        "label start {\n",
        "    let n = add(1, 2)\n",
        "    let _ = n\n",
        "    end\n",
        "}\n",
    );
    std::fs::write(&main_path, text).unwrap();
    let root = file_uri(&base);
    let uri = file_uri(&main_path);

    let mut c = Client::start();
    c.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": root }),
    );
    c.notify("initialized", json!({}));
    c.notify(
        "textDocument/didOpen",
        json!({ "textDocument": { "uri": uri, "languageId": "yomi", "version": 1, "text": text } }),
    );
    assert_eq!(c.diagnostics(&uri), json!([]));

    // references (with and without declaration)
    let refs = c.request(
        "textDocument/references",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": 1, "character": 3 },
            "context": { "includeDeclaration": true },
        }),
    );
    assert_eq!(refs["result"].as_array().unwrap().len(), 2, "{refs}");

    // prepareRename and rename
    let prep = c.request(
        "textDocument/prepareRename",
        json!({ "textDocument": { "uri": uri }, "position": { "line": 1, "character": 3 } }),
    );
    assert!(prep["result"]["start"].is_object(), "{prep}");
    let ren = c.request(
        "textDocument/rename",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": 1, "character": 3 },
            "newName": "sum",
        }),
    );
    assert_eq!(
        ren["result"]["changes"][&uri].as_array().unwrap().len(),
        2,
        "{ren}"
    );

    // documentHighlight, documentSymbol, workspace/symbol
    let hl = c.request(
        "textDocument/documentHighlight",
        json!({ "textDocument": { "uri": uri }, "position": { "line": 1, "character": 3 } }),
    );
    assert_eq!(hl["result"].as_array().unwrap().len(), 2, "{hl}");

    let syms = c.request(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": uri } }),
    );
    assert!(
        syms["result"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "Item"),
        "{syms}"
    );

    let wsyms = c.request("workspace/symbol", json!({ "query": "add" }));
    assert!(
        wsyms["result"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["name"] == "add"),
        "{wsyms}"
    );

    // signatureHelp & inlayHint & semanticTokens/full (null for non-dialect core files)
    let sig = c.request(
        "textDocument/signatureHelp",
        json!({ "textDocument": { "uri": uri }, "position": { "line": 5, "character": 16 } }),
    );
    assert!(sig["result"]["signatures"].is_array(), "{sig}");

    let hints = c.request(
        "textDocument/inlayHint",
        json!({
            "textDocument": { "uri": uri },
            "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 8, "character": 0 } },
        }),
    );
    assert!(!hints["result"].as_array().unwrap().is_empty(), "{hints}");

    let sem = c.request(
        "textDocument/semanticTokens/full",
        json!({ "textDocument": { "uri": uri } }),
    );
    assert!(sem["result"].is_null(), "{sem}");

    // Unknown method returns JSON-RPC error.
    let unk = c.request("yomi/nonexistentMethod", json!({}));
    assert_eq!(unk["error"]["code"], -32601, "{unk}");

    // Parameters that cannot be read, and URIs that are not file:, are invalid parameters.
    let bad = c.request("textDocument/hover", json!({ "nope": 1 }));
    assert_eq!(bad["error"]["code"], -32602, "{bad}");
    let not_file = c.request(
        "textDocument/hover",
        json!({ "textDocument": { "uri": "untitled:Untitled-1" }, "position": { "line": 0, "character": 0 } }),
    );
    assert_eq!(not_file["error"]["code"], -32602, "{not_file}");

    // didSave, workspace/didChangeWatchedFiles, didClose
    c.notify(
        "textDocument/didSave",
        json!({ "textDocument": { "uri": uri } }),
    );
    c.notify(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": [{ "uri": uri, "type": 2 }] }),
    );
    c.notify(
        "textDocument/didClose",
        json!({ "textDocument": { "uri": uri } }),
    );
    // Server stays alive and answers shutdown cleanly.
    let shut = c.request("shutdown", json!(null));
    assert!(shut["error"].is_null(), "{shut}");
}

#[test]
fn lsp_decls_flag_loads_host_commands() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let decls_path = base.join("host.json");
    std::fs::write(
        &decls_path,
        r#"{
  "format": "yomi-decls",
  "version": 3,
  "commands": [
    { "name": "stage::bgm", "kind": "stop", "params": [{ "name": "id", "type": "str" }], "returns": null }
  ]
}"#,
    )
    .unwrap();
    let main_path = base.join("main.yomi");
    let text = "label start {\n    @stage::bgm(\"town\")\n    end\n}\n";
    std::fs::write(&main_path, text).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(["lsp", "--decls", decls_path.to_str().unwrap()])
        .env("YOMI_CLI_LANG", "en")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let mut c = Client {
        child,
        stdin,
        stdout,
        next_id: 1,
    };
    let root = file_uri(&base);
    let uri = file_uri(&main_path);
    c.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": root }),
    );
    c.notify("initialized", json!({}));
    c.notify(
        "textDocument/didOpen",
        json!({ "textDocument": { "uri": uri, "languageId": "yomi", "version": 1, "text": text } }),
    );
    assert_eq!(c.diagnostics(&uri), json!([]));
}

fn open(c: &mut Client, uri: &str, text: &str) {
    c.notify(
        "textDocument/didOpen",
        json!({ "textDocument": { "uri": uri, "languageId": "yomi", "version": 1, "text": text } }),
    );
}

// @spec: lsp.language
#[test]
fn the_display_language_comes_from_the_environment_and_not_from_lang() {
    let dir = tempfile::tempdir().unwrap();
    let root = file_uri(&dir.path().canonicalize().unwrap());
    let uri = format!("{root}/main.yomi");
    let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(["lsp", "--lang", "en"])
        .env("YOMI_CLI_LANG", "ja")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdin = child.stdin.take().unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let mut c = Client {
        child,
        stdin,
        stdout,
        next_id: 1,
    };
    c.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": root }),
    );
    c.notify("initialized", json!({}));
    open(&mut c, &uri, "label start {\n  let x = nope\n  end\n}\n");
    let diags = c.diagnostics(&uri);
    let message = diags[0]["message"].as_str().unwrap();
    assert!(message.contains("宣言されていない"), "{message}");
}

// @spec: lsp.contract-files
#[test]
fn a_contract_file_is_checked_against_its_scripts_and_is_not_a_script() {
    let dir = tempfile::tempdir().unwrap();
    let root = file_uri(&dir.path().canonicalize().unwrap());
    let script = format!("{root}/main.yomi");
    let contract = format!("{root}/main.contract.yomi");
    let mut c = Client::start();
    c.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": root }),
    );
    c.notify("initialized", json!({}));
    open(
        &mut c,
        &script,
        "save var n: int = 0\n\nlabel start {\n  n = 1\n  end\n}\n",
    );
    let diags = c.diagnostics(&script);
    assert!(
        diags.as_array().unwrap().iter().all(|d| d["severity"] != 1),
        "{diags}"
    );
    open(
        &mut c,
        &contract,
        "contract flow for main {\n    invariant n >= 0\n    invariant missing > 0\n}\n",
    );
    let diags = c.diagnostics(&contract);
    let diags = diags.as_array().unwrap();
    assert_eq!(diags.len(), 1, "{diags:?}");
    assert_eq!(diags[0]["range"]["start"]["line"], 2, "{diags:?}");
    assert_eq!(diags[0]["code"], "contract_invalid_expression", "{diags:?}");
}

// @spec: lsp.references.by-position lsp.references.traits lsp.references.type-dependent
#[test]
fn references_join_names_by_position_and_do_not_follow_types() {
    let dir = tempfile::tempdir().unwrap();
    let root = file_uri(&dir.path().canonicalize().unwrap());
    let uri = format!("{root}/main.yomi");
    let mut c = Client::start();
    c.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": root }),
    );
    c.notify("initialized", json!({}));
    let text = "trait Named {\n  fn name(self) -> str\n}\n\nstruct Hero {\n  n: str,\n}\n\nimpl Named for Hero {\n  fn name(self) -> str {\n    return self.n\n  }\n}\n\nfn show<T: Named>(x: T) -> str {\n  return Named::name(x)\n}\n\nlabel start {\n  let h = Hero { n: \"a\" }\n  let s = show(h)\n  let t = h.name()\n  let u = h.n\n  end\n}\n";
    open(&mut c, &uri, text);
    c.diagnostics(&uri);
    let mut lines = |line: u32, character: u32| {
        let r = c.request(
            "textDocument/references",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character },
                "context": { "includeDeclaration": true }
            }),
        );
        let mut at: Vec<u64> = r["result"]
            .as_array()
            .unwrap_or_else(|| panic!("{r}"))
            .iter()
            .map(|l| l["range"]["start"]["line"].as_u64().unwrap())
            .collect();
        at.sort();
        at
    };
    // The trait: its declaration, the `impl`, the bound and `Named::name(…)`
    assert_eq!(lines(0, 7), [0, 8, 14, 15]);
    // The method of the trait: its declaration, the method of the `impl` and `Named::name(…)`, but not `h.name()`
    assert_eq!(lines(1, 6), [1, 9, 15]);
    // The variable: its declaration, the argument, and the receivers of `h.name()` and `h.n`
    assert_eq!(lines(19, 6), [19, 20, 21, 22]);
    // `h.n` and `self.n` depend on the type of the value, so they are not found (the literal names its type)
    assert_eq!(lines(5, 2), [5, 19]);
}

// @spec: dialect-tools.cli-decls
#[test]
fn lsp_runs_dialect_converters_in_a_project_with_a_declaration_file() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let write = |name: &str, text: &str| std::fs::write(base.join(name), text).unwrap();
    write(
        "yomi.toml",
        "[project]\nname = \"game\"\nversion = \"0.1.0\"\n[host]\ndecls = \"host.json\"\n[dialects]\none = \"one\"\n",
    );
    write(
        "host.json",
        r#"{ "format": "yomi-decls", "version": 3, "commands": [
            { "name": "stage::bgm", "kind": "stop", "params": [{ "name": "id", "type": "str" }], "returns": null }
        ] }"#,
    );
    write(
        "one.yomi",
        "use dialect\n\npub fn lower(input: dialect::Input) -> dialect::Lowered {\n    let mut b = dialect::Builder::new()\n    for line in dialect::lines(input.src) {\n        b.line(line.number, line.text)\n    }\n    return b.finish()\n}\n",
    );
    let values = "pub fn a() -> int { 1 }\n";
    write("values.one.yomi", values);
    let main = "use values\n\nlabel start {\n    @stage::bgm(\"${values::a()}\")\n    end\n}\n";
    write("main.yomi", main);
    let mut c = Client::start();
    c.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": file_uri(&base) }),
    );
    c.notify("initialized", json!({}));
    for (name, text) in [("values.one.yomi", values), ("main.yomi", main)] {
        let uri = file_uri(&base.join(name));
        c.notify(
            "textDocument/didOpen",
            json!({ "textDocument": { "uri": uri, "languageId": "yomi", "version": 1, "text": text } }),
        );
        assert_eq!(c.diagnostics(&uri), json!([]), "{name}");
    }
}
