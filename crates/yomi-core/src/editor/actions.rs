//! Code actions: replacing a name with a suggestion of its diagnostic, adding the arms a `match` is missing, and adding
//! stable IDs (the quick fix of a missing ID, and all lines of a file).

use super::calls::scan_calls;
use super::*;
use crate::DiagCode;
use crate::tooling::assign_ids::{IdRng, Insertion, plan_cached};

impl Workspace {
    /// The actions for a script: for each of `diagnostics` with suggestions, a fix per suggestion that replaces the
    /// written name with it (the nearest preferred); for an old way of writing, a fix that rewrites it into the new form;
    /// for a `match` that is missing arms, a fix that adds them;
    /// for each diagnostic of a missing ID, a fix that adds the ID, and an action that adds IDs to all the lines of the
    /// script that can have one. The ID actions are left out while the scripts have errors other than missing IDs.
    pub fn code_actions(&mut self, source: &str, diagnostics: &[Diagnostic]) -> Vec<CodeAction> {
        // In dialect files, the converter's fixes and the name suggestions that map back exactly
        // (`spec/host/20-dialects.md` 20.4a)
        if self
            .files
            .iter()
            .any(|f| f.name == source && f.kind == SourceKind::Dialect)
        {
            let mut out = self.problem_fixes(source, diagnostics);
            out.extend(self.mapped_suggestions(source, diagnostics));
            return out;
        }
        if self.embeds_dialect(source) {
            return self.host_actions(source, diagnostics);
        }
        let mut out = self.suggestion_fixes(source, diagnostics);
        out.extend(self.id_actions(source, diagnostics));
        out
    }

    /// The actions of a core language file with block embeddings in a dialect (`spec/host/20-dialects.md` 20.9): the
    /// fixes made in the source it is analysed as, kept when they edit only lines outside the blocks, or replace a name
    /// through a span whose two sides have the same length; the fixes of the converters' problems; the ID actions.
    fn host_actions(&mut self, source: &str, diagnostics: &[Diagnostic]) -> Vec<CodeAction> {
        let snap = self.snapshot();
        let Some(file) = snap.file_of(source) else {
            return Vec::new();
        };
        let module = file.module.clone();
        let moved: Vec<Diagnostic> = diagnostics
            .iter()
            .map(|d| {
                let mut c = d.clone();
                match file
                    .to_text(Pos::new(d.line, d.col))
                    .filter(|_| d.module == module)
                {
                    Some(at) => (c.line, c.col) = (at.line, at.col),
                    // Left out by `suggestion_fixes`
                    None => c.module.clear(),
                }
                c
            })
            .collect();
        let fixes = self.suggestion_fixes(source, &moved);
        let snap = self.snapshot.as_ref().expect("built");
        let mut out: Vec<CodeAction> = fixes
            .into_iter()
            .filter_map(|mut a| {
                let replace = matches!(a.kind, CodeActionKind::Replace { .. });
                for e in &mut a.edits {
                    let f = snap.file_of(&e.source)?;
                    let (range, mapped) = f.range_in_source(e.range);
                    let inside = f.in_blocks(range.start.line) || f.in_blocks(range.end.line);
                    match mapped {
                        None => {}
                        Some(Mapped::Exact) if replace || !inside => e.range = range,
                        _ => return None,
                    }
                }
                Some(a)
            })
            .collect();
        out.extend(self.id_actions(source, diagnostics));
        out.extend(self.problem_fixes(source, diagnostics));
        out
    }

    /// The rewrites that the converter's `actions` offers at `at` of the dialect file `source`
    /// (`spec/host/20-dialects.md` 20.4a). Empty for other files.
    #[cfg(feature = "unstable-dialect")]
    pub fn dialect_actions(&mut self, source: &str, at: Pos) -> Vec<CodeAction> {
        let dialect = self
            .files
            .iter()
            .any(|f| f.name == source && f.kind == SourceKind::Dialect)
            || self.embeds_dialect(source);
        if !dialect || at.line == 0 {
            return Vec::new();
        }
        self.cache
            .dialects()
            .actions(
                &File::sources(&self.files),
                &self.registry,
                &self.options,
                source,
                (at.line, at.col),
            )
            .into_iter()
            .map(|a| dialect_action(source, a, None, false))
            .collect()
    }

    /// The fixes that the converter gave the problems of the dialect file `source`, for its `dialect_error` and
    /// `dialect_warning` diagnostics among `diagnostics`.
    #[cfg(feature = "unstable-dialect")]
    fn problem_fixes(&mut self, source: &str, diagnostics: &[Diagnostic]) -> Vec<CodeAction> {
        let fixes = self.cache.dialects().problem_fixes(
            &File::sources(&self.files),
            &self.registry,
            &self.options,
            source,
        );
        let module = crate::base::ident::normalize_name(source);
        let mut out = Vec::new();
        for (index, d) in diagnostics.iter().enumerate() {
            if !matches!(d.code, DiagCode::DialectError | DiagCode::DialectWarning)
                || d.module != module
            {
                continue;
            }
            let found = fixes.iter().find(|p| {
                p.line == d.line
                    && p.col == d.col
                    && d.arg_str("message") == Some(p.message.as_str())
            });
            for (i, a) in found.into_iter().flat_map(|p| p.actions.iter()).enumerate() {
                out.push(dialect_action(source, a.clone(), Some(index), i == 0));
            }
        }
        out
    }

    #[cfg(not(feature = "unstable-dialect"))]
    fn problem_fixes(&mut self, _: &str, _: &[Diagnostic]) -> Vec<CodeAction> {
        Vec::new()
    }

    /// For the diagnostics of the lowered dialect file `source` with name suggestions: the replacements made in the core
    /// source, when the written name maps back through a span whose two sides have the same length.
    fn mapped_suggestions(&mut self, source: &str, diagnostics: &[Diagnostic]) -> Vec<CodeAction> {
        let snap = self.snapshot();
        let Some(file) = snap.file_of(source).filter(|f| f.lowered.is_some()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (index, d) in diagnostics.iter().enumerate() {
            let Some(suggestions) = d.arg_list("suggestions") else {
                continue;
            };
            if d.module != file.module || d.line == 0 {
                continue;
            }
            let written = Pos::new(d.line, d.col);
            let Some(at) = file.to_text(written) else {
                continue;
            };
            if file.range_in_source(Range::new(at, at)).0.start != written {
                continue;
            }
            let mut core = d.clone();
            core.line = at.line;
            core.col = at.col;
            let Some(w) = written_at(file.line(at.line), &core) else {
                continue;
            };
            let (range, mapped) = file.range_in_source(Range::new(
                Pos::new(at.line, w.name.0),
                Pos::new(at.line, w.name.1),
            ));
            if mapped != Some(Mapped::Exact) {
                continue;
            }
            for (i, s) in suggestions.iter().enumerate() {
                out.push(CodeAction {
                    kind: CodeActionKind::Replace { with: s.clone() },
                    diagnostic: Some(index),
                    edits: vec![Edit {
                        source: source.to_string(),
                        range,
                        text: s.clone(),
                    }],
                    preferred: i == 0,
                });
            }
        }
        out
    }

    fn suggestion_fixes(&mut self, source: &str, diagnostics: &[Diagnostic]) -> Vec<CodeAction> {
        let snap = self.snapshot();
        let Some(file) = snap.file_of(source) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (index, c) in diagnostics.iter().enumerate() {
            if c.module != file.module {
                continue;
            }
            if let Some(e) = crate::tooling::fix::missing_arms_edit(c, &file.text) {
                let count = c.arg_list("arms").map_or(0, <[String]>::len);
                let at = Range::new(Pos::new(e.line, e.col), Pos::new(e.line, e.col));
                out.push(CodeAction {
                    kind: CodeActionKind::AddMissingArms { count },
                    diagnostic: Some(index),
                    edits: vec![Edit {
                        source: file.name.clone(),
                        range: at,
                        text: e.insert,
                    }],
                    preferred: true,
                });
                continue;
            }
            if let Some(e) = crate::tooling::fix::edit_of(c, &file.text) {
                // `pub` goes into the file that declares what was used (`private_item`, `private_field`)
                let target = if e.module == file.module {
                    Some(file)
                } else {
                    snap.file_of_module(&e.module)
                        .filter(|t| crate::tooling::fix::pub_target_open(&t.text, e.line, e.col))
                };
                if let Some(target) = target {
                    let at =
                        Range::new(Pos::new(e.line, e.col), Pos::new(e.line, e.col + e.remove));
                    out.push(CodeAction {
                        kind: CodeActionKind::Fix {
                            code: c.code,
                            insert: e.insert.clone(),
                        },
                        diagnostic: Some(index),
                        edits: vec![Edit {
                            source: target.name.clone(),
                            range: at,
                            text: e.insert,
                        }],
                        preferred: c.code != crate::diag::DiagCode::DeprecatedSyntax,
                    });
                }
                continue;
            }
            let text = file.line(c.line);
            let Some(w) = written_at(text, c) else {
                continue;
            };
            let range =
                |from: u32, to: u32| Range::new(Pos::new(c.line, from), Pos::new(c.line, to));
            let replacements: Vec<(Range, String)> = match c.code {
                DiagCode::LegacyPathDot => c
                    .arg_str("suggestion")
                    .map(|s| (range(w.name.0, w.name.1), s.to_string()))
                    .into_iter()
                    .collect(),
                DiagCode::LegacyMathFunction => c
                    .arg_str("suggestion")
                    .and_then(|s| legacy_math_rewrite(text, w, s))
                    .map(|(from, to, s)| (range(from, to), s))
                    .into_iter()
                    .collect(),
                _ => c
                    .arg_list("suggestions")
                    .unwrap_or_default()
                    .iter()
                    .map(|s| (range(w.name.0, w.name.1), s.clone()))
                    .collect(),
            };
            for (i, (range, s)) in replacements.into_iter().enumerate() {
                out.push(CodeAction {
                    kind: CodeActionKind::Replace { with: s.clone() },
                    diagnostic: Some(index),
                    edits: vec![Edit {
                        source: file.name.clone(),
                        range,
                        text: s,
                    }],
                    preferred: i == 0,
                });
            }
        }
        out
    }

    fn id_actions(&mut self, source: &str, diagnostics: &[Diagnostic]) -> Vec<CodeAction> {
        self.snapshot();
        let snap = self.snapshot.as_ref().expect("built");
        let Some(file) = snap.file_of(source).filter(|f| f.is_module()) else {
            return Vec::new();
        };
        let sources = File::sources(&self.files);
        // A fixed seed from the contents of the modules: the same scripts always get the same IDs
        let seed = sources
            .iter()
            .filter(|s| s.kind.is_module())
            .flat_map(|s| s.name.bytes().chain(s.text.bytes()))
            .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
            });
        let Ok(plan) = plan_cached(
            &sources,
            &self.registry,
            &self.options,
            &mut IdRng::new(seed),
            self.cache.dialects(),
        ) else {
            return Vec::new();
        };
        let mine: Vec<&Insertion> = plan.iter().filter(|i| i.module == file.module).collect();
        if mine.is_empty() {
            return Vec::new();
        }
        let edits_of = |insertions: &[&Insertion]| -> Vec<Edit> {
            insertions
                .iter()
                .map(|i| {
                    let at = Pos::new(i.line, i.col);
                    Edit {
                        source: file.name.clone(),
                        range: Range::new(at, at),
                        text: i.text.clone(),
                    }
                })
                .collect()
        };
        let mut out = Vec::new();
        for (index, d) in diagnostics.iter().enumerate() {
            let missing = matches!(d.code, DiagCode::OnceWithoutId | DiagCode::MissingTextId);
            if !missing || d.module != file.module {
                continue;
            }
            let here: Vec<&Insertion> = mine.iter().copied().filter(|i| i.line == d.line).collect();
            if !here.is_empty() {
                out.push(CodeAction {
                    kind: CodeActionKind::AddId,
                    diagnostic: Some(index),
                    edits: edits_of(&here),
                    preferred: true,
                });
            }
        }
        out.push(CodeAction {
            kind: CodeActionKind::AddAllIds { count: mine.len() },
            diagnostic: None,
            edits: edits_of(&mine),
            preferred: false,
        });
        out
    }
}

/// A code action of a dialect's converter as an editor action on the file `source`.
#[cfg(feature = "unstable-dialect")]
fn dialect_action(
    source: &str,
    a: crate::dialect::Action,
    diagnostic: Option<usize>,
    preferred: bool,
) -> CodeAction {
    CodeAction {
        kind: CodeActionKind::Dialect { title: a.title },
        diagnostic,
        edits: a
            .edits
            .into_iter()
            .map(|e| Edit {
                source: source.to_string(),
                range: Range::new(Pos::new(e.line, e.col), Pos::new(e.line, e.end)),
                text: e.text,
            })
            .collect(),
        preferred,
    }
}

/// The rewrite of an old function of `math` into the new form `suggestion` (such as `a.min(b)`): the character columns
/// (1-based, end exclusive) to replace on `line` and the new text. A call `math::old(a, b)` becomes `a.new(b)`, with the
/// first argument in `( )` unless it is simple; a method call `x.old()` only has its name replaced. `None` for a call
/// that does not end on the line or whose argument count differs from the new form. A constant (`float::PI`) replaces
/// the whole call `math::pi()`.
fn legacy_math_rewrite(line: &str, w: Written, suggestion: &str) -> Option<(u32, u32, String)> {
    let (method, wanted) = match suggestion.split_once('.') {
        Some((_, method)) => {
            let (method, params) = method.split_once('(')?;
            let params = params.strip_suffix(')')?;
            (
                method,
                1 + params.split(',').filter(|p| !p.trim().is_empty()).count(),
            )
        }
        None => (suggestion, 0),
    };
    let chars: Vec<char> = line.chars().collect();
    let (from, to) = (w.name.0 as usize - 1, w.name.1 as usize - 1);
    if !chars[from..to].contains(&':') {
        return (wanted > 0).then(|| (w.name.0, w.name.1, method.to_string()));
    }
    let start = if from > 0 && chars[from - 1] == '@' {
        from - 1
    } else {
        from
    };
    let lines = [chars.clone()];
    let (calls, _) = scan_calls(&lines, &|callee| {
        callee == chars[start..to].iter().collect::<String>()
    });
    let call = calls.into_iter().find(|c| c.open == (0, to))?;
    let (_, close) = call.close?;
    if call.args.len() != wanted {
        return None;
    }
    if wanted == 0 {
        return Some((start as u32 + 1, close as u32 + 2, suggestion.to_string()));
    }
    let arg = |&((_, a), (_, b)): &((usize, usize), (usize, usize))| {
        chars[a..b].iter().collect::<String>()
    };
    let first = arg(&call.args[0]);
    let receiver = if is_simple_receiver(&first) {
        first
    } else {
        format!("({first})")
    };
    let rest: Vec<String> = call.args[1..].iter().map(arg).collect();
    Some((
        start as u32 + 1,
        close as u32 + 2,
        format!("{receiver}.{method}({})", rest.join(", ")),
    ))
}

/// Whether an expression can take `.method()` without `( )`: names, paths, non-negative number literals and string
/// literals, followed by calls and indexing.
fn is_simple_receiver(expr: &str) -> bool {
    let chars: Vec<char> = expr.chars().collect();
    let Some(&first) = chars.first() else {
        return false;
    };
    if first == '-' {
        return false;
    }
    let mut depth = 0usize;
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\'' if let Some(n) = crate::syntax::parser::char_literal_len(&chars, i) => {
                i += n;
                continue;
            }
            '"' => {
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
                if i >= chars.len() {
                    return false;
                }
            }
            '(' | '[' => depth += 1,
            ')' | ']' => match depth.checked_sub(1) {
                Some(d) => depth = d,
                None => return false,
            },
            c if depth == 0 && !(is_name_char(c) || c == '.' || c == ':') => return false,
            _ => {}
        }
        i += 1;
    }
    depth == 0
}
