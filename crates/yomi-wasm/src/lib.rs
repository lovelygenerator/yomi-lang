//! The JavaScript API of [Yomi](https://github.com/lovelygenerator/yomi-lang) for the Web (WebAssembly, through
//! `wasm-bindgen`): check, format, compile, run, save and load scripts from a browser or Node.js, and answer an editor's
//! queries (completion, hover, signatures, definitions, renaming, code actions).
//!
//! ```js
//! import init, { Yomi } from "yomi-wasm";
//!
//! await init();
//! const decls = JSON.stringify({
//!   format: "yomi-decls", version: 3,
//!   commands: [{ name: "ui::say", kind: "stop", params: [{ name: "text", type: "str" }], returns: null }],
//! });
//! const yomi = new Yomi({ lang: "en", decls });
//! const program = yomi.compile([{ name: "main", text: 'label start {\n  @ui::say("hello")\n}\n' }]);
//! const run = program.start();
//! run.next();      // { kind: "stop", command: "ui::say", args: ["hello"], id: null, position: { … }, fiber: 0 }
//! run.save();      // Uint8Array
//! run.resume(null);
//! run.next();      // { kind: "end" }
//! ```
//!
//! - All the packages of `yomi-std`, `yomi-present`, `yomi-sketch` and `yomi-ui`, and `store` of `yomi-store`, are registered. The
//!   host's commands are given as a declaration file (JSON); JavaScript answers their stop commands with `Run.resume`
//!   (with `Run.resumeFiber` for the stops of fibers listed by `Run.waiting`; `Run.failedFibers` tells the fibers that a
//!   runtime error ended, `Run.fibers` those alive and `Run.fiberEvents` those started and ended).
//!   `Run.commandWarnings` tells the warnings that commands left without stopping the script.
//! - The runs of a `Program` answer `store` themselves with one SQLite database in memory. `Program.storeMigrate` makes
//!   its tables, and `Program.storeExport` and `Program.storeImport` give and take the database as bytes (to keep it in
//!   IndexedDB, for example).
//! - Values are passed as the JavaScript values of their JSON form (the form of `Value::to_json`). An `int` beyond
//!   ±(2^53 − 1) cannot be represented exactly by a JavaScript number, so it is rounded.
//! - The clock passed to the VM is JavaScript's `Date.now()`.
//! - Errors are thrown as `Error`s named `YomiError`, with `kind` (`compile`, `decls`, `format`, `value`, `runtime`,
//!   `load`, `rename`, `store`), plus `diagnostics` (for `compile` and `format`) or `code` (for `runtime` and `load`).
//! - A panic (a bug of Yomi) is written to `console.error` with its message and place. The instance cannot be used after
//!   it.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]

mod editor;
mod report;
mod shapes;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use serde_json::{Value as Json, json};
use wasm_bindgen::prelude::*;
use yomi_core::messages::{Lang, Messages};
use yomi_core::reference::Reference;
use yomi_core::tools::clock;
use yomi_core::tools::format::FormatError;
use yomi_core::{
    CompileOptions, Diagnostic, FiberEnd, FiberEvent, FiberId, FiberInfo, FiberState, FromValue,
    Input, LoadError, Program as CoreProgram, Registry, Severity, Source, Timestamp,
    TransitionKind, Ty, UnitKind, Value, Vm, VmConfig, VmError, Yield,
};
use yomi_sketch::play::{TestOptions, run_test};
use yomi_store::{SqliteStore, Store as _, StoreHost};

/// The descriptions and examples of the built-in packages and methods in `lang`.
fn reference(lang: Lang) -> Reference {
    let mut r = Reference::new(lang);
    for t in yomi_std::reference_texts()
        .iter()
        .chain(yomi_present::reference_texts())
        .chain(yomi_sketch::reference_texts())
        .chain(yomi_ui::reference_texts())
        .chain(yomi_store::reference_texts())
    {
        r.add_package_texts(*t)
            .expect("the texts of the built-in packages are checked by their tests");
    }
    r
}

fn messages(lang: Lang) -> Messages {
    let mut m = Messages::new(lang);
    m.add_package_texts(yomi_std::package_texts());
    m.add_package_texts(yomi_present::package_texts());
    m.add_package_texts(yomi_sketch::package_texts());
    m.add_package_texts(yomi_ui::package_texts());
    m.add_package_texts(yomi_store::package_texts());
    m
}

/// `{ data: Float64Array, strings: string[] }`.
/// The fonts of the page, for the layout of `ui`.
struct UiFonts(Option<js_sys::Function>);

/// The pixels that one step of the wheel scrolls in the trees of `ui`.
const UI_WHEEL: f64 = 100.0;

impl yomi_ui::UiHost for UiFonts {
    fn measure(&self, q: &yomi_sketch::gfx::TextQuery<'_>) -> yomi_sketch::gfx::Size {
        let measured = self.0.as_ref().and_then(|f| {
            let args: [JsValue; 5] = [
                q.s.into(),
                q.size.into(),
                q.font.into(),
                q.max_width.into(),
                q.line_height.into(),
            ];
            let size = f
                .apply(&JsValue::NULL, &args.iter().collect::<js_sys::Array>())
                .ok()?;
            let side = |name: &str| js_sys::Reflect::get(&size, &name.into()).ok()?.as_f64();
            Some(yomi_sketch::gfx::Size {
                w: side("w")?,
                h: side("h")?,
            })
        });
        measured.unwrap_or_else(|| yomi_sketch::gfx::estimate_text_size(q))
    }
}

fn shapes_js(shapes: &[yomi_sketch::gfx::Shape]) -> JsValue {
    let shapes = shapes::Shapes::new(shapes);
    let out = js_sys::Object::new();
    let data = js_sys::Float64Array::from(&shapes.data[..]);
    let strings: js_sys::Array = shapes.strings.iter().map(JsValue::from).collect();
    let _ = js_sys::Reflect::set(&out, &"data".into(), &data);
    let _ = js_sys::Reflect::set(&out, &"strings".into(), &strings);
    out.into()
}

fn to_js(value: &Json) -> JsValue {
    parse(&value.to_string())
}

fn parse(json: &str) -> JsValue {
    js_sys::JSON::parse(json).unwrap_or(JsValue::NULL)
}

/// `[…]` of values written as JSON.
fn json_list(items: impl IntoIterator<Item = String>) -> String {
    let items: Vec<String> = items.into_iter().collect();
    format!("[{}]", items.join(","))
}

/// A `YomiError` with `kind` and extra properties.
fn error(kind: &str, message: &str, extra: &[(&str, JsValue)]) -> JsValue {
    let e = js_sys::Error::new(message);
    e.set_name("YomiError");
    let _ = js_sys::Reflect::set(&e, &"kind".into(), &kind.into());
    for (k, v) in extra {
        let _ = js_sys::Reflect::set(&e, &(*k).into(), v);
    }
    e.into()
}

fn diagnostic_json(m: &Messages, d: &Diagnostic) -> Json {
    json!({
        "severity": d.severity.as_str(),
        "code": d.code.as_str(),
        "message": m.diagnostic(d),
        "module": d.module,
        "line": d.line,
        "col": d.col,
    })
}

fn diagnostics_js(m: &Messages, ds: &[Diagnostic]) -> JsValue {
    to_js(&Json::Array(
        ds.iter().map(|d| diagnostic_json(m, d)).collect(),
    ))
}

fn vm_error(m: &Messages, e: &VmError) -> JsValue {
    error("runtime", &m.vm_error(e), &[("code", e.kind.code().into())])
}

fn load_error(m: &Messages, e: &LoadError) -> JsValue {
    let mut extra = vec![("code", e.kind.code().into())];
    if !e.locals.is_empty() {
        extra.push(("locals", to_js(&json!(e.locals))));
    }
    error("load", &m.load_error(e), &extra)
}

fn get(obj: &JsValue, key: &str) -> Option<JsValue> {
    if obj.is_undefined() || obj.is_null() {
        return None;
    }
    js_sys::Reflect::get(obj, &key.into())
        .ok()
        .filter(|v| !v.is_undefined() && !v.is_null())
}

/// The kind of a source given from JavaScript.
enum Kind {
    Core,
    Script,
    /// A file in a dialect, with the dialect's name.
    Dialect(String),
}

/// The sources given as `{ name, text, kind?, dialect? }[]`.
struct Sources(Vec<(String, String, Kind)>);

impl Sources {
    fn read(sources: &JsValue) -> Result<Sources, JsValue> {
        let bad = || {
            error(
                "value",
                "sources must be an array of { name, text, kind? }",
                &[],
            )
        };
        let array: &js_sys::Array = sources.dyn_ref().ok_or_else(bad)?;
        let mut out = Vec::new();
        for item in array.iter() {
            let name = get(&item, "name")
                .and_then(|v| v.as_string())
                .ok_or_else(bad)?;
            let text = get(&item, "text")
                .and_then(|v| v.as_string())
                .ok_or_else(bad)?;
            let kind = match get(&item, "kind").and_then(|v| v.as_string()).as_deref() {
                None | Some("core") => Kind::Core,
                Some("script") => Kind::Script,
                Some("dialect") => match get(&item, "dialect").and_then(|v| v.as_string()) {
                    Some(d) => Kind::Dialect(d),
                    None => {
                        return Err(error(
                            "compile",
                            "a source of kind \"dialect\" needs dialect (the dialect's name)",
                            &[],
                        ));
                    }
                },
                Some(_) => return Err(bad()),
            };
            out.push((name, text, kind));
        }
        Ok(Sources(out))
    }

    fn sources(&self) -> Vec<Source<'_>> {
        self.0
            .iter()
            .map(|(name, text, kind)| match kind {
                Kind::Core => Source::core(name.as_str(), text.as_str()),
                Kind::Script => Source::script(name.as_str(), text.as_str()),
                Kind::Dialect(d) => Source::dialect(name.as_str(), d.as_str(), text.as_str()),
            })
            .collect()
    }
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(message: &str);
}

/// Sends the message and place of a panic to `console.error` (without it, a browser only shows "unreachable executed").
/// The instance that panicked cannot be used afterwards.
fn install_panic_hook() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if cfg!(target_arch = "wasm32") {
        ONCE.call_once(|| {
            std::panic::set_hook(Box::new(|info| {
                console_error(&format!("yomi-wasm panicked: {info}"))
            }))
        });
    }
}

/// The registry, the language of texts and the compiler.
#[wasm_bindgen]
pub struct Yomi {
    registry: Arc<Registry>,
    messages: Arc<Messages>,
    editor: yomi_core::tools::editor::Workspace,
    /// The compile options (the dialects).
    options: CompileOptions,
}

#[wasm_bindgen]
impl Yomi {
    /// Makes one from `{ lang?, decls? }`: `lang` is a language tag for texts (`en` by default), `decls` a declaration
    /// file (JSON) of the host's commands, variables and types, added after the built-in packages.
    #[wasm_bindgen(constructor)]
    pub fn new(options: Option<JsValue>) -> Result<Yomi, JsValue> {
        install_panic_hook();
        let options = options.unwrap_or(JsValue::UNDEFINED);
        let lang = get(&options, "lang")
            .and_then(|v| v.as_string())
            .map_or(Lang::En, |t| Lang::from_tag(&t));
        let m = messages(lang);
        let mut reg = Registry::new();
        let builtin = yomi_std::register_all(&mut reg)
            .and_then(|()| yomi_present::register(&mut reg))
            .and_then(|()| yomi_sketch::register(&mut reg))
            .and_then(|()| yomi_ui::register(&mut reg))
            .and_then(|()| yomi_store::register(&mut reg));
        let builtin = builtin.and_then(|()| reg.package::<yomi_core::tools::dialect::Dialect>());
        if let Err(e) = builtin {
            return Err(error("decls", &e.to_string(), &[]));
        }
        if let Some(decls) = get(&options, "decls") {
            let text = decls
                .as_string()
                .ok_or_else(|| error("value", "decls must be a string of JSON", &[]))?;
            reg.add_decls(&text)
                .map_err(|e| error("decls", &m.decl_error(&e), &[]))?;
        }
        let mut compile_options = CompileOptions::default();
        if let Some(dialects) = get(&options, "dialects") {
            let bad = || error("value", "dialects must be an object of strings", &[]);
            let entries = js_sys::Object::entries(dialects.dyn_ref().ok_or_else(bad)?);
            for pair in entries.iter() {
                let pair: js_sys::Array = pair.dyn_into().map_err(|_| bad())?;
                let (Some(name), Some(module)) = (pair.get(0).as_string(), pair.get(1).as_string())
                else {
                    return Err(bad());
                };
                compile_options = compile_options.dialect(&name, &module);
            }
        }
        reg.set_reference(Some(reference(lang)));
        let mut editor = yomi_core::tools::editor::Workspace::new(reg.clone());
        editor.set_options(compile_options.clone());
        Ok(Yomi {
            editor,
            registry: Arc::new(reg),
            messages: Arc::new(m),
            options: compile_options,
        })
    }

    /// Changes the language of texts (messages, and descriptions of commands, types and methods in completion and hover).
    #[wasm_bindgen(js_name = setLang)]
    pub fn set_lang(&mut self, lang: &str) {
        let lang = Lang::from_tag(lang);
        self.messages = Arc::new(messages(lang));
        let mut reg = (*self.registry).clone();
        reg.set_reference(Some(reference(lang)));
        self.editor = yomi_core::tools::editor::Workspace::new(reg.clone());
        self.editor.set_options(self.options.clone());
        self.registry = Arc::new(reg);
    }

    /// Compiles the sources and returns every diagnostic (errors and warnings).
    pub fn check(&mut self, sources: JsValue) -> Result<JsValue, JsValue> {
        let src = Sources::read(&sources)?;
        // The workspace keeps the last results, also for the editor queries on the same sources
        self.editor.set_sources(&src.sources());
        let ds = self.editor.diagnostics();
        Ok(diagnostics_js(&self.messages, &ds))
    }

    /// Compiles the sources. Throws a `YomiError` (`compile`, with `diagnostics`) if there is an error.
    pub fn compile(&mut self, sources: JsValue) -> Result<Program, JsValue> {
        let src = Sources::read(&sources)?;
        self.editor.set_sources(&src.sources());
        let program = self.editor.program();
        let ds = self.editor.diagnostics();
        match program {
            Some(program) => Ok(Program {
                program,
                registry: Arc::clone(&self.registry),
                messages: Arc::clone(&self.messages),
                warnings: ds,
                store: new_store()?,
            }),
            None => {
                let first = ds
                    .iter()
                    .find(|d| d.severity == Severity::Error)
                    .map(|d| self.messages.diagnostic_line(&d.module, d))
                    .unwrap_or_default();
                Err(error(
                    "compile",
                    &first,
                    &[("diagnostics", diagnostics_js(&self.messages, &ds))],
                ))
            }
        }
    }

    /// Formats the source named `name` among the sources. Throws a `YomiError` (`format`) if it cannot.
    pub fn format(&mut self, sources: JsValue, name: &str) -> Result<String, JsValue> {
        let src = Sources::read(&sources)?;
        let all = src.sources();
        let format = match all.iter().find(|s| s.name == name) {
            Some(s) if s.dialect_name().is_some() => {
                self.editor.set_sources(&all);
                match self.editor.format(name) {
                    Some(text) => Ok(text),
                    // No formatting, or the reason why not
                    None => yomi_core::tools::dialect::format_dialect(
                        &all,
                        &self.registry,
                        &self.options,
                        name,
                    )
                    .map(|t| t.unwrap_or_else(|| s.text.to_string()))
                    .map_err(FormatError::Syntax),
                }
            }
            _ => yomi_core::tools::format::format_source_with(
                &all,
                name,
                &self.registry,
                &self.options,
            ),
        };
        match format {
            Ok(text) => Ok(text),
            Err(FormatError::Syntax(ds)) => {
                let first = ds
                    .first()
                    .map(|d| self.messages.diagnostic_line(&d.module, d))
                    .unwrap_or_default();
                Err(error(
                    "format",
                    &first,
                    &[("diagnostics", diagnostics_js(&self.messages, &ds))],
                ))
            }
            Err(_) => {
                let text = match self.messages.lang() {
                    Lang::Ja => {
                        "整形した台本が元と同じ意味と確かめられないので、整形しませんでした"
                    }
                    _ => {
                        "the formatted script would not mean the same as the original, so it was not formatted"
                    }
                };
                Err(error("format", text, &[("diagnostics", to_js(&json!([])))]))
            }
        }
    }
}

#[wasm_bindgen]
impl Yomi {
    /// The ranges to highlight in the dialect file `name`: `{ line, col, len, kind }[]` (`kind` is `keyword`, `name`,
    /// `str`, `number`, `operator` or `comment`). Empty for other files. Unstable.
    #[wasm_bindgen(js_name = dialectTokens)]
    pub fn dialect_tokens(&mut self, sources: JsValue, name: &str) -> Result<JsValue, JsValue> {
        let src = Sources::read(&sources)?;
        self.editor.set_sources(&src.sources());
        let tokens = self.editor.dialect_tokens(name);
        let out: Vec<serde_json::Value> = tokens
            .iter()
            .map(|t| {
                let kind = t.kind.as_str();
                json!({ "line": t.line, "col": t.col, "len": t.len, "kind": kind })
            })
            .collect();
        Ok(to_js(&json!(out)))
    }

    /// What the dialect file `name` lowers to: `{ core, lines, spans, problems, mappingErrors }` as `lower` returned it
    /// (columns in characters), or `null` for other files. Throws a `YomiError` (`compile`, with `diagnostics`) if the
    /// converter cannot be used. Unstable.
    #[wasm_bindgen(js_name = dialectLower)]
    pub fn dialect_lower(&mut self, sources: JsValue, name: &str) -> Result<JsValue, JsValue> {
        let src = Sources::read(&sources)?;
        let all = src.sources();
        let lowered = match yomi_core::tools::dialect::lower_dialect(
            &all,
            &self.registry,
            &self.options,
            name,
        ) {
            Ok(Some(l)) => l,
            Ok(None) => return Ok(JsValue::NULL),
            Err(ds) => {
                let first = ds
                    .first()
                    .map(|d| self.messages.diagnostic_line(&d.module, d))
                    .unwrap_or_default();
                return Err(error(
                    "compile",
                    &first,
                    &[("diagnostics", diagnostics_js(&self.messages, &ds))],
                ));
            }
        };
        let text = all.iter().find(|s| s.name == name).map_or("", |s| s.text);
        let mapping: Vec<String> = lowered
            .mapping_errors(text)
            .iter()
            .map(|e| self.messages.dialect_mapping_error(e))
            .collect();
        let spans: Vec<Json> = lowered
            .spans
            .iter()
            .map(|s| {
                json!({ "coreLine": s.core_line, "coreCol": s.core_col, "coreLen": s.core_len,
                        "line": s.line, "col": s.col, "len": s.len })
            })
            .collect();
        let problems: Vec<Json> = lowered
            .problems
            .iter()
            .map(|p| {
                let fixes: Vec<Json> = p
                    .fixes
                    .iter()
                    .map(|f| {
                        let edits: Vec<Json> = f
                            .edits
                            .iter()
                            .map(|e| json!({ "line": e.line, "col": e.col, "len": e.len, "text": e.text }))
                            .collect();
                        json!({ "title": f.title, "edits": edits })
                    })
                    .collect();
                json!({ "line": p.line, "col": p.col, "severity": p.severity.as_str(), "message": p.message, "fixes": fixes })
            })
            .collect();
        Ok(to_js(&json!({
            "core": lowered.core,
            "lines": lowered.lines,
            "spans": spans,
            "problems": problems,
            "mappingErrors": mapping,
        })))
    }
}

/// A compiled program.
#[wasm_bindgen]
pub struct Program {
    program: Arc<CoreProgram>,
    registry: Arc<Registry>,
    messages: Arc<Messages>,
    warnings: Vec<Diagnostic>,
    store: Store,
}

/// The store that answers `store` for every run of a program.
type Store = Rc<RefCell<StoreHost<SqliteStore>>>;

fn new_store() -> Result<Store, JsValue> {
    let store = SqliteStore::open_in_memory().map_err(|e| error("store", &e.to_string(), &[]))?;
    Ok(Rc::new(RefCell::new(StoreHost::new(store))))
}

fn store_error(e: &yomi_store::Error) -> JsValue {
    error(
        "store",
        &e.message,
        &[("code", format!("{:?}", e.kind).into())],
    )
}

fn config(options: &JsValue) -> VmConfig {
    let mut cfg =
        VmConfig::default().clock(|| Timestamp::from_unix_millis(js_sys::Date::now() as i64));
    if let Some(seed) = get(options, "seed").and_then(|v| v.as_f64()) {
        cfg.seed = seed as u64;
    }
    if let Some(start) = get(options, "start").and_then(|v| v.as_string()) {
        cfg.start = start;
    }
    if let Some(on) = get(options, "recordFibers").and_then(|v| v.as_bool()) {
        cfg.record_fibers = on;
    }
    cfg
}

/// Reads JavaScript values as values of the parameter types.
fn read_args(program: &CoreProgram, params: &[Ty], args: &JsValue) -> Result<Vec<Value>, JsValue> {
    let Some(args) = args.dyn_ref::<js_sys::Array>() else {
        return Ok(Vec::new());
    };
    args.iter()
        .zip(params)
        .map(|(a, ty)| read_value(program, ty, &a))
        .collect()
}

fn read_value(program: &CoreProgram, ty: &Ty, value: &JsValue) -> Result<Value, JsValue> {
    let text = if value.is_undefined() {
        "null".to_string()
    } else {
        js_sys::JSON::stringify(value)
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_else(|| "null".to_string())
    };
    program
        .value_from_json(ty, &text)
        .map_err(|e| error("value", &format!("{text}: {e}"), &[]))
}

fn value_js(value: &Value) -> JsValue {
    js_sys::JSON::parse(&value.to_json()).unwrap_or(JsValue::NULL)
}

#[wasm_bindgen]
impl Program {
    /// The warnings of the compilation.
    #[wasm_bindgen(getter)]
    pub fn warnings(&self) -> JsValue {
        diagnostics_js(&self.messages, &self.warnings)
    }

    /// Makes a run from `{ seed?, start?, label?, args? }`. With `label`, the VM has no start label and the label is
    /// started with `args`; otherwise the run starts from the start label (`start`, by default `"start"`).
    pub fn start(&self, options: Option<JsValue>) -> Result<Run, JsValue> {
        let options = options.unwrap_or(JsValue::UNDEFINED);
        let mut cfg = config(&options);
        let label = get(&options, "label").and_then(|v| v.as_string());
        if label.is_some() {
            cfg.start = String::new();
        }
        let mut vm = Vm::new_shared(Arc::clone(&self.program), Arc::clone(&self.registry), cfg)
            .map_err(|e| vm_error(&self.messages, &e))?;
        if let Some(label) = label {
            let params = self
                .program
                .label_entry(&label)
                .map(|e| e.params().to_vec())
                .unwrap_or_default();
            let args = read_args(
                &self.program,
                &params,
                &get(&options, "args").unwrap_or(JsValue::UNDEFINED),
            )?;
            vm.start_label(&label, args)
                .map_err(|e| vm_error(&self.messages, &e))?;
        }
        Ok(self.run(vm))
    }

    /// The paths of the `#[test]` `fn`s and labels, in the order they run.
    pub fn tests(&self) -> Vec<String> {
        self.program
            .tests()
            .iter()
            .map(|t| t.name().to_string())
            .collect()
    }

    /// Runs the tests whose path contains `filter` (all without it), each in a new VM without a start label and with its
    /// seed. `recordings` is an object from the names of `play::recorded` to the texts of the recordings. Returns
    /// `{ name, ok, frames?, error? }` for each, where `frames` is the frames a label gave to the game and `error` is
    /// `{ message, code, module, line }`.
    #[wasm_bindgen(js_name = runTests)]
    pub fn run_tests(&self, filter: Option<String>, recordings: Option<js_sys::Object>) -> JsValue {
        let mut options = TestOptions::new()
            .player(yomi_ui::UiPlayer::default())
            .recordings(|name| {
                js_sys::Reflect::get(recordings.as_ref()?, &JsValue::from_str(name))
                    .ok()?
                    .as_string()
            });
        let results: Vec<Json> = self
            .program
            .tests()
            .iter()
            .filter(|t| filter.as_deref().is_none_or(|f| t.name().contains(f)))
            .map(|t| {
                let report = run_test(&self.program, &self.registry, t, &mut options);
                let mut result = json!({ "name": t.name(), "ok": report.error.is_none() });
                if t.is_label() {
                    result["frames"] = report.frames.into();
                }
                if let Some(e) = report.error {
                    result["error"] = json!({
                        "message": self.messages.vm_error(&e),
                        "code": e.kind.code(),
                        "module": e.module,
                        "line": e.line,
                    });
                }
                result
            })
            .collect();
        to_js(&Json::Array(results))
    }

    /// Makes a run from a save. Throws a `YomiError` (`load`) if it cannot be loaded.
    pub fn load(&self, bytes: &[u8], options: Option<JsValue>) -> Result<Run, JsValue> {
        let options = options.unwrap_or(JsValue::UNDEFINED);
        let (vm, _) = Vm::load_shared(
            Arc::clone(&self.program),
            Arc::clone(&self.registry),
            config(&options),
            bytes,
        )
        .map_err(|e| load_error(&self.messages, &e))?;
        Ok(self.run(vm))
    }

    fn run(&self, vm: Vm<'static>) -> Run {
        Run {
            vm,
            program: Arc::clone(&self.program),
            registry: Arc::clone(&self.registry),
            messages: Arc::clone(&self.messages),
            store: Rc::clone(&self.store),
            failed: Vec::new(),
            warnings: Vec::new(),
            events: Vec::new(),
            view: yomi_ui::UiView::default(),
        }
    }

    /// Brings the tables of the store up to date with the steps of SQL (`SqliteStore::migrate`: from the step after the
    /// ones already run).
    #[wasm_bindgen(js_name = storeMigrate)]
    pub fn store_migrate(&self, steps: Vec<String>) -> Result<(), JsValue> {
        let steps: Vec<&str> = steps.iter().map(String::as_str).collect();
        self.store
            .borrow_mut()
            .store_mut()
            .migrate(&steps)
            .map_err(|e| error("store", &e.to_string(), &[]))
    }

    /// The database of the store, as the bytes of a SQLite file.
    #[wasm_bindgen(js_name = storeExport)]
    pub fn store_export(&self) -> Result<Vec<u8>, JsValue> {
        let bytes = self
            .store
            .borrow_mut()
            .store_mut()
            .snapshot()
            .map_err(|e| store_error(&e))?;
        Ok(bytes.unwrap_or_default())
    }

    /// Replaces the database of the store with the bytes of a SQLite file (from `storeExport`).
    #[wasm_bindgen(js_name = storeImport)]
    pub fn store_import(&self, bytes: &[u8]) -> Result<(), JsValue> {
        self.store
            .borrow_mut()
            .store_mut()
            .restore(bytes)
            .map_err(|e| store_error(&e))
    }

    /// Returns the labels declared in the scripts and the transitions (`jump`, `call`, `spawn`) between them as
    /// `{ nodes: [{ module, name, line, col }], edges: [{ module, label, toModule, toLabel, kind, line, col }] }`.
    #[wasm_bindgen(js_name = labelGraph)]
    pub fn label_graph(&self) -> JsValue {
        let nodes: Vec<Json> = self
            .program
            .units()
            .into_iter()
            .filter(|u| u.kind == UnitKind::Label)
            .map(|u| {
                json!({
                    "module": u.module,
                    "name": u.name,
                    "line": u.name_at.line,
                    "col": u.name_at.col,
                })
            })
            .collect();
        let edges: Vec<Json> = self
            .program
            .label_transitions()
            .into_iter()
            .map(|t| {
                let kind = match t.kind {
                    TransitionKind::Jump => "jump",
                    TransitionKind::Call => "call",
                    TransitionKind::Spawn => "spawn",
                    _ => "call",
                };
                json!({
                    "module": t.module,
                    "label": t.label,
                    "toModule": t.to_module,
                    "toLabel": t.to_label,
                    "kind": kind,
                    "line": t.at.line,
                    "col": t.at.col,
                })
            })
            .collect();
        to_js(&json!({ "nodes": nodes, "edges": edges }))
    }
}

/// A run of a program.
#[wasm_bindgen]
pub struct Run {
    vm: Vm<'static>,
    program: Arc<CoreProgram>,
    registry: Arc<Registry>,
    messages: Arc<Messages>,
    store: Store,
    /// The fibers that a runtime error ended in the last `next`.
    failed: Vec<Json>,
    /// The warnings of commands in the last `next`.
    warnings: Vec<Json>,
    /// The fibers started and ended in the last `next` (a `next` that answers `store` runs the VM several times), as JSON.
    events: Vec<String>,
    /// The focus and the scroll positions of the package `ui`.
    view: yomi_ui::UiView,
}

impl Run {
    fn run_vm(&mut self) -> Result<Yield, JsValue> {
        let r = self.vm.run();
        let m = &self.messages;
        self.failed.extend(self.vm.failed_fibers().iter().map(|f| {
            json!({
                "fiber": f.fiber.get(),
                "code": f.error.kind.code(),
                "message": m.fiber_failure(f),
                "module": f.error.module,
                "label": f.error.label,
                "line": f.error.line,
            })
        }));
        self.warnings
            .extend(self.vm.command_warnings().iter().map(|w| {
                json!({
                    "fiber": w.fiber.get(),
                    "code": w.code,
                    "message": m.command_warning(w),
                    "module": w.module,
                    "label": w.function,
                    "line": w.line,
                })
            }));
        let events = self.vm.fiber_events().iter();
        self.events.extend(events.map(event_json));
        r.map_err(|e| vm_error(m, &e))
    }
}

#[wasm_bindgen]
impl Run {
    /// Runs to the next stop: `{ kind: "stop", command, args, id, position, fiber }`, `{ kind: "end" }` or
    /// `{ kind: "returned", value }`. While stopped (after a load, for example), returns the current stop again.
    /// `fiber` is the number of the flow that stopped (0 for the main flow). With `{ omitArgs: [name, …] }`, `args` is empty
    /// for the stops of these commands (their conversion is skipped).
    #[wasm_bindgen(js_name = next)]
    pub fn step(&mut self, options: Option<JsValue>) -> Result<JsValue, JsValue> {
        self.failed.clear();
        self.warnings.clear();
        self.events.clear();
        let mut y = match self.vm.current() {
            Some(y @ Yield::Stop { .. }) if self.vm.is_stopped() => y.clone(),
            _ => self.run_vm()?,
        };
        while self.answer_store()? {
            y = self.run_vm()?;
        }
        Ok(parse(&match &y {
            Yield::Returned(v) => format!(r#"{{"kind":"returned","value":{}}}"#, v.to_json()),
            _ => self.stop_json(&y, &omitted(options)),
        }))
    }

    /// The flows that a runtime error ended in the last `next` (which goes on with the others), in the order they failed:
    /// `[{ fiber, code, message, module, label, line }]`. Also after a `next` that threw.
    #[wasm_bindgen(js_name = failedFibers)]
    pub fn failed_fibers(&self) -> JsValue {
        to_js(&Json::Array(self.failed.clone()))
    }

    /// The warnings that commands left in the last `next` (which goes on), in the order they happened:
    /// `[{ fiber, code, message, module, label, line }]`. Also after a `next` that threw.
    #[wasm_bindgen(js_name = commandWarnings)]
    pub fn command_warnings(&self) -> JsValue {
        to_js(&Json::Array(self.warnings.clone()))
    }

    /// Swaps in `program` (compiled from edited sources) while keeping the stop point, the variables and the call stack
    /// (`Vm::reload_shared`). Returns `{ resolvedBy }` (`"id"`, `"hash"`, `"similar"` or `"gap"`). Throws a `YomiError`
    /// (`reload`, with `code`: `not_stopped`, `position_lost` or the code of the load error) and keeps the run as it was
    /// when it cannot. For `position_lost`, `locals` has the local variables that are used after the stop point and have no
    /// value to go on with (`module::label::variable`).
    pub fn reload(&mut self, program: &Program) -> Result<JsValue, JsValue> {
        match self.vm.reload_shared(Arc::clone(&program.program)) {
            Ok((vm, report)) => {
                self.vm = vm;
                self.program = Arc::clone(&program.program);
                let by = match report.resolved_by {
                    yomi_core::ResolvedBy::Id => "id",
                    yomi_core::ResolvedBy::Hash => "hash",
                    yomi_core::ResolvedBy::Similar => "similar",
                    yomi_core::ResolvedBy::Gap => "gap",
                    _ => "labelStart",
                };
                Ok(to_js(&json!({ "resolvedBy": by })))
            }
            Err(e) => {
                let message = match &e {
                    yomi_core::ReloadError::Load(l) => self.messages.load_error(l),
                    other => other.code().to_string(),
                };
                let mut extra = vec![("code", e.code().into())];
                if matches!(e, yomi_core::ReloadError::PositionLost(_)) {
                    let locals = self.vm.reload_lost_locals(&program.program);
                    extra.push(("locals", to_js(&json!(locals))));
                }
                Err(error("reload", &message, &extra))
            }
        }
    }

    /// The stops waiting for an answer, in the order they stopped (each like a stop of `next`, with the same options).
    /// Empty when not stopped.
    pub fn waiting(&self, options: Option<JsValue>) -> JsValue {
        if !self.vm.is_stopped() {
            return js_sys::Array::new().into();
        }
        let omit = omitted(options);
        let stops = self.vm.waiting();
        parse(&json_list(stops.iter().map(|y| self.stop_json(y, &omit))))
    }

    /// The shapes of the `frame::next` where the flow `fiber` waits, as `{ data: Float64Array, strings: string[] }`: the
    /// operations in drawing order, each its number, the count of its values and the values. `null` when it does not wait
    /// there.
    pub fn shapes(&self, fiber: u32) -> JsValue {
        let fiber = FiberId::new(fiber);
        let stops = self.vm.waiting();
        let shapes = stops.iter().find_map(|y| match y {
            Yield::Stop {
                command,
                args,
                fiber: f,
                ..
            } if *f == fiber && self.registry.command(*command).name == "frame::next" => {
                Vec::<yomi_sketch::gfx::Shape>::from_value(args.first()?)
            }
            _ => None,
        });
        let Some(shapes) = shapes else {
            return JsValue::NULL;
        };
        shapes_js(&shapes)
    }

    /// One frame of the trees of the package `ui` (the `ui::show` or `ui::frame` that waits, the overlays and the notice) on a screen of
    /// `width` × `height`. `tick` is a `frame::Tick`, the same as for `frame::next` (`null`: only draw; one step of the wheel
    /// scrolls 100 pixels). `measure(text, size, font, maxWidth, lineHeight)`
    /// gives the size `{ w, h }` of a text with the font that the page draws it with (`null` or without it: an estimate).
    /// Gives `{ shapes, event, action, cues }`: the shapes as in `shapes` (with an `Ime` while a text is written), the event
    /// to answer with `resumeFiber(event.fiber, event.value)` (`ui::frame` has one at every tick) or `null`, and the `.action` pressed in an overlay or `null`.
    /// `null` when nothing is shown.
    pub fn ui(
        &mut self,
        width: f64,
        height: f64,
        tick: JsValue,
        measure: Option<js_sys::Function>,
    ) -> Result<JsValue, JsValue> {
        let tick = if tick.is_null() || tick.is_undefined() {
            None
        } else {
            let ty = <yomi_sketch::frame::Tick as yomi_core::YomiType>::ty();
            yomi_sketch::frame::Tick::from_value(&read_value(&self.program, &ty, &tick)?)
        };
        let mut given = tick
            .as_ref()
            .map(yomi_ui::UiInput::from)
            .unwrap_or_default();
        given.wheel *= UI_WHEEL;
        let size = yomi_sketch::gfx::Size {
            w: width,
            h: height,
        };
        let Some(mut frame) = self.view.advance(
            &self.vm,
            &self.registry,
            size,
            &UiFonts(measure),
            tick.as_ref(),
            &given,
        ) else {
            return Ok(JsValue::NULL);
        };
        frame
            .shapes
            .extend(frame.ime.map(yomi_sketch::gfx::Shape::Ime));
        let event = match frame.answer {
            Some((fiber, value)) => parse(&format!(
                r#"{{"fiber":{},"value":{}}}"#,
                fiber.get(),
                value.to_json()
            )),
            None => JsValue::NULL,
        };
        let out = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&out, &"shapes".into(), &shapes_js(&frame.shapes));
        let _ = js_sys::Reflect::set(&out, &"event".into(), &event);
        let _ = js_sys::Reflect::set(&out, &"action".into(), &frame.action.into());
        let cues: js_sys::Array = frame.cues.iter().map(|c| JsValue::from(c.name())).collect();
        let _ = js_sys::Reflect::set(&out, &"cues".into(), &cues);
        Ok(out.into())
    }

    /// Lets `seconds` pass for the flows that wait at a `flow::wait`, and answers those whose time has come, the first to
    /// end first. Whether it answered any (then `next` goes on, also while other flows are still stopped).
    pub fn elapse(&mut self, seconds: f64) -> Result<bool, JsValue> {
        let time = clock::duration(seconds);
        let mut over = clock::waits(&self.vm);
        over.retain(|(_, left)| *left <= time);
        over.sort_by_key(|(_, left)| *left);
        let m = &self.messages;
        clock::pass(&mut self.vm, time).map_err(|e| vm_error(m, &e))?;
        for (fiber, _) in &over {
            self.vm
                .resume_fiber(*fiber, Input::Return(Value::Unit))
                .map_err(|e| vm_error(m, &e))?;
        }
        Ok(!over.is_empty())
    }

    /// The live flows, the main flow first, then by number: `[{ fiber, parent, module, label, arm, state, target, command,
    /// line }]`. `target` is the fiber or the channel it waits for, `command` and `line` those of its stop point.
    pub fn fibers(&self) -> JsValue {
        let stops = self.vm.waiting();
        let command = |fiber| {
            stops.iter().find_map(|y| match y {
                Yield::Stop {
                    command, fiber: f, ..
                } if *f == fiber => Some(self.registry.command(*command).name.as_str()),
                _ => None,
            })
        };
        let fibers = self.vm.fibers().into_iter().filter_map(|f| {
            let mut out = info_json(&self.vm.fiber_info(f)?);
            let (state, target) = match self.vm.fiber_state(f)? {
                FiberState::Running => ("running", None),
                FiberState::Ready => ("ready", None),
                FiberState::Stopped => ("stopped", None),
                FiberState::Joining(t) => ("joining", Some(t.get())),
                FiberState::Receiving(c) => ("receiving", Some(c.get())),
                FiberState::Sending(c) => ("sending", Some(c.get())),
                _ => ("selecting", None),
            };
            out["state"] = state.into();
            out["target"] = target.into();
            out["command"] = command(f).into();
            out["line"] = self.vm.stop_position_of(f).map(|p| p.at.line).into();
            Some(out)
        });
        to_js(&Json::Array(fibers.collect()))
    }

    /// The fibers started and ended in the last `next`, in order, for a run made with `{ recordFibers: true }`:
    /// `{ kind: "started", fiber, parent, module, label, arm }` or `{ kind: "ended", fiber, how, value?, code? }` (`how` is
    /// `"returned"`, `"cancelled"` or `"failed"`). Also after a `next` that threw.
    #[wasm_bindgen(js_name = fiberEvents)]
    pub fn fiber_events(&self) -> JsValue {
        parse(&json_list(self.events.iter().cloned()))
    }

    /// Gives the return value of the stop command where the run stopped.
    pub fn resume(&mut self, value: JsValue) -> Result<(), JsValue> {
        let ty = match self.vm.current() {
            Some(Yield::Stop { command, .. }) => self.registry.command(*command).ret.clone(),
            _ => Ty::Unit,
        };
        let v = read_value(&self.program, &ty, &value)?;
        self.vm
            .resume(Input::Return(v))
            .map_err(|e| vm_error(&self.messages, &e))
    }

    /// Gives the return value of the stop command where the flow `fiber` waits (a `fiber` of `waiting`).
    #[wasm_bindgen(js_name = resumeFiber)]
    pub fn resume_fiber(&mut self, fiber: u32, value: JsValue) -> Result<(), JsValue> {
        let fiber = FiberId::new(fiber);
        let ty = self
            .vm
            .waiting()
            .iter()
            .find_map(|y| match y {
                Yield::Stop {
                    command, fiber: f, ..
                } if *f == fiber => Some(self.registry.command(*command).ret.clone()),
                _ => None,
            })
            .unwrap_or(Ty::Unit);
        let v = read_value(&self.program, &ty, &value)?;
        self.vm
            .resume_fiber(fiber, Input::Return(v))
            .map_err(|e| vm_error(&self.messages, &e))
    }

    /// The save of the current stop.
    pub fn save(&self) -> Result<Vec<u8>, JsValue> {
        self.vm.save().map_err(|e| vm_error(&self.messages, &e))
    }

    /// Starts a label while idle.
    #[wasm_bindgen(js_name = startLabel)]
    pub fn start_label(&mut self, label: &str, args: Option<JsValue>) -> Result<(), JsValue> {
        let args = args.unwrap_or(JsValue::UNDEFINED);
        let params = self
            .program
            .label_entry(label)
            .map(|e| e.params().to_vec())
            .unwrap_or_default();
        let args = read_args(&self.program, &params, &args)?;
        self.vm
            .start_label(label, args)
            .map_err(|e| vm_error(&self.messages, &e))
    }

    /// Calls a `fn` and returns its value.
    #[wasm_bindgen(js_name = callFn)]
    pub fn call_fn(&mut self, name: &str, args: Option<JsValue>) -> Result<JsValue, JsValue> {
        let args = args.unwrap_or(JsValue::UNDEFINED);
        let params = self
            .program
            .fn_entry(name)
            .map(|e| e.params().to_vec())
            .unwrap_or_default();
        let args = read_args(&self.program, &params, &args)?;
        let v = self
            .vm
            .call_fn(name, args)
            .map_err(|e| vm_error(&self.messages, &e))?;
        Ok(value_js(&v))
    }

    /// Whether the run is idle.
    #[wasm_bindgen(js_name = isIdle)]
    pub fn is_idle(&self) -> bool {
        self.vm.is_idle()
    }
}

impl Run {
    /// Answers the waiting stops of `store`. Whether it answered any (then the run goes on).
    fn answer_store(&mut self) -> Result<bool, JsValue> {
        if !self.vm.is_stopped() {
            return Ok(false);
        }
        let mut answered = false;
        for y in self.vm.waiting().to_vec() {
            let Yield::Stop { fiber, .. } = &y else {
                continue;
            };
            let Some(result) = self.store.borrow_mut().answer(&self.registry, &y) else {
                continue;
            };
            let input = result.map_err(|e| store_error(&e))?;
            self.vm
                .resume_fiber(*fiber, input)
                .map_err(|e| vm_error(&self.messages, &e))?;
            answered = true;
        }
        Ok(answered)
    }

    /// A stop as JavaScript sees it, as JSON (`args` empty for the commands in `omit`). Values are written once: an
    /// intermediate tree would cost more than the rest of a frame.
    fn stop_json(&self, y: &Yield, omit: &[String]) -> String {
        let Yield::Stop {
            command,
            args,
            id,
            fiber,
            ..
        } = y
        else {
            return r#"{"kind":"end"}"#.to_string();
        };
        let name = &self.registry.command(*command).name;
        let args = if omit.contains(name) { &[][..] } else { args };
        let position = self.vm.stop_position_of(*fiber).map(
            |p| json!({ "module": p.module, "label": p.label, "line": p.at.line, "col": p.at.col }),
        );
        format!(
            r#"{{"kind":"stop","command":{},"args":{},"id":{},"position":{},"fiber":{}}}"#,
            json!(name),
            json_list(args.iter().map(|a| a.to_json())),
            json!(id),
            json!(position),
            fiber.get(),
        )
    }
}

/// The commands of `omitArgs`.
fn omitted(options: Option<JsValue>) -> Vec<String> {
    options
        .and_then(|o| get(&o, "omitArgs"))
        .and_then(|v| v.dyn_into::<js_sys::Array>().ok())
        .map(|a| a.iter().filter_map(|n| n.as_string()).collect())
        .unwrap_or_default()
}

fn info_json(i: &FiberInfo) -> Json {
    json!({
        "fiber": i.fiber.get(),
        "parent": i.parent.map(|p| p.get()),
        "module": i.module,
        "label": i.label,
        "arm": i.arm,
    })
}

fn event_json(e: &FiberEvent) -> String {
    let (fiber, how) = match e {
        FiberEvent::Started(info) => {
            let mut out = info_json(info);
            out["kind"] = "started".into();
            return out.to_string();
        }
        FiberEvent::Ended { fiber, how, .. } => (fiber.get(), how),
        _ => return "null".to_string(),
    };
    let rest = match how {
        FiberEnd::Returned(v) => format!(r#""returned","value":{}"#, v.to_json()),
        FiberEnd::Failed(code) => format!(r#""failed","code":{}"#, json!(code)),
        _ => r#""cancelled""#.to_string(),
    };
    format!(r#"{{"kind":"ended","fiber":{fiber},"how":{rest}}}"#)
}

#[cfg(test)]
mod tests {
    use super::*;
    use yomi_core::tools::editor::{
        CodeAction, CodeActionKind, Edit, InlayHint, InlayHintKind, Pos, Range, Workspace,
    };

    fn test_registry(lang: Lang) -> Registry {
        let mut reg = Registry::new();
        yomi_std::register_all(&mut reg).unwrap();
        yomi_present::register(&mut reg).unwrap();
        yomi_sketch::register(&mut reg).unwrap();
        yomi_store::register(&mut reg).unwrap();
        reg.package::<yomi_core::tools::dialect::Dialect>().unwrap();
        reg.set_reference(Some(reference(lang)));
        reg
    }

    #[test]
    fn reference_and_messages_load_for_en_and_ja() {
        let _ = reference(Lang::En);
        let _ = reference(Lang::Ja);
        let en = messages(Lang::En);
        let ja = messages(Lang::Ja);

        let reg = test_registry(Lang::En);
        let mut ws = Workspace::new(reg);
        ws.set_sources(&[Source::core("main", "label start {\n  let x = nope\n}\n")]);
        let ds = ws.diagnostics();
        let err = ds.iter().find(|d| d.severity == Severity::Error).unwrap();

        let en_json = diagnostic_json(&en, err);
        assert_eq!(en_json["severity"], "error");
        assert_eq!(en_json["code"], "unknown_name");
        assert_eq!(en_json["module"], "main");
        assert_eq!(en_json["line"], 2);
        assert!(
            en_json["message"]
                .as_str()
                .unwrap()
                .contains("unknown name")
        );

        let ja_json = diagnostic_json(&ja, err);
        assert!(
            ja_json["message"]
                .as_str()
                .unwrap()
                .contains("宣言されていない")
        );
    }

    #[test]
    fn editor_json_helpers_format_kinds_hints_and_ranges() {
        assert_eq!(
            editor::kind_name(&yomi_core::tools::editor::CompletionKind::Field),
            "field"
        );
        assert_eq!(
            editor::kind_name(&yomi_core::tools::editor::SymbolKind::Fn),
            "fn"
        );

        let range = Range {
            start: Pos::new(1, 4),
            end: Pos::new(1, 7),
        };
        assert_eq!(
            editor::range_json(range),
            json!({ "start": { "line": 1, "col": 4 }, "end": { "line": 1, "col": 7 } })
        );

        let param_hint = editor::hint_json(&InlayHint {
            pos: Pos::new(2, 5),
            label: "a:".into(),
            kind: InlayHintKind::Parameter,
        });
        assert_eq!(param_hint["kind"], "parameter");
        let type_hint = editor::hint_json(&InlayHint {
            pos: Pos::new(2, 5),
            label: ": int".into(),
            kind: InlayHintKind::Type,
        });
        assert_eq!(type_hint["kind"], "type");

        let m = messages(Lang::En);
        let edit = Edit {
            source: "items".into(),
            range,
            text: "!".into(),
        };
        let action = CodeAction {
            kind: CodeActionKind::Dialect {
                title: "Flip mark".into(),
            },
            diagnostic: None,
            edits: vec![edit],
            preferred: false,
        };
        assert_eq!(m.code_action(&action.kind), "Flip mark");
    }

    #[test]
    fn prepare_rename_and_dialect_pipeline_match_js_contract() {
        let reg = test_registry(Lang::En);
        let mut ws = Workspace::new(reg.clone());
        let src = "fn add(a: int, b: int) -> int {\n  return a + b\n}\nlabel start {\n  let n = add(1, 2)\n  let _ = n\n}\n";
        ws.set_sources(&[Source::core("main", src)]);
        assert_eq!(
            ws.prepare_rename("main", Pos::new(1, 4)),
            Some(Range {
                start: Pos::new(1, 4),
                end: Pos::new(1, 7),
            })
        );
        assert_eq!(ws.prepare_rename("main", Pos::new(1, 1)), None);
        assert_eq!(ws.references("main", Pos::new(1, 4), false).len(), 1);

        let converter = concat!(
            "use dialect\n",
            "fn lower(input: dialect::Input) -> dialect::Lowered {\n",
            "  let mut problems: list<dialect::Problem> = []\n",
            "  let mut core = \"pub const N: int = 1\\n\"\n",
            "  let mut lines: list<int> = [1]\n",
            "  let mut n = 0\n",
            "  for raw in input.src.lines() {\n",
            "    n += 1\n",
            "    if raw.starts_with(\"!\") {\n",
            "      let fix = dialect::Action::new(\"Use ?\", [dialect::Edit::new(n, 1, 1, \"?\")])\n",
            "      problems.push(dialect::Problem::error(n, 1, \"unexpected !\").with_fix(fix.title, fix.edits))\n",
            "    }\n",
            "  }\n",
            "  let mut b = dialect::Builder::new()\n",
            "  b.core = core\n",
            "  b.lines = lines\n",
            "  b.problems = problems\n",
            "  return b.finish()\n",
            "}\n",
            "fn tokens(input: dialect::Input) -> list<dialect::Token> {\n",
            "  let mut out: list<dialect::Token> = []\n",
            "  let mut n = 0\n",
            "  for raw in input.src.lines() {\n",
            "    n += 1\n",
            "    if raw.starts_with(\"?\") {\n",
            "      out.push(dialect::Token::new(n, 1, 1, dialect::TokenKind::Keyword))\n",
            "    }\n",
            "  }\n",
            "  return out\n",
            "}\n",
            "fn actions(input: dialect::Input, line: int, col: int) -> list<dialect::Action> {\n",
            "  let rows = input.src.lines()\n",
            "  if line >= 1 && line <= rows.len() && rows[line - 1].starts_with(\"?\") {\n",
            "    return [dialect::Action::new(\"Flip mark\", [dialect::Edit::new(line, 1, 1, \"!\")])]\n",
            "  }\n",
            "  return []\n",
            "}\n",
            "fn format(input: dialect::Input) -> Option<str> {\n",
            "  return Some(\"${input.src.trim()}\\n\")\n",
            "}\n",
        );

        let options = CompileOptions::default().dialect("note", "note");
        let sources = vec![
            Source::core("note", converter),
            Source::dialect("items", "note", "? hello\n! bad\n"),
            Source::core("main", "use items\nlabel start {\n  let _ = items::N\n}\n"),
        ];
        ws.set_options(options.clone());
        ws.set_sources(&sources);

        let toks = ws.dialect_tokens("items");
        assert_eq!(toks.len(), 1);
        assert_eq!(
            (
                toks[0].line,
                toks[0].col,
                toks[0].len,
                toks[0].kind.as_str()
            ),
            (1, 1, 1, "keyword")
        );
        assert!(ws.dialect_tokens("main").is_empty());

        let lowered = yomi_core::tools::dialect::lower_dialect(&sources, &reg, &options, "items")
            .unwrap()
            .unwrap();
        assert_eq!(lowered.core, "pub const N: int = 1\n");
        assert_eq!(lowered.lines, vec![1]);
        assert!(lowered.mapping_errors("? hello\n! bad\n").is_empty());
        assert_eq!(lowered.problems.len(), 1);
        assert_eq!(lowered.problems[0].message, "unexpected !");
        assert_eq!(lowered.problems[0].fixes[0].title, "Use ?");
        assert!(
            yomi_core::tools::dialect::lower_dialect(&sources, &reg, &options, "main")
                .unwrap()
                .is_none()
        );

        let acts = ws.dialect_actions("items", Pos::new(1, 1));
        assert_eq!(acts.len(), 1);
        assert_eq!(acts[0].edits[0].text, "!");
        assert!(ws.dialect_actions("main", Pos::new(1, 1)).is_empty());
        assert_eq!(ws.format("items").as_deref(), Some("? hello\n! bad\n"));
    }
}
