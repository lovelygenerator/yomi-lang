//! The cache for editors: compiled converters and lowered files.

use super::*;

/// The kind of a [`Candidate`] (`dialect::CompletionKind`).
#[cfg(feature = "editor")]
#[derive(Clone, Copy)]
pub(crate) enum CandidateKind {
    Keyword,
    Name,
    Value,
    Snippet,
}

/// The number of compiled sets of converters a [`DialectCache`] keeps.
pub(super) const CONVERTERS_KEPT: usize = 4;

/// The number of lowered files, and of highlighted files, kept for each compiled set of converters.
pub(super) const FILES_KEPT: usize = 32;

/// Results of steps 1 and 2 of `spec/host/20-dialects.md` 20.4 kept between calls (for hosts that compile the same
/// converters many times: editors, [`crate::ProgramCache`]). The compiled converters are kept while the modules they are
/// compiled from, the options and the registry are the same, and each lowered file while its text is also the same.
#[derive(Debug, Default)]
pub(crate) struct DialectCache {
    /// The most recently used first.
    pub(super) entries: Vec<ConverterEntry>,
}

/// Converters compiled from the same modules, and what was found with them.
#[derive(Debug)]
pub(crate) struct ConverterEntry {
    revision: u64,
    /// The modules compiled (name, text).
    modules: Vec<(String, String)>,
    options: CompileOptions,
    pub(super) result: Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>>,
    /// The most recently used first.
    pub(super) lowered: Vec<LoweredEntry>,
    /// Highlighted files (converter, module, text, ranges). The most recently used first.
    tokens: Vec<(String, String, String, Vec<DialectToken>)>,
}

/// A dialect file given to `lower`, and what it gave.
#[derive(Debug)]
pub(super) struct LoweredEntry {
    module: String,
    dialect: String,
    converter: String,
    text: String,
    result: Option<Lowered>,
    diags: Vec<Diagnostic>,
    /// The fixes of its problems. Only the editor reads them; compiling collects them on the same pass.
    #[cfg_attr(not(feature = "editor"), allow(dead_code))]
    fixes: Vec<ProblemFixes>,
}

/// Moves the entry at `at` to the front.
pub(super) fn to_front<T>(list: &mut [T], at: usize) {
    list[..=at].rotate_right(1);
}

impl DialectCache {
    /// The converters `converters` (dialect, module) compiled with the modules they reach (step 1), and which of
    /// `modules` those are. `modules` and `options` are the output of `prepare`. `Err` with `dialect_cycle` when they
    /// reach a dialect file.
    pub(super) fn converters(
        &mut self,
        modules: &[(&str, &str)],
        registry: &Registry,
        options: &CompileOptions,
        converters: &[(&str, &str)],
    ) -> Result<(&mut ConverterEntry, Vec<bool>), Vec<Diagnostic>> {
        let (picked, keep) = pick_converters(modules, options, converters)?;
        let opts = picked_options(&picked, options);
        let found = self.entries.iter().position(|e| {
            e.revision == registry.revision()
                && e.options == opts
                && e.modules.len() == picked.len()
                && e.modules
                    .iter()
                    .zip(&picked)
                    .all(|((m, t), (m2, t2))| m == m2 && t == t2)
        });
        match found {
            Some(at) => to_front(&mut self.entries, at),
            None => {
                let compile = |r| crate::compile::compile_modules_with_options(&picked, r, &opts);
                let mut result = compile(registry);
                if registry.dialect_registry.is_some()
                    && let Ok((program, _)) = &mut result
                {
                    // The program that runs must come from the registry that runs it
                    match compile(registry.for_dialects()) {
                        Ok((p, _)) => *program = p,
                        Err(d) => result = Err(d),
                    }
                }
                self.entries.insert(
                    0,
                    ConverterEntry {
                        revision: registry.revision(),
                        modules: picked
                            .iter()
                            .map(|(m, t)| (m.to_string(), t.to_string()))
                            .collect(),
                        options: opts,
                        result,
                        lowered: Vec::new(),
                        tokens: Vec::new(),
                    },
                );
                self.entries.truncate(CONVERTERS_KEPT);
            }
        }
        Ok((&mut self.entries[0], keep))
    }

    /// The compiled converter of the dialect file `name` among `sources`: (its compiled converters, converter, text).
    /// `Ok(None)` when it is not a dialect file; `Err` when its dialect cannot be used or its converter does not compile.
    #[expect(clippy::type_complexity)]
    fn converter_of_file<'s>(
        &mut self,
        sources: &'s [Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
    ) -> Result<Option<(&mut ConverterEntry, String, String, String, &'s str)>, Vec<Diagnostic>>
    {
        let Some((module, dialect, text, converter)) = target(sources, options, name)? else {
            return Ok(None);
        };
        let (modules, opts) = prepare(sources, options);
        let one = [(dialect.as_str(), converter.as_str())];
        let entry = match self.covering(&modules, registry, &opts, &one)? {
            Some(at) => {
                to_front(&mut self.entries, at);
                &mut self.entries[0]
            }
            None => self.converters(&modules, registry, &opts, &one)?.0,
        };
        if let Err(d) = &entry.result {
            return Err(d.clone());
        }
        Ok(Some((entry, module, dialect, converter, text)))
    }

    /// A kept set of converters that compiled and holds the modules that `converters` reach, unchanged (such as the set
    /// [`compile`] compiles for all the dialect files), so that calling one converter does not compile it again alone.
    fn covering(
        &self,
        modules: &[(&str, &str)],
        registry: &Registry,
        options: &CompileOptions,
        converters: &[(&str, &str)],
    ) -> Result<Option<usize>, Vec<Diagnostic>> {
        let (picked, _) = pick_converters(modules, options, converters)?;
        let opts = picked_options(&picked, options);
        Ok(self.entries.iter().position(|e| {
            e.revision == registry.revision()
                && e.result.is_ok()
                && e.options.entry_labels == opts.entry_labels
                && e.options.require_text_ids == opts.require_text_ids
                && opts
                    .source_kinds
                    .iter()
                    .all(|k| e.options.source_kinds.contains(k))
                && picked
                    .iter()
                    .all(|(m, t)| e.modules.iter().any(|(m2, t2)| m == m2 && t == t2))
        }))
    }

    /// [`format_dialect`] with the converters kept.
    pub(crate) fn format(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
    ) -> Result<Option<String>, Vec<Diagnostic>> {
        let Some((entry, module, dialect, converter, text)) =
            self.converter_of_file(sources, registry, options, name)?
        else {
            return Ok(None);
        };
        let Some(result) = entry.call(registry, &converter, "format", (text, &module)) else {
            return Ok(None);
        };
        match result {
            Ok(Value::Option(OptionValue(Some(v)))) => match &*v {
                Value::Str(s) => Ok(Some(s.as_str().to_string())),
                _ => Ok(None),
            },
            Ok(_) => Ok(None),
            Err(Call::Missing) => Ok(None),
            Err(Call::Failed(code)) => Err(vec![failed(&module, &dialect, "runtime_error", code)]),
        }
    }

    /// The contents of the block embeddings in a dialect of the core language file `name` formatted by their converters'
    /// `format` (`spec/host/20-dialects.md` 20.9): (the index of the `script` line, the formatted content). The blocks
    /// whose dialect cannot be used, whose converters do not compile, or whose `format` is missing, returns `None` or
    /// stops with a runtime error are left out.
    #[cfg(feature = "fmt")]
    pub(crate) fn embed_formats(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
    ) -> Vec<(usize, String)> {
        let Ok(Some((entry, _, blocks))) = self.host_entry(sources, registry, options, name) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (b, converter) in &blocks {
            if let Some(Ok(Value::Option(OptionValue(Some(v))))) =
                entry.call(registry, converter, "format", (&b.content, name))
                && let Value::Str(t) = &*v
            {
                out.push((b.head, t.as_str().to_string()));
            }
        }
        out
    }

    /// [`lower_dialect`] with the converters kept.
    pub(crate) fn lower_raw(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
    ) -> Result<Option<DialectLowered>, Vec<Diagnostic>> {
        if let Some(found) = self.lower_host_raw(sources, registry, options, name) {
            return found;
        }
        let Some((entry, module, dialect, converter, text)) =
            self.converter_of_file(sources, registry, options, name)?
        else {
            return Ok(None);
        };
        let Some(result) = entry.call(registry, &converter, "lower", (text, &module)) else {
            return Ok(None);
        };
        match result {
            Ok(v) => match read_lowered(&v) {
                Some(l) => Ok(Some(l)),
                None => Err(vec![failed(&module, &dialect, "bad_result", "")]),
            },
            Err(Call::Missing) => Err(vec![failed(&module, &dialect, "no_lower", "")]),
            Err(Call::Failed(code)) => Err(vec![failed(&module, &dialect, "runtime_error", code)]),
        }
    }

    /// [`dialect_tokens`] with the converters, and the ranges of the same text, kept.
    pub(crate) fn tokens(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
    ) -> Vec<DialectToken> {
        if let Ok(Some((entry, _, blocks))) = self.host_entry(sources, registry, options, name) {
            let mut out = Vec::new();
            for (b, converter) in &blocks {
                out.extend(
                    entry
                        .tokens_of(registry, converter, (&b.content, name))
                        .into_iter()
                        .map(|t| DialectToken {
                            line: b.file_line(t.line),
                            col: t.col + b.indent,
                            ..t
                        }),
                );
            }
            return out;
        }
        let Ok(Some((entry, _, _, converter, text))) =
            self.converter_of_file(sources, registry, options, name)
        else {
            return Vec::new();
        };
        entry.tokens_of(registry, &converter, (text, name))
    }

    /// [`lower_dialect`] of a core language file with block embeddings in a dialect: the file with the blocks replaced by
    /// their lowering (`spec/host/20-dialects.md` 20.9). `None` when `name` is not such a file.
    fn lower_host_raw(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
    ) -> Option<Result<Option<DialectLowered>, Vec<Diagnostic>>> {
        let s = sources
            .iter()
            .find(|s| s.name == name && s.kind == SourceKind::Core)?;
        let (modules, opts) = prepare(sources, options);
        if !opts.embed_files.iter().any(|m| *m == *s.name) {
            return None;
        }
        let module = normalize_name(&s.name);
        // A dialect that cannot be used is an error, as when compiling
        let mut errors = Vec::new();
        for b in blocks(s.text) {
            match block_converter(&module, &b, &opts) {
                Ok(c) if modules.iter().any(|(m, _)| normalize_name(m) == c) => {}
                Ok(_) => {
                    let mut d = failed(&module, &b.dialect, "converter_not_found", "");
                    block_diag(&b, &mut d);
                    errors.push(d);
                }
                Err(d) => errors.push(d),
            }
        }
        if !errors.is_empty() {
            return Some(Err(errors));
        }
        let (entry, _, blocks) = match self.host_entry(sources, registry, options, name) {
            Ok(Some(found)) => found,
            Ok(None) => return None,
            Err(d) => return Some(Err(d)),
        };
        let (mut diags, mut fixes) = (Vec::new(), Vec::new());
        let lowered = entry.lower_host(
            registry,
            &module,
            s.text,
            &blocks,
            &mut diags,
            Some(&mut fixes),
            false,
        )?;
        let (problems, failures): (Vec<Diagnostic>, Vec<Diagnostic>) =
            diags.into_iter().partition(is_problem);
        if !failures.is_empty() {
            return Some(Err(failures));
        }
        let rows = Rows::new(s.text);
        let g = |line: u32, col: u32| i64::from(grapheme_col(rows.get(line), col));
        Some(Ok(Some(DialectLowered {
            core: lowered.core,
            lines: lowered.lines,
            spans: lowered
                .spans
                .iter()
                .map(|sp| DialectSpan {
                    core_line: i64::from(sp.core_line),
                    core_col: i64::from(sp.core_col),
                    core_len: i64::from(sp.core_len),
                    line: i64::from(sp.line),
                    col: i64::from(sp.col),
                    len: i64::from(sp.len),
                })
                .collect(),
            problems: problems
                .iter()
                .map(|d| DialectProblem {
                    line: i64::from(d.line),
                    col: g(d.line, d.col),
                    message: d.arg_str("message").unwrap_or("").to_string(),
                    severity: d.severity,
                    fixes: fixes
                        .iter()
                        .find(|p| p.line == d.line && p.col == d.col)
                        .map(|p| {
                            p.actions
                                .iter()
                                .map(|a| DialectFix {
                                    title: a.title.clone(),
                                    edits: a
                                        .edits
                                        .iter()
                                        .map(|e| {
                                            let col = g(e.line, e.col);
                                            DialectEdit {
                                                line: i64::from(e.line),
                                                col,
                                                len: g(e.line, e.end) - col,
                                                text: e.text.clone(),
                                            }
                                        })
                                        .collect(),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect(),
        })))
    }

    /// The core language file `name` among `sources` with block embeddings in a dialect, and its compiled converters:
    /// (the converters, index in `sources`, the blocks with their converters). `Ok(None)` when it is not such a file;
    /// `Err` when the converters do not compile. The blocks whose dialect cannot be used are left out.
    #[expect(clippy::type_complexity)]
    fn host_entry(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
    ) -> Result<Option<(&mut ConverterEntry, usize, Vec<(Block, String)>)>, Vec<Diagnostic>> {
        let Some(i) = sources
            .iter()
            .position(|s| s.name == name && s.kind == SourceKind::Core)
        else {
            return Ok(None);
        };
        let (modules, opts) = prepare(sources, options);
        let blocks = host_blocks(&sources[i], &modules, &opts);
        if blocks.is_empty() {
            return Ok(None);
        }
        let mut converters: Vec<(&str, &str)> = Vec::new();
        for (b, c) in &blocks {
            if !converters.iter().any(|(_, c2)| c2 == c) {
                converters.push((&b.dialect, c));
            }
        }
        match self.covering(&modules, registry, &opts, &converters)? {
            Some(at) => to_front(&mut self.entries, at),
            None => {
                self.converters(&modules, registry, &opts, &converters)?;
            }
        }
        let entry = &mut self.entries[0];
        match &entry.result {
            Ok(_) => Ok(Some((entry, i, blocks))),
            Err(d) => Err(d.clone()),
        }
    }

    /// The dialect files among `sources` whose converter is one of the modules: (index in `sources`, dialect, converter).
    #[cfg(feature = "editor")]
    fn files<'s>(
        sources: &'s [Source<'_>],
        modules: &[(&str, &str)],
        options: &CompileOptions,
    ) -> Vec<(usize, &'s str, String)> {
        let mut out = Vec::new();
        for (i, s) in sources.iter().enumerate() {
            let Some(d) = s.dialect_name() else { continue };
            if let Ok(c) = converter_of(&s.name, d, options)
                && modules.iter().any(|(m, _)| normalize_name(m) == c)
            {
                out.push((i, d, c));
            }
        }
        out
    }

    /// The core language files among `sources` with block embeddings in a dialect, with their blocks whose converter
    /// is one of the modules: (index in `sources`, the blocks with their converters).
    #[cfg(feature = "editor")]
    fn hosts(
        sources: &[Source<'_>],
        modules: &[(&str, &str)],
        options: &CompileOptions,
    ) -> Vec<(usize, Vec<(Block, String)>)> {
        sources
            .iter()
            .enumerate()
            .map(|(i, s)| (i, host_blocks(s, modules, options)))
            .filter(|(_, b)| !b.is_empty())
            .collect()
    }

    /// The compiled converters of every dialect file and block embedding (the same set as [`compile`] compiles), if
    /// they compile.
    #[cfg(feature = "editor")]
    fn all_converters(
        &mut self,
        modules: &[(&str, &str)],
        registry: &Registry,
        options: &CompileOptions,
        files: &[(usize, &str, String)],
        hosts: &[(usize, Vec<(Block, String)>)],
    ) -> Option<&mut ConverterEntry> {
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
        let (entry, _) = self
            .converters(modules, registry, options, &converters)
            .ok()?;
        entry.result.is_ok().then_some(entry)
    }

    /// The dialect files among `sources` lowered to the core language, by index in `sources` (`None` for other sources
    /// and the files that cannot be lowered; `spec/host/20-dialects.md` 20.4a).
    #[cfg(feature = "editor")]
    pub(crate) fn lower(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
    ) -> Vec<Option<Lowered>> {
        let mut out: Vec<Option<Lowered>> = sources.iter().map(|_| None).collect();
        let (modules, opts) = prepare(sources, options);
        let files = Self::files(sources, &modules, &opts);
        let hosts = Self::hosts(sources, &modules, &opts);
        if files.is_empty() && hosts.is_empty() {
            return out;
        }
        let Some(entry) = self.all_converters(&modules, registry, &opts, &files, &hosts) else {
            return out;
        };
        for (i, dialect, converter) in &files {
            out[*i] = entry.lower(
                registry,
                (&normalize_name(&sources[*i].name), dialect, converter),
                sources[*i].text,
                &mut Vec::new(),
            );
        }
        for (i, blocks) in &hosts {
            let module = normalize_name(&sources[*i].name);
            out[*i] = entry.lower_host(
                registry,
                &module,
                sources[*i].text,
                blocks,
                &mut Vec::new(),
                None,
                false,
            );
        }
        out
    }

    /// The core language file `name` among `sources` with block embeddings and its compiled converters (the same set as
    /// [`compile`] compiles): (the converters, index in `sources`, its blocks with their converters).
    #[cfg(feature = "editor")]
    #[expect(clippy::type_complexity)]
    fn editor_host(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
    ) -> Option<(&mut ConverterEntry, usize, Vec<(Block, String)>)> {
        let (modules, opts) = prepare(sources, options);
        let files = Self::files(sources, &modules, &opts);
        let hosts = Self::hosts(sources, &modules, &opts);
        let (i, blocks) = hosts
            .iter()
            .find(|(i, _)| sources[*i].name == name)?
            .clone();
        let entry = self.all_converters(&modules, registry, &opts, &files, &hosts)?;
        Some((entry, i, blocks))
    }

    /// The dialect file `name` among `sources` and its compiled converters (the same set as [`compile`] compiles): (the
    /// converters, index in `sources`, dialect, converter). `None` when it is not a dialect file or the converters do not
    /// compile.
    #[cfg(feature = "editor")]
    fn editor_file(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
    ) -> Option<(&mut ConverterEntry, usize, String, String)> {
        let (modules, opts) = prepare(sources, options);
        let files = Self::files(sources, &modules, &opts);
        let (i, dialect, converter) = files.iter().find(|(i, _, _)| sources[*i].name == name)?;
        let (i, dialect, converter) = (*i, dialect.to_string(), converter.clone());
        let hosts = Self::hosts(sources, &modules, &opts);
        let entry = self.all_converters(&modules, registry, &opts, &files, &hosts)?;
        Some((entry, i, dialect, converter))
    }

    /// The fixes of the problems that `lower` found in the dialect file `name` among `sources` (`dialect::Problem.fixes`;
    /// `spec/host/20-dialects.md` 20.4a).
    #[cfg(feature = "editor")]
    pub(crate) fn problem_fixes(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
    ) -> Vec<ProblemFixes> {
        if let Some((entry, i, blocks)) = self.editor_host(sources, registry, options, name) {
            let mut fixes = Vec::new();
            let module = normalize_name(&sources[i].name);
            entry.lower_host(
                registry,
                &module,
                sources[i].text,
                &blocks,
                &mut Vec::new(),
                Some(&mut fixes),
                false,
            );
            return fixes;
        }
        let Some((entry, i, dialect, converter)) =
            self.editor_file(sources, registry, options, name)
        else {
            return Vec::new();
        };
        entry
            .lowered_entry(
                registry,
                (&normalize_name(&sources[i].name), &dialect, &converter),
                sources[i].text,
            )
            .map(|e| e.fixes.clone())
            .unwrap_or_default()
    }

    /// Calls the converter's `fn f(input: dialect::Input, line: int, col: int)` at `(line, col)` (column in Unicode scalar values) of
    /// the dialect file `name` among `sources`: (what it returned, the file's text). `None` when it is not a dialect file
    /// or the converters do not compile.
    #[cfg(feature = "editor")]
    /// In a core language file with block embeddings, the function is called with the content of the block at `line`,
    /// at the position in the content, and the block is returned too (`None` outside the blocks).
    fn call_at(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
        (line, col): (u32, u32),
        f: &str,
    ) -> Option<(Result<Value, Call>, String, Option<Block>)> {
        if let Some((entry, _, blocks)) = self.editor_host(sources, registry, options, name) {
            let (b, converter) = blocks
                .into_iter()
                .find(|(b, _)| b.content_line(line).is_some())?;
            let at = b.content_line(line)?;
            let col = col.saturating_sub(b.indent).max(1);
            let args = vec![
                input(&b.content, name),
                Value::Int(i64::from(at)),
                Value::Int(i64::from(grapheme_col(line_of(&b.content, at), col))),
            ];
            let found = call(entry.program()?, registry, &converter, f, args);
            return Some((found, b.content.clone(), Some(b)));
        }
        let (entry, i, _, converter) = self.editor_file(sources, registry, options, name)?;
        let text = sources[i].text;
        let args = vec![
            input(text, name),
            Value::Int(i64::from(line)),
            Value::Int(i64::from(grapheme_col(line_of(text, line), col))),
        ];
        Some((
            call(entry.program()?, registry, &converter, f, args),
            text.to_string(),
            None,
        ))
    }

    /// The actions of the converter's `fn actions(input: dialect::Input, line: int, col: int) -> list<dialect::Action>` at `(line,
    /// col)` (column in Unicode scalar values) of the dialect file `name` among `sources`. Empty when it is not a dialect
    /// file, the converters do not compile, or `actions` is missing or stops with a runtime error.
    #[cfg(feature = "editor")]
    pub(crate) fn actions(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
        (line, col): (u32, u32),
    ) -> Vec<Action> {
        match self.call_at(sources, registry, options, name, (line, col), "actions") {
            Some((Ok(Value::List(list)), text, block)) => {
                let found = read_actions(list.as_slice(), &Rows::new(&text));
                match block {
                    Some(b) => found.iter().map(|a| a.moved(&b)).collect(),
                    None => found,
                }
            }
            _ => Vec::new(),
        }
    }

    /// The candidates of the converter's `fn complete(input: dialect::Input, line: int, col: int) -> list<dialect::Completion>` at
    /// `(line, col)` (column in Unicode scalar values) of the dialect file `name` among `sources`. Empty when it is not a
    /// dialect file, the converters do not compile, or `complete` is missing or stops with a runtime error.
    #[cfg(feature = "editor")]
    pub(crate) fn complete(
        &mut self,
        sources: &[Source<'_>],
        registry: &Registry,
        options: &CompileOptions,
        name: &str,
        (line, col): (u32, u32),
    ) -> Vec<Candidate> {
        let Some((Ok(Value::List(list)), _, _)) =
            self.call_at(sources, registry, options, name, (line, col), "complete")
        else {
            return Vec::new();
        };
        let mut out: Vec<Candidate> = Vec::new();
        for v in list.as_slice() {
            let Value::Struct(c) = v else { continue };
            let (Some(Value::Str(label)), Some(Value::Enum(kind)), Some(Value::Str(detail))) =
                (c.get("label"), c.get("kind"), c.get("detail"))
            else {
                continue;
            };
            let kind = match kind.variant().rsplit("::").next().unwrap_or("") {
                "Keyword" => CandidateKind::Keyword,
                "Name" => CandidateKind::Name,
                "Value" => CandidateKind::Value,
                "Snippet" => CandidateKind::Snippet,
                _ => continue,
            };
            let label = label.as_str().to_string();
            if label.is_empty() || out.iter().any(|o| o.label == label) {
                continue;
            }
            let detail = detail.as_str();
            out.push(Candidate {
                label,
                kind,
                detail: (!detail.is_empty()).then(|| detail.to_string()),
            });
        }
        out
    }
}

/// The block embeddings in a dialect of the core language file `s` whose converter is one of the modules.
pub(super) fn host_blocks(
    s: &Source<'_>,
    modules: &[(&str, &str)],
    options: &CompileOptions,
) -> Vec<(Block, String)> {
    if s.kind != SourceKind::Core || !options.embed_files.iter().any(|m| *m == *s.name) {
        return Vec::new();
    }
    blocks(s.text)
        .into_iter()
        .filter_map(|b| {
            let c = block_converter(&s.name, &b, options).ok()?;
            modules
                .iter()
                .any(|(m, _)| normalize_name(m) == c)
                .then_some((b, c))
        })
        .collect()
}

impl ConverterEntry {
    /// The ranges of `converter::tokens` for `text` of `module`, or those kept for the same converter, module and text.
    fn tokens_of(
        &mut self,
        registry: &Registry,
        converter: &str,
        (text, module): (&str, &str),
    ) -> Vec<DialectToken> {
        if let Some(at) = self
            .tokens
            .iter()
            .position(|(c, m, t, _)| *c == converter && m == module && t == text)
        {
            to_front(&mut self.tokens, at);
            return self.tokens[0].3.clone();
        }
        let found = match self.call(registry, converter, "tokens", (text, module)) {
            Some(Ok(Value::List(list))) => read_tokens(list.as_slice(), text),
            _ => Vec::new(),
        };
        self.tokens.insert(
            0,
            (
                converter.to_string(),
                module.to_string(),
                text.to_string(),
                found.clone(),
            ),
        );
        self.tokens.truncate(FILES_KEPT);
        found
    }

    /// The block embeddings `blocks` (with their converters) of the core language file `module` (text `text`) lowered and
    /// spliced into it (step 2 of `spec/host/20-dialects.md` 20.9). Diagnostics go to `diags` and the fixes of problems
    /// to `fixes`, both moved to the file. With `strict`, `None` when a block cannot be lowered; otherwise such a block is
    /// replaced by nothing.
    #[expect(clippy::too_many_arguments)]
    pub(super) fn lower_host(
        &mut self,
        registry: &Registry,
        module: &str,
        text: &str,
        blocks: &[(Block, String)],
        diags: &mut Vec<Diagnostic>,
        mut fixes: Option<&mut Vec<ProblemFixes>>,
        strict: bool,
    ) -> Option<Lowered> {
        let mut results = Vec::new();
        let mut ok = true;
        for (b, converter) in blocks {
            let e = self.lowered_entry(registry, (module, &b.dialect, converter), &b.content)?;
            let mut found = e.diags.clone();
            let mut result = e.result.clone();
            if let Some(fixes) = fixes.as_deref_mut() {
                fixes.extend(e.fixes.iter().map(|p| ProblemFixes {
                    line: b.file_line(p.line),
                    col: p.col + b.indent,
                    message: p.message.clone(),
                    actions: p.actions.iter().map(|a| a.moved(b)).collect(),
                }));
            }
            if result.as_ref().is_some_and(|l| embeds_in(&l.core)) {
                found.push(failed(module, &b.dialect, "bad_result", ""));
                result = None;
            }
            for d in &mut found {
                block_diag(b, d);
            }
            ok &= result.is_some();
            diags.append(&mut found);
            results.push(result);
        }
        if strict && !ok {
            return None;
        }
        let pairs: Vec<(&Block, Option<&Lowered>)> = blocks
            .iter()
            .zip(&results)
            .map(|((b, _), l)| (b, l.as_ref()))
            .collect();
        Some(splice(text, &pairs))
    }

    /// The compiled converters, if they compile.
    fn program(&self) -> Option<&Program> {
        self.result.as_ref().ok().map(|(p, _)| p)
    }

    /// Calls the converter's `fn f(input: dialect::Input)` with `text` of `module`. `None` when the converters do not compile.
    fn call(
        &self,
        registry: &Registry,
        converter: &str,
        f: &str,
        (text, module): (&str, &str),
    ) -> Option<Result<Value, Call>> {
        Some(call(
            self.program()?,
            registry,
            converter,
            f,
            vec![input(text, module)],
        ))
    }

    /// The dialect file `module` lowered with `converter::lower` (step 2), or the result kept for the same file and
    /// text. Problems go to `diags`.
    pub(super) fn lower(
        &mut self,
        registry: &Registry,
        key: (&str, &str, &str),
        text: &str,
        diags: &mut Vec<Diagnostic>,
    ) -> Option<Lowered> {
        let e = self.lowered_entry(registry, key, text)?;
        diags.extend(e.diags.iter().cloned());
        e.result.clone()
    }

    /// What `converter::lower` gave for the dialect file `module` (lowered now, or kept for the same file and text).
    /// `None` when the converters do not compile.
    fn lowered_entry(
        &mut self,
        registry: &Registry,
        (module, dialect, converter): (&str, &str, &str),
        text: &str,
    ) -> Option<&LoweredEntry> {
        let found = self.lowered.iter().position(|e| {
            e.module == module && e.dialect == dialect && e.converter == converter && e.text == text
        });
        if let Some(at) = found {
            to_front(&mut self.lowered, at);
        } else {
            let program = self.program()?;
            let (mut found, mut fixes) = (Vec::new(), Vec::new());
            let result = lower(
                program,
                registry,
                (module, dialect, converter),
                text,
                &mut found,
                &mut fixes,
            );
            self.lowered.insert(
                0,
                LoweredEntry {
                    module: module.to_string(),
                    dialect: dialect.to_string(),
                    converter: converter.to_string(),
                    text: text.to_string(),
                    result,
                    diags: found,
                    fixes,
                },
            );
            self.lowered.truncate(FILES_KEPT);
        }
        self.lowered.first()
    }
}
