//! What the tools share: errors, diagnostics, and the files a call names.

use super::*;

pub(super) fn position_name(p: ContextualPosition) -> &'static str {
    match p {
        ContextualPosition::ChoiceOption => "choice_option",
        ContextualPosition::ImportAlias => "import_alias",
        ContextualPosition::ImportNamespace => "import_namespace",
        ContextualPosition::EachStatement => "each_statement",
        ContextualPosition::ConstDeclaration => "const_declaration",
        ContextualPosition::LabelYields => "label_yields",
        ContextualPosition::MapLiteral => "map_literal",
        ContextualPosition::InfixDeclaration => "infix_declaration",
        ContextualPosition::WhereClause => "where_clause",
        ContextualPosition::PrefixWait => "prefix_wait",
    }
}

impl Server {
    pub(super) fn invalid(&self, key: &str, args: &[(&'static str, String)]) -> ErrorData {
        let mut fluent = lingokit::FluentArgs::new();
        for (name, value) in args {
            fluent.set(*name, value.clone());
        }
        ErrorData::invalid_params(self.loc.fmt(key, Some(&fluent)), None)
    }

    fn sandbox_error(&self, e: &sandbox::Invalid) -> ErrorData {
        match e {
            sandbox::Invalid::TooLarge { limit } => {
                self.invalid("mcp-error-too-large", &[("limit", limit.to_string())])
            }
            sandbox::Invalid::ModuleName(n) => {
                self.invalid("mcp-error-module-name", &[("name", n.clone())])
            }
            sandbox::Invalid::NoEntry => self.invalid("mcp-error-no-entry", &[]),
            sandbox::Invalid::Duplicate(n) => {
                self.invalid("mcp-error-duplicate-module", &[("name", n.clone())])
            }
            sandbox::Invalid::ContractName(n) => {
                self.invalid("mcp-error-contract-name", &[("name", n.clone())])
            }
        }
    }

    /// Checks a request against the limits and runs it in a child process of this executable.
    pub(super) async fn sandboxed(
        &self,
        request: &sandbox::Request,
        limits: &sandbox::Limits,
    ) -> Result<sandbox::Outcome, ErrorData> {
        sandbox::validate(request, limits).map_err(|e| self.sandbox_error(&e))?;
        let spawn =
            |e: std::io::Error| self.invalid("mcp-error-spawn", &[("reason", e.to_string())]);
        let exe = std::env::current_exe().map_err(spawn)?;
        sandbox::run(&exe, request, limits).await.map_err(spawn)
    }

    pub(super) fn play_state(&self, id: &str) -> Result<play::PlayState, ErrorData> {
        let states = self.play.lock().unwrap_or_else(|e| e.into_inner());
        states
            .get(id)
            .cloned()
            .ok_or_else(|| self.invalid("mcp-error-play-state", &[("state", id.to_string())]))
    }

    /// Runs one play job in the sandbox for the scripts of `base`.
    pub(super) async fn play_job(
        &self,
        base: &play::PlayState,
        job: &play::Job,
    ) -> Result<(play::ChildResult, bool), ErrorData> {
        let input = serde_json::to_string(job)
            .map_err(|e| self.invalid("mcp-error-spawn", &[("reason", e.to_string())]))?;
        let request = sandbox::Request {
            settings: base.settings.clone(),
            modules: base.modules.to_vec(),
            dsls: base.dsls.to_vec(),
            entry: base.entry.clone(),
            input,
            seed: None,
            start: None,
            args: Vec::new(),
            test: None,
            verify: None,
            play: Some(sandbox::PlayArgs {
                decls: base.decls.as_deref().cloned(),
                lang: self.loc.lang().to_string(),
            }),
        };
        let limits = sandbox::Limits::default();
        let out = self.sandboxed(&request, &limits).await?;
        if out.timed_out {
            return Ok((play::ChildResult::default(), true));
        }
        let result: play::ChildResult = serde_json::from_str(out.stdout.trim()).map_err(|_| {
            let reason = if out.stderr.is_empty() {
                out.stdout.clone()
            } else {
                out.stderr.clone()
            };
            self.invalid("mcp-error-spawn", &[("reason", reason)])
        })?;
        if let Some(message) = &result.invalid {
            return Err(ErrorData::invalid_params(message.clone(), None));
        }
        Ok((result, false))
    }

    /// Keeps the state in `result` (if any) for the scripts of `base`, and makes the result of a step.
    pub(super) fn play_step(
        &self,
        base: &play::PlayState,
        result: play::ChildResult,
        timed_out: bool,
    ) -> PlayStepResult {
        let state = match (&result.save, &result.persistent) {
            (Some(save), Some(persistent)) => {
                let (Some(save), Some(persistent)) = (play::decode(save), play::decode(persistent))
                else {
                    return PlayStepResult {
                        state: None,
                        output: result.output,
                        stop: None,
                        ended: false,
                        error: Some("bad base64".into()),
                        stderr: result.stderr,
                        timed_out,
                    };
                };
                let mut states = self.play.lock().unwrap_or_else(|e| e.into_inner());
                let store = match result.store.as_deref().map(play::decode) {
                    Some(Some(store)) => store,
                    _ => base.store.clone(),
                };
                Some(states.insert(play::PlayState {
                    save,
                    persistent,
                    store,
                    ..base.clone()
                }))
            }
            _ => None,
        };
        PlayStepResult {
            stop: state.as_ref().and(result.stop),
            state,
            output: result.output,
            ended: result.ended,
            error: result.error,
            stderr: result.stderr,
            timed_out,
        }
    }

    /// Compiles the scripts with the built-in registry. On compile errors, returns their diagnostics.
    pub(super) fn compile_for_texts(
        &self,
        given: &Given,
    ) -> Result<yomi_core::Program, Vec<DiagnosticItem>> {
        let files = &given.files;
        let reg = crate::session::registry();
        let sources = modules::sources(files);
        let options = given
            .options()
            .entry_label(&format!("{}::start", files[given.entry].module));
        yomi_core::compile(&sources, &reg, &options)
            .map(|(program, _)| program)
            .map_err(|diags| self.diagnostic_items(files, &diags))
    }

    pub(super) fn diagnostic_items(
        &self,
        files: &[modules::SourceFile],
        diags: &[yomi_core::Diagnostic],
    ) -> Vec<DiagnosticItem> {
        diags
            .iter()
            .map(|d| self.diagnostic_item(files, d))
            .collect()
    }

    pub(super) fn diagnostic_item(
        &self,
        files: &[modules::SourceFile],
        d: &yomi_core::Diagnostic,
    ) -> DiagnosticItem {
        let file = files.iter().find(|f| f.module == d.module);
        DiagnosticItem {
            module: d.module.clone(),
            file: file.map_or_else(|| d.module.clone(), |f| f.path.clone()),
            line: d.line,
            col: d.col,
            severity: d.severity.as_str().into(),
            code: d.code.as_str().into(),
            message: diagnostic_message(&self.loc, d),
            // The `fix` tool does not rewrite deprecated forms (`yomi fix --migrate` does)
            fixable: d.code != yomi_core::DiagCode::DeprecatedSyntax
                && file.is_some_and(|f| yomi_core::tools::fix::edit_of(d, &f.source).is_some()),
        }
    }

    /// Reads the text table given as `table` or `table_path`, with its text.
    pub(super) fn table_of(
        &self,
        table: &Option<String>,
        table_path: &Option<String>,
    ) -> Result<(yomi_core::TextTable, String), ErrorData> {
        let (text, shown) = match (table, table_path) {
            (Some(text), None) => (text.clone(), "table".to_string()),
            (None, Some(path)) => (
                std::fs::read_to_string(path).map_err(|e| {
                    self.invalid(
                        "mcp-error-table-read",
                        &[("path", path.clone()), ("reason", e.to_string())],
                    )
                })?,
                path.clone(),
            ),
            _ => return Err(self.invalid("mcp-error-table-or-path", &[])),
        };
        let parsed = yomi_core::TextTable::from_file(&text).map_err(|e| {
            let reason = crate::diag::text_error_line(&self.loc, &shown, &e);
            self.invalid("mcp-error-table", &[("reason", reason)])
        })?;
        Ok((parsed, text))
    }

    /// The file name and text of a contract given to `verify`. A structured contract is written in the form of a
    /// contract file, and must read back as the same contract.
    pub(super) fn contract_file(&self, c: ContractSource) -> Result<(String, String), ErrorData> {
        let file = format!("{}{}", c.name, sandbox::CONTRACT_EXT);
        let shape =
            |name: &str| self.invalid("mcp-error-contract-shape", &[("name", name.to_string())]);
        let data = match (c.source, c.contract) {
            (Some(text), None) => return Ok((file, text)),
            (None, Some(data)) => data,
            _ => return Err(self.invalid("mcp-error-contract-source", &[("name", c.name)])),
        };
        let mut built = yomi_contract::Contract::new(data.name, data.module);
        for expr in data.invariants.into_iter().flatten() {
            built = built.with_invariant(expr);
        }
        for p in data.protocols.into_iter().flatten() {
            built = built.with_protocol(match p {
                ContractProtocol::Before {
                    first,
                    returns,
                    then,
                } => yomi_contract::ProtocolKind::Before {
                    first,
                    returns: returns.map(|v| v.to_string()),
                    then,
                },
                ContractProtocol::AtMost {
                    command,
                    returns,
                    times,
                } => yomi_contract::ProtocolKind::AtMost {
                    command,
                    returns: returns.map(|v| v.to_string()),
                    times,
                },
                ContractProtocol::NeverAfter {
                    command,
                    after,
                    returns,
                } => yomi_contract::ProtocolKind::NeverAfter {
                    command,
                    after,
                    returns: returns.map(|v| v.to_string()),
                },
                ContractProtocol::Eventually { command, returns } => {
                    yomi_contract::ProtocolKind::Eventually {
                        command,
                        returns: returns.map(|v| v.to_string()),
                    }
                }
                ContractProtocol::LeadsTo {
                    trigger,
                    command,
                    returns,
                } => yomi_contract::ProtocolKind::LeadsTo {
                    trigger,
                    command,
                    returns: returns.map(|v| v.to_string()),
                },
            });
        }
        for expr in data.ensures.into_iter().flatten() {
            built = built.with_ensures(expr);
        }
        for r in data.reaches.into_iter().flatten() {
            built = built.with_reach(r.target, r.condition);
        }
        if let Some(n) = data.terminates_within {
            built = built.with_terminates_within(n);
        }
        if data.can_always_end == Some(true) {
            built = built.with_can_always_end();
        }
        if let Some(list) = data.uses {
            built = built.with_uses(list);
        }
        if let Some(list) = data.modifies {
            built = built.with_modifies(list);
        }
        for l in data.labels.into_iter().flatten() {
            let mut rules = yomi_contract::LabelRules::new(l.label);
            if let Some(list) = l.uses {
                rules = rules.with_uses(list);
            }
            if let Some(list) = l.modifies {
                rules = rules.with_modifies(list);
            }
            for expr in l.requires.into_iter().flatten() {
                rules = rules.with_requires(expr);
            }
            built = built.with_label(rules);
        }
        for i in data.inputs.into_iter().flatten() {
            let values = match (i.value, i.range) {
                (Some(v), None) => yomi_contract::InputValues::Json(v.to_string()),
                (None, Some([a, b])) => yomi_contract::InputValues::IntRange(a, b),
                _ => return Err(shape(&c.name)),
            };
            built = built.with_input(i.command, values);
        }
        for e in data.events.into_iter().flatten() {
            built = built.with_event(e.name, e.data.unwrap_or_default());
        }
        let text = built.to_source();
        match yomi_contract::parse(&text) {
            Ok(read) if read.len() == 1 && read[0].clone().without_lines() == built => {
                Ok((file, text))
            }
            _ => Err(shape(&c.name)),
        }
    }

    /// The value of `orders` of `test` and `verify` (`--orders`).
    pub(super) fn orders_of(&self, orders: Option<String>) -> Result<String, ErrorData> {
        let orders = orders.unwrap_or_else(|| "all".to_string());
        if orders != "all" && orders != "stopped" {
            return Err(self.invalid("mcp-error-orders", &[("orders", orders)]));
        }
        Ok(orders)
    }

    /// The contract files under the search directory of `path` (`root`, or the directory of the script), as paths
    /// relative to that directory with their texts.
    pub(super) fn contracts_under(
        &self,
        path: &str,
        root: &Option<String>,
    ) -> Result<Vec<(String, String)>, ErrorData> {
        let dir = match root {
            Some(r) => std::path::PathBuf::from(r),
            None => std::path::Path::new(path)
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map_or_else(
                    || std::path::PathBuf::from("."),
                    std::path::Path::to_path_buf,
                ),
        };
        let mut found = Vec::new();
        crate::commands::verify::contract_files(&dir, Some(std::path::Path::new(path)), &mut found);
        found.sort();
        found
            .into_iter()
            .map(|file| {
                let text = std::fs::read_to_string(&file).map_err(|e| {
                    self.invalid(
                        "mcp-error-contract-read",
                        &[("path", modules::shown(&file)), ("reason", e.to_string())],
                    )
                })?;
                let relative = file
                    .strip_prefix(&dir)
                    .unwrap_or(&file)
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                Ok((relative, text))
            })
            .collect()
    }

    /// The file kind of a `dsl` argument (omitted: the core language).
    pub(super) fn kind_of(&self, dsl: &Option<String>) -> Result<yomi_core::SourceKind, ErrorData> {
        match dsl {
            None => Ok(yomi_core::SourceKind::Core),
            Some(name) => yomi_core::SourceKind::from_dsl_name(name)
                .filter(|k| k.is_module())
                .ok_or_else(|| self.invalid("mcp-error-dsl", &[("name", name.clone())])),
        }
    }

    /// The `yomi.toml` found from `path` (section 6.22.6). Errors in it are argument errors.
    pub(super) fn project_of(
        &self,
        path: &Option<String>,
    ) -> Result<Option<crate::project::Project>, ErrorData> {
        let Some(path) = path else {
            return Ok(None);
        };
        let mut report = Vec::new();
        crate::project::load_for(
            &self.loc,
            None,
            Some(std::path::Path::new(path)),
            &mut report,
        )
        .map_err(|_| {
            let reason = String::from_utf8_lossy(&report).trim().to_string();
            self.invalid("mcp-error-project", &[("reason", reason)])
        })
    }

    /// `new` with `file`: one file for the project found from `path`.
    pub(super) fn new_file(&self, kind: &str, p: &NewParams) -> Result<Json<NewResult>, ErrorData> {
        let file = crate::commands::new::FileKind::from_name(kind)
            .ok_or_else(|| self.invalid("mcp-error-file-kind", &[("name", kind.to_string())]))?;
        let (Some(module), Some(path)) = (p.module.as_deref(), p.path.as_deref()) else {
            return Err(self.invalid("mcp-error-new-file", &[]));
        };
        let start = std::path::Path::new(path);
        let start = if start.is_dir() {
            start.to_path_buf()
        } else {
            crate::project::start_of(Some(start))
        };
        let mut report = Vec::new();
        let found =
            crate::project::find(&start).ok_or_else(|| self.invalid("project-required", &[]))?;
        let project = crate::project::load_for(&self.loc, Some(&found), None, &mut report)
            .ok()
            .flatten()
            .ok_or_else(|| {
                let reason = String::from_utf8_lossy(&report).trim().to_string();
                self.invalid("mcp-error-project", &[("reason", reason)])
            })?;
        let dir = found
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        let relative = |p: &std::path::Path| -> String {
            let p = real_path(p);
            let base = real_path(&dir);
            p.strip_prefix(&base)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/")
        };
        let mut report = Vec::new();
        let plan = match crate::commands::new::plan_file(
            &self.loc,
            &project,
            file,
            module,
            &relative,
            &mut report,
        ) {
            Ok(Some(plan)) => plan,
            Ok(None) => {
                let reason = String::from_utf8_lossy(&report).trim().to_string();
                return Err(self.invalid("mcp-error-compile", &[("reason", reason)]));
            }
            Err(r) => return Err(self.invalid(r.key, &r.args)),
        };
        Ok(Json(NewResult {
            files: plan
                .files
                .iter()
                .map(|f| NewFile {
                    path: relative(&f.path),
                    text: f.text.clone(),
                    action: if f.keep { "keep" } else { "create" }.into(),
                })
                .collect(),
            next: plan.next,
        }))
    }

    /// Makes the modules of a script (name, source, display path) from the arguments.
    pub(super) fn sources_of(
        &self,
        path: &Option<String>,
        source: &Option<String>,
        dsl: &Option<String>,
        root: &Option<String>,
        extra: &Option<Vec<ModuleSource>>,
    ) -> Result<Given, ErrorData> {
        match (path, source) {
            (Some(_), Some(_)) | (None, None) => Err(self.invalid("mcp-error-path-or-source", &[])),
            (Some(path), None) => {
                let root = root.as_deref().map(std::path::Path::new);
                let project = self.project_of(&Some(path.clone()))?;
                // `root` may also be the default of `yomi.toml` (`/yomi.toml`)
                if let Some(r) = root
                    && project.as_ref().is_none_or(|p| p.root != r)
                    && crate::project::is_drive_top(r)
                {
                    return Err(
                        self.invalid("root-drive-top", &[("path", r.display().to_string())])
                    );
                }
                let deps = match project {
                    Some(project) => Some(
                        crate::deps::resolve(&project, &crate::deps::Options::for_tools())
                            .map_err(|problems| {
                                let reason = problems
                                    .iter()
                                    .map(|p| crate::project::problem_line(&self.loc, p))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                self.invalid("mcp-error-project", &[("reason", reason)])
                            })?,
                    ),
                    None => None,
                };
                modules::collect(std::path::Path::new(path), root)
                    .and_then(|(mut files, entry)| {
                        if let Some(d) = &deps {
                            d.extend(&mut files)?;
                        }
                        Ok(Given { files, entry, deps })
                    })
                    .map_err(|errors| {
                        let reason = errors
                            .iter()
                            .map(|e| {
                                crate::commands::texts::collect_error_line(
                                    &self.loc,
                                    std::path::Path::new(path),
                                    e,
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        self.invalid("mcp-error-collect", &[("reason", reason)])
                    })
            }
            (None, Some(source)) => {
                let mut files = vec![modules::SourceFile {
                    module: "main".into(),
                    path: "main".into(),
                    source: source.clone(),
                    kind: self.kind_of(dsl)?,
                    dialect: None,
                    package: None,
                }];
                for m in extra.iter().flatten() {
                    files.push(modules::SourceFile {
                        module: m.name.clone(),
                        path: m.name.clone(),
                        source: m.source.clone(),
                        kind: self.kind_of(&m.dsl)?,
                        dialect: None,
                        package: None,
                    });
                }
                let request = sandbox::Request {
                    settings: Default::default(),
                    modules: modules_of(&files),
                    dsls: dsls_of(&files),
                    entry: "main".into(),
                    input: String::new(),
                    seed: None,
                    start: None,
                    args: Vec::new(),
                    test: None,
                    verify: None,
                    play: None,
                };
                sandbox::validate(&request, &sandbox::Limits::default())
                    .map_err(|e| self.sandbox_error(&e))?;
                Ok(Given {
                    files,
                    entry: 0,
                    deps: None,
                })
            }
        }
    }
}

/// `root` and `decls` with the defaults of `yomi.toml` (the arguments take priority).
pub(super) fn project_defaults(
    project: Option<&crate::project::Project>,
    root: &Option<String>,
    decls: &Option<String>,
) -> (Option<String>, Option<String>) {
    let shown = |p: &std::path::Path| p.to_string_lossy().into_owned();
    (
        root.clone().or_else(|| project.map(|p| shown(&p.root))),
        decls
            .clone()
            .or_else(|| project.and_then(|p| p.decls.as_deref()).map(shown)),
    )
}

/// Whether a recording can have this name (it stays under `tests/recordings`).
pub(super) fn is_recording_name(name: &str) -> bool {
    !name.is_empty()
        && std::path::Path::new(name)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

/// The recordings directly in `tests/recordings` under `root`: the name and the text.
pub(super) fn recordings_under(root: &std::path::Path) -> Vec<(String, String)> {
    let dir = root.join(crate::commands::testcmd::RECORDINGS_DIR);
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let path = e.ok()?.path();
            let name = path.file_stem()?.to_str()?.to_string();
            let json = path.extension().is_some_and(|x| x == "json");
            json.then(|| std::fs::read_to_string(&path).ok().map(|t| (name, t)))?
        })
        .collect()
}

/// The scripts a tool was given.
pub(super) struct Given {
    pub(super) files: Vec<modules::SourceFile>,
    /// The index of the entry file.
    pub(super) entry: usize,
    /// The dependencies of the project found from `path`.
    pub(super) deps: Option<crate::deps::Loaded>,
}

impl Given {
    /// The compile options of the project: its dialects and packages (`crate::project::compile_options` is of the process,
    /// and the server has no project).
    pub(super) fn options(&self) -> yomi_core::CompileOptions {
        self.deps.as_ref().map_or_else(Default::default, |d| {
            crate::project::with_packages(crate::project::options_with(&d.dialects), d)
        })
    }

    /// What the child process keeps of `project`.
    pub(super) fn settings(
        &self,
        project: Option<&crate::project::Project>,
    ) -> crate::project::SandboxSettings {
        crate::project::SandboxSettings {
            lints: project.map(|p| p.lints.clone()).unwrap_or_default(),
            step_rate: project.and_then(|p| p.step_rate),
            // A converter that is not there is reported in the same way as a dialect without one
            dialects: self
                .deps
                .iter()
                .flat_map(|d| &d.dialects)
                .filter(|(_, m)| self.files.iter().any(|f| f.module == *m))
                .cloned()
                .collect(),
        }
    }
}

/// The names and the texts of the modules.
pub(super) fn modules_of(files: &[modules::SourceFile]) -> Vec<(String, String)> {
    files
        .iter()
        .map(|f| (f.module.clone(), f.source.clone()))
        .collect()
}

/// The modules that are not in the core language, with the DSL in the names of their files.
pub(super) fn dsls_of(files: &[modules::SourceFile]) -> Vec<(String, String)> {
    files
        .iter()
        .filter_map(|f| {
            let dsl = match &f.dialect {
                Some(d) => d.clone(),
                None if f.kind == yomi_core::SourceKind::Script => "script".to_string(),
                None => return None,
            };
            Some((f.module.clone(), dsl))
        })
        .collect()
}

/// `path` with symbolic links resolved. The part that does not exist yet (a file to be made, and its directories) is
/// kept as given: `canonicalize` fails on the whole path then.
fn real_path(path: &std::path::Path) -> std::path::PathBuf {
    let existing = path.ancestors().find_map(|a| {
        let a = if a.as_os_str().is_empty() {
            std::path::Path::new(".")
        } else {
            a
        };
        std::fs::canonicalize(a).ok()
    });
    let missing: Vec<_> = path
        .ancestors()
        .take_while(|a| !a.as_os_str().is_empty() && !a.exists())
        .filter_map(|a| a.file_name())
        .collect();
    existing.map_or_else(
        || path.to_path_buf(),
        |real| missing.iter().rev().fold(real, |p, name| p.join(name)),
    )
}
