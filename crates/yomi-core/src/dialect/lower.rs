//! Lowering dialect files and the dialect blocks inside other files.

use super::*;

/// Lowers the dialect file `module` with `converter::lower` (step 2 of 20.4). Problems go to `diags`.
pub(super) fn lower(
    program: &Program,
    registry: &Registry,
    (module, dialect, converter): (&str, &str, &str),
    text: &str,
    diags: &mut Vec<Diagnostic>,
    fixes: &mut Vec<ProblemFixes>,
) -> Option<Lowered> {
    let value = match call(
        program,
        registry,
        converter,
        "lower",
        vec![input(text, module)],
    ) {
        Ok(v) => v,
        Err(Call::Missing) => {
            diags.push(failed(module, dialect, "no_lower", ""));
            return None;
        }
        Err(Call::Failed(code)) => {
            diags.push(failed(module, dialect, "runtime_error", code));
            return None;
        }
    };
    let bad = |diags: &mut Vec<Diagnostic>| diags.push(failed(module, dialect, "bad_result", ""));
    let Value::Struct(s) = &value else {
        bad(diags);
        return None;
    };
    let (
        Some(Value::Str(core)),
        Some(Value::List(lines)),
        Some(Value::List(spans)),
        Some(Value::List(problems)),
    ) = (
        s.get("core"),
        s.get("lines"),
        s.get("spans"),
        s.get("problems"),
    )
    else {
        bad(diags);
        return None;
    };
    let rows = Rows::new(text);
    let dialect_lines = rows.len().max(1) as i64;
    let clamp = |n: i64, max: i64| if n < 1 || n > max { 1 } else { n };
    let mut lines_out = Vec::new();
    for v in lines.as_slice() {
        let Value::Int(n) = v else {
            bad(diags);
            return None;
        };
        lines_out.push(clamp(*n, dialect_lines));
    }
    let mut found = Vec::new();
    // Kept with the problems they fix: dropped with them when the result turns out bad
    let mut found_fixes = Vec::new();
    for p in problems.as_slice() {
        let Value::Struct(p) = p else {
            bad(diags);
            return None;
        };
        let (
            Some(Value::Int(line)),
            Some(Value::Int(col)),
            Some(Value::Str(message)),
            Some(severity),
        ) = (
            p.get("line"),
            p.get("col"),
            p.get("message"),
            read_severity(p),
        )
        else {
            bad(diags);
            return None;
        };
        let line = clamp(*line, dialect_lines) as u32;
        let row = rows.get(line);
        let col = scalar_col(row, clamp(*col, i64::from(u32::MAX)) as u32);
        if let Some(Value::List(list)) = p.get("fixes") {
            let actions = read_actions(list.as_slice(), &rows);
            if !actions.is_empty() {
                found_fixes.push(ProblemFixes {
                    line,
                    col,
                    message: message.as_str().to_string(),
                    actions,
                });
            }
        }
        found.push(Diagnostic {
            module: normalize_name(module),
            line,
            col,
            severity,
            code: match severity {
                Severity::Warning => DiagCode::DialectWarning,
                _ => DiagCode::DialectError,
            },
            args: vec![
                ("dialect", DiagArg::Str(dialect.to_string())),
                ("message", DiagArg::Str(message.as_str().to_string())),
            ],
        });
    }
    let core = core.as_str().to_string();
    if lines_out.len() != line_count(&core) {
        diags.push(failed(module, dialect, "lines_mismatch", ""));
        return None;
    }
    let core_lines = line_count(&core) as i64;
    let mut spans_out = Vec::new();
    for v in spans.as_slice() {
        let Value::Struct(sp) = v else {
            bad(diags);
            return None;
        };
        let mut n = [0i64; 6];
        for (i, f) in ["core_line", "core_col", "core_len", "line", "col", "len"]
            .iter()
            .enumerate()
        {
            let Some(Value::Int(v)) = sp.get(f) else {
                bad(diags);
                return None;
            };
            n[i] = *v;
        }
        let fits = |v: i64| (1..=i64::from(u32::MAX / 2)).contains(&v);
        if n.iter().all(|&v| fits(v)) && n[0] <= core_lines && n[3] <= dialect_lines {
            spans_out.push(SpanMap {
                core_line: n[0] as u32,
                core_col: n[1] as u32,
                core_len: n[2] as u32,
                line: n[3] as u32,
                col: n[4] as u32,
                len: n[5] as u32,
            });
        }
    }
    let errors = has_error(&found);
    diags.append(&mut found);
    fixes.append(&mut found_fixes);
    if errors {
        return None;
    }
    Some(Lowered {
        core,
        lines: lines_out,
        spans: spans_out,
        blocks: Vec::new(),
    })
}

/// Whether a diagnostic is an error.
fn has_error(diags: &[Diagnostic]) -> bool {
    diags.iter().any(|d| d.severity == Severity::Error)
}

/// Whether `d` is a problem that a converter reported.
pub(super) fn is_problem(d: &Diagnostic) -> bool {
    matches!(d.code, DiagCode::DialectError | DiagCode::DialectWarning)
}

/// Puts diagnostics in the order of the modules, then of positions.
pub(super) fn sort(diags: &mut [Diagnostic], names: &[String]) {
    diags.sort_by_key(|d| {
        (
            names
                .iter()
                .position(|n| *n == d.module)
                .unwrap_or(usize::MAX),
            d.line,
            d.col,
        )
    });
}

/// A closed block embedding in a dialect of a core language file (`spec/host/20-dialects.md` 20.9).
#[derive(Debug, Clone)]
pub(crate) struct Block {
    /// The index (0-based) of the `script` line.
    pub(super) head: usize,
    /// The index after the closing line.
    end: usize,
    /// The position of `script`.
    at: (u32, u32),
    /// The number of characters removed from the content's lines.
    pub(super) indent: u32,
    pub(super) dialect: String,
    /// The content without its indentation, as `lower` gets it.
    pub(super) content: String,
}

impl Block {
    /// The file line of the content's line `line` (both 1-based).
    pub(super) fn file_line(&self, line: u32) -> u32 {
        line + self.head as u32 + 1
    }

    /// Whether the file line `line` (1-based) is a line of the content, and its line in the content.
    #[cfg(feature = "editor")]
    pub(super) fn content_line(&self, line: u32) -> Option<u32> {
        let first = self.head as u32 + 2;
        (first..self.end as u32)
            .contains(&line)
            .then(|| line - first + 1)
    }
}

/// The closed block embeddings in a dialect of the core language file `text`.
pub(crate) fn blocks(text: &str) -> Vec<Block> {
    use crate::syntax::parser::embed::{Head, dedent, scan};
    let lines: Vec<&str> = text.split('\n').collect();
    let mut out = Vec::new();
    for e in scan(text, true).embeds {
        let (Head::Dialect(name, _), Some(_)) = (&e.kind, e.close) else {
            continue;
        };
        let pos = e.pos(&lines);
        let (content, indent) = dedent(&lines[e.content(lines.len())]);
        out.push(Block {
            head: e.head,
            end: e.end(lines.len()),
            at: (pos.line, pos.col),
            indent: indent as u32,
            dialect: name.clone(),
            content,
        });
    }
    out
}

/// The lines (1-based) of the closed block embeddings in a dialect of the core language file `text`, from the `script`
/// line to the closing line.
#[cfg(any(feature = "dev", feature = "editor"))]
pub(crate) fn block_lines(text: &str) -> Vec<core::ops::Range<u32>> {
    blocks(text)
        .iter()
        .map(|b| b.head as u32 + 1..b.end as u32 + 1)
        .collect()
}

/// Moves a diagnostic of `lower` on the content of `b` to the file: `dialect_failed` to `script`, a problem by the lines
/// before the content and the indentation removed.
pub(super) fn block_diag(b: &Block, d: &mut Diagnostic) {
    if is_problem(d) {
        d.line = b.file_line(d.line);
        d.col += b.indent;
    } else {
        (d.line, d.col) = b.at;
    }
}

/// The converter of the block `b` of the module `module`, or the diagnostic at its `script`.
pub(super) fn block_converter(
    module: &str,
    b: &Block,
    options: &CompileOptions,
) -> Result<String, Diagnostic> {
    converter_of(module, &b.dialect, options).map_err(|mut d| {
        (d.line, d.col) = b.at;
        d
    })
}

/// The core language file `text` with each block of `lowered` replaced by the lines of its lowering (none for a block
/// that could not be lowered), and how the lines map back (`spec/host/20-dialects.md` 20.9): a line outside the blocks
/// maps to itself as a whole.
pub(super) fn splice(text: &str, lowered: &[(&Block, Option<&Lowered>)]) -> Lowered {
    let rows: Vec<&str> = text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let line_total = line_count(text);
    let mut out = Lowered {
        core: String::new(),
        lines: Vec::new(),
        spans: Vec::new(),
        blocks: Vec::new(),
    };
    let push = |out: &mut Lowered, line: &str, from: u32| {
        out.core.push_str(line);
        out.core.push('\n');
        out.lines.push(i64::from(from));
    };
    let mut i = 0;
    while i < line_total {
        let Some((b, l)) = lowered.iter().find(|(b, _)| b.head == i) else {
            let row = rows[i];
            push(&mut out, row, i as u32 + 1);
            let width = crate::text::graphemes(row).count() as u32;
            if width > 0 {
                out.spans.push(SpanMap {
                    core_line: out.lines.len() as u32,
                    core_col: 1,
                    core_len: width,
                    line: i as u32 + 1,
                    col: 1,
                    len: width,
                });
            }
            i += 1;
            continue;
        };
        if let Some(l) = l {
            let base = out.lines.len() as u32;
            for (k, row) in l.core.lines().enumerate() {
                let from = l.lines.get(k).map_or(1, |&n| n as u32);
                push(&mut out, row, b.file_line(from));
            }
            out.spans.extend(l.spans.iter().map(|s| SpanMap {
                core_line: s.core_line + base,
                line: b.file_line(s.line),
                col: s.col + b.indent,
                ..*s
            }));
            out.blocks.push(base + 1..out.lines.len() as u32 + 1);
        }
        i = b.end;
    }
    out
}

/// Whether a lowering writes a block embedding (which it cannot: `bad_result`).
pub(super) fn embeds_in(core: &str) -> bool {
    !crate::syntax::parser::embed::scan(core, true)
        .embeds
        .is_empty()
}

/// Compiles modules that include dialect files (`spec/host/20-dialects.md` 20.4). `modules` and `options` are the
/// output of `prepare`. The results of steps 1 and 2 are taken from `cache` when their inputs are the same. When step 3
/// fails, `failed_sites` gets the lines that can have stable IDs, by the index in `modules` and at their places in the files.
pub(crate) fn compile(
    modules: &[(&str, &str)],
    registry: &Registry,
    options: &CompileOptions,
    cache: &mut DialectCache,
    failed_sites: &mut Vec<IdSite>,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let names: Vec<String> = modules.iter().map(|(m, _)| normalize_name(m)).collect();
    let mut diags = Vec::new();
    // The dialect files that can be lowered: (index, dialect, converter)
    let mut files: Vec<(usize, &str, String)> = Vec::new();
    for (m, dialect) in &options.dialect_files {
        let m = normalize_name(m);
        let Some(i) = names.iter().position(|n| *n == m) else {
            continue;
        };
        match converter_of(&m, dialect, options) {
            Ok(c) if names.contains(&c) => files.push((i, dialect.as_str(), c)),
            Ok(_) => diags.push(failed(&m, dialect, "converter_not_found", "")),
            Err(d) => diags.push(d),
        }
    }
    // The core language files with block embeddings: (index, its blocks with their converters)
    let mut hosts: Vec<(usize, Vec<(Block, String)>)> = Vec::new();
    for m in &options.embed_files {
        let m = normalize_name(m);
        let Some(i) = names.iter().position(|n| *n == m) else {
            continue;
        };
        let mut found = Vec::new();
        for b in blocks(modules[i].1) {
            match block_converter(&m, &b, options) {
                Ok(c) if names.contains(&c) => found.push((b, c)),
                Ok(_) => {
                    let mut d = failed(&m, &b.dialect, "converter_not_found", "");
                    block_diag(&b, &mut d);
                    diags.push(d);
                }
                Err(d) => diags.push(d),
            }
        }
        hosts.push((i, found));
    }
    let mut converters: Vec<(&str, &str)> = Vec::new();
    let used = files.iter().map(|(_, d, c)| (*d, c.as_str())).chain(
        hosts
            .iter()
            .flat_map(|(_, bs)| bs.iter().map(|(b, c)| (b.dialect.as_str(), c.as_str()))),
    );
    for (d, c) in used {
        if !converters.iter().any(|(_, c2)| *c2 == c) {
            converters.push((d, c));
        }
    }
    let mut lowered: Vec<Option<Lowered>> = (0..modules.len()).map(|_| None).collect();
    let (mut warnings, converter_only) = if converters.is_empty() {
        (Vec::new(), vec![false; modules.len()])
    } else {
        let step1 = cache
            .converters(modules, registry, options, &converters)
            .and_then(|(entry, keep)| {
                let warnings = match &entry.result {
                    Ok((_, w)) => w.clone(),
                    Err(d) => return Err(d.clone()),
                };
                Ok((entry, warnings, keep))
            });
        let (entry, warnings, keep) = match step1 {
            Ok(found) => found,
            Err(mut d) => {
                d.append(&mut diags);
                sort(&mut d, &names);
                return Err(d);
            }
        };
        for (i, dialect, converter) in &files {
            lowered[*i] = entry.lower(
                registry,
                (&names[*i], dialect, converter),
                modules[*i].1,
                &mut diags,
            );
        }
        for (i, bs) in &hosts {
            lowered[*i] = entry.lower_host(
                registry,
                &names[*i],
                modules[*i].1,
                bs,
                &mut diags,
                None,
                true,
            );
        }
        (warnings, keep)
    };
    if has_error(&diags) {
        warnings.retain(|d| d.severity == Severity::Warning);
        warnings.append(&mut diags);
        sort(&mut warnings, &names);
        return Err(warnings);
    }
    let lowered_modules: Vec<(&str, &str)> = modules
        .iter()
        .zip(&lowered)
        .map(|((m, s), l)| (*m, l.as_ref().map_or(*s, |l| l.core.as_str())))
        .collect();
    // Step 3 leaves out the modules compiled only for the converters, unless another module uses them
    let used = reach(
        &lowered_modules,
        &names,
        (0..modules.len()).filter(|i| !converter_only[*i]),
        |_| true,
    );
    let left_out = |i: usize| converter_only[i] && !used[i];
    let kept: Vec<usize> = (0..modules.len()).filter(|&i| !left_out(i)).collect();
    let final_modules: Vec<(&str, &str)> = kept.iter().map(|&i| lowered_modules[i]).collect();
    // Their warnings come from step 1
    warnings.retain(|d| {
        d.severity == Severity::Warning
            && names
                .iter()
                .position(|n| *n == d.module)
                .is_some_and(left_out)
    });
    // The warnings of the converters are already at their places in the files
    warnings.append(&mut diags);
    let mut opts = options.clone();
    opts.dialect_files.clear();
    opts.embed_files.clear();
    opts.lowered_lines = names
        .iter()
        .zip(&lowered)
        .filter_map(|(m, l)| Some((m.clone(), l.as_ref()?.blocks.clone())))
        .collect();
    opts.source_kinds
        .retain(|(m, k)| *k != SourceKind::Dialect && final_modules.iter().any(|(f, _)| f == m));
    let remap = |diags: &mut Vec<Diagnostic>| {
        for d in diags.iter_mut() {
            let Some(i) = names.iter().position(|n| *n == d.module) else {
                continue;
            };
            if let Some(l) = &lowered[i] {
                let ((line, col), _, _) =
                    l.dialect_range(modules[i].1, (d.line, d.col), (d.line, d.col));
                d.line = line;
                d.col = col;
            }
        }
        // One place of a dialect file can become several core lines, each with the same mistake
        let mut seen: Vec<Diagnostic> = Vec::new();
        diags.retain(|d| {
            let from_dialect = names
                .iter()
                .position(|n| *n == d.module)
                .is_some_and(|i| lowered[i].is_some());
            if !from_dialect {
                return true;
            }
            let first = !seen.contains(d);
            if first {
                seen.push(d.clone());
            }
            first
        });
    };
    let mut merge = |mut diags: Vec<Diagnostic>| {
        remap(&mut diags);
        if !warnings.is_empty() {
            diags.append(&mut warnings);
            // Stable: the order inside a module stays the compiler's
            diags.sort_by_key(|d| {
                names
                    .iter()
                    .position(|n| *n == d.module)
                    .unwrap_or(usize::MAX)
            });
        }
        diags
    };
    let result = crate::compile::compile_modules_cached(
        &final_modules,
        registry,
        &opts,
        &mut DialectCache::default(),
        failed_sites,
    );
    match result {
        Ok((mut program, w)) => {
            positions::put_back(&mut program, |module| {
                let i = names.iter().position(|n| n == module)?;
                Some((lowered[i].as_ref()?, modules[i].1))
            });
            Ok((program, merge(w)))
        }
        Err(d) => {
            // The sources of packages are after the modules
            failed_sites.retain(|s| (s.module as usize) < kept.len());
            for s in failed_sites {
                let i = kept[s.module as usize];
                s.module = i as u32;
                if let Some(l) = &lowered[i] {
                    ((s.line, s.col), _, _) =
                        l.dialect_range(modules[i].1, (s.line, s.col), (s.line, s.col));
                }
            }
            Err(merge(d))
        }
    }
}
