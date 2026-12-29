//! Helpers shared by the tests of the language, saves and texts: compiling scripts, running them to the end and reading
//! stop points (the binaries that use them include this file with `#[path]`).
//!
//! Each test file has a `registry()` that fits the commands it uses, and passes it to the functions here.

#![allow(
    dead_code,
    reason = "each test binary uses a different part of these helpers"
)]

use yomi_core::*;

/// Makes a registry with sugar for bodies.
///
/// `ui::say` (plain lines) is always registered. The sugars listed in `sugars` (`Quote` → `ui::say_as`, `Choice` →
/// `ui::choose`) are registered in the order listed, then `extra` adds the commands for each test, and finally the sugars
/// are bound.
pub fn ui_registry(sugars: &[Sugar], extra: impl FnOnce(&mut Registry)) -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::say").unwrap();
    for sugar in sugars {
        match sugar {
            Sugar::Quote => r
                .stop::<(Option<yomi_core::Identity>, String), ()>("ui::say_as")
                .unwrap(),
            Sugar::Choice => r
                .stop::<(Vec<String>, Vec<Option<String>>), i64>("ui::choose")
                .unwrap(),
            other => panic!("登録しない糖衣: {other:?}"),
        };
    }
    extra(&mut r);
    r.bind(Sugar::Plain, "ui::say").unwrap();
    if sugars.contains(&Sugar::Quote) {
        r.bind(Sugar::Quote, "ui::say_as").unwrap();
    }
    if sugars.contains(&Sugar::Choice) {
        r.bind(Sugar::Choice, "ui::choose").unwrap();
    }
    r
}

/// Compiles. If it cannot, fails showing the diagnostics and the script.
pub fn compile_ok(src: &str, reg: &Registry) -> Program {
    match script(src, "main", reg) {
        Ok(p) => p,
        Err(d) => panic!("コンパイルできない: {d:?}\n{src}"),
    }
}

/// The codes of compile_script errors (empty on success; warnings are not included).
pub fn error_codes(src: &str, reg: &Registry) -> Vec<&'static str> {
    match script(src, "main", reg) {
        Ok(_) => Vec::new(),
        Err(d) => d.iter().map(|d| d.code.as_str()).collect(),
    }
}

/// The codes of compile_script diagnostics (warnings on success; errors and warnings on failure).
pub fn diag_codes(src: &str, reg: &Registry) -> Vec<&'static str> {
    match script_with_warnings(src, "main", reg) {
        Ok((_, w)) => w.iter().map(|d| d.code.as_str()).collect(),
        Err(d) => d.iter().map(|d| d.code.as_str()).collect(),
    }
}

/// The body of a stop point (the string of the last argument). The end is `<end>`.
pub fn text_of(y: &Yield) -> String {
    match y {
        Yield::Stop { args, .. } => args.last().map(Value::to_text).unwrap_or_default(),
        _ => "<end>".to_string(),
    }
}

/// The arguments of a stop point (empty at the end).
pub fn args_of(y: &Yield) -> Vec<Value> {
    match y {
        Yield::Stop { args, .. } => args.clone(),
        _ => Vec::new(),
    }
}

/// The current value of a variable. Fails if it does not exist.
pub fn var(vm: &Vm<'_>, name: &str) -> Value {
    vm.variables()
        .into_iter()
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("変数 {name} がない"))
        .value
}

/// Resumes. For a choice (the first argument is a list), chooses option 0; otherwise returns `()`.
pub fn resume(vm: &mut Vm<'_>) {
    let is_choice = matches!(
        vm.current(),
        Some(Yield::Stop { args, .. }) if matches!(args.first(), Some(Value::List(_)))
    );
    let v = if is_choice {
        Value::Int(0)
    } else {
        Value::Unit
    };
    vm.resume(Input::Return(v)).unwrap();
}

/// Runs to the end (up to `limit` stops at most) and collects the bodies. The end is `<end>`, a runtime error is
/// `<code>`. When starting from a stop, resumes first.
pub fn run_all(vm: &mut Vm<'_>, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    if vm.is_stopped() {
        resume(vm);
    }
    for _ in 0..limit {
        match vm.run() {
            Ok(Yield::End) => {
                out.push("<end>".to_string());
                break;
            }
            Ok(y) => {
                out.push(text_of(&y));
                resume(vm);
            }
            Err(e) => {
                out.push(format!("<{}>", e.kind.code()));
                break;
            }
        }
    }
    out
}

/// The bodies when compiled and run to the end with settings `cfg` ([`run_all`]).
pub fn texts_with(src: &str, reg: &Registry, cfg: VmConfig, limit: usize) -> Vec<String> {
    let prog = compile_ok(src, reg);
    let mut vm = Vm::new(&prog, reg, cfg).unwrap();
    run_all(&mut vm, limit)
}

/// An English text table.
pub fn table(pairs: &[(&str, &str)]) -> TextTable {
    let mut t = TextTable::new("en");
    for (k, v) in pairs {
        t.insert(*k, *v).unwrap();
    }
    t
}

/// The modules as scripts.
pub fn scripts<'a>(modules: &[(&'a str, &'a str)]) -> Vec<Source<'a>> {
    modules.iter().map(|(m, s)| Source::script(*m, s)).collect()
}

/// Compiles every module as a script file.
pub fn script_modules_with_warnings(
    modules: &[(&str, &str)],
    registry: &Registry,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    compile(&scripts(modules), registry, &CompileOptions::default())
}

/// [`script_modules_with_warnings`] without the warnings.
pub fn compile_script_modules(
    modules: &[(&str, &str)],
    registry: &Registry,
) -> Result<Program, Vec<Diagnostic>> {
    script_modules_with_warnings(modules, registry).map(|(p, _)| p)
}

/// Compiles one module as a script file (`name.script.yomi`), so script syntax gives no `script_syntax_in_core`.
pub fn script_with_warnings(
    src: &str,
    module: &str,
    registry: &Registry,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    script_modules_with_warnings(&[(module, src)], registry)
}

/// [`script_with_warnings`] without the warnings.
pub fn script(src: &str, module: &str, registry: &Registry) -> Result<Program, Vec<Diagnostic>> {
    script_with_warnings(src, module, registry).map(|(p, _)| p)
}

/// The same as [`script_with_warnings`], under the name the VM tests use.
pub fn compile_script_with_warnings(
    src: &str,
    module: &str,
    registry: &Registry,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    script_with_warnings(src, module, registry)
}

/// The same as [`script`], under the name the VM tests use.
pub fn compile_script(
    src: &str,
    module: &str,
    registry: &Registry,
) -> Result<Program, Vec<Diagnostic>> {
    script(src, module, registry)
}

/// The modules as the core language.
pub fn compile_modules(
    modules: &[(&str, &str)],
    registry: &Registry,
) -> Result<Program, Vec<Diagnostic>> {
    let sources: Vec<Source<'_>> = modules.iter().map(|(m, s)| Source::core(*m, s)).collect();
    compile(&sources, registry, &CompileOptions::default()).map(|(p, _)| p)
}

/// Runs `f` on a thread with a 1 MiB stack, to confirm that deep nesting does not crash even in debug builds. Where threads
/// cannot be made (wasm), it runs on the current thread, whose stack is about as large. The environment variable
/// `YOMI_TEST_STACK_KB` changes the size, to measure how much stack the tests need (`tools/stack-min.sh`).
pub fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    if cfg!(target_family = "wasm") {
        return f();
    }
    let kb: usize = std::env::var("YOMI_TEST_STACK_KB")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1024);
    std::thread::Builder::new()
        .stack_size(kb * 1024)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap()
}

/// Compile options together with what the public API takes as sources: the kinds of modules, the save migration file and
/// frozen schemas. [`OptionsExt`] builds them and [`compile_modules_with_options`] compiles with them.
#[derive(Clone, Default)]
pub struct TestOptions {
    options: CompileOptions,
    kinds: Vec<(String, SourceKind)>,
    files: Vec<(SourceKind, String, String)>,
}

impl TestOptions {
    pub fn entry_label(mut self, label: &str) -> Self {
        self.options = self.options.entry_label(label);
        self
    }

    pub fn require_text_ids(mut self, on: bool) -> Self {
        self.options = self.options.require_text_ids(on);
        self
    }

    pub fn migrate(mut self, on: bool) -> Self {
        self.options = self.options.migrate(on);
        self
    }
}

/// The parts of the internal compile options that the public API takes as sources.
pub trait OptionsExt: Sized {
    fn into_test(self) -> TestOptions;

    /// The kind of a module (modules are the core language otherwise).
    fn module_kind(self, module: &str, kind: SourceKind) -> TestOptions {
        let mut o = self.into_test();
        o.kinds.push((module.to_string(), kind));
        o
    }

    /// The save migration file, as `save.migrations.yomi`.
    fn migrations(self, source: &str) -> TestOptions {
        self.migrations_at("save.migrations.yomi", source)
    }

    fn migrations_at(self, path: &str, source: &str) -> TestOptions {
        let mut o = self.into_test();
        o.files
            .push((SourceKind::Migrations, path.to_string(), source.to_string()));
        o
    }

    fn frozen_schema(self, path: &str, source: &str) -> TestOptions {
        let mut o = self.into_test();
        o.files
            .push((SourceKind::Schema, path.to_string(), source.to_string()));
        o
    }
}

impl OptionsExt for CompileOptions {
    fn into_test(self) -> TestOptions {
        TestOptions {
            options: self,
            ..TestOptions::default()
        }
    }
}

impl OptionsExt for TestOptions {
    fn into_test(self) -> TestOptions {
        self
    }
}

/// Options that [`compile_modules_with_options`] takes: [`CompileOptions`] or [`TestOptions`].
pub trait AsTestOptions {
    fn test_options(&self) -> TestOptions;
}

impl AsTestOptions for CompileOptions {
    fn test_options(&self) -> TestOptions {
        self.clone().into_test()
    }
}

impl AsTestOptions for TestOptions {
    fn test_options(&self) -> TestOptions {
        self.clone()
    }
}

/// Compiles the modules (the core language, unless the options give a kind) with the files of the options.
pub fn compile_modules_with_options(
    modules: &[(&str, &str)],
    registry: &Registry,
    options: &impl AsTestOptions,
) -> Result<(Program, Vec<Diagnostic>), Vec<Diagnostic>> {
    let o = options.test_options();
    let mut sources: Vec<Source<'_>> = modules
        .iter()
        .map(|(m, s)| {
            let kind = o
                .kinds
                .iter()
                .rev()
                .find(|(name, _)| name == m)
                .map_or(SourceKind::Core, |(_, k)| *k);
            Source::new(kind, *m, s)
        })
        .collect();
    for (kind, path, text) in &o.files {
        sources.push(Source::new(*kind, path.as_str(), text));
    }
    compile(&sources, registry, &o.options)
}
