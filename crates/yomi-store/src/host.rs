//! The host side: the [`Store`] trait and [`StoreHost`], which answers the stop commands of `store` with a store.

use yomi_core::{CommandId, FromValue, Input, IntoValue, Registry, Ty, TypeArg, Value, Yield};

use crate::convert::{cell_value, from_record, record_id, to_record};
use crate::memory::{aggregate_cells, assign, column, count_cells};
use crate::package::is_name;
use crate::schema::StoredColumn;
use crate::types::{
    Aggregate, Assign, AssignOp, Cell, Change, Condition, Error, ErrorKind, Filter, Order, Query,
    Record, TableSpec, Write, WriteOp,
};

/// Where rows are kept. Implement it to keep them somewhere other than [`crate::MemoryStore`] and
/// [`SqliteStore`](crate::SqliteStore).
///
/// A store knows only tables of rows of [`crate::Cell`]s, not script types ([`StoreHost`] converts them). Every row has
/// the column `id` (an integer, unique in its table). Names of tables and columns are `[A-Za-z_][A-Za-z0-9_]*`.
pub trait Store {
    /// The row whose `id` is `id`.
    fn get(&mut self, table: &str, id: i64) -> Result<Option<Record>, Error>;
    /// The rows that match `query.filter`, in `query.order` (then ascending `id`), skipping `query.offset` and at most
    /// `query.limit`.
    fn find(&mut self, table: &str, query: &Query) -> Result<Vec<Record>, Error>;
    /// The number of rows that match `filter`.
    fn count(&mut self, table: &str, filter: &Condition) -> Result<i64, Error>;
    /// Adds a row and returns its `id`. When the `id` of the row is 0, the store gives it a new one (larger than any `id`
    /// in the table). A row with the same `id` is [`ErrorKind::Conflict`].
    fn insert(&mut self, table: &str, record: Record) -> Result<i64, Error>;
    /// Replaces the row with the same `id`. `false` when there is none.
    fn update(&mut self, table: &str, record: Record) -> Result<bool, Error>;
    /// Removes the row whose `id` is `id`. `false` when there is none.
    fn delete(&mut self, table: &str, id: i64) -> Result<bool, Error>;
    /// Removes the rows that match `filter` and returns how many.
    fn delete_where(&mut self, table: &str, filter: &Condition) -> Result<i64, Error>;
    /// Does all of `changes` in order, or none of them: when one fails, the store is left as it was and the error is
    /// returned. The result has one number for each change: the `id` added, the rows replaced (0 or 1) or the rows removed.
    fn apply(&mut self, changes: &[Change]) -> Result<Vec<i64>, Error>;

    /// Changes the columns of the rows that match `filter` with `assigns` (in order) and returns how many rows changed.
    /// The default finds the rows, works out every new row first, then [`Store::update`]s them.
    fn update_where(
        &mut self,
        table: &str,
        filter: &Condition,
        assigns: &[AssignOp],
    ) -> Result<i64, Error> {
        let rows = self.find(table, &Query::every(filter.clone()))?;
        let changed = rows
            .into_iter()
            .map(|r| assign(r, assigns))
            .collect::<Result<Vec<_>, _>>()?;
        let mut n = 0;
        for r in changed {
            n += i64::from(self.update(table, r)?);
        }
        Ok(n)
    }

    /// Replaces the row with the same `id`, or adds it when there is none (or the `id` is 0), and returns its `id`. The
    /// default uses [`Store::update`] and [`Store::insert`].
    fn upsert(&mut self, table: &str, record: Record) -> Result<i64, Error> {
        let id = record_id(&record);
        if id != 0 && self.update(table, record.clone())? {
            return Ok(id);
        }
        self.insert(table, record)
    }

    /// `agg` over `field` of the rows that match `filter`. The default reads the rows with [`Store::find`].
    fn aggregate(
        &mut self,
        table: &str,
        agg: Aggregate,
        field: &str,
        filter: &Condition,
    ) -> Result<Cell, Error> {
        let rows = self.find(table, &Query::every(filter.clone()))?;
        aggregate_cells(agg, rows.iter().map(|r| column(r, field)))
    }

    /// The number of rows that match `filter` for each value of `field`, in ascending order of the value. Rows whose
    /// `field` is `Null` are left out. The default reads the rows with [`Store::find`].
    fn count_by(
        &mut self,
        table: &str,
        field: &str,
        filter: &Condition,
    ) -> Result<Vec<(Cell, i64)>, Error> {
        let rows = self.find(table, &Query::every(filter.clone()))?;
        Ok(count_cells(rows.iter().map(|r| column(r, field))))
    }

    /// The columns of `table` as the store keeps them, to check them against a type. `None` when the store has no
    /// fixed columns (the default, and [`crate::MemoryStore`]); `Some(empty)` when the table does not exist.
    fn columns(&mut self, table: &str) -> Result<Option<Vec<StoredColumn>>, Error> {
        let _ = table;
        Ok(None)
    }

    /// A copy of everything the store keeps, as bytes for [`Store::restore`] on a store of the same kind. Tools that try
    /// several paths from one point (such as `yomi test`) keep a copy for each path. `None` when the store cannot copy
    /// itself (the default).
    fn snapshot(&mut self) -> Result<Option<Vec<u8>>, Error> {
        Ok(None)
    }

    /// Replaces everything the store keeps with a copy made by [`Store::snapshot`]. Bytes it cannot read are
    /// [`ErrorKind::Invalid`]; the default (a store that cannot copy itself) is [`ErrorKind::Invalid`] too.
    fn restore(&mut self, bytes: &[u8]) -> Result<(), Error> {
        let _ = bytes;
        Err(Error::new(
            ErrorKind::Invalid,
            "the store cannot be restored from a copy",
        ))
    }
}

impl<S: Store + ?Sized> Store for Box<S> {
    fn get(&mut self, table: &str, id: i64) -> Result<Option<Record>, Error> {
        (**self).get(table, id)
    }
    fn find(&mut self, table: &str, query: &Query) -> Result<Vec<Record>, Error> {
        (**self).find(table, query)
    }
    fn count(&mut self, table: &str, filter: &Condition) -> Result<i64, Error> {
        (**self).count(table, filter)
    }
    fn insert(&mut self, table: &str, record: Record) -> Result<i64, Error> {
        (**self).insert(table, record)
    }
    fn update(&mut self, table: &str, record: Record) -> Result<bool, Error> {
        (**self).update(table, record)
    }
    fn delete(&mut self, table: &str, id: i64) -> Result<bool, Error> {
        (**self).delete(table, id)
    }
    fn delete_where(&mut self, table: &str, filter: &Condition) -> Result<i64, Error> {
        (**self).delete_where(table, filter)
    }
    fn apply(&mut self, changes: &[Change]) -> Result<Vec<i64>, Error> {
        (**self).apply(changes)
    }
    fn update_where(
        &mut self,
        table: &str,
        filter: &Condition,
        assigns: &[AssignOp],
    ) -> Result<i64, Error> {
        (**self).update_where(table, filter, assigns)
    }
    fn upsert(&mut self, table: &str, record: Record) -> Result<i64, Error> {
        (**self).upsert(table, record)
    }
    fn aggregate(
        &mut self,
        table: &str,
        agg: Aggregate,
        field: &str,
        filter: &Condition,
    ) -> Result<Cell, Error> {
        (**self).aggregate(table, agg, field, filter)
    }
    fn count_by(
        &mut self,
        table: &str,
        field: &str,
        filter: &Condition,
    ) -> Result<Vec<(Cell, i64)>, Error> {
        (**self).count_by(table, field, filter)
    }
    fn columns(&mut self, table: &str) -> Result<Option<Vec<StoredColumn>>, Error> {
        (**self).columns(table)
    }
    fn snapshot(&mut self) -> Result<Option<Vec<u8>>, Error> {
        (**self).snapshot()
    }
    fn restore(&mut self, bytes: &[u8]) -> Result<(), Error> {
        (**self).restore(bytes)
    }
}

/// Does one change with the single-row methods of `store` (for implementations of [`Store::apply`] that make the whole
/// atomic by other means, such as a transaction or a copy).
pub fn apply_one<S: Store + ?Sized>(store: &mut S, change: &Change) -> Result<i64, Error> {
    Ok(match change {
        Change::Insert { table, record } => store.insert(table, record.clone())?,
        Change::Update { table, record } => i64::from(store.update(table, record.clone())?),
        Change::Delete { table, id } => i64::from(store.delete(table, *id)?),
        Change::DeleteWhere { table, filter } => store.delete_where(table, filter)?,
        Change::UpdateWhere {
            table,
            filter,
            assigns,
        } => store.update_where(table, filter, assigns)?,
        Change::Upsert { table, record } => store.upsert(table, record.clone())?,
    })
}

/// The limits [`StoreHost`] puts on scripts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreConfig {
    /// At most this many rows from one `store::find` (default 1000).
    pub max_rows: usize,
    /// Writes fail with [`ErrorKind::Invalid`].
    pub read_only: bool,
    /// The tables scripts may use (any when empty). A table with a type holds only rows of that type, and is checked
    /// against the store's columns ([`Store::columns`]) the first time a script reads or writes it with that type.
    pub tables: Vec<TableSpec>,
    /// At most this many writes in one `store::apply` (default 1000).
    pub max_writes: usize,
    /// The largest value one answer may be, in the VM's measure (`VmConfig::max_value_bytes`; default 1 MiB).
    pub max_value_bytes: usize,
}

impl Default for StoreConfig {
    fn default() -> Self {
        Self {
            max_rows: 1000,
            read_only: false,
            tables: Vec::new(),
            max_writes: 1000,
            max_value_bytes: 1 << 20,
        }
    }
}

/// Answers the stop commands of `store` with a [`Store`].
///
/// ```no_run
/// # use yomi_core::{Registry, Vm, Yield};
/// # use yomi_store::{StoreHost, MemoryStore};
/// # fn drive(vm: &mut Vm<'_>, reg: &Registry) -> Result<(), Box<dyn std::error::Error>> {
/// let mut host = StoreHost::new(MemoryStore::new());
/// loop {
///     match vm.run()? {
///         Yield::End => break,
///         y => match host.answer(reg, &y) {
///             Some(input) => vm.resume(input?)?,
///             None => { /* the host's other stop commands */ }
///         },
///     }
/// }
/// # Ok(())
/// # }
/// ```
#[derive(Debug)]
pub struct StoreHost<S> {
    store: S,
    config: StoreConfig,
    /// The typed tables already checked against the store.
    checked: Vec<String>,
}

impl<S: Store> StoreHost<S> {
    /// With the default [`StoreConfig`].
    pub fn new(store: S) -> Self {
        Self::with_config(store, StoreConfig::default())
    }

    /// With `config`.
    pub fn with_config(store: S, config: StoreConfig) -> Self {
        Self {
            store,
            config,
            checked: Vec::new(),
        }
    }

    /// The store.
    pub fn store(&self) -> &S {
        &self.store
    }

    /// The store, to change it.
    pub fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    /// The limits.
    pub fn config(&self) -> &StoreConfig {
        &self.config
    }

    /// The store, giving up the host.
    pub fn into_store(self) -> S {
        self.store
    }

    /// Whether `y` is a stop at a command of `store`.
    pub fn handles(&self, reg: &Registry, y: &Yield) -> bool {
        matches!(y, Yield::Stop { command, .. } if command_name(reg, *command).is_some())
    }

    /// The input that resumes the stop `y` at a command of `store`, asking the store. `None` when `y` is not one.
    ///
    /// A failed write is returned to the script (`Err` of `store::Error`). A failed read (`store::get`, `store::find`,
    /// `store::count`) is `Some(Err)`: the script cannot go on, so the host decides what to do (the VM stays stopped).
    pub fn answer(&mut self, reg: &Registry, y: &Yield) -> Option<Result<Input, Error>> {
        let Yield::Stop {
            command,
            args,
            type_arg,
            ..
        } = y
        else {
            return None;
        };
        self.answer_stop(reg, *command, args, type_arg.as_deref())
    }

    /// [`StoreHost::answer`] for a stop given by its parts (such as a stop reported by the REPL of `yomi-core`).
    pub fn answer_stop(
        &mut self,
        reg: &Registry,
        command: CommandId,
        args: &[Value],
        type_arg: Option<&TypeArg>,
    ) -> Option<Result<Input, Error>> {
        let name = command_name(reg, command)?;
        Some(self.run(name, args, type_arg))
    }

    fn run(&mut self, name: &str, args: &[Value], ty: Option<&TypeArg>) -> Result<Input, Error> {
        if name == "apply" {
            let result = self.apply(args);
            return Ok(Input::Return(Value::result(
                result.map_err(IntoValue::into_value),
            )));
        }
        let Some(table) = args.first().and_then(crate::types::Table::from_value) else {
            return Err(bad_args(name));
        };
        let table = table.name().to_string();
        // The aggregates other than `avg` are given the type of the column, not of the rows
        let row_type = (!matches!(name, "sum" | "min" | "max" | "count_by"))
            .then_some(ty)
            .flatten();
        let check = self.check_table(&table, row_type);
        let write = matches!(
            name,
            "insert" | "update" | "delete" | "delete_where" | "update_where" | "upsert"
        );
        if write {
            let result = check.and_then(|()| self.write(name, &table, args, ty));
            return Ok(Input::Return(Value::result(
                result.map_err(IntoValue::into_value),
            )));
        }
        check?;
        let max = self.config.max_value_bytes;
        let value = match name {
            "get" => {
                let (Some(ty), Some(Value::Int(id))) = (ty, args.get(1)) else {
                    return Err(bad_args(name));
                };
                let row = self.store.get(&table, *id)?;
                Value::option(match row {
                    Some(r) => Some(from_record(&r, ty, max)?),
                    None => None,
                })
            }
            "find" => {
                let Some(ty) = ty else {
                    return Err(bad_args(name));
                };
                let query = self.query(args)?;
                let rows = self.store.find(&table, &query)?;
                let mut out = Vec::with_capacity(rows.len());
                for r in rows.iter().take(query.limit) {
                    out.push(from_record(r, ty, max)?);
                }
                Value::List(out.into())
            }
            "count" => {
                let filter = condition(args.get(1))?;
                Value::Int(self.store.count(&table, &filter)?)
            }
            "sum" | "min" | "max" | "avg" => {
                let field = field_of(args.get(1), name)?;
                let filter = condition(args.get(2))?;
                let agg = match name {
                    "sum" => Aggregate::Sum,
                    "min" => Aggregate::Min,
                    "max" => Aggregate::Max,
                    _ => Aggregate::Avg,
                };
                let c = self.store.aggregate(&table, agg, &field, &filter)?;
                match (name, ty) {
                    ("avg", _) => Value::option(match c {
                        Cell::Null => None,
                        Cell::Int(n) => Some(Value::Float(n as f64)),
                        Cell::Float(x) => Some(Value::Float(x)),
                        Cell::Text(_) => return Err(not_a_number(&field)),
                    }),
                    ("sum", Some(ty)) => match (c, ty.ty()) {
                        (Cell::Null, Ty::Int) => Value::Int(0),
                        (Cell::Null, Ty::Float) => Value::Float(0.0),
                        (c, Ty::Int | Ty::Float) => cell_value(&c, ty, max)?,
                        _ => return Err(not_a_number(&field)),
                    },
                    (_, Some(ty)) => Value::option(match c {
                        Cell::Null => None,
                        c => Some(cell_value(&c, ty, max)?),
                    }),
                    _ => return Err(bad_args(name)),
                }
            }
            "count_by" => {
                let (Some(ty), field) = (ty, field_of(args.get(1), name)?) else {
                    return Err(bad_args(name));
                };
                let filter = condition(args.get(2))?;
                let groups = self.store.count_by(&table, &field, &filter)?;
                let mut out = Vec::with_capacity(groups.len());
                for (c, n) in groups {
                    out.push(Value::tuple(vec![cell_value(&c, ty, max)?, Value::Int(n)]));
                }
                Value::List(out.into())
            }
            _ => return Err(bad_args(name)),
        };
        Ok(Input::Return(value))
    }

    fn write(
        &mut self,
        name: &str,
        table: &str,
        args: &[Value],
        ty: Option<&yomi_core::TypeArg>,
    ) -> Result<Value, Error> {
        if self.config.read_only {
            return Err(Error::new(ErrorKind::Invalid, "the store is read only"));
        }
        Ok(match (name, args.get(1)) {
            ("insert", Some(v)) => {
                let r = to_record(v, ty.ok_or_else(|| bad_args(name))?)?;
                Value::Int(self.store.insert(table, r)?)
            }
            ("update", Some(v)) => {
                let r = to_record(v, ty.ok_or_else(|| bad_args(name))?)?;
                if record_id(&r) == 0 {
                    return Ok(Value::Bool(false));
                }
                Value::Bool(self.store.update(table, r)?)
            }
            ("delete", Some(Value::Int(id))) => Value::Bool(self.store.delete(table, *id)?),
            ("delete_where", f) => Value::Int(self.store.delete_where(table, &condition(f)?)?),
            ("update_where", f) => {
                let assigns = assigns_of(args.get(2))?;
                Value::Int(self.store.update_where(table, &condition(f)?, &assigns)?)
            }
            ("upsert", Some(v)) => {
                let r = to_record(v, ty.ok_or_else(|| bad_args(name))?)?;
                Value::Int(self.store.upsert(table, r)?)
            }
            _ => return Err(bad_args(name)),
        })
    }

    fn apply(&mut self, args: &[Value]) -> Result<Value, Error> {
        if self.config.read_only {
            return Err(Error::new(ErrorKind::Invalid, "the store is read only"));
        }
        let writes = args
            .first()
            .and_then(Vec::<Write>::from_value)
            .ok_or_else(|| bad_args("apply"))?;
        if writes.len() > self.config.max_writes {
            return Err(Error::new(
                ErrorKind::Invalid,
                format!("more than {} writes", self.config.max_writes),
            ));
        }
        let mut changes = Vec::with_capacity(writes.len());
        for w in writes {
            let change = match w.op().clone() {
                WriteOp::Insert(table, record) => Change::Insert { table, record },
                WriteOp::Update(table, record) => Change::Update { table, record },
                WriteOp::Delete(table, id) => Change::Delete { table, id },
                WriteOp::DeleteWhere(table, f) => Change::DeleteWhere {
                    table,
                    filter: f.condition().ok_or_else(|| bad_args("apply"))?,
                },
                WriteOp::UpdateWhere(table, f, assigns) => Change::UpdateWhere {
                    table,
                    filter: f.condition().ok_or_else(|| bad_args("apply"))?,
                    assigns: checked_assigns(assigns.iter().map(|a| a.op().clone()).collect())?,
                },
                WriteOp::Upsert(table, record) => Change::Upsert { table, record },
            };
            self.check_table(change.table(), None)?;
            changes.push(change);
        }
        let done = self.store.apply(&changes)?;
        Ok(Value::List(
            done.into_iter().map(Value::Int).collect::<Vec<_>>().into(),
        ))
    }

    fn query(&self, args: &[Value]) -> Result<Query, Error> {
        let filter = condition(args.get(1))?;
        let order = match args.get(2) {
            Some(v) => Vec::<Order>::from_value(v).ok_or_else(|| bad_args("find"))?,
            None => Vec::new(),
        };
        let max = self.config.max_rows;
        let limit = match args.get(3).and_then(Value::as_option).and_then(|o| o.get()) {
            Some(Value::Int(n)) => usize::try_from(*n).unwrap_or(0).min(max),
            _ => max,
        };
        let offset = match args.get(4) {
            Some(Value::Int(n)) => usize::try_from(*n).unwrap_or(0),
            _ => 0,
        };
        Ok(Query {
            filter,
            order,
            limit,
            offset,
        })
    }

    fn check_table(&mut self, table: &str, row_type: Option<&TypeArg>) -> Result<(), Error> {
        if !is_name(table) {
            return Err(Error::new(
                ErrorKind::Invalid,
                format!("{table:?} is not a table name"),
            ));
        }
        if self.config.tables.is_empty() {
            return Ok(());
        }
        let Some(spec) = self.config.tables.iter().find(|t| t.name == table) else {
            return Err(Error::new(
                ErrorKind::Invalid,
                format!("the table {table} is not allowed"),
            ));
        };
        let (Some(want), Some(ty)) = (&spec.ty, row_type) else {
            return Ok(());
        };
        if !matches!(ty.ty(), Ty::Struct(n, _) if **n == **want) {
            return Err(Error::new(
                ErrorKind::Invalid,
                format!("the table {table} holds {want}, not {}", ty.ty().name()),
            ));
        }
        if self.checked.iter().any(|t| t == table) {
            return Ok(());
        }
        let columns = crate::schema::columns(ty.types(), want)?;
        if let Some(have) = self.store.columns(table)? {
            let diff = crate::schema::diff(table, &columns, Some(&have));
            if !diff.is_empty() {
                let mut lines = diff.problems;
                if !diff.missing.is_empty() {
                    lines.insert(0, format!("missing {}", diff.missing.join(", ")));
                }
                return Err(Error::new(ErrorKind::Invalid, lines.join("; ")));
            }
        }
        self.checked.push(table.to_string());
        Ok(())
    }
}

/// The name of a command of `store` without `store::`.
fn command_name(reg: &Registry, command: CommandId) -> Option<&str> {
    reg.command(command).name.strip_prefix("store::")
}

fn condition(v: Option<&Value>) -> Result<Condition, Error> {
    match v {
        None => Ok(Condition::All),
        Some(v) => Filter::from_value(v)
            .and_then(|f| f.condition())
            .ok_or_else(|| bad_args("filter")),
    }
}

fn field_of(v: Option<&Value>, name: &str) -> Result<String, Error> {
    match v {
        Some(Value::Str(s)) if is_name(s) => Ok(s.to_string()),
        _ => Err(bad_args(name)),
    }
}

fn not_a_number(field: &str) -> Error {
    Error::new(ErrorKind::Invalid, format!("{field} is not a number"))
}

fn assigns_of(v: Option<&Value>) -> Result<Vec<AssignOp>, Error> {
    let list = v
        .and_then(Vec::<Assign>::from_value)
        .ok_or_else(|| bad_args("update_where"))?;
    checked_assigns(list.into_iter().map(|a| a.op().clone()).collect())
}

/// `assigns`, when none changes `id` and no column is changed twice.
fn checked_assigns(assigns: Vec<AssignOp>) -> Result<Vec<AssignOp>, Error> {
    for (i, a) in assigns.iter().enumerate() {
        if a.field() == "id" {
            return Err(Error::new(ErrorKind::Invalid, "id cannot be changed"));
        }
        if assigns[..i].iter().any(|b| b.field() == a.field()) {
            return Err(Error::new(
                ErrorKind::Invalid,
                format!("{} is changed twice", a.field()),
            ));
        }
    }
    Ok(assigns)
}

fn bad_args(name: &str) -> Error {
    Error::new(
        ErrorKind::Invalid,
        format!("the arguments of store::{name} are not the package's"),
    )
}
