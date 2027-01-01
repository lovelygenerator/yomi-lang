//! Texts of diagnostics, runtime errors, load errors and text table errors, in English and Japanese (feature
//! `messages`).
//!
//! The core holds only codes and arguments; [`Messages`] turns them into text. The texts of command errors of packages
//! are added with [`Messages::add_package_texts`] (`package_texts()` of `yomi-std`, `yomi-present`, `yomi-sketch` and
//! `yomi-store`).
//!
//! ```
//! use yomi_core::messages::{Lang, Messages};
//!
//! let m = Messages::new(Lang::from_tag("ja-JP"));
//! assert_eq!(m.severity(yomi_core::Severity::Error), "エラー");
//! ```

use crate::prelude::*;

use alloc::sync::Arc;
use core::fmt;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use unic_langid::LanguageIdentifier;

use crate::syntax::foreign_words::{Use, foreign_word};
use crate::{
    CodeInfo, DiagArg, DiagCode, Diagnostic, LoadError, LoadErrorKind, Severity, TextError,
    TextErrorKind, TextIssue, TextIssueKind, VmError, VmErrorKind,
};
#[cfg(feature = "json")]
use crate::{DeclError, DeclErrorKind};

const CORE_EN: &str = include_str!("../locales/en/messages.ftl");
const CORE_JA: &str = include_str!("../locales/ja/messages.ftl");

/// The language of the texts.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Lang {
    /// English.
    #[default]
    En,
    /// Japanese.
    Ja,
}

impl Lang {
    /// Chooses a language from a BCP 47 tag (`ja`, `ja-JP`, `en-US`, ...): `Ja` if the primary language is `ja`
    /// (ignoring case), otherwise `En`.
    pub fn from_tag(tag: &str) -> Lang {
        let primary = tag.split(['-', '_']).next().unwrap_or("");
        if primary.eq_ignore_ascii_case("ja") {
            Lang::Ja
        } else {
            Lang::En
        }
    }

    /// The tag (`"en"`, `"ja"`).
    pub fn tag(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ja => "ja",
        }
    }
}

/// The texts of a package's command errors, as Fluent (FTL) sources in English and Japanese.
///
/// Message IDs are `std-error-` followed by the code with `.` replaced by `-` (`input.text_too_long` →
/// `std-error-input-text_too_long`). Arguments are written as `$name` with the names of [`crate::ErrorCodeInfo::args`].
#[derive(Debug, Clone, Copy)]
pub struct PackageTexts {
    en: &'static str,
    ja: &'static str,
}

impl PackageTexts {
    /// Makes one from the FTL sources of each language.
    pub const fn new(en: &'static str, ja: &'static str) -> Self {
        Self { en, ja }
    }
}

type Bundle = FluentBundle<Arc<FluentResource>>;

/// Makes texts from the codes and arguments of diagnostics and errors.
#[derive(Clone)]
pub struct Messages {
    lang: Lang,
    /// The chosen language first, then English for keys it lacks.
    chain: Vec<Arc<Bundle>>,
    /// Kept to rebuild the bundles when another package is added.
    packages: Vec<PackageTexts>,
}

impl fmt::Debug for Messages {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Messages")
            .field("lang", &self.lang)
            .field("packages", &self.packages.len())
            .finish()
    }
}

fn bundle(lang: Lang, core: &'static str, packages: &[PackageTexts]) -> Bundle {
    let id: LanguageIdentifier = lang.tag().parse().expect("valid tag");
    let mut b = FluentBundle::new_concurrent(vec![id]);
    // Keep Unicode isolation marks (U+2068/U+2069) out of the text
    b.set_use_isolating(false);
    let sources = core::iter::once(core).chain(packages.iter().map(|p| match lang {
        Lang::En => p.en,
        Lang::Ja => p.ja,
    }));
    for src in sources {
        let res = FluentResource::try_new(src.to_string())
            .unwrap_or_else(|(_, e)| panic!("invalid FTL ({}): {e:?}", lang.tag()));
        b.add_resource_overriding(Arc::new(res));
    }
    b
}

fn core_source(lang: Lang) -> &'static str {
    match lang {
        Lang::En => CORE_EN,
        Lang::Ja => CORE_JA,
    }
}

/// Sets a number. The numbers of the message format are `f64`: one that it cannot hold is given as text.
fn set_int(out: &mut FluentArgs<'static>, name: &'static str, n: i64) {
    if n.unsigned_abs() <= 1 << f64::MANTISSA_DIGITS {
        out.set(name, n);
    } else {
        out.set(name, n.to_string());
    }
}

fn fluent_args(args: &[(&'static str, DiagArg)]) -> FluentArgs<'static> {
    let mut out = FluentArgs::new();
    for (name, value) in args {
        match value {
            DiagArg::Str(s) => out.set(*name, s.clone()),
            DiagArg::Int(n) => set_int(&mut out, name, *n),
            DiagArg::List(items) => out.set(*name, items.join(", ")),
        }
    }
    out
}

/// Puts a command error's code and arguments on one line as they are (`code (name=value, …)`).
fn raw_command_error(code: &str, args: &[(&'static str, DiagArg)]) -> String {
    if args.is_empty() {
        return code.to_string();
    }
    let list: Vec<String> = args.iter().map(|(n, v)| format!("{n}={v}")).collect();
    format!("{code} ({})", list.join(", "))
}

impl Messages {
    /// Makes one for `lang`, with the texts of the core only.
    pub fn new(lang: Lang) -> Messages {
        let mut chain = vec![Arc::new(bundle(lang, core_source(lang), &[]))];
        if lang != Lang::En {
            chain.push(Arc::new(bundle(Lang::En, CORE_EN, &[])));
        }
        Messages {
            lang,
            chain,
            packages: Vec::new(),
        }
    }

    /// The language.
    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// Adds the texts of a package's command errors.
    ///
    /// # Panics
    ///
    /// If an FTL source has a syntax error.
    pub fn add_package_texts(&mut self, texts: PackageTexts) {
        self.packages.push(texts);
        let mut chain = vec![Arc::new(bundle(
            self.lang,
            core_source(self.lang),
            &self.packages,
        ))];
        if self.lang != Lang::En {
            chain.push(Arc::new(bundle(Lang::En, CORE_EN, &self.packages)));
        }
        self.chain = chain;
    }

    fn lookup(&self, bundle: &Bundle, id: &str, args: Option<&FluentArgs>) -> Option<String> {
        let pattern = bundle.get_message(id)?.value()?;
        let mut errors = Vec::new();
        Some(
            bundle
                .format_pattern(pattern, args, &mut errors)
                .into_owned(),
        )
    }

    /// Formats `id` along the chain, or returns `id` itself when no language has it.
    fn fmt(&self, id: &str, args: Option<&FluentArgs>) -> String {
        self.chain
            .iter()
            .find_map(|b| self.lookup(b, id, args))
            .unwrap_or_else(|| id.to_string())
    }

    /// Whether the chosen language itself (without falling back to English) has `id`.
    #[cfg(test)]
    fn has_own(&self, id: &str) -> bool {
        self.chain[0].get_message(id).is_some()
    }

    /// The text of a diagnostic code with its arguments (see [`Messages::diagnostic`]).
    pub fn diagnostic_code(&self, code: DiagCode, args: &[(&'static str, DiagArg)]) -> String {
        let mut fluent = fluent_args(args);
        if code == DiagCode::ConstEvalFailed {
            fluent.set("error", self.const_failure(args));
        }
        let form = foreign_word_of(code, args);
        if code == DiagCode::ForeignSyntax {
            let new = args.iter().find_map(|(n, v)| match v {
                DiagArg::Str(new) if *n == "new" => Some(new.as_str()),
                _ => None,
            });
            // A form without a word of its own (`T?`) is its own variant
            if let Some(used) = form {
                fluent.set("form", used.text_variant(new));
            } else if let Some((_, DiagArg::Str(what))) = args.iter().find(|(n, _)| *n == "what") {
                fluent.set("form", what.clone());
            }
        }
        let arg = |name: &str| args.iter().find(|(n, _)| *n == name).map(|(_, v)| v);
        let std_type = code == DiagCode::ImportHidesBuiltinType
            && matches!(arg("path"), Some(DiagArg::Str(p)) if crate::syntax::keywords::is_std_type_path(p));
        let part = if std_type { "-std" } else { "" };
        let mut message = self.fmt(&format!("diag-{}{part}", code.as_str()), Some(&fluent));
        if code == DiagCode::UnknownType && arg("new").is_some() {
            message.push_str(&self.fmt("diag-unknown_type-new", Some(&fluent)));
        }
        if code == DiagCode::UnknownType
            && let Some(used) = form
        {
            if let Use::OtherWidth(near) = used {
                fluent.set("near", near);
            }
            fluent.set("form", used.text_variant(None));
            message.push_str(&self.fmt("diag-unknown_type-advice", Some(&fluent)));
        }
        if code == DiagCode::ForeignSyntax && form.is_none() && arg("new").is_some() {
            message.push_str(&self.fmt("diag-foreign_syntax-new", Some(&fluent)));
        }
        if code == DiagCode::DeprecatedItem {
            // `since` and `note` are there only when the attribute wrote them
            for part in ["since", "note"] {
                if args.iter().any(|(n, _)| *n == part) {
                    message.push_str(
                        &self.fmt(&format!("diag-deprecated_item-{part}"), Some(&fluent)),
                    );
                }
            }
        }
        if code == DiagCode::UnknownName && arg("jumped_from").is_some() {
            message.push_str(&self.fmt("diag-unknown_name-jumped", Some(&fluent)));
        }
        let suggestions = args.iter().find_map(|(name, value)| match value {
            DiagArg::List(items) if *name == "suggestions" && !items.is_empty() => Some(items),
            _ => None,
        });
        let Some(items) = suggestions else {
            return message;
        };
        let mut out = FluentArgs::new();
        out.set("message", message);
        out.set("suggestions", items.join(", "));
        self.fmt("diag-did-you-mean", Some(&out))
    }

    /// The text of the runtime error in `const_eval_failed`: its argument `error` is the error's code and its other
    /// arguments are the error's own.
    fn const_failure(&self, args: &[(&'static str, DiagArg)]) -> String {
        let code = args.iter().find_map(|(n, v)| match v {
            DiagArg::Str(s) if *n == "error" => Some(s.as_str()),
            _ => None,
        });
        let Some(code) = code else {
            return String::new();
        };
        let rest: Vec<(&'static str, DiagArg)> = args
            .iter()
            .filter(|(n, _)| *n != "error")
            .cloned()
            .collect();
        if code.contains('.') {
            return self
                .command_error(code, &rest)
                .unwrap_or_else(|| raw_command_error(code, &rest));
        }
        let key = if code == "too_deep" {
            "diag-const_eval_failed-too_deep".to_string()
        } else {
            format!("vm-{code}")
        };
        if self.chain.iter().all(|b| b.get_message(&key).is_none()) {
            return code.to_string();
        }
        self.fmt(&key, Some(&fluent_args(&rest)))
    }

    /// The text of a diagnostic (without its location and severity). If the argument `suggestions` (close names) is
    /// not empty, a "did you mean" sentence follows.
    pub fn diagnostic(&self, d: &Diagnostic) -> String {
        self.diagnostic_code(d.code, &d.args)
    }

    /// One line `<file>:<line>:<col>: <severity>: <text>`.
    pub fn diagnostic_line(&self, file: &str, d: &Diagnostic) -> String {
        format!(
            "{file}:{}:{}: {}: {}",
            d.line,
            d.col,
            self.severity(d.severity),
            self.diagnostic(d)
        )
    }

    /// The name of a severity (`error`, `warning`).
    pub fn severity(&self, s: Severity) -> String {
        match s {
            Severity::Error => self.fmt("severity-error", None),
            _ => self.fmt("severity-warning", None),
        }
    }

    /// The text of a mapping of a dialect's converter that does not fit the files.
    ///
    /// Unstable: it can change in any version, like the APIs under [`crate::tools`].
    #[cfg(feature = "unstable-dialect")]
    pub fn dialect_mapping_error(&self, e: &crate::dialect::DialectMappingError) -> String {
        use crate::dialect::DialectMappingError as M;
        let mut args = FluentArgs::new();
        let id = match *e {
            M::LineCount { lines, core_lines } => {
                args.set("lines", lines as i64);
                args.set("core", core_lines as i64);
                "dialect-mapping-line-count"
            }
            M::LineOutOfRange { index, line } => {
                args.set("index", index as i64);
                args.set("line", line);
                "dialect-mapping-line"
            }
            M::SpanOutOfRange { index } => {
                args.set("index", index as i64);
                "dialect-mapping-span"
            }
            M::SpansOverlap { first, second } => {
                args.set("first", first as i64);
                args.set("second", second as i64);
                "dialect-mapping-overlap"
            }
        };
        self.fmt(id, Some(&args))
    }

    /// One line `<file>: <error>: <message>` for an error without a location.
    pub fn error_line(&self, file: &str, message: &str) -> String {
        format!("{file}: {}: {message}", self.severity(Severity::Error))
    }

    /// One line `<file>: warning: <text>`.
    pub fn warning_line(&self, file: &str, message: &str) -> String {
        format!("{file}: {}: {message}", self.severity(Severity::Warning))
    }

    /// The text of a command error (`code` is `package.error_name`) with its arguments, or `None` if no text was added
    /// for the code.
    pub fn command_error(&self, code: &str, args: &[(&'static str, DiagArg)]) -> Option<String> {
        let key = format!("std-error-{}", code.replace('.', "-"));
        if self.chain.iter().all(|b| b.get_message(&key).is_none()) {
            return None;
        }
        let mut fluent = FluentArgs::new();
        for (name, value) in args {
            match value {
                DiagArg::Int(n) => set_int(&mut fluent, name, *n),
                other => fluent.set(*name, other.to_string()),
            }
        }
        Some(self.fmt(&key, Some(&fluent)))
    }

    /// The text of a runtime error, with its location if known (the label as `module::label`).
    pub fn vm_error(&self, e: &VmError) -> String {
        self.vm_error_at(&e.kind, e.module.as_deref(), e.label.as_deref(), e.line)
    }

    /// The text of a runtime error that ended a fiber ([`crate::Vm::failed_fibers`]).
    pub fn fiber_failure(&self, f: &crate::FiberFailure) -> String {
        let mut args = FluentArgs::new();
        args.set("fiber", f.fiber.to_string());
        args.set("error", self.vm_error(&f.error));
        self.fmt("vm-fiber-failed", Some(&args))
    }

    /// The text of a warning of a command, with its position ([`crate::Vm::command_warnings`]).
    pub fn command_warning(&self, w: &crate::CommandWarning) -> String {
        self.vm_error(&w.to_error())
    }

    /// The text of a runtime error from its kind only (without a location).
    pub fn vm_error_kind(&self, kind: &VmErrorKind) -> String {
        match kind.command_error() {
            Some((code, args)) => self.command_error(code, args).unwrap_or_else(|| {
                let mut a = FluentArgs::new();
                a.set("code", raw_command_error(code, args));
                self.fmt("vm-command_failed", Some(&a))
            }),
            None if matches!(kind, VmErrorKind::NotImplemented { message: None }) => {
                self.fmt("vm-not_implemented-bare", None)
            }
            None if let VmErrorKind::AssertionFailed(a) = kind => {
                let key = match (a.values.is_some(), a.message.is_some()) {
                    (false, false) => "vm-assertion_failed",
                    (false, true) => "vm-assertion_failed-message",
                    (true, false) => "vm-assertion_failed-values",
                    (true, true) => "vm-assertion_failed-values-message",
                };
                self.fmt(key, Some(&self.vm_kind_args(kind)))
            }
            None => self.fmt(
                &format!("vm-{}", kind.code()),
                Some(&self.vm_kind_args(kind)),
            ),
        }
    }

    fn vm_error_at(
        &self,
        kind: &VmErrorKind,
        module: Option<&str>,
        label: Option<&str>,
        line: Option<u32>,
    ) -> String {
        let message = self.vm_error_kind(kind);
        let Some(label) = label else {
            return message;
        };
        let label = match module {
            Some(m) => format!("{m}::{label}"),
            None => label.to_string(),
        };
        let mut args = FluentArgs::new();
        args.set("message", message);
        args.set("label", label);
        let key = match line {
            Some(line) => {
                args.set("line", i64::from(line));
                "vm-located"
            }
            None => "vm-located-label",
        };
        self.fmt(key, Some(&args))
    }

    fn vm_kind_args(&self, kind: &VmErrorKind) -> FluentArgs<'static> {
        let mut args = fluent_args(&kind.message_args());
        if let VmErrorKind::PersistentData(load) = kind {
            args.set("reason", self.load_error_kind(load));
        }
        args
    }

    /// The text of a load error.
    pub fn load_error(&self, e: &LoadError) -> String {
        if let LoadErrorKind::PositionLost(label) = &e.kind
            && !e.locals.is_empty()
        {
            let mut args = FluentArgs::new();
            args.set("label", label.clone());
            args.set("locals", e.locals.join(", "));
            return self.fmt("load-position_lost-locals", Some(&args));
        }
        self.load_error_kind(&e.kind)
    }

    /// The text of a load error from its kind.
    pub fn load_error_kind(&self, kind: &LoadErrorKind) -> String {
        let mut args = FluentArgs::new();
        match kind {
            LoadErrorKind::UnsupportedVersion(v) => args.set("version", i64::from(*v)),
            LoadErrorKind::UnsupportedFlags(f) => args.set("flags", i64::from(*f)),
            LoadErrorKind::UnsupportedRevision(r) => args.set("revision", i64::from(*r)),
            LoadErrorKind::LabelNotFound(name)
            | LoadErrorKind::ModuleMismatch(name)
            | LoadErrorKind::CommandMissing(name)
            | LoadErrorKind::PackageSlice(name) => {
                args.set("name", name.clone());
            }
            LoadErrorKind::SaveFromNewerVersion {
                saved,
                current,
                package,
            } => {
                args.set("saved", i64::from(*saved));
                args.set("current", i64::from(*current));
                if let Some(p) = package {
                    args.set("package", p.clone());
                }
            }
            LoadErrorKind::SaveVersionUnsupported {
                saved,
                min,
                package,
            } => {
                args.set("saved", i64::from(*saved));
                args.set("min", i64::from(*min));
                if let Some(p) = package {
                    args.set("package", p.clone());
                }
            }
            LoadErrorKind::SchemaMismatch(diffs) => {
                let lines: Vec<String> = diffs
                    .iter()
                    .map(|d| format!("{}: {} -> {}", d.name, d.saved, d.current))
                    .collect();
                args.set("vars", lines.join("; "));
            }
            LoadErrorKind::MigrateFailed(names) => args.set("vars", names.join(", ")),
            LoadErrorKind::VersionMismatch(version) => args.set("version", version.clone()),
            LoadErrorKind::PositionLost(label) => args.set("label", label.clone()),
            _ => {}
        }
        let package = matches!(
            kind,
            LoadErrorKind::SaveFromNewerVersion {
                package: Some(_),
                ..
            } | LoadErrorKind::SaveVersionUnsupported {
                package: Some(_),
                ..
            }
        );
        let key = if package {
            format!("load-{}-package", kind.code())
        } else {
            format!("load-{}", kind.code())
        };
        self.fmt(&key, Some(&args))
    }

    /// The text of a text table error.
    pub fn text_error(&self, e: &TextError) -> String {
        let mut args = FluentArgs::new();
        match &e.kind {
            TextErrorKind::InvalidEscape { found }
            | TextErrorKind::InvalidPlaceholder { found } => {
                args.set("found", found.clone());
            }
            TextErrorKind::UnknownDirective { name } => args.set("name", name.clone()),
            _ => {}
        }
        args.set("key", e.key.clone().unwrap_or_default());
        self.fmt(&format!("text-error-{}", e.kind.code()), Some(&args))
    }

    #[cfg(feature = "json")]
    /// The text of a declaration file error, followed by its place (`commands[3].params[0].type`) if any.
    pub fn decl_error(&self, e: &DeclError) -> String {
        let mut args = FluentArgs::new();
        match &e.kind {
            DeclErrorKind::Syntax { line, col } => {
                args.set("line", i64::from(*line));
                args.set("col", i64::from(*col));
            }
            DeclErrorKind::UnsupportedVersion(v) => args.set("version", *v),
            DeclErrorKind::InvalidType(t) => args.set("found", t.clone()),
            DeclErrorKind::Registry(r) => args.set("reason", r.to_string()),
            DeclErrorKind::OutOfRange { value, range } => {
                args.set("value", *value);
                args.set("range", range.clone());
            }
            _ => {}
        }
        let message = self.fmt(&format!("decl-error-{}", e.kind.code()), Some(&args));
        if e.path.is_empty() {
            return message;
        }
        let mut at = FluentArgs::new();
        at.set("message", message);
        at.set("path", e.path.clone());
        self.fmt("decl-error-at", Some(&at))
    }

    /// The description of an entry of the list of codes ([`crate::all_codes`]), with the arguments shown as `<name>`.
    pub fn describe_code(&self, c: &CodeInfo) -> String {
        let mut args = FluentArgs::new();
        for a in c.args {
            args.set(*a, format!("<{a}>"));
        }
        self.fmt(&format!("{}{}", c.group.ftl_prefix(), c.code), Some(&args))
    }

    /// The title of a code action ([`crate::editor::CodeAction`]).
    #[cfg(feature = "editor")]
    pub fn code_action(&self, kind: &crate::editor::CodeActionKind) -> String {
        use crate::editor::CodeActionKind;
        let mut args = FluentArgs::new();
        let id = match kind {
            CodeActionKind::Replace { with } => {
                args.set("name", with.clone());
                "editor-action-replace"
            }
            CodeActionKind::Fix { code, insert } => {
                args.set("text", insert.trim().to_string());
                return self.fmt(&format!("editor-action-fix-{}", code.as_str()), Some(&args));
            }
            CodeActionKind::AddId => "editor-action-add-id",
            CodeActionKind::AddMissingArms { count } => {
                args.set("count", *count as i64);
                "editor-action-add-missing-arms"
            }
            CodeActionKind::AddAllIds { count } => {
                args.set("count", *count as i64);
                "editor-action-add-all-ids"
            }
            CodeActionKind::Dialect { title } => return title.clone(),
        };
        self.fmt(id, Some(&args))
    }

    /// The text of why a name cannot be renamed ([`crate::editor::RenameError`]).
    #[cfg(feature = "editor")]
    pub fn rename_error(&self, e: &crate::editor::RenameError) -> String {
        use crate::editor::RenameError;
        self.fmt(
            match e {
                RenameError::InvalidName => "editor-rename-invalid-name",
                RenameError::NotAName => "editor-rename-not-a-name",
                RenameError::Dialect => "editor-rename-dialect",
            },
            None,
        )
    }

    /// The text of a result of checking a text table against the scripts.
    pub fn text_issue(&self, i: &TextIssue) -> String {
        let mut args = FluentArgs::new();
        args.set("key", i.key.clone());
        if let TextIssueKind::BadNumber { number, count } = &i.kind {
            args.set("number", i64::from(*number));
            args.set("count", i64::from(*count));
        }
        self.fmt(&format!("text-issue-{}", i.kind.code()), Some(&args))
    }
}

#[cfg(test)]
mod tests;

/// The use of the word of another language that `unknown_type` or `foreign_syntax` reports.
fn foreign_word_of(code: DiagCode, args: &[(&'static str, DiagArg)]) -> Option<Use> {
    let key = match code {
        DiagCode::UnknownType => "name",
        DiagCode::ForeignSyntax => "what",
        _ => return None,
    };
    args.iter().find_map(|(name, value)| match value {
        DiagArg::Str(word) if *name == key => foreign_word(word).map(|(_, used)| used),
        _ => None,
    })
}
