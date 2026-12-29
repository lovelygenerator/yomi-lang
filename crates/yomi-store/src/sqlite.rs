//! A store in SQLite (feature `sqlite`).

use rusqlite::types::{Value as SqlValue, ValueRef};
use rusqlite::{Connection, ErrorCode, OptionalExtension, params_from_iter};

use crate::convert::record_id;
use crate::host::{Store, apply_one};
use crate::schema::{Affinity, StoredColumn};
use crate::types::{
    Aggregate, AssignOp, Cell, Change, Cmp, Condition, Error, ErrorKind, Query, Record,
};

/// Keeps rows in SQLite tables. A table is a SQLite table whose columns are the fields of the script's `struct`, with
/// `id INTEGER PRIMARY KEY`. The host makes the tables ([`SqliteStore::migrate`]); scripts do not.
#[derive(Debug)]
pub struct SqliteStore {
    conn: Connection,
}

impl SqliteStore {
    /// Opens (or makes) the database file at `path`.
    pub fn open(path: impl AsRef<std::path::Path>) -> rusqlite::Result<Self> {
        Connection::open(path).map(Self::from_connection)
    }

    /// A database in memory (gone when dropped).
    pub fn open_in_memory() -> rusqlite::Result<Self> {
        Connection::open_in_memory().map(Self::from_connection)
    }

    /// Uses a connection the host opened.
    pub fn from_connection(conn: Connection) -> Self {
        Self { conn }
    }

    /// The connection (to run the host's own SQL).
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    /// Brings the schema up to date: runs the steps from the one after `PRAGMA user_version`, each in a transaction, and
    /// sets `user_version` to the number of steps run so far. Keep the steps in order and only add new ones at the end.
    pub fn migrate(&mut self, steps: &[&str]) -> rusqlite::Result<()> {
        let done: usize = self
            .conn
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?
            .try_into()
            .unwrap_or(0);
        for (i, sql) in steps.iter().enumerate().skip(done) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
        }
        Ok(())
    }

    fn rows(&self, sql: &str, params: Vec<SqlValue>) -> Result<Vec<Record>, Error> {
        let mut stmt = self.conn.prepare_cached(sql).map_err(error)?;
        let names: Vec<String> = stmt.column_names().map(str::to_string).collect();
        let mut rows = stmt.query(params_from_iter(params)).map_err(error)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(error)? {
            let mut record = Vec::with_capacity(names.len());
            for (i, name) in names.iter().enumerate() {
                record.push((name.clone(), cell(row.get_ref(i).map_err(error)?, name)?));
            }
            out.push(record);
        }
        Ok(out)
    }

    fn execute(&self, sql: &str, params: Vec<SqlValue>) -> Result<usize, Error> {
        self.conn
            .prepare_cached(sql)
            .and_then(|mut s| s.execute(params_from_iter(params)))
            .map_err(error)
    }
}

impl Store for SqliteStore {
    fn get(&mut self, table: &str, id: i64) -> Result<Option<Record>, Error> {
        let sql = format!("SELECT * FROM {} WHERE \"id\" = ?", ident(table));
        Ok(self
            .rows(&sql, vec![SqlValue::Integer(id)])?
            .into_iter()
            .next())
    }

    fn find(&mut self, table: &str, query: &Query) -> Result<Vec<Record>, Error> {
        let mut params = Vec::new();
        let filter = where_sql(&query.filter, &mut params);
        let mut order: Vec<String> = query
            .order
            .iter()
            .map(|o| {
                format!(
                    "{} {}",
                    ident(o.field()),
                    if o.desc() { "DESC" } else { "ASC" }
                )
            })
            .collect();
        order.push("\"id\" ASC".to_string());
        let sql = format!(
            "SELECT * FROM {} WHERE {filter} ORDER BY {} LIMIT ? OFFSET ?",
            ident(table),
            order.join(", ")
        );
        params.push(SqlValue::Integer(
            i64::try_from(query.limit).unwrap_or(i64::MAX),
        ));
        params.push(SqlValue::Integer(
            i64::try_from(query.offset).unwrap_or(i64::MAX),
        ));
        self.rows(&sql, params)
    }

    fn count(&mut self, table: &str, filter: &Condition) -> Result<i64, Error> {
        let mut params = Vec::new();
        let sql = format!(
            "SELECT count(*) FROM {} WHERE {}",
            ident(table),
            where_sql(filter, &mut params)
        );
        self.conn
            .query_row(&sql, params_from_iter(params), |r| r.get(0))
            .map_err(error)
    }

    fn insert(&mut self, table: &str, record: Record) -> Result<i64, Error> {
        let given = record_id(&record);
        let cols: Vec<&(String, Cell)> = record
            .iter()
            .filter(|(f, _)| given != 0 || f != "id")
            .collect();
        let sql = format!(
            "INSERT INTO {} ({}) VALUES ({})",
            ident(table),
            cols.iter()
                .map(|(f, _)| ident(f))
                .collect::<Vec<_>>()
                .join(", "),
            vec!["?"; cols.len()].join(", ")
        );
        self.execute(&sql, cols.iter().map(|(_, c)| sql_value(c)).collect())?;
        Ok(if given == 0 {
            self.conn.last_insert_rowid()
        } else {
            given
        })
    }

    fn update(&mut self, table: &str, record: Record) -> Result<bool, Error> {
        let id = record_id(&record);
        let cols: Vec<&(String, Cell)> = record.iter().filter(|(f, _)| f != "id").collect();
        if cols.is_empty() {
            let sql = format!("SELECT 1 FROM {} WHERE \"id\" = ?", ident(table));
            return self
                .conn
                .query_row(&sql, [id], |_| Ok(()))
                .optional()
                .map(|r| r.is_some())
                .map_err(error);
        }
        let sql = format!(
            "UPDATE {} SET {} WHERE \"id\" = ?",
            ident(table),
            cols.iter()
                .map(|(f, _)| format!("{} = ?", ident(f)))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let mut params: Vec<SqlValue> = cols.iter().map(|(_, c)| sql_value(c)).collect();
        params.push(SqlValue::Integer(id));
        Ok(self.execute(&sql, params)? > 0)
    }

    fn delete(&mut self, table: &str, id: i64) -> Result<bool, Error> {
        let sql = format!("DELETE FROM {} WHERE \"id\" = ?", ident(table));
        Ok(self.execute(&sql, vec![SqlValue::Integer(id)])? > 0)
    }

    fn delete_where(&mut self, table: &str, filter: &Condition) -> Result<i64, Error> {
        let mut params = Vec::new();
        let sql = format!(
            "DELETE FROM {} WHERE {}",
            ident(table),
            where_sql(filter, &mut params)
        );
        Ok(self.execute(&sql, params)? as i64)
    }

    fn apply(&mut self, changes: &[Change]) -> Result<Vec<i64>, Error> {
        self.conn.execute_batch("BEGIN").map_err(error)?;
        let done = changes
            .iter()
            .map(|c| apply_one(self, c))
            .collect::<Result<Vec<_>, _>>();
        let end = if done.is_ok() { "COMMIT" } else { "ROLLBACK" };
        self.conn.execute_batch(end).map_err(error)?;
        done
    }

    fn update_where(
        &mut self,
        table: &str,
        filter: &Condition,
        assigns: &[AssignOp],
    ) -> Result<i64, Error> {
        if assigns.is_empty() {
            return self.count(table, filter);
        }
        let mut params = Vec::new();
        let sets: Vec<String> = assigns
            .iter()
            .map(|a| match a {
                AssignOp::Set(f, v) => {
                    params.push(sql_value(v));
                    format!("{} = ?", ident(f))
                }
                AssignOp::Add(f, v) => {
                    params.push(sql_value(v));
                    format!("{0} = {0} + ?", ident(f))
                }
            })
            .collect();
        let sql = format!(
            "UPDATE {} SET {} WHERE {}",
            ident(table),
            sets.join(", "),
            where_sql(filter, &mut params)
        );
        Ok(self.execute(&sql, params)? as i64)
    }

    fn upsert(&mut self, table: &str, record: Record) -> Result<i64, Error> {
        let id = record_id(&record);
        let others: Vec<&(String, Cell)> = record.iter().filter(|(f, _)| f != "id").collect();
        if id == 0 || others.is_empty() {
            if id != 0 && self.get(table, id)?.is_some() {
                return Ok(id);
            }
            return self.insert(table, record);
        }
        let sql = format!(
            "INSERT INTO {} ({}) VALUES ({}) ON CONFLICT(\"id\") DO UPDATE SET {}",
            ident(table),
            record
                .iter()
                .map(|(f, _)| ident(f))
                .collect::<Vec<_>>()
                .join(", "),
            vec!["?"; record.len()].join(", "),
            others
                .iter()
                .map(|(f, _)| format!("{0} = excluded.{0}", ident(f)))
                .collect::<Vec<_>>()
                .join(", ")
        );
        self.execute(&sql, record.iter().map(|(_, c)| sql_value(c)).collect())?;
        Ok(id)
    }

    fn aggregate(
        &mut self,
        table: &str,
        agg: Aggregate,
        field: &str,
        filter: &Condition,
    ) -> Result<Cell, Error> {
        let f = match agg {
            Aggregate::Sum => "sum",
            Aggregate::Min => "min",
            Aggregate::Max => "max",
            Aggregate::Avg => "avg",
        };
        let mut params = Vec::new();
        let sql = format!(
            "SELECT {f}({}) FROM {} WHERE {}",
            ident(field),
            ident(table),
            where_sql(filter, &mut params)
        );
        let mut stmt = self.conn.prepare_cached(&sql).map_err(error)?;
        let mut rows = stmt.query(params_from_iter(params)).map_err(error)?;
        match rows.next().map_err(error)? {
            Some(row) => cell(row.get_ref(0).map_err(error)?, field),
            None => Ok(Cell::Null),
        }
    }

    fn count_by(
        &mut self,
        table: &str,
        field: &str,
        filter: &Condition,
    ) -> Result<Vec<(Cell, i64)>, Error> {
        let mut params = Vec::new();
        let col = ident(field);
        let sql = format!(
            "SELECT {col}, count(*) FROM {} WHERE ({}) AND {col} IS NOT NULL GROUP BY {col} ORDER BY {col}",
            ident(table),
            where_sql(filter, &mut params)
        );
        let mut stmt = self.conn.prepare_cached(&sql).map_err(error)?;
        let mut rows = stmt.query(params_from_iter(params)).map_err(error)?;
        let mut out = Vec::new();
        while let Some(row) = rows.next().map_err(error)? {
            let value = cell(row.get_ref(0).map_err(error)?, field)?;
            out.push((value, row.get::<_, i64>(1).map_err(error)?));
        }
        Ok(out)
    }

    fn columns(&mut self, table: &str) -> Result<Option<Vec<StoredColumn>>, Error> {
        let mut stmt = self
            .conn
            .prepare_cached(
                "SELECT name, type, \"notnull\", dflt_value IS NOT NULL, pk FROM pragma_table_info(?)",
            )
            .map_err(error)?;
        let cols = stmt
            .query_map([table], |r| {
                Ok(StoredColumn {
                    name: r.get(0)?,
                    affinity: Affinity::of_declared(&r.get::<_, String>(1)?),
                    nullable: r.get::<_, i64>(2)? == 0,
                    has_default: r.get(3)?,
                    key: r.get::<_, i64>(4)? > 0,
                })
            })
            .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
            .map_err(error)?;
        Ok(Some(cols))
    }

    /// The database file as SQLite writes it (`sqlite3_serialize`).
    fn snapshot(&mut self) -> Result<Option<Vec<u8>>, Error> {
        let data = self.conn.serialize(rusqlite::MAIN_DB).map_err(error)?;
        Ok(Some(data.to_vec()))
    }

    /// Replaces the database with the bytes of a database file (`sqlite3_deserialize`). The database is in memory from
    /// then on, even when the store was opened from a file.
    fn restore(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.conn.flush_prepared_statement_cache();
        self.conn
            .deserialize_read_exact(rusqlite::MAIN_DB, bytes, bytes.len(), false)
            .map_err(error)?;
        // Bytes that are not a database are only found when they are read
        self.conn
            .query_row("SELECT count(*) FROM sqlite_schema", [], |r| {
                r.get::<_, i64>(0)
            })
            .map_err(|e| Error::new(ErrorKind::Invalid, e.to_string()))?;
        Ok(())
    }
}

fn cell(v: ValueRef<'_>, name: &str) -> Result<Cell, Error> {
    Ok(match v {
        ValueRef::Null => Cell::Null,
        ValueRef::Integer(n) => Cell::Int(n),
        ValueRef::Real(x) => Cell::Float(x),
        ValueRef::Text(t) => Cell::Text(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(_) => {
            return Err(Error::new(
                ErrorKind::Invalid,
                format!("the column {name} holds a blob"),
            ));
        }
    })
}

/// A quoted name. Names are checked to be `[A-Za-z_][A-Za-z0-9_]*` before they reach here.
fn ident(name: &str) -> String {
    format!("\"{name}\"")
}

fn sql_value(c: &Cell) -> SqlValue {
    match c {
        Cell::Null => SqlValue::Null,
        Cell::Int(n) => SqlValue::Integer(*n),
        Cell::Float(x) => SqlValue::Real(*x),
        Cell::Text(s) => SqlValue::Text(s.clone()),
    }
}

fn where_sql(c: &Condition, params: &mut Vec<SqlValue>) -> String {
    match c {
        Condition::All => "1".to_string(),
        Condition::Never => "0".to_string(),
        Condition::Cmp(f, op, v) => {
            let op = match op {
                Cmp::Eq => "=",
                Cmp::Ne => "<>",
                Cmp::Lt => "<",
                Cmp::Le => "<=",
                Cmp::Gt => ">",
                Cmp::Ge => ">=",
            };
            params.push(sql_value(v));
            format!("{} {op} ?", ident(f))
        }
        Condition::IsNull(f) => format!("{} IS NULL", ident(f)),
        Condition::OneOf(_, vs) if vs.is_empty() => "0".to_string(),
        Condition::OneOf(f, vs) => {
            params.extend(vs.iter().map(sql_value));
            format!("{} IN ({})", ident(f), vec!["?"; vs.len()].join(", "))
        }
        Condition::Contains(f, part) => {
            params.push(SqlValue::Text(part.clone()));
            format!("instr({}, ?) > 0", ident(f))
        }
        Condition::And(cs) if cs.is_empty() => "1".to_string(),
        Condition::Or(cs) if cs.is_empty() => "0".to_string(),
        Condition::And(cs) | Condition::Or(cs) => {
            let join = if matches!(c, Condition::And(_)) {
                " AND "
            } else {
                " OR "
            };
            let parts: Vec<String> = cs
                .iter()
                .map(|c| format!("({})", where_sql(c, params)))
                .collect();
            parts.join(join)
        }
        Condition::Not(c) => format!("NOT ({})", where_sql(c, params)),
    }
}

fn error(e: rusqlite::Error) -> Error {
    let kind = match e.sqlite_error_code() {
        Some(ErrorCode::ConstraintViolation) => ErrorKind::Conflict,
        Some(
            ErrorCode::CannotOpen
            | ErrorCode::DatabaseBusy
            | ErrorCode::DatabaseLocked
            | ErrorCode::NotADatabase
            | ErrorCode::DatabaseCorrupt
            | ErrorCode::SystemIoFailure
            | ErrorCode::ReadOnly,
        ) => ErrorKind::Unavailable,
        _ => ErrorKind::Invalid,
    };
    Error::new(kind, e.to_string())
}
