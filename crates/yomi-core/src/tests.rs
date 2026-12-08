use super::*;

#[test]
fn version_is_not_empty() {
    assert!(!version().is_empty());
}

/// Runs `f` on a thread with a 1 MiB stack, to confirm that deep nesting does not crash even in debug builds. Where threads
/// cannot be made (wasm), it runs on the current thread, whose stack is about as large.
pub(crate) fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    if cfg!(target_family = "wasm") {
        return f();
    }
    std::thread::Builder::new()
        .stack_size(1024 * 1024)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap()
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
