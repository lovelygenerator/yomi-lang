//! What editors need from a contract file (`spec/host/06-cli/12-lsp.md`): the names on its lines, what can be completed
//! at a position, and its outline. The editor resolves the names against the compiled scripts.

use crate::syntax::{header, is_ident, is_path, strip_comment};

/// The keywords of contract files, as their first words are written (for completion, hover and colouring).
pub const KEYWORDS: &[&str] = &[
    "contract",
    "for",
    "invariant",
    "ensures",
    "requires",
    "protocol",
    "before",
    "at",
    "most",
    "never",
    "after",
    "eventually",
    "leads",
    "to",
    "returns",
    "reach",
    "where",
    "terminates",
    "within",
    "can",
    "always",
    "end",
    "uses",
    "modifies",
    "label",
    "input",
    "in",
    "event",
];

/// The kind of a [`Token`].
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    /// The first word of a line (`invariant`, `uses`, …) or a word of its form (`for`, `before`, `where`, …).
    Keyword,
    /// The name of a contract.
    Contract,
    /// A module (after `for`).
    Module,
    /// A label (after `label` or `reach`).
    Label,
    /// The stable ID of a stop point (after `#` in `reach`).
    StopId,
    /// A command (in `uses`, `protocol` and `input`).
    Command,
    /// A module variable (in `modifies`).
    Variable,
}

/// A name or a keyword on a line of a contract file.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// The line (from 1).
    pub line: u32,
    /// The column of its first character (from 1, in characters).
    pub col: u32,
    /// The length in characters.
    pub len: u32,
    /// The kind.
    pub kind: TokenKind,
    /// The text as written (a command without its `@`; a variable, label or command with the modules written before it).
    pub text: String,
    /// For a label, a stop point and a variable: the module it is in (the contract's module when not written).
    pub module: Option<String>,
    /// For a stop point: its label.
    pub label: Option<String>,
}

/// What can be written at a position of a contract file.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// The first word of a line: outside a contract (`contract`), in a contract, or in a `label` block.
    LineStart {
        /// The contract's module (`None` outside a contract).
        module: Option<String>,
        /// Whether the line is in a `label` block.
        in_label: bool,
    },
    /// A module (after `for`).
    Module,
    /// A label of the module.
    Label {
        /// The module.
        module: String,
    },
    /// A stable ID of a stop point of the label.
    StopId {
        /// The module.
        module: String,
        /// The label.
        label: String,
    },
    /// A command (with `stop_only`, only stop commands).
    Command {
        /// Whether only stop commands can be written.
        stop_only: bool,
    },
    /// A module variable of the module.
    Variable {
        /// The module.
        module: String,
    },
    /// An expression evaluated in the module (and, in `requires`, with the parameters of the label).
    Expression {
        /// The module.
        module: String,
        /// The label of a `requires` line.
        label: Option<String>,
    },
    /// Nothing to complete.
    Nothing,
}

/// One entry of the outline: a contract, or a `label` block in one.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outline {
    /// The name.
    pub name: String,
    /// The line and column (from 1) of the name.
    pub line: u32,
    /// The column of the name.
    pub col: u32,
    /// The last line of the block.
    pub end_line: u32,
    /// The `label` blocks of a contract.
    pub children: Vec<Outline>,
}

/// The state of the lines read so far.
#[derive(Default)]
struct Scope {
    module: Option<String>,
    label: Option<String>,
}

/// Each line that is not blank or a comment: its number, its text without the comment, and the scope before it.
fn lines(src: &str, mut f: impl FnMut(u32, &str, &Scope)) {
    let mut scope = Scope::default();
    for (i, raw) in src.lines().enumerate() {
        let code = strip_comment(raw).trim_end();
        if code.trim().is_empty() {
            continue;
        }
        let no = i as u32 + 1;
        f(no, code, &scope);
        let t = code.trim();
        if t == "}" {
            if scope.label.take().is_none() {
                scope.module = None;
            }
        } else if let Some(rest) = header(t, "contract") {
            scope.module = rest
                .strip_suffix('{')
                .and_then(|h| h.split_once(" for "))
                .map(|(_, m)| m.trim().to_string())
                .or(Some(String::new()));
        } else if let Some(rest) = header(t, "label") {
            scope.label = Some(rest.trim_end_matches('{').trim().to_string());
        }
    }
}

fn chars(s: &str) -> u32 {
    s.chars().count() as u32
}

/// The names and keywords of a contract file, in line order. In an expression, the names that are not called, not
/// fields and not keywords are variables; JSON values are not split.
pub fn tokens(src: &str) -> Vec<Token> {
    let mut out = Vec::new();
    lines(src, |no, code, scope| {
        let module = scope.module.clone().unwrap_or_default();
        // A name in a `requires` line can be a parameter of the label
        let requires_label = header(code.trim(), "requires").and(scope.label.clone());
        let mut push = |start: usize, text: &str, kind: TokenKind| {
            let (text, start) = match text.strip_prefix('@') {
                Some(t) if kind == TokenKind::Command => (t, start + 1),
                _ => (text, start),
            };
            if text.is_empty() {
                return;
            }
            let (module, label, shown) = match kind {
                TokenKind::Label | TokenKind::Variable => {
                    let label = if kind == TokenKind::Variable {
                        requires_label.clone()
                    } else {
                        None
                    };
                    match text.rsplit_once("::") {
                        Some((m, n)) => (Some(m.to_string()), label, n),
                        None => (Some(module.clone()), label, text),
                    }
                }
                // The label is the text before the `#` just in front
                TokenKind::StopId => {
                    let target = code[..start.saturating_sub(1)]
                        .rsplit(char::is_whitespace)
                        .next()
                        .unwrap_or("");
                    let (m, l) = match target.rsplit_once("::") {
                        Some((m, l)) => (m.to_string(), l.to_string()),
                        None => (module.clone(), target.to_string()),
                    };
                    (Some(m), Some(l), text)
                }
                _ => (None, None, text),
            };
            let skip = chars(&text[..text.len() - shown.len()]);
            out.push(Token {
                line: no,
                col: chars(&code[..start]) + 1 + skip,
                len: chars(shown),
                kind,
                text: shown.to_string(),
                module,
                label,
            });
        };
        // The words of `code` from byte `from`, with their byte offsets
        let words = |from: usize, to: usize| -> Vec<(usize, &str)> {
            let mut v = Vec::new();
            let mut start = None;
            for (i, c) in code[..to].char_indices().skip_while(|(i, _)| *i < from) {
                match (c.is_whitespace() || c == ',', start) {
                    (true, Some(s)) => {
                        v.push((s, &code[s..i]));
                        start = None;
                    }
                    (false, None) => start = Some(i),
                    _ => {}
                }
            }
            if let Some(s) = start {
                v.push((s, &code[s..to]));
            }
            v
        };
        let all = words(0, code.len());
        let Some(&(first_at, first)) = all.first() else {
            return;
        };
        if first == "}" {
            return;
        }
        push(first_at, first, TokenKind::Keyword);
        let rest = &all[1..];
        match first {
            "contract" => {
                for (i, &(at, w)) in rest.iter().enumerate() {
                    let kind = match (i, w) {
                        (_, "{") => continue,
                        (0, _) => TokenKind::Contract,
                        (_, "for") => TokenKind::Keyword,
                        _ => TokenKind::Module,
                    };
                    push(at, w, kind);
                }
            }
            "label" => {
                if let Some(&(at, w)) = rest.first().filter(|(_, w)| *w != "{") {
                    push(at, w, TokenKind::Label);
                }
            }
            "uses" | "modifies" => {
                let kind = if first == "uses" {
                    TokenKind::Command
                } else {
                    TokenKind::Variable
                };
                for &(at, w) in rest {
                    if w != "-" {
                        push(at, w.trim_end_matches("::*"), kind);
                    }
                }
            }
            "input" => {
                if let Some(&(at, w)) = rest.first() {
                    push(at, w.split('=').next().unwrap_or(w), TokenKind::Command);
                }
                if let Some(&(at, w)) = rest.get(1).filter(|(_, w)| *w == "in") {
                    push(at, w, TokenKind::Keyword);
                }
            }
            "protocol" => {
                let mut after_returns = false;
                for &(at, w) in rest {
                    match w {
                        "before" | "at" | "most" | "never" | "after" | "eventually" | "leads"
                        | "to" => {
                            after_returns = false;
                            push(at, w, TokenKind::Keyword);
                        }
                        "returns" => {
                            after_returns = true;
                            push(at, w, TokenKind::Keyword);
                        }
                        _ if after_returns => {}
                        _ if is_path(w.trim_start_matches('@')) => push(at, w, TokenKind::Command),
                        _ => {}
                    }
                }
            }
            "reach" => {
                let end = code.find(" where ").unwrap_or(code.len());
                if let Some(&(at, w)) = words(first_at + first.len(), end).first() {
                    match w.split_once('#') {
                        Some((label, id)) => {
                            push(at, label, TokenKind::Label);
                            push(at + label.len() + 1, id, TokenKind::StopId);
                        }
                        None => push(at, w, TokenKind::Label),
                    }
                }
                if end < code.len() {
                    push(end + 1, "where", TokenKind::Keyword);
                    for (at, name) in expression_names(&code[end + 7..]) {
                        push(end + 7 + at, name, TokenKind::Variable);
                    }
                }
            }
            "invariant" | "ensures" | "requires" => {
                let from = first_at + first.len();
                for (at, name) in expression_names(&code[from..]) {
                    push(from + at, name, TokenKind::Variable);
                }
            }
            "terminates" | "can" => {
                for &(at, w) in rest {
                    if KEYWORDS.contains(&w) {
                        push(at, w, TokenKind::Keyword);
                    }
                }
            }
            _ => {}
        }
    });
    out
}

/// The names in an expression that can be variables, with their byte offsets: names and paths outside strings that
/// are not called, not after `.` and not keywords.
fn expression_names(expr: &str) -> Vec<(usize, &str)> {
    const NOT_NAMES: &[&str] = &[
        "true", "false", "old", "if", "else", "match", "let", "self", "as", "in", "fn", "return",
    ];
    let mut out = Vec::new();
    let mut chars = expr.char_indices().peekable();
    let (mut in_str, mut escaped) = (false, false);
    let mut prev = ' ';
    while let Some((i, c)) = chars.next() {
        if in_str {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_str = false,
                _ => {}
            }
            prev = c;
            continue;
        }
        if c == '"' {
            in_str = true;
            prev = c;
            continue;
        }
        if !is_ident(&c.to_string()) {
            prev = c;
            continue;
        }
        let mut end = i + c.len_utf8();
        while let Some(&(j, d)) = chars.peek() {
            let rest = &expr[j..];
            if is_ident(&format!("a{d}")) {
                end = j + d.len_utf8();
                chars.next();
            } else if rest.starts_with("::")
                && rest[2..]
                    .chars()
                    .next()
                    .is_some_and(|n| is_ident(&n.to_string()))
            {
                chars.next();
                chars.next();
                end = j + 2;
            } else {
                break;
            }
        }
        let name = &expr[i..end];
        let called = expr[end..].trim_start().starts_with('(');
        if prev != '.'
            && !prev.is_ascii_digit()
            && !called
            && !NOT_NAMES.contains(&name)
            && !name.starts_with(|c: char| c.is_ascii_digit())
        {
            out.push((i, name));
        }
        prev = name.chars().last().unwrap_or(' ');
    }
    out
}

/// What can be written at line `line`, column `col` (from 1, in characters; the cursor is before that character).
pub fn place_at(src: &str, line: u32, col: u32) -> Place {
    let mut found = None;
    let mut last_scope = (None, None);
    lines(src, |no, _, scope| {
        if no < line {
            last_scope = (scope.module.clone(), scope.label.clone());
        }
        if no == line {
            found = Some((scope.module.clone(), scope.label.clone()));
        }
    });
    let text = src
        .lines()
        .nth(line.saturating_sub(1) as usize)
        .unwrap_or("");
    let before: String = text.chars().take(col.saturating_sub(1) as usize).collect();
    // A line not yet written is in the scope of the line before it, after that line's own block change
    let (module, label) = match found {
        Some(s) => s,
        None => {
            let mut s = (None, None);
            lines(src, |no, code, scope| {
                if no < line {
                    let t = code.trim();
                    s = (scope.module.clone(), scope.label.clone());
                    if t == "}" {
                        if s.1.take().is_none() {
                            s.0 = None;
                        }
                    } else if let Some(rest) = header(t, "contract") {
                        s.0 = rest
                            .strip_suffix('{')
                            .and_then(|h| h.split_once(" for "))
                            .map(|(_, m)| m.trim().to_string());
                    } else if let Some(rest) = header(t, "label") {
                        s.1 = Some(rest.trim_end_matches('{').trim().to_string());
                    }
                }
            });
            s
        }
    };
    let words: Vec<&str> = before.split_whitespace().collect();
    let typing = !before.ends_with(char::is_whitespace);
    let done = if typing {
        words.len().saturating_sub(1)
    } else {
        words.len()
    };
    if done == 0 {
        return Place::LineStart {
            module,
            in_label: label.is_some(),
        };
    }
    let module_name = module.clone().unwrap_or_default();
    let last = words.get(done - 1).copied().unwrap_or("");
    match words[0] {
        "contract" if last == "for" => Place::Module,
        "label" if done == 1 => Place::Label {
            module: module_name,
        },
        "reach" => {
            if words[1..done].contains(&"where") {
                return Place::Expression {
                    module: module_name,
                    label: None,
                };
            }
            match words
                .get(1)
                .filter(|_| done == 1 && typing)
                .and_then(|w| w.split_once('#'))
            {
                Some((l, _)) => {
                    let (m, l) = match l.rsplit_once("::") {
                        Some((m, l)) => (m.to_string(), l.to_string()),
                        None => (module_name, l.to_string()),
                    };
                    Place::StopId {
                        module: m,
                        label: l,
                    }
                }
                None if done == 1 => Place::Label {
                    module: module_name,
                },
                None => Place::Nothing,
            }
        }
        "uses" => Place::Command { stop_only: false },
        "protocol" if last != "returns" && !matches!(last, "at" | "most") => {
            Place::Command { stop_only: true }
        }
        "input" if done == 1 => Place::Command { stop_only: true },
        "modifies" => Place::Variable {
            module: module_name,
        },
        "invariant" | "ensures" => Place::Expression {
            module: module_name,
            label: None,
        },
        "requires" => Place::Expression {
            module: module_name,
            label,
        },
        _ => Place::Nothing,
    }
}

/// The contracts of a contract file and their `label` blocks.
pub fn outline(src: &str) -> Vec<Outline> {
    let mut out: Vec<Outline> = Vec::new();
    for t in tokens(src) {
        match t.kind {
            TokenKind::Contract => out.push(Outline {
                name: t.text,
                line: t.line,
                col: t.col,
                end_line: t.line,
                children: Vec::new(),
            }),
            TokenKind::Label if t.line_is_block(src) => {
                if let Some(c) = out.last_mut() {
                    c.children.push(Outline {
                        name: t.text,
                        line: t.line,
                        col: t.col,
                        end_line: t.line,
                        children: Vec::new(),
                    });
                }
            }
            _ => {}
        }
    }
    // The ends of the blocks: the line of the matching `}`
    let mut stack: Vec<u32> = Vec::new();
    let mut ends: Vec<(u32, u32)> = Vec::new();
    lines(src, |no, code, _| {
        let t = code.trim();
        if t.ends_with('{') {
            stack.push(no);
        } else if t == "}"
            && let Some(start) = stack.pop()
        {
            ends.push((start, no));
        }
    });
    for c in &mut out {
        for (s, e) in &ends {
            if *s == c.line {
                c.end_line = *e;
            }
            for l in &mut c.children {
                if *s == l.line {
                    l.end_line = *e;
                }
            }
        }
    }
    out
}

impl Token {
    /// Whether the token's line opens a `label` block.
    fn line_is_block(&self, src: &str) -> bool {
        src.lines()
            .nth(self.line as usize - 1)
            .is_some_and(|l| header(strip_comment(l).trim(), "label").is_some())
    }
}

/// One line of a rule in a contract file ([`rules`]).
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleLine {
    /// The name of the contract it is in.
    pub contract: String,
    /// The module of the contract.
    pub module: String,
    /// The `label` block it is in.
    pub label: Option<String>,
    /// The first word (`invariant`, `uses`, `reach`, `terminates`, `can`, …).
    pub kind: String,
    /// The line (from 1).
    pub line: u32,
    /// The line without its first word, its comment and the spaces around.
    pub text: String,
    /// The names on the line ([`tokens`] other than keywords), in order.
    pub names: Vec<Token>,
}

/// The lines of the rules of a contract file (the lines in a contract other than `label` headers and `}`), in order.
pub fn rules(src: &str) -> Vec<RuleLine> {
    let all = tokens(src);
    let mut out = Vec::new();
    let mut contract = String::new();
    lines(src, |no, code, scope| {
        let t = code.trim();
        if let Some(rest) = header(t, "contract") {
            contract = rest.split_whitespace().next().unwrap_or("").to_string();
            return;
        }
        let Some(module) = scope.module.clone() else {
            return;
        };
        if t == "}" || header(t, "label").is_some() {
            return;
        }
        let (kind, text) = t.split_once(char::is_whitespace).unwrap_or((t, ""));
        out.push(RuleLine {
            contract: contract.clone(),
            module,
            label: scope.label.clone(),
            kind: kind.to_string(),
            line: no,
            text: text.trim().to_string(),
            names: all
                .iter()
                .filter(|k| k.line == no && k.kind != TokenKind::Keyword)
                .cloned()
                .collect(),
        });
    });
    out
}

/// Whether `name` can be written as a contract's or label's name.
pub fn is_name(name: &str) -> bool {
    is_ident(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "contract shop for game::shop {\n    invariant gold >= 0\n    uses @shop::buy, json::*\n    modifies gold, other::debt\n    protocol @shop::approve returns true before shop::pay\n    reach pay#done where gold > 0\n    input shop::ask in 1..=3\n    label pay {\n        requires price > 0\n    }\n}\n";

    // @spec: contract-api.token-names
    #[test]
    fn names_are_found_with_their_modules() {
        let names: Vec<(TokenKind, String, Option<String>, u32, u32)> = tokens(SRC)
            .into_iter()
            .filter(|t| t.kind != TokenKind::Keyword)
            .map(|t| (t.kind, t.text, t.module, t.line, t.col))
            .collect();
        let m = Some("game::shop".to_string());
        assert_eq!(
            names,
            [
                (TokenKind::Contract, "shop".into(), None, 1, 10),
                (TokenKind::Module, "game::shop".into(), None, 1, 19),
                (TokenKind::Variable, "gold".into(), m.clone(), 2, 15),
                (TokenKind::Command, "shop::buy".into(), None, 3, 11),
                (TokenKind::Command, "json".into(), None, 3, 22),
                (TokenKind::Variable, "gold".into(), m.clone(), 4, 14),
                (
                    TokenKind::Variable,
                    "debt".into(),
                    Some("other".into()),
                    4,
                    27
                ),
                (TokenKind::Command, "shop::approve".into(), None, 5, 15),
                (TokenKind::Command, "shop::pay".into(), None, 5, 49),
                (TokenKind::Label, "pay".into(), m.clone(), 6, 11),
                (TokenKind::StopId, "done".into(), m.clone(), 6, 15),
                (TokenKind::Variable, "gold".into(), m.clone(), 6, 26),
                (TokenKind::Command, "shop::ask".into(), None, 7, 11),
                (TokenKind::Label, "pay".into(), m.clone(), 8, 11),
                (TokenKind::Variable, "price".into(), m, 9, 18),
            ]
        );
    }

    #[test]
    fn rules_are_the_lines_with_their_names() {
        let found = rules(SRC);
        let kinds: Vec<(&str, u32, Option<&str>)> = found
            .iter()
            .map(|r| (r.kind.as_str(), r.line, r.label.as_deref()))
            .collect();
        assert_eq!(
            kinds,
            [
                ("invariant", 2, None),
                ("uses", 3, None),
                ("modifies", 4, None),
                ("protocol", 5, None),
                ("reach", 6, None),
                ("input", 7, None),
                ("requires", 9, Some("pay")),
            ]
        );
        assert_eq!(found[0].contract, "shop");
        assert_eq!(found[0].module, "game::shop");
        assert_eq!(found[0].text, "gold >= 0");
        let reach: Vec<&str> = found[4].names.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(reach, ["pay", "done", "gold"]);
    }

    // @spec: contract-api.place-at
    #[test]
    fn places_follow_the_words_of_the_line() {
        let m = || "game::shop".to_string();
        assert_eq!(place_at(SRC, 1, 23), Place::Module);
        assert_eq!(
            place_at(SRC, 2, 7),
            Place::LineStart {
                module: Some(m()),
                in_label: false
            }
        );
        assert_eq!(
            place_at(SRC, 2, 15),
            Place::Expression {
                module: m(),
                label: None
            }
        );
        assert_eq!(place_at(SRC, 3, 12), Place::Command { stop_only: false });
        assert_eq!(place_at(SRC, 4, 16), Place::Variable { module: m() });
        assert_eq!(
            place_at(SRC, 6, 16),
            Place::StopId {
                module: m(),
                label: "pay".into()
            }
        );
        assert_eq!(
            place_at(SRC, 6, 30),
            Place::Expression {
                module: m(),
                label: None
            }
        );
        assert_eq!(
            place_at(SRC, 9, 20),
            Place::Expression {
                module: m(),
                label: Some("pay".into())
            }
        );
        assert_eq!(
            place_at(SRC, 9, 9),
            Place::LineStart {
                module: Some(m()),
                in_label: true
            }
        );
    }

    #[test]
    fn the_outline_has_contracts_and_labels() {
        let o = outline(SRC);
        assert_eq!(o.len(), 1);
        assert_eq!(
            (o[0].name.as_str(), o[0].line, o[0].end_line),
            ("shop", 1, 11)
        );
        assert_eq!(
            (o[0].children[0].name.as_str(), o[0].children[0].end_line),
            ("pay", 10)
        );
    }
}
