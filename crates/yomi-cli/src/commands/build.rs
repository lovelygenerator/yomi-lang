//! `yomi build` (writes a compiled program; section 6.21 of `spec/host/06-cli/`) and reading one for `yomi run`.

use std::io::Write;
use std::path::Path;

use lingokit::{FluentArgs, Localizer};
use yomi_core::{Program, Registry};

use crate::commands::texts::collect_error_line;
use crate::diag::{error_line, load_error_message};
use crate::modules::{self, SourceFile};
use crate::session::{compile_files, registry};

/// The first bytes of a compiled program.
const MAGIC: &[u8; 4] = b"YOMC";

/// Compiles the scripts from `entry` and writes the program to `output`. Returns the exit code.
pub fn build<E: Write>(
    loc: &Localizer,
    entry: &Path,
    root: Option<&Path>,
    output: &Path,
    err: &mut E,
) -> i32 {
    let name = modules::shown(entry);
    let (mut files, entry_index) = match modules::collect(entry, root) {
        Ok(found) => found,
        Err(errors) => {
            for e in &errors {
                let _ = writeln!(err, "{}", collect_error_line(loc, &name, e));
            }
            return 1;
        }
    };
    // The entry file's module comes first, so that `yomi run` knows where to start
    let first = files.remove(entry_index);
    files.insert(0, first);
    let start = modules::start_label(&files, 0, None);
    let reg = registry();
    let Some(program) = compile_files(loc, &reg, &files, &start, false, err) else {
        return 1;
    };
    let written = program
        .to_bytes(&reg)
        .map_err(std::io::Error::other)
        .and_then(|bytes| write_replacing(output, &bytes));
    if let Err(e) = written {
        let shown = modules::shown(output);
        let mut args = FluentArgs::new();
        args.set("path", shown.clone());
        args.set("reason", e.to_string());
        let _ = writeln!(
            err,
            "{}",
            error_line(loc, &shown, &loc.fmt("build-write-error", Some(&args)))
        );
        return 1;
    }
    0
}

/// Writes to a temporary file next to `path` and renames it to `path`.
fn write_replacing(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Whether the file starts with the magic of a compiled program (`false` if it cannot be read).
pub fn is_compiled(path: &Path) -> bool {
    let mut head = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head))
        .is_ok_and(|()| &head == MAGIC)
}

/// A compiled program read for `yomi run`: the program, the registry, a stand-in file for messages, and the start label.
pub struct Compiled {
    pub program: Program,
    pub registry: Registry,
    pub files: Vec<SourceFile>,
    pub start: String,
}

/// Reads the compiled program in `path`. On failure, writes the reason to `err` and returns `None`.
pub fn read<E: Write>(
    loc: &Localizer,
    path: &Path,
    start: Option<String>,
    err: &mut E,
) -> Option<Compiled> {
    let shown = modules::shown(path);
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            let mut args = FluentArgs::new();
            args.set("path", shown.clone());
            args.set("reason", e.to_string());
            let _ = writeln!(
                err,
                "{}",
                error_line(loc, &shown, &loc.fmt("build-read-error", Some(&args)))
            );
            return None;
        }
    };
    let registry = registry();
    let program = match Program::from_bytes(&bytes, &registry) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(
                err,
                "{}",
                error_line(loc, &shown, &load_error_message(loc, &e))
            );
            return None;
        }
    };
    let first = program
        .module_names()
        .next()
        .unwrap_or_default()
        .to_string();
    // Messages about any module point at the compiled file
    let files = vec![SourceFile {
        module: first,
        path: shown,
        source: String::new(),
        kind: yomi_core::SourceKind::Script,
        dialect: None,
        package: None,
    }];
    let start = modules::start_label(&files, 0, start);
    Some(Compiled {
        program,
        registry,
        files,
        start,
    })
}
