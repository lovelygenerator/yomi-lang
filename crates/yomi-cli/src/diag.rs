//! Makes the text of diagnostics, runtime errors and load errors in the display language.
//!
//! The texts live in `yomi_core::messages` (with the texts of the built-in packages added). Here, the language of the
//! CLI's `Localizer` chooses a shared [`Messages`]. Only functions that return strings live here; output to the
//! terminal is done by the caller.

use std::sync::OnceLock;

use lingokit::Localizer;
use yomi_core::messages::{Lang, Messages};
use yomi_core::{
    CodeInfo, DeclError, DiagArg, DiagCode, Diagnostic, LoadError, LoadErrorKind, Severity,
    TextError, TextIssue, VmError, VmErrorKind,
};

/// The texts in the language of `loc` (made once per language, with the texts of every built-in package).
pub fn messages(loc: &Localizer) -> &'static Messages {
    static EN: OnceLock<Messages> = OnceLock::new();
    static JA: OnceLock<Messages> = OnceLock::new();
    let lang = Lang::from_tag(&loc.lang().to_string());
    let cell = match lang {
        Lang::Ja => &JA,
        _ => &EN,
    };
    cell.get_or_init(|| {
        let mut m = Messages::new(lang);
        m.add_package_texts(yomi_std::package_texts());
        m.add_package_texts(yomi_present::package_texts());
        m.add_package_texts(yomi_sketch::package_texts());
        m.add_package_texts(yomi_ui::package_texts());
        m.add_package_texts(yomi_store::package_texts());
        m
    })
}

/// The reference texts of every built-in package in the language of `loc` (made once per language).
pub fn reference(loc: &Localizer) -> &'static yomi_core::reference::Reference {
    use yomi_core::reference::Reference;
    static EN: OnceLock<Reference> = OnceLock::new();
    static JA: OnceLock<Reference> = OnceLock::new();
    let lang = Lang::from_tag(&loc.lang().to_string());
    let cell = match lang {
        Lang::Ja => &JA,
        _ => &EN,
    };
    cell.get_or_init(|| {
        let mut r = Reference::new(lang);
        let texts = yomi_std::reference_texts()
            .iter()
            .chain(yomi_present::reference_texts())
            .chain(yomi_sketch::reference_texts())
            .chain(yomi_ui::reference_texts())
            .chain(yomi_store::reference_texts());
        for t in texts {
            r.add_package_texts(*t)
                .expect("the reference texts of the built-in packages are valid");
        }
        r
    })
}

/// Makes the descriptions of `reg` come from the reference texts in the language of `loc`.
pub fn localize(loc: &Localizer, reg: &mut yomi_core::Registry) {
    reg.set_reference(Some(reference(loc).clone()));
}

/// The text of a diagnostic code with its arguments (with "did you mean" if there are close candidates).
pub fn code_message(loc: &Localizer, code: DiagCode, args: &[(&'static str, DiagArg)]) -> String {
    messages(loc).diagnostic_code(code, args)
}

/// The text of a diagnostic.
pub fn diagnostic_message(loc: &Localizer, d: &Diagnostic) -> String {
    messages(loc).diagnostic(d)
}

/// The name of a severity.
pub fn severity_name(loc: &Localizer, severity: Severity) -> String {
    messages(loc).severity(severity)
}

/// One line `<file>:<line>:<col>: <severity>: <text>`.
pub fn diagnostic_line(loc: &Localizer, file: &str, d: &Diagnostic) -> String {
    messages(loc).diagnostic_line(file, d)
}

/// The text of a runtime error (with the location if known).
pub fn vm_error_message(loc: &Localizer, e: &VmError) -> String {
    messages(loc).vm_error(e)
}

/// The text of a runtime error from its kind (without a location).
pub fn vm_kind_message(loc: &Localizer, kind: &VmErrorKind) -> String {
    messages(loc).vm_error_kind(kind)
}

/// The text of a load error.
pub fn load_error_message(loc: &Localizer, e: &LoadError) -> String {
    messages(loc).load_error(e)
}

/// The text of a load error from its kind.
pub fn load_kind_message(loc: &Localizer, kind: &LoadErrorKind) -> String {
    messages(loc).load_error_kind(kind)
}

/// One line `<file>: <error>: <text>` (for errors without a location).
pub fn error_line(loc: &Localizer, file: &str, message: &str) -> String {
    messages(loc).error_line(file, message)
}

/// One line for each fiber a runtime error ended, as a warning (the script goes on).
pub fn fiber_failure_lines(
    loc: &Localizer,
    failures: &[yomi_core::FiberFailure],
    file: impl Fn(Option<&str>) -> String,
) -> Vec<String> {
    // Making the texts is a large part of the startup, so a run without failures must not ask for them.
    if failures.is_empty() {
        return Vec::new();
    }
    let m = messages(loc);
    failures
        .iter()
        .map(|f| m.warning_line(&file(f.error.module.as_deref()), &m.fiber_failure(f)))
        .collect()
}

/// Which failed fibers of a debug run were told already: `Vm::failed_fibers` is kept over the pauses of one run.
#[derive(Default)]
pub struct ToldFailures {
    told: usize,
    /// Whether any fiber failed.
    pub any: bool,
}

impl ToldFailures {
    /// The failures not told yet of `all`, after a run that ended with a pause (`paused`) or otherwise.
    pub fn new_of<'v>(
        &mut self,
        all: &'v [yomi_core::FiberFailure],
        paused: bool,
    ) -> &'v [yomi_core::FiberFailure] {
        let new = &all[self.told.min(all.len())..];
        self.any |= !new.is_empty();
        self.told = if paused { all.len() } else { 0 };
        new
    }
}

/// The warnings of commands told already in a run of the script: one is told once for each position and code, so that a
/// script that runs every frame does not repeat it.
#[derive(Default)]
pub struct ToldWarnings(std::collections::HashSet<(String, u32, String)>);

impl ToldWarnings {
    /// One line for each warning not told yet.
    pub fn lines(
        &mut self,
        loc: &Localizer,
        warnings: &[yomi_core::CommandWarning],
        file: impl Fn(&str) -> String,
    ) -> Vec<String> {
        // As in `fiber_failure_lines`, a run without warnings must not ask for the texts
        warnings
            .iter()
            .filter(|w| self.0.insert((w.module.clone(), w.line, w.code.clone())))
            .map(|w| {
                let m = messages(loc);
                m.warning_line(&file(&w.module), &m.command_warning(w))
            })
            .collect()
    }
}

/// The text of a text table error.
pub fn text_error_message(loc: &Localizer, e: &TextError) -> String {
    messages(loc).text_error(e)
}

/// One line for an error in a table file (`<table>:<line>: <severity>: <text>`; the line is omitted if there is none).
pub fn text_error_line(loc: &Localizer, file: &str, e: &TextError) -> String {
    let place = match e.line {
        Some(n) => format!("{file}:{n}"),
        None => file.to_string(),
    };
    error_line(loc, &place, &text_error_message(loc, e))
}

/// The text of a result of checking a text table against the scripts.
pub fn text_issue_message(loc: &Localizer, i: &TextIssue) -> String {
    messages(loc).text_issue(i)
}

/// The text of a declaration file error (with its place).
pub fn decl_error_message(loc: &Localizer, e: &DeclError) -> String {
    messages(loc).decl_error(e)
}

/// The description of an entry of the list of codes (arguments shown as `<name>`).
pub fn describe_code(loc: &Localizer, c: &CodeInfo) -> String {
    messages(loc).describe_code(c)
}

/// The text of a command error, or `None` if the code has no text.
pub fn command_error(
    loc: &Localizer,
    code: &str,
    args: &[(&'static str, DiagArg)],
) -> Option<String> {
    messages(loc).command_error(code, args)
}
