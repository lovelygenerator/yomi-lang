//! Checks the grammar of the spec: the language, the script DSL and the contract files. The `ebnf` blocks of the sections are the source of
//! the grammar: every rule is defined in one place, every name it uses is defined (the script DSL uses the rules of the
//! language), and every rule is reachable from a start symbol. The appendix of each part is made from its blocks; this
//! test fails when one is out of date.
//!
//! The rules are also compared with the parser: the sources that compile (the examples of the spec, the samples and the
//! tests of the core) can be read with the rules, and what the parser rejects cannot (`grammar/ebnf.rs`).
//!
//! To write the appendix again: `YOMI_BLESS=1 cargo test -p yomi-cli --test spec_grammar`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "grammar/ebnf.rs"]
mod ebnf;

use ebnf::Grammar;

const APPENDIX: &str = "appendix-grammar.md";

/// A part of the spec with a grammar: its directory under `spec/`, the rules its grammar starts from, and the text of
/// its appendix before the rules.
struct Part {
    dir: &'static str,
    start: &'static [&'static str],
    head: &'static str,
}

const PARTS: &[Part] = &[
    Part {
        dir: "language",
        start: &["module", "schema_file", "migrations_file"],
        head: "# 付録 B. 文法のまとめ\n\n\
               Yomi の文法の全体を、各節の EBNF から集めて、節の順に並べる。\
               規則の意味・制約・診断は、見出しのリンク先の節に書く。\
               ここでは注釈（`(* … *)`）を省く。記法は [0.2](00-intro.md#02-ebnf-の記法)。\
               始まりの規則は、ソースファイルの `module`（9.1）、凍結スキーマの `schema_file` と移行ファイルの `migrations_file`（14 章）である。\n\n\
               この付録は、各節の EBNF から自動で作る（手で直さない）。\n",
    },
    Part {
        dir: "dsl/script",
        start: &[
            "script_statement",
            "script_choice_option",
            "script_select_arm",
            "script_label_call",
        ],
        head: "# 付録. 台本DSLの文法のまとめ\n\n\
               台本DSLが足す文法を、各節の EBNF から集めて、節の順に並べる。\
               規則の意味・制約・診断は、見出しのリンク先の節に書く。\
               ここでは注釈（`(* … *)`）を省く。記法は [language の 0.2](../../language/00-intro.md#02-ebnf-の記法)。\
               ここにない規則（`statement`・`expression` など）は、コア言語の規則である（[language の付録 B](../../language/appendix-grammar.md)）。\n\n\
               始まりの規則は、台本DSLのファイルのラベル・ブロックの中の行 `script_statement` と、選択肢 `script_choice_option`（1.6）と、`select` の停止型コマンドの腕 `script_select_arm`（1.4）と、`call` の `script_label_call`（1.4）である。\n\n\
               この付録は、各節の EBNF から自動で作る（手で直さない）。\n",
    },
    Part {
        dir: "dsl/contract",
        start: &["contract_file"],
        head: "# 付録. 契約ファイルの文法のまとめ\n\n\
               契約ファイルの文法を、各節の EBNF から集めて、節の順に並べる。\
               規則の意味・制約・エラーは、見出しのリンク先の節に書く。\
               ここでは注釈（`(* … *)`）を省く。記法は [language の 0.2](../../language/00-intro.md#02-ebnf-の記法)。\
               ここにない規則（`expression`・`name_path` など）は、コア言語の規則である（[language の付録 B](../../language/appendix-grammar.md)）。\n\n\
               始まりの規則は、契約ファイル全体の `contract_file`（1.1）である。\n\n\
               この付録は、各節の EBNF から自動で作る（手で直さない）。\n",
    },
];

/// One `ebnf` block: the file it is in (relative to `spec/language`), the `##` heading above it, and its text.
struct Block {
    file: String,
    section: String,
    text: String,
}

/// One rule: its name, the names it uses, and where it is.
struct Rule {
    name: String,
    uses: Vec<String>,
    file: String,
}

fn md_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            md_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "md") {
            out.push(p);
        }
    }
}

fn blocks(root: &Path) -> Vec<Block> {
    let mut files = Vec::new();
    md_files(root, &mut files);
    let mut out = Vec::new();
    for path in files {
        let file = path
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        if file.starts_with("appendix-") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let mut section = String::new();
        let mut body: Option<String> = None;
        for line in text.lines() {
            match &mut body {
                Some(b) if line.starts_with("```") => {
                    out.push(Block {
                        file: file.clone(),
                        section: section.clone(),
                        text: core::mem::take(b),
                    });
                    body = None;
                }
                Some(b) => {
                    b.push_str(line);
                    b.push('\n');
                }
                None if line == "```ebnf" => body = Some(String::new()),
                None => {
                    if let Some(h) = line.strip_prefix("## ") {
                        section = h.to_string();
                    }
                }
            }
        }
    }
    out
}

/// The pieces of an EBNF text: names, terminals (`"…"`, `'…'`), special sequences (`? … ?`), comments (`(* … *)`) and
/// other characters.
#[derive(PartialEq)]
enum Piece<'a> {
    Name(&'a str),
    Quoted(&'a str),
    Comment(&'a str),
    Other(char),
}

fn pieces(text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut i = 0;
    let b = text.as_bytes();
    while i < text.len() {
        let rest = &text[i..];
        let closing = |open: &str, close: &str| {
            let end = rest[open.len()..]
                .find(close)
                .unwrap_or_else(|| panic!("unclosed {open} in: {rest}"));
            open.len() + end + close.len()
        };
        let len = match b[i] {
            b'"' => closing("\"", "\""),
            b'\'' => closing("'", "'"),
            b'?' => closing("?", "?"),
            b'(' if rest.starts_with("(*") => closing("(*", "*)"),
            c if c == b'_' || c.is_ascii_alphabetic() => rest
                .find(|c: char| !(c == '_' || c.is_ascii_alphanumeric()))
                .unwrap_or(rest.len()),
            _ => rest.chars().next().unwrap().len_utf8(),
        };
        let piece = &rest[..len];
        out.push(match b[i] {
            b'"' | b'\'' | b'?' => Piece::Quoted(piece),
            b'(' if len > 1 => Piece::Comment(piece),
            c if c == b'_' || c.is_ascii_alphabetic() => Piece::Name(piece),
            _ => Piece::Other(piece.chars().next().unwrap()),
        });
        i += len;
    }
    out
}

fn rules(blocks: &[Block]) -> Vec<Rule> {
    let mut out = Vec::new();
    for block in blocks {
        let ps = pieces(&block.text);
        let mut words = ps
            .iter()
            .filter(|p| !matches!(p, Piece::Comment(_) | Piece::Other(' ' | '\n' | '\t')));
        while let Some(first) = words.next() {
            let Piece::Name(name) = first else {
                panic!("{}: a rule must start with its name", block.file);
            };
            assert!(
                matches!(words.next(), Some(Piece::Other('='))),
                "{}: `=` must follow the name {name}",
                block.file
            );
            let mut uses = Vec::new();
            loop {
                match words.next() {
                    Some(Piece::Other(';')) => break,
                    // Names that start with a capital letter are Unicode properties (`XID_Start`)
                    Some(Piece::Name(n)) if n.starts_with(|c: char| c.is_ascii_lowercase()) => {
                        uses.push(n.to_string());
                    }
                    Some(_) => {}
                    None => panic!("{}: the rule {name} does not end with `;`", block.file),
                }
            }
            out.push(Rule {
                name: name.to_string(),
                uses,
                file: block.file.clone(),
            });
        }
    }
    out
}

/// The anchor of a heading, as GitHub makes it.
fn anchor(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '_' || c == '-' => Some(c),
            _ => None,
        })
        .collect()
}

/// The text of a block without its comments, its trailing spaces and the lines that only held comments.
fn without_comments(text: &str) -> String {
    let mut s = String::new();
    for p in pieces(text) {
        match p {
            Piece::Name(t) | Piece::Quoted(t) => s.push_str(t),
            Piece::Comment(_) => {}
            Piece::Other(c) => s.push(c),
        }
    }
    let mut out = String::new();
    for line in s.lines() {
        let line = line.trim_end();
        if !line.trim().is_empty() {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn appendix(head: &str, blocks: &[Block], rules: &[Rule]) -> String {
    let mut s = format!("{head}\n## 規則\n");
    let mut last: Option<(&str, &str)> = None;
    for b in blocks {
        if last != Some((b.file.as_str(), b.section.as_str())) {
            s.push_str(&format!(
                "\n### [{}]({}#{})\n\n",
                b.section.replace('`', ""),
                b.file,
                anchor(&b.section)
            ));
            last = Some((&b.file, &b.section));
        } else {
            s.push('\n');
        }
        s.push_str("```ebnf\n");
        s.push_str(&without_comments(&b.text));
        s.push_str("```\n");
    }
    s.push_str("\n## 規則の索引\n\n| 規則 | 節 |\n| --- | --- |\n");
    let sections: BTreeMap<&str, (&str, &str)> = rules
        .iter()
        .map(|r| {
            let b = blocks
                .iter()
                .find(|b| b.file == r.file && rules_of(b).contains(&r.name))
                .unwrap();
            (r.name.as_str(), (b.file.as_str(), b.section.as_str()))
        })
        .collect();
    for (name, (file, section)) in sections {
        let number = section.split(' ').next().unwrap_or(section);
        s.push_str(&format!(
            "| `{name}` | [{number}]({file}#{}) |\n",
            anchor(section)
        ));
    }
    s
}

fn rules_of(block: &Block) -> Vec<String> {
    rules(core::slice::from_ref(block))
        .into_iter()
        .map(|r| r.name)
        .collect()
}

#[test]
fn the_grammar_is_whole_and_the_appendices_are_up_to_date() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let parts: Vec<(&Part, Vec<Block>, Vec<Rule>)> = PARTS
        .iter()
        .map(|p| {
            let b = blocks(&manifest.join("spec").join(p.dir));
            let r = rules(&b);
            (p, b, r)
        })
        .collect();
    let all: Vec<(&str, &Rule)> = parts
        .iter()
        .flat_map(|(p, _, rs)| rs.iter().map(move |r| (p.dir, r)))
        .collect();
    let mut problems = Vec::new();

    let mut defined: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (dir, r) in &all {
        defined
            .entry(&r.name)
            .or_default()
            .push(format!("{dir}/{}", r.file));
    }
    for (name, files) in &defined {
        if files.len() > 1 {
            problems.push(format!("{name} is defined more than once: {files:?}"));
        }
    }
    for (dir, r) in &all {
        for u in &r.uses {
            if !defined.contains_key(u.as_str()) {
                problems.push(format!(
                    "{} uses {u}, which is not defined ({dir}/{})",
                    r.name, r.file
                ));
            }
        }
    }
    let mut reached: BTreeSet<&str> = BTreeSet::new();
    let mut todo: Vec<&str> = PARTS.iter().flat_map(|p| p.start.iter().copied()).collect();
    while let Some(name) = todo.pop() {
        if reached.insert(name) {
            for (_, r) in all.iter().filter(|(_, r)| r.name == name) {
                todo.extend(r.uses.iter().map(String::as_str));
            }
        }
    }
    for (dir, r) in &all {
        if !reached.contains(r.name.as_str()) {
            problems.push(format!(
                "{} cannot be reached from a start rule ({dir}/{})",
                r.name, r.file
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    let bless = std::env::var_os("YOMI_BLESS").is_some();
    for (part, blocks, rules) in &parts {
        let made = appendix(part.head, blocks, rules);
        let path = manifest.join("spec").join(part.dir).join(APPENDIX);
        if bless {
            std::fs::write(&path, &made).unwrap();
            let source = manifest.join("../../spec").join(part.dir);
            if source.exists() {
                std::fs::write(source.join(APPENDIX), &made).unwrap();
            }
            continue;
        }
        let written = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            written == made,
            "spec/{}/{APPENDIX} is out of date: run `YOMI_BLESS=1 cargo test -p yomi-cli --test spec_grammar`",
            part.dir
        );
    }
}

/// The grammars of a core language file and of a script DSL file.
fn grammars() -> (Grammar, Grammar) {
    let spec = Path::new(env!("CARGO_MANIFEST_DIR")).join("spec");
    let language = blocks(&spec.join("language"));
    let script = blocks(&spec.join("dsl/script"));
    let words = std::fs::read_to_string(spec.join("language/01-lexical.md")).unwrap();
    let section = words.split("\n## 1.5 ").nth(1).unwrap();
    let reserved = section.split("```").nth(1).unwrap();
    let grammar = |parts: &[&[Block]]| Grammar::new(parts.iter().copied().flatten(), reserved);
    (
        grammar(&[&language]),
        grammar(&[&language, &script]).script(),
    )
}

/// The `yomi` code blocks of the Markdown files under `dir`, with where they are.
fn examples(dir: &Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    md_files(dir, &mut files);
    let mut out = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path).unwrap().replace('\r', "");
        for (i, part) in text.split("```yomi\n").skip(1).enumerate() {
            let code = part.split("```").next().unwrap();
            let name = format!("{}, example {}", path.display(), i + 1);
            out.push((name, code.to_string()));
        }
    }
    out
}

/// The sources under `dir`, except those with an error on purpose (`diag_…`) and those of other DSLs.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for p in entries.map(|e| e.unwrap().path()) {
        let name = p.file_name().unwrap().to_string_lossy().to_string();
        if name.starts_with("diag_") || name == "target" {
            continue;
        }
        if p.is_dir() {
            sources(&p, out);
        } else if name.ends_with(".script.yomi")
            || name.ends_with(".yomi") && !name[..name.len() - 5].contains('.')
        {
            out.push(p);
        }
    }
}

/// Runs `f` on a thread with a large stack (the reader is recursive).
fn on_large_stack(f: impl FnOnce() + Send + 'static) {
    let run = std::thread::Builder::new()
        .stack_size(512 << 20)
        .spawn(f)
        .unwrap();
    if let Err(e) = run.join() {
        std::panic::resume_unwind(e);
    }
}

#[test]
fn sources_that_compile_can_be_read_with_the_grammar() {
    on_large_stack(|| {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
        let (core, script) = grammars();
        let mut problems = Vec::new();
        let mut read = |grammar: &Grammar, name: &str, text: &str| {
            if let Err(e) = grammar.read(text) {
                problems.push(format!("{name}: {e}"));
            }
        };
        for (grammar, part) in [(&core, "language"), (&script, "dsl/script")] {
            for (name, text) in examples(&manifest.join("spec").join(part)) {
                read(grammar, &name, &text);
            }
        }
        // Not in the packaged crate
        let mut files = Vec::new();
        for dir in [
            "examples",
            "crates/yomi-core/tests/golden",
            "crates/yomi-cli/src/commands/new",
        ] {
            sources(&manifest.join("../..").join(dir), &mut files);
        }
        for path in files {
            let name = path.display().to_string();
            let grammar = if name.ends_with(".script.yomi") {
                &script
            } else {
                &core
            };
            read(grammar, &name, &std::fs::read_to_string(&path).unwrap());
        }
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    });
}

/// Whether `yomi check` finds no error in `text` as a core language file.
fn compiles(text: &str) -> Result<(), String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("example.yomi");
    std::fs::write(&path, text).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_yomi"))
        .arg("check")
        .arg(&path)
        .output()
        .unwrap();
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

#[test]
fn the_parser_and_the_grammar_accept_the_same_forms() {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/grammar/forms.yomi"),
    )
    .unwrap();
    if let Err(e) = compiles(&text) {
        panic!("forms.yomi: {e}");
    }
    on_large_stack(move || {
        let (core, _) = grammars();
        core.read(&text)
            .unwrap_or_else(|e| panic!("forms.yomi: {e}"));
        for text in REJECTED {
            assert!(core.read(text).is_err(), "the grammar accepts: {text}");
            assert!(compiles(text).is_err(), "the parser accepts: {text}");
        }
    });
}

/// Forms near the accepted ones that neither the parser nor the grammar takes.
const REJECTED: &[&str] = &[
    "fn f(a: int,,) {}",
    "fn f(,) {}",
    "fn f<T,>(a: T) {}",
    "fn f(mut a: &mut int) {}",
    "fn f(a: &mut int = 1) {}",
    "type A<T: Ord> = list<T>",
    "struct P()",
    "struct P { x: int }\nimpl P { label go() { end } }",
    "enum E { A() }",
    "enum E { A(int,) }",
    "label l yields { yield }",
    "label l(a: &mut int) { end }",
    "label l(,) { end }",
    "fn f(a: label(&mut int)) { }",
    "fn f() { let mut a = 1; let b = &mut a }",
    "fn f() { for x in &mut [1, 2] { } }",
    "label l(a: list<int>) { call (a)[0]() }",
    "fn f() { let g = |a: int| -> int a }",
    "fn f() { let g = |a: int,| a }",
    "fn f(xs: list<(int, int)>) -> list<int> { xs.map { (a, b) => a } }",
    "fn f(xs: list<int>) -> list<int> { xs.map { mut a => a } }",
    "fn f(xs: list<int>) {\n  for mut _ in xs { }\n}",
    "fn f(xs: list<int>) {\n  for (a, b), c in xs { }\n}",
    "fn f(a: int) -> bool { a == 1 == true }",
    "struct P { x: int }\nfn f(p: P) { let { x: y } = p }",
    "struct P { x: int }\nfn f(p: P) { let { mut x as y } = p }",
    "enum E { A(int) }\nfn f(e: E) -> int { match e { E::A(x,) => x } }",
    "enum E { A }\nimpl E { fn f(self) -> int { match self { Self => 1 } } }",
    "struct P { x: int }\nimpl P { fn a(self) -> int { 1 } }\nfn f(p: P) { let a = @p.a() }",
    "fn f() -> int { let a = 1 + return 2; a }",
    "fn f() -> int { let a = [return 2]; a[0] }",
    "use std::flow\nlabel l { select { @flow::wait(1.0)? => {} } }",
    "label l { select { call l() => {} } }",
];
