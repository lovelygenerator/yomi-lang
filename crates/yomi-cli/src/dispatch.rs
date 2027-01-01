//! The commands with actions or many options: from the parsed command line to `commands` and `servers`.

use super::*;

/// `yomi run`, `yomi debug` (with a file) and `yomi repl`.
pub(super) fn script_command(loc: &lingokit::Localizer, command: Command) -> ExitCode {
    match command {
        Command::Run {
            file: Some(file),
            root,
            start,
            args,
            persistent,
            seed,
            texts,
            auto,
            show_ids,
            lenient,
            watch,
            decls,
            store: _,
        } => run_command(
            loc,
            &file,
            root.as_deref(),
            start,
            watch,
            session::RunOptions {
                persistent,
                seed,
                texts,
                auto,
                show_ids,
                lenient,
                interactive: io::stdin().is_terminal(),
                entry: Some(file.clone()),
                root: root.clone(),
                args,
                decls,
                store_copy: false,
                order: Vec::new(),
            },
        ),
        Command::Debug {
            file: Some(file),
            root,
            start,
            args,
            seed,
            texts,
            store: _,
        } => debug_command(
            loc,
            &file,
            root.as_deref(),
            start,
            &commands::debugcmd::Options {
                seed,
                texts,
                args,
                interactive: io::stdin().is_terminal(),
            },
        ),
        Command::Repl {
            file,
            root,
            seed,
            persistent,
            lenient,
            dsl,
            decls,
            store: _,
        } => repl_command(
            loc,
            file.as_deref(),
            root.as_deref(),
            commands::repl::ReplOptions {
                persistent,
                seed,
                lenient,
                kind: dsl
                    .as_deref()
                    .and_then(yomi_core::SourceKind::from_dsl_name)
                    .filter(|k| k.is_module())
                    .unwrap_or(yomi_core::SourceKind::Core),
                interactive: io::stdin().is_terminal(),
                decls,
            },
        ),
        _ => unreachable!("only the commands that run a script come here"),
    }
}

/// `yomi verify` and `yomi test`.
pub(super) fn check_command(loc: &lingokit::Localizer, command: Command) -> ExitCode {
    match command {
        Command::Verify { file: None, .. } => ExitCode::from(2),
        Command::Verify {
            file: Some(file),
            root,
            decls,
            init: true,
            json,
            dry_run,
            ..
        } => finish(commands::verify::init(
            loc,
            &file,
            root.as_deref(),
            decls.as_deref(),
            json,
            dry_run,
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::Verify {
            file: Some(file),
            root,
            contracts,
            start,
            args,
            seeds,
            max_states,
            max_depth,
            max_cost,
            events,
            decls,
            answers,
            all,
            require_tried,
            search,
            orders,
            jobs,
            fuzz_runs,
            json,
            graph,
            html,
            init: false,
            ..
        } => finish(commands::verify::run(
            loc,
            &commands::verify::Options {
                file,
                root,
                contracts,
                start,
                args,
                seeds,
                max_states,
                max_depth,
                max_cost,
                events,
                decls,
                answers,
                all,
                require_tried,
                search,
                orders,
                jobs: jobs as usize,
                fuzz_runs,
                json,
                graph,
                html,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::Test {
            file: None,
            root,
            json,
            graph,
            html,
            decls,
            filter,
            max_frames,
            ..
        } => finish(commands::testcmd::skip(
            loc,
            &commands::testcmd::SkipOptions {
                root,
                decls,
                json,
                graph,
                html,
                filter,
                max_frames,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::Test {
            file: Some(file),
            root,
            start,
            args,
            seeds,
            max_states,
            max_cost,
            events,
            golden,
            update,
            require_coverage,
            json,
            graph,
            html,
            decls,
            answers,
            frames,
            frame_args,
            filter,
            max_frames,
            orders,
        } => finish(commands::testcmd::run(
            loc,
            &commands::testcmd::Options {
                file,
                root,
                start,
                args,
                seeds,
                max_states,
                max_cost,
                events,
                golden,
                update,
                require_coverage,
                json,
                graph,
                html,
                decls,
                answers,
                frames: frames.map(|n| n as usize),
                frame_args,
                filter,
                max_frames,
                orders,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        _ => unreachable!("only `verify` and `test` come here"),
    }
}

/// Reads `yomi.toml` (6.22) for the commands that use it and fills in the arguments that were not given. On failure,
/// the exit code (2 for argument errors).
///
/// In a workspace (6.23.10), `package` chooses a member, and `all` (or a virtual root without `package`) runs the command
/// once for each member, in a child process each; then the result is `Err` with the worst exit code.
pub(super) fn project_defaults(
    loc: &lingokit::Localizer,
    (manifest, package, all): (Option<&std::path::Path>, Option<&str>, bool),
    options: &deps::Options,
    command: &mut Command,
) -> Result<(), ExitCode> {
    let needs_project = matches!(
        command,
        Command::Fetch
            | Command::Update { .. }
            | Command::Vendor { .. }
            | Command::Store { .. }
            | Command::Dialect { .. }
            | Command::New { file: Some(_), .. }
    );
    let hint = match command {
        Command::Run { file, .. }
        | Command::Debug { file, .. }
        | Command::Test { file, .. }
        | Command::Verify { file, .. }
        | Command::Model { file, .. }
        | Command::Report { file, .. }
        | Command::Diagram { file, .. }
        | Command::Build { file, .. }
        | Command::Check { file, .. }
        | Command::Repl { file, .. } => file.clone(),
        Command::Eval { file, .. } => Some(file.clone()),
        #[cfg(feature = "runs")]
        Command::Runs { action } => action.common_mut().script.clone(),
        Command::AssignIds { paths, .. } | Command::Fix { paths, .. } => paths.first().cloned(),
        Command::Fmt {
            paths, stdin_path, ..
        } => match paths.first() {
            Some(p) if p.as_os_str() == "-" => stdin_path.clone(),
            first => first.cloned(),
        },
        Command::Texts { action } => match action {
            TextsCommand::Check { script, .. }
            | TextsCommand::Update { script, .. }
            | TextsCommand::Template { script, .. } => Some(script.clone()),
        },
        Command::Dialect { action } => match action {
            DialectCommand::Lower { file, .. } => Some(file.clone()),
            DialectCommand::New { .. } | DialectCommand::Test { .. } => None,
        },
        Command::Schema {
            action: SchemaCommand::Freeze { .. },
        }
        | Command::Release { .. }
        | Command::Compat { .. }
        | Command::MigrateInit { .. }
        | Command::Allowed { .. }
        | Command::Store { .. }
        | Command::Fetch
        | Command::Update { .. }
        | Command::Vendor { .. }
        | Command::New { file: Some(_), .. } => None,
        _ => return Ok(()),
    };
    // A directory given as a path is itself where the search for `yomi.toml` starts (6.22.1)
    let hint = hint.map(|p| {
        if p.is_dir() {
            p.join(project::FILE_NAME)
        } else {
            p
        }
    });
    let project = match project::load_for(loc, manifest, hint.as_deref(), &mut io::stderr()) {
        Ok(p) => p,
        Err(true) => return Err(ExitCode::from(2)),
        Err(false) => return Err(ExitCode::FAILURE),
    };
    let project = match project {
        Some(p) => Some(select_member(loc, p, package, all, command)?),
        None => None,
    };
    if let Some(project) = project {
        match deps::resolve(&project, options) {
            Ok(loaded) => deps::set_current(loaded),
            Err(problems) => {
                for p in &problems {
                    eprintln!("{}", crate::project::problem_line(loc, p));
                }
                return Err(ExitCode::FAILURE);
            }
        }
        fill_from_project(command, &project);
        project::set_current(project);
    } else if needs_project {
        eprintln!(
            "{}",
            diag::error_line(loc, "yomi", &loc.fmt("project-required", None))
        );
        return Err(ExitCode::from(2));
    }
    let missing = match command {
        Command::Run { file, .. }
        | Command::Debug { file, .. }
        | Command::Build { file, .. }
        | Command::Model { file, .. }
        | Command::Verify { file, .. } => file.is_none(),
        // Without an entry file, a project is checked whole and its exploration is skipped (6.4, 6.17)
        Command::Test { file, .. } | Command::Check { file, .. } | Command::Report { file, .. } => {
            file.is_none() && project::current().is_none()
        }
        _ => false,
    };
    if missing {
        eprintln!(
            "{}",
            diag::error_line(loc, "yomi", &loc.fmt("project-no-entry", None))
        );
        return Err(ExitCode::from(2));
    }
    Ok(())
}

/// The servers for editors and AI tools (`yomi lsp`, `yomi mcp`, and the child process of the MCP `play_*` tools).
#[cfg(any(feature = "lsp", feature = "mcp"))]
pub(super) fn server_command(loc: &lingokit::Localizer, command: Command) -> ExitCode {
    match command {
        #[cfg(feature = "lsp")]
        Command::Lsp { decls } => {
            // Without `--decls`, each project's `host.decls` (or the built-in registry) is used
            let registry = match decls {
                Some(path) => match commands::decls::registry_for(loc, Some(&path)) {
                    Ok(r) => Some(r),
                    Err(line) => {
                        eprintln!("{line}");
                        return ExitCode::FAILURE;
                    }
                },
                None => None,
            };
            // The display language is decided from the environment (editors do not necessarily pass `--lang`)
            finish(servers::lsp::run(
                lingokit::Localizer::from_env(&LOCALES, None),
                registry,
            ))
        }
        #[cfg(feature = "mcp")]
        Command::Mcp => {
            // MCP has no way to send a language, so the display language is decided from the environment (`--lang` has no effect)
            finish(servers::mcp::run(lingokit::Localizer::from_env(
                &LOCALES, None,
            )))
        }
        #[cfg(feature = "mcp")]
        Command::McpPlay { file, root, decls } => {
            // The `yomi.toml` the server wrote next to the script
            if let Ok(Some(p)) = project::load_for(loc, None, Some(&file), &mut io::stderr()) {
                project::set_current(p);
            }
            let mut input = String::new();
            let _ = io::Read::read_to_string(&mut io::stdin().lock(), &mut input);
            finish(servers::mcp::run_play_child(
                loc,
                &file,
                root.as_deref(),
                decls.as_deref(),
                &input,
                &mut io::stdout().lock(),
            ))
        }
        _ => unreachable!("only server commands are passed"),
    }
}

/// The commands that check, format or prepare the files of a project.
pub(super) fn project_command(loc: &lingokit::Localizer, command: Command) -> ExitCode {
    match command {
        Command::Model {
            file: Some(file),
            root,
            contracts,
            decls,
        } => finish(commands::model::run_model(
            loc,
            &commands::model::ModelOptions {
                file,
                root,
                contracts,
                decls,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::Model { file: None, .. } => ExitCode::from(2),
        Command::Diagram {
            kind,
            file,
            root,
            contracts,
            decls,
            report,
            nth,
            format,
            out,
        } => exit_code(commands::model::run_diagram(
            loc,
            &commands::model::DiagramOptions {
                kind,
                model: file.map(|file| commands::model::ModelOptions {
                    file,
                    root,
                    contracts,
                    decls,
                }),
                report,
                nth,
                format,
                out,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        #[cfg(feature = "runs")]
        Command::Runs { action } => exit_code(i32::from(commands::runs::run_runs(
            loc,
            action,
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        ))),
        Command::Store {
            action: StoreCommand::Schema { root, decls },
        } => finish(commands::storecmd::schema(
            loc,
            &commands::schema::ProjectOptions {
                root,
                decls,
                write: false,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::Schema { action } => match action {
            SchemaCommand::Freeze { root, decls } => finish(commands::schema::freeze(
                loc,
                &commands::schema::ProjectOptions {
                    root,
                    decls,
                    write: false,
                },
                &mut io::stdout().lock(),
                &mut io::stderr().lock(),
            )),
            SchemaCommand::Extract {
                save,
                persistent,
                out,
            } => finish(commands::schema::extract(
                loc,
                &save,
                persistent.as_deref(),
                out.as_deref(),
                &mut io::stdout().lock(),
                &mut io::stderr().lock(),
            )),
        },
        Command::Release {
            root,
            decls,
            saves,
            require_ids,
            dry_run,
            allow_lost_positions,
        } => finish(commands::release::run(
            loc,
            &commands::release::Options {
                root,
                decls,
                saves,
                require_ids,
                dry_run,
                allow_lost_positions,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::Compat {
            root,
            saves,
            max_states,
            allow_lost_positions,
            json,
            html,
            decls,
        } => finish(commands::compat::run(
            loc,
            &commands::compat::Options {
                root,
                saves,
                max_states,
                allow_lost_positions,
                json,
                html,
                decls,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::Report {
            file,
            root,
            decls,
            max_states,
            json,
            html,
        } => finish(commands::reportcmd::run(
            loc,
            &commands::reportcmd::Options {
                file,
                root,
                decls,
                max_states,
                json,
                html,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::Eval {
            file,
            expr,
            root,
            module,
            output,
            decls,
        } => finish(commands::eval::run(
            loc,
            &commands::eval::Options {
                file,
                expr,
                root,
                module,
                output,
                decls,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::MigrateInit { root, decls, write } => finish(commands::schema::migrate_init(
            loc,
            &commands::schema::ProjectOptions { root, decls, write },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::AssignIds { ref paths, .. } | Command::Fmt { ref paths, .. }
            if paths.is_empty() =>
        {
            eprintln!(
                "{}",
                diag::error_line(loc, "yomi", &loc.fmt("paths-required", None))
            );
            ExitCode::from(2)
        }
        Command::AssignIds {
            paths,
            root,
            decls,
            seed,
            check,
            dry_run,
        } => finish(commands::assign_ids::run(
            loc,
            &commands::assign_ids::Options {
                paths,
                root,
                decls,
                seed,
                check,
                dry_run,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::Fix {
            paths,
            root,
            decls,
            check,
            diff,
            migrate,
        } => finish(commands::fix::run(
            loc,
            &commands::fix::Options {
                paths,
                root,
                decls,
                check,
                diff,
                migrate,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::Fmt {
            paths,
            root,
            check,
            stdout,
            stdin_path,
        } => finish(commands::fmt::run(
            loc,
            &commands::fmt::Options {
                paths,
                root,
                check,
                stdout,
                stdin_path,
            },
            &mut io::stdin().lock(),
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::Codes { json, packages } => finish(commands::codes::run(
            loc,
            json,
            packages,
            &mut io::stdout().lock(),
        )),
        Command::Decls => finish(commands::decls::export(loc, &mut io::stdout().lock())),
        Command::Allowed {
            command,
            decls,
            json,
        } => finish(commands::allowed::run(
            loc,
            command.as_deref(),
            decls.as_deref(),
            json,
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        Command::Build {
            file: Some(file),
            root,
            output,
        } => finish(commands::build::build(
            loc,
            &file,
            root.as_deref(),
            &output,
            &mut io::stderr().lock(),
        )),
        Command::Check { file, root, decls } => finish(commands::decls::check(
            loc,
            file.as_deref(),
            root.as_deref(),
            decls.as_deref(),
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        )),
        _ => unreachable!("the other commands are handled by `run`"),
    }
}

/// Turns the exit code (0 for success) into the process's exit code.
/// The exit code as is (0, 1 or 2).
pub(super) fn exit_code(code: i32) -> ExitCode {
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

/// `yomi dialect`.
pub(super) fn dialect_command(loc: &lingokit::Localizer, action: DialectCommand) -> ExitCode {
    let Some(project) = project::current() else {
        eprintln!(
            "{}",
            diag::error_line(loc, "yomi", &loc.fmt("project-required", None))
        );
        return ExitCode::from(2);
    };
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    let code = match action {
        DialectCommand::New { name } => {
            commands::dialect::new(loc, project, &name, &mut stdout, &mut stderr)
        }
        DialectCommand::Test {
            dialects,
            dir,
            update,
        } => commands::dialect::test(
            loc,
            project,
            &commands::dialect::TestOptions {
                dialects,
                dir,
                update,
            },
            &mut stdout,
            &mut stderr,
        ),
        DialectCommand::Lower { file, root, json } => commands::dialect::lower(
            loc,
            project,
            &commands::dialect::LowerOptions { file, root, json },
            &mut stdout,
            &mut stderr,
        ),
    };
    ExitCode::from(code as u8)
}

/// `yomi texts`.
pub(super) fn texts_command(loc: &lingokit::Localizer, action: TextsCommand) -> ExitCode {
    let mut stdout = io::stdout().lock();
    let code = match action {
        TextsCommand::Check {
            script,
            table,
            root,
        } => commands::texts::check(
            loc,
            &script,
            &table,
            root.as_deref(),
            &mut stdout,
            &mut io::stderr().lock(),
        ),
        TextsCommand::Update {
            script,
            table,
            root,
            dry_run,
        } => commands::texts::update(
            loc,
            &script,
            &table,
            root.as_deref(),
            dry_run,
            &mut stdout,
            &mut io::stderr().lock(),
        ),
        TextsCommand::Template {
            script,
            root,
            text_language,
            keys_only,
        } => commands::texts::template(
            loc,
            &script,
            root.as_deref(),
            text_language.as_deref().unwrap_or(""),
            keys_only,
            &mut stdout,
            &mut io::stderr().lock(),
        ),
    };
    let _ = stdout.flush();
    if code == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `yomi run`. Collects the entry file and the modules under the same directory (changeable with `--root`) and runs them.
/// `yomi run` with a compiled program (written by `yomi build`).
pub(super) fn run_compiled_command(
    loc: &lingokit::Localizer,
    file: &std::path::Path,
    sources_only: bool,
    start: Option<String>,
    mut options: session::RunOptions,
) -> ExitCode {
    if sources_only {
        eprintln!(
            "{}",
            diag::error_line(
                loc,
                &modules::shown(file),
                &loc.fmt("run-compiled-options", None)
            )
        );
        return ExitCode::from(2);
    }
    let Some(compiled) = commands::build::read(loc, file, start, &mut io::stderr().lock()) else {
        return ExitCode::FAILURE;
    };
    // There are no sources to collect again on `:reload`
    options.entry = None;
    options.root = None;
    let stdin = io::stdin();
    let code = session::run_compiled(
        loc,
        std::sync::Arc::new(compiled.registry),
        std::sync::Arc::new(compiled.program),
        &compiled.files,
        &compiled.start,
        &options,
        &mut stdin.lock(),
        &mut io::stdout().lock(),
        &mut io::stderr().lock(),
    );
    finish(code)
}

pub(super) fn run_command(
    loc: &lingokit::Localizer,
    file: &std::path::Path,
    root: Option<&std::path::Path>,
    start: Option<String>,
    watch: bool,
    options: session::RunOptions,
) -> ExitCode {
    if commands::build::is_compiled(file) {
        let sources_only = root.is_some() || watch || options.decls.is_some();
        return run_compiled_command(loc, file, sources_only, start, options);
    }
    let name = crate::modules::shown(file);
    let (files, entry) = match modules::collect(file, root) {
        Ok(found) => found,
        Err(errors) => {
            for e in &errors {
                eprintln!("{}", commands::texts::collect_error_line(loc, &name, e));
            }
            return ExitCode::FAILURE;
        }
    };
    // The start is `module::label`. A plain label name refers to the entry file's module
    let start = modules::start_label(&files, entry, start);
    let mut stdout = io::stdout().lock();
    let code = if watch {
        let mut input =
            match commands::watch::WatchInput::start(file, root, options.texts.as_deref()) {
                Ok(input) => input,
                Err(reason) => {
                    eprintln!("{}", diag::error_line(loc, &name, &reason));
                    return ExitCode::FAILURE;
                }
            };
        session::run_script(
            loc,
            &files,
            &start,
            &options,
            &mut input,
            &mut stdout,
            &mut io::stderr().lock(),
        )
    } else {
        let stdin = io::stdin();
        session::run_script(
            loc,
            &files,
            &start,
            &options,
            &mut stdin.lock(),
            &mut stdout,
            &mut io::stderr().lock(),
        )
    };
    let _ = stdout.flush();
    if code == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `yomi debug`.
pub(super) fn debug_command(
    loc: &lingokit::Localizer,
    file: &std::path::Path,
    root: Option<&std::path::Path>,
    start: Option<String>,
    options: &commands::debugcmd::Options,
) -> ExitCode {
    let name = crate::modules::shown(file);
    let (files, entry) = match modules::collect(file, root) {
        Ok(found) => found,
        Err(errors) => {
            for e in &errors {
                eprintln!("{}", commands::texts::collect_error_line(loc, &name, e));
            }
            return ExitCode::FAILURE;
        }
    };
    let start = modules::start_label(&files, entry, start);
    let mut stdout = io::stdout().lock();
    let code = commands::debugcmd::run_script(
        loc,
        &files,
        &start,
        options,
        &mut io::stdin().lock(),
        &mut stdout,
        &mut io::stderr().lock(),
    );
    let _ = stdout.flush();
    finish(code)
}

/// `yomi repl`. If there is a script, collects and compiles it and runs on the environment at its start point.
pub(super) fn repl_command(
    loc: &lingokit::Localizer,
    file: Option<&std::path::Path>,
    root: Option<&std::path::Path>,
    options: commands::repl::ReplOptions,
) -> ExitCode {
    let collected = match file {
        Some(file) => match modules::collect(file, root) {
            Ok(found) => Some((found, crate::modules::shown(file))),
            Err(errors) => {
                let name = crate::modules::shown(file);
                for e in &errors {
                    eprintln!("{}", commands::texts::collect_error_line(loc, &name, e));
                }
                return ExitCode::FAILURE;
            }
        },
        None => None,
    };
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    let script = collected
        .as_ref()
        .map(|((files, entry), _)| (files.as_slice(), files[*entry].module.as_str()));
    let code = commands::repl::run_repl(
        loc,
        script,
        &options,
        &mut stdin.lock(),
        &mut stdout,
        &mut io::stderr().lock(),
    );
    let _ = stdout.flush();
    if code == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
