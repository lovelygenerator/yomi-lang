//! Inputs shared by the benchmarks of Yomi: the load scripts in `examples/bench`, and fixtures for saves, migration,
//! dialects and contracts. `benches/time.rs` measures wall time with criterion; `benches/count.rs` counts instructions
//! with gungraun (Callgrind).

use yomi_contract::{Contract, ContractHost, input_values};
use yomi_core::tools::dialect::Dialect;
use yomi_core::tools::explore::{ExploreConfig, ExploreHost, ExploreReport, explore_with};
use yomi_core::{
    CompileOptions, Identity, Input, Program, Registry, Source, SourceKind, Sugar, Value, Vm,
    VmConfig, Yield, compile,
};

/// The root of the repository.
fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

const SAY: &str = "ui::say";
const SAY_AS: &str = "ui::say_as";
const CHOOSE: &str = "ui::choose";

/// The registry of `yomi run` without the host packages: the standard packages, the dialect package, and stop commands
/// bound to plain lines, quote lines and choices.
pub fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>(SAY).expect("registers once");
    r.stop::<(Option<Identity>, String), ()>(SAY_AS)
        .expect("registers once");
    r.stop::<(Vec<String>, Vec<Option<String>>), i64>(CHOOSE)
        .expect("registers once");
    yomi_std::register_all(&mut r).expect("the standard packages register");
    r.package::<Dialect>()
        .expect("the dialect package registers");
    r.bind(Sugar::Plain, SAY).expect("binds");
    r.bind(Sugar::Quote, SAY_AS).expect("binds");
    r.bind(Sugar::Choice, CHOOSE).expect("binds");
    r
}

/// The answer to a stop: the first option of a choice, `()` otherwise.
fn answer(registry: &Registry, stop: &Yield) -> Input {
    match stop {
        Yield::Stop { command, .. } if registry.command(*command).name == CHOOSE => {
            Input::Return(Value::Int(0))
        }
        _ => Input::Return(Value::Unit),
    }
}

/// The names of the load scripts (the directories in `examples/bench`), sorted.
pub fn script_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root().join("examples/bench"))
        .expect("examples/bench exists")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The source of the load script `name`: its text and its kind.
pub fn script(name: &str) -> (String, SourceKind) {
    let dir = root().join("examples/bench").join(name);
    let dsl = dir.join("main.script.yomi");
    if dsl.exists() {
        (read(&dsl), SourceKind::Script)
    } else {
        (read(&dir.join("main.yomi")), SourceKind::Core)
    }
}

/// Compiles one module, panicking on errors.
pub fn compile_one(text: &str, kind: SourceKind, registry: &Registry) -> Program {
    compile_with(
        &[Source::new(kind, "main", text)],
        registry,
        &CompileOptions::default(),
    )
}

fn compile_with(sources: &[Source<'_>], registry: &Registry, options: &CompileOptions) -> Program {
    match compile(sources, registry, options) {
        Ok((program, _)) => program,
        Err(d) => panic!("{d:?}"),
    }
}

/// A compiled program with its registry.
pub struct Compiled {
    /// The registry the program was compiled with.
    pub registry: Registry,
    /// The program.
    pub program: Program,
}

impl Compiled {
    /// Compiles the load script `name`.
    pub fn script(name: &str) -> Self {
        let registry = registry();
        let (text, kind) = script(name);
        let program = compile_one(&text, kind, &registry);
        Self { registry, program }
    }
}

fn unlimited() -> VmConfig {
    VmConfig::default().max_cost_per_run(None)
}

/// Runs a program from its start label to the end, answering every stop with `()`. Returns the number of stops.
pub fn run_to_end(program: &Program, registry: &Registry) -> usize {
    let mut vm = Vm::new(program, registry, unlimited()).expect("the VM starts");
    finish(&mut vm, registry)
}

fn finish(vm: &mut Vm<'_>, registry: &Registry) -> usize {
    let mut stops = 0;
    loop {
        match vm.run().expect("the script runs") {
            stop @ Yield::Stop { .. } => {
                stops += 1;
                vm.resume(answer(registry, &stop))
                    .expect("the stop takes the answer");
            }
            _ => return stops,
        }
    }
}

/// A script with a large state saved at a stop point: 2000 items in a list, 1000 entries in a map, 100 lines of
/// history and persistent data.
const SAVE_SCRIPT: &str = r#"struct Item { id: str, count: int, tags: list<str> }
save var bag: list<Item> = []
save var gold: map<str, int> = map {}
persistent var seen_quests: map<str, int> = map {}

label start {
    let mut i = 0
    while i < 2000 {
        bag.push(Item { id: "item${i}", count: i, tags: ["a", "b${i % 7}"] })
        i += 1
    }
    let mut j = 0
    while j < 1000 {
        gold["town${j}"] = j * 3
        seen_quests["quest${j}"] = j
        j += 1
    }
    let mut k = 0
    while k < 100 {
        進む ${k}
        k += 1
    }
    ここで保存する #here
    終わり
}
"#;

/// A program stopped at the point of [`SAVE_SCRIPT`]'s save, with its save, persistent data and compiled bytes.
pub struct Saved {
    /// The program and the registry.
    pub compiled: Compiled,
    /// The save made at `#here`.
    pub save: Vec<u8>,
    /// The persistent data at `#here`.
    pub persistent: Vec<u8>,
    /// The program as bytes (`Program::to_bytes`).
    pub program_bytes: Vec<u8>,
}

impl Saved {
    /// Runs [`SAVE_SCRIPT`] to `#here` and saves.
    pub fn new() -> Self {
        let registry = registry();
        let program = compile_one(SAVE_SCRIPT, SourceKind::Script, &registry);
        let (save, persistent) = {
            let vm = stopped_at_here(&program, &registry);
            (
                vm.save().expect("saves"),
                vm.save_persistent().expect("saves persistent data"),
            )
        };
        let program_bytes = program.to_bytes(&registry).expect("the program fits");
        Self {
            compiled: Compiled { registry, program },
            save,
            persistent,
            program_bytes,
        }
    }

    /// A VM stopped at `#here`.
    pub fn vm(&self) -> Vm<'_> {
        stopped_at_here(&self.compiled.program, &self.compiled.registry)
    }

    /// Loads the save and runs to the end. Returns the number of stops after `#here`.
    pub fn load(&self) -> usize {
        let (mut vm, _) = Vm::load(
            &self.compiled.program,
            &self.compiled.registry,
            unlimited(),
            &self.save,
        )
        .expect("the save loads");
        vm.resume(Input::Return(Value::Unit))
            .expect("the stop at #here takes ()");
        finish(&mut vm, &self.compiled.registry)
    }

    /// Loads the persistent data into a new VM.
    pub fn load_persistent(&self) {
        let mut vm = Vm::new(&self.compiled.program, &self.compiled.registry, unlimited())
            .expect("the VM starts");
        vm.load_persistent(&self.persistent)
            .expect("the persistent data loads");
    }

    /// Reads the program back from its bytes.
    pub fn load_program(&self) -> Program {
        Program::from_bytes(&self.program_bytes, &self.compiled.registry)
            .expect("the program loads")
    }
}

impl Default for Saved {
    fn default() -> Self {
        Self::new()
    }
}

/// A VM that owns its program, stopped at the point of [`SAVE_SCRIPT`]'s save (the input of the save benchmark).
pub fn stopped_for_save() -> Vm<'static> {
    let registry = std::sync::Arc::new(registry());
    let program = std::sync::Arc::new(compile_one(SAVE_SCRIPT, SourceKind::Script, &registry));
    let mut vm = Vm::new_shared(program, registry.clone(), unlimited()).expect("the VM starts");
    advance_to_here(&mut vm, &registry);
    vm
}

fn stopped_at_here<'a>(program: &'a Program, registry: &'a Registry) -> Vm<'a> {
    let mut vm = Vm::new(program, registry, unlimited()).expect("the VM starts");
    advance_to_here(&mut vm, registry);
    vm
}

fn advance_to_here(vm: &mut Vm<'_>, registry: &Registry) {
    loop {
        match vm.run().expect("the script runs") {
            Yield::Stop { id: Some(id), .. } if id == "here" => return,
            stop @ Yield::Stop { .. } => vm
                .resume(answer(registry, &stop))
                .expect("the stop takes the answer"),
            other => panic!("ended before #here: {other:?}"),
        }
    }
}

fn migration_script(item: &str, make: &str) -> String {
    format!(
        "{item}\nsave var bag: list<Item> = []\nlabel start {{\n    let mut i = 0\n    while i < 2000 {{\n        bag.push({make})\n        i += 1\n    }}\n    ここで保存する #here\n    終わり\n}}\n"
    )
}

const OLD_SCHEMA: &str = "\nmodule main {\n    struct Item { id: str, count: int }\n    save var bag: list<main::Item>\n}\n";

const MIGRATIONS: &str = "migrate 2 {\n    convert type v1::main::Item -> main::Item = |it| main::Item { id: it.id, amount: it.count * 10 }\n}\n";

fn fnv(body: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in body.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// A save of an old version (2000 items of an old struct) and a new program that converts them with `convert type`.
pub struct Migration {
    /// The new program and the registry.
    pub compiled: Compiled,
    /// The save made by the old program at `#here`.
    pub old_save: Vec<u8>,
}

impl Migration {
    /// Makes the old save and compiles the new program.
    pub fn new() -> Self {
        let registry = registry();
        let old = compile_one(
            &migration_script(
                "struct Item { id: str, count: int }",
                "Item { id: \"item${i}\", count: i }",
            ),
            SourceKind::Script,
            &registry,
        );
        let old_save = stopped_at_here(&old, &registry).save().expect("saves");
        let frozen = format!("schema 1 hash \"{}\"\n{OLD_SCHEMA}", fnv(OLD_SCHEMA));
        let new_text = migration_script(
            "struct Item { id: str, amount: int }",
            "Item { id: \"item${i}\", amount: i }",
        );
        let sources = [
            Source::script("main", &new_text),
            Source::new(SourceKind::Migrations, "save.migrations.yomi", MIGRATIONS),
            Source::new(SourceKind::Schema, "schema/v1.schema.yomi", &frozen),
        ];
        let program = compile_with(&sources, &registry, &CompileOptions::default());
        Self {
            compiled: Compiled { registry, program },
            old_save,
        }
    }

    /// Loads the old save into the new program, converting every item.
    pub fn load(&self) -> Vm<'_> {
        Vm::load(
            &self.compiled.program,
            &self.compiled.registry,
            unlimited(),
            &self.old_save,
        )
        .expect("the old save loads")
        .0
    }
}

impl Default for Migration {
    fn default() -> Self {
        Self::new()
    }
}

/// A converter for `name = number` lines: each becomes `pub fn name() -> int { return number }`.
const KV: &str = r#"use dialect

pub fn lower(input: dialect::Input) -> dialect::Lowered {
    let mut core = ""
    let mut lines: list<int> = []
    let mut spans: list<dialect::Span> = []
    let mut problems: list<dialect::Problem> = []
    let mut n = 0
    for line in input.src.lines() {
        n += 1
        let t = line.trim()
        if t == "" {
            continue
        }
        let parts = t.split("=")
        if parts.len() != 2 {
            problems.push(dialect::Problem::error(n, 1, "expected name = number"))
            continue
        }
        let name = parts[0].trim()
        let value = parts[1].trim()
        let at = lines.len() + 1
        let eq = line.find("=").unwrap_or(0)
        spans.push(dialect::Span::new(at, 8, name.len(), n, line.find(name).unwrap_or(0) + 1, name.len()))
        spans.push(dialect::Span::new(at + 1, 12, value.len(), n, eq + 2 + parts[1].find(value).unwrap_or(0), value.len()))
        core = "${core}pub fn ${name}() -> int {\n    return ${value}\n}\n"
        lines.push(n)
        lines.push(n)
        lines.push(n)
    }
    let mut b = dialect::Builder::new()
    b.core = core
    b.lines = lines
    b.spans = spans
    b.problems = problems
    return b.finish()
}
"#;

/// A dialect file of `lines` lines for the `kv` converter, and the options that use it.
pub struct DialectInput {
    /// The text of the dialect file.
    pub text: String,
    /// The compile options naming the converter.
    pub options: CompileOptions,
    /// The registry.
    pub registry: Registry,
}

impl DialectInput {
    /// Makes a dialect file of `lines` lines.
    pub fn new(lines: usize) -> Self {
        let text = (0..lines).map(|i| format!("v{i} = {i}\n")).collect();
        Self {
            text,
            options: CompileOptions::default().dialect("kv", "kv"),
            registry: registry(),
        }
    }

    fn sources(&self) -> [Source<'_>; 3] {
        [
            Source::core("kv", KV),
            Source::dialect("values", "kv", &self.text),
            Source::core(
                "main",
                "use values\n\nfn first() -> int {\n    return values::v0()\n}\n",
            ),
        ]
    }

    /// Runs `lower` on the dialect file only.
    pub fn lower(&self) -> usize {
        let lowered = yomi_core::tools::dialect::lower_dialect(
            &self.sources(),
            &self.registry,
            &self.options,
            "values",
        )
        .expect("the converter runs")
        .expect("values is a dialect file");
        lowered.core.len()
    }

    /// Compiles the converter, the dialect file (lowered) and the module that uses it.
    pub fn compile(&self) -> Program {
        compile_with(&self.sources(), &self.registry, &self.options)
    }
}

/// The approval flow in `examples/approval` with its contract.
pub struct ContractInput {
    /// The program and the registry.
    pub compiled: Compiled,
    /// The contracts.
    pub contracts: Vec<Contract>,
}

impl ContractInput {
    /// Compiles `examples/approval` and parses its contract.
    pub fn new() -> Self {
        let registry = registry();
        let dir = root().join("examples/approval");
        let text = read(&dir.join("approval.script.yomi"));
        let program = compile_with(
            &[Source::script("approval", &text)],
            &registry,
            &CompileOptions::default(),
        );
        let contracts = yomi_contract::parse(&read(&dir.join("approval.contract.yomi")))
            .unwrap_or_else(|e| panic!("{e:?}"));
        Self {
            compiled: Compiled { registry, program },
            contracts,
        }
    }

    /// Explores the flow and checks the contract, as `yomi verify` does.
    pub fn verify(&self) -> ExploreReport {
        let Compiled { registry, program } = &self.compiled;
        let events: Vec<(String, String)> = self
            .contracts
            .iter()
            .flat_map(|c| c.events.iter().cloned())
            .collect();
        let mut inner = Events { registry, events };
        let inputs = input_values(program, registry, &self.contracts);
        let mut host = ContractHost::new(program, registry, &self.contracts, inputs, &mut inner);
        explore_with(program, registry, &ExploreConfig::default(), &mut host)
            .expect("the search runs")
    }
}

impl Default for ContractInput {
    fn default() -> Self {
        Self::new()
    }
}

/// Answers the stop commands of the standard packages, with the events of the contract.
struct Events<'r> {
    registry: &'r Registry,
    events: Vec<(String, String)>,
}

impl ExploreHost for Events<'_> {
    fn answers(&mut self, stop: &Yield) -> Option<Vec<Value>> {
        yomi_std::test_answers_with_events(self.registry, stop, &self.events)
    }
}

/// A program kept as bytes, to measure the start of a game: reading the program back and running it to its first stop.
pub struct Startup {
    /// The registry the program was compiled with.
    pub registry: Registry,
    /// The program as bytes (`Program::to_bytes`).
    pub bytes: Vec<u8>,
}

impl Startup {
    /// The approval flow in `examples/approval`.
    pub fn approval() -> Self {
        let ContractInput { compiled, .. } = ContractInput::new();
        Self::of(compiled)
    }

    /// The load script `name`.
    pub fn script(name: &str) -> Self {
        Self::of(Compiled::script(name))
    }

    fn of(Compiled { registry, program }: Compiled) -> Self {
        let bytes = program.to_bytes(&registry).expect("the program fits");
        Self { registry, bytes }
    }

    /// Reads the program back, starts a VM and runs it to its first stop (or to the end). Returns whether it stopped.
    pub fn start(&self) -> bool {
        let program = Program::from_bytes(&self.bytes, &self.registry).expect("the program loads");
        let mut vm = Vm::new(&program, &self.registry, unlimited()).expect("the VM starts");
        matches!(vm.run().expect("the script runs"), Yield::Stop { .. })
    }
}

/// Sizes in bytes that the budget keeps (`budget.sh`): the save and the persistent data of [`SAVE_SCRIPT`] at its save
/// point, and the program as bytes. Each item is `(name, bytes)`, named like the instruction counts.
pub fn sizes() -> Vec<(String, usize)> {
    let saved = Saved::new();
    vec![
        ("size::save::saved".to_string(), saved.save.len()),
        (
            "size::save_persistent::saved".to_string(),
            saved.persistent.len(),
        ),
        (
            "size::program_bytes::saved".to_string(),
            saved.program_bytes.len(),
        ),
        (
            "size::program_bytes::approval".to_string(),
            Startup::approval().bytes.len(),
        ),
    ]
}
