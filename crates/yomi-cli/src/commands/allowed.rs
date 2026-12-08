//! `yomi allowed` (section 6.20 of `spec/host/06-cli/`): the allowed values of a registry, such as the metrics a host
//! declared.

use std::io::Write;
use std::path::Path;

use lingokit::{FluentArgs, Localizer};
use serde_json::{Map, Value, json};
use yomi_core::Registry;

use crate::commands::decls::{or_report, registry_for};
use crate::diag::error_line;

/// One allowed value of a parameter.
pub(crate) struct Entry<'a> {
    pub(crate) command: &'a str,
    pub(crate) param: String,
    pub(crate) value: &'a str,
    pub(crate) doc: Option<&'a str>,
    /// `None` when the parameter's value decides no map keys.
    pub(crate) keys: Option<Vec<(&'a str, Option<&'a str>)>>,
}

/// `yomi allowed [<command>] [--decls <file>] [--json]`. 1 if the declaration file cannot be read, or the command is not
/// registered or has no parameter with allowed values.
pub fn run<O: Write, E: Write>(
    loc: &Localizer,
    command: Option<&str>,
    decls: Option<&Path>,
    as_json: bool,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let Some(reg) = or_report(registry_for(loc, decls), err) else {
        return 1;
    };
    let commands = match reg_commands(&reg, command) {
        Ok(c) => c,
        Err(id) => {
            let mut args = FluentArgs::new();
            args.set("command", command.unwrap_or_default().to_string());
            let message = loc.fmt(id, Some(&args));
            let _ = writeln!(err, "{}", error_line(loc, "yomi allowed", &message));
            return 1;
        }
    };
    let entries = entries(&commands);
    let written = if as_json {
        let list: Vec<Value> = entries.iter().map(entry_json).collect();
        writeln!(
            out,
            "{}",
            serde_json::to_string_pretty(&list).expect("JSON にできる")
        )
    } else {
        entries.iter().try_for_each(|e| {
            let keys = e.keys.as_ref().map_or(String::new(), |k| {
                k.iter().map(|(key, _)| *key).collect::<Vec<_>>().join(",")
            });
            let doc = e.doc.and_then(|d| d.lines().next()).unwrap_or_default();
            writeln!(
                out,
                "{}\t{}\t{}\t{keys}\t{doc}",
                e.command, e.param, e.value
            )
        })
    };
    i32::from(written.is_err())
}

/// The allowed values of `commands`, in order.
pub(crate) fn entries(commands: &[yomi_core::CommandDecl]) -> Vec<Entry<'_>> {
    let mut entries = Vec::new();
    for c in commands {
        for (i, allowed) in c.allowed.iter().enumerate() {
            let Some(allowed) = allowed else { continue };
            let param = c
                .params
                .get(i)
                .cloned()
                .flatten()
                .unwrap_or_else(|| i.to_string());
            let keys = c.allowed_keys.iter().flatten().find(|k| k.by == i);
            for (value, doc) in allowed {
                entries.push(Entry {
                    command: &c.name,
                    param: param.clone(),
                    value,
                    doc: doc.as_deref(),
                    keys: keys.map(|k| {
                        k.keys
                            .get(value)
                            .into_iter()
                            .flatten()
                            .map(|(key, doc)| (key.as_str(), doc.as_deref()))
                            .collect()
                    }),
                });
            }
        }
    }
    entries
}

/// The commands to list (in name order), or the message ID of the error (`allowed-unknown-command`,
/// `allowed-not-marked`).
pub(crate) fn reg_commands(
    reg: &Registry,
    command: Option<&str>,
) -> Result<Vec<yomi_core::CommandDecl>, &'static str> {
    let all = reg.commands();
    let Some(name) = command else {
        return Ok(all);
    };
    let found: Vec<_> = all.into_iter().filter(|c| c.name == name).collect();
    match found.first() {
        None => Err("allowed-unknown-command"),
        Some(c) if c.allowed.iter().all(Option::is_none) => Err("allowed-not-marked"),
        Some(_) => Ok(found),
    }
}

fn entry_json(e: &Entry) -> Value {
    let mut m = Map::new();
    m.insert("command".into(), json!(e.command));
    m.insert("param".into(), json!(e.param));
    m.insert("value".into(), json!(e.value));
    if let Some(doc) = e.doc {
        m.insert("doc".into(), json!(doc));
    }
    if let Some(keys) = &e.keys {
        let keys: Vec<Value> = keys
            .iter()
            .map(|(key, doc)| match doc {
                Some(doc) => json!({ "key": key, "doc": doc }),
                None => json!({ "key": key }),
            })
            .collect();
        m.insert("keys".into(), Value::Array(keys));
    }
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use yomi_std::metrics::{self, MetricDecl};

    fn decls_file() -> tempfile::NamedTempFile {
        let mut reg = crate::session::registry();
        metrics::declare(
            &mut reg,
            &[
                MetricDecl::counter("quest.accepted")
                    .unit("{quest}")
                    .description("Quests accepted")
                    .attribute("region", "Where it was accepted")
                    .attributes(&["level"]),
                MetricDecl::gauge("shop.stock"),
            ],
        )
        .unwrap();
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(reg.export_decls().as_bytes()).unwrap();
        file
    }

    fn run_with(command: Option<&str>, json: bool) -> (i32, String, String) {
        let file = decls_file();
        let loc = Localizer::from_env(&crate::LOCALES, Some("en"));
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = run(&loc, command, Some(file.path()), json, &mut out, &mut err);
        (
            code,
            String::from_utf8(out).unwrap(),
            String::from_utf8(err).unwrap(),
        )
    }

    #[test]
    fn lists_declared_metrics_with_keys_and_the_first_line_of_their_docs() {
        let (code, out, _) = run_with(Some("metrics::counter"), false);
        assert_eq!(code, 0);
        assert_eq!(
            out,
            "metrics::counter\tname\tquest.accepted\tlevel,region\t`counter` · `{quest}`\n"
        );
        let (_, all, _) = run_with(None, false);
        assert!(
            all.contains("metrics::gauge\tname\tshop.stock\t\t`gauge`\n"),
            "{all}"
        );
    }

    #[test]
    fn json_has_whole_docs_and_key_docs() {
        let (code, out, _) = run_with(Some("metrics::counter"), true);
        assert_eq!(code, 0);
        let v: Value = serde_json::from_str(&out).unwrap();
        let e = &v[0];
        assert_eq!(e["value"], "quest.accepted");
        assert!(e["doc"].as_str().unwrap().ends_with("Quests accepted"));
        assert_eq!(e["keys"][0], json!({ "key": "level" }));
        assert_eq!(
            e["keys"][1],
            json!({ "key": "region", "doc": "Where it was accepted" })
        );
    }

    #[test]
    fn unknown_or_unmarked_commands_are_errors() {
        let (code, _, err) = run_with(Some("nope"), false);
        assert_eq!(code, 1);
        assert!(err.contains("unknown command: nope"), "{err}");
        let (code, _, err) = run_with(Some("metrics::histogram"), false);
        assert_eq!(code, 0, "{err}");
        let (code, _, err) = run_with(Some("log::info"), false);
        assert_eq!(code, 1);
        assert!(err.contains("no parameter with allowed values"), "{err}");
    }
}
