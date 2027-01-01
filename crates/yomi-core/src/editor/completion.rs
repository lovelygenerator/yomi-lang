//! Queries on the workspace: completion.

use super::*;

impl Workspace {
    /// Completion candidates of the core language (in a dialect file, at the position in the core source).
    pub(super) fn core_completion(&mut self, source: &str, at: Pos) -> Vec<CompletionItem> {
        let Some((module, line, col)) = self.locate(source, at) else {
            return Vec::new();
        };
        let (prefix, migrations): (String, bool) = {
            let file = self.snapshot().file_of(source).expect("found");
            (
                file.line(line).chars().take(col as usize - 1).collect(),
                file.kind == SourceKind::Migrations,
            )
        };
        if migrations {
            return self.migration_names(&prefix);
        }
        if let Some(items) = self.literal_candidates(source, line, col) {
            return items;
        }
        match context(&prefix) {
            Context::Command => self.commands(None),
            Context::Label => self.labels(&module),
            Context::Import => self.import_targets(&module),
            Context::Member(q) => self.typed_members(&module, line, &q),
            Context::Path(q) => self.path_members(&module, &q),
            Context::Call(name) => self.call_result_members(&module, &name),
            Context::Plain => {
                let mut items = self.plain(&module, line);
                items.extend(self.receiver_methods(&module, line, col));
                items.extend(self.omitted(&module, line, col));
                items.extend(self.bare_variants(&module, line, &prefix));
                items
            }
        }
    }

    /// In the save migration file: after `vN::`, the module paths of the frozen schema `vN`; after `vN::path::`, its
    /// variables and types; after `path::`, those of the script module `path`.
    fn migration_names(&mut self, prefix: &str) -> Vec<CompletionItem> {
        let start = prefix
            .char_indices()
            .rev()
            .find(|&(_, c)| !(is_name_char(c) || c == ':' || c == '.'))
            .map_or(0, |(i, c)| i + c.len_utf8());
        let token = &prefix[start..];
        let (schema, rest) = match token.split_once("::") {
            Some((v, rest))
                if v.len() > 1
                    && v.starts_with('v')
                    && v[1..].bytes().all(|b| b.is_ascii_digit()) =>
            {
                (Some(format!("schema/{v}")), rest)
            }
            _ => (None, token),
        };
        let snap = self.snapshot();
        let Some((path, _)) = rest.rsplit_once("::") else {
            let Some(schema) = schema else {
                return Vec::new();
            };
            let mut paths: Vec<String> = snap
                .analysis
                .symbols
                .iter()
                .filter(|s| s.module == schema && s.kind == SymbolKind::Var)
                .filter_map(|s| s.container.clone())
                .chain(
                    snap.analysis
                        .symbols
                        .iter()
                        .filter(|s| {
                            s.module == schema
                                && matches!(s.kind, SymbolKind::Struct | SymbolKind::Enum)
                        })
                        .filter_map(|s| s.container.clone()),
                )
                .collect();
            paths.sort();
            paths.dedup();
            return paths
                .into_iter()
                .map(|p| item(p, CompletionKind::Module, None))
                .collect();
        };
        let wanted = |s: &&Symbol| {
            matches!(
                s.kind,
                SymbolKind::Var | SymbolKind::Struct | SymbolKind::Enum
            )
        };
        snap.analysis
            .symbols
            .iter()
            .filter(wanted)
            .filter(|s| match &schema {
                Some(m) => s.module == *m && s.container.as_deref() == Some(path),
                None => s.module == path && s.container.is_none(),
            })
            .map(|s| symbol_item(s.name.clone(), s))
            .collect()
    }

    /// Inside a collecting block: the functions and constants of the module of its element type, which can be written
    /// without `module.` (the innermost collecting block decides; function blocks inside keep it).
    pub(super) fn omitted(&mut self, module: &str, line: u32, col: u32) -> Vec<CompletionItem> {
        match self.omit_module(module, line, col) {
            Some(m) => self.names_without_module(module, &m),
            None => Vec::new(),
        }
    }

    /// Inside a receiver block: the methods of the receiver's type, which can be called without the receiver (the innermost
    /// receiver block decides; blocks inside keep it). Built-in methods are not among them.
    fn receiver_methods(&mut self, module: &str, line: u32, col: u32) -> Vec<CompletionItem> {
        let ty = {
            let snap = self.snapshot();
            snap.analysis
                .blocks_at(module, line, col)
                .into_iter()
                .rev()
                .find_map(|b| {
                    snap.receivers
                        .iter()
                        .find(|r| r.module == module && r.line == b.line && r.col == b.col)
                })
                .map(|r| r.ty.clone())
        };
        let Some(ty) = ty else {
            return Vec::new();
        };
        let base = base_type(&ty).to_string();
        let builtin: &[(&str, &str)] = crate::compile::builtin_methods::BUILTIN_METHODS
            .iter()
            .find(|(t, _)| *t == base)
            .map_or(&[], |(_, ms)| *ms);
        self.members_of_type(module, ty)
            .into_iter()
            .filter(|i| {
                i.kind == CompletionKind::Method && !builtin.iter().any(|(m, _)| *m == i.label)
            })
            .collect()
    }

    /// The module whose names can be written without `module.` at the position: that of the innermost collecting block
    /// around it, as the compiler decided it.
    fn omit_module(&mut self, module: &str, line: u32, col: u32) -> Option<String> {
        let snap = self.snapshot();
        snap.analysis
            .blocks_at(module, line, col)
            .into_iter()
            .rev()
            .find_map(|b| {
                snap.blocks
                    .iter()
                    .find(|c| c.module == module && c.line == b.line && c.col == b.col)
            })
            .and_then(|c| c.omit.clone())
    }

    /// Where nothing is written yet: the `enum` the compiler expects at the position, found by compiling the sources again
    /// with a name put there.
    fn hint_at_placeholder(
        &mut self,
        module: &str,
        line: u32,
        col: u32,
    ) -> Option<(String, Option<String>)> {
        const PLACEHOLDER: &str = "yomi_completion_";
        self.snapshot();
        let snap = self.snapshot.as_ref()?;
        let i = snap.files.iter().position(|f| f.module == module)?;
        let file = &snap.files[i];
        let mut at = 0;
        for (n, l) in file.text.split_inclusive('\n').enumerate() {
            if n + 1 == line as usize {
                at += l
                    .char_indices()
                    .nth(col as usize - 1)
                    .map_or(l.trim_end_matches(['\n', '\r']).len(), |(b, _)| b);
                break;
            }
            at += l.len();
        }
        let mut text = file.text.clone();
        text.insert_str(at, PLACEHOLDER);
        let mut sources = File::sources(&snap.files);
        sources[i].text = &text;
        crate::infer(&sources, &self.registry)
            .variant_hints
            .into_iter()
            .find(|h| h.module == module && h.line == line && h.col == col)
            .map(|h| (h.ty, h.qualify))
    }

    /// The variants of the `enum` the compiler expected where the name being written starts: by name alone, or with the
    /// type in a pattern of a core language file.
    fn bare_variants(&mut self, module: &str, line: u32, prefix: &str) -> Vec<CompletionItem> {
        let written = prefix
            .chars()
            .rev()
            .take_while(|c| is_name_char(*c))
            .count();
        let start = (prefix.chars().count() - written + 1) as u32;
        let ty = if written == 0 {
            self.hint_at_placeholder(module, line, start)
        } else {
            self.snapshot()
                .variant_hints
                .iter()
                .find(|h| h.module == module && h.line == line && h.col == start)
                .map(|h| (h.ty.clone(), h.qualify.clone()))
        };
        let Some((ty, qualify)) = ty else {
            return Vec::new();
        };
        let base = ty.split('<').next().unwrap_or(&ty);
        // The enums of the registry are not declared in a module
        let Some((ty_module, ty_name)) = script_type(&self.registry, base) else {
            return Vec::new();
        };
        let snap = self.snapshot();
        snap.analysis
            .symbols
            .iter()
            .filter(|s| {
                s.kind == SymbolKind::Variant
                    && s.module == ty_module
                    && s.container.as_deref() == Some(ty_name)
            })
            .map(|s| match &qualify {
                Some(q) => symbol_item(format!("{q}::{}", s.name), s),
                None => symbol_item(s.name.clone(), s),
            })
            .collect()
    }

    /// The `use` paths of the packages whose names modules can have (`sketch::gfx`).
    pub(super) fn package_paths(&self) -> Vec<String> {
        self.registry.shared_package_paths()
    }

    /// The query commands of the package `m`, or the `fn` and `const` of the module `m` (not this one).
    fn names_without_module(&mut self, module: &str, m: &str) -> Vec<CompletionItem> {
        let packages = self.package_paths();
        let snap = self.snapshot();
        let (home, _) = type_home(snap, &packages, module, &format!("{m}::"));
        let own = snap.file_of_module(&home).is_some();
        if !own && self.registry.packages().any(|p| p.name == m) {
            let queries: Vec<String> = self
                .registry
                .commands()
                .into_iter()
                .filter(|c| c.kind == crate::CommandKind::Query)
                .map(|c| c.name)
                .collect();
            let mut items: Vec<CompletionItem> = self
                .commands(Some(m))
                .into_iter()
                .filter(|i| queries.contains(&format!("{m}::{}", i.label)))
                .collect();
            items.extend(self.package_source_items(m));
            return items;
        }
        let snap = self.snapshot();
        snap.analysis
            .symbols
            .iter()
            .filter(|s| {
                s.module != module
                    && (s.module == home || (!own && last_segment(&s.module) == m))
                    && !is_private(s, module)
                    && (s.kind == SymbolKind::Fn
                        || (s.kind == SymbolKind::Var
                            && s.detail.trim_start_matches("pub ").starts_with("const ")))
            })
            .map(|s| symbol_item(s.name.clone(), s))
            .collect()
    }

    /// The `pub` `fn` and `const` of the source of the package `m` (its `pub(crate)` ones are for the package itself).
    fn package_source_items(&self, m: &str) -> Vec<CompletionItem> {
        let mut items: Vec<CompletionItem> = Vec::new();
        let own: Vec<(String, String)> = self
            .registry
            .package_sources()
            .filter(|(_, name, _)| name == m)
            .map(|(path, _, src)| (path, src.to_string()))
            .collect();
        for (path, src) in own {
            let analysis =
                crate::tooling::analysis::analyze(&[Source::new(SourceKind::Core, &path, &src)]);
            for sym in &analysis.symbols {
                let public = !sym.private && sym.container.is_none();
                let wanted = sym.kind == SymbolKind::Fn
                    || (sym.kind == SymbolKind::Var
                        && sym.detail.trim_start_matches("pub ").starts_with("const "));
                if public && wanted && !items.iter().any(|i| i.label == sym.name) {
                    items.push(symbol_item(sym.name.clone(), sym));
                }
            }
        }
        items
    }

    pub(super) fn commands(&self, package: Option<&str>) -> Vec<CompletionItem> {
        self.registry
            .commands()
            .into_iter()
            .filter(|c| !c.internal)
            .filter_map(|c| {
                let label = match package {
                    Some(p) => c.name.strip_prefix(&format!("{p}::"))?.to_string(),
                    None => c.name.clone(),
                };
                Some(CompletionItem {
                    documentation: c.doc.clone(),
                    ..item(label, CompletionKind::Fn, Some(command_signature(&c)))
                })
            })
            .collect()
    }

    pub(super) fn labels(&mut self, module: &str) -> Vec<CompletionItem> {
        let snap = self.snapshot();
        snap.analysis
            .symbols
            .iter()
            .filter(|s| {
                s.kind == SymbolKind::Label && (s.module == module || !is_private(s, module))
            })
            .map(|s| {
                let label = if s.module == module {
                    s.name.clone()
                } else {
                    format!("{}::{}", last_segment(&s.module), s.name)
                };
                symbol_item(label, s)
            })
            .collect()
    }

    pub(super) fn import_targets(&mut self, module: &str) -> Vec<CompletionItem> {
        let mut items: Vec<CompletionItem> = self
            .registry
            .packages()
            .map(|p| {
                let path = match &p.namespace {
                    Some(ns) => format!("{ns}::{}", p.name),
                    None => p.name.clone(),
                };
                item(path, CompletionKind::Module, None)
            })
            .collect();
        let snap = self.snapshot();
        items.extend(
            snap.files
                .iter()
                .filter(|f| f.module != module)
                .map(|f| item(f.module.clone(), CompletionKind::Module, None)),
        );
        items
    }

    /// The names inside a module, package, type or trait after `path::`.
    pub(super) fn path_members(&mut self, module: &str, path: &str) -> Vec<CompletionItem> {
        let qualifier = last_segment(path);
        let mut items = self.commands(Some(qualifier));
        for extra in self.package_source_items(qualifier) {
            if !items.iter().any(|i| i.label == extra.label) {
                items.push(extra);
            }
        }
        let prefix = format!("{qualifier}::");
        items.extend(self.registry.vars().iter().filter_map(|v| {
            let name = v.name.strip_prefix(&prefix)?;
            Some(item(
                name.to_string(),
                CompletionKind::Var,
                Some(v.ty.name()),
            ))
        }));
        let snap = self.snapshot();
        if path == "self" {
            // `self::` names this module's own top-level items.
            for s in &snap.analysis.symbols {
                let own = s.module == module
                    && match s.kind {
                        SymbolKind::Var
                        | SymbolKind::Identity
                        | SymbolKind::Label
                        | SymbolKind::Struct
                        | SymbolKind::Enum
                        | SymbolKind::Trait => true,
                        SymbolKind::Fn => s.container.is_none(),
                        _ => false,
                    };
                if own {
                    items.push(symbol_item(s.name.clone(), s));
                }
            }
            return items;
        }
        for s in &snap.analysis.symbols {
            let qualified = match s.kind {
                SymbolKind::Variant => s.container.as_deref() == Some(qualifier),
                // `Type::name` of an inherent `impl`
                SymbolKind::Fn if s.container.is_some() => s
                    .container
                    .as_deref()
                    .is_some_and(|c| inherent_impl_of(c) == Some(qualifier)),
                SymbolKind::Var | SymbolKind::Fn | SymbolKind::Identity => {
                    s.module != module
                        && last_segment(&s.module) == qualifier
                        && !is_private(s, module)
                }
                // `Trait::` (a trait of this module, or `module::Trait::`)
                SymbolKind::Method => {
                    s.container.as_deref() == Some(qualifier)
                        && snap.analysis.symbols.iter().any(|t| {
                            t.kind == SymbolKind::Trait
                                && t.name == qualifier
                                && t.module == s.module
                        })
                }
                _ => false,
            };
            if qualified {
                items.push(symbol_item(s.name.clone(), s));
            }
        }
        // What the module passes on with `pub use` (`facade::f` for `pub use inner::f`), with what it is
        for b in &snap.analysis.brought {
            if !b.reexport
                || b.module == module
                || last_segment(&b.module) != qualifier
                || items.iter().any(|i| i.label == b.name)
            {
                continue;
            }
            let Some(s) = snap.analysis.symbols.get(b.symbol) else {
                continue;
            };
            let mut it = symbol_item(b.name.clone(), s);
            it.documentation = Some(reexport_doc(&b.module, &b.name, s));
            items.push(it);
        }
        items
    }

    /// Fields and methods after `value.` (when the value's type is known from declarations).
    pub(super) fn typed_members(
        &mut self,
        module: &str,
        line: u32,
        path: &str,
    ) -> Vec<CompletionItem> {
        match self.type_of_path(module, line, path) {
            Some(ty) => self.members_of_type(module, ty),
            None => Vec::new(),
        }
    }

    /// The type of `a.b.c` (a local variable, parameter or module variable, then fields) at a line of the module.
    pub(super) fn type_of_path(&mut self, module: &str, line: u32, path: &str) -> Option<String> {
        let packages = self.package_paths();
        let snap = self.snapshot();
        let mut parts = path.split('.');
        let first = parts.next().unwrap_or("");
        let current = current_label(snap, module, line);
        let declared = snap.analysis.symbols.iter().find_map(|s| {
            let scoped = matches!(s.kind, SymbolKind::Param | SymbolKind::Local)
                && s.module == module
                && s.span.line <= line
                && s.container == current;
            ((scoped || (s.kind == SymbolKind::Var && s.module == module)) && s.name == first)
                .then(|| type_of_detail(&s.detail))
                .flatten()
        });
        let mut ty = declared?;
        let symbols = &snap.analysis.symbols;
        for field in parts {
            let (home, name) = type_home(snap, &packages, module, base_type(&ty));
            let next = symbols.iter().find_map(|s| {
                (s.kind == SymbolKind::Field
                    && s.module == home
                    && s.container.as_deref() == Some(name.as_str())
                    && s.name == field
                    && (home == module || !is_private_member(s, module)))
                .then(|| {
                    type_of_detail(&s.detail).map(|t| qualify(snap, &packages, (&home, module), t))
                })
                .flatten()
            });
            ty = next?;
        }
        Some(ty)
    }

    /// Members after `name(…).`: those of the declared return type of the `fn` called.
    pub(super) fn call_result_members(&mut self, module: &str, name: &str) -> Vec<CompletionItem> {
        let (qualifier, fn_name) = match name.rsplit_once("::") {
            Some((q, n)) => (Some(last_segment(q)), n),
            None => (None, name),
        };
        let packages = self.package_paths();
        let snap = self.snapshot();
        let symbols = &snap.analysis.symbols;
        let ty = symbols.iter().find_map(|s| {
            let found = s.kind == SymbolKind::Fn
                && s.name == fn_name
                && match qualifier {
                    Some(q) => last_segment(&s.module) == q,
                    None => s.module == module,
                };
            found
                .then(|| {
                    return_type(&s.detail).map(|t| qualify(snap, &packages, (&s.module, module), t))
                })
                .flatten()
        });
        match ty {
            Some(ty) => self.members_of_type(module, ty),
            None => Vec::new(),
        }
    }

    /// Fields, methods, and callable functions for a value of the type.
    fn members_of_type(&mut self, module: &str, ty: String) -> Vec<CompletionItem> {
        let commands = self.registry.commands();
        let base = base_type(&ty);
        let methods: &[(&str, &str)] = crate::compile::builtin_methods::BUILTIN_METHODS
            .iter()
            .find(|(t, _)| *t == base)
            .map_or(&[], |(_, ms)| *ms);
        let method_docs: Vec<Option<String>> = methods
            .iter()
            .map(|(name, _)| self.builtin_method_doc(base, name))
            .collect();
        let packages = self.package_paths();
        let snap = self.snapshot();
        let imported: Vec<String> = snap
            .files
            .iter()
            .find(|f| f.module == module)
            .map(|f| imported_names(&f.text))
            .unwrap_or_default();
        let mut items: Vec<CompletionItem> = methods
            .iter()
            .zip(method_docs)
            .map(|((name, sig), documentation)| CompletionItem {
                documentation,
                ..item(
                    (*name).to_string(),
                    CompletionKind::Method,
                    Some(format!("{name}{sig}")),
                )
            })
            .collect();
        // Functions that can be called as `value.f()`: `fn`s of this module and of imported modules, and query commands of
        // imported packages, whose first parameter has the type of the value
        items.extend(snap.analysis.symbols.iter().filter_map(|s| {
            let visible = s.kind == SymbolKind::Fn
                && (s.module == module
                    || (!is_private(s, module)
                        && imported.iter().any(|i| i == last_segment(&s.module))));
            (visible
                && first_param_type(&s.detail).is_some_and(|t| t == ty)
                && !methods.iter().any(|(m, _)| *m == s.name))
            .then(|| item(s.name.clone(), CompletionKind::Fn, Some(s.detail.clone())))
        }));
        items.extend(commands.into_iter().filter_map(|c| {
            let (package, name) = c.name.split_once("::")?;
            (c.kind == crate::CommandKind::Query
                && imported.iter().any(|i| i == package)
                && c.args.first().is_some_and(|a| a.name() == ty)
                && !methods.iter().any(|(m, _)| *m == name))
            .then(|| CompletionItem {
                documentation: c.doc.clone(),
                ..item(
                    name.to_string(),
                    CompletionKind::Fn,
                    Some(command_signature(&c)),
                )
            })
        }));
        let (home, name) = type_home(snap, &packages, module, base);
        items.extend(
            snap.analysis
                .symbols
                .iter()
                .filter(|s| {
                    s.module == home
                        && match s.kind {
                            SymbolKind::Field => {
                                s.container.as_deref() == Some(name.as_str())
                                    && (home == module || !is_private_member(s, module))
                            }
                            SymbolKind::Method => s
                                .container
                                .as_deref()
                                .is_some_and(|c| inherent_impl_of(c) == Some(name.as_str())),
                            _ => false,
                        }
                })
                .map(|s| symbol_item(s.name.clone(), s)),
        );
        // The methods of the visible traits that an `impl` implements for the type (matched by the name of the type)
        for im in snap
            .analysis
            .symbols
            .iter()
            .filter(|s| s.kind == SymbolKind::Impl)
        {
            let Some((tr, target)) = impl_parts(&im.name) else {
                continue;
            };
            if base_type(target) != base {
                continue;
            }
            let (trait_module, trait_name) = match tr.split_once("::") {
                Some((m, t)) => match snap.files.iter().find(|f| last_segment(&f.module) == m) {
                    Some(f) => (f.module.clone(), t),
                    None => continue,
                },
                None => (im.module.clone(), tr),
            };
            let visible =
                trait_module == module || imported.iter().any(|i| i == last_segment(&trait_module));
            if !visible {
                continue;
            }
            for s in &snap.analysis.symbols {
                if s.kind == SymbolKind::Method
                    && s.module == trait_module
                    && s.container.as_deref() == Some(trait_name)
                    && !items.iter().any(|i| i.label == s.name)
                {
                    items.push(symbol_item(s.name.clone(), s));
                }
            }
        }
        items
    }

    pub(super) fn plain(&mut self, module: &str, line: u32) -> Vec<CompletionItem> {
        let mut items: Vec<CompletionItem> = KEYWORDS
            .iter()
            .map(|k| {
                item(
                    k.word.to_string(),
                    CompletionKind::Keyword,
                    Some(keyword_kind_name(k.kind).to_string()),
                )
            })
            .collect();
        items.extend(CONTEXTUAL_KEYWORDS.iter().map(|k| {
            item(
                k.word.to_string(),
                CompletionKind::Keyword,
                Some("contextual".into()),
            )
        }));
        let packages: Vec<String> = self.registry.packages().map(|p| p.name).collect();
        items.extend(
            packages
                .into_iter()
                .map(|p| item(p, CompletionKind::Module, None)),
        );
        let snap = self.snapshot();
        let current = current_label(snap, module, line);
        for s in &snap.analysis.symbols {
            if s.module != module {
                continue;
            }
            let visible = match s.kind {
                SymbolKind::Var
                | SymbolKind::Fn
                | SymbolKind::Identity
                | SymbolKind::Struct
                | SymbolKind::Enum => true,
                SymbolKind::Param | SymbolKind::Local => {
                    s.span.line <= line && s.container == current
                }
                _ => false,
            };
            if visible {
                items.push(symbol_item(s.name.clone(), s));
            }
        }
        items.extend(contract_items(snap, module, line));
        // The names `use` brought in (`use inner::f`, `use inner::*`), with where they came from
        for b in &snap.analysis.brought {
            if b.module != module || items.iter().any(|i| i.label == b.name) {
                continue;
            }
            let Some(s) = snap.analysis.symbols.get(b.symbol) else {
                continue;
            };
            let mut it = symbol_item(b.name.clone(), s);
            let mut doc = format!("Brought in by `use {}`", b.origin);
            // Through a `pub use` of another module: what the name is where it is declared
            let from = b.origin.rsplit_once("::").map_or("", |(m, _)| m);
            if last_segment(from) != last_segment(&s.module) {
                doc.push_str(&format!(" (`{}::{}`)", s.module, s.name));
            }
            doc.push('.');
            it.documentation = Some(doc);
            items.push(it);
        }
        items
    }
}

/// In the condition of `#[requires(…)]` or `#[ensures(…)]`: the parameters of the declaration below the attribute (which
/// are declared after the line), and `old` in `#[ensures]`.
fn contract_items(snap: &Snapshot, module: &str, line: u32) -> Vec<CompletionItem> {
    let Some(file) = snap.file_of_module(module) else {
        return Vec::new();
    };
    let t = file.line(line).trim_start();
    let ensures = t.starts_with("#[ensures(");
    if !ensures && !t.starts_with("#[requires(") {
        return Vec::new();
    }
    let mut decl = line + 1;
    let count = file.text.split('\n').count() as u32;
    while decl <= count {
        let t = file.line(decl).trim_start();
        if !t.starts_with("#[") && !t.starts_with("///") {
            break;
        }
        decl += 1;
    }
    let mut items: Vec<CompletionItem> = snap
        .analysis
        .symbols
        .iter()
        .filter(|s| s.module == module && s.kind == SymbolKind::Param && s.span.line == decl)
        .map(|s| symbol_item(s.name.clone(), s))
        .collect();
    if ensures {
        let mut old = item(
            "old".to_string(),
            CompletionKind::Fn,
            Some("old(expr)".to_string()),
        );
        old.documentation = Some("The value of `expr` on entry, before the body ran.".to_string());
        items.push(old);
    }
    items
}

/// The container of the parameters and local variables at the line: the name of the closest label or `fn` declared
/// before the line, or, for a `fn` or method of an `impl`, the name of its body (`Type.name`, which the declaration does
/// not carry; found from the parameters and locals declared between it and the next declaration).
pub(super) fn current_label(snap: &Snapshot, module: &str, line: u32) -> Option<String> {
    let is_decl = |s: &&Symbol| {
        s.module == module
            && matches!(
                s.kind,
                SymbolKind::Label | SymbolKind::Fn | SymbolKind::Method
            )
    };
    let decl = snap
        .analysis
        .symbols
        .iter()
        .filter(|s| is_decl(s) && s.span.line <= line)
        .max_by_key(|s| s.span.line)?;
    if decl.container.is_none() {
        return Some(decl.name.clone());
    }
    let next = snap
        .analysis
        .symbols
        .iter()
        .filter(|s| is_decl(s) && s.span.line > decl.span.line)
        .map(|s| s.span.line)
        .min()
        .unwrap_or(u32::MAX);
    let suffix = format!(".{}", decl.name);
    snap.analysis
        .symbols
        .iter()
        .filter(|s| {
            matches!(s.kind, SymbolKind::Param | SymbolKind::Local)
                && s.module == module
                && (decl.span.line..next).contains(&s.span.line)
        })
        .find_map(|s| s.container.clone().filter(|c| c.ends_with(&suffix)))
}

/// The type part of a description (`name: type`).
pub(super) fn type_of_detail(detail: &str) -> Option<String> {
    let (_, ty) = detail.split_once(": ")?;
    (!ty.is_empty()).then(|| ty.to_string())
}

/// The type of the first parameter in the description of a `fn` (`fn name(a: T, b: U) -> R`).
pub(super) fn first_param_type(detail: &str) -> Option<&str> {
    let params = detail.split_once('(')?.1;
    let first = params.split_once(": ")?.1;
    let end = first.find([',', ')']).unwrap_or(first.len());
    let mut depth = 0;
    for (i, c) in first.char_indices() {
        match c {
            '<' | '(' => depth += 1,
            '>' => depth -= 1,
            ',' | ')' if depth == 0 => return Some(first[..i].trim()),
            ')' => depth -= 1,
            _ => {}
        }
    }
    Some(first[..end].trim())
}

/// The return type in the description of a `fn` (`fn name(a: T) -> R` gives `R`).
pub(super) fn return_type(detail: &str) -> Option<String> {
    let open = detail.find('(')?;
    let mut depth = 0;
    for (i, c) in detail[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    let rest = detail[open + i + 1..].trim_start().strip_prefix("->")?;
                    let ty = rest.trim();
                    return (!ty.is_empty()).then(|| ty.to_string());
                }
            }
            _ => {}
        }
    }
    None
}

/// The name of the function called by an expression ending in `)` (`x = m.f(a, g(b))` gives `m.f`).
pub(super) fn called_name(before: &str) -> Option<String> {
    let chars: Vec<char> = before.trim_end().chars().collect();
    if chars.last() != Some(&')') {
        return None;
    }
    let mut depth = 0;
    let mut open = None;
    for i in (0..chars.len()).rev() {
        match chars[i] {
            ')' => depth += 1,
            '(' => {
                depth -= 1;
                if depth == 0 {
                    open = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let open = open?;
    let name: String = chars[..open]
        .iter()
        .rev()
        .take_while(|c| is_name_char(**c) || **c == '.' || **c == ':')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    (!name.is_empty() && !name.starts_with('.') && !name.starts_with(':')).then_some(name)
}

/// The last names of the modules and packages a source uses (`use std::text` gives `text`).
pub(super) fn imported_names(source: &str) -> Vec<String> {
    source
        .lines()
        .filter_map(|l| l.trim().strip_prefix("use "))
        .map(|rest| last_segment(rest.split_whitespace().next().unwrap_or("")).to_string())
        .collect()
}

/// The module and the name of a type of the scripts, from its full name (`None` for a type of the registry).
pub(super) fn script_type<'t>(
    registry: &crate::Registry,
    full: &'t str,
) -> Option<(&'t str, &'t str)> {
    if crate::value::find_type(registry.types(), full).is_some() {
        return None;
    }
    full.strip_prefix("crate::")
        .unwrap_or(full)
        .rsplit_once("::")
}

/// The path that a `use` of the source gives the script name `name` (`use sketch::gfx`, `use gfx as mine`).
fn use_path<'s>(source: &'s str, name: &str) -> Option<&'s str> {
    source.lines().find_map(|l| {
        let l = l.trim();
        let mut words = l
            .strip_prefix("use ")
            .or_else(|| l.strip_prefix("pub use "))?
            .split_whitespace();
        let path = words.next()?;
        let given = match words.next() {
            Some("as") => words.next()?,
            _ => last_segment(path),
        };
        (given == name).then_some(path)
    })
}

/// What a script name of the source of `module` means: a package with a namespace (`gfx` for `use sketch::gfx`) or, for
/// everything else, `None`. A module can have the name of such a package.
fn is_package_name(snap: &Snapshot, packages: &[String], module: &str, name: &str) -> bool {
    snap.file_of_module(module)
        .and_then(|f| use_path(&f.text, name))
        .is_some_and(|p| packages.iter().any(|q| q == p))
}

/// The module and the name of a type as the source of `module` or the compiler writes it (`story::Item`, `mine::Item`
/// after `use story as mine`, `crate::gfx::Shape`, or `Item` of `module`). The module is empty for a type of a package
/// whose name a module has too.
pub(super) fn type_home(
    snap: &Snapshot,
    packages: &[String],
    module: &str,
    ty: &str,
) -> (String, String) {
    let Some((home, name)) = ty.rsplit_once("::") else {
        return (module.to_string(), ty.to_string());
    };
    let home = if let Some(own) = home.strip_prefix("crate::") {
        own
    } else if is_package_name(snap, packages, module, home) {
        ""
    } else {
        snap.file_of_module(module)
            .and_then(|f| use_path(&f.text, home))
            .filter(|p| snap.file_of_module(p).is_some())
            .unwrap_or(home)
    };
    (home.to_string(), name.to_string())
}

/// A type name without type arguments (`list<int>` gives `list`).
pub(super) fn base_type(ty: &str) -> &str {
    ty.split('<').next().unwrap_or(ty).trim()
}

/// The context of the input.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Context {
    /// After `@` (a command name).
    Command,
    /// After `jump` / `call` (a label name).
    Label,
    /// After `use` (a path name).
    Import,
    /// After `name.` (a field or method of a value).
    Member(String),
    /// After `name::` (a name inside a module, package, type or trait).
    Path(String),
    /// After `name(…).` (a member of the result of a call).
    Call(String),
    /// Anything else.
    Plain,
}

/// Decides the context from the characters of the line before the cursor.
pub(super) fn context(prefix: &str) -> Context {
    let word_start = prefix
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_name_char(*c) || *c == '.' || *c == '@' || *c == ':')
        .last()
        .map(|(i, _)| i)
        .unwrap_or(prefix.len());
    let word = &prefix[word_start..];
    let before = prefix[..word_start].trim_start();
    if word.starts_with('@') {
        return Context::Command;
    }
    if before == "use" || before.starts_with("use ") {
        return Context::Import;
    }
    let last_word = before.split_whitespace().last().unwrap_or("");
    if last_word == "jump" || last_word == "call" {
        return Context::Label;
    }
    let dot = word.rfind('.');
    let path = word.rfind("::");
    match (dot, path) {
        (Some(d), p) if p.is_none_or(|p| d > p) => {
            let q = &word[..d];
            if !q.is_empty() {
                return Context::Member(q.to_string());
            }
            if let Some(name) = called_name(before) {
                return Context::Call(name);
            }
        }
        (_, Some(p)) if p > 0 => return Context::Path(word[..p].to_string()),
        _ => {}
    }
    Context::Plain
}

/// What a name passed on with `pub use` stands for: ``facade::f` re-exports `inner::f`.`
pub(super) fn reexport_doc(module: &str, name: &str, s: &Symbol) -> String {
    let own = match &s.container {
        Some(c) => format!("{}::{c}::{}", s.module, s.name),
        None => format!("{}::{}", s.module, s.name),
    };
    format!("`{module}::{name}` re-exports `{own}`.")
}

pub(super) fn last_segment(module: &str) -> &str {
    module.rsplit("::").next().unwrap_or(module)
}

pub(super) fn item(label: String, kind: CompletionKind, detail: Option<String>) -> CompletionItem {
    CompletionItem {
        label,
        kind,
        detail,
        documentation: None,
        replace: None,
        deprecated: false,
    }
}

pub(super) fn symbol_item(label: String, s: &Symbol) -> CompletionItem {
    let kind = match s.kind {
        SymbolKind::Label => CompletionKind::Label,
        SymbolKind::Fn => CompletionKind::Fn,
        SymbolKind::Var | SymbolKind::Local | SymbolKind::Param => CompletionKind::Var,
        SymbolKind::Identity => CompletionKind::Identity,
        SymbolKind::Struct => CompletionKind::Struct,
        SymbolKind::Enum => CompletionKind::Enum,
        SymbolKind::Variant => CompletionKind::Variant,
        SymbolKind::Field => CompletionKind::Field,
        SymbolKind::Trait => CompletionKind::Trait,
        SymbolKind::Impl => CompletionKind::Impl,
        SymbolKind::Method => CompletionKind::Method,
    };
    CompletionItem {
        deprecated: s.deprecated.is_some(),
        ..item(label, kind, Some(s.detail.clone()))
    }
}

/// Whether `module` cannot use a field or a `fn` of an `impl` (it is private, and `module` is outside where it is
/// visible).
fn is_private_member(s: &Symbol, module: &str) -> bool {
    !s.visible_from(module)
}

/// A type written in a declaration of `home`, as seen from `module` (a type that `home` declares gets its module path).
pub(super) fn qualify(
    snap: &Snapshot,
    packages: &[String],
    (home, module): (&str, &str),
    ty: String,
) -> String {
    let declared = !ty.contains("::")
        && snap.analysis.symbols.iter().any(|s| {
            matches!(s.kind, SymbolKind::Struct | SymbolKind::Enum)
                && s.module == home
                && s.name == base_type(&ty)
        });
    if home != module && declared {
        if is_package_name(snap, packages, module, home) {
            return format!("crate::{home}::{ty}");
        }
        format!("{home}::{ty}")
    } else {
        ty
    }
}

/// The type name (without type arguments) of an inherent `impl` from its name (`impl<T> Box<T>` gives `Box`). `None`
/// for a trait's `impl`.
pub(super) fn inherent_impl_of(name: &str) -> Option<&str> {
    if impl_parts(name).is_some() {
        return None;
    }
    let rest = name.strip_prefix("impl")?;
    let rest = if rest.starts_with('<') {
        let mut depth = 0;
        let end = rest.char_indices().find(|&(_, c)| {
            match c {
                '<' => depth += 1,
                '>' => depth -= 1,
                _ => {}
            }
            depth == 0
        })?;
        &rest[end.0 + 1..]
    } else {
        rest
    };
    Some(base_type(rest.trim()))
}

/// Whether `module` cannot use a top-level declaration (it is private, and `module` is outside where it is visible).
fn is_private(s: &Symbol, module: &str) -> bool {
    s.container.is_none() && !s.visible_from(module)
}

/// The trait and the target type of an `impl` from its name (`impl<T> Describe for Box<T>`).
pub(super) fn impl_parts(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix("impl")?;
    // Skip the type parameters (`<…>` right after `impl`)
    let rest = if rest.starts_with('<') {
        let mut depth = 0;
        let end = rest.char_indices().find(|&(_, c)| {
            match c {
                '<' => depth += 1,
                '>' => depth -= 1,
                _ => {}
            }
            depth == 0
        })?;
        &rest[end.0 + 1..]
    } else {
        rest
    };
    rest.trim_start().split_once(" for ")
}
