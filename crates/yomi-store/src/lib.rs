//! A store for Yomi: scripts get, find and save rows of a table as their `struct`s, and the host chooses where the rows
//! are kept.
//!
//! Scripts `use store` and work with tables like repositories: `@store::get`, `@store::find`, `@store::count`,
//! `@store::insert`, `@store::update`, `@store::delete` and `@store::delete_where`, with conditions made by
//! `store::eq`, `store::and` and the like, and `@store::apply` does several writes made with `store::insert_op` and
//! the like all together or not at all; `@store::update_where`, `@store::upsert` and the aggregates (`@store::sum`,
//! `@store::count_by`, …) change and sum up columns. They write no SQL. A table is a constant of [`Table`]`<T>`
//! (`store::Table { name: "hero" }`), and a row is a `struct` `T` whose fields are the columns, with `id: int` as the key
//! (checked when the script is compiled). The module [`schema`] makes the tables of `struct`s and compares a table with its `struct`.
//!
//! Reading and writing are stop commands: the VM stops, and the host answers with [`StoreHost`], which asks a
//! [`Store`]. Implement [`Store`] to keep rows somewhere else; this crate has [`MemoryStore`] and, with the feature
//! `sqlite` (on by default), [`SqliteStore`]; both also work on wasm32-unknown-unknown. The rows are not part of saves and do
//! not go back on a rollback (like `persistent var`); [`Store::snapshot`] and [`Store::restore`] copy what a store holds,
//! so that each branch explored by a test can have its own.
//!
//! ```
//! use yomi_core::{CompileOptions, Registry, Source, Value, Vm, VmConfig, Yield, compile};
//! use yomi_store::{MemoryStore, StoreHost};
//!
//! let mut reg = Registry::new();
//! yomi_store::register(&mut reg).unwrap();
//! reg.stop::<(String,), ()>("ui::say").unwrap();
//! let src = "use store\n\nstruct Hero { id: int = 0, name: str, hp: int }\n\nconst HEROES: store::Table<Hero> = store::Table { name: \"hero\" }\n\nlabel start {\n  let id = @store::insert(HEROES, Hero { name: \"Mina\", hp: 10, .. })\n  let found: list<Hero> = @store::find(HEROES, filter: store::ge(\"hp\", 5))\n  @ui::say(found[0].name)\n}\n";
//! let (program, _) = compile(&[Source::core("main", src)], &reg, &CompileOptions::default()).unwrap();
//! let mut vm = Vm::new(&program, &reg, VmConfig::default()).unwrap();
//! let mut host = StoreHost::new(MemoryStore::new());
//! let said = loop {
//!     let y = vm.run().unwrap();
//!     match host.answer(&reg, &y) {
//!         Some(input) => vm.resume(input.unwrap()).unwrap(),
//!         None => break y,
//!     }
//! };
//! assert!(matches!(said, Yield::Stop { args, .. } if args[0] == Value::Str("Mina".into())));
//! ```
//!
//! With the feature `reference`, `reference_texts()` gives the descriptions (English and Japanese) and examples of every
//! command and type of the package, for `yomi_core::reference::Reference`.

#![cfg_attr(not(test), warn(clippy::disallowed_methods))]
#![forbid(unsafe_code)]

mod convert;
mod host;
mod memory;
mod package;
pub mod schema;
#[cfg(feature = "sqlite")]
mod sqlite;
mod types;

pub use host::{Store, StoreConfig, StoreHost, apply_one};
pub use memory::MemoryStore;
pub use package::StorePackage;
#[cfg(feature = "sqlite")]
pub use sqlite::SqliteStore;
pub use types::{
    Aggregate, Assign, AssignOp, Cell, Change, Cmp, Condition, Error, ErrorKind, Filter, FilterOp,
    Order, Query, Record, Table, TableSpec, Write, WriteOp,
};

use yomi_core::{ErrorCodeInfo, Registry, RegistryError};

/// Registers the package `store`. If registration fails (for example when the name is already registered), the registry
/// is unchanged.
pub fn register(reg: &mut Registry) -> Result<(), RegistryError> {
    reg.package::<StorePackage>()
}

/// The texts of the command errors of the package (every code of [`error_codes`]), in English and Japanese, for
/// [`yomi_core::messages::Messages::add_package_texts`].
#[cfg(feature = "messages")]
pub fn package_texts() -> yomi_core::messages::PackageTexts {
    yomi_core::messages::PackageTexts::new(
        include_str!("../locales/en/messages.ftl"),
        include_str!("../locales/ja/messages.ftl"),
    )
}

/// The reference texts (descriptions and examples in English and Japanese) of the package, for
/// [`yomi_core::reference::Reference::add_package_texts`].
#[cfg(feature = "reference")]
pub fn reference_texts() -> &'static [yomi_core::reference::ReferenceTexts] {
    const TEXTS: &[yomi_core::reference::ReferenceTexts] =
        &[yomi_core::reference::ReferenceTexts::new(
            "store",
            include_str!("../reference/en/store.toml"),
            include_str!("../reference/ja/store.toml"),
        )];
    TEXTS
}

/// The error codes that the package returns as `CommandError`. Codes are `store.error_name`; the arguments are named
/// values with no message text.
pub fn error_codes() -> &'static [ErrorCodeInfo] {
    const CODES: &[ErrorCodeInfo] = &[
        ErrorCodeInfo::new("store.invalid_name", &["name"]),
        ErrorCodeInfo::new("store.no_id", &["type"]),
        ErrorCodeInfo::new("store.not_a_cell", &["type"]),
        ErrorCodeInfo::new("store.not_a_number", &["type"]),
    ];
    CODES
}

#[cfg(all(test, feature = "messages"))]
mod messages_tests {
    use yomi_core::DiagArg;
    use yomi_core::messages::{Lang, Messages};

    fn keys(ftl: &str) -> Vec<String> {
        let mut keys: Vec<String> = ftl
            .lines()
            .filter(|l| l.starts_with("std-error-"))
            .filter_map(|l| l.split_once('='))
            .map(|(k, _)| k.trim().to_string())
            .collect();
        keys.sort();
        keys
    }

    #[test]
    fn every_error_code_has_text_in_en_and_ja() {
        let mut codes: Vec<String> = super::error_codes()
            .iter()
            .map(|c| format!("std-error-{}", c.code.replace('.', "-")))
            .collect();
        codes.sort();
        for ftl in [
            include_str!("../locales/en/messages.ftl"),
            include_str!("../locales/ja/messages.ftl"),
        ] {
            assert_eq!(keys(ftl), codes);
        }
        for lang in [Lang::En, Lang::Ja] {
            let mut m = Messages::new(lang);
            m.add_package_texts(super::package_texts());
            for c in super::error_codes() {
                let args: Vec<(&'static str, DiagArg)> =
                    c.args.iter().map(|n| (*n, DiagArg::Int(7))).collect();
                let text = m.command_error(c.code, &args).expect(c.code);
                assert!(
                    !text.contains("{$") && !text.is_empty(),
                    "{lang:?} {}: {text}",
                    c.code
                );
            }
        }
    }
}

#[cfg(all(test, feature = "reference"))]
mod reference_tests {
    use yomi_core::Registry;
    use yomi_core::reference::{check_coverage, check_examples};

    /// The types and the table the examples use (`game::Hero`, `game::HEROES`), as a host would declare them.
    struct Game;
    impl yomi_core::Package for Game {
        const NAME: &'static str = "game";
        type State = ();
        type Persistent = ();
        type Cues = ();
        fn register(reg: &mut yomi_core::PackageReg<'_, Self>) {
            reg.source(
                "use store\npub enum Role { Fighter, Mage }\npub struct Hero { pub id: int = 0, pub name: str, pub hp: int, pub role: Role = Role::Fighter }\npub const HEROES: store::Table<Hero> = store::Table { name: \"hero\" }\n",
            );
        }
    }

    fn registry() -> Registry {
        let mut reg = Registry::new();
        super::register(&mut reg).unwrap();
        reg.package::<Game>().unwrap();
        reg
    }

    #[test]
    fn every_item_has_descriptions_in_en_and_ja_and_every_command_has_an_example() {
        let reg = registry();
        let mut lines = Vec::new();
        for t in super::reference_texts() {
            for i in check_coverage(&reg, t).unwrap() {
                lines.push(format!("{} {:?} {}", i.lang.tag(), i.kind, i.key));
            }
        }
        assert!(lines.is_empty(), "{}", lines.join("\n"));
    }

    #[test]
    fn every_example_type_checks() {
        let reg = registry();
        let mut lines = Vec::new();
        for t in super::reference_texts() {
            for i in check_examples(&reg, t).unwrap() {
                lines.push(format!(
                    "{} {}[{}]: {:?}",
                    i.lang.tag(),
                    i.key,
                    i.index,
                    i.diagnostics
                ));
            }
        }
        assert!(lines.is_empty(), "{}", lines.join("\n"));
    }
}
