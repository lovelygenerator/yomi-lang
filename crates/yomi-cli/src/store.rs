//! The store that answers the stop commands of `store` in `run`, `repl`, `debug` and `dap` (section 6.3), and
//! `yomi store schema`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use lingokit::{FluentArgs, Localizer};
use yomi_core::TypeDecl;
use yomi_store::schema::{self, SchemaDiff};
use yomi_store::{MemoryStore, SqliteStore, Store, StoreConfig, StoreHost, TableSpec};

/// The store of one run.
pub(crate) type Host = StoreHost<Box<dyn Store + Send>>;

/// `--store`, which wins over `store.path` of `yomi.toml`.
static PATH: OnceLock<PathBuf> = OnceLock::new();

/// Sets the file of `--store` (once, at startup).
pub(crate) fn set_path(path: PathBuf) {
    let _ = PATH.set(path);
}

/// The store for a run: the SQLite file `path`, `--store` or `store.path` (with the migrations of `store.migrations`), else
/// an empty store in memory. With the types of the program, the tables of `[store.tables]` are checked against the SQLite
/// file. On failure, the message to show.
pub(crate) fn open(
    loc: &Localizer,
    path: Option<&Path>,
    types: Option<&[TypeDecl]>,
) -> Result<Host, String> {
    open_store(loc, path, types, false)
}

/// The store for `yomi test` and the play tools: as [`open`], but a SQLite file is copied into memory first (and the
/// migrations run on the copy), so the file is never written.
pub(crate) fn open_copy(loc: &Localizer, types: Option<&[TypeDecl]>) -> Result<Host, String> {
    open_store(loc, None, types, true)
}

fn open_store(
    loc: &Localizer,
    path: Option<&Path>,
    types: Option<&[TypeDecl]>,
    copy: bool,
) -> Result<Host, String> {
    let settings = crate::project::current().map(|p| &p.store);
    let tables = settings.map_or(&[][..], |s| &s.tables);
    let config = StoreConfig {
        tables: tables
            .iter()
            .map(|t| TableSpec::typed(&t.name, &t.ty))
            .collect(),
        ..StoreConfig::default()
    };
    let path = path
        .or_else(|| PATH.get().map(PathBuf::as_path))
        .or_else(|| settings.and_then(|s| s.path.as_deref()));
    let Some(path) = path else {
        return Ok(StoreHost::with_config(Box::new(MemoryStore::new()), config));
    };
    let migrations = settings.map_or(&[][..], |s| &s.migrations);
    let shown = crate::modules::shown(path);
    let open_error = |(shown, reason): (String, String)| {
        let mut a = FluentArgs::new();
        a.set("path", shown);
        a.set("reason", reason);
        loc.fmt("run-store-open", Some(&a))
    };
    let steps = read_migrations(migrations).map_err(open_error)?;
    let opened = |e: &dyn std::fmt::Display| open_error((shown.clone(), e.to_string()));
    let mut store = if copy {
        let mut memory = SqliteStore::open_in_memory().map_err(|e| opened(&e))?;
        if path.exists() {
            let bytes = SqliteStore::open(path)
                .map_err(|e| opened(&e))?
                .snapshot()
                .map_err(|e| opened(&e.message))?
                .expect("SQLite copies itself");
            memory.restore(&bytes).map_err(|e| opened(&e.message))?;
        }
        memory
    } else {
        SqliteStore::open(path).map_err(|e| opened(&e))?
    };
    let steps: Vec<&str> = steps.iter().map(String::as_str).collect();
    migrate(&mut store, &steps).map_err(|e| opened(&e))?;
    if let Some(types) = types {
        let mut missing = Vec::new();
        let mut lines = Vec::new();
        for t in tables {
            let table = &t.name;
            match diff(&mut store, types, table, &t.ty) {
                Ok(d) => {
                    missing.extend(d.missing);
                    lines.extend(d.problems);
                }
                Err(e) => lines.push(format!("{table}: {}", e.message)),
            }
        }
        if !missing.is_empty() {
            lines.insert(
                0,
                loc.fmt("run-store-missing", Some(&one("names", missing.join(", ")))),
            );
        }
        if !lines.is_empty() {
            let mut a = FluentArgs::new();
            a.set("path", shown);
            a.set("reason", lines.join("; "));
            return Err(loc.fmt("run-store-mismatch", Some(&a)));
        }
    }
    Ok(StoreHost::with_config(Box::new(store), config))
}

fn one(key: &'static str, value: String) -> FluentArgs<'static> {
    let mut a = FluentArgs::new();
    a.set(key, value);
    a
}

/// Runs the SQL of the project on `store` alone: without the limit, `ATTACH` and `VACUUM INTO` make and change other files.
fn migrate(store: &mut SqliteStore, steps: &[&str]) -> rusqlite::Result<()> {
    store
        .connection()
        .set_limit(rusqlite::limits::Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    store.migrate(steps)
}

fn read_migrations(migrations: &[PathBuf]) -> Result<Vec<String>, (String, String)> {
    migrations
        .iter()
        .map(|m| std::fs::read_to_string(m).map_err(|e| (crate::modules::shown(m), e.to_string())))
        .collect()
}

/// What makes `table` of `store` fit the `struct` `ty` of `types`.
fn diff(
    store: &mut SqliteStore,
    types: &[TypeDecl],
    table: &str,
    ty: &str,
) -> Result<SchemaDiff, yomi_store::Error> {
    let want = schema::columns(types, ty)?;
    let have = store.columns(table)?;
    Ok(schema::diff(table, &want, have.as_deref()))
}

/// `yomi store schema`: the SQL that makes the tables of `[store.tables]` fit the types of `types`, against the tables the
/// migrations make. `Ok(sql)`, or `Err` with the lines of the differences the SQL cannot fix (and the SQL it could write).
pub(crate) fn schema_sql(
    loc: &Localizer,
    types: &[TypeDecl],
) -> Result<String, (String, Vec<String>)> {
    let settings = crate::project::current().map(|p| &p.store);
    let tables = settings.map_or(&[][..], |s| &s.tables);
    if tables.is_empty() {
        return Err((String::new(), vec![loc.fmt("store-schema-no-tables", None)]));
    }
    let migrations = settings.map_or(&[][..], |s| &s.migrations);
    let steps = read_migrations(migrations).map_err(|(path, reason)| {
        let mut a = FluentArgs::new();
        a.set("path", path);
        a.set("reason", reason);
        (String::new(), vec![loc.fmt("run-store-open", Some(&a))])
    })?;
    let fail = |e: String| (String::new(), vec![e]);
    let mut store = SqliteStore::open_in_memory().map_err(|e| fail(e.to_string()))?;
    let steps: Vec<&str> = steps.iter().map(String::as_str).collect();
    migrate(&mut store, &steps).map_err(|e| fail(e.to_string()))?;
    let mut sql = String::new();
    let mut problems = Vec::new();
    for t in tables {
        let table = &t.name;
        match diff(&mut store, types, table, &t.ty) {
            Ok(d) => {
                for s in d.statements {
                    sql.push_str(&s);
                    sql.push('\n');
                }
                problems.extend(d.problems);
            }
            Err(e) => problems.push(format!("{table}: {}", e.message)),
        }
    }
    if problems.is_empty() {
        Ok(sql)
    } else {
        Err((sql, problems))
    }
}

/// The message for a failed read (the run cannot go on).
pub(crate) fn failure(loc: &Localizer, e: &yomi_store::Error) -> String {
    let mut a = FluentArgs::new();
    a.set("reason", e.to_string());
    loc.fmt("run-store-failed", Some(&a))
}

/// Lets scripts name only the tables of `[store.tables]` in `store::Table { name: … }` (nothing changes without them or
/// without the package `store`).
pub(crate) fn allow_tables(reg: &mut yomi_core::Registry, tables: &[crate::project::StoreTable]) {
    const TABLE: &str = "store::Table";
    if tables.is_empty() || reg.allowed_field_values(TABLE, "name").is_err() {
        return;
    }
    for t in tables {
        let _ = reg.allow_field_values(TABLE, "name", &[&t.name]);
        let _ = reg.field_value_doc(TABLE, "name", &t.name, &format!("rows: `{}`", t.ty));
    }
}

/// Whether `name` is a command of `store`.
#[cfg(feature = "mcp")]
pub(crate) fn is_command(name: &str) -> bool {
    name.starts_with("store::")
}

/// While branches are explored (`yomi test`), answers the stop points of `store` with a copy of the store kept for each
/// path, and gives the other stop points to `others`.
pub(crate) struct ExploreStore<'a> {
    reg: &'a yomi_core::Registry,
    host: Host,
    /// The copy of what the store holds now.
    world: Vec<u8>,
    others: &'a Others<'a>,
    /// The failure of the read that the last stop point asked for.
    failed: Option<String>,
}

/// What answers the stop points that are not of `store` while branches are explored.
pub(crate) type Others<'a> = dyn Fn(&yomi_core::Yield) -> Option<Vec<yomi_core::Value>> + Sync + 'a;

impl<'a> ExploreStore<'a> {
    pub(crate) fn new(
        reg: &'a yomi_core::Registry,
        mut host: Host,
        others: &'a Others<'a>,
    ) -> Self {
        let world = copy_of(&mut host);
        Self {
            reg,
            host,
            world,
            others,
            failed: None,
        }
    }
}

fn copy_of(host: &mut Host) -> Vec<u8> {
    host.store_mut()
        .snapshot()
        .ok()
        .flatten()
        .expect("the stores of the CLI copy themselves")
}

impl yomi_core::tools::explore::ExploreHost for ExploreStore<'_> {
    fn answers(&mut self, stop: &yomi_core::Yield) -> Option<Vec<yomi_core::Value>> {
        let Some(answer) = self.host.answer(self.reg, stop) else {
            return (self.others)(stop);
        };
        self.world = copy_of(&mut self.host);
        match answer {
            Ok(yomi_core::Input::Return(v)) => Some(vec![v]),
            // A read that fails cannot be answered: the path is reported as stuck, with the failure
            Err(e) => {
                self.failed = Some(e.to_string());
                None
            }
            _ => None,
        }
    }

    fn stuck_reason(&mut self) -> Option<String> {
        self.failed.take()
    }

    fn world(&mut self) -> Vec<u8> {
        self.world.clone()
    }

    fn set_world(&mut self, world: &[u8]) {
        if world != self.world {
            self.host
                .store_mut()
                .restore(world)
                .expect("a copy made by the same store");
            self.world = world.to_vec();
        }
    }

    /// A store of the same kind with the same contents (the copies of the CLI are in memory).
    fn fork(&self) -> Option<Box<dyn yomi_core::tools::explore::ExploreHost + Send + '_>> {
        let store: Box<dyn Store + Send> = if self.world.starts_with(b"yms") {
            Box::new(MemoryStore::new())
        } else {
            Box::new(SqliteStore::open_in_memory().ok()?)
        };
        let mut host = StoreHost::with_config(store, self.host.config().clone());
        host.store_mut().restore(&self.world).ok()?;
        Some(Box::new(ExploreStore {
            reg: self.reg,
            host,
            world: self.world.clone(),
            others: self.others,
            failed: None,
        }))
    }
}
