//! Checks `yomi report` (section 6.34 of `spec/host/06-cli/`).

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

const GOOD: &str = "use std::input

save var gold: int = 10

fn price(n: int) -> int {
    n * 2
}

#[test]
fn two_cost_four() {
    assert_eq(price(2), 4)
}

label start {
    let n = @input::integer(\"buy?\", 0, 0, 3)
    gold -= price(n)
    end
}
";

const CONTRACT: &str = "contract shop for main {
    invariant gold >= 0
}
";

fn yomi(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_yomi"))
        .args(args)
        .current_dir(dir)
        .env("YOMI_CLI_LANG", "en")
        .output()
        .expect("yomi starts")
}

fn text(b: &[u8]) -> String {
    String::from_utf8(b.to_vec()).expect("UTF-8")
}

/// A project whose entry file is `script`.
fn project(script: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let toml =
        "[project]\nname = \"shop\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"main.yomi\"\n";
    std::fs::write(dir.path().join("yomi.toml"), toml).unwrap();
    std::fs::write(dir.path().join("main.yomi"), script).unwrap();
    std::fs::write(dir.path().join("main.contract.yomi"), CONTRACT).unwrap();
    dir
}

fn report(dir: &Path, code: i32) -> Value {
    let out = yomi(dir, &["report", "--json"]);
    assert_eq!(out.status.code(), Some(code), "{}", text(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out.stdout)))
}

fn statuses(report: &Value) -> Vec<(&str, &str)> {
    report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["name"].as_str().unwrap(), c["status"].as_str().unwrap()))
        .collect()
}

fn problems(report: &Value, name: &str) -> Vec<String> {
    report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["name"] == name)
        .flat_map(|c| c["problems"].as_array().unwrap())
        .map(|p| p.as_str().unwrap().to_string())
        .collect()
}

// @spec: cli-report.verdict cli-report.output
#[test]
fn a_sound_project_passes_and_what_is_not_checked_is_told() {
    let dir = project(GOOD);
    let r = report(dir.path(), 0);
    assert_eq!(r["verdict"], "pass", "{r}");
    assert_eq!(r["project"], "shop");
    assert_eq!(
        statuses(&r),
        [
            ("check", "pass"),
            ("format", "pass"),
            ("tests", "pass"),
            ("paths", "pass"),
            ("coverage", "pass"),
            ("contracts", "pass"),
            ("saves", "none"),
        ]
    );
    assert!(r["results"]["verify"]["states"].is_u64(), "{r}");
    assert!(r["results"]["compat"].is_null(), "{r}");
    let out = yomi(dir.path(), &["report"]);
    let shown = text(&out.stdout);
    assert!(
        shown.starts_with("✓ shop: Passed (6 OK, 0 attention, 0 failed, 1 not checked)\n"),
        "{shown}"
    );

    assert_eq!(yomi(dir.path(), &["release"]).status.code(), Some(0));
    let r = report(dir.path(), 0);
    assert_eq!(statuses(&r)[6], ("saves", "pass"), "{r}");
}

#[test]
fn warnings_formatting_and_gaps_need_attention_without_failing() {
    let script = GOOD.replace("    n * 2", "  n * 2")
        + "\nlabel secret {\n    let ok = @input::confirm(\"?\")\n    end\n}\n";
    let r = report(project(&script).path(), 0);
    assert_eq!(r["verdict"], "attention", "{r}");
    assert_eq!(statuses(&r)[1], ("format", "attention"), "{r}");
    assert_eq!(problems(&r, "format"), ["main.yomi"], "{r}");
    assert_eq!(statuses(&r)[4], ("coverage", "attention"), "{r}");
    assert!(
        problems(&r, "coverage")
            .iter()
            .any(|p| p.contains("main::secret")),
        "{r}"
    );
}

// @spec: cli-report.html.single-document
#[test]
fn failures_are_told_by_check_and_drawn_in_the_html() {
    let script = GOOD
        .replace("n * 2", "n * 5")
        .replace("    end\n", "    let share = 10 / (gold + 5)\n    end\n");
    let dir = project(&script);
    let contract = CONTRACT.replace("gold >= 0", "gold > 10");
    std::fs::write(dir.path().join("main.contract.yomi"), contract).unwrap();
    let r = report(dir.path(), 1);
    assert_eq!(r["verdict"], "fail", "{r}");
    assert_eq!(statuses(&r)[2], ("tests", "fail"), "{r}");
    assert_eq!(statuses(&r)[3], ("paths", "fail"), "{r}");
    assert_eq!(statuses(&r)[5], ("contracts", "fail"), "{r}");
    // `test` and `verify` both find the division by zero, which is told once
    let paths = problems(&r, "paths");
    assert_eq!(paths.len(), 1, "{r}");
    assert!(paths[0].contains("division_by_zero"), "{r}");
    assert!(problems(&r, "contracts")[0].contains("gold > 10"), "{r}");

    let out = yomi(dir.path(), &["report", "--html", "r.html"]);
    assert_eq!(out.status.code(), Some(1));
    let html = std::fs::read_to_string(dir.path().join("r.html")).unwrap();
    assert!(html.contains("<h1>Failed</h1>"), "{html}");
    assert!(html.contains("<svg"), "{html}");
    assert!(!html.contains("<script"), "{html}");

    let out = yomi(dir.path(), &["report", "--html", "missing/r.html"]);
    assert!(
        text(&out.stderr).contains("missing"),
        "{}",
        text(&out.stderr)
    );
}

// @spec: cli-report.contract-errors
#[test]
fn a_broken_attribute_is_counted_with_the_contracts() {
    let script = GOOD.replace("fn price", "#[requires(n < 3)]\nfn price");
    let dir = project(&script);
    std::fs::remove_file(dir.path().join("main.contract.yomi")).unwrap();
    let r = report(dir.path(), 1);
    assert_eq!(statuses(&r)[3], ("paths", "pass"), "{r}");
    assert_eq!(statuses(&r)[5], ("contracts", "fail"), "{r}");
}

// @spec: cli-report.check-failed
#[test]
fn nothing_else_runs_when_the_check_fails() {
    let r = report(project("label start {\n    nothing\n}\n").path(), 1);
    assert_eq!(statuses(&r)[0], ("check", "fail"), "{r}");
    assert!(statuses(&r)[1..].iter().all(|(_, s)| *s == "none"), "{r}");
    assert!(r["results"]["test"].is_null(), "{r}");
}

#[test]
fn a_project_without_an_entry_file_is_checked_as_far_as_it_can_be() {
    let dir = project("pub fn twice(n: int) -> int {\n    n * 2\n}\n");
    std::fs::remove_file(dir.path().join("main.contract.yomi")).unwrap();
    let toml = "[project]\nname = \"lib\"\nversion = \"0.1.0\"\n";
    std::fs::write(dir.path().join("yomi.toml"), toml).unwrap();
    let r = report(dir.path(), 0);
    assert_eq!(statuses(&r)[0], ("check", "pass"), "{r}");
    assert!(statuses(&r)[2..].iter().all(|(_, s)| *s == "none"), "{r}");
}

#[test]
fn a_search_that_is_cut_off_needs_attention() {
    let script = GOOD.replace(
        "    end\n",
        "    let more = @input::integer(\"more?\", 0, 0, 3)\n    gold += more\n    end\n",
    );
    let out = yomi(
        project(&script).path(),
        &["report", "--json", "--max-states", "1"],
    );
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(statuses(&r)[3], ("paths", "attention"), "{r}");
    assert_eq!(statuses(&r)[5], ("contracts", "attention"), "{r}");
}

const FAILING: &str = "label start {\n  choice {\n    「割る」 #div => {\n      let x = 1 / 0\n      ${x}\n    }\n    「終わる」 #stop => end\n  }\n}\n";

// @spec: cli-report.seven-items cli-report.none cli-report.json.project cli-report.json.checks cli-report.json.results
#[test]
fn the_seven_items_are_always_given_in_their_order() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.script.yomi"), FAILING).unwrap();
    let out = yomi(dir.path(), &["report", "a.script.yomi"]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stdout).unwrap();
    let mut lines = text.lines();
    // the items that have nothing to check do not change the verdict, and their number is given with it
    assert!(
        lines
            .next()
            .unwrap()
            .ends_with("(1 OK, 2 attention, 1 failed, 3 not checked)"),
        "{text}"
    );
    let items: Vec<&str> = lines
        .take(7)
        .map(|l| l.trim().split(':').next().unwrap())
        .collect();
    assert_eq!(
        items,
        [
            "✓ Check",
            "! Format",
            "– Tests",
            "✗ Paths",
            "! Coverage",
            "– Contracts",
            "– Old saves"
        ]
    );

    let out = yomi(dir.path(), &["report", "a.script.yomi", "--json"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["project"], "a.script.yomi");
    let checks: Vec<(&str, &str)> = v["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["name"].as_str().unwrap(), c["status"].as_str().unwrap()))
        .collect();
    assert_eq!(
        checks,
        [
            ("check", "pass"),
            ("format", "attention"),
            ("tests", "none"),
            ("paths", "fail"),
            ("coverage", "attention"),
            ("contracts", "none"),
            ("saves", "none")
        ]
    );
    assert!(v["checks"][3]["summary"].is_string());
    assert!(v["checks"][3]["problems"][0].is_string());
    assert!(v["results"]["test"].is_object());
    assert!(v["results"]["verify"].is_null() && v["results"]["compat"].is_null());

    std::fs::write(
        dir.path().join("yomi.toml"),
        "[project]\nname = \"shop\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"a.script.yomi\"\n",
    )
    .unwrap();
    let out = yomi(dir.path(), &["report", "--json"]);
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v["project"],
        "shop",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// @spec: cli-report.html.language cli-report.html.always-written
#[test]
fn the_html_is_written_in_the_display_language_though_something_failed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.script.yomi"), FAILING).unwrap();
    for (lang, verdict) in [("en", "<h1>Failed<"), ("ja", "<h1>失敗<")] {
        let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
            .args([
                "--lang",
                lang,
                "report",
                "a.script.yomi",
                "--html",
                "r.html",
            ])
            .current_dir(dir.path())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1));
        let page = std::fs::read_to_string(dir.path().join("r.html")).unwrap();
        assert!(page.contains(verdict), "{lang}");
    }
    let out = yomi(
        dir.path(),
        &["report", "a.script.yomi", "--html", "no/such/dir/r.html"],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("Cannot write the report"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// @spec: cli-report.unreadable cli-report.coverage-skip
#[test]
fn a_file_that_cannot_be_read_is_a_problem_of_the_check_and_skipped_labels_count_as_reached() {
    let dir = tempfile::tempdir().unwrap();
    let toml =
        "[project]\nname = \"app\"\nversion = \"0.1.0\"\n\n[modules]\nentry = \"main.yomi\"\n";
    std::fs::write(
        dir.path().join("main.yomi"),
        "label start {\n    @ui::say(\"a\")\n    call skipped()\n    end\n}\n\n#[explore(skip)]\nlabel skipped() {\n    @ui::say(\"in\")\n    return\n}\n",
    )
    .unwrap();
    std::fs::write(dir.path().join("yomi.toml"), toml).unwrap();
    let out = yomi(dir.path(), &["report"]);
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        shown.contains("Coverage: Labels 2/2, stop points 2/2 (labels not explored inside: 1)"),
        "{shown}"
    );

    std::fs::write(
        dir.path().join("yomi.toml"),
        format!("{toml}\n[host]\ndecls = \"nope.json\"\n"),
    )
    .unwrap();
    let out = yomi(dir.path(), &["report"]);
    assert_eq!(out.status.code(), Some(1));
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        shown.contains("✗ Check: The files could not be read"),
        "{shown}"
    );
    assert!(
        shown.contains("    nope.json: error: cannot read nope.json"),
        "{shown}"
    );
}

// @spec: cli-report.contracts-untried
#[test]
fn a_rule_never_tried_needs_attention() {
    let dir = project(GOOD);
    let contract = "\
contract main for main {
    protocol event::wait at most 1
    can always end
}
";
    std::fs::write(dir.path().join("main.contract.yomi"), contract).unwrap();
    let r = report(dir.path(), 0);
    let found = statuses(&r);
    assert!(found.contains(&("contracts", "attention")), "{found:?}");
    assert_eq!(
        problems(&r, "contracts"),
        ["never tried: protocol @event::wait at most 1 (main.contract.yomi:2)"]
    );
}
