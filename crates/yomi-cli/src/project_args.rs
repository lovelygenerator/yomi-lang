//! Filling the arguments of a command from the project file (`yomi.toml`), and running a command for its members.

use super::*;

/// The project to use in its workspace: the member `package`, or the project itself. Runs the command for every member
/// instead (`Err` with the worst exit code) with `--workspace`, or at a virtual root without `-p`.
pub(super) fn select_member(
    loc: &lingokit::Localizer,
    project: project::Project,
    package: Option<&str>,
    all: bool,
    command: &Command,
) -> Result<project::Project, ExitCode> {
    let fail = |problems: Vec<deps::Problem>| {
        for p in &problems {
            eprintln!("{}", crate::project::problem_line(loc, p));
        }
        ExitCode::FAILURE
    };
    let ws = yomi_resolver::workspace::find_for(&project).map_err(fail)?;
    let for_all = matches!(
        command,
        Command::Check { .. }
            | Command::Test { .. }
            | Command::Fmt { .. }
            | Command::AssignIds { .. }
            | Command::Texts { .. }
            | Command::Allowed { .. }
    );
    let whole = matches!(
        command,
        Command::Fetch | Command::Update { .. } | Command::Vendor { .. }
    );
    let arg_error = |key: &str| {
        eprintln!("{}", diag::error_line(loc, "yomi", &loc.fmt(key, None)));
        ExitCode::from(2)
    };
    if let Some(ws) = &ws
        && (all || (project.is_virtual() && package.is_none() && !whole))
    {
        if !for_all {
            return Err(arg_error(if all {
                "workspace-command"
            } else {
                "workspace-package-required"
            }));
        }
        if let Command::Fmt { paths, .. } | Command::AssignIds { paths, .. } = command
            && !paths.is_empty()
        {
            return Err(arg_error("workspace-paths"));
        }
        return Err(run_members(&ws.members));
    }
    let Some(name) = package else {
        return Ok(project);
    };
    let found = match &ws {
        Some(ws) => ws.member(name).cloned(),
        None => (project.name == name).then(|| project.clone()),
    };
    found.ok_or_else(|| {
        let file = ws.as_ref().map_or(&project.file, |w| &w.root.file);
        fail(vec![deps::Problem {
            file: file.clone(),
            text: String::new(),
            issue: project::Issue::error(
                0,
                "workspace_package_unknown",
                vec![("name", name.to_string())],
            ),
        }])
    })
}

/// Runs this command line again for each member (with `--manifest-path`, without `-p` and `--workspace`), in the order of
/// their names, and returns the worst exit code.
pub(super) fn run_members(members: &[project::Project]) -> ExitCode {
    let mut args: Vec<std::ffi::OsString> = Vec::new();
    let mut rest = std::env::args_os().skip(1);
    while let Some(a) = rest.next() {
        let s = a.to_string_lossy();
        if s == "--workspace" {
            continue;
        }
        if s == "-p" || s == "--package" || s == "--manifest-path" {
            rest.next();
            continue;
        }
        if s.starts_with("--package=")
            || s.starts_with("--manifest-path=")
            || (s.starts_with("-p") && !s.starts_with("--"))
        {
            continue;
        }
        args.push(a);
    }
    let Ok(exe) = std::env::current_exe() else {
        return ExitCode::FAILURE;
    };
    let mut worst = 0u8;
    for m in members {
        #[expect(clippy::disallowed_methods, reason = "starts `yomi` itself")]
        let code = std::process::Command::new(&exe)
            .args(&args)
            .arg("--manifest-path")
            .arg(&m.file)
            .status()
            .ok()
            .and_then(|s| s.code())
            .map_or(1, |c| u8::try_from(c).unwrap_or(1));
        worst = worst.max(code);
    }
    ExitCode::from(worst)
}

/// Fills in the arguments that were not given from `yomi.toml`.
pub(super) fn fill_from_project(command: &mut Command, project: &project::Project) {
    let fill = |slot: &mut Option<std::path::PathBuf>, value: Option<&std::path::PathBuf>| {
        if slot.is_none() {
            *slot = value.cloned();
        }
    };
    let root = Some(&project.root);
    let decls = project.decls.as_ref();
    if let Command::Fmt { paths, .. } | Command::AssignIds { paths, .. } = command
        && paths.is_empty()
    {
        paths.push(project.root.clone());
    }
    match command {
        Command::Run {
            file,
            root: r,
            decls: d,
            ..
        } => {
            fill(file, project.entry.as_ref());
            fill(r, root);
            // A compiled program takes no declaration file
            if !file.as_deref().is_some_and(commands::build::is_compiled) {
                fill(d, decls);
            }
        }
        Command::Debug { file, root: r, .. } | Command::Build { file, root: r, .. } => {
            fill(file, project.entry.as_ref());
            fill(r, root);
        }
        Command::Check {
            file,
            root: r,
            decls: d,
        } => {
            fill(file, project.entry.as_ref());
            fill(r, root);
            fill(d, decls);
        }
        Command::Test {
            file,
            root: r,
            decls: d,
            golden,
            update,
            ..
        } => {
            fill(file, project.entry.as_ref());
            fill(r, root);
            if golden.is_none() && !*update {
                fill(d, decls);
            }
        }
        Command::Repl {
            root: r, decls: d, ..
        } => {
            fill(r, root);
            fill(d, decls);
        }
        Command::Verify {
            file,
            root: r,
            decls: d,
            ..
        }
        | Command::Model {
            file,
            root: r,
            decls: d,
            ..
        }
        | Command::Report {
            file,
            root: r,
            decls: d,
            ..
        } => {
            fill(file, project.entry.as_ref());
            fill(r, root);
            fill(d, decls);
        }
        Command::Diagram {
            kind,
            file,
            root: r,
            decls: d,
            ..
        } => {
            if !matches!(
                kind,
                commands::model::DiagramKind::Path | commands::model::DiagramKind::States
            ) {
                fill(file, project.entry.as_ref());
            }
            fill(r, root);
            fill(d, decls);
        }
        Command::Fmt { root: r, .. }
        | Command::Texts {
            action:
                TextsCommand::Check { root: r, .. }
                | TextsCommand::Update { root: r, .. }
                | TextsCommand::Template { root: r, .. },
        } => fill(r, root),
        Command::AssignIds {
            root: r, decls: d, ..
        }
        | Command::Fix {
            root: r, decls: d, ..
        }
        | Command::MigrateInit {
            root: r, decls: d, ..
        }
        | Command::Schema {
            action: SchemaCommand::Freeze { root: r, decls: d },
        }
        | Command::Store {
            action: StoreCommand::Schema { root: r, decls: d },
        } => {
            fill(r, root);
            fill(d, decls);
        }
        Command::Release {
            root: r, decls: d, ..
        } => {
            fill(r, root);
            fill(d, decls);
        }
        #[cfg(feature = "runs")]
        Command::Runs { action } => {
            let c = action.common_mut();
            fill(&mut c.script, project.entry.as_ref());
            fill(&mut c.root, root);
            fill(&mut c.decls, decls);
            fill(&mut c.store, project.runs_store.as_ref());
        }
        Command::Compat {
            root: r, decls: d, ..
        } => {
            fill(r, root);
            fill(d, decls);
        }
        Command::Eval {
            root: r, decls: d, ..
        } => {
            fill(r, root);
            fill(d, decls);
        }
        Command::Allowed { decls: d, .. } => fill(d, decls),
        _ => {}
    }
}
