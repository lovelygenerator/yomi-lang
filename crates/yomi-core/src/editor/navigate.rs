//! Queries on the workspace: definition, references, rename, highlight, outline, search of declarations.

use super::*;

impl Workspace {
    /// The declaration of the symbol at a position.
    pub fn definition(&mut self, source: &str, at: Pos) -> Option<Location> {
        let (module, line, col) = self.locate(source, at)?;
        let snap = self.snapshot();
        let id = match snap.analysis.symbol_at(&module, line, col) {
            Some(id) => id,
            // A method called on a value goes to the code that runs (through a delegating `impl`, the field's)
            None => {
                let text = snap.file_of(source)?.line(line).to_string();
                // A module on a path (`ch1` of `story::ch1::f()`) goes to the top of its file
                if let Some(prefix) = super::hover::path_prefix_at(&text, col)
                    && let Some(full) = self.module_at_path(&module, &prefix)
                {
                    let span = crate::tooling::analysis::Span {
                        line: 1,
                        col: 1,
                        len: 0,
                    };
                    return self.snapshot().location(&full, span);
                }
                let word = super::hover::dotted_word_at(&text, col)?;
                self.method_at(&module, line, col, &word)?.target
            }
        };
        let snap = self.snapshot();
        let s = &snap.analysis.symbols[id];
        snap.location(&s.module, s.span)
    }

    /// Where the symbol at a position is used (with `include_declaration`, the declaration too).
    pub fn references(
        &mut self,
        source: &str,
        at: Pos,
        include_declaration: bool,
    ) -> Vec<Location> {
        let Some((module, line, col)) = self.locate(source, at) else {
            return Vec::new();
        };
        let snap = self.snapshot();
        let Some(id) = snap.analysis.symbol_at(&module, line, col) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if include_declaration {
            let s = &snap.analysis.symbols[id];
            out.extend(snap.location(&s.module, s.span));
        }
        out.extend(
            snap.analysis
                .references_to(id)
                .filter_map(|r| snap.location(&r.module, r.span)),
        );
        out
    }

    /// The range of the name at a position, and the symbol it refers to.
    pub(super) fn name_at(
        &mut self,
        source: &str,
        at: Pos,
    ) -> Option<(usize, crate::tooling::analysis::Span, String)> {
        let (module, line, col) = self.locate(source, at)?;
        let snap = self.snapshot();
        let id = snap.analysis.symbol_at(&module, line, col)?;
        let span = snap
            .analysis
            .references
            .iter()
            .find(|r| r.module == module && r.span.contains(line, col))
            .map(|r| r.span)
            .unwrap_or(snap.analysis.symbols[id].span);
        Some((id, span, module))
    }

    /// The range that can be renamed (the token of the name).
    pub fn prepare_rename(&mut self, source: &str, at: Pos) -> Option<Range> {
        let (id, span, module) = self.name_at(source, at)?;
        let snap = self.snapshot();
        // An `impl` is named by its line (the keyword is not a name)
        if snap.analysis.symbols[id].kind == SymbolKind::Impl {
            return None;
        }
        match snap.location_mapped(&module, span)? {
            (l, None | Some(Mapped::Exact)) => Some(l.range),
            _ => None,
        }
    }

    /// Edits that rename the declaration of the name at a position and every use of it (in every script).
    pub fn rename(
        &mut self,
        source: &str,
        at: Pos,
        new_name: &str,
    ) -> Result<Vec<Edit>, RenameError> {
        let valid = new_name
            .chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
            && new_name.chars().all(is_name_char)
            && !is_reserved(new_name);
        if !valid {
            return Err(RenameError::InvalidName);
        }
        let (id, _, _) = self.name_at(source, at).ok_or(RenameError::NotAName)?;
        let snap = self.snapshot();
        let symbol = &snap.analysis.symbols[id];
        if symbol.kind == SymbolKind::Impl {
            return Err(RenameError::NotAName);
        }
        let mut spans = vec![(symbol.module.clone(), symbol.span)];
        spans.extend(
            snap.analysis
                .references_to(id)
                .map(|r| (r.module.clone(), r.span)),
        );
        let mut edits = Vec::new();
        for (module, span) in spans {
            match snap.location_mapped(&module, span) {
                Some((l, None | Some(Mapped::Exact))) => edits.push(Edit {
                    source: l.source,
                    range: l.range,
                    text: new_name.to_string(),
                }),
                // A dialect file's text would not be rewritten correctly
                Some(_) => return Err(RenameError::Dialect),
                None => {}
            }
        }
        Ok(edits)
    }

    /// Declarations and uses of the same name within the same file.
    pub fn highlights(&mut self, source: &str, at: Pos) -> Vec<Range> {
        let Some((id, _, module)) = self.name_at(source, at) else {
            return Vec::new();
        };
        let snap = self.snapshot();
        let symbol = &snap.analysis.symbols[id];
        let mut spans = Vec::new();
        if symbol.module == module {
            spans.push(symbol.span);
        }
        spans.extend(
            snap.analysis
                .references_to(id)
                .filter(|r| r.module == module)
                .map(|r| r.span),
        );
        spans
            .into_iter()
            .filter_map(|span| match snap.location_mapped(&module, span)? {
                (l, None | Some(Mapped::Exact | Mapped::Span)) => Some(l.range),
                _ => None,
            })
            .collect()
    }

    /// The tree of declarations of a script (variants and fields of types, and methods of traits and `impl`s, are children).
    pub fn outline(&mut self, source: &str) -> Vec<OutlineItem> {
        let snap = self.snapshot();
        let Some(file) = snap.file_of(source) else {
            return Vec::new();
        };
        let range_of = |s: &Symbol| snap.location(&s.module, s.span).map(|l| l.range);
        let mut out = Vec::new();
        for s in snap
            .analysis
            .symbols
            .iter()
            .filter(|s| s.module == file.module)
        {
            if !is_top_level(s.kind) {
                continue;
            }
            let Some(range) = range_of(s) else {
                continue;
            };
            let children: Vec<OutlineItem> = snap
                .analysis
                .symbols
                .iter()
                .filter(|c| {
                    c.module == s.module
                        && matches!(
                            c.kind,
                            SymbolKind::Variant | SymbolKind::Field | SymbolKind::Method
                        )
                        && c.container.as_deref() == Some(s.name.as_str())
                })
                .filter_map(|c| range_of(c).map(|r| outline_item(c, r, Vec::new())))
                .collect();
            out.push(outline_item(s, range, children));
        }
        out
    }

    /// Searches declarations across the whole workspace by part of the name (case-insensitive).
    pub fn workspace_symbols(&mut self, query: &str) -> Vec<WorkspaceSymbol> {
        let query = query.to_lowercase();
        let snap = self.snapshot();
        snap.analysis
            .symbols
            .iter()
            .filter(|s| is_top_level(s.kind) && s.name.to_lowercase().contains(&query))
            .filter_map(|s| {
                let location = snap.location(&s.module, s.span)?;
                Some(WorkspaceSymbol {
                    name: s.name.clone(),
                    kind: s.kind,
                    location,
                })
            })
            .collect()
    }
}

pub(super) fn is_top_level(kind: SymbolKind) -> bool {
    matches!(
        kind,
        SymbolKind::Label
            | SymbolKind::Fn
            | SymbolKind::Var
            | SymbolKind::Identity
            | SymbolKind::Struct
            | SymbolKind::Enum
            | SymbolKind::Trait
            | SymbolKind::Impl
    )
}

fn outline_item(s: &Symbol, range: Range, children: Vec<OutlineItem>) -> OutlineItem {
    OutlineItem {
        name: s.name.clone(),
        kind: s.kind,
        detail: s.detail.clone(),
        range,
        children,
    }
}
