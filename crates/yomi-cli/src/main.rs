//! The `yomi` command. Input and output with the terminal are confined to this file, [`dispatch`], [`project_args`] and the
//! help that [`cli`] prints.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
#![forbid(unsafe_code)]

mod cli;
mod commands;
mod deps;
mod diag;
mod dispatch;
#[cfg(any(feature = "lsp", feature = "mcp"))]
mod keyword;
mod modules;
mod motion;
mod project;
mod project_args;
mod servers;
mod session;
mod start_args;
mod std_errors;
mod store;

use std::io::{self, IsTerminal, Write};
use std::process::ExitCode;

use cli::{Cli, Command, DialectCommand, SchemaCommand, StoreCommand, TextsCommand};

use dispatch::*;
use project_args::*;

lingokit::include_locales!();

/// Runs the parsed command line and returns the exit code.
fn run(mut cli: Cli, loc: &lingokit::Localizer) -> ExitCode {
    let options = deps::Options {
        locked: cli.locked,
        offline: cli.offline,
        read_only: false,
        update: match &cli.command {
            Command::Update { names } => Some(names.clone()),
            _ => None,
        },
    };
    if let Err(code) = project_defaults(
        loc,
        (
            cli.manifest_path.as_deref(),
            cli.package.as_deref(),
            cli.workspace,
        ),
        &options,
        &mut cli.command,
    ) {
        return code;
    }
    if let Command::Run { store: Some(p), .. }
    | Command::Debug { store: Some(p), .. }
    | Command::Repl { store: Some(p), .. } = &cli.command
    {
        store::set_path(p.clone());
    }
    match cli.command {
        Command::Version => {
            println!(
                "{}",
                loc.msg(&msg::version_line(
                    yomi_core::version(),
                    env!("CARGO_PKG_VERSION")
                ))
            );
            ExitCode::SUCCESS
        }
        Command::Fetch | Command::Update { .. } => ExitCode::SUCCESS,
        Command::Vendor { dir } => {
            let loaded = deps::current().cloned().unwrap_or_default();
            match deps::vendor(&loaded, &dir) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    let mut args = lingokit::FluentArgs::new();
                    args.set("reason", e.to_string());
                    eprintln!(
                        "{}",
                        diag::error_line(
                            loc,
                            &modules::shown(&dir),
                            &loc.fmt("project-file-read", Some(&args))
                        )
                    );
                    ExitCode::FAILURE
                }
            }
        }
        Command::Dap => finish(servers::dap::run(loc, io::stdin(), io::stdout())),
        Command::New {
            path,
            file: Some(kind),
            json,
            dry_run,
            ..
        } => ExitCode::from(commands::new::run_file(
            loc,
            kind,
            &path.to_string_lossy(),
            json,
            dry_run,
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        ) as u8),
        Command::New {
            path,
            template,
            name,
            file: None,
            json,
            dry_run,
        } => ExitCode::from(commands::new::run(
            loc,
            &commands::new::Options {
                dir: path,
                template,
                name,
                init: false,
                json,
                dry_run,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        ) as u8),
        Command::Init {
            path,
            template,
            name,
            json,
            dry_run,
        } => ExitCode::from(commands::new::run(
            loc,
            &commands::new::Options {
                dir: path.unwrap_or_else(|| std::path::PathBuf::from(".")),
                template,
                name,
                init: true,
                json,
                dry_run,
            },
            &mut io::stdout().lock(),
            &mut io::stderr().lock(),
        ) as u8),
        command @ (Command::Run { file: Some(_), .. }
        | Command::Debug { file: Some(_), .. }
        | Command::Repl { .. }) => script_command(loc, command),
        command @ (Command::Verify { .. } | Command::Test { .. }) => check_command(loc, command),
        Command::Texts { action } => texts_command(loc, action),
        Command::Dialect { action } => dialect_command(loc, action),
        #[cfg(feature = "lsp")]
        command @ Command::Lsp { .. } => server_command(loc, command),
        #[cfg(feature = "mcp")]
        command @ (Command::Mcp | Command::McpPlay { .. }) => server_command(loc, command),
        command => project_command(loc, command),
    }
}

fn finish(code: i32) -> ExitCode {
    if code == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    // Debug builds use much stack (the argument parser's and the script parser's frames): run on a thread with a large
    // stack, so that the main thread's size (1 MiB on Windows) does not matter
    std::thread::Builder::new()
        .name("yomi".into())
        .stack_size(MAIN_STACK)
        .spawn(|| {
            let (cli, loc) = cli::parse_args();
            run(cli, &loc)
        })
        .expect("start the main thread")
        .join()
        .unwrap_or_else(|e| std::panic::resume_unwind(e))
}

/// The stack size of the thread that runs the command.
const MAIN_STACK: usize = 64 * 1024 * 1024;

#[cfg(test)]
mod tests;
