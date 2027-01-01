//! Collects the modules (`.yomi` files) with the dependencies of the project of this process, and formats them. Reading the
//! files is in `yomi_resolver::modules`.

use std::path::Path;

pub use yomi_resolver::modules::*;

/// Adds the modules of the dependencies of this process's project (and names a library's own modules under its name).
fn with_dependencies(mut files: Vec<SourceFile>) -> Result<Vec<SourceFile>, Vec<CollectError>> {
    if let Some(deps) = crate::deps::current() {
        deps.extend(&mut files)?;
    }
    Ok(files)
}

/// Collects every module under `root` with the dependencies of this process's project.
pub fn collect_project_dir(root: &Path) -> Result<Vec<SourceFile>, Vec<CollectError>> {
    with_dependencies(collect_dir(root)?)
}

/// `yomi_resolver::modules::collect` with the dependencies of this process's project.
pub fn collect(
    entry: &Path,
    root: Option<&Path>,
) -> Result<(Vec<SourceFile>, usize), Vec<CollectError>> {
    let (files, entry) = yomi_resolver::modules::collect(entry, root)?;
    Ok((with_dependencies(files)?, entry))
}

/// Formats the file `f` among `files` of this process's project.
pub(crate) fn format_file(
    files: &[SourceFile],
    f: &SourceFile,
) -> Result<String, yomi_core::tools::format::FormatError> {
    format_file_with(files, f, &crate::project::compile_options())
}

/// Formats the file `f` among `files` with the dialects of `options`.
pub(crate) fn format_file_with(
    files: &[SourceFile],
    f: &SourceFile,
    options: &yomi_core::CompileOptions,
) -> Result<String, yomi_core::tools::format::FormatError> {
    let all = sources(files);
    if f.dialect.is_some() {
        // A dialect file is formatted by its converter's `format`; without one it is left as it is (6.13)
        return match yomi_core::tools::dialect::format_dialect(
            &all,
            &crate::session::registry(),
            options,
            &f.module,
        ) {
            Ok(text) => Ok(text.unwrap_or_else(|| f.source.clone())),
            Err(diags) => Err(yomi_core::tools::format::FormatError::Syntax(diags)),
        };
    }
    yomi_core::tools::format::format_source_with(
        &all,
        &f.source().name,
        &crate::session::registry(),
        options,
    )
}
