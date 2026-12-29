//! Completion inside string literals: the values a parameter allows, and the keys a `map` parameter allows for the value
//! of another argument (`spec/host/02-registry.md` 2.4).

use crate::CommandDecl;

use super::calls::{At, scan_calls};
use super::completion::item;
use super::*;

/// Where in the argument being written the cursor's string literal is.
struct InArg {
    /// The name written before `:` (a named argument).
    named: Option<String>,
    /// Whether the string is a key of a `map` literal.
    key: bool,
    /// The keys already written in that `map`.
    written_keys: Vec<String>,
}

/// A string literal that is an argument with allowed values or a key of a `map` argument with allowed keys.
struct LiteralAt {
    command: String,
    key: bool,
    /// What may be written there, with descriptions (for a key, those of the value of the deciding argument).
    allowed: crate::AllowedValues,
    /// The keys already written in the same `map`.
    written_keys: Vec<String>,
    /// The character index of the opening `"` in its line.
    quote: usize,
}

impl Workspace {
    /// Candidates when the cursor is inside a string literal that is an argument with allowed values or a key of a `map`
    /// argument with allowed keys. `None` elsewhere (other completion applies).
    pub(super) fn literal_candidates(
        &self,
        source: &str,
        line: u32,
        col: u32,
    ) -> Option<Vec<CompletionItem>> {
        let at = self.literal_at(source, line, col)?;
        let range = Range::new(Pos::new(line, at.quote as u32 + 2), Pos::new(line, col));
        let kind = if at.key {
            CompletionKind::Key
        } else {
            CompletionKind::Value
        };
        Some(
            at.allowed
                .iter()
                .filter(|(v, _)| !at.key || !at.written_keys.contains(v))
                .map(|(label, doc)| CompletionItem {
                    documentation: doc.clone(),
                    replace: Some(range),
                    ..item(label.clone(), kind, Some(at.command.clone()))
                })
                .collect(),
        )
    }

    /// The description of the allowed value or key whose string literal the position is inside (the value or key, the
    /// command and the registry's description).
    pub(super) fn describe_literal(&self, source: &str, line: u32, col: u32) -> Option<String> {
        let at = self.literal_at(source, line, col)?;
        let chars: Vec<char> = self
            .snapshot
            .as_ref()?
            .file_of(source)?
            .line(line)
            .chars()
            .collect();
        let mut value = String::new();
        let mut i = at.quote + 1;
        while i < chars.len() && chars[i] != '"' {
            if chars[i] == '\\' {
                return None;
            }
            value.push(chars[i]);
            i += 1;
        }
        let doc = at.allowed.get(&value)?;
        let what = if at.key { "key" } else { "value" };
        let mut text = format!("```\n{value}\n```\n{what} of `{}`", at.command);
        if let Some(d) = doc {
            text.push_str("\n\n---\n\n");
            text.push_str(d);
        }
        Some(text)
    }

    /// What the string literal at the position is (the cursor must be inside it).
    fn literal_at(&self, source: &str, line: u32, col: u32) -> Option<LiteralAt> {
        let file = self.snapshot.as_ref()?.file_of(source)?;
        let mut lines: Vec<Vec<char>> =
            (1..=line).map(|l| file.line(l).chars().collect()).collect();
        lines.last_mut()?.truncate(col as usize - 1);
        let quote = open_quote(lines.last()?)?;
        if let Some(at) = self.field_literal_at(&lines, quote) {
            return Some(at);
        }
        let find = |callee: &str| self.command_decl(callee);
        let (calls, open) = scan_calls(&lines, &|c: &str| find(c).is_some());
        let call = open.last().map(|&i| &calls[i])?;
        let c = find(&call.callee)?;
        let &(start, _) = call.args.last()?;
        let end = (lines.len() - 1, lines.last()?.len());
        let arg = arg_state(&slice(&lines, start, end));
        let index = match &arg.named {
            Some(n) => c
                .params
                .iter()
                .position(|p| p.as_deref() == Some(n.as_str()))?,
            None => call.args.len() - 1,
        };
        let allowed = if arg.key {
            let marked = c.allowed_keys.get(index)?.as_ref()?;
            let value = argument_value(&c, &lines, &call.args, marked.by)?;
            marked.keys.get(&value).cloned().unwrap_or_default()
        } else {
            c.allowed.get(index)?.clone()?
        };
        Some(LiteralAt {
            command: c.name,
            key: arg.key,
            allowed,
            written_keys: arg.written_keys,
            quote,
        })
    }

    /// A string literal written as the value of a field with allowed values in a struct literal (`store::Table { name: "` …).
    /// `quote` is the index of its `"` in the last line.
    fn field_literal_at(&self, lines: &[Vec<char>], quote: usize) -> Option<LiteralAt> {
        let mut text: Vec<char> = Vec::new();
        for (i, l) in lines.iter().enumerate() {
            if i + 1 == lines.len() {
                text.extend_from_slice(&l[..quote]);
            } else {
                text.extend_from_slice(l);
                text.push('\n');
            }
        }
        let skip_ws = |i: &mut usize| {
            while *i > 0 && text[*i - 1].is_whitespace() {
                *i -= 1;
            }
        };
        let mut i = text.len();
        skip_ws(&mut i);
        if i < 2 || text[i - 1] != ':' || text[i - 2] == ':' {
            return None;
        }
        i -= 1;
        skip_ws(&mut i);
        let end = i;
        while i > 0 && crate::syntax::keywords::is_name_char(text[i - 1]) {
            i -= 1;
        }
        let field: String = text[i..end].iter().collect();
        // The `{` that opens the literal
        let mut depth = 0usize;
        loop {
            if i == 0 {
                return None;
            }
            i -= 1;
            match text[i] {
                '}' | ')' | ']' => depth += 1,
                '(' | '[' if depth == 0 => return None,
                '{' if depth == 0 => break,
                '{' | '(' | '[' => depth -= 1,
                _ => {}
            }
        }
        skip_ws(&mut i);
        let end = i;
        while i > 0 && (crate::syntax::keywords::is_name_char(text[i - 1]) || text[i - 1] == ':') {
            i -= 1;
        }
        let path: String = text[i..end].iter().collect();
        if path.is_empty() || field.is_empty() {
            return None;
        }
        let suffix = format!("::{path}");
        let ty = self
            .registry
            .types()
            .iter()
            .find(|t| *t.name == *path || t.name.ends_with(&suffix))?;
        let allowed = self.registry.allowed_field(&ty.name, &field)?.clone();
        Some(LiteralAt {
            command: ty.name.to_string(),
            key: false,
            allowed,
            written_keys: Vec::new(),
            quote,
        })
    }

    /// The declaration of the command called as `callee` (`@` and old names allowed).
    fn command_decl(&self, callee: &str) -> Option<CommandDecl> {
        let plain = callee.strip_prefix('@').unwrap_or(callee);
        self.registry
            .commands()
            .into_iter()
            .find(|c| c.name == plain || c.aliases.iter().any(|a| a == plain))
    }
}

/// The index of the `"` that opens the string literal the end of `chars` is inside, if any.
fn open_quote(chars: &[char]) -> Option<usize> {
    let mut open = None;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' if open.is_some() => i += 1,
            '"' => open = if open.is_some() { None } else { Some(i) },
            '$' if open.is_some() && chars.get(i + 1) == Some(&'{') => {
                // Inside `${…}` the usual completion applies
                if !chars[i..].contains(&'}') {
                    return None;
                }
            }
            '/' if open.is_none() && chars.get(i + 1) == Some(&'/') => return None,
            _ => {}
        }
        i += 1;
    }
    open
}

/// The characters from `start` to `end` (lines joined with `\n`).
fn slice(lines: &[Vec<char>], start: At, end: At) -> Vec<char> {
    let mut out = Vec::new();
    for (l, chars) in lines.iter().enumerate().take(end.0 + 1).skip(start.0) {
        let from = if l == start.0 { start.1 } else { 0 };
        let to = if l == end.0 { end.1 } else { chars.len() };
        if from < to {
            out.extend_from_slice(&chars[from..to]);
        }
        if l < end.0 {
            out.push('\n');
        }
    }
    out
}

/// Reads the argument being written, up to the cursor (which is inside a string literal).
fn arg_state(chars: &[char]) -> InArg {
    let text: String = chars.iter().collect();
    let named = named_prefix(&text).map(|(n, _)| n.to_string());
    let skip = named_prefix(&text).map_or(0, |(_, rest)| text.len() - rest.len());
    let body: Vec<char> = text[skip..].chars().collect();
    let mut depth = 0usize;
    let mut colon = false;
    let mut written = Vec::new();
    let mut i = 0;
    let mut key = false;
    while i < body.len() {
        match body[i] {
            '"' => {
                let mut s = String::new();
                i += 1;
                while i < body.len() && body[i] != '"' {
                    if body[i] == '\\' {
                        i += 1;
                    }
                    if let Some(&c) = body.get(i) {
                        s.push(c);
                    }
                    i += 1;
                }
                if i >= body.len() {
                    key = depth == 1 && !colon;
                } else if depth == 1 && !colon {
                    written.push(s);
                }
            }
            '{' | '(' | '[' => {
                depth += 1;
                if depth == 1 {
                    colon = false;
                }
            }
            '}' | ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 1 => colon = false,
            ':' if depth == 1
                && body.get(i + 1) != Some(&':')
                && (i == 0 || body[i - 1] != ':') =>
            {
                colon = true;
            }
            _ => {}
        }
        i += 1;
    }
    InArg {
        named,
        key,
        written_keys: written,
    }
}

/// `name: rest` of a named argument (not `name::`).
fn named_prefix(text: &str) -> Option<(&str, &str)> {
    let end = text.find(|c: char| !is_name_char(c))?;
    let name = &text[..end];
    let rest = text[end..].trim_start();
    if name.is_empty() || !rest.starts_with(':') || rest.starts_with("::") {
        return None;
    }
    Some((name, rest[1..].trim_start()))
}

/// The value of the string literal written for parameter `index` of `c`, positionally or by name.
fn argument_value(
    c: &CommandDecl,
    lines: &[Vec<char>],
    args: &[(At, At)],
    index: usize,
) -> Option<String> {
    let name = c.params.get(index).cloned().flatten();
    let mut positional = 0;
    for &(start, end) in args {
        let text: String = slice(lines, start, end).into_iter().collect();
        let value = match named_prefix(&text) {
            Some((n, rest)) if Some(n) == name.as_deref() => rest.to_string(),
            Some(_) => continue,
            None => {
                positional += 1;
                if positional - 1 != index {
                    continue;
                }
                text
            }
        };
        let v = value.trim();
        return v
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .filter(|v| !v.contains(['"', '\\', '$']))
            .map(str::to_string);
    }
    None
}
