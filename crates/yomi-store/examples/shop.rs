//! A shop kept in SQLite (`examples/shop.script.yomi`): the script reads and writes heroes and items through `store`, and
//! the host answers with a [`StoreHost`] over a [`SqliteStore`].
//!
//! `cargo run -p yomi-store --example shop`

use yomi_core::{
    CompileOptions, Input, Registry, Source, Sugar, Value, Vm, VmConfig, Yield, compile,
};
use yomi_store::{SqliteStore, StoreHost};

/// The schema, one step per version. Only add steps at the end.
const MIGRATIONS: &[&str] = &[
    "CREATE TABLE hero (id INTEGER PRIMARY KEY, name TEXT NOT NULL, gold INTEGER NOT NULL);
     CREATE TABLE item (id INTEGER PRIMARY KEY, owner INTEGER NOT NULL, name TEXT NOT NULL);",
];

/// Runs the shop and returns the lines the script showed.
pub fn run(source: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::say")?;
    yomi_store::register(&mut reg)?;
    reg.bind(Sugar::Plain, "ui::say")?;
    let (program, _warnings) = compile(
        &[Source::script("shop", source)],
        &reg,
        &CompileOptions::default(),
    )
    .map_err(|d| format!("{d:?}"))?;

    // A file keeps the rows between runs; `open_in_memory` forgets them at the end.
    let mut store = SqliteStore::open_in_memory()?;
    store.migrate(MIGRATIONS)?;
    let mut host = StoreHost::new(store);

    let mut vm = Vm::new(&program, &reg, VmConfig::default())?;
    let mut shown = Vec::new();
    loop {
        let y = vm.run()?;
        // A stop at a command of `store`: the store answers it
        if let Some(answer) = host.answer(&reg, &y) {
            vm.resume(answer?)?;
            continue;
        }
        let Yield::Stop { args, .. } = y else {
            break;
        };
        if let Some(Value::Str(text)) = args.first() {
            shown.push(text.to_string());
        }
        vm.resume(Input::Return(Value::Unit))?;
    }
    Ok(shown)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for line in run(include_str!("shop.script.yomi"))? {
        println!("{line}");
    }
    Ok(())
}
