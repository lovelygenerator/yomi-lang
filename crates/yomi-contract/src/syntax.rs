//! Reading contract files.

use crate::{
    Condition, Contract, ContractError, ErrorKind, Input, InputValues, Invariant, LabelRules, Name,
    Protocol, ProtocolKind, Reach, Terminates,
};

/// Reads the contracts of a contract file (`名前.contract.yomi`). All errors are returned, in line order.
pub fn parse(src: &str) -> Result<Vec<Contract>, Vec<ContractError>> {
    let mut p = Parser {
        lines: src.lines().enumerate(),
        errors: Vec::new(),
    };
    let mut out = Vec::new();
    while let Some((line, text, col)) = p.next_line() {
        match header(text, "contract") {
            Some(rest) => {
                if let Some(c) = p.contract(rest, line, col) {
                    out.push(c);
                }
            }
            None => p.error(line, col, ErrorKind::Expected("contract")),
        }
    }
    if p.errors.is_empty() {
        Ok(out)
    } else {
        Err(p.errors)
    }
}

struct Parser<'s, I: Iterator<Item = (usize, &'s str)>> {
    lines: I,
    errors: Vec<ContractError>,
}

impl<'s, I: Iterator<Item = (usize, &'s str)>> Parser<'s, I> {
    /// The next line that is not blank or a comment: its number (from 1), its text without the comment and the spaces
    /// around, and the column of its first character (from 1).
    fn next_line(&mut self) -> Option<(u32, &'s str, u32)> {
        for (i, raw) in self.lines.by_ref() {
            let text = strip_comment(raw);
            let trimmed = text.trim();
            if trimmed.is_empty() {
                continue;
            }
            let col = raw[..raw.len() - raw.trim_start().len()].chars().count() as u32 + 1;
            return Some((i as u32 + 1, trimmed, col));
        }
        None
    }

    fn error(&mut self, line: u32, col: u32, kind: ErrorKind) {
        self.errors.push(ContractError { line, col, kind });
    }

    /// `<name> for <module> {` and the body up to its `}`.
    fn contract(&mut self, rest: &str, line: u32, col: u32) -> Option<Contract> {
        let head = rest.strip_suffix('{').map(str::trim);
        let parsed = head.and_then(|h| {
            let (name, module) = h.split_once(" for ")?;
            let (name, module) = (name.trim(), module.trim());
            (is_ident(name) && is_path(module)).then(|| (name.to_string(), module.to_string()))
        });
        let Some((name, module)) = parsed else {
            self.error(
                line,
                col,
                ErrorKind::Expected("contract <name> for <module> {"),
            );
            self.skip_block();
            return None;
        };
        let mut c = Contract {
            name,
            module,
            line,
            invariants: Vec::new(),
            protocols: Vec::new(),
            ensures: Vec::new(),
            reaches: Vec::new(),
            terminates: None,
            can_always_end: None,
            uses: None,
            modifies: None,
            labels: Vec::new(),
            inputs: Vec::new(),
            events: Vec::new(),
        };
        loop {
            let Some((l, text, col)) = self.next_line() else {
                self.error(line, col, ErrorKind::Unclosed);
                break;
            };
            if text == "}" {
                break;
            }
            if let Some(expr) = header(text, "invariant") {
                if expr.is_empty() {
                    self.error(l, col, ErrorKind::Expected("invariant <expression>"));
                } else {
                    c.invariants.push(Invariant {
                        expr: expr.to_string(),
                        line: l,
                    });
                }
            } else if let Some(expr) = header(text, "ensures") {
                if expr.is_empty() {
                    self.error(l, col, ErrorKind::Expected("ensures <expression>"));
                } else {
                    c.ensures.push(Condition {
                        expr: expr.to_string(),
                        line: l,
                    });
                }
            } else if let Some(rest) = header(text, "reach") {
                match reach(rest, l) {
                    Some(r) => c.reaches.push(r),
                    None => self.error(
                        l,
                        col,
                        ErrorKind::Expected(
                            "reach <label> | reach <label>#<id> [where <expression>]",
                        ),
                    ),
                }
            } else if let Some(rest) = header(text, "terminates") {
                let n = header(rest, "within").and_then(|n| n.parse::<u32>().ok());
                match n {
                    Some(_) if c.terminates.is_some() => {
                        self.error(l, col, ErrorKind::Duplicate("terminates within"));
                    }
                    Some(answers) => c.terminates = Some(Terminates { answers, line: l }),
                    None => self.error(l, col, ErrorKind::Expected("terminates within <count>")),
                }
            } else if text.split_whitespace().eq(["can", "always", "end"]) {
                if c.can_always_end.is_some() {
                    self.error(l, col, ErrorKind::Duplicate("can always end"));
                } else {
                    c.can_always_end = Some(l);
                }
            } else if let Some(rest) = header(text, "protocol") {
                match protocol(rest) {
                    Some(kind) => c.protocols.push(Protocol { kind, line: l }),
                    None => self.error(
                        l,
                        col,
                        ErrorKind::Expected(
                            "protocol <command> [returns <JSON>] before <command> | protocol <command> [returns <JSON>] at most <count> | protocol <command> never after <command> [returns <JSON>] | protocol <command> [returns <JSON>] eventually | protocol <command> leads to <command> [returns <JSON>]",
                        ),
                    ),
                }
            } else if let Some(list) = header(text, "uses") {
                let names = self.names(list, l, col, true);
                c.uses.get_or_insert_with(Vec::new).extend(names);
            } else if let Some(list) = header(text, "modifies") {
                let names = self.names(list, l, col, false);
                c.modifies.get_or_insert_with(Vec::new).extend(names);
            } else if let Some(rest) = header(text, "label") {
                if let Some(rules) = self.label(rest, l, col) {
                    c.labels.push(rules);
                }
            } else if let Some(rest) = header(text, "input") {
                match input(rest, l) {
                    Some(i) => c.inputs.push(i),
                    None => self.error(
                        l,
                        col,
                        ErrorKind::Expected(
                            "input <command> = <JSON> | input <command> in <int>..=<int>",
                        ),
                    ),
                }
            } else if let Some(rest) = header(text, "event") {
                let (n, d) = rest.split_once('=').unwrap_or((rest, ""));
                if n.trim().is_empty() {
                    self.error(l, col, ErrorKind::Expected("event <name> [= <data>]"));
                } else {
                    c.events.push((n.trim().to_string(), d.trim().to_string()));
                }
            } else {
                self.error(
                    l,
                    col,
                    ErrorKind::Expected(
                        "invariant | ensures | protocol | reach | terminates within | can always end | uses | modifies | label | input | event | }",
                    ),
                );
            }
        }
        Some(c)
    }

    /// `<label> {` and the `uses` and `modifies` lines up to its `}`.
    fn label(&mut self, rest: &str, line: u32, col: u32) -> Option<LabelRules> {
        let name = rest
            .strip_suffix('{')
            .map(str::trim)
            .filter(|n| is_ident(n));
        let Some(name) = name else {
            self.error(line, col, ErrorKind::Expected("label <name> {"));
            self.skip_block();
            return None;
        };
        let mut rules = LabelRules {
            label: name.to_string(),
            line,
            uses: None,
            modifies: None,
            requires: Vec::new(),
        };
        loop {
            let Some((l, text, c)) = self.next_line() else {
                self.error(line, col, ErrorKind::Unclosed);
                break;
            };
            if text == "}" {
                break;
            }
            if let Some(list) = header(text, "uses") {
                let names = self.names(list, l, c, true);
                rules.uses.get_or_insert_with(Vec::new).extend(names);
            } else if let Some(list) = header(text, "modifies") {
                let names = self.names(list, l, c, false);
                rules.modifies.get_or_insert_with(Vec::new).extend(names);
            } else if let Some(expr) = header(text, "requires") {
                if expr.is_empty() {
                    self.error(l, c, ErrorKind::Expected("requires <expression>"));
                } else {
                    rules.requires.push(Condition {
                        expr: expr.to_string(),
                        line: l,
                    });
                }
            } else {
                self.error(l, c, ErrorKind::Expected("uses | modifies | requires | }"));
            }
        }
        Some(rules)
    }

    /// A list of names separated by `,`. Command names may start with `@` and end with `::*`. An empty list is `-`.
    fn names(&mut self, list: &str, line: u32, col: u32, commands: bool) -> Vec<Name> {
        if list.trim() == "-" {
            return Vec::new();
        }
        let mut out = Vec::new();
        for item in list.split(',') {
            let item = item.trim();
            let item = if commands {
                item.strip_prefix('@').unwrap_or(item)
            } else {
                item
            };
            let ok = if commands {
                item.strip_suffix("::*")
                    .map_or_else(|| is_path(item), is_path)
            } else {
                is_path(item)
            };
            if ok {
                out.push(Name {
                    text: item.to_string(),
                    line,
                });
            } else {
                let what = if commands {
                    "a command name"
                } else {
                    "a variable name"
                };
                self.error(line, col, ErrorKind::Expected(what));
            }
        }
        out
    }

    /// Skips the lines up to the `}` that closes a block whose header was wrong.
    fn skip_block(&mut self) {
        let mut depth = 1;
        while let Some((_, text, _)) = self.next_line() {
            if text.ends_with('{') {
                depth += 1;
            } else if text == "}" {
                depth -= 1;
                if depth == 0 {
                    return;
                }
            }
        }
    }
}

/// Writes a contract in the order of the specification (`Contract::to_source`).
pub(crate) fn write(c: &Contract) -> String {
    fn names(out: &mut String, indent: &str, word: &str, list: &Option<Vec<Name>>) {
        if let Some(list) = list {
            let text = if list.is_empty() {
                "-".to_string()
            } else {
                list.iter()
                    .map(|n| n.text.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            out.push_str(&format!("{indent}{word} {text}\n"));
        }
    }
    let mut out = format!("contract {} for {} {{\n", c.name, c.module);
    for i in &c.invariants {
        out.push_str(&format!("    invariant {}\n", i.expr));
    }
    for e in &c.ensures {
        out.push_str(&format!("    ensures {}\n", e.expr));
    }
    for p in &c.protocols {
        out.push_str(&format!("    protocol {}\n", p.kind.text()));
    }
    for r in &c.reaches {
        out.push_str(&format!("    reach {}\n", r.text()));
    }
    if let Some(t) = &c.terminates {
        out.push_str(&format!("    terminates within {}\n", t.answers));
    }
    if c.can_always_end.is_some() {
        out.push_str("    can always end\n");
    }
    names(&mut out, "    ", "uses", &c.uses);
    names(&mut out, "    ", "modifies", &c.modifies);
    for l in &c.labels {
        out.push_str(&format!("    label {} {{\n", l.label));
        names(&mut out, "        ", "uses", &l.uses);
        names(&mut out, "        ", "modifies", &l.modifies);
        for r in &l.requires {
            out.push_str(&format!("        requires {}\n", r.expr));
        }
        out.push_str("    }\n");
    }
    for i in &c.inputs {
        match &i.values {
            InputValues::Json(json) => out.push_str(&format!("    input {} = {json}\n", i.command)),
            InputValues::IntRange(a, b) => {
                out.push_str(&format!("    input {} in {a}..={b}\n", i.command))
            }
        }
    }
    for (name, data) in &c.events {
        if data.is_empty() {
            out.push_str(&format!("    event {name}\n"));
        } else {
            out.push_str(&format!("    event {name} = {data}\n"));
        }
    }
    out.push_str("}\n");
    out
}

/// The forms of `protocol` (after `protocol`).
fn protocol(rest: &str) -> Option<ProtocolKind> {
    let command = |s: &str| {
        let s = s.trim();
        let s = s.strip_prefix('@').unwrap_or(s);
        is_path(s).then(|| s.to_string())
    };
    // `<command> [returns <JSON>]`
    let with_value = |s: &str| -> Option<(String, Option<String>)> {
        match s.split_once(" returns ") {
            Some((c, v)) => {
                let v = v.trim();
                (!v.is_empty()).then_some(())?;
                Some((command(c)?, Some(v.to_string())))
            }
            None => Some((command(s)?, None)),
        }
    };
    if let Some((a, b)) = rest.split_once(" never after ") {
        let (after, returns) = with_value(b)?;
        return Some(ProtocolKind::NeverAfter {
            command: command(a)?,
            after,
            returns,
        });
    }
    if let Some((a, b)) = rest.split_once(" leads to ") {
        let (command_name, returns) = with_value(b)?;
        return Some(ProtocolKind::LeadsTo {
            trigger: command(a)?,
            command: command_name,
            returns,
        });
    }
    if let Some((a, b)) = rest.split_once(" before ") {
        let (first, returns) = with_value(a)?;
        return Some(ProtocolKind::Before {
            first,
            returns,
            then: command(b)?,
        });
    }
    if let Some(a) = rest.strip_suffix(" eventually") {
        let (command, returns) = with_value(a)?;
        return Some(ProtocolKind::Eventually { command, returns });
    }
    let (a, n) = rest.split_once(" at most ")?;
    let (command, returns) = with_value(a)?;
    Some(ProtocolKind::AtMost {
        command,
        returns,
        times: n.trim().parse().ok()?,
    })
}

/// `<target> [where <expression>]` (after `reach`). The target is a label with modules or a stop point (`label#id`).
fn reach(rest: &str, line: u32) -> Option<Reach> {
    let (target, condition) = match rest.split_once(" where ") {
        Some((t, c)) => {
            let c = c.trim();
            if c.is_empty() {
                return None;
            }
            (t.trim(), Some(c.to_string()))
        }
        None => (rest.trim(), None),
    };
    let ok = match target.split_once('#') {
        Some((label, id)) => is_path(label) && is_ident(id),
        None => is_path(target),
    };
    ok.then(|| Reach {
        target: target.to_string(),
        condition,
        line,
    })
}

/// `input <command> = <JSON>` or `input <command> in <a>..=<b>` (after `input`).
fn input(rest: &str, line: u32) -> Option<Input> {
    if let Some((command, json)) = rest.split_once('=')
        && !command.contains(" in ")
    {
        let command = command.trim();
        let command = command.strip_prefix('@').unwrap_or(command);
        let json = json.trim();
        return (is_path(command) && !json.is_empty()).then(|| Input {
            command: command.to_string(),
            values: InputValues::Json(json.to_string()),
            line,
        });
    }
    let (command, range) = rest.split_once(" in ")?;
    let command = command.trim();
    let command = command.strip_prefix('@').unwrap_or(command);
    let (a, b) = range.trim().split_once("..=")?;
    let (a, b) = (a.trim().parse::<i64>().ok()?, b.trim().parse::<i64>().ok()?);
    (is_path(command) && a <= b).then(|| Input {
        command: command.to_string(),
        values: InputValues::IntRange(a, b),
        line,
    })
}

/// The rest of `text` after the keyword `word` and a space (or nothing). `None` if `text` does not start with the keyword.
pub(crate) fn header<'t>(text: &'t str, word: &str) -> Option<&'t str> {
    let rest = text.strip_prefix(word)?;
    if rest.is_empty() {
        return Some("");
    }
    rest.starts_with([' ', '\t']).then(|| rest.trim())
}

/// `text` without a `//` comment. A `//` inside a string literal (`"…"`) is not a comment.
pub(crate) fn strip_comment(text: &str) -> &str {
    let mut in_str = false;
    let mut escaped = false;
    let bytes = text.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if in_str {
            match b {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_str = false,
                _ => {}
            }
        } else if b == b'"' {
            in_str = true;
        } else if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            return &text[..i];
        }
    }
    text
}

pub(crate) fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c == '_' || unicode_start(c))
        && chars.all(|c| c == '_' || unicode_continue(c))
}

fn unicode_start(c: char) -> bool {
    c.is_alphabetic()
}

fn unicode_continue(c: char) -> bool {
    c.is_alphanumeric()
}

/// A name with modules (`a::b::c`).
pub(crate) fn is_path(s: &str) -> bool {
    !s.is_empty() && s.split("::").all(is_ident)
}
