//! Reference texts: descriptions of registered commands, variables, constants, types and operators in English and
//! Japanese, with examples (feature `reference`).
//!
//! The texts are kept apart from registration, in one TOML file per language, and looked up by the registered name. The
//! texts of the built-in packages are `reference_texts()` of `yomi-std`, `yomi-present` and `yomi-sketch`.
//!
//! ```
//! use yomi_core::messages::Lang;
//! use yomi_core::reference::{Reference, ReferenceTexts};
//!
//! const EN: &str = "[vars.\"game::gold\"]\ndoc = \"Money in hand.\"\n";
//! const JA: &str = "[vars.\"game::gold\"]\ndoc = \"所持金。\"\n";
//!
//! let mut reg = yomi_core::Registry::new();
//! reg.var::<i64>("game::gold", yomi_core::Kind::Save, 0);
//! let mut r = Reference::new(Lang::Ja);
//! r.add_package_texts(ReferenceTexts::new("game", EN, JA)).unwrap();
//! assert_eq!(r.var(&reg, "game::gold").unwrap().doc, "所持金。");
//! ```

use crate::prelude::*;

use alloc::collections::BTreeMap;
use core::fmt;

use serde::Deserialize;

use crate::host::registry::{DocTable, LocalizedDocs, Registry, operator_doc_key};
use crate::messages::Lang;
use crate::{Diagnostic, Severity, Source, TypeKind};

#[cfg(test)]
mod tests;

/// The reference texts of one package, as TOML sources in English and Japanese (section 19.1 of
/// `spec/host/19-reference.md`).
#[derive(Debug, Clone, Copy)]
pub struct ReferenceTexts {
    package: &'static str,
    en: &'static str,
    ja: &'static str,
}

impl ReferenceTexts {
    /// Makes one from the package name and the TOML sources of each language.
    pub const fn new(package: &'static str, en: &'static str, ja: &'static str) -> Self {
        Self { package, en, ja }
    }

    /// The package name.
    pub fn package(&self) -> &'static str {
        self.package
    }

    fn source(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::Ja => self.ja,
            _ => self.en,
        }
    }
}

/// The texts of the built-in methods of the built-in types, which every [`Reference`] has.
const CORE_TEXTS: ReferenceTexts = ReferenceTexts::new(
    "",
    include_str!("../reference/en/core.toml"),
    include_str!("../reference/ja/core.toml"),
);

/// A built-in method of a built-in type ([`builtin_methods`]).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuiltinMethod {
    /// The type of the receiver (`int`, `float`, `fixed`, `str`, `list`, `map`, `Option`, `Result`, `Range` or `Iter`).
    pub ty: &'static str,
    /// The method's name (`push`).
    pub name: &'static str,
    /// The signature after the name (`(x: T)`).
    pub signature: &'static str,
}

/// The built-in methods of the built-in types, by type (in the order of [`BuiltinMethod::ty`]'s list) and then in a
/// fixed order.
///
/// Unstable: it can change in any version, like the APIs under [`crate::tools`].
pub fn builtin_methods() -> impl Iterator<Item = BuiltinMethod> {
    crate::compile::builtin_methods::BUILTIN_METHODS
        .iter()
        .flat_map(|(ty, ms)| {
            ms.iter().map(move |(name, signature)| BuiltinMethod {
                ty,
                name,
                signature,
            })
        })
}

/// An error in reference texts.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReferenceError {
    /// The TOML could not be read (a syntax error, an unknown table or entry, or a value of the wrong type).
    Syntax {
        /// The language of the file.
        lang: Lang,
        /// The message of the TOML reader.
        message: String,
    },
    /// The same key is in two texts added to one [`Reference`].
    DuplicateKey {
        /// The language of the file.
        lang: Lang,
        /// The key (`table.name`, such as `commands.color::rgb`).
        key: String,
    },
}

impl fmt::Display for ReferenceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReferenceError::Syntax { lang, message } => {
                write!(f, "invalid reference texts ({}): {message}", lang.tag())
            }
            ReferenceError::DuplicateKey { lang, key } => {
                write!(
                    f,
                    "duplicate key in reference texts ({}): {key}",
                    lang.tag()
                )
            }
        }
    }
}

impl core::error::Error for ReferenceError {}

/// The description of one item, in the language of the [`Reference`].
///
/// Maps are keyed by the name of the parameter, field or variant; entries the texts do not have are left out.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Doc {
    /// The description (Markdown). Empty when no text has one.
    pub doc: String,
    /// Descriptions of parameters (commands).
    pub params: BTreeMap<String, String>,
    /// Descriptions of fields (`struct`s).
    pub fields: BTreeMap<String, String>,
    /// Descriptions of variants (`enum`s).
    pub variants: BTreeMap<String, String>,
    /// Examples, in the order written.
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Text {
    doc: String,
    #[serde(default)]
    params: BTreeMap<String, String>,
    #[serde(default)]
    fields: BTreeMap<String, String>,
    #[serde(default)]
    variants: BTreeMap<String, String>,
    #[serde(default)]
    examples: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Table {
    Commands,
    Types,
    Vars,
    Consts,
    Operators,
    Methods,
}

impl Table {
    const ALL: [Table; 6] = [
        Table::Commands,
        Table::Types,
        Table::Vars,
        Table::Consts,
        Table::Operators,
        Table::Methods,
    ];

    fn name(self) -> &'static str {
        match self {
            Table::Commands => "commands",
            Table::Types => "types",
            Table::Vars => "vars",
            Table::Consts => "consts",
            Table::Operators => "operators",
            Table::Methods => "methods",
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    commands: BTreeMap<String, Text>,
    #[serde(default)]
    types: BTreeMap<String, Text>,
    #[serde(default)]
    vars: BTreeMap<String, Text>,
    #[serde(default)]
    consts: BTreeMap<String, Text>,
    #[serde(default)]
    operators: BTreeMap<String, Text>,
    #[serde(default)]
    methods: BTreeMap<String, Text>,
}

impl File {
    fn parse(src: &str, lang: Lang) -> Result<File, ReferenceError> {
        toml::from_str(src).map_err(|e| ReferenceError::Syntax {
            lang,
            message: e.message().to_string(),
        })
    }

    fn table(&self, t: Table) -> &BTreeMap<String, Text> {
        match t {
            Table::Commands => &self.commands,
            Table::Types => &self.types,
            Table::Vars => &self.vars,
            Table::Consts => &self.consts,
            Table::Operators => &self.operators,
            Table::Methods => &self.methods,
        }
    }

    fn table_mut(&mut self, t: Table) -> &mut BTreeMap<String, Text> {
        match t {
            Table::Commands => &mut self.commands,
            Table::Types => &mut self.types,
            Table::Vars => &mut self.vars,
            Table::Consts => &mut self.consts,
            Table::Operators => &mut self.operators,
            Table::Methods => &mut self.methods,
        }
    }

    fn merge(&mut self, other: File, lang: Lang) -> Result<(), ReferenceError> {
        for t in Table::ALL {
            if let Some(key) = other
                .table(t)
                .keys()
                .find(|k| self.table(t).contains_key(*k))
            {
                return Err(ReferenceError::DuplicateKey {
                    lang,
                    key: format!("{}.{key}", t.name()),
                });
            }
        }
        let File {
            commands,
            types,
            vars,
            consts,
            operators,
            methods,
        } = other;
        for (t, m) in [
            (Table::Commands, commands),
            (Table::Types, types),
            (Table::Vars, vars),
            (Table::Consts, consts),
            (Table::Operators, operators),
            (Table::Methods, methods),
        ] {
            self.table_mut(t).extend(m);
        }
        Ok(())
    }
}

/// Reference texts in one display language, looked up by registered names (section 19.3 of `spec/host/19-reference.md`).
///
/// For each entry, the chosen language comes first, then the description given at registration (`.doc`), then English.
#[derive(Debug, Clone)]
pub struct Reference {
    lang: Lang,
    /// English first, then the chosen language (when it is not English).
    files: Vec<File>,
}

impl Reference {
    /// Makes one for `lang` with the texts of the built-in methods (section 19.4 of `spec/host/19-reference.md`) and no
    /// package texts.
    pub fn new(lang: Lang) -> Reference {
        let mut r = Reference {
            lang,
            files: if lang == Lang::En {
                vec![File::default()]
            } else {
                vec![File::default(), File::default()]
            },
        };
        r.add_package_texts(CORE_TEXTS)
            .expect("the texts of the built-in methods are checked by tests");
        r
    }

    /// The language.
    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// Adds the texts of a package. Nothing is added on an error.
    pub fn add_package_texts(&mut self, texts: ReferenceTexts) -> Result<(), ReferenceError> {
        let mut next = self.files.clone();
        let langs: &[Lang] = if self.lang == Lang::En {
            &[Lang::En]
        } else {
            &[Lang::En, self.lang]
        };
        for (file, lang) in next.iter_mut().zip(langs) {
            file.merge(File::parse(texts.source(*lang), *lang)?, *lang)?;
        }
        self.files = next;
        Ok(())
    }

    /// The names of the commands, functions and methods the texts describe (in name order, without duplicates).
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn command_names(&self) -> Vec<&str> {
        self.names(Table::Commands)
    }

    /// The names of the constants the texts describe (in name order, without duplicates).
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn constant_names(&self) -> Vec<&str> {
        self.names(Table::Consts)
    }

    fn names(&self, table: Table) -> Vec<&str> {
        let mut v: Vec<&str> = self
            .files
            .iter()
            .flat_map(|f| f.table(table).keys().map(String::as_str))
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }

    /// The description of a command (`color::rgb`), a function of a package source (`tween::to`) or a method of a package
    /// source (`color::Palette::iter`). An old name (alias) gives the description of the command. `None` when neither the
    /// texts nor the registration have one.
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn command(&self, reg: &Registry, name: &str) -> Option<Doc> {
        let name = reg
            .aliases()
            .find(|(old, _)| *old == name)
            .map_or(name, |(_, target)| target);
        let reg_doc = reg
            .stops
            .iter()
            .find(|d| d.name == name)
            .and_then(|d| d.doc.as_deref())
            .or_else(|| {
                reg.natives
                    .iter()
                    .find(|d| d.name == name)
                    .and_then(|d| d.doc.as_deref())
            });
        self.lookup(Table::Commands, name, reg_doc)
    }

    /// The description of a type, with its fields and variants.
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn ty(&self, reg: &Registry, name: &str) -> Option<Doc> {
        self.lookup(Table::Types, name, reg.type_doc(name))
    }

    /// The description of a variable declared by the host.
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn var(&self, reg: &Registry, name: &str) -> Option<Doc> {
        let reg_doc = reg
            .vars()
            .iter()
            .find(|v| v.name == name)
            .and_then(|v| v.doc.as_deref());
        self.lookup(Table::Vars, name, reg_doc)
    }

    /// The description of a built-in method of a built-in type (`ty` is `int`, `float`, `fixed`, `str`, `list`, `map`,
    /// `Option`, `Result`, `Range` or `Iter`; `name` is the method's name, such as `push`).
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn method(&self, ty: &str, name: &str) -> Option<Doc> {
        self.lookup(Table::Methods, &format!("{ty}::{name}"), None)
    }

    /// The description of a constant of a package source (`color::WHITE`).
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn constant(&self, name: &str) -> Option<Doc> {
        self.lookup(Table::Consts, name, None)
    }

    /// The description of an operator of host types. `op` is the name in declaration files (`add`, `neg`, ...); `rhs` is
    /// `None` for unary operators. Types are written as in declaration files (`geom::Vec2`).
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    pub fn operator(&self, reg: &Registry, op: &str, lhs: &str, rhs: Option<&str>) -> Option<Doc> {
        let key = operator_key(op, lhs, rhs);
        let reg_doc = reg
            .operators()
            .iter()
            .find(|o| operator_doc_key(o) == key)
            .and_then(|o| reg.natives.iter().find(|d| d.name == o.native))
            .and_then(|d| d.doc.as_deref());
        self.lookup(Table::Operators, &key, reg_doc)
    }
}

impl LocalizedDocs for Reference {
    fn as_any(&self) -> &dyn core::any::Any {
        self
    }

    /// The description alone, in the same order as [`Reference::command`] and the others.
    fn localized<'a>(
        &'a self,
        table: DocTable,
        key: &str,
        registered: Option<&'a str>,
    ) -> Option<&'a str> {
        let table = match table {
            DocTable::Commands => Table::Commands,
            DocTable::Types => Table::Types,
            DocTable::Vars => Table::Vars,
            DocTable::Operators => Table::Operators,
        };
        let text = |f: &'a File| {
            f.table(table)
                .get(key)
                .map(|t| t.doc.as_str())
                .filter(|d| !d.is_empty())
        };
        self.files
            .last()
            .and_then(text)
            .or(registered)
            .or_else(|| text(&self.files[0]))
    }
}

impl Reference {
    fn lookup(&self, table: Table, key: &str, reg_doc: Option<&str>) -> Option<Doc> {
        let en = self.files[0].table(table).get(key);
        let chosen = self.files.last().and_then(|f| f.table(table).get(key));
        if en.is_none() && chosen.is_none() && reg_doc.is_none() {
            return None;
        }
        let pick = |f: fn(&Text) -> &BTreeMap<String, String>| {
            let mut m = en.map(f).cloned().unwrap_or_default();
            if let Some(c) = chosen {
                m.extend(f(c).iter().map(|(k, v)| (k.clone(), v.clone())));
            }
            m
        };
        let doc = chosen
            .map(|t| t.doc.as_str())
            .filter(|d| !d.is_empty())
            .or(reg_doc)
            .or(en.map(|t| t.doc.as_str()))
            .unwrap_or("")
            .to_string();
        let examples = chosen
            .filter(|t| !t.examples.is_empty())
            .or(en)
            .map(|t| t.examples.clone())
            .unwrap_or_default();
        Some(Doc {
            doc,
            params: pick(|t| &t.params),
            fields: pick(|t| &t.fields),
            variants: pick(|t| &t.variants),
            examples,
        })
    }
}

impl Registry {
    /// Sets the reference texts in a display language. While set, the descriptions this registry returns
    /// ([`Registry::commands`], [`Registry::type_doc`], [`Registry::var_doc`] and declaration files) come from them: the
    /// chosen language, then the description given at registration, then English (section 19.4 of
    /// `spec/host/19-reference.md`). `None` goes back to the registered descriptions. Compilation does not change.
    pub fn set_reference(&mut self, reference: Option<Reference>) {
        self.docs =
            reference.map(|r| alloc::sync::Arc::new(r) as alloc::sync::Arc<dyn LocalizedDocs>);
    }

    /// The reference texts set with [`Registry::set_reference`].
    pub fn reference(&self) -> Option<&Reference> {
        self.docs.as_deref()?.as_any().downcast_ref()
    }
}

fn operator_key(op: &str, lhs: &str, rhs: Option<&str>) -> String {
    match rhs {
        Some(rhs) => format!("{op}({lhs}, {rhs})"),
        None => format!("{op}({lhs})"),
    }
}

/// What a [`CoverageIssue`] is about.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverageKind {
    /// The item, field or variant has no description in this language.
    MissingDoc,
    /// The command has no example (in English; other languages use the English ones when they have none).
    MissingExample,
    /// The texts have a key that the package does not have.
    UnknownKey,
}

/// A gap between a package's texts and what it declares ([`check_coverage`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageIssue {
    /// The language of the file.
    pub lang: Lang,
    /// The key: `table.name`, followed by `.params.name`, `.fields.name` or `.variants.name` for a part of an item
    /// (`commands.color::rgb.params.r`).
    pub key: String,
    /// What is wrong.
    pub kind: CoverageKind,
}

/// The names one package declares, by table, with the names of their parts.
#[derive(Default)]
struct Expected {
    items: BTreeMap<(Table, String), Parts>,
}

#[derive(Default)]
struct Parts {
    params: Vec<String>,
    fields: Vec<String>,
    variants: Vec<String>,
    needs_example: bool,
}

fn expected(reg: &Registry, package: &str) -> Expected {
    let prefix = format!("{package}::");
    let mut out = Expected::default();
    for c in reg.commands() {
        if c.package.as_deref() != Some(package) || c.internal {
            continue;
        }
        let parts = Parts {
            params: c.params.iter().flatten().cloned().collect(),
            needs_example: true,
            ..Parts::default()
        };
        out.items.insert((Table::Commands, c.name), parts);
    }
    for t in reg.types() {
        if !t.name.starts_with(&prefix) {
            continue;
        }
        let private = reg.private_fields.get(&*t.name);
        let mut parts = Parts::default();
        match &t.kind {
            TypeKind::Struct { fields } => {
                parts.fields = fields
                    .iter()
                    .map(|(n, _)| n.to_string())
                    .filter(|n| !private.is_some_and(|p| p.contains(n)))
                    .collect();
            }
            TypeKind::Enum { variants } => {
                parts.variants = variants.iter().map(|v| v.name.to_string()).collect();
            }
        }
        out.items.insert((Table::Types, t.name.to_string()), parts);
    }
    for v in reg.vars() {
        if v.name.starts_with(&prefix) {
            out.items
                .insert((Table::Vars, v.name.clone()), Parts::default());
        }
    }
    let index = reg.packages.iter().position(|p| p.name == package);
    for o in reg.operators() {
        if Some(o.package) == index {
            out.items
                .insert((Table::Operators, operator_doc_key(o)), Parts::default());
        }
    }
    if let Some(e) = index.map(|i| &reg.packages[i]) {
        if let Some(src) = e.source.as_deref() {
            source_items(src, package, &mut out);
        }
        for (path, src) in &e.modules {
            source_items(src, &format!("{package}::{path}"), &mut out);
        }
    }
    out
}

/// The public declarations of a package source.
fn source_items(src: &str, package: &str, out: &mut Expected) {
    use crate::syntax::ast::TypeDeclKind;
    use crate::syntax::parser::{IdentMap, parse_with_kind, scan_identities};

    let mut idents = IdentMap::default();
    idents.insert(package.to_string(), scan_identities(src));
    let (module, _) = parse_with_kind(src, package, &idents, true);
    let private = |name: &str| module.privates.iter().any(|(n, _)| n == name);
    let qualify = |name: &str| {
        if name.contains("::") {
            name.to_string()
        } else {
            format!("{package}::{name}")
        }
    };
    let plain = |name: &str| !name.contains(['.', '#', ':']);
    for f in module
        .fns
        .iter()
        .filter(|f| plain(&f.name) && !private(&f.name))
    {
        let parts = Parts {
            params: f.params.iter().map(|p| p.name.clone()).collect(),
            needs_example: true,
            ..Parts::default()
        };
        out.items.insert((Table::Commands, qualify(&f.name)), parts);
    }
    for l in module.labels.iter().filter(|l| !private(&l.name)) {
        let parts = Parts {
            params: l.params.iter().map(|p| p.name.clone()).collect(),
            needs_example: true,
            ..Parts::default()
        };
        out.items.insert((Table::Commands, qualify(&l.name)), parts);
    }
    for c in module.consts.iter().filter(|c| !private(&c.name)) {
        out.items
            .insert((Table::Consts, qualify(&c.name)), Parts::default());
    }
    for t in module.types.iter().filter(|t| !private(&t.name)) {
        let mut parts = Parts::default();
        match &t.kind {
            TypeDeclKind::Struct(fields) => {
                parts.fields = fields
                    .iter()
                    .map(|(n, _, _)| n.clone())
                    .filter(|n| !t.private_fields.iter().any(|(p, _)| p == n))
                    .collect();
            }
            TypeDeclKind::Enum(variants) => {
                parts.variants = variants.iter().map(|v| v.name.clone()).collect();
            }
        }
        out.items.insert((Table::Types, qualify(&t.name)), parts);
    }
    for imp in &module.inherent_impls {
        let target = qualify(&imp.target.name);
        for f in imp.fns.iter().filter(|f| f.private.is_none()) {
            let params = module.fns.get(f.body).map_or(Vec::new(), |b| {
                b.params
                    .iter()
                    .map(|p| p.name.clone())
                    .filter(|n| n != "self")
                    .collect()
            });
            let parts = Parts {
                params,
                needs_example: true,
                ..Parts::default()
            };
            out.items
                .insert((Table::Commands, format!("{target}::{}", f.name)), parts);
        }
    }
}

/// Compares a package's texts with what the package (named in the texts) declares: its commands (not internal ones), types, variables and operators in
/// the registry, and the public functions, constants, types and methods of its source (section 19.3 of
/// `spec/host/19-reference.md`). Labels of the source count as commands.
///
/// For each language, reports items, fields and variants without a description, and keys the package does not have.
/// Commands and functions without an English example are reported once (as English). Descriptions of parameters are not
/// required. A syntax error in the texts is returned as [`ReferenceError`].
///
/// Unstable: it can change in any version, like the APIs under [`crate::tools`].
pub fn check_coverage(
    reg: &Registry,
    texts: &ReferenceTexts,
) -> Result<Vec<CoverageIssue>, ReferenceError> {
    coverage(&expected(reg, texts.package), texts)
}

fn coverage(want: &Expected, texts: &ReferenceTexts) -> Result<Vec<CoverageIssue>, ReferenceError> {
    let mut issues = Vec::new();
    for lang in [Lang::En, Lang::Ja] {
        let file = File::parse(texts.source(lang), lang)?;
        let mut push = |key: String, kind| issues.push(CoverageIssue { lang, key, kind });
        for ((table, name), parts) in &want.items {
            let key = format!("{}.{name}", table.name());
            let Some(text) = file.table(*table).get(name) else {
                push(key.clone(), CoverageKind::MissingDoc);
                if lang == Lang::En && parts.needs_example {
                    push(key, CoverageKind::MissingExample);
                }
                continue;
            };
            if text.doc.trim().is_empty() {
                push(key.clone(), CoverageKind::MissingDoc);
            }
            if lang == Lang::En && parts.needs_example && text.examples.is_empty() {
                push(key.clone(), CoverageKind::MissingExample);
            }
            for (sub, names, required) in [
                ("fields", &parts.fields, true),
                ("variants", &parts.variants, true),
                ("params", &parts.params, false),
            ] {
                let have = match sub {
                    "fields" => &text.fields,
                    "variants" => &text.variants,
                    _ => &text.params,
                };
                if required {
                    for n in names.iter().filter(|n| !have.contains_key(*n)) {
                        push(format!("{key}.{sub}.{n}"), CoverageKind::MissingDoc);
                    }
                }
                for n in have.keys().filter(|n| !names.contains(n)) {
                    push(format!("{key}.{sub}.{n}"), CoverageKind::UnknownKey);
                }
            }
        }
        for table in Table::ALL {
            for name in file.table(table).keys() {
                if !want.items.contains_key(&(table, name.clone())) {
                    push(format!("{}.{name}", table.name()), CoverageKind::UnknownKey);
                }
            }
        }
    }
    Ok(issues)
}

/// An example that does not type-check ([`check_examples`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ExampleIssue {
    /// The language of the file.
    pub lang: Lang,
    /// The key of the item (`commands.color::rgb`).
    pub key: String,
    /// The position of the example in `examples` (from 0).
    pub index: usize,
    /// The errors (warnings are not reported).
    pub diagnostics: Vec<Diagnostic>,
}

/// Type-checks every example of both languages against the registry (section 19.2 of `spec/host/19-reference.md`).
///
/// Each example is checked as the body of a label in a module of the core language that `use`s the package of the texts. `use` lines written in the example are moved out of the body. Returns the examples with
/// errors.
///
/// Unstable: it can change in any version, like the APIs under [`crate::tools`].
pub fn check_examples(
    reg: &Registry,
    texts: &ReferenceTexts,
) -> Result<Vec<ExampleIssue>, ReferenceError> {
    let mut issues = Vec::new();
    for lang in [Lang::En, Lang::Ja] {
        let file = File::parse(texts.source(lang), lang)?;
        for table in Table::ALL {
            for (name, text) in file.table(table) {
                for (index, example) in text.examples.iter().enumerate() {
                    let diagnostics = check_example(reg, texts.package, example);
                    if !diagnostics.is_empty() {
                        issues.push(ExampleIssue {
                            lang,
                            key: format!("{}.{name}", table.name()),
                            index,
                            diagnostics,
                        });
                    }
                }
            }
        }
    }
    Ok(issues)
}

/// The name of the module examples are compiled in (not an identifier a script can declare).
const EXAMPLE_MODULE: &str = "reference_example";

fn check_example(reg: &Registry, package: &str, example: &str) -> Vec<Diagnostic> {
    let mut uses = String::new();
    if let Some(p) = reg.packages.iter().find(|p| p.name == package) {
        match &p.namespace {
            Some(ns) => uses.push_str(&format!("use {ns}::{package}\n")),
            None => uses.push_str(&format!("use {package}\n")),
        }
    }
    let mut body = String::new();
    for line in example.lines() {
        if line.trim_start().starts_with("use ") {
            if !uses.lines().any(|u| u.trim() == line.trim()) {
                uses.push_str(line.trim());
                uses.push('\n');
            }
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    // An example that declares its own labels is a whole module
    let text = if body.lines().any(|l| l.starts_with("label ")) {
        format!("{uses}{body}")
    } else {
        format!("{uses}label reference_example_body {{\n{body}}}\n")
    };
    let src = [Source::core(EXAMPLE_MODULE, &text)];
    let errors = |ds: Vec<Diagnostic>| -> Vec<Diagnostic> {
        ds.into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect()
    };
    match crate::compile(&src, reg, &crate::CompileOptions::default()) {
        Ok(_) => Vec::new(),
        Err(ds) => errors(ds),
    }
}
