//! A store in memory, for tests, exploring branches and the Web.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::convert::record_id;
use crate::host::{Store, apply_one};
use crate::types::{
    Aggregate, AssignOp, Cell, Change, Cmp, Condition, Error, ErrorKind, Query, Record,
};

/// Keeps rows in memory. A table is made by the first row added to it; reading a table that has none gives no rows.
///
/// Conditions and orders behave as in [`SqliteStore`](crate::SqliteStore): numbers compare by value, strings by their
/// bytes, a `Null` column matches no comparison, and in ascending order `Null` comes first, then numbers, then strings.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MemoryStore {
    tables: BTreeMap<String, BTreeMap<i64, Record>>,
}

impl MemoryStore {
    /// No tables.
    pub fn new() -> Self {
        Self::default()
    }

    /// The rows of `table` in ascending order of `id`.
    pub fn rows(&self, table: &str) -> impl Iterator<Item = &Record> {
        self.tables
            .get(table)
            .into_iter()
            .flat_map(BTreeMap::values)
    }

    fn matching<'a>(&'a self, table: &str, c: &'a Condition) -> impl Iterator<Item = &'a Record> {
        self.rows(table).filter(move |r| matches(r, c))
    }
}

impl Store for MemoryStore {
    fn get(&mut self, table: &str, id: i64) -> Result<Option<Record>, Error> {
        Ok(self.tables.get(table).and_then(|t| t.get(&id)).cloned())
    }

    fn find(&mut self, table: &str, query: &Query) -> Result<Vec<Record>, Error> {
        let mut rows: Vec<&Record> = self.matching(table, &query.filter).collect();
        rows.sort_by(|a, b| {
            for o in &query.order {
                let ord = rank(column(a, o.field()), column(b, o.field()));
                let ord = if o.desc() { ord.reverse() } else { ord };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            record_id(a).cmp(&record_id(b))
        });
        Ok(rows
            .into_iter()
            .skip(query.offset)
            .take(query.limit)
            .cloned()
            .collect())
    }

    fn count(&mut self, table: &str, filter: &Condition) -> Result<i64, Error> {
        Ok(self.matching(table, filter).count() as i64)
    }

    fn insert(&mut self, table: &str, mut record: Record) -> Result<i64, Error> {
        let rows = self.tables.entry(table.to_string()).or_default();
        let mut id = record_id(&record);
        if id == 0 {
            id = rows.keys().next_back().map_or(1, |k| (*k).max(0) + 1);
            for (f, c) in &mut record {
                if f == "id" {
                    *c = Cell::Int(id);
                }
            }
        }
        if rows.contains_key(&id) {
            return Err(Error::new(
                ErrorKind::Conflict,
                format!("{table} already has id {id}"),
            ));
        }
        rows.insert(id, record);
        Ok(id)
    }

    fn update(&mut self, table: &str, record: Record) -> Result<bool, Error> {
        let id = record_id(&record);
        match self.tables.get_mut(table).and_then(|t| t.get_mut(&id)) {
            Some(row) => {
                *row = record;
                Ok(true)
            }
            None => Ok(false),
        }
    }

    fn delete(&mut self, table: &str, id: i64) -> Result<bool, Error> {
        Ok(self
            .tables
            .get_mut(table)
            .is_some_and(|t| t.remove(&id).is_some()))
    }

    fn delete_where(&mut self, table: &str, filter: &Condition) -> Result<i64, Error> {
        let Some(rows) = self.tables.get_mut(table) else {
            return Ok(0);
        };
        let before = rows.len();
        rows.retain(|_, r| !matches(r, filter));
        Ok((before - rows.len()) as i64)
    }

    fn apply(&mut self, changes: &[Change]) -> Result<Vec<i64>, Error> {
        let mut copy = self.clone();
        let done = changes
            .iter()
            .map(|c| apply_one(&mut copy, c))
            .collect::<Result<Vec<_>, _>>()?;
        *self = copy;
        Ok(done)
    }

    fn snapshot(&mut self) -> Result<Option<Vec<u8>>, Error> {
        Ok(Some(self.to_bytes()))
    }

    fn restore(&mut self, bytes: &[u8]) -> Result<(), Error> {
        *self = Self::from_bytes(bytes).ok_or_else(|| invalid("not a copy of a memory store"))?;
        Ok(())
    }
}

/// The first bytes of a copy ([`MemoryStore::to_bytes`]); the last one is the version of the layout.
const MAGIC: &[u8; 4] = b"yms\x01";

impl MemoryStore {
    /// Everything kept, as bytes for [`MemoryStore::from_bytes`]. Equal stores give equal bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        fn len(out: &mut Vec<u8>, n: usize) {
            out.extend_from_slice(&(n as u64).to_le_bytes());
        }
        fn text(out: &mut Vec<u8>, s: &str) {
            len(out, s.len());
            out.extend_from_slice(s.as_bytes());
        }
        let mut out = MAGIC.to_vec();
        len(&mut out, self.tables.len());
        for (name, rows) in &self.tables {
            text(&mut out, name);
            len(&mut out, rows.len());
            for row in rows.values() {
                len(&mut out, row.len());
                for (field, cell) in row {
                    text(&mut out, field);
                    match cell {
                        Cell::Null => out.push(0),
                        Cell::Int(n) => {
                            out.push(1);
                            out.extend_from_slice(&n.to_le_bytes());
                        }
                        Cell::Float(x) => {
                            out.push(2);
                            out.extend_from_slice(&x.to_bits().to_le_bytes());
                        }
                        Cell::Text(t) => {
                            out.push(3);
                            text(&mut out, t);
                        }
                    }
                }
            }
        }
        out
    }

    /// The store kept in `bytes` made by [`MemoryStore::to_bytes`]. `None` when they are not such bytes.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        struct Reader<'a>(&'a [u8]);
        impl Reader<'_> {
            fn take(&mut self, n: usize) -> Option<&[u8]> {
                if self.0.len() < n {
                    return None;
                }
                let (head, rest) = self.0.split_at(n);
                self.0 = rest;
                Some(head)
            }
            fn u64(&mut self) -> Option<u64> {
                Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
            }
            fn len(&mut self) -> Option<usize> {
                let n = usize::try_from(self.u64()?).ok()?;
                // Every item takes at least one byte, so a larger count cannot be right
                (n <= self.0.len()).then_some(n)
            }
            fn text(&mut self) -> Option<String> {
                let n = self.len()?;
                String::from_utf8(self.take(n)?.to_vec()).ok()
            }
        }
        let mut r = Reader(bytes.strip_prefix(MAGIC.as_slice())?);
        let mut tables = BTreeMap::new();
        for _ in 0..r.len()? {
            let name = r.text()?;
            let mut rows = BTreeMap::new();
            for _ in 0..r.len()? {
                let mut row = Record::new();
                for _ in 0..r.len()? {
                    let field = r.text()?;
                    let cell = match r.take(1)?[0] {
                        0 => Cell::Null,
                        1 => Cell::Int(r.u64()?.cast_signed()),
                        2 => Cell::Float(f64::from_bits(r.u64()?)),
                        3 => Cell::Text(r.text()?),
                        _ => return None,
                    };
                    row.push((field, cell));
                }
                rows.insert(record_id(&row), row);
            }
            tables.insert(name, rows);
        }
        r.0.is_empty().then_some(Self { tables })
    }
}

pub(crate) fn column<'a>(r: &'a Record, field: &str) -> &'a Cell {
    r.iter()
        .find(|(f, _)| f == field)
        .map_or(&Cell::Null, |(_, c)| c)
}

/// The order of SQLite: `Null`, then numbers by value, then strings by bytes.
pub(crate) fn rank(a: &Cell, b: &Cell) -> Ordering {
    fn class(c: &Cell) -> u8 {
        match c {
            Cell::Null => 0,
            Cell::Int(_) | Cell::Float(_) => 1,
            Cell::Text(_) => 2,
        }
    }
    compare(a, b).unwrap_or_else(|| class(a).cmp(&class(b)))
}

/// `None` when either is `Null` or they are of different kinds.
fn compare(a: &Cell, b: &Cell) -> Option<Ordering> {
    match (a, b) {
        (Cell::Int(x), Cell::Int(y)) => Some(x.cmp(y)),
        (Cell::Int(x), Cell::Float(y)) => (*x as f64).partial_cmp(y),
        (Cell::Float(x), Cell::Int(y)) => x.partial_cmp(&(*y as f64)),
        (Cell::Float(x), Cell::Float(y)) => x.partial_cmp(y),
        (Cell::Text(x), Cell::Text(y)) => Some(x.as_bytes().cmp(y.as_bytes())),
        _ => None,
    }
}

fn matches(r: &Record, c: &Condition) -> bool {
    truth(r, c) == Some(true)
}

/// The truth of `c` for the row in SQL's three values (`None` is unknown: a comparison with `Null`).
fn truth(r: &Record, c: &Condition) -> Option<bool> {
    match c {
        Condition::All => Some(true),
        Condition::Never => Some(false),
        Condition::Cmp(f, op, v) => compare(column(r, f), v).map(|o| match op {
            Cmp::Eq => o == Ordering::Equal,
            Cmp::Ne => o != Ordering::Equal,
            Cmp::Lt => o == Ordering::Less,
            Cmp::Le => o != Ordering::Greater,
            Cmp::Gt => o == Ordering::Greater,
            Cmp::Ge => o != Ordering::Less,
        }),
        Condition::IsNull(f) => Some(*column(r, f) == Cell::Null),
        Condition::OneOf(f, vs) => {
            let have = column(r, f);
            if *have == Cell::Null {
                return if vs.is_empty() { Some(false) } else { None };
            }
            Some(vs.iter().any(|v| compare(have, v) == Some(Ordering::Equal)))
        }
        Condition::Contains(f, part) => match column(r, f) {
            Cell::Null => None,
            Cell::Text(s) => Some(s.contains(part.as_str())),
            _ => Some(false),
        },
        Condition::And(cs) => cs
            .iter()
            .try_fold(Some(true), |acc, c| match truth(r, c) {
                Some(false) => Err(()),
                None => Ok(None),
                Some(true) => Ok(acc),
            })
            .unwrap_or(Some(false)),
        Condition::Or(cs) => cs
            .iter()
            .try_fold(Some(false), |acc, c| match truth(r, c) {
                Some(true) => Err(()),
                None => Ok(None),
                Some(false) => Ok(acc),
            })
            .unwrap_or(Some(true)),
        Condition::Not(c) => truth(r, c).map(|b| !b),
    }
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::Invalid, message)
}

/// `a + b` for numbers (`Null` stays `Null`).
fn add(a: &Cell, b: &Cell, field: &str) -> Result<Cell, Error> {
    Ok(match (a, b) {
        (Cell::Null, _) | (_, Cell::Null) => Cell::Null,
        (Cell::Int(x), Cell::Int(y)) => Cell::Int(
            x.checked_add(*y)
                .ok_or_else(|| invalid(format!("{field} overflows")))?,
        ),
        (Cell::Int(x), Cell::Float(y)) => Cell::Float(*x as f64 + y),
        (Cell::Float(x), Cell::Int(y)) => Cell::Float(x + *y as f64),
        (Cell::Float(x), Cell::Float(y)) => Cell::Float(x + y),
        _ => return Err(invalid(format!("{field} is not a number"))),
    })
}

/// The row with `assigns` done in order.
pub(crate) fn assign(mut r: Record, assigns: &[AssignOp]) -> Result<Record, Error> {
    for a in assigns {
        let field = a.field();
        if field == "id" {
            return Err(invalid("id cannot be changed"));
        }
        let new = match a {
            AssignOp::Set(_, v) => v.clone(),
            AssignOp::Add(_, v) => add(column(&r, field), v, field)?,
        };
        match r.iter_mut().find(|(f, _)| f == field) {
            Some((_, c)) => *c = new,
            None => r.push((field.to_string(), new)),
        }
    }
    Ok(r)
}

/// `agg` over the cells, leaving out `Null`.
pub(crate) fn aggregate_cells<'a>(
    agg: Aggregate,
    cells: impl Iterator<Item = &'a Cell>,
) -> Result<Cell, Error> {
    let mut values = cells.filter(|c| **c != Cell::Null).peekable();
    if values.peek().is_none() {
        return Ok(Cell::Null);
    }
    Ok(match agg {
        Aggregate::Sum => {
            let mut total = Cell::Int(0);
            for v in values {
                total = add(&total, v, "the sum")?;
            }
            total
        }
        Aggregate::Avg => {
            let (mut sum, mut n) = (0.0, 0usize);
            for v in values {
                match v {
                    Cell::Int(x) => sum += *x as f64,
                    Cell::Float(x) => sum += x,
                    _ => return Err(invalid("the column is not a number")),
                }
                n += 1;
            }
            Cell::Float(sum / n as f64)
        }
        Aggregate::Min | Aggregate::Max => {
            let mut best: Option<&Cell> = None;
            for v in values {
                let better = best.is_none_or(|b| {
                    let o = rank(v, b);
                    if agg == Aggregate::Min {
                        o == Ordering::Less
                    } else {
                        o == Ordering::Greater
                    }
                });
                if better {
                    best = Some(v);
                }
            }
            best.cloned().unwrap_or(Cell::Null)
        }
    })
}

/// The number of each value, in ascending order of the value, leaving out `Null`.
pub(crate) fn count_cells<'a>(cells: impl Iterator<Item = &'a Cell>) -> Vec<(Cell, i64)> {
    let mut sorted: Vec<&Cell> = cells.filter(|c| **c != Cell::Null).collect();
    sorted.sort_by(|a, b| rank(a, b));
    let mut out: Vec<(Cell, i64)> = Vec::new();
    for c in sorted {
        match out.last_mut() {
            Some((v, n)) if compare(v, c) == Some(Ordering::Equal) => *n += 1,
            _ => out.push((c.clone(), 1)),
        }
    }
    out
}
