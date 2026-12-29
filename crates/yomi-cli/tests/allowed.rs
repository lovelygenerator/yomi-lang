//! `yomi allowed` CLI integration tests (section 6.20 of `spec/host/06-cli/`).

use std::path::Path;
use std::process::{Command, Output};

fn yomi(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .current_dir(dir)
        .env("YOMI_CLI_LANG", "en")
        .output()
        .expect("spawn yomi")
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).expect("UTF-8")
}

// @spec: cli-allowed.default cli-allowed.exit-code cli-allowed.json
#[test]
fn allowed_works_with_builtin_registry_decls_file_and_project_host_decls() {
    let dir = tempfile::tempdir().unwrap();

    // Built-in registry without `--decls` succeeds.
    let out = yomi(dir.path(), &["allowed"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));

    // Explicit `--decls` lists declared allowed values, and `--json` emits valid JSON.
    let decls = r#"{
  "format": "yomi-decls",
  "version": 3,
  "commands": [
    {
      "name": "stage::bg",
      "kind": "stop",
      "params": [{ "name": "name", "type": "str", "allowed": ["forest", "town"] }],
      "returns": null
    }
  ]
}"#;
    std::fs::write(dir.path().join("host.json"), decls).unwrap();

    let out = yomi(dir.path(), &["allowed", "--decls", "host.json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let stdout = text(&out.stdout);
    assert!(stdout.contains("stage::bg"), "{stdout}");
    assert!(
        stdout.contains("forest") && stdout.contains("town"),
        "{stdout}"
    );

    let out = yomi(dir.path(), &["allowed", "--decls", "host.json", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(json.is_object() || json.is_array(), "{json}");

    // Project `host.decls` auto-fills `--decls`.
    std::fs::write(
        dir.path().join("yomi.toml"),
        "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[host]\ndecls = \"host.json\"\n",
    )
    .unwrap();
    let out = yomi(dir.path(), &["allowed"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("stage::bg"));

    // Missing or malformed `--decls` fails.
    assert_eq!(
        yomi(dir.path(), &["allowed", "--decls", "missing.json"])
            .status
            .code(),
        Some(1)
    );
    std::fs::write(dir.path().join("bad.json"), "{").unwrap();
    assert_eq!(
        yomi(dir.path(), &["allowed", "--decls", "bad.json"])
            .status
            .code(),
        Some(1)
    );
}

// @spec: cli-allowed.order
#[test]
fn values_come_in_the_order_of_commands_then_arguments_then_values() {
    let dir = tempfile::tempdir().unwrap();
    let decls = r#"{
  "format": "yomi-decls",
  "version": 3,
  "commands": [
    {
      "name": "stage::bg",
      "kind": "stop",
      "params": [
        { "name": "name", "type": "str", "allowed": ["town", "forest"] },
        { "name": "fade", "type": "str", "allowed": ["slow", "fast"] }
      ],
      "returns": null
    },
    {
      "name": "audio::play",
      "kind": "stop",
      "params": [{ "name": "name", "type": "str", "allowed": ["wind"] }],
      "returns": null
    },
    { "name": "stage::clear", "kind": "stop", "params": [], "returns": null }
  ]
}"#;
    std::fs::write(dir.path().join("host.json"), decls).unwrap();
    let out = yomi(dir.path(), &["allowed", "--decls", "host.json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let stdout = text(&out.stdout);
    let at = |word: &str| {
        stdout
            .find(word)
            .unwrap_or_else(|| panic!("{word}: {stdout}"))
    };
    assert!(at("audio::play") < at("stage::bg"), "{stdout}");
    assert!(at("forest") < at("town"), "{stdout}");
    assert!(at("town") < at("fast"), "{stdout}");
    assert!(at("fast") < at("slow"), "{stdout}");
    assert!(!stdout.contains("stage::clear"), "{stdout}");

    let none = r#"{ "format": "yomi-decls", "version": 3, "commands": [
    { "name": "stage::clear", "kind": "stop", "params": [], "returns": null } ] }"#;
    std::fs::write(dir.path().join("none.json"), none).unwrap();
    let out = yomi(dir.path(), &["allowed", "--decls", "none.json"]);
    assert_eq!(text(&out.stdout), "");
    let out = yomi(dir.path(), &["allowed", "--decls", "none.json", "--json"]);
    assert_eq!(text(&out.stdout).trim(), "[]");
}
