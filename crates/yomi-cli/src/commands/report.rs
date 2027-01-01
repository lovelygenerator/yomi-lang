//! The results of `yomi verify`, `yomi test` and `yomi compat` as charts: what `yomi diagram` reads from their JSON, and
//! the reports with charts of `--html` (`spec/host/06-cli/`, 6.17, 6.27, 6.28 and 6.31).

use std::io::Write;
use std::path::Path;

use lingokit::Localizer;
use serde_json::Value as Json;
use yomi_diagram::project::{self, Coverage, Model, PathStep, States};

use crate::commands::model::{Format, render};
use crate::commands::testcmd::one;
use crate::modules;

/// The command that wrote a JSON of results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Verify,
    Test,
    Compat,
}

/// The command that wrote `doc`, told by the arrays only its results have.
fn kind_of(doc: &Json) -> Option<Kind> {
    let has = |key: &str| doc[key].is_array();
    if has("violations") && has("reached") {
        Some(Kind::Verify)
    } else if has("paths") && has("dead_ends") {
        Some(Kind::Test)
    } else if has("saves") {
        Some(Kind::Compat)
    } else {
        None
    }
}

/// Reads the JSON of results (`--report`). `None` when it cannot be read (reported).
pub(crate) fn read<E: Write>(loc: &Localizer, path: &Path, err: &mut E) -> Option<Json> {
    let reason = match std::fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Json>(&text) {
            Ok(doc) if kind_of(&doc).is_some() => return Some(doc),
            Ok(_) => loc.fmt("diagram-report-unknown", None),
            Err(e) => e.to_string(),
        },
        Err(e) => e.to_string(),
    };
    let mut a = one("path", modules::shown(path));
    a.set("reason", reason);
    let _ = writeln!(err, "{}", loc.fmt("diagram-report-unreadable", Some(&a)));
    None
}

pub(crate) fn items<'a>(doc: &'a Json, key: &str) -> impl Iterator<Item = &'a Json> + use<'a> {
    doc[key].as_array().into_iter().flatten()
}

pub(crate) fn strings(doc: &Json, key: &str) -> Vec<String> {
    items(doc, key)
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

pub(crate) fn text<'a>(doc: &'a Json, key: &str) -> &'a str {
    doc[key].as_str().unwrap_or("")
}

/// The coverage in the JSON of results. `None` when they have none: those of `yomi compat` (its searches start in the
/// middle of a run) and of a `yomi test` that explored nothing.
pub(crate) fn coverage_of(doc: &Json) -> Option<Coverage> {
    let lists = match kind_of(doc)? {
        Kind::Verify => &doc["coverage"],
        Kind::Test if doc["skipped"] != true => doc,
        Kind::Test | Kind::Compat => return None,
    };
    Some(Coverage::new(
        strings(lists, "unreached_labels"),
        strings(lists, "unreached_stops"),
    ))
}

/// An answer as the charts show it. An empty line is an answer too (the time limit of `event::wait`, or a default).
fn shown_answer(answer: &str) -> String {
    if answer.is_empty() {
        "(empty line)".to_string()
    } else {
        answer.to_string()
    }
}

/// A path of the results to draw.
pub(crate) struct ResultPath {
    pub(crate) title: String,
    pub(crate) steps: Vec<PathStep>,
    pub(crate) notes: Vec<String>,
    /// Whether it ran to the end (`paths` of `yomi test`), so that the HTML report only lists it.
    completed: bool,
    /// Whether it shows that a `reach` was met.
    met: bool,
}

impl ResultPath {
    /// Whether it is a problem, not a path that went well.
    pub(crate) fn is_failure(&self) -> bool {
        !self.completed && !self.met
    }

    /// Its chart, or its notes when it has no steps.
    pub(crate) fn body(&self) -> String {
        if self.steps.is_empty() {
            let notes: Vec<String> = self.notes.iter().map(|n| escape(n)).collect();
            format!("<p>{}</p>", notes.join("<br>"))
        } else {
            let chart = project::path_chart(&self.title, &self.steps, &self.notes);
            render(&chart, Format::Svg)
        }
    }

    fn new(item: &Json, title: String, notes: Vec<String>) -> Self {
        Self {
            title,
            steps: items(item, "path")
                .map(|s| PathStep::new(text(s, "at"), s["answer"].as_str().map(shown_answer)))
                .collect(),
            notes,
            completed: false,
            met: false,
        }
    }
}

/// A runtime error in the JSON of results: the code and its arguments, then the place.
pub(crate) fn error_notes(e: &Json) -> Vec<String> {
    let mut code = text(e, "code").to_string();
    if e["args"].as_object().is_some_and(|a| !a.is_empty()) {
        code = format!("{code} {}", e["args"]);
    }
    let mut place = text(e, "module").to_string();
    if let Some(label) = e["label"].as_str() {
        place = format!("{place}::{label}");
    }
    if let Some(line) = e["line"].as_u64() {
        place = format!("{place} (line {line})");
    }
    [code, place]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect()
}

/// The paths of the runtime errors, then those of the warnings of commands (the same form).
fn error_paths<'a>(doc: &'a Json) -> impl Iterator<Item = ResultPath> + use<'a> {
    [("errors", "error"), ("warnings", "warning")]
        .into_iter()
        .flat_map(|(key, what)| items(doc, key).map(move |e| (what, e)))
        .map(|(what, e)| ResultPath::new(e, format!("{what}: {}", text(e, "code")), error_notes(e)))
}

fn unanswered_paths<'a>(doc: &'a Json) -> impl Iterator<Item = ResultPath> + use<'a> {
    items(doc, "unanswered").map(|u| {
        let command = text(u, "command");
        ResultPath::new(
            u,
            format!("unanswered: {command}"),
            vec![format!("no answer to try for {command}")],
        )
    })
}

/// The paths of the results, in the order `--nth` counts them (6.31).
pub(crate) fn paths_of(doc: &Json) -> Vec<ResultPath> {
    let mut out = Vec::new();
    match kind_of(doc) {
        Some(Kind::Verify) => {
            for (key, what) in [("violations", "violation"), ("reached", "reached")] {
                for v in items(doc, key) {
                    let rule = v["rule"].as_str().or(v["target"].as_str()).unwrap_or("");
                    let kind = v["kind"].as_str().unwrap_or("reach");
                    let title = format!("{what}: {} {kind} {rule}", text(v, "contract"));
                    let mut notes = Vec::new();
                    if let Some(o) = v["outcome"].as_str() {
                        notes.push(format!("outcome: {o}"));
                    }
                    for (name, value) in v["variables"].as_object().into_iter().flatten() {
                        notes.push(format!("{name} = {value}"));
                    }
                    out.push(ResultPath {
                        met: key == "reached",
                        ..ResultPath::new(v, title.trim_end().to_string(), notes)
                    });
                }
            }
            out.extend(error_paths(doc));
            out.extend(unanswered_paths(doc));
        }
        Some(Kind::Test) => {
            out.extend(error_paths(doc));
            out.extend(unanswered_paths(doc));
            out.extend(items(doc, "dead_ends").map(|d| {
                ResultPath::new(
                    d,
                    format!("dead end: {}", text(d, "at")),
                    vec!["cannot reach the end".to_string()],
                )
            }));
            out.extend(items(doc, "paths").map(|p| ResultPath {
                completed: true,
                ..ResultPath::new(p, format!("path: {}", text(p, "name")), Vec::new())
            }));
        }
        Some(Kind::Compat) => {
            for save in items(doc, "saves") {
                let file = text(save, "file");
                out.extend(error_paths(save).map(|p| ResultPath {
                    title: format!("{file}: {}", p.title),
                    ..p
                }));
                out.extend(items(save, "broken").map(|b| {
                    let rule = format!("{} {}", text(b, "kind"), text(b, "rule"));
                    ResultPath::new(
                        b,
                        format!("{file}: violation: {}", rule.trim_end()),
                        vec![
                            format!("outcome: {}", text(b, "message")),
                            format!("{} (line {})", text(b, "file"), b["line"]),
                        ],
                    )
                }));
            }
        }
        None => {}
    }
    out
}

/// The graphs of the states of a report (`--graph`), by seed.
pub(crate) fn states_of(doc: &Json) -> Vec<(u64, States)> {
    doc["graphs"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|g| {
            let states = g["states"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| {
                    (
                        s["at"].as_str().map(str::to_string),
                        s["broken"].as_bool().unwrap_or(false),
                    )
                })
                .collect();
            let edges = g["edges"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|e| {
                    (
                        e["from"].as_u64().unwrap_or(0) as usize,
                        e["to"].as_u64().unwrap_or(0) as usize,
                        e["answer"].as_str().map(shown_answer).unwrap_or_default(),
                    )
                })
                .collect();
            (g["seed"].as_u64().unwrap_or(0), States::new(states, edges))
        })
        .collect()
}

pub(crate) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(crate) fn section(title: &str, body: &str) -> String {
    format!(
        "<section>\n<h2>{}</h2>\n{body}\n</section>\n",
        escape(title)
    )
}

pub(crate) fn page(title: &str, sections: &[String]) -> String {
    format!(
        "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>{}</title>\n<style>\nbody {{ font-family: \"Noto Sans JP\", sans-serif; margin: 2em; }}\nsection {{ margin-bottom: 2em; }}\nsvg {{ max-width: 100%; height: auto; }}\ntable {{ border-collapse: collapse; }}\ntd, th {{ border: 1px solid #ccc; padding: 0.2em 0.6em; text-align: left; }}\n</style>\n</head>\n<body>\n<h1>{}</h1>\n{}</body>\n</html>\n",
        escape(title),
        escape(title),
        sections.concat()
    )
}

/// A table; the first row is the header when `header` is not empty.
pub(crate) fn table(header: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = String::from("<table>\n");
    if !header.is_empty() {
        let cells: String = header
            .iter()
            .map(|h| format!("<th>{}</th>", escape(h)))
            .collect();
        out.push_str(&format!("<tr>{cells}</tr>\n"));
    }
    for row in rows {
        let cells: String = row
            .iter()
            .map(|c| format!("<td>{}</td>", escape(c)))
            .collect();
        out.push_str(&format!("<tr>{cells}</tr>\n"));
    }
    out.push_str("</table>");
    out
}

fn list(lines: &[String]) -> String {
    let lines: String = lines
        .iter()
        .map(|l| format!("<li>{}</li>\n", escape(l)))
        .collect();
    format!("<ul>\n{lines}</ul>")
}

/// The first section: the number of items of each array of `counts`, then the values of `values`.
fn summary(doc: &Json, counts: &[&str], values: &[&str]) -> String {
    let counts = counts
        .iter()
        .map(|k| (k, items(doc, k).count().to_string()));
    let values = values.iter().map(|k| (k, doc[k].to_string()));
    let rows: String = counts
        .chain(values)
        .map(|(k, v)| format!("<tr><th>{k}</th><td>{}</td></tr>\n", escape(&v)))
        .collect();
    section("summary", &format!("<table>\n{rows}</table>"))
}

fn coverage_section(model: &Model, doc: &Json) -> Option<String> {
    let chart = project::labels_chart(model, Some(&coverage_of(doc)?));
    Some(section("coverage", &render(&chart, Format::Svg)))
}

/// The paths of the results as charts, without the completed ones.
fn path_sections(doc: &Json) -> Vec<String> {
    paths_of(doc)
        .iter()
        .filter(|p| !p.completed)
        .map(|p| section(&p.title, &p.body()))
        .collect()
}

/// The most states drawn in a report's graph of the states (a larger graph is left out with a note).
const HTML_MAX_STATES: usize = 200;

fn states_sections(doc: &Json) -> Vec<String> {
    states_of(doc)
        .iter()
        .map(|(seed, graph)| {
            let title = format!("states (seed {seed})");
            let body = if graph.states.len() > HTML_MAX_STATES {
                format!("<p>{} states: too many to draw.</p>", graph.states.len())
            } else {
                render(&project::states_chart(&title, graph), Format::Svg)
            };
            section(&title, &body)
        })
        .collect()
}

/// The report of `yomi verify --html` (6.27).
pub(crate) fn verify_html(model: &Model, doc: &Json) -> String {
    let mut sections = vec![summary(
        doc,
        &[
            "breaches",
            "violations",
            "reached",
            "untried",
            "errors",
            "warnings",
            "unanswered",
        ],
        &["states", "truncated"],
    )];
    let breaches: Vec<String> = items(doc, "breaches")
        .map(|b| {
            format!(
                "{} {} {} ({}:{})",
                text(b, "contract"),
                text(b, "kind"),
                text(b, "name"),
                text(b, "file"),
                b["line"]
            )
        })
        .collect();
    if !breaches.is_empty() {
        sections.push(section("breaches", &list(&breaches)));
    }
    let untried: Vec<String> = items(doc, "untried")
        .map(|u| {
            format!(
                "{} {} {} ({}:{})",
                text(u, "contract"),
                text(u, "kind"),
                text(u, "rule"),
                text(u, "contract_file"),
                u["line"]
            )
        })
        .collect();
    if !untried.is_empty() {
        sections.push(section("rules never tried", &list(&untried)));
    }
    sections.extend(coverage_section(model, doc));
    sections.extend(path_sections(doc));
    sections.extend(states_sections(doc));
    page("yomi verify", &sections)
}

/// The report of `yomi test --html` (6.17). `diffs` are the names of the golden files that differ and the parts that do.
/// Without a model (no entry file), only what the `#[test]` `fn`s and labels gave.
pub(crate) fn test_html(model: Option<&Model>, doc: &Json, diffs: &[(String, String)]) -> String {
    let mut sections = vec![summary(
        doc,
        &[
            "tests",
            "errors",
            "warnings",
            "unanswered",
            "dead_ends",
            "paths",
        ],
        &["states", "truncated"],
    )];
    let tests: Vec<Vec<String>> = items(doc, "tests")
        .map(|t| {
            let ok = t["ok"] == true;
            vec![
                text(t, "name").to_string(),
                match t["frames"].as_u64() {
                    Some(n) => format!("{} ({n} frames)", if ok { "ok" } else { "FAILED" }),
                    None => if ok { "ok" } else { "FAILED" }.to_string(),
                },
                error_notes(t).join(", "),
            ]
        })
        .collect();
    if !tests.is_empty() {
        sections.push(section(
            "tests",
            &table(&["test", "result", "error"], &tests),
        ));
    }
    if !diffs.is_empty() {
        let body: Vec<String> = diffs
            .iter()
            .map(|(name, diff)| format!("<h3>{}</h3>\n<pre>{}</pre>", escape(name), escape(diff)))
            .collect();
        sections.push(section("golden: mismatched", &body.join("\n")));
    }
    let golden: Vec<String> = ["stale", "new", "unexplored"]
        .iter()
        .flat_map(|key| {
            strings(&doc["golden"], key)
                .into_iter()
                .map(move |n| format!("{key}: {n}"))
        })
        .collect();
    if !golden.is_empty() {
        sections.push(section("golden", &list(&golden)));
    }
    sections.extend(model.and_then(|m| coverage_section(m, doc)));
    let options = strings(doc, "unchosen_options");
    if !options.is_empty() {
        sections.push(section("unchosen options", &list(&options)));
    }
    sections.extend(path_sections(doc));
    let completed: Vec<Vec<String>> = items(doc, "paths")
        .map(|p| {
            let answers: Vec<String> = strings(p, "answers")
                .iter()
                .map(|a| shown_answer(a))
                .collect();
            vec![
                text(p, "name").to_string(),
                p["seed"].to_string(),
                answers.join(", "),
            ]
        })
        .collect();
    if !completed.is_empty() {
        sections.push(section(
            "paths",
            &table(&["path", "seed", "answers"], &completed),
        ));
    }
    sections.extend(states_sections(doc));
    page("yomi test", &sections)
}

/// The report of `yomi compat --html` (6.28).
pub(crate) fn compat_html(doc: &Json) -> String {
    let mut sections = vec![summary(doc, &["saves"], &["failed", "positions_lost"])];
    let saves: Vec<Vec<String>> = items(doc, "saves")
        .map(|s| {
            let count = |key: &str| items(s, key).count();
            let result = if let Some(code) = s["error"].as_str() {
                format!("not loaded: {code}")
            } else if count("errors") + count("broken") > 0 {
                format!(
                    "errors: {}, broken rules: {}",
                    count("errors"),
                    count("broken")
                )
            } else if s["position_lost"] == true {
                "position lost".to_string()
            } else {
                "ok".to_string()
            };
            let changes: Vec<String> = [
                ("migrated", "migrated_vars"),
                ("added", "added_vars"),
                ("removed", "removed_vars"),
                ("adapted", "adapted_types"),
            ]
            .iter()
            .filter(|(_, key)| count(key) > 0)
            .map(|(what, key)| format!("{what}: {}", strings(s, key).join(", ")))
            .collect();
            vec![
                text(s, "file").to_string(),
                s["version"]
                    .as_u64()
                    .map_or_else(String::new, |v| v.to_string()),
                text(s, "stop").to_string(),
                result,
                text(s, "resolved_by").to_string(),
                changes.join("; "),
                s["states"].to_string(),
            ]
        })
        .collect();
    if !saves.is_empty() {
        sections.push(section(
            "saves",
            &table(
                &[
                    "save",
                    "version",
                    "stop",
                    "result",
                    "resolved by",
                    "changes",
                    "states",
                ],
                &saves,
            ),
        ));
    }
    sections.extend(path_sections(doc));
    page("yomi compat", &sections)
}

/// Writes a report (`--html`). `false` when it cannot be written (reported).
pub(crate) fn write_html<E: Write>(loc: &Localizer, path: &Path, html: &str, err: &mut E) -> bool {
    let Err(e) = yomi_resolver::files::output(path, html.as_bytes()) else {
        return true;
    };
    let mut a = one("path", modules::shown(path));
    a.set("reason", e.to_string());
    let _ = writeln!(err, "{}", loc.fmt("html-write-failed", Some(&a)));
    false
}
