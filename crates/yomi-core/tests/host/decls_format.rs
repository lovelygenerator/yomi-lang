//! The items of a declaration file (`spec/host/02-registry.md`, 2.8): what is written only when it is set, and what a
//! reader takes for an item left out.

use serde_json::{Value, json};
use yomi_core::{CompileOptions, Registry, Source};

/// Reads the declarations and writes them again.
fn round_trip(decls: &Value) -> Value {
    let reg = Registry::from_decls(&decls.to_string()).unwrap_or_else(|e| panic!("{e:?}"));
    serde_json::from_str(&reg.export_decls()).unwrap()
}

fn error_code(decls: &Value) -> String {
    match Registry::from_decls(&decls.to_string()) {
        Ok(_) => panic!("read without an error: {decls}"),
        Err(e) => e.kind.code().to_string(),
    }
}

fn base() -> Value {
    json!({
        "format": "yomi-decls",
        "version": 3,
        "packages": [ { "name": "game", "version": 1, "depends": [] } ],
        "commands": [
            { "name": "game::heal", "kind": "effect", "package": "game",
              "params": [ { "name": "who", "type": "game::Chara" },
                          { "name": "amount", "type": "int", "default": 5 } ],
              "returns": null, "aliases": ["game::cure"], "doc": "heals one" },
            { "name": "game::bump", "kind": "effect", "package": "game",
              "params": [ { "name": "count", "type": "int", "mut": true } ],
              "returns": null },
            { "name": "game::mix", "kind": "query", "package": "game", "infix": true,
              "params": [ { "type": "int" }, { "type": "int" } ],
              "returns": "int" },
            { "name": "game::same", "kind": "query", "package": "game",
              "type_params": [ { "name": "T", "bound": "Eq" } ],
              "params": [ { "type": "T" }, { "type": "T" } ],
              "returns": "bool" },
            { "name": "ui::say", "kind": "stop", "params": [ { "type": "str" } ], "returns": null },
            { "name": "ui::ask", "kind": "stop", "params": [ { "type": "list<str>" } ], "returns": "Option<int>" }
        ],
        "variables": [
            { "name": "game::speed", "type": "fixed", "kind": "save", "default": "1.5", "read_only": false },
            { "name": "game::seen", "type": "map<str, int>", "kind": "persistent", "default": {}, "read_only": false }
        ],
        "types": [
            { "name": "game::Chara", "kind": "struct", "aliases": ["game::Hero"],
              "fields": [ { "name": "name", "type": "str", "aliases": ["label"] },
                          { "name": "hp", "type": "int", "default": 10 },
                          { "name": "secret", "type": "int", "private": true, "default": 0 } ] },
            { "name": "game::Mood", "kind": "enum",
              "variants": [ { "name": "Happy", "fields": [] },
                            { "name": "Angry", "fields": [ { "type": "int" } ], "aliases": ["Mad"] } ] },
            { "name": "game::Slot", "kind": "struct", "params": ["T"],
              "fields": [ { "name": "label", "type": "str" } ] }
        ],
        "operators": [],
        "sugar": { "plain": "ui::say", "choice": null }
    })
}

fn named<'a>(list: &'a Value, name: &str) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == name)
        .unwrap_or_else(|| panic!("{name} is not in {list}"))
}

// @spec: decls.format-version decls.kind decls.package decls.returns decls.type decls.param-name decls.param-default decls.param-mut decls.infix decls.type-params generic-command.decls
#[test]
fn commands_are_written_with_the_items_that_are_set() {
    let out = round_trip(&base());
    assert_eq!(out["format"], "yomi-decls");
    assert_eq!(out["version"], 3);
    let commands = &out["commands"];

    let heal = named(commands, "game::heal");
    assert_eq!(heal["kind"], "effect");
    assert_eq!(heal["package"], "game");
    assert_eq!(heal["returns"], Value::Null);
    assert_eq!(heal["params"][0]["name"], "who");
    assert_eq!(heal["params"][0]["type"], "game::Chara");
    assert_eq!(heal["aliases"], json!(["game::cure"]));
    assert_eq!(heal["doc"], "heals one");
    assert_eq!(heal["params"][1]["default"], 5);
    assert!(heal["params"][0].get("default").is_none());
    assert!(heal["params"][0].get("mut").is_none());
    assert!(heal.get("infix").is_none() && heal.get("type_params").is_none());

    assert_eq!(named(commands, "game::bump")["params"][0]["mut"], true);

    let mix = named(commands, "game::mix");
    assert_eq!(
        (&mix["kind"], &mix["infix"], &mix["returns"]),
        (&json!("query"), &json!(true), &json!("int"))
    );
    assert!(mix["params"][0].get("name").is_none());
    assert_eq!(mix["aliases"], json!([]));
    assert!(mix.get("doc").is_none());

    let same = named(commands, "game::same");
    assert_eq!(
        same["type_params"],
        json!([ { "name": "T", "bound": "Eq" } ])
    );

    let ask = named(commands, "ui::ask");
    assert_eq!(
        (&ask["kind"], &ask["returns"]),
        (&json!("stop"), &json!("Option<int>"))
    );
    assert_eq!(ask["params"][0]["type"], "list<str>");
    assert!(ask.get("package").is_none());

    // Versions 1 to 3 are read, with items that are not known left out; other versions are not
    for version in [1, 2] {
        let mut old = base();
        old["version"] = json!(version);
        old["later_item"] = json!({ "anything": true });
        old["commands"][0]["later_item"] = json!(1);
        assert_eq!(round_trip(&old), out);
    }
    for version in [0, 4] {
        let mut other = base();
        other["version"] = json!(version);
        assert_eq!(error_code(&other), "unsupported_version");
    }

    // A default before a parameter without one, a default without a name, and a default of a `mut` parameter
    for params in [
        json!([ { "name": "a", "type": "int", "default": 1 }, { "name": "b", "type": "int" } ]),
        json!([ { "type": "int", "default": 1 } ]),
        json!([ { "name": "a", "type": "int", "mut": true, "default": 1 } ]),
    ] {
        let mut decls = base();
        decls["commands"][1]["params"] = params;
        assert_eq!(error_code(&decls), "invalid_value");
    }
}

// @spec: decls.kind decls.type decls.variable-default decls.aliases decls.field-private decls.enum-variant-fields decls.type-generic-params decls.sugar
#[test]
fn variables_types_and_sugar_are_written_with_the_items_that_are_set() {
    let out = round_trip(&base());
    let speed = named(&out["variables"], "game::speed");
    assert_eq!(
        (&speed["kind"], &speed["type"], &speed["default"]),
        (&json!("save"), &json!("fixed"), &json!("1.5"))
    );
    let seen = named(&out["variables"], "game::seen");
    assert_eq!(
        (&seen["kind"], &seen["type"]),
        (&json!("persistent"), &json!("map<str, int>"))
    );

    let chara = named(&out["types"], "game::Chara");
    assert_eq!(chara["kind"], "struct");
    assert_eq!(chara["aliases"], json!(["game::Hero"]));
    assert_eq!(chara["fields"][0]["aliases"], json!(["label"]));
    assert!(chara["fields"][0].get("private").is_none());
    assert!(chara["fields"][0].get("default").is_none());
    assert_eq!(chara["fields"][1]["default"], 10);
    assert!(chara["fields"][1].get("aliases").is_none());
    assert_eq!(chara["fields"][2]["private"], true);

    let mood = named(&out["types"], "game::Mood");
    assert_eq!(mood["kind"], "enum");
    assert_eq!(mood["variants"][0]["fields"], json!([]));
    assert_eq!(mood["variants"][1]["fields"], json!([ { "type": "int" } ]));
    assert_eq!(mood["variants"][1]["aliases"], json!(["Mad"]));
    assert!(mood.get("aliases").is_none() && mood.get("params").is_none());

    assert_eq!(named(&out["types"], "game::Slot")["params"], json!(["T"]));

    // A bound command, an ignored form, and a form left out
    assert_eq!(out["sugar"], json!({ "plain": "ui::say", "choice": null }));

    // Writing what was read gives the same text again
    assert_eq!(round_trip(&out), out);
}

// @spec: decls.tools-read
#[test]
fn a_registry_from_declarations_checks_scripts_without_the_host_code() {
    let reg = Registry::from_decls(&base().to_string()).unwrap();
    let check = |src: &str| {
        yomi_core::compile(
            &[Source::core("main", src)],
            &reg,
            &CompileOptions::default(),
        )
        .map(|_| ())
        .map_err(|d| d.iter().map(|d| d.code.as_str()).collect::<Vec<_>>())
    };
    let ok = "use game\nlabel start {\n    let mut n = 1\n    @game::bump(&mut n)\n    let same = game::same(n, game::mix(3, 4))\n    @ui::say(\"${same}\")\n    end\n}\n";
    assert_eq!(check(ok), Ok(()));
    let wrong = ok.replace("game::same(n, ", "game::same(\"n\", ");
    assert_eq!(check(&wrong), Err(vec!["type_mismatch"]));
}
