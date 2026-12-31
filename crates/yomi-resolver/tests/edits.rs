//! `yomi.toml` and `yomi.lock` with random edits are read or refused, never a panic, and only checked names get through.
//! `YOMI_INVARIANT_CASES` and `YOMI_INVARIANT_SEED` set the number of cases and the first seed.

use std::path::Path;

use yomi_resolver::{deps, project};

const PROJECT: &str = r#"[project]
name = "quest"
version = "0.1.0"
yomi-version = "0.5"

[modules]
root = "src"
entry = "main.yomi"

[host]
decls = "host.json"

[store]
path = "game.sqlite"
migrations = ["1.sql", "2.sql"]

[store.tables]
heroes = "main::Hero"

[runs]
store = "runs"

[time]
steps-per-second = 60

[dialects]
board = "board_dialect"

[lints]
unused_variable = "deny"

[dependencies]
kit = { path = "../kit" }
easing = { git = "https://example.com/easing.git", tag = "v1.0.0" }
shapes = { git = "https://example.com/shapes.git", rev = "0123456789abcdef0123456789abcdef01234567" }
colors = { workspace = true }

[workspace]
members = ["games/*", "tools"]
exclude = ["games/old"]

[workspace.dependencies]
colors = { path = "../colors" }
"#;

const LOCK: &str = r#"version = 1

[[package]]
name = "easing"
version = "1.0.0"
source = "git+https://example.com/easing.git?tag=v1.0.0#0123456789abcdef0123456789abcdef01234567"

[[package]]
name = "kit"
version = "0.1.0"
dependencies = ["easing"]
"#;

/// Put in place of a piece of the text.
const PIECES: &[&str] = &[
    "",
    "\"",
    "\"\"\"",
    "'",
    "[",
    "]",
    "[[",
    "{",
    "}",
    "=",
    ",",
    ".",
    "#",
    "\n",
    "\0",
    "\\",
    "\\u0000",
    "..",
    "../",
    "/",
    "-",
    "--",
    "あ",
    "é",
    "\u{202e}",
    "0",
    "-1",
    "99999999999999999999",
    "1e999",
    "nan",
    "true",
    "[]",
    "{}",
    "**",
    "?",
    "git+",
    "?tag=",
    "?rev=",
    "2020-01-01",
];

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
}

fn number(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// The places where words and marks start, and the end.
fn places(text: &str) -> Vec<usize> {
    let mut out = vec![0];
    let mut last = None;
    for (i, c) in text.char_indices() {
        let kind = c.is_alphanumeric();
        if !kind || last != Some(kind) {
            out.push(i);
        }
        last = Some(kind);
    }
    out.push(text.len());
    out
}

fn edited(text: &str, rng: &mut Rng) -> String {
    let mut text = text.to_string();
    for _ in 0..=rng.below(3) {
        let at = places(&text);
        let i = rng.below(at.len());
        let from = at[i];
        let to = at[(i + rng.below(4)).min(at.len() - 1)];
        // A piece of the text itself, or one of the list
        let piece = if rng.below(3) == 0 {
            let j = rng.below(at.len());
            text[at[j]..at[(j + 1 + rng.below(12)).min(at.len() - 1)]].to_string()
        } else {
            PIECES[rng.below(PIECES.len())].to_string()
        };
        text.replace_range(from..to, &piece);
    }
    text
}

fn write(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// Runs `check` for every seed, naming the seed and the text that made it panic.
fn each(text: &str, cases: u64, check: impl Fn(&str)) {
    let first = number("YOMI_INVARIANT_SEED", 1);
    for seed in first..first + cases {
        let text = edited(text, &mut Rng(seed));
        let run = std::panic::AssertUnwindSafe(|| check(&text));
        assert!(std::panic::catch_unwind(run).is_ok(), "seed={seed}\n{text}");
    }
}

#[test]
fn an_edited_project_file_is_read_or_refused() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("quest/yomi.toml");
    write(&file, "");
    let read = std::cell::Cell::new(0);
    each(PROJECT, 10 * number("YOMI_INVARIANT_CASES", 300), |text| {
        let (project, issues) = project::parse(&file, text, "0.5.1");
        for i in &issues {
            i.line_col(text);
        }
        let Some(project) = project else {
            return assert!(!issues.is_empty(), "refused without a reason");
        };
        read.set(read.get() + 1);
        for d in &project.dependencies {
            assert!(project::valid_package_name(&d.name), "{:?}", d.name);
        }
    });
    assert!(read.get() > 0);
}

#[test]
fn an_edited_lock_file_is_read_or_refused() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        &root.join("kit/yomi.toml"),
        "[project]\nname = \"kit\"\nversion = \"0.1.0\"\n\n[lib]\n",
    );
    write(
        &root.join("kit/util.yomi"),
        "pub fn one() -> int {\n    return 1\n}\n",
    );
    write(
        &root.join("quest/yomi.toml"),
        "[project]\nname = \"quest\"\nversion = \"0.1.0\"\n\n[dependencies]\nkit = { path = \"../kit\" }\n",
    );
    let (project, _, _) = project::load(&root.join("quest/yomi.toml"));
    let project = project.unwrap();
    let options = deps::Options {
        offline: true,
        ..deps::Options::default()
    };
    let lock = root.join("quest/yomi.lock");
    each(LOCK, number("YOMI_INVARIANT_CASES", 300), |text| {
        write(&lock, text);
        let _ = deps::resolve(&project, &options);
    });
    // Nothing but the projects
    assert_eq!(std::fs::read_dir(root).unwrap().count(), 2);
}
