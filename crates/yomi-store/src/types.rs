//! The types of the package `store` (`store::Filter`, `store::Order`, `store::Error`, …) and the conditions that stores read.

use yomi_core::YomiType;

/// One value in a column of a row (`store::Cell`). A `bool` is kept as `Int` (0 or 1), and a value that is not a number,
/// a string or `None` as `Text` holding its JSON.
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "store")]
pub enum Cell {
    /// No value (`None`).
    Null,
    /// An integer (also a `bool`).
    Int(i64),
    /// A floating point number.
    Float(f64),
    /// A string (also the name of a variant without arguments, or JSON).
    Text(String),
}

/// How a column is compared with a value (`store::Cmp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType)]
#[yomi(namespace = "store")]
pub enum Cmp {
    /// Equal.
    Eq,
    /// Not equal.
    Ne,
    /// Less than.
    Lt,
    /// Less than or equal.
    Le,
    /// Greater than.
    Gt,
    /// Greater than or equal.
    Ge,
}

/// One step of a [`Filter`] (`store::FilterOp`), in postfix order.
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "store")]
pub enum FilterOp {
    /// Matches no row.
    Never,
    /// Compares a column with a value.
    Cmp(String, Cmp, Cell),
    /// The column is `Null`.
    IsNull(String),
    /// The column equals one of the values.
    OneOf(String, Vec<Cell>),
    /// The text column contains the string.
    Contains(String, String),
    /// All of the last `n` conditions.
    And(i64),
    /// One of the last `n` conditions.
    Or(i64),
    /// Not the last condition.
    Not,
}

/// A table of rows of one type (`store::Table<T>`, where `T` is the `struct` of the rows). Scripts write it as a
/// constant (`const HEROES: store::Table<Hero> = store::Table { name: "hero" }`) and pass it to the commands that read
/// and write the table; the value holds only the name.
#[derive(Debug, Clone, PartialEq, Eq, YomiType)]
#[yomi(namespace = "store")]
pub struct Table {
    /// The name of the table.
    pub name: String,
}

impl Table {
    /// The table named `name` (`[A-Za-z_][A-Za-z0-9_]*`).
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    /// The name of the table.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// A condition on rows (`store::Filter`). Scripts make it with `store::eq`, `store::and` and the like; stores read it as
/// a [`Condition`].
#[derive(Debug, Clone, PartialEq, Default, YomiType)]
#[yomi(namespace = "store")]
pub struct Filter {
    #[yomi(private)]
    ops: Vec<FilterOp>,
}

/// A condition as a tree (what [`Filter::condition`] gives to stores).
#[derive(Debug, Clone, PartialEq)]
pub enum Condition {
    /// Every row.
    All,
    /// No row.
    Never,
    /// The column compared with the value is true. A `Null` column or value is never true.
    Cmp(String, Cmp, Cell),
    /// The column is `Null`.
    IsNull(String),
    /// The column equals one of the values (never true when there are none).
    OneOf(String, Vec<Cell>),
    /// The text column contains the string (case sensitive).
    Contains(String, String),
    /// All of them.
    And(Vec<Condition>),
    /// One of them.
    Or(Vec<Condition>),
    /// Not it.
    Not(Box<Condition>),
}

impl Filter {
    /// Every row.
    pub fn all() -> Self {
        Self::default()
    }

    pub(crate) fn op(op: FilterOp) -> Self {
        Self { ops: vec![op] }
    }

    pub(crate) fn is_all(&self) -> bool {
        self.ops.is_empty()
    }

    /// All of `filters` (`and`) or one of them (`or`).
    pub(crate) fn join(filters: Vec<Filter>, and: bool) -> Self {
        let parts: Vec<Filter> = if and {
            filters.into_iter().filter(|f| !f.is_all()).collect()
        } else {
            if filters.iter().any(Filter::is_all) {
                return Self::all();
            }
            filters
        };
        match parts.len() {
            0 if and => Self::all(),
            0 => Self::op(FilterOp::Never),
            1 => parts.into_iter().next().unwrap_or_default(),
            n => {
                let mut ops: Vec<FilterOp> = parts.into_iter().flat_map(|f| f.ops).collect();
                ops.push(if and {
                    FilterOp::And(n as i64)
                } else {
                    FilterOp::Or(n as i64)
                });
                Self { ops }
            }
        }
    }

    pub(crate) fn negate(self) -> Self {
        if self.is_all() {
            return Self::op(FilterOp::Never);
        }
        let mut ops = self.ops;
        ops.push(FilterOp::Not);
        Self { ops }
    }

    /// The condition as a tree. `None` when the steps are broken (a value not made by the package's commands).
    pub fn condition(&self) -> Option<Condition> {
        if self.ops.is_empty() {
            return Some(Condition::All);
        }
        let mut stack: Vec<Condition> = Vec::new();
        for op in &self.ops {
            let c = match op {
                FilterOp::Never => Condition::Never,
                FilterOp::Cmp(f, c, v) => Condition::Cmp(f.clone(), *c, v.clone()),
                FilterOp::IsNull(f) => Condition::IsNull(f.clone()),
                FilterOp::OneOf(f, vs) => Condition::OneOf(f.clone(), vs.clone()),
                FilterOp::Contains(f, s) => Condition::Contains(f.clone(), s.clone()),
                FilterOp::And(n) | FilterOp::Or(n) => {
                    let n = usize::try_from(*n).ok().filter(|n| *n <= stack.len())?;
                    let parts = stack.split_off(stack.len() - n);
                    if matches!(op, FilterOp::And(_)) {
                        Condition::And(parts)
                    } else {
                        Condition::Or(parts)
                    }
                }
                FilterOp::Not => Condition::Not(Box::new(stack.pop()?)),
            };
            stack.push(c);
        }
        let c = stack.pop()?;
        stack.is_empty().then_some(c)
    }
}

/// The order of rows by one column (`store::Order`). Scripts make it with `store::asc` and `store::desc`.
#[derive(Debug, Clone, PartialEq, Eq, YomiType)]
#[yomi(namespace = "store")]
pub struct Order {
    #[yomi(private)]
    field: String,
    #[yomi(private)]
    desc: bool,
}

impl Order {
    /// Ascending (`desc` false) or descending by the column `field`.
    pub fn new(field: impl Into<String>, desc: bool) -> Self {
        Self {
            field: field.into(),
            desc,
        }
    }

    /// The column.
    pub fn field(&self) -> &str {
        &self.field
    }

    /// Whether it is descending.
    pub fn desc(&self) -> bool {
        self.desc
    }
}

/// One write of [`Write`] (`store::WriteOp`).
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "store")]
pub enum WriteOp {
    /// Adds the row to the table.
    Insert(String, Vec<(String, Cell)>),
    /// Replaces the row with the same `id`.
    Update(String, Vec<(String, Cell)>),
    /// Removes the row with the `id`.
    Delete(String, i64),
    /// Removes the rows that match the condition.
    DeleteWhere(String, Filter),
    /// Changes columns of the rows that match the condition.
    UpdateWhere(String, Filter, Vec<Assign>),
    /// Replaces the row with the same `id`, or adds it.
    Upsert(String, Vec<(String, Cell)>),
}

/// How [`Assign`] changes a column (`store::AssignOp`).
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "store")]
pub enum AssignOp {
    /// Puts the value in the column.
    Set(String, Cell),
    /// Adds the number to the column (a `Null` column stays `Null`).
    Add(String, Cell),
}

impl AssignOp {
    /// The column it changes.
    pub fn field(&self) -> &str {
        match self {
            AssignOp::Set(f, _) | AssignOp::Add(f, _) => f,
        }
    }
}

/// A change of one column, for `store::update_where` (`store::Assign`). Scripts make it with `store::set` and
/// `store::add`.
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "store")]
pub struct Assign {
    #[yomi(private)]
    op: AssignOp,
}

impl Assign {
    pub(crate) fn new(op: AssignOp) -> Self {
        Self { op }
    }

    /// The change.
    pub fn op(&self) -> &AssignOp {
        &self.op
    }
}

/// What [`Store::aggregate`](crate::Store::aggregate) computes over a column. `Null` columns are left out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Aggregate {
    /// The sum (`Int` while every value is an integer; `Null` when there are no values).
    Sum,
    /// The smallest value, in the order of [`crate::MemoryStore`] (`Null` when there are none).
    Min,
    /// The largest value (`Null` when there are none).
    Max,
    /// The mean as `Float` (`Null` when there are no values).
    Avg,
}

/// A write made as a value, for `store::apply` (`store::Write`). Scripts make it with `store::insert_op` and the like.
#[derive(Debug, Clone, PartialEq, YomiType)]
#[yomi(namespace = "store")]
pub struct Write {
    #[yomi(private)]
    op: WriteOp,
}

impl Write {
    pub(crate) fn new(op: WriteOp) -> Self {
        Self { op }
    }

    /// The write.
    pub fn op(&self) -> &WriteOp {
        &self.op
    }
}

/// One write a store does in [`Store::apply`](crate::Store::apply).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum Change {
    /// Adds `record` to `table` (as [`Store::insert`](crate::Store::insert)).
    Insert {
        /// The table.
        table: String,
        /// The row.
        record: Record,
    },
    /// Replaces the row with the same `id` (as [`Store::update`](crate::Store::update)).
    Update {
        /// The table.
        table: String,
        /// The row.
        record: Record,
    },
    /// Removes the row whose `id` is `id`.
    Delete {
        /// The table.
        table: String,
        /// The `id`.
        id: i64,
    },
    /// Removes the rows that match `filter`.
    DeleteWhere {
        /// The table.
        table: String,
        /// The condition.
        filter: Condition,
    },
    /// Changes columns of the rows that match `filter` (as [`Store::update_where`](crate::Store::update_where)).
    UpdateWhere {
        /// The table.
        table: String,
        /// The condition.
        filter: Condition,
        /// The changes, in order.
        assigns: Vec<AssignOp>,
    },
    /// Replaces the row with the same `id`, or adds it (as [`Store::upsert`](crate::Store::upsert)).
    Upsert {
        /// The table.
        table: String,
        /// The row.
        record: Record,
    },
}

impl Change {
    /// The table it writes to.
    pub fn table(&self) -> &str {
        match self {
            Change::Insert { table, .. }
            | Change::Update { table, .. }
            | Change::Delete { table, .. }
            | Change::DeleteWhere { table, .. }
            | Change::UpdateWhere { table, .. }
            | Change::Upsert { table, .. } => table,
        }
    }
}

/// What a store is asked to find.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    /// The condition.
    pub filter: Condition,
    /// The order, first column first. Rows equal in all of them are in ascending order of `id`.
    pub order: Vec<Order>,
    /// At most this many rows.
    pub limit: usize,
    /// Rows to skip first.
    pub offset: usize,
}

impl Query {
    /// Every row that matches `filter`, in ascending order of `id`.
    pub fn every(filter: Condition) -> Self {
        Self {
            filter,
            order: Vec::new(),
            limit: usize::MAX,
            offset: 0,
        }
    }
}

/// A failed write, as scripts receive it (`store::Error`).
#[derive(Debug, Clone, PartialEq, Eq, YomiType)]
#[yomi(namespace = "store")]
pub struct Error {
    /// What went wrong.
    pub kind: ErrorKind,
    /// A description from the store (for people; its wording is not fixed).
    pub message: String,
}

/// The kind of an [`Error`] (`store::ErrorKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType)]
#[yomi(namespace = "store")]
pub enum ErrorKind {
    /// A row with the same unique value (such as the same `id`) is already there.
    Conflict,
    /// The value cannot be kept (a type without `id: int`, a value that does not fit the column, or a store opened read
    /// only).
    Invalid,
    /// The store cannot be reached.
    Unavailable,
}

impl Error {
    /// An error of `kind` with `message`.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.message)
    }
}

impl std::error::Error for Error {}

/// One row: the columns in the order of the fields of the struct, `id` included.
pub type Record = Vec<(String, Cell)>;

/// A table scripts may use ([`StoreConfig::tables`](crate::StoreConfig::tables)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableSpec {
    /// The table's name.
    pub name: String,
    /// The full name of the `struct` its rows are (`main::Hero`), or `None` for any.
    pub ty: Option<String>,
}

impl TableSpec {
    /// A table of rows of any type.
    pub fn any(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ty: None,
        }
    }

    /// A table of rows of the `struct` `ty` (its full name).
    pub fn typed(name: impl Into<String>, ty: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ty: Some(ty.into()),
        }
    }
}
