//! One project checked through every entry point (`yomi check`, `yomi run`, `yomi mcp` and `yomi lsp`): all give the same
//! diagnostics, whatever `yomi.toml` names (a declaration file, a dependency, a dialect) and whatever another module
//! declares.

#![cfg(all(feature = "lsp", feature = "mcp"))]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

/// The declarations of only the commands that the scripts use.
const PART: &str = r#"{ "format": "yomi-decls", "version": 3,
  "packages": [{ "name": "text", "version": 1, "std": true, "depends": [] }],
  "commands": [
    { "name": "text::len", "package": "text", "kind": "query", "constant": true, "params": [{ "name": "s", "type": "str" }],
      "returns": "int" },
    { "name": "ui::say", "kind": "stop", "params": [{ "name": "text", "type": "str" }], "returns": null },
    { "name": "ui::say_as", "kind": "stop",
      "params": [{ "name": "who", "type": "Option<Identity>" }, { "name": "text", "type": "str" }], "returns": null } ],
  "sugar": { "plain": "ui::say", "quote": "ui::say_as" } }"#;

/// A dialect of `name = number` lines (each becomes a `fn`).
const KV: &str = r#"use dialect

fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut core = ""
    let mut lines: list<int> = []
    let mut n = 0
    for line in input.src.lines() {
        n += 1
        let parts = line.split("=")
        core = "${core}pub fn ${parts[0].trim()}() -> int {\n    return ${parts[1].trim()}\n}\n"
        lines.push(n)
        lines.push(n)
        lines.push(n)
    }
    let mut b = dialect::Builder::new()
    b.core = core
    b.lines = lines
    return b.finish()
}
"#;

const MAIN: &str = r#"use parts
use scene
@
use std::text

const fn grid(n: int, unit: int) -> int {
    n * unit
}
const fn width(s: str) -> int {
    text::len(s) + 1
}
const WIDE: int = grid(12, 8)
const NAMED: int = 100 / width("abc")

struct Steps {
    c: parts::Count
}
impl Iterator for Steps by self.c {}

fn sum() -> int {
    use crate::parts::Count
    let mut s = Steps { c: Count { left: 3 } }
    let mut n = 0
    while let Some(m) = s.next() {
        n += m.n
    }
    n
}

label start {
    let unused = 1
    @ui::say("${WIDE} ${NAMED} ${sum()}")
@
    call scene::talk()
    end
}
"#;

const PARTS: &str = "\
pub struct Money {
    pub n: int
}
pub struct Count {
    pub left: int
}
impl Iterator for Count {
    type Item = Money
    fn next(&mut self) -> Option<Money> {
        let unused_too = 1
        if self.left == 0 {
            None
        } else {
            self.left -= 1
            Some(Money { n: self.left })
        }
    }
}
";

const SCENE: &str = "\
use crate::cast

pub label talk {
    門番「止まれ」
    地の文です。
    return
}
";

/// The names of the modules above for other things.
const OTHER: &str = "\
pub struct Money {
    pub other: str
}
pub struct Count {
    pub other: str
}
impl Iterator for Count {
    type Item = str
    fn next(&mut self) -> Option<str> {
        None
    }
}
pub identity 門番 = \"ほかの人\"
pub const fn grid(n: int, unit: int) -> int {
    0
}
pub const WIDE: int = 0
";

#[derive(Debug, Clone, Copy)]
struct Project {
    decls: &'static str,
    /// Another module declares the same names.
    other: bool,
    /// A dependency and a dialect.
    more: bool,
    /// Has errors.
    broken: bool,
}

impl Project {
    fn files(self, all_decls: &str) -> BTreeMap<&'static str, String> {
        let mut toml = "[project]\nname = \"game\"\nversion = \"0.1.0\"\n".to_string();
        let (mut uses, mut lines) = (String::new(), String::new());
        let mut files = BTreeMap::from([
            ("parts.yomi", PARTS.to_string()),
            ("scene.script.yomi", SCENE.to_string()),
            (
                "cast.yomi",
                "pub identity 門番 = \"もんばん\"\n".to_string(),
            ),
        ]);
        if !self.decls.is_empty() {
            toml.push_str("[host]\ndecls = \"host.json\"\n");
            let text = if self.decls == "part" {
                PART
            } else {
                all_decls
            };
            files.insert("host.json", text.to_string());
        }
        if self.other {
            files.insert("aside.yomi", OTHER.to_string());
            uses.push_str("use aside\n");
            lines.push_str("    let _ = aside::WIDE\n");
        }
        if self.more {
            toml.push_str("[dependencies]\nkit = { path = \"kit\" }\n[dialects]\nkv = \"kv\"\n");
            let kit = "[project]\nname = \"kit\"\nversion = \"0.1.0\"\n[lib]\n";
            files.insert("kit/yomi.toml", kit.to_string());
            files.insert(
                "kit/tools.yomi",
                "pub const fn three() -> int {\n    3\n}\n".to_string(),
            );
            files.insert("kv.yomi", KV.to_string());
            files.insert("values.kv.yomi", "a = 2\nb = 3\n".to_string());
            uses.push_str("use kit::tools\nuse values\n");
            lines.push_str("    let _ = tools::three() + values::a()\n");
        }
        if self.broken {
            lines.push_str("    let wrong: int = \"x\"\n    let _ = nothing()\n");
        }
        let main = MAIN.replacen("\n@\n", &format!("\n{uses}"), 1).replacen(
            "\n@\n",
            &format!("\n{lines}"),
            1,
        );
        files.insert("main.yomi", main);
        files.insert("yomi.toml", toml);
        files
    }
}

/// (file, line, column, severity, message)
type Shown = BTreeSet<(String, u64, u64, String, String)>;

fn yomi(dir: &Path, args: &[&str]) -> (String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .current_dir(dir)
        .env("YOMI_CLI_LANG", "en")
        .stdin(Stdio::null())
        .output()
        .expect("yomi を起動できる");
    let text = |b: Vec<u8>| String::from_utf8(b).expect("UTF-8");
    (text(out.stdout), text(out.stderr))
}

/// The diagnostics in the text a command wrote (`file:line:column: severity: message`).
fn written(text: &str) -> Shown {
    let read = |line: &str| {
        let mut parts = line.splitn(5, ':');
        let file = parts.next()?.replace('\\', "/");
        let at = parts.next()?.parse().ok()?;
        let col = parts.next()?.parse().ok()?;
        let severity = parts.next()?.trim().to_string();
        Some((file, at, col, severity, parts.next()?.trim().to_string()))
    };
    text.lines().filter_map(read).collect()
}

struct Server {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    /// Messages have a `Content-Length` header (LSP) or are one line each (MCP).
    headers: bool,
}

impl Server {
    fn start(command: &str) -> Server {
        let mut child = Command::new(env!("CARGO_BIN_EXE_yomi"))
            .arg(command)
            .env("YOMI_CLI_LANG", "en")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("yomi を起動できる");
        Server {
            stdin: child.stdin.take().unwrap(),
            stdout: BufReader::new(child.stdout.take().unwrap()),
            child,
            headers: command == "lsp",
        }
    }

    fn send(&mut self, v: &Value) {
        let body = v.to_string();
        if self.headers {
            write!(self.stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        } else {
            writeln!(self.stdin, "{body}").unwrap();
        }
        self.stdin.flush().unwrap();
    }

    fn read(&mut self) -> Value {
        let mut len = 0;
        loop {
            let mut line = String::new();
            let n = self.stdout.read_line(&mut line).unwrap();
            assert!(n > 0, "サーバーが閉じた");
            if !self.headers {
                return serde_json::from_str(&line).unwrap();
            }
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.strip_prefix("Content-Length: ") {
                len = n.parse().unwrap();
            }
        }
        let mut buf = vec![0; len];
        self.stdout.read_exact(&mut buf).unwrap();
        serde_json::from_slice(&buf).unwrap()
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.send(&json!({ "jsonrpc": "2.0", "id": method, "method": method, "params": params }));
        loop {
            let v = self.read();
            if v["id"] == method {
                return v["result"].clone();
            }
        }
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn slashes(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    text.trim_start_matches("//?/").to_string()
}

fn through_mcp(dir: &Path) -> Shown {
    let mut s = Server::start("mcp");
    let client = json!({ "name": "test", "version": "0" });
    s.request(
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": client }),
    );
    s.notify("notifications/initialized", json!({}));
    let path = dir.join("main.yomi");
    let checked = s.request(
        "tools/call",
        json!({ "name": "check", "arguments": { "path": path } }),
    );
    let all = checked["structuredContent"]["diagnostics"].as_array();
    let base = format!("{}/", slashes(dir));
    all.unwrap_or_else(|| panic!("{checked}"))
        .iter()
        .map(|d| {
            let file = slashes(Path::new(d["file"].as_str().unwrap()));
            (
                file.trim_start_matches(&base).to_string(),
                d["line"].as_u64().unwrap(),
                d["col"].as_u64().unwrap(),
                d["severity"].as_str().unwrap().to_string(),
                d["message"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn through_lsp(dir: &Path, files: &BTreeMap<&'static str, String>) -> Shown {
    let base = slashes(dir);
    let root = format!(
        "file://{}{base}",
        if base.starts_with('/') { "" } else { "/" }
    );
    let mut s = Server::start("lsp");
    s.request(
        "initialize",
        json!({ "processId": null, "capabilities": {}, "rootUri": root }),
    );
    s.notify("initialized", json!({}));
    let mut waiting = BTreeSet::new();
    for (name, text) in files {
        if name.ends_with(".yomi") {
            let uri = format!("{root}/{name}");
            let doc = json!({ "uri": uri, "languageId": "yomi", "version": 1, "text": text });
            s.notify("textDocument/didOpen", json!({ "textDocument": doc }));
            waiting.insert(uri);
        }
    }
    // The server sends them once the files stop changing; what it sends after the last file's is read too
    let mut last = BTreeMap::new();
    let mut ending = false;
    loop {
        let v = s.read();
        if v["id"] == "end" {
            break;
        }
        if v["method"] == "textDocument/publishDiagnostics" {
            let uri = v["params"]["uri"].as_str().unwrap().to_string();
            waiting.remove(&uri);
            last.insert(uri, v["params"]["diagnostics"].clone());
        }
        if waiting.is_empty() && !ending {
            ending = true;
            s.send(&json!({ "jsonrpc": "2.0", "id": "end", "method": "shutdown", "params": null }));
        }
    }
    let mut out = Shown::new();
    for (uri, all) in &last {
        for d in all.as_array().unwrap() {
            let start = &d["range"]["start"];
            out.insert((
                uri.trim_start_matches(&format!("{root}/")).to_string(),
                start["line"].as_u64().unwrap() + 1,
                start["character"].as_u64().unwrap() + 1,
                if d["severity"] == 1 {
                    "error"
                } else {
                    "warning"
                }
                .to_string(),
                d["message"].as_str().unwrap().to_string(),
            ));
        }
    }
    out
}

/// The differences between the entry points for one project.
fn compare(p: Project, all_decls: &str) -> Vec<String> {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().canonicalize().unwrap();
    let files = p.files(all_decls);
    for (name, text) in &files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let (out, err) = yomi(&dir, &["check", "main.yomi"]);
    let checked = written(&(out + &err));
    let (output, err) = yomi(&dir, &["run", "main.yomi", "--auto"]);
    let mut wrong = Vec::new();
    for (entry, got) in [
        ("run", written(&err)),
        ("mcp", through_mcp(&dir)),
        ("lsp", through_lsp(&dir, &files)),
    ] {
        if got != checked {
            let only = |a: &Shown, b: &Shown| format!("{:#?}", a.difference(b).collect::<Vec<_>>());
            wrong.push(format!(
                "{p:?}: {entry}\nonly in {entry}: {}\nonly in check: {}",
                only(&got, &checked),
                only(&checked, &got)
            ));
        }
    }
    let errors: Vec<_> = checked.iter().filter(|d| d.3 == "error").collect();
    if p.broken {
        if errors.len() != 2 {
            wrong.push(format!("{p:?}: {errors:#?}"));
        }
    } else if output != "96 25 3\nもんばん「止まれ」\n地の文です。\n(end)\n" || !errors.is_empty()
    {
        wrong.push(format!("{p:?}: run\n{output}{errors:#?}"));
    }
    // (warnings of unused names wait for the errors to be gone)
    if !p.broken && !checked.iter().any(|d| d.4.contains("unused_too")) {
        wrong.push(format!("{p:?}: no warning of parts.yomi\n{checked:#?}"));
    }
    wrong
}

// @spec: decls-load.same-diagnostics decls.constant decls.tools-read lsp.sync lsp.dialects
#[test]
fn every_entry_point_gives_the_diagnostics_of_check() {
    let tmp = tempfile::tempdir().unwrap();
    let (all_decls, _) = yomi(tmp.path(), &["decls"]);
    let mut projects = Vec::new();
    for decls in ["", "part", "all"] {
        for (other, more, broken) in [
            (false, false, false),
            (true, false, false),
            (false, true, false),
            (true, true, false),
            (true, true, true),
        ] {
            projects.push(Project {
                decls,
                other,
                more,
                broken,
            });
        }
    }
    let wrong: Vec<String> = std::thread::scope(|s| {
        let running: Vec<_> = projects
            .into_iter()
            .map(|p| {
                let all_decls = &all_decls;
                s.spawn(move || compare(p, all_decls))
            })
            .collect();
        let done = running.into_iter().flat_map(|t| t.join().unwrap());
        done.collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}
