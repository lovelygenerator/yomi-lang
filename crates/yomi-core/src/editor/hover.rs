//! Queries on the workspace: hover.

use super::*;
use crate::TypeKind;

impl Workspace {
    /// The description of the name at a position, in Markdown.
    pub fn hover(&mut self, source: &str, at: Pos) -> Option<String> {
        let (module, line, col) = self.locate(source, at)?;
        let sym = {
            let snap = self.snapshot();
            snap.analysis
                .symbol_at(&module, line, col)
                .map(|id| snap.analysis.symbols[id].clone())
        };
        let doc = sym.map(|sym| {
            let mut text = code_block(&sym.detail);
            text.push_str(&self.doc_comment_of(&sym));
            text.push_str(&self.package_source_doc(&sym));
            text
        });
        doc.or_else(|| self.describe_literal(source, line, col))
            .or_else(|| self.describe_host_variant(&module, line, col))
            .or_else(|| {
                let file = self.snapshot.as_ref()?.file_of(source)?;
                let prefix = path_prefix_at(file.line(line), col)?;
                let full = self.module_at_path(&module, &prefix)?;
                self.describe_module(&full)
            })
            .or_else(|| {
                let file = self.snapshot.as_ref()?.file_of(source)?;
                let word = dotted_word_at(file.line(line), col)?;
                self.describe_reexport(&module, &word)
                    .or_else(|| self.describe_module(&word))
                    .or_else(|| self.describe_package_source_item(&word))
                    .or_else(|| self.describe_word(&word))
                    .or_else(|| self.describe_builtin_method(&module, line, &word))
                    .or_else(|| self.describe_method(&module, line, col, &word))
            })
    }

    /// A method of a type declared in the scripts called on a value (`w.describe()`). For a delegating `impl`, says
    /// so, with the description of the method that runs.
    fn describe_method(&mut self, module: &str, line: u32, col: u32, word: &str) -> Option<String> {
        let found = self.method_at(module, line, col, word)?;
        let symbols = &self.snapshot().analysis.symbols;
        let shown = symbols.get(found.shown)?.clone();
        let target = symbols.get(found.target)?.clone();
        let mut text = code_block(&shown.detail);
        text.push_str(&self.doc_comment_of(&shown));
        if let Some(by) = &found.delegated {
            text.push_str(&format!("\n\nPassed on by `{by}`."));
            if found.target != found.shown {
                text.push_str(&self.doc_comment_of(&target));
            }
        }
        Some(text)
    }

    /// The doc comment (`///` lines) right above the declaration of a symbol, after an empty line (empty without one).
    fn doc_comment_of(&mut self, sym: &crate::tooling::analysis::Symbol) -> String {
        let snap = self.snapshot();
        let Some(file) = snap.file_of_module(&sym.module) else {
            return String::new();
        };
        let mut lines = Vec::new();
        let mut contracts = Vec::new();
        let mut no = sym.span.line;
        while no > 1 {
            no -= 1;
            let t = file.line(no).trim();
            // Attributes (`#[test]`) can stand between the comment and the declaration
            if t.starts_with("#[") {
                if t.starts_with("#[requires(") || t.starts_with("#[ensures(") {
                    contracts.push(t.to_string());
                }
                continue;
            }
            match doc_line(t, "///") {
                Some(d) => lines.push(d),
                None => break,
            }
        }
        lines.reverse();
        contracts.reverse();
        let mut text = deprecated_text(sym);
        text.push_str(&doc_text(&lines));
        if !contracts.is_empty() {
            text.push_str("\n\n**Contract**\n\n");
            text.push_str(&code_block(&contracts.join("\n")));
        }
        text
    }

    /// A name that a module passes on with `pub use`, written with that module (`facade::f` for `pub use inner::f`), or
    /// a name `use` brought into this module: the declaration, and what it is where it is declared.
    fn describe_reexport(&mut self, module: &str, word: &str) -> Option<String> {
        let word = word.trim_matches([':', '.']);
        let snap = self.snapshot();
        let a = &snap.analysis;
        let (b, shown) = match word.rsplit_once("::") {
            Some((m, name)) => a
                .brought
                .iter()
                .find(|b| {
                    b.reexport
                        && b.name == name
                        && (b.module == m || completion::last_segment(&b.module) == m)
                })
                .map(|b| (b, b.module.clone()))?,
            None => a
                .brought
                .iter()
                .find(|b| b.module == module && b.name == word)
                .map(|b| (b, b.module.clone()))?,
        };
        let s = a.symbols.get(b.symbol)?.clone();
        let mut text = code_block(&s.detail);
        text.push_str("\n\n");
        if word.contains("::") {
            text.push_str(&completion::reexport_doc(&shown, &b.name, &s));
        } else {
            text.push_str(&format!(
                "Brought in by `use {}`: `{}::{}`.",
                b.origin, s.module, s.name
            ));
        }
        text.push_str(&self.doc_comment_of(&s));
        Some(text)
    }

    /// A module named by `word` (`story::ch1`), with its doc comment (the `//!` lines at the top of its file).
    fn describe_module(&mut self, word: &str) -> Option<String> {
        let word = word.trim_matches([':', '.']);
        let snap = self.snapshot();
        let file = snap
            .files
            .iter()
            .find(|f| f.is_module() && f.module == word)?;
        let mut lines = Vec::new();
        for l in file.text.lines() {
            let t = l.trim();
            if t.is_empty() && lines.is_empty() {
                continue;
            }
            match doc_line(t, "//!") {
                Some(d) => lines.push(d),
                None => break,
            }
        }
        let mut text = code_block(&format!("mod {word}"));
        text.push_str(&doc_text(&lines));
        Some(text)
    }

    /// The description of a variant of a registered `enum` written alone where the compiler expected that `enum`.
    fn describe_host_variant(&mut self, module: &str, line: u32, col: u32) -> Option<String> {
        let snap = self.snapshot();
        let file = snap.files.iter().find(|f| f.module == module)?;
        let text = file.line(line);
        let (hint, word) = snap.variant_hints.iter().find_map(|h| {
            if h.module != module || h.line != line || col < h.col {
                return None;
            }
            let word: String = text
                .chars()
                .skip(h.col as usize - 1)
                .take_while(|c| crate::is_name_char(*c))
                .collect();
            (col <= h.col + word.chars().count() as u32).then_some((h, word))
        })?;
        let base = hint.ty.split('<').next().unwrap_or(&hint.ty).to_string();
        let t = crate::value::find_type(self.registry.types(), &base)?;
        let TypeKind::Enum { variants } = &t.kind else {
            return None;
        };
        variants.iter().find(|v| *v.name == *word)?;
        #[cfg_attr(not(feature = "reference"), allow(unused_mut))]
        let mut text = code_block(&format!("{base}::{word}"));
        #[cfg(feature = "reference")]
        if let Some(doc) = self
            .registry
            .reference()
            .and_then(|r| r.ty(&self.registry, &base))
            .and_then(|d| d.variants.get(word.as_str()).cloned())
        {
            text.push_str("\n\n");
            text.push_str(&doc);
        }
        if let Some(doc) = self.registry.type_doc(&base) {
            text.push_str(&format!("\n\n`{base}`: {doc}"));
        }
        Some(text)
    }

    /// The signature, description and examples of a built-in method called as `path.name`.
    fn describe_builtin_method(&mut self, module: &str, line: u32, word: &str) -> Option<String> {
        let (path, name) = word.rsplit_once('.')?;
        let ty = self.type_of_path(module, line, path)?;
        let base = super::completion::base_type(&ty);
        let (_, sig) = crate::compile::builtin_methods::BUILTIN_METHODS
            .iter()
            .find(|(t, _)| *t == base)?
            .1
            .iter()
            .find(|(n, _)| *n == name)?;
        #[cfg_attr(not(feature = "reference"), allow(unused_mut))]
        let mut text = code_block(&format!("{base}.{name}{sig}"));
        #[cfg(feature = "reference")]
        if let Some(d) = self.registry.reference().and_then(|r| r.method(base, name)) {
            if !d.doc.is_empty() {
                text.push_str("\n\n");
                text.push_str(&d.doc);
            }
            for e in &d.examples {
                text.push_str(&format!("\n\n{}", code_block(e.trim_end())));
            }
        }
        Some(text)
    }

    /// The description of a built-in method in the reference texts given to the registry.
    #[cfg_attr(not(feature = "reference"), allow(unused_variables))]
    pub(super) fn builtin_method_doc(&self, ty: &str, name: &str) -> Option<String> {
        #[cfg(feature = "reference")]
        if let Some(d) = self.registry.reference().and_then(|r| r.method(ty, name)) {
            return Some(d.doc).filter(|d| !d.is_empty());
        }
        None
    }

    /// Descriptions of registry commands, variables and reserved words.
    pub(super) fn describe_word(&self, word: &str) -> Option<String> {
        let word = word.strip_prefix('@').unwrap_or(word);
        if let Some(c) = self
            .registry
            .commands()
            .into_iter()
            .find(|c| c.name == word || c.aliases.iter().any(|a| a == word))
        {
            let mut text = code_block(&command_signature(&c));
            if let Some(doc) = &c.doc {
                text.push_str("\n\n");
                text.push_str(doc);
            }
            text.push_str(&self.examples_of(&c.name));
            return Some(text);
        }
        if let Some(t) = crate::value::find_type(self.registry.types(), word) {
            let kind = match t.kind {
                TypeKind::Struct { .. } => "struct",
                TypeKind::Enum { .. } => "enum",
            };
            let mut text = code_block(&format!("{kind} {}", t.name));
            if let Some(doc) = self.registry.type_doc(&t.name) {
                text.push_str("\n\n");
                text.push_str(doc);
            }
            text.push_str(&self.parts_of(t));
            if let TypeKind::Struct { fields } = &t.kind {
                let ranges: Vec<String> = fields
                    .iter()
                    .filter_map(|(n, ty)| {
                        let r = self.registry.field_range_of(&t.name, n)?;
                        Some(format!("- `{n}: {} in {r}`", ty.name()))
                    })
                    .collect();
                if !ranges.is_empty() {
                    text.push_str("\n\n");
                    text.push_str(&ranges.join("\n"));
                }
            }
            return Some(text);
        }
        if let Some(v) = self.registry.vars().iter().find(|v| v.name == word) {
            let mut text = code_block(&format!("var {}: {}", v.name, v.ty.name()));
            if let Some(doc) = self.registry.var_doc(&v.name) {
                text.push_str("\n\n");
                text.push_str(doc);
            }
            return Some(text);
        }
        if let Some(k) = KEYWORDS.iter().find(|k| k.word == word) {
            return Some(code_block(&format!(
                "{} ({})",
                k.word,
                keyword_kind_name(k.kind)
            )));
        }
        None
    }
}

/// The name joined with `::` or `.` (including one with `@`) at `col` (1-based) in the line.
/// The words of a `::` path up to the end of the word at `col`, when more words follow (`story::ch1` on `ch1` of
/// `story::ch1::f()`).
pub(super) fn path_prefix_at(line: &str, col: u32) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    let at = (col as usize).saturating_sub(1).min(chars.len());
    let part = |c: char| is_name_char(c) || c == ':';
    let start = (0..at)
        .rev()
        .take_while(|&i| part(chars[i]))
        .last()
        .unwrap_or(at);
    let end = (at..chars.len())
        .take_while(|&i| is_name_char(chars[i]))
        .last()
        .map(|i| i + 1)?;
    let more = chars.get(end) == Some(&':') && chars.get(end + 1) == Some(&':');
    (more && start < end).then(|| chars[start..end].iter().collect())
}

pub(super) fn dotted_word_at(line: &str, col: u32) -> Option<String> {
    let chars: Vec<char> = line.chars().collect();
    let at = (col as usize).saturating_sub(1).min(chars.len());
    let part = |c: char| is_name_char(c) || c == '.' || c == ':' || c == '@';
    let start = (0..at)
        .rev()
        .take_while(|&i| part(chars[i]))
        .last()
        .unwrap_or(at);
    let end = (at..chars.len())
        .take_while(|&i| part(chars[i]))
        .last()
        .map_or(at, |i| i + 1);
    (start < end).then(|| chars[start..end].iter().collect())
}

/// The text of a doc comment line (`/// text` with `marker` `///`, `//! text` with `//!`), without one space after it.
fn doc_line<'t>(t: &'t str, marker: &str) -> Option<&'t str> {
    let rest = t.strip_prefix(marker)?;
    // `////` is an ordinary comment, as in Rust
    if marker == "///" && rest.starts_with('/') {
        return None;
    }
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

/// The lines of a doc comment as Markdown under the description (empty without lines).
fn doc_text(lines: &[&str]) -> String {
    let body = lines.join("\n");
    if body.trim().is_empty() {
        String::new()
    } else {
        format!("\n\n{}", body.trim_end())
    }
}

pub(super) fn code_block(text: &str) -> String {
    format!("```yomi\n{text}\n```")
}

impl Workspace {
    /// The examples of a command from the reference texts, as code blocks (empty without them).
    #[cfg_attr(not(feature = "reference"), allow(unused_variables))]
    fn examples_of(&self, name: &str) -> String {
        #[cfg(feature = "reference")]
        if let Some(d) = self
            .registry
            .reference()
            .and_then(|r| r.command(&self.registry, name))
        {
            return d
                .examples
                .iter()
                .map(|e| format!("\n\n{}", code_block(e.trim_end())))
                .collect();
        }
        String::new()
    }

    /// The descriptions of the fields or variants of a registered type, as a list (empty without them).
    #[cfg_attr(not(feature = "reference"), allow(unused_variables))]
    fn parts_of(&self, t: &crate::TypeDecl) -> String {
        #[cfg(feature = "reference")]
        if let Some(d) = self
            .registry
            .reference()
            .and_then(|r| r.ty(&self.registry, &t.name))
        {
            let names: Vec<&str> = match &t.kind {
                TypeKind::Struct { fields } => fields.iter().map(|(n, _)| n.as_ref()).collect(),
                TypeKind::Enum { variants } => variants.iter().map(|v| v.name.as_ref()).collect(),
            };
            let docs = match t.kind {
                TypeKind::Struct { .. } => &d.fields,
                TypeKind::Enum { .. } => &d.variants,
            };
            let lines: Vec<String> = names
                .iter()
                .filter_map(|n| docs.get(*n).map(|doc| format!("- `{n}`: {doc}")))
                .collect();
            if !lines.is_empty() {
                return format!("\n\n{}", lines.join("\n"));
            }
        }
        String::new()
    }

    /// A public item of a package source written with its package (`shop::total`): its declaration, then the
    /// description and examples of the reference texts.
    fn describe_package_source_item(&self, word: &str) -> Option<String> {
        use crate::tooling::analysis::SymbolKind;
        let (qualifier, name) = word.rsplit_once("::")?;
        let package = qualifier.rsplit("::").next()?;
        self.registry
            .package_sources()
            .filter(|(_, p, _)| p == package)
            .find_map(|(path, _, src)| {
                let analysis =
                    crate::tooling::analysis::analyze(&[Source::new(SourceKind::Core, &path, src)]);
                let sym = analysis.symbols.iter().find(|s| {
                    s.name == name
                        && !s.private
                        && s.container.is_none()
                        && matches!(
                            s.kind,
                            SymbolKind::Fn
                                | SymbolKind::Label
                                | SymbolKind::Var
                                | SymbolKind::Struct
                                | SymbolKind::Enum
                        )
                })?;
                let mut text = code_block(&sym.detail);
                text.push_str(&self.package_source_doc(sym));
                Some(text)
            })
    }

    /// The description and examples of a function, label, constant or type written in a package source (empty for
    /// other symbols or without reference texts).
    #[cfg_attr(not(feature = "reference"), allow(unused_variables))]
    fn package_source_doc(&self, sym: &crate::tooling::analysis::Symbol) -> String {
        #[cfg(feature = "reference")]
        {
            use crate::tooling::analysis::SymbolKind;
            let Some(r) = self.registry.reference() else {
                return String::new();
            };
            let Some(package) = self.registry.packages().find(|p| {
                let path = match &p.namespace {
                    Some(ns) => format!("{ns}::{}", p.name),
                    None => p.name.clone(),
                };
                p.source.is_some() && path == sym.module
            }) else {
                return String::new();
            };
            let key = format!("{}::{}", package.name, sym.name);
            let d = match sym.kind {
                SymbolKind::Fn | SymbolKind::Label => r.command(&self.registry, &key),
                SymbolKind::Var => r.constant(&key),
                SymbolKind::Struct | SymbolKind::Enum => r.ty(&self.registry, &key),
                _ => None,
            };
            if let Some(d) = d {
                let mut text = String::new();
                if !d.doc.is_empty() {
                    text.push_str("\n\n");
                    text.push_str(&d.doc);
                }
                for e in &d.examples {
                    text.push_str(&format!("\n\n{}", code_block(e.trim_end())));
                }
                return text;
            }
        }
        String::new()
    }
}

/// The `#[deprecated]` of a symbol, as a paragraph (empty without one).
fn deprecated_text(sym: &crate::tooling::analysis::Symbol) -> String {
    let Some(d) = &sym.deprecated else {
        return String::new();
    };
    let mut text = String::from("\n\n**Deprecated**");
    if let Some(since) = &d.since {
        text.push_str(&format!(" (since {since})"));
    }
    if let Some(note) = &d.note {
        text.push_str(&format!(": {note}"));
    }
    text
}
