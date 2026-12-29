//! The columns a `struct` needs and the columns a store keeps: making tables for a type and checking that they fit.
//!
//! The SQL is SQLite's. A row's columns follow [`crate::Cell`]: `int` and `bool` are integers, `float` is a real number,
//! `str` and variants without arguments are text, `Option`s of them may be `NULL`, and other values are text holding
//! JSON.

use yomi_core::{Ty, TypeDecl, TypeKind, find_type};

use crate::types::{Error, ErrorKind};

/// The kind of a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ColumnKind {
    /// An integer (`int`, `bool`; and `id`).
    Integer,
    /// A floating point number (`float`).
    Real,
    /// Text (`str`, variants, JSON).
    Text,
}

impl ColumnKind {
    fn sql(self) -> &'static str {
        match self {
            ColumnKind::Integer => "INTEGER",
            ColumnKind::Real => "REAL",
            ColumnKind::Text => "TEXT",
        }
    }
}

/// A column a field of a `struct` needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// The field's name.
    pub name: String,
    /// The kind.
    pub kind: ColumnKind,
    /// Whether it may be `NULL` (an `Option` field).
    pub nullable: bool,
    /// Whether it is the key (`id`).
    pub key: bool,
    /// The SQL literal that fills it in rows added before the column was (`0`, `''`, the first variant, …). `None` when
    /// there is no value to choose (a field of a `struct` type).
    pub fill: Option<String>,
}

/// The kind a store gives a kept column (SQLite's type affinity).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Affinity {
    /// `INTEGER`.
    Integer,
    /// `REAL`.
    Real,
    /// `TEXT`.
    Text,
    /// `NUMERIC` (integers and reals).
    Numeric,
    /// No type (takes anything).
    Any,
}

impl Affinity {
    /// The affinity of a declared column type, by SQLite's rules.
    pub fn of_declared(decl: &str) -> Self {
        let d = decl.to_ascii_uppercase();
        if d.contains("INT") {
            Affinity::Integer
        } else if d.contains("CHAR") || d.contains("CLOB") || d.contains("TEXT") {
            Affinity::Text
        } else if d.is_empty() || d.contains("BLOB") {
            Affinity::Any
        } else if d.contains("REAL") || d.contains("FLOA") || d.contains("DOUB") {
            Affinity::Real
        } else {
            Affinity::Numeric
        }
    }

    fn fits(self, kind: ColumnKind) -> bool {
        matches!(
            (self, kind),
            (Affinity::Any, _)
                | (Affinity::Integer, ColumnKind::Integer)
                | (Affinity::Real, ColumnKind::Real)
                | (Affinity::Text, ColumnKind::Text)
                | (Affinity::Numeric, ColumnKind::Integer | ColumnKind::Real)
        )
    }
}

/// A column as a store keeps it ([`crate::Store::columns`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredColumn {
    /// The name.
    pub name: String,
    /// The kind.
    pub affinity: Affinity,
    /// Whether it may be `NULL`.
    pub nullable: bool,
    /// Whether it is the primary key.
    pub key: bool,
    /// Whether it has a default value.
    pub has_default: bool,
}

/// What it takes to make a table fit a type ([`diff`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchemaDiff {
    /// SQL statements that make the table or add its missing columns, in order.
    pub statements: Vec<String>,
    /// What each statement adds, in the same order: the table (`hero`) or the column (`hero.title`).
    pub missing: Vec<String>,
    /// Differences the statements cannot fix (a column of another kind, a column that must not be `NULL`, …), one line
    /// each, for people.
    pub problems: Vec<String>,
}

impl SchemaDiff {
    /// Whether the table already fits.
    pub fn is_empty(&self) -> bool {
        self.statements.is_empty() && self.problems.is_empty()
    }
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::Invalid, message)
}

/// Why a type cannot be the rows of a table ([`row_type_problem`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RowTypeProblem {
    /// No type has the name.
    NotFound,
    /// The type is not a `struct`.
    NotStruct,
    /// The `struct` has type parameters.
    Generic,
    /// The `struct` has no field `id: int`.
    NoId,
}

impl RowTypeProblem {
    /// A name for messages: `not_found`, `not_struct`, `generic` or `no_id`.
    pub fn as_str(self) -> &'static str {
        match self {
            RowTypeProblem::NotFound => "not_found",
            RowTypeProblem::NotStruct => "not_struct",
            RowTypeProblem::Generic => "generic",
            RowTypeProblem::NoId => "no_id",
        }
    }
}

/// Why the type named `name` (its full name, `main::Hero`) among `types` cannot be the rows of a table, or `None` when it
/// is a `struct` without type parameters that has `id: int`.
pub fn row_type_problem(types: &[TypeDecl], name: &str) -> Option<RowTypeProblem> {
    let Some(decl) = find_type(types, name) else {
        return Some(RowTypeProblem::NotFound);
    };
    let TypeKind::Struct { fields } = &decl.kind() else {
        return Some(RowTypeProblem::NotStruct);
    };
    if !decl.params().is_empty() {
        return Some(RowTypeProblem::Generic);
    }
    if !fields.iter().any(|(f, t)| &**f == "id" && *t == Ty::Int) {
        return Some(RowTypeProblem::NoId);
    }
    None
}

/// The columns of the `struct` named `name` (its full name, `main::Hero`) among `types`, in the order of its fields.
/// Fails when it is not a `struct` without type parameters that has `id: int`.
pub fn columns(types: &[TypeDecl], name: &str) -> Result<Vec<Column>, Error> {
    if let Some(problem) = row_type_problem(types, name) {
        return Err(invalid(match problem {
            RowTypeProblem::NotFound => format!("{name} is not a type"),
            RowTypeProblem::NotStruct => format!("{name} is not a struct"),
            RowTypeProblem::Generic => format!("{name} has type parameters"),
            RowTypeProblem::NoId => format!("{name} has no field id: int"),
        }));
    }
    let Some(TypeKind::Struct { fields }) = find_type(types, name).map(TypeDecl::kind) else {
        unreachable!("checked by row_type_problem");
    };
    Ok(fields.iter().map(|(f, t)| column(types, f, t)).collect())
}

fn column(types: &[TypeDecl], name: &str, ty: &Ty) -> Column {
    let (inner, nullable) = match ty {
        Ty::Option(inner) => (&**inner, true),
        t => (t, false),
    };
    let (kind, fill) = match inner {
        Ty::Int | Ty::Bool => (ColumnKind::Integer, Some("0".to_string())),
        Ty::Float => (ColumnKind::Real, Some("0.0".to_string())),
        Ty::Str => (ColumnKind::Text, Some("''".to_string())),
        Ty::List(_) => (ColumnKind::Text, Some("'[]'".to_string())),
        Ty::Map(..) => (ColumnKind::Text, Some("'{}'".to_string())),
        Ty::Enum(n, _) => (ColumnKind::Text, first_variant(types, n)),
        _ => (ColumnKind::Text, None),
    };
    Column {
        name: name.to_string(),
        kind,
        nullable,
        key: name == "id" && *ty == Ty::Int,
        fill: if nullable {
            Some("NULL".to_string())
        } else {
            fill
        },
    }
}

/// The first variant of the `enum`, as a SQL literal, when it has no arguments.
fn first_variant(types: &[TypeDecl], name: &str) -> Option<String> {
    let TypeKind::Enum { variants } = &find_type(types, name)?.kind() else {
        return None;
    };
    let v = variants.first().filter(|v| v.args().is_empty())?;
    Some(format!("'{}'", v.name()))
}

fn ident(name: &str) -> String {
    format!("\"{name}\"")
}

fn column_sql(c: &Column) -> String {
    if c.key {
        return format!("{} INTEGER PRIMARY KEY", ident(&c.name));
    }
    let null = if c.nullable { "" } else { " NOT NULL" };
    format!("{} {}{null}", ident(&c.name), c.kind.sql())
}

/// The `CREATE TABLE` statement of `table` with `columns`.
pub fn create_table(table: &str, columns: &[Column]) -> String {
    let cols: Vec<String> = columns
        .iter()
        .map(|c| format!("  {}", column_sql(c)))
        .collect();
    format!("CREATE TABLE {} (\n{}\n);", ident(table), cols.join(",\n"))
}

/// What makes `table`, kept with the columns `have` (`None` or empty when it does not exist), fit `want`.
pub fn diff(table: &str, want: &[Column], have: Option<&[StoredColumn]>) -> SchemaDiff {
    let mut out = SchemaDiff::default();
    let have = match have {
        Some(h) if !h.is_empty() => h,
        _ => {
            out.statements.push(create_table(table, want));
            out.missing.push(table.to_string());
            return out;
        }
    };
    for c in want {
        let Some(s) = have.iter().find(|s| s.name == c.name) else {
            match (&c.fill, c.key) {
                (Some(fill), false) => {
                    let default = if c.nullable {
                        String::new()
                    } else {
                        format!(" DEFAULT {fill}")
                    };
                    out.statements.push(format!(
                        "ALTER TABLE {} ADD COLUMN {}{default};",
                        ident(table),
                        column_sql(c)
                    ));
                    out.missing.push(format!("{table}.{}", c.name));
                }
                _ => out.problems.push(format!(
                    "{table}.{}: no column, and no value to fill it",
                    c.name
                )),
            }
            continue;
        };
        if c.key && !(s.key && s.affinity == Affinity::Integer) {
            out.problems
                .push(format!("{table}.id: not an INTEGER PRIMARY KEY"));
        } else if !s.affinity.fits(c.kind) {
            out.problems.push(format!(
                "{table}.{}: the column is {:?}, the field needs {}",
                c.name,
                s.affinity,
                c.kind.sql()
            ));
        } else if c.nullable && !s.nullable && !s.key {
            out.problems.push(format!(
                "{table}.{}: the column is NOT NULL, the field is an Option",
                c.name
            ));
        }
    }
    for s in have {
        if !want.iter().any(|c| c.name == s.name) && !s.nullable && !s.has_default && !s.key {
            out.problems.push(format!(
                "{table}.{}: NOT NULL without a default, and not a field (adding rows would fail)",
                s.name
            ));
        }
    }
    out
}
