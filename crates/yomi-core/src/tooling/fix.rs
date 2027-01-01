//! Planning `yomi fix`: the edits that rewrite what diagnostics point at into the new form (adding `mut` where a name that
//! is rewritten is declared, removing a `mut` that is never used, writing a variant in a pattern with its type, adding the
//! arms a `match` is missing, writing `@` on a stop command's call statement, removing the module's own name from a path,
//! adding the `use` of a module that is used without it, and, with `--migrate`, rewriting `str` methods whose unit
//! changed). Forms of other languages (`await h`, `var x = 1`, `Int`, `"{n}"`) are rewritten too.

use crate::prelude::*;

#[cfg(feature = "dev")]
use crate::base::ident::normalize_name;
#[cfg(feature = "dev")]
use crate::compile::{CompileOptions, Source, compile};
use crate::diag::{DiagArg, DiagCode, Diagnostic};
#[cfg(feature = "dev")]
use crate::host::registry::Registry;

/// One edit of a fix: in the module `module`, at `line` and `col` (1-based, in characters), removes `remove` characters and
/// inserts `insert`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixEdit {
    /// The module of the edited script.
    pub module: String,
    /// The line (1-based).
    pub line: u32,
    /// The column (1-based, in characters).
    pub col: u32,
    /// The number of characters removed.
    pub remove: u32,
    /// The text inserted.
    pub insert: String,
    /// The diagnostic the edit fixes.
    pub code: DiagCode,
}

#[cfg(feature = "dev")]
/// The diagnostic codes `yomi fix` rewrites.
pub const FIXABLE_CODES: &[DiagCode] = &[
    DiagCode::AssignToImmutable,
    DiagCode::UnusedMut,
    DiagCode::LegacySortValue,
    DiagCode::UnqualifiedVariantPattern,
    DiagCode::NonExhaustiveMatch,
    DiagCode::StopCallWithoutAt,
    DiagCode::OwnModulePath,
    DiagCode::ModuleNotImported,
    DiagCode::UnknownModule,
    DiagCode::StrUnitChanged,
    DiagCode::DeprecatedSyntax,
    DiagCode::PrivateItem,
    DiagCode::PrivateField,
    DiagCode::PrivateRemoved,
    DiagCode::PubNotAllowed,
    DiagCode::UnknownName,
    DiagCode::UnknownType,
    DiagCode::ForeignSyntax,
    DiagCode::PossibleMissingDollar,
    DiagCode::ImportHidesBuiltinType,
    DiagCode::TypeMismatch,
];

#[cfg(feature = "dev")]
/// Compiles the scripts and returns the edits that fix the fixable diagnostics, with all the diagnostics. Edits do not
/// overlap; one position is fixed once.
pub fn plan(
    sources: &[Source<'_>],
    registry: &Registry,
    options: &CompileOptions,
) -> (Vec<FixEdit>, Vec<Diagnostic>) {
    let (compiled, diags) = match compile(sources, registry, options) {
        Ok((_, warnings)) => (true, warnings),
        Err(diags) => (false, diags),
    };
    let texts: Vec<(String, &str)> = sources
        .iter()
        .map(|s| (normalize_name(&s.name), s.text))
        .collect();
    let mut edits: Vec<FixEdit> = Vec::new();
    for d in &diags {
        let Some(text) = texts.iter().find(|(m, _)| *m == d.module).map(|(_, t)| *t) else {
            continue;
        };
        // Widening `pub(super)` to `pub(crate)` is left to `--migrate`
        if d.code == DiagCode::DeprecatedSyntax && !options.migrate {
            continue;
        }
        let Some(edit) = edit_of(d, text) else {
            continue;
        };
        if texts
            .iter()
            .any(|(m, t)| *m == edit.module && already_made(&edit, t))
        {
            continue;
        }
        // `pub` goes into the module that declares what was used: only into a script being fixed, and only once
        if edit.module != d.module {
            let Some(target) = texts
                .iter()
                .find(|(m, _)| *m == edit.module)
                .map(|(_, t)| *t)
            else {
                continue;
            };
            if !pub_target_open(target, edit.line, edit.col) {
                continue;
            }
        }
        if !edits
            .iter()
            .any(|e| e.module == edit.module && e.line == edit.line && e.col == edit.col)
        {
            edits.push(edit);
        }
    }
    if compiled {
        edits.retain(|e| {
            e.code != DiagCode::PossibleMissingDollar || embeds(e, sources, registry, options)
        });
    }
    (edits, diags)
}

#[cfg(feature = "dev")]
/// Whether the text that the edit inserts is already right before its place: it did not mend the error, and would be added
/// again at every round.
fn already_made(edit: &FixEdit, text: &str) -> bool {
    let Some(rest) = line_from(text, edit.line, edit.col) else {
        return false;
    };
    let at = rest.as_ptr() as usize - text.as_ptr() as usize;
    edit.remove == 0 && !edit.insert.is_empty() && text[..at].ends_with(&edit.insert)
}

#[cfg(feature = "dev")]
/// Whether the scripts still compile with `$` added: `"{name.len}"` is warned of whatever follows the name, and
/// `"${name.len}"` is an error when `name` has no such field.
fn embeds(
    edit: &FixEdit,
    sources: &[Source<'_>],
    registry: &Registry,
    options: &CompileOptions,
) -> bool {
    let Some(at) = sources
        .iter()
        .position(|s| normalize_name(&s.name) == edit.module)
    else {
        return false;
    };
    let text = apply(sources[at].text, core::slice::from_ref(edit));
    let mut tried: Vec<Source<'_>> = sources.to_vec();
    tried[at].text = &text;
    compile(&tried, registry, options).is_ok()
}

/// Whether `pub` can be added at a declaration in another script (`private_item`, `private_field`): not when it already
/// has `pub` or `private`, nor when `pub(…)` was written on purpose.
pub(crate) fn pub_target_open(target: &str, line: u32, col: u32) -> bool {
    line_from(target, line, col).is_some_and(|l| {
        !(l.starts_with("pub ") || l.starts_with("pub(") || l.starts_with("private "))
    })
}

/// The edit that fixes one diagnostic, given the text of its script. `None` if it cannot be fixed this way.
pub fn edit_of(d: &Diagnostic, text: &str) -> Option<FixEdit> {
    match d.code {
        DiagCode::AssignToImmutable => {
            let (line, col) = (int_arg(d, "decl_line")?, int_arg(d, "decl_col")?);
            Some(FixEdit {
                module: d.module.clone(),
                line,
                col: borrow_col(text, line, col).unwrap_or(col),
                remove: 0,
                insert: "mut ".to_string(),
                code: d.code,
            })
        }
        DiagCode::PrivateItem | DiagCode::PrivateField => {
            let (line, col) = (int_arg(d, "decl_line")?, int_arg(d, "decl_col")?);
            let module = d.arg_str("decl_module")?.to_string();
            // `pub(…)` was written on purpose: it is left as it is
            if module == d.module
                && line_from(text, line, col).is_some_and(|l| l.starts_with("pub("))
            {
                return None;
            }
            Some(FixEdit {
                module,
                line,
                col,
                remove: 0,
                insert: "pub ".to_string(),
                code: d.code,
            })
        }
        // `self.x` outside a method, where `x` is declared in the module: `self::x`
        DiagCode::UnknownName => {
            if d.arg_str("name")? != "self" {
                return None;
            }
            let [first] = d.arg_list("suggestions")? else {
                return None;
            };
            let member = first.strip_prefix("self::")?;
            let rest = line_from(text, d.line, d.col)?.strip_prefix("self.")?;
            if !rest.starts_with(member) {
                return None;
            }
            Some(FixEdit {
                module: d.module.clone(),
                line: d.line,
                col: d.col + "self".len() as u32,
                remove: 1,
                insert: "::".to_string(),
                code: d.code,
            })
        }
        DiagCode::PrivateRemoved | DiagCode::PubNotAllowed => {
            let word = if d.code == DiagCode::PubNotAllowed {
                "pub"
            } else {
                "private"
            };
            let at = line_from(text, d.line, d.col)?;
            let remove = if word == "pub" {
                crate::syntax::parser::decl_read_vis(at)?.0
            } else {
                let after = at.strip_prefix(word)?;
                let spaces = after.len() - after.trim_start_matches([' ', '\t']).len();
                if spaces == 0 {
                    return None;
                }
                word.len() + spaces
            };
            Some(FixEdit {
                module: d.module.clone(),
                line: d.line,
                col: d.col,
                remove: at[..remove].chars().count() as u32,
                insert: String::new(),
                code: d.code,
            })
        }
        // `pub(super)` and `pub(in …)` become `pub(crate)`; `pub(self)` is the same as writing nothing
        DiagCode::DeprecatedSyntax => {
            let insert = match d.arg_str("what")? {
                "pub_super" | "pub_in" => "pub(crate) ",
                "pub_self" => "",
                _ => return None,
            };
            let at = line_from(text, d.line, d.col)?;
            let remove = crate::syntax::parser::decl_read_vis(at)?.0;
            Some(replace(d, &at[..remove], insert))
        }
        DiagCode::StopCallWithoutAt => {
            // The diagnostic is at the first character of the call; it must not already be `@`
            if line_from(text, d.line, d.col)?.starts_with('@') {
                return None;
            }
            Some(FixEdit {
                module: d.module.clone(),
                line: d.line,
                col: d.col,
                remove: 0,
                insert: "@".to_string(),
                code: d.code,
            })
        }
        DiagCode::OwnModulePath => {
            // `main::score` in `main` becomes `score`; with a glob `use` (which can make the name alone ambiguous), or
            // before a path that goes on (`story::ch1::f()`, where `ch1` may be a module under this one), `self::score`
            let name = d.arg_str("name")?;
            let head = format!("{name}::");
            let rest = line_from(text, d.line, d.col)?.strip_prefix(&head)?;
            let word = rest
                .find(|c: char| !crate::base::ident::is_ident_continue(c))
                .unwrap_or(rest.len());
            // A module's name is in lower case (`ch1`); `Mood::Happy` goes on from a type
            let goes_on = rest[word..].starts_with("::")
                && rest.chars().next().is_some_and(|c| c.is_lowercase());
            let insert = if goes_on || has_glob_use(text) {
                "self::"
            } else {
                ""
            };
            Some(FixEdit {
                module: d.module.clone(),
                line: d.line,
                col: d.col,
                remove: head.chars().count() as u32,
                insert: insert.to_string(),
                code: d.code,
            })
        }
        DiagCode::UnusedMut => {
            let after = line_from(text, d.line, d.col)?.strip_prefix("mut")?;
            let spaces = after.len() - after.trim_start_matches([' ', '\t']).len();
            Some(FixEdit {
                module: d.module.clone(),
                line: d.line,
                col: d.col,
                remove: 3 + spaces as u32,
                insert: String::new(),
                code: d.code,
            })
        }
        DiagCode::UnqualifiedVariantPattern => {
            let name = d.arg_str("name")?;
            let ty = d.arg_str("type")?;
            let rest = line_from(text, d.line, d.col)?.strip_prefix(name)?;
            if rest.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                return None;
            }
            Some(FixEdit {
                module: d.module.clone(),
                line: d.line,
                col: d.col,
                remove: 0,
                insert: format!("{ty}::"),
                code: d.code,
            })
        }
        DiagCode::LegacySortValue => {
            let method = d.arg_str("method")?;
            let new = d.arg_str("new")?;
            if !line_from(text, d.line, d.col)?.starts_with(method) {
                return None;
            }
            if let Some((col, remove)) = self_assignment(text, d.line, d.col) {
                // `xs = xs.sort()` becomes `xs.sort()`
                return Some(FixEdit {
                    module: d.module.clone(),
                    line: d.line,
                    col,
                    remove,
                    insert: String::new(),
                    code: d.code,
                });
            }
            if method == new {
                return None;
            }
            Some(FixEdit {
                module: d.module.clone(),
                line: d.line,
                col: d.col,
                remove: method.chars().count() as u32,
                insert: new.to_string(),
                code: d.code,
            })
        }
        DiagCode::NonExhaustiveMatch => missing_arms_edit(d, text),
        // `Int` becomes `int`
        DiagCode::UnknownType => {
            let (name, new) = (d.arg_str("name")?, d.arg_str("new")?);
            let rest = line_from(text, d.line, d.col)?.strip_prefix(name)?;
            if rest.starts_with(crate::base::ident::is_ident_continue) {
                return None;
            }
            Some(replace(d, name, new))
        }
        DiagCode::ForeignSyntax => {
            let (what, new) = (d.arg_str("what")?, d.arg_str("new")?);
            if what == "await" {
                return await_edit(d, text, new);
            }
            let at = line_from(text, d.line, d.col)?;
            if what.ends_with("_type") {
                // `Int?` becomes `Option<int>`
                let union = what == "union_type";
                let (found, len) = crate::syntax::parser::foreign::type_form(at, union)?;
                return (found.0 == what && found.1.as_deref() == Some(new))
                    .then(|| replace(d, &at[..len], new));
            }
            at.strip_prefix(what)?;
            // An indented `var` read as a declaration is in a body whose first line could not be read
            if new == "save var" && d.col > 1 {
                return None;
            }
            Some(replace(d, what, new))
        }
        DiagCode::PossibleMissingDollar => {
            if !line_from(text, d.line, d.col)?.starts_with('{') {
                return None;
            }
            Some(replace(d, "", "$"))
        }
        // A pattern for what `join` gives: `Some(v)` becomes `Ok(v)`, and `None` becomes `Err(_)`
        DiagCode::TypeMismatch => {
            let joined = d.arg_str("expected")?.strip_prefix("Result<")?;
            let error = joined.strip_suffix('>')?.rsplit(", ").next()?;
            if error != crate::value::JOIN_ERROR_TYPE || d.arg_str("found")? != "Option<_>" {
                return None;
            }
            let at = line_from(text, d.line, d.col)?;
            if at.starts_with("Some(") {
                return Some(replace(d, "Some", "Ok"));
            }
            // A value `None` has no such form
            let rest = at.strip_prefix("None")?.trim_start();
            ["=>", "= ", "|", "if "]
                .iter()
                .any(|s| rest.starts_with(s))
                .then(|| replace(d, "None", "Err(_)"))
        }
        // `use std::collections::HashMap`: the type is built in, so the line goes
        DiagCode::ImportHidesBuiltinType => {
            let path = d.arg_str("path")?;
            if !crate::syntax::keywords::is_std_type_path(path) {
                return None;
            }
            let line = line_from(text, d.line, 1)?;
            let code = line.trim_end().trim_end_matches(';').trim_end();
            if code.strip_prefix("use ")?.trim_start() != path {
                return None;
            }
            Some(FixEdit {
                module: d.module.clone(),
                line: d.line,
                col: 1,
                remove: line.chars().count() as u32 + 1,
                insert: String::new(),
                code: d.code,
            })
        }
        // A module that moved to another package: the only suggestion with the same last name
        DiagCode::UnknownModule => {
            let name = d.arg_str("name")?;
            let (_, last) = name.rsplit_once("::")?;
            let mut same = d
                .arg_list("suggestions")?
                .iter()
                .filter(|s| s.rsplit("::").next() == Some(last));
            let (new, None) = (same.next()?, same.next()) else {
                return None;
            };
            let rest = line_from(text, d.line, d.col)?.strip_prefix(name)?;
            if rest.starts_with(|c: char| c == ':' || c == '_' || c.is_alphanumeric()) {
                return None;
            }
            Some(replace(d, name, new))
        }
        DiagCode::ModuleNotImported if d.arg_str("via").is_none() => {
            let path = d.arg_str("path")?;
            // A `use` that already brings the name in is wrong itself (`unknown_module`)
            if uses_name(text, path.rsplit("::").next()?) {
                return None;
            }
            let (line, insert) = use_line(text, path)?;
            Some(FixEdit {
                module: d.module.clone(),
                line,
                col: 1,
                remove: 0,
                insert,
                code: d.code,
            })
        }
        DiagCode::StrUnitChanged => str_unit_edit(d, text),
        // The command name `str_unit_edit` writes where the script uses `text` for something else
        DiagCode::UnknownFunction
            if let Some(method) = d
                .arg_str("name")
                .and_then(|n| n.strip_prefix(TEXT_ALIAS_PREFIX))
                && matches!(method, "find" | "rfind") =>
        {
            let path = format!("std::text::{method} as {TEXT_ALIAS_PREFIX}{method}");
            let (line, insert) = use_line(text, &path)?;
            Some(FixEdit {
                module: d.module.clone(),
                line,
                col: 1,
                remove: 0,
                insert,
                code: d.code,
            })
        }
        _ => None,
    }
}

/// Where `mut` goes for a name at `line` and `col` that stands for something written with `&` (`h: &Hero`,
/// `for x in &xs`): after the `&`. `mut` before the name would only rewrite a copy, and the caller (or `xs`) would keep
/// the old value.
fn borrow_col(text: &str, line: u32, col: u32) -> Option<u32> {
    let row = line_from(text, line, 1)?;
    let at = byte_of(row, 1, col)?;
    let name = &row[at..];
    let end = name
        .find(|c: char| !crate::base::ident::is_ident_continue(c) && c != '#')
        .unwrap_or(name.len());
    let after = name[end..].trim_start();
    let place = match after.strip_prefix(':') {
        Some(ty) => ty,
        None => {
            // The pattern of a `for`
            let head = &row[..at];
            let open = head.rfind('{').map_or(0, |i| i + 1);
            head[open..].split_whitespace().find(|w| *w == "for")?;
            name.split_once(" in ")?.1
        }
    };
    let borrowed = place.trim_start().strip_prefix('&')?;
    if borrowed.starts_with("mut ") {
        return None;
    }
    let byte = row.len() - borrowed.len();
    Some(row[..byte].chars().count() as u32 + 1)
}

/// `await x` or `x.await` with the word `new` in the place of `await`.
fn await_edit(d: &Diagnostic, text: &str, new: &str) -> Option<FixEdit> {
    let waits = matches!(new, "join" | "recv");
    let at = line_from(text, d.line, d.col)?;
    let after = at.strip_prefix("await")?;
    let before = line_from(text, d.line, 1)?.chars().take(d.col as usize - 1);
    if before.last() == Some('.') {
        let call = if after.starts_with('(') { "" } else { "()" };
        return waits.then(|| replace(d, "await", &format!("{new}{call}")));
    }
    let operand = after.trim_start_matches([' ', '\t']);
    let upto = |rest: &str| &at[..at.len() - rest.len()];
    if waits {
        let place = crate::syntax::parser::foreign::wait_place(after)?;
        let rest = &operand[place.len()..];
        // `?` can only follow the method form
        return Some(if rest.trim_start_matches([' ', '\t']).starts_with('?') {
            replace(d, upto(rest), &format!("{place}.{new}()"))
        } else {
            replace(d, "await", new)
        });
    }
    Some(match new {
        "call" => {
            let word = ["spawn ", "call "]
                .iter()
                .find_map(|w| operand.strip_prefix(w));
            replace(d, upto(word.unwrap_or(operand)), "call ")
        }
        _ => replace(d, upto(operand.strip_prefix('@').unwrap_or(operand)), new),
    })
}

/// The edit that writes `new` in place of `written`, which starts where the diagnostic is.
fn replace(d: &Diagnostic, written: &str, new: &str) -> FixEdit {
    FixEdit {
        module: d.module.clone(),
        line: d.line,
        col: d.col,
        remove: written.chars().count() as u32,
        insert: new.to_string(),
        code: d.code,
    }
}

/// The edit that adds the arms a `match` is missing (`non_exhaustive_match`), each with `todo()` as its body (a value of
/// any type, and a runtime error until it is written), after its last arm. `None` when the `match` is not written as
/// expected (its `{` and `}` on the line of `match`, or its `}` alone at the start of a later line with the same
/// indentation as the line of `match`).
pub(crate) fn missing_arms_edit(d: &Diagnostic, text: &str) -> Option<FixEdit> {
    if d.code != DiagCode::NonExhaustiveMatch {
        return None;
    }
    let arms = d.arg_list("arms").filter(|a| !a.is_empty())?;
    let edit = |line: u32, col: u32, insert: String| FixEdit {
        module: d.module.clone(),
        line,
        col,
        remove: 0,
        insert,
        code: d.code,
    };
    let rest = line_from(text, d.line, d.col)?;
    if !rest.starts_with("match") {
        return None;
    }
    match close_on_line(rest)? {
        Some(close) => {
            // `match x { A => 1 }`: the arms go before the `}`
            let chars: Vec<char> = rest.chars().collect();
            let end = chars[..close]
                .iter()
                .rposition(|c| !c.is_whitespace())
                .map_or(0, |i| i + 1);
            let sep = if matches!(chars.get(end.wrapping_sub(1)), Some('{' | ',')) {
                " "
            } else {
                ", "
            };
            let written: Vec<String> = arms.iter().map(|a| format!("{a} => {ARM_BODY}")).collect();
            Some(edit(
                d.line,
                d.col + end as u32,
                format!("{sep}{}", written.join(", ")),
            ))
        }
        None => {
            let lines: Vec<&str> = text.lines().collect();
            let base = indent_of(lines.get(d.line as usize - 1)?);
            let mut inner: Option<&str> = None;
            for (i, l) in lines.iter().enumerate().skip(d.line as usize) {
                if l.trim().is_empty() {
                    continue;
                }
                let indent = indent_of(l);
                if indent.len() > base.len() && indent.starts_with(base) {
                    inner.get_or_insert(indent);
                    continue;
                }
                if indent != base || !l.trim_start().starts_with('}') {
                    return None;
                }
                // With a block that is not closed inside, this `}` is not the one of the `match`
                let inside: Vec<&str> = core::iter::once(rest)
                    .chain(lines[d.line as usize..i].iter().copied())
                    .map(crate::syntax::parser::strip_comment)
                    .collect();
                if crate::syntax::parser::brace_balance(&inside.join("\n")) != 1 {
                    return None;
                }
                let step = if base.contains('\t') { "\t" } else { "    " };
                let inner = inner.map_or_else(|| format!("{base}{step}"), str::to_string);
                let insert: String = arms
                    .iter()
                    .map(|a| format!("{inner}{a} => {ARM_BODY}\n"))
                    .collect();
                return Some(edit(i as u32 + 1, 1, insert));
            }
            None
        }
    }
}

/// The body of an added arm.
const ARM_BODY: &str = "todo()";

fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

/// Where the `{…}` that `line` (starting at `match`) opens is closed on the same line: `Some(Some(index))` (in characters),
/// `Some(None)` when it continues on later lines, `None` when the line cannot be read this way (a comment or no `{`).
fn close_on_line(line: &str) -> Option<Option<usize>> {
    enum Frame {
        Code(u32),
        Str,
    }
    let chars: Vec<char> = line.chars().collect();
    let mut frames = vec![Frame::Code(0)];
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match frames.last_mut()? {
            Frame::Str => match c {
                '\\' => i += 1,
                '"' => drop(frames.pop()),
                '$' if next == Some('{') => {
                    frames.push(Frame::Code(1));
                    i += 1;
                }
                _ => {}
            },
            Frame::Code(depth) => match c {
                '"' => frames.push(Frame::Str),
                '\'' if let Some(n) = crate::syntax::parser::char_literal_len(&chars, i) => {
                    i += n;
                    continue;
                }
                '/' if next == Some('/') => return None,
                'r' if matches!(next, Some('"' | '#'))
                    && !chars[..i]
                        .last()
                        .is_some_and(|p| p.is_alphanumeric() || *p == '_') =>
                {
                    // A raw string: skip to its closing quote and as many `#`s as it opened with
                    let hashes = chars[i + 1..].iter().take_while(|c| **c == '#').count();
                    let open = i + 1 + hashes;
                    if chars.get(open) != Some(&'"') {
                        i += 1;
                        continue;
                    }
                    let close: String = core::iter::once('"')
                        .chain(core::iter::repeat_n('#', hashes))
                        .collect();
                    let tail: String = chars[open + 1..].iter().collect();
                    let at = tail.find(&close)?;
                    i = open + 1 + tail[..at].chars().count() + close.chars().count();
                    continue;
                }
                '{' => *depth += 1,
                '}' => {
                    if *depth == 0 {
                        return None;
                    }
                    *depth -= 1;
                    if *depth == 0 {
                        if frames.len() == 1 {
                            return Some(Some(i));
                        }
                        frames.pop();
                    }
                }
                _ => {}
            },
        }
        i += 1;
    }
    match frames.as_slice() {
        [Frame::Code(d)] if *d > 0 => Some(None),
        _ => None,
    }
}

/// When the line is `name = name.<method>…` with the method at `col`, the column and length of `name = `.
fn self_assignment(text: &str, line: u32, col: u32) -> Option<(u32, u32)> {
    let row = text.lines().nth(line.checked_sub(1)? as usize)?;
    let before: String = row.chars().take(col.checked_sub(1)? as usize).collect();
    let target = before.strip_suffix('.')?;
    let indent = target.chars().take_while(|c| c.is_whitespace()).count();
    let (left, right) = target.trim_start().split_once('=')?;
    let (left, right) = (left.trim_end(), right.trim_start());
    let is_name = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_');
    if left != right || !is_name(left) {
        return None;
    }
    let remove = target.chars().count() - indent - right.chars().count();
    Some((indent as u32 + 1, remove as u32))
}

/// Applies the edits of one script to its text (edits of other modules are ignored by the caller).
#[cfg_attr(not(feature = "dev"), allow(dead_code))]
pub fn apply(source: &str, edits: &[FixEdit]) -> String {
    let mut at: Vec<(usize, usize, &str)> = edits
        .iter()
        .filter_map(|e| {
            let start = byte_of(source, e.line, e.col)?;
            let end = source[start..]
                .char_indices()
                .nth(e.remove as usize)
                .map_or(source.len(), |(i, _)| start + i);
            Some((start, end, e.insert.as_str()))
        })
        .collect();
    at.sort_by_key(|(s, _, _)| *s);
    // One declaration is reported once for each rewrite
    at.dedup();
    let mut out = String::with_capacity(source.len() + at.len() * 4);
    let mut last = 0;
    for (start, end, insert) in at {
        if start < last {
            continue;
        }
        out.push_str(&source[last..start]);
        out.push_str(insert);
        last = end;
    }
    out.push_str(&source[last..]);
    out
}

fn int_arg(d: &Diagnostic, name: &str) -> Option<u32> {
    d.args.iter().find_map(|(n, v)| match v {
        DiagArg::Int(i) if *n == name => u32::try_from(*i).ok(),
        _ => None,
    })
}

/// The byte offset of a line and a column (both 1-based, the column in characters).
fn byte_of(source: &str, line: u32, col: u32) -> Option<usize> {
    let mut start = 0;
    for _ in 1..line {
        start += source[start..].find('\n')? + 1;
    }
    let text = &source[start..];
    let end = text.find('\n').unwrap_or(text.len());
    let off = text[..end]
        .char_indices()
        .nth(col.checked_sub(1)? as usize)
        .map_or(end, |(i, _)| i);
    Some(start + off)
}

/// Whether a `use` line of the script brings `name` in.
fn uses_name(source: &str, name: &str) -> bool {
    source.lines().any(|l| {
        let Some(tree) = l.strip_prefix("use ") else {
            return false;
        };
        let tree = tree.split("//").next().unwrap_or(tree);
        tree.split([',', '{', '}', ';']).any(|item| {
            let item = item.trim();
            let bound = item.rsplit_once(" as ").map_or(item, |(_, new)| new);
            bound.rsplit("::").next().map(str::trim) == Some(name)
        })
    })
}

/// Where `use path` goes and what is inserted there: before the first `use` of the file, or, with none, before its first
/// line that is not empty or a comment (with an empty line after it). `None` for a file with nothing but comments.
fn use_line(source: &str, path: &str) -> Option<(u32, String)> {
    let lines: Vec<&str> = source.lines().collect();
    if let Some(i) = lines.iter().position(|l| l.starts_with("use ")) {
        return Some((i as u32 + 1, format!("use {path}\n")));
    }
    let i = lines.iter().position(|l| {
        let t = l.trim_start();
        !t.is_empty() && !t.starts_with("//")
    })?;
    Some((i as u32 + 1, format!("use {path}\n\n")))
}

/// The edit of `str_unit_changed`: `s.len()` becomes `s.graphemes().count()`, `s.chars()` `s.graphemes()`, and
/// `s.find(x)` `text::find(s, x)` (`rfind` likewise; the `use std::text` it needs is added by the next round). `None`
/// when the receiver of `find` does not end on the line of the call as a chain of names, calls, indexes and literals.
fn str_unit_edit(d: &Diagnostic, text: &str) -> Option<FixEdit> {
    let method = d.arg_str("method")?;
    let rest = line_from(text, d.line, d.col)?;
    if !rest.strip_prefix(method)?.starts_with('(') {
        return None;
    }
    let edit = |col: u32, remove: usize, insert: String| FixEdit {
        module: d.module.clone(),
        line: d.line,
        col,
        remove: remove as u32,
        insert,
        code: d.code,
    };
    match method {
        "len" => return Some(edit(d.col, 3, "graphemes().count".to_string())),
        "chars" => return Some(edit(d.col, 5, "graphemes".to_string())),
        "find" | "rfind" => {}
        _ => return None,
    }
    // `text::find` needs the name `text` for the module; a script that already uses it for something else gets the
    // command under another name (`use std::text::find as text_find`, added by the next round)
    let callee = if names_text(text) {
        format!("{TEXT_ALIAS_PREFIX}{method}")
    } else {
        format!("text::{method}")
    };
    let line = text.lines().nth(d.line as usize - 1)?;
    let chars: Vec<char> = line.chars().collect();
    let at = d.col as usize - 1;
    if at == 0 || chars.get(at - 1) != Some(&'.') {
        return None;
    }
    let start = receiver_start(&chars, at - 1)?;
    let recv: String = chars[start..at - 1].iter().collect();
    Some(edit(
        start as u32 + 1,
        at + method.len() + 1 - start,
        format!("{callee}({recv}, "),
    ))
}

/// The start of the names of `text::find` and `text::rfind` in a script that uses `text` for something else.
const TEXT_ALIAS_PREFIX: &str = "text_";

/// Whether the script uses the name `text` for something other than the module (a variable, a parameter, a function, …):
/// a `text` outside comments and string literals that is neither after `.` nor before `::`, and not a field name before
/// `:` inside `{ }` (a field of a struct or of a struct literal, which does not clash with the module).
fn names_text(src: &str) -> bool {
    let chars: Vec<char> = src.chars().collect();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut open: Vec<char> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if matches!(c, '(' | '[' | '{') {
            open.push(c);
            i += 1;
        } else if matches!(c, ')' | ']' | '}') {
            open.pop();
            i += 1;
        } else if c == '/' && chars.get(i + 1) == Some(&'/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 2;
        } else if c == '\'' {
            // a char literal (`'"'`, `'\''`)
            i += 1;
            while i < chars.len() && chars[i] != '\'' && chars[i] != '\n' {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            i += 1;
        } else if c == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            i += 1;
        } else if word(c) {
            let start = i;
            while i < chars.len() && word(chars[i]) {
                i += 1;
            }
            let name: String = chars[start..i].iter().collect();
            let before = chars[..start].iter().rev().find(|c| !c.is_whitespace());
            let path = chars.get(i) == Some(&':') && chars.get(i + 1) == Some(&':');
            let next = chars[i..].iter().find(|c| !c.is_whitespace());
            let field = open.last() == Some(&'{') && next == Some(&':') && !path;
            if name == "text" && before != Some(&'.') && !path && !field {
                // `use std::text` itself
                let after_path = start >= 2 && chars[start - 2..start] == [':', ':'];
                if !after_path {
                    return true;
                }
            }
        } else {
            i += 1;
        }
    }
    false
}

/// The start of the receiver that ends before `end` (a chain of names, `::`, `.`, calls, indexes, `?` and string
/// literals). `None` if there is none or it may go on from an earlier line.
fn receiver_start(chars: &[char], end: usize) -> Option<usize> {
    let mut i = end;
    while i > 0 {
        let c = chars[i - 1];
        if c == ')' || c == ']' {
            let open = if c == ')' { '(' } else { '[' };
            let mut depth = 0;
            let mut j = i;
            loop {
                if j == 0 {
                    return None;
                }
                j -= 1;
                if chars[j] == c {
                    depth += 1;
                } else if chars[j] == open {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            i = j;
        } else if c == '"' {
            let mut j = i - 1;
            loop {
                if j == 0 {
                    return None;
                }
                j -= 1;
                if chars[j] == '"' && (j == 0 || chars[j - 1] != '\\') {
                    break;
                }
            }
            i = j;
        } else if c.is_alphanumeric() || c == '_' || c == '?' || c == '.' {
            i -= 1;
        } else if c == ':' && i >= 2 && chars[i - 2] == ':' {
            i -= 2;
        } else {
            break;
        }
    }
    let first = *chars.get(i)?;
    (i < end && first != '.' && first != '?' && first != ':').then_some(i)
}

/// Whether the script has a glob `use` (`use story::ch1::*`), which can bring names that are written alone.
fn has_glob_use(source: &str) -> bool {
    source.lines().any(|l| {
        let l = l.trim_start();
        l.starts_with("use ") && l.contains('*')
    })
}

fn line_from(source: &str, line: u32, col: u32) -> Option<&str> {
    let b = byte_of(source, line, col)?;
    let rest = &source[b..];
    Some(&rest[..rest.find('\n').unwrap_or(rest.len())])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(src: &str) -> String {
        let reg = Registry::new();
        let sources = [Source::script("main", src)];
        let (edits, _) = plan(&sources, &reg, &CompileOptions::default());
        apply(src, &edits)
    }

    #[test]
    fn adds_mut_where_rewritten_names_are_declared() {
        let src = "fn f(n: int) -> int {\n    let a = 1\n    let b = 2\n    a += b\n    n = 3\n    return a + n\n}\n";
        assert_eq!(
            fixed(src),
            "fn f(mut n: int) -> int {\n    let mut a = 1\n    let b = 2\n    a += b\n    n = 3\n    return a + n\n}\n"
        );
    }

    /// `mut h: &Hero` would compile and rewrite a copy only.
    #[test]
    fn adds_mut_after_the_borrow_of_a_parameter_or_a_loop() {
        let src = "struct Hero { hp: int }\nfn heal(n: int, h: &Hero) {\n    h.hp += n\n}\nfn all(mut xs: list<int>) -> list<int> {\n    for x in &xs { x += 1 }\n    xs\n}\n";
        let want = src
            .replace("h: &Hero)", "h: &mut Hero)")
            .replace("in &xs", "in &mut xs");
        assert_eq!(fixed(src), want);
    }

    #[test]
    fn var_in_a_body_that_cannot_be_read_is_not_made_a_module_variable() {
        let src = "label start( {\n    var n = 1\n}\n";
        assert!(!fixed(src).contains("save var"));
        assert_eq!(fixed("var n: int = 1\n"), "save var n: int = 1\n");
    }

    #[test]
    fn a_module_that_moved_to_another_package_is_used_from_there_and_not_added_again() {
        struct Sound;
        impl crate::Package for Sound {
            const NAME: &'static str = "audio";
            const NAMESPACE: Option<&'static str> = Some("kit");
            type State = ();
            type Persistent = ();
            type Cues = ();
            fn register(reg: &mut crate::PackageReg<'_, Self>) {
                reg.source("pub fn volume() -> int {\n    1\n}\n");
            }
        }
        let mut reg = Registry::new();
        reg.package::<Sound>().unwrap();
        let body = "label start {\n    if audio::volume() > 0 {\n        end\n    }\n}\n";
        for (written, want) in [
            ("use std::audio  // note\n", "use kit::audio  // note\n"),
            ("use std::{audio}\n", "use std::{audio}\n"),
            ("", "use kit::audio\n\n"),
        ] {
            let src = format!("{written}{body}");
            let (edits, _) = plan(
                &[Source::core("main", &src)],
                &reg,
                &CompileOptions::default(),
            );
            assert_eq!(apply(&src, &edits), format!("{want}{body}"));
        }
    }

    #[test]
    fn rewrites_forms_of_other_languages() {
        let fixed_all = |src: &str| {
            let mut text = src.to_string();
            for _ in 0..8 {
                let sources = [Source::core("main", &text)];
                let (edits, _) = plan(&sources, &Registry::new(), &CompileOptions::default());
                text = apply(&text, &edits);
            }
            text
        };
        let src = "use std::collections::HashMap\nlabel work() {\n    end\n}\n\nfn f(a: Bool, n: i32) -> string {\n    var c = 1\n    c += n\n    if a and c == 1 {\n        return \"{c}\"\n    } elif c > 1 or c < 0 {\n        return \"{{c}} {d}\"\n    }\n    \"\"\n}\n\nlabel start {\n    let h = spawn work()\n    await h\n    end\n}\n";
        let want = "label work() {\n    end\n}\n\nfn f(a: bool, n: int) -> str {\n    let mut c = 1\n    c += n\n    if a && c == 1 {\n        return \"${c}\"\n    } else if c > 1 || c < 0 {\n        return \"{{c}} {d}\"\n    }\n    \"\"\n}\n\nlabel start {\n    let h = spawn work()\n    join h\n    end\n}\n";
        assert_eq!(fixed_all(src), want);
        // The words are names where the line can be read: nothing is reported
        let src = "infix fn and(a: int, b: int) -> int {\n    a & b\n}\n\nfn f(not: int, join: int) -> int {\n    let await = not and join\n    await + not\n}\n";
        let sources = [Source::core("main", src)];
        let (_, diags) = plan(&sources, &Registry::new(), &CompileOptions::default());
        assert!(diags.is_empty(), "{diags:?}");
    }

    #[test]
    fn rewrites_types_of_other_languages() {
        for (written, want) in [
            ("Int?", "Option<int>"),
            ("List<Int?>?", "Option<list<Option<int>>>"),
            ("dict[str, list[int]]", "map<str, list<int>>"),
            ("Optional[str]", "Option<str>"),
            ("tuple[int, str]", "(int, str)"),
            ("Tuple[int]", "(int,)"),
            ("int | None", "Option<int>"),
            ("None | str", "Option<str>"),
            ("list[int | None]", "list<Option<int>>"),
            ("Union[int, None]", "Option<int>"),
            ("[i32; 3]", "list<int>"),
            ("int[]", "list<int>"),
            ("(Int) -> Unit", "fn(int) -> ()"),
            ("((Int) -> Int)?", "Option<fn(int) -> int>"),
            ("&dyn Fn(i32) -> bool", "&fn(int) -> bool"),
            ("Callable[[int, str], bool]", "fn(int, str) -> bool"),
            ("IntArray", "list<int>"),
            ("Unit?", "Option<()>"),
            ("Hero?", "Option<Hero>"),
            // More than one way to write it
            ("int | str", "int | str"),
            ("Union[int, str]", "Union[int, str]"),
            ("Callable[..., int]", "Callable[..., int]"),
            ("Box<int>", "Box<int>"),
            ("BTreeMap<str, int>", "BTreeMap<str, int>"),
        ] {
            let module =
                |ty: &str| format!("struct Hero {{\n    hp: int,\n}}\n\nfn f(a: {ty}) {{\n}}\n");
            let out = fixed_all(&[("main", &module(written))]);
            assert_eq!(out[0], module(want), "{written}");
        }
        let src = "struct Unit {\n    hp: int,\n}\n\nfn f(a: Unit?) {\n}\n";
        let out = fixed_all(&[("main", src)]);
        assert_eq!(out[0], src.replace("Unit?", "Option<Unit>"));
        // A `|` after a type closes the parameters of a lambda, and separates patterns
        let src = "fn f() -> int {\n    let g = |x: int | x + 1\n    let h = |x: int| -> Option<int> { None }\n    g(1) + h(2).unwrap_or(0)\n}\n";
        let sources = [Source::core("main", src)];
        let (_, diags) = plan(&sources, &Registry::new(), &CompileOptions::default());
        assert!(diags.is_empty(), "{diags:?}");
    }

    #[test]
    fn removes_the_modules_own_name_from_paths() {
        let src = "save var n: int = 0\nenum Mood { Happy, Sad }\n\nlabel start {\n    main::n = main::n + 1\n    let m = main::Mood::Happy\n    jump main::start\n}\n";
        assert_eq!(
            fixed(src),
            "save var n: int = 0\nenum Mood { Happy, Sad }\n\nlabel start {\n    n = n + 1\n    let m = Mood::Happy\n    jump start\n}\n"
        );
    }

    #[test]
    fn writes_self_for_the_modules_own_name_when_a_glob_use_is_there() {
        let reg = Registry::new();
        let a = "pub const K: int = 1\n";
        let src = "use a::*\n\nconst N: int = 2\n\nfn f() -> int {\n    return main::N + K\n}\n";
        let sources = [Source::core("a", a), Source::core("main", src)];
        let (edits, _) = plan(&sources, &reg, &CompileOptions::default());
        assert_eq!(apply(src, &edits), src.replace("main::N", "self::N"));
    }

    #[test]
    fn migrates_str_methods_counted_in_characters() {
        let src = "fn f(s: str) -> int {\n    let n = s.len()\n    let k = s.trim().find(\"a\").unwrap_or(0)\n    return n + k\n}\n";
        let reg = Registry::new();
        let sources = [Source::script("main", src)];
        let (edits, _) = plan(&sources, &reg, &CompileOptions::default().migrate(true));
        assert_eq!(
            apply(src, &edits),
            src.replace("s.len()", "s.graphemes().count()")
                .replace("s.trim().find(", "text::find(s.trim(), ")
        );
        // without `--migrate`, nothing
        assert_eq!(fixed(src), src);
    }

    #[test]
    fn migrates_the_deprecated_scopes_of_pub() {
        let src = "pub(super) fn a() {\n}\n\npub(self) fn b() {\n}\n\nstruct Bag {\n    pub(in crate) size: int,\n}\n\nlabel start {\n    a()\n    b()\n    scope {\n    }\n    end\n}\n";
        let reg = Registry::new();
        let sources = [Source::script("main", src)];
        let (edits, _) = plan(&sources, &reg, &CompileOptions::default().migrate(true));
        // `scope` has no single replacement, so it stays
        assert_eq!(
            apply(src, &edits),
            src.replace("pub(super) ", "pub(crate) ")
                .replace("pub(self) ", "")
                .replace("pub(in crate) ", "pub(crate) ")
        );
        assert_eq!(fixed(src), src);
    }

    #[test]
    fn sees_the_name_text_used_for_something_else() {
        assert!(names_text("fn f(text: str) {\n}\n"));
        assert!(names_text("let text = 1\n"));
        assert!(!names_text(
            "use std::text\n// the text\nlet a = \"text\"\nlet b = line.text\nlet c = text::len(a)\n"
        ));
        assert!(!names_text("let q = '\"'\nlet t = \"text\"\n"));
        assert!(!names_text(
            "struct E {\n    text: str,\n}\nfn f() -> E {\n    return E { text: \"\" }\n}\n"
        ));
        assert!(names_text("fn f(n: int, text: str) {\n}\n"));
    }

    #[test]
    fn writes_self_path_for_self_dot_outside_methods() {
        let src = "save var score: int = 0\nfn helper() -> int {\n    return 1\n}\n\nlabel start {\n    self.score = self.helper() + self.score\n    let x = self.other\n}\n";
        assert_eq!(
            fixed(src),
            "save var score: int = 0\nfn helper() -> int {\n    return 1\n}\n\nlabel start {\n    self::score = self::helper() + self::score\n    let x = self.other\n}\n"
        );
    }

    #[test]
    fn writes_the_wait_of_what_await_is_written_for() {
        let mut reg = Registry::new();
        reg.stop::<(f64,), ()>("flow::wait").unwrap();
        let decls = "label work() -> int {\n    @flow::wait(0.1)\n    return 1\n}\n\nfn calc() -> int { 1 }\n\n";
        let script = |line: &str| {
            format!(
                "{decls}label start {{\n    let h = spawn work()\n    let (tx, rx): (Sender<int>, Receiver<int>) = channel()\n    {line}\n    tx.close()\n    end\n}}\n"
            )
        };
        for (written, want) in [
            ("await h", "join h"),
            ("let a = await h", "let a = join h"),
            ("let a = await h?", "let a = h.join()?"),
            ("let a = await rx", "let a = recv rx"),
            ("let a = await rx?", "let a = rx.recv()?"),
            ("let a = h.await", "let a = h.join()"),
            ("rx.await", "rx.recv()"),
            ("h.await()", "h.join()"),
            ("await work()", "call work()"),
            ("let a = await spawn work()", "let a = call work()"),
            ("let a = await call work()", "let a = call work()"),
            ("let a = await calc()", "let a = calc()"),
            ("await flow::wait(0.1)", "@flow::wait(0.1)"),
            ("await @flow::wait(0.1)", "@flow::wait(0.1)"),
            ("await h.join()", "h.join()"),
            // Reported, but the line is rewritten in more than one place
            ("let a = work().await", "let a = work().await"),
        ] {
            let mut text = script(written);
            for _ in 0..8 {
                let (edits, _) = plan(
                    &[Source::core("main", &text)],
                    &reg,
                    &CompileOptions::default(),
                );
                text = apply(&text, &edits);
            }
            assert_eq!(text, script(want), "{written}");
        }
    }

    #[test]
    fn removes_pub_where_it_cannot_go() {
        let src = "pub enum E { A { pub x: int }, B(pub int) }\n";
        assert_eq!(
            fixed_all(&[("main", src)]),
            ["pub enum E { A { x: int }, B(int) }\n"]
        );
    }

    #[test]
    fn removes_scoped_pub_where_it_cannot_go_and_keeps_it_elsewhere() {
        let src = "pub trait Q {\n    pub(crate) fn q(self) -> int\n}\n\npub(crate) fn kept() -> int {\n    return 1\n}\n";
        assert_eq!(
            fixed_all(&[("main", src)]),
            [
                "pub trait Q {\n    fn q(self) -> int\n}\n\npub(crate) fn kept() -> int {\n    return 1\n}\n"
            ]
        );
    }

    #[test]
    fn makes_a_use_public_when_another_module_reaches_its_name_and_removes_pub_where_it_cannot_re_export()
     {
        let facade = "use inner::f\npub use std::f64::consts\n";
        let inner = "pub fn f() -> int {\n    return 1\n}\n";
        let main = "use facade\n\nfn g() -> int {\n    return facade::f()\n}\n";
        assert_eq!(
            fixed_all(&[("main", main), ("facade", facade), ("inner", inner)]),
            [main, "pub use inner::f\nuse std::f64::consts\n", inner]
        );
    }

    #[test]
    fn removes_unused_mut() {
        let src = "fn f() -> int {\n    let mut b = 2\n    return b\n}\n";
        assert_eq!(
            fixed(src),
            "fn f() -> int {\n    let b = 2\n    return b\n}\n"
        );
    }

    #[test]
    fn adds_mut_to_pattern_bindings_and_loop_variables() {
        let src = "fn f(xs: list<int>) -> int {\n    let t = 0\n    for x in xs {\n        x += 1\n        t += x\n    }\n    let (a, b) = (1, 2)\n    a += b\n    return t + a\n}\n";
        assert_eq!(
            fixed(src),
            "fn f(xs: list<int>) -> int {\n    let mut t = 0\n    for mut x in xs {\n        x += 1\n        t += x\n    }\n    let (mut a, b) = (1, 2)\n    a += b\n    return t + a\n}\n"
        );
    }

    #[test]
    fn rewrites_values_of_in_place_sorting_to_the_methods_that_give_a_list() {
        let src = "fn f(xs: list<int>) -> list<int> {\n    let mut ys = xs\n    ys = ys.sort()\n    let zs = ys.reverse()\n    return zs\n}\n";
        assert_eq!(
            fixed(src),
            "fn f(xs: list<int>) -> list<int> {\n    let mut ys = xs\n    ys.sort()\n    let zs = ys.reversed()\n    return zs\n}\n"
        );
    }

    #[test]
    fn writes_variants_in_core_patterns_with_their_type() {
        let src = "enum Rank {\n    Common,\n    Rare(int),\n    Epic { level: int },\n}\n\nfn f(r: Rank) -> int {\n    match r {\n        Common => 0,\n        Rare(n) => n,\n        Epic { level } => level,\n    }\n}\n";
        let reg = Registry::new();
        let core = [Source::core("main", src)];
        let (edits, _) = plan(&core, &reg, &CompileOptions::default());
        assert_eq!(
            apply(src, &edits),
            src.replace("        Common", "        Rank::Common")
                .replace("        Rare", "        Rank::Rare")
                .replace("        Epic {", "        Rank::Epic {")
        );
        assert_eq!(fixed(src), src);
    }

    /// The text with the arms of its first `non_exhaustive_match` added, and the diagnostics of compiling it again.
    fn with_arms(src: &str, core: bool) -> (String, Vec<Diagnostic>) {
        let reg = Registry::new();
        let source = |t| {
            if core {
                Source::core("main", t)
            } else {
                Source::script("main", t)
            }
        };
        let (_, diags) = plan(&[source(src)], &reg, &CompileOptions::default());
        let d = diags
            .iter()
            .find(|d| d.code == DiagCode::NonExhaustiveMatch)
            .expect("a match with missing arms");
        let edit = missing_arms_edit(d, src).expect("an edit");
        let out = apply(src, &[edit]);
        let again = match compile(&[source(&out)], &reg, &CompileOptions::default()) {
            Ok((_, w)) => w,
            Err(e) => e,
        };
        (out, again)
    }

    #[test]
    fn adds_missing_arms_before_the_closing_brace() {
        let src = "enum Rank {\n    Common,\n    Rare(int),\n    Epic { level: int },\n}\n\nfn f(r: Rank) {\n    match r {\n        Rank::Common => {}\n    }\n}\n";
        let (out, again) = with_arms(src, true);
        assert_eq!(
            out,
            src.replace(
                "        Rank::Common => {}\n",
                "        Rank::Common => {}\n        Rank::Rare(_) => todo()\n        Rank::Epic {} => todo()\n"
            )
        );
        assert!(again.is_empty(), "{again:?}");
    }

    #[test]
    fn leaves_a_match_whose_block_is_not_closed() {
        for body in [
            "    match m {\n        Mood::A => {\n            g()\n    }\n}\n",
            "    match m {\n        Mood::A => {\n            let x = \"}\" // }\n    }\n}\n",
            "    match m {\n        Mood::A if g() == [{ 1 }][0] => {\n    }\n}\n",
        ] {
            let src =
                format!("enum Mood {{ A, B }}\nfn g() -> int {{ 1 }}\nfn f(m: Mood) {{\n{body}");
            assert_eq!(fixed(&src), src);
        }
    }

    #[test]
    fn an_edit_that_is_already_there_is_not_made_again() {
        let edit = FixEdit {
            module: "main".to_string(),
            line: 2,
            col: 1,
            remove: 0,
            insert: "    B => todo()\n".to_string(),
            code: DiagCode::NonExhaustiveMatch,
        };
        assert!(already_made(&edit, "    B => todo()\n}\n"));
        assert!(!already_made(&edit, "    A => todo()\n}\n"));
        let removal = FixEdit { remove: 1, ..edit };
        assert!(!already_made(&removal, "    B => todo()\n}\n"));
    }

    #[test]
    fn adds_missing_arms_to_a_match_on_one_line() {
        let src = "enum Rank {\n    Common,\n    Rare(int),\n}\n\nfn f(r: Rank) -> int {\n    let s = \"}\"\n    let n = match r { Rank::Common => \"${s}\".len() }\n    return n\n}\n";
        let (out, again) = with_arms(src, true);
        assert_eq!(
            out,
            src.replace(".len() }", ".len(), Rank::Rare(_) => todo() }")
        );
        assert!(again.is_empty(), "{again:?}");
    }

    #[test]
    fn adds_missing_arms_in_the_form_of_the_file() {
        let src = "enum Rank {\n    Common,\n    Rare(int),\n}\n\nfn f(r: Rank) {\n    match r {\n        Common => {}\n    }\n}\n";
        let (out, again) = with_arms(src, false);
        assert!(out.contains("        Rare(_) => todo()\n    }"), "{out}");
        assert!(again.is_empty(), "{again:?}");
        let src = "use Rank::Rare\n\nenum Rank {\n    Common,\n    Rare(int),\n}\n\nfn f(r: Rank) {\n    match r {\n        Rank::Common => {}\n    }\n}\n";
        let (out, again) = with_arms(src, true);
        assert!(out.contains("        Rare(_) => todo()\n    }"), "{out}");
        assert!(again.is_empty(), "{again:?}");
    }

    #[test]
    fn adds_missing_arms_with_yomi_fix() {
        let src = "enum Rank {\n    Common,\n    Rare(int),\n}\n\nfn f(r: Rank) {\n    match r {\n        Rank::Common => {}\n    }\n}\n";
        let reg = Registry::new();
        let (edits, _) = plan(
            &[Source::core("main", src)],
            &reg,
            &CompileOptions::default(),
        );
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].insert, "        Rank::Rare(_) => todo()\n");
    }

    /// `u8` does not hold the values of `int`: the text shows `int`, and the author chooses.
    #[test]
    fn leaves_numbers_of_another_width_to_the_author() {
        let src = "fn f(a: u8, b: i32, c: f32) {\n}\n";
        let out = fixed_all(&[("main", src)]);
        assert_eq!(out[0], src.replace("i32", "int"));
    }

    /// Fixes the scripts of `files` (module name, source) until nothing is left, as `yomi fix` does.
    fn fixed_all(files: &[(&str, &str)]) -> Vec<String> {
        let reg = Registry::new();
        let mut texts: Vec<String> = files.iter().map(|(_, t)| (*t).to_string()).collect();
        for _ in 0..8 {
            let sources: Vec<Source<'_>> = files
                .iter()
                .zip(&texts)
                .map(|((m, _), t)| Source::script(*m, t))
                .collect();
            let (edits, _) = plan(&sources, &reg, &CompileOptions::default());
            if edits.is_empty() {
                break;
            }
            texts = files
                .iter()
                .zip(&texts)
                .map(|((m, _), t)| {
                    let mine: Vec<FixEdit> =
                        edits.iter().filter(|e| e.module == *m).cloned().collect();
                    apply(t, &mine)
                })
                .collect();
        }
        texts
    }

    #[test]
    fn moves_old_private_scripts_to_pub_only_where_other_modules_use_them() {
        let a = "private save var hidden: int = 0\nsave var shown: int = 1\nconst LIMIT = 3\n\nstruct Item {\n    private code: int,\n    name: str,\n}\n\nfn make(name: str) -> Item {\n    return Item { code: hidden, name: name }\n}\n\nprivate fn helper() -> int {\n    return LIMIT\n}\n\nimpl Item {\n    fn title(self) -> str {\n        return self.name\n    }\n}\n";
        let main = "use a\n\nlabel start {\n    let it = a::make(\"x\")\n    let n = \"${it.name}${it.title()}${a::shown}\"\n    end\n}\n";
        let out = fixed_all(&[("a", a), ("main", main)]);
        assert_eq!(
            out[0],
            "save var hidden: int = 0\npub save var shown: int = 1\nconst LIMIT = 3\n\npub struct Item {\n    code: int,\n    pub name: str,\n}\n\npub fn make(name: str) -> Item {\n    return Item { code: hidden, name: name }\n}\n\nfn helper() -> int {\n    return LIMIT\n}\n\nimpl Item {\n    pub fn title(self) -> str {\n        return self.name\n    }\n}\n"
        );
        assert_eq!(out[1], main);
    }

    #[test]
    fn the_name_text_is_seen_after_a_division_a_comment_and_a_string() {
        assert!(names_text("fn f(a: int) -> int {\n    a / text\n}\n"));
        assert!(names_text("/* note */\nfn f() -> int {\n    text\n}\n"));
        assert!(names_text("let a = \"x\"\nlet b = text\n"));
        assert!(!names_text("/* the text */\nlet a = 1\n"));
    }

    #[test]
    fn a_method_called_on_the_assigned_name_itself_is_found() {
        // `trim` is at column 17: `name = ` (7 characters from column 5) goes away
        let line = "    name = name.trim()";
        assert_eq!(self_assignment(line, 1, 17), Some((5, 7)));
        assert_eq!(self_assignment("other = name.trim()", 1, 14), None);
        assert_eq!(self_assignment("a.b = a.b.trim()", 1, 11), None);
        assert_eq!(self_assignment("name = name.trim()", 2, 13), None);
    }

    #[test]
    fn a_receiver_is_a_chain_of_names_paths_calls_and_indexes() {
        let start = |src: &str| {
            let chars: Vec<char> = src.chars().collect();
            receiver_start(&chars, chars.len())
        };
        assert_eq!(start("x = my_bag.items?.first"), Some(4));
        assert_eq!(start("x = std::text"), Some(4));
        assert_eq!(start("x = f(a, (b))[0]"), Some(4));
        assert_eq!(start("x = \"a \\\" b\""), Some(4));
        assert_eq!(start("x = "), None);
        // It may go on from the line before
        assert_eq!(start(".len"), None);
        assert_eq!(start("a)"), None);
    }

    #[test]
    fn the_braces_of_a_match_are_followed_through_literals() {
        let closed = |line: &str| Some(Some(line.len() - 1));
        for line in [
            "match n { 1 => 2, _ => 3 }",
            "match c { '}' => 1, _ => 2 }",
            "match s { \"a$\" => 1, _ => 2 }",
            "match s { \"${ f({ 1 }) }}\" => 1, _ => 2 }",
            "match s { r#\"}\"# => 1, _ => 2 }",
        ] {
            assert_eq!(close_on_line(line), closed(line), "{line}");
        }
        assert_eq!(close_on_line("match n {"), Some(None));
        assert_eq!(close_on_line("match n { 1 => { 2 }"), Some(None));
        assert_eq!(close_on_line("match n { // 1 => 2 }"), None);
        assert_eq!(close_on_line("match n"), None);
        assert_eq!(close_on_line("}"), None);
    }
}
