//! Unit test of the crate root (the version string).

use super::*;
use crate::prelude::*;

#[test]
fn version_is_not_empty() {
    assert!(!version().is_empty());
}

/// Compiles one module as a script file (`name.script.yomi`), so script syntax gives no `script_syntax_in_core`.
pub(crate) fn script_with_warnings(
    src: &str,
    module: &str,
    registry: &Registry,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    script_modules_with_warnings(&[(module, src)], registry)
}

/// [`script_with_warnings`] without the warnings.
pub(crate) fn script(
    src: &str,
    module: &str,
    registry: &Registry,
) -> Result<Program, Vec<Diagnostic>> {
    script_with_warnings(src, module, registry).map(|(p, _)| p)
}

/// Compiles every module as a script file.
pub(crate) fn script_modules_with_warnings(
    modules: &[(&str, &str)],
    registry: &Registry,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    crate::compile(
        &crate::compile::scripts(modules),
        registry,
        &CompileOptions::default(),
    )
}
