//! `yomi model` (the project model as JSON) and `yomi diagram` (charts of the model and of the results of `yomi verify`,
//! `yomi test` and `yomi compat`) (`spec/host/06-cli/`, 6.30 and 6.31; `spec/host/23-diagram.md`).

use std::io::Write;
use std::path::{Path, PathBuf};

use lingokit::Localizer;
use yomi_core::Program;
use yomi_diagram::project::{self, Model, ModelContract, ModelModule, ModelRule};
use yomi_diagram::{AsciiStyle, Chart, NotoSansJp, Style};

use crate::commands::report::{self, page, section};
use crate::commands::testcmd::one;
use crate::commands::verify::{contract_error_line, contract_files};
use crate::diag::error_line;
use crate::modules::{self, SourceFile};
use crate::session;

/// Settings of `yomi model` and of the part of `yomi diagram` that compiles the scripts.
#[derive(Debug, Clone, Default)]
pub struct ModelOptions {
    pub file: PathBuf,
    pub root: Option<PathBuf>,
    /// The contract files (`--contract`); all under the search directory if empty.
    pub contracts: Vec<PathBuf>,
    pub decls: Option<PathBuf>,
}

/// The chart of `yomi diagram`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum DiagramKind {
    Labels,
    Variables,
    Path,
    Coverage,
    States,
}

/// `--format` of `yomi diagram`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    Svg,
    Ascii,
    Html,
}

/// Settings of `yomi diagram`.
#[derive(Debug, Clone)]
pub struct DiagramOptions {
    pub kind: DiagramKind,
    /// The scripts (for `labels`, `variables` and `coverage`).
    pub model: Option<ModelOptions>,
    /// The JSON of `yomi verify`, `yomi test` or `yomi compat` (for `path`, `coverage` and `states`).
    pub report: Option<PathBuf>,
    /// Which path of the report (`path`), from 0, in the order of [`report::paths_of`].
    pub nth: usize,
    pub format: Option<Format>,
    pub out: Option<PathBuf>,
}

/// The directory searched for contract files when `--contract` is not given.
fn search_dir(opts: &ModelOptions) -> PathBuf {
    opts.root.clone().unwrap_or_else(|| {
        opts.file
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
    })
}

/// The contract files as names and texts. `None` when one cannot be read or parsed (reported).
fn contract_texts<E: Write>(
    loc: &Localizer,
    opts: &ModelOptions,
    err: &mut E,
) -> Option<Vec<(String, String)>> {
    let dir = search_dir(opts);
    let paths = if opts.contracts.is_empty() {
        let mut found = Vec::new();
        contract_files(&dir, Some(&opts.file), &mut found);
        found.sort();
        found
    } else {
        opts.contracts.clone()
    };
    let mut out = Vec::new();
    let mut failed = false;
    for path in &paths {
        let shown = if opts.contracts.is_empty() {
            modules::shown_under(&dir, path)
        } else {
            modules::shown(path)
        };
        match std::fs::read_to_string(path) {
            Ok(text) => {
                if let Err(errors) = yomi_contract::parse(&text) {
                    failed = true;
                    for e in &errors {
                        let _ = writeln!(err, "{}", contract_error_line(loc, &shown, e));
                    }
                }
                out.push((shown, text));
            }
            Err(e) => {
                let mut a = one("path", shown);
                a.set("reason", e.to_string());
                let _ = writeln!(err, "{}", loc.fmt("verify-read-failed", Some(&a)));
                failed = true;
            }
        }
    }
    (!failed).then_some(out)
}

/// Compiles the scripts and makes their model. `None` on errors (reported).
pub(crate) fn compile_model<E: Write>(
    loc: &Localizer,
    opts: &ModelOptions,
    err: &mut E,
) -> Option<(Program, Model)> {
    let name = modules::shown(&opts.file);
    let (files, entry) = match modules::collect(&opts.file, opts.root.as_deref()) {
        Ok(found) => found,
        Err(errors) => {
            for e in &errors {
                let _ = writeln!(
                    err,
                    "{}",
                    crate::commands::texts::collect_error_line(loc, &name, e)
                );
            }
            return None;
        }
    };
    let contracts = contract_texts(loc, opts, err)?;
    let start = modules::start_label(&files, entry, None);
    let reg = crate::commands::decls::or_report(
        crate::commands::decls::runnable_registry_for(loc, opts.decls.as_deref()),
        err,
    )?;
    let program = session::compile_files(loc, &reg, &files, &start, false, err)?;
    let model = model_of(&program, &files, &start, &contracts);
    Some((program, model))
}

/// The model of a compiled program started from `start` (`module::label`), with the files of its modules and the
/// contracts of the contract files (names and texts).
pub(crate) fn model_of(
    program: &Program,
    files: &[SourceFile],
    start: &str,
    contracts: &[(String, String)],
) -> Model {
    let mut model = Model::from_program(program);
    model.start = model
        .labels
        .iter()
        .any(|l| l.name == start)
        .then(|| start.to_string());
    model.modules = model
        .modules
        .into_iter()
        .map(|m| {
            let file = files
                .iter()
                .find(|f| f.module == m.name)
                .map(|f| f.path.clone());
            let mut module = ModelModule::default();
            module.name = m.name;
            module.file = file;
            module
        })
        .collect();
    for (path, text) in contracts {
        let mut current: Option<ModelContract> = None;
        for r in yomi_contract::editor::rules(text) {
            if current
                .as_ref()
                .is_none_or(|c| c.name != r.contract || c.module != r.module)
            {
                model.contracts.extend(current.take());
                current = Some(ModelContract::new(&r.contract, path, &r.module));
            }
            let targets = r
                .names
                .iter()
                .filter_map(|t| {
                    use yomi_contract::editor::TokenKind;
                    let module = t.module.as_deref().unwrap_or(&r.module);
                    match t.kind {
                        TokenKind::Label | TokenKind::Variable => {
                            Some(format!("{module}::{}", t.text))
                        }
                        TokenKind::StopId => Some(format!(
                            "{module}::{}#{}",
                            t.label.as_deref().unwrap_or(""),
                            t.text
                        )),
                        TokenKind::Command => Some(t.text.clone()),
                        _ => None,
                    }
                })
                .collect();
            let label = r.label.as_ref().map(|l| format!("{}::{l}", r.module));
            if let Some(c) = current.as_mut() {
                c.rules
                    .push(ModelRule::new(r.kind, r.line, label, r.text, targets));
            }
        }
        model.contracts.extend(current);
    }
    model
}

/// `yomi model`. Returns the exit code.
pub fn run_model<O: Write, E: Write>(
    loc: &Localizer,
    opts: &ModelOptions,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let Some((_, model)) = compile_model(loc, opts, err) else {
        return 1;
    };
    let _ = writeln!(
        out,
        "{}",
        serde_json::to_string_pretty(&model).expect("JSON can be written")
    );
    0
}

/// A chart as SVG, text or an HTML page.
pub(crate) fn render(chart: &Chart, format: Format) -> String {
    let layout = yomi_diagram::layout(chart, &Style::default(), &NotoSansJp);
    match format {
        Format::Svg => yomi_diagram::svg(&layout, &NotoSansJp),
        Format::Ascii => yomi_diagram::ascii(&layout, &AsciiStyle::default()),
        Format::Html => page(
            &chart.title,
            &[section(
                &chart.title,
                &yomi_diagram::svg(&layout, &NotoSansJp),
            )],
        ),
    }
}

/// `yomi diagram`. Returns the exit code.
pub fn run_diagram<O: Write, E: Write>(
    loc: &Localizer,
    opts: &DiagramOptions,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let needs_model = matches!(
        opts.kind,
        DiagramKind::Labels | DiagramKind::Variables | DiagramKind::Coverage
    );
    let needs_report = matches!(
        opts.kind,
        DiagramKind::Path | DiagramKind::Coverage | DiagramKind::States
    );
    let model = match (&opts.model, needs_model) {
        (Some(m), true) => match compile_model(loc, m, err) {
            Some((_, model)) => Some(model),
            None => return 1,
        },
        (None, true) => {
            let _ = writeln!(
                err,
                "{}",
                error_line(loc, "yomi", &loc.fmt("diagram-needs-script", None))
            );
            return 2;
        }
        _ => None,
    };
    let results = match (&opts.report, needs_report) {
        (Some(p), true) => match report::read(loc, p, err) {
            Some(doc) => Some(doc),
            None => return 1,
        },
        (None, true) => {
            let _ = writeln!(
                err,
                "{}",
                error_line(loc, "yomi", &loc.fmt("diagram-needs-report", None))
            );
            return 2;
        }
        _ => None,
    };
    let chart = match opts.kind {
        DiagramKind::Labels => project::labels_chart(model.as_ref().expect("compiled"), None),
        DiagramKind::Variables => project::variables_chart(model.as_ref().expect("compiled")),
        DiagramKind::Coverage => {
            let Some(coverage) = report::coverage_of(results.as_ref().expect("read")) else {
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(loc, "yomi", &loc.fmt("diagram-no-coverage", None))
                );
                return 1;
            };
            project::labels_chart(model.as_ref().expect("compiled"), Some(&coverage))
        }
        DiagramKind::Path => {
            let paths = report::paths_of(results.as_ref().expect("read"));
            let Some(path) = paths.get(opts.nth) else {
                let a = one("count", paths.len().to_string());
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(loc, "yomi", &loc.fmt("diagram-no-path", Some(&a)))
                );
                return 1;
            };
            project::path_chart(&path.title, &path.steps, &path.notes)
        }
        DiagramKind::States => {
            let graphs = report::states_of(results.as_ref().expect("read"));
            let Some((seed, graph)) = graphs.first() else {
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(loc, "yomi", &loc.fmt("diagram-no-graph", None))
                );
                return 1;
            };
            project::states_chart(&format!("states (seed {seed})"), graph)
        }
    };
    let format = opts.format.unwrap_or_else(|| {
        match opts
            .out
            .as_ref()
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
        {
            Some("svg") => Format::Svg,
            Some("html" | "htm") => Format::Html,
            _ => Format::Ascii,
        }
    });
    let text = render(&chart, format);
    match &opts.out {
        Some(path) => {
            if let Err(e) = yomi_resolver::files::output(path, text.as_bytes()) {
                let mut a = one("path", modules::shown(path));
                a.set("reason", e.to_string());
                let _ = writeln!(
                    err,
                    "{}",
                    error_line(loc, "yomi", &loc.fmt("diagram-write-failed", Some(&a)))
                );
                return 1;
            }
        }
        None => {
            let _ = write!(out, "{text}");
            if !text.ends_with('\n') {
                let _ = writeln!(out);
            }
        }
    }
    0
}
