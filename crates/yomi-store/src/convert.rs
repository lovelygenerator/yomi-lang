//! Between script values and rows: a `struct` is a row, and its fields are the columns.

use yomi_core::{Ty, TypeArg, TypeKind, Value};

use crate::types::{Cell, Error, ErrorKind, Record};

/// The cell of a value that is one column as it is: numbers, `bool`, `str`, `Option` of them and variants without
/// arguments. `None` for other values.
pub(crate) fn scalar_cell(v: &Value) -> Option<Cell> {
    Some(match v {
        Value::Int(n) => Cell::Int(*n),
        Value::Float(x) => Cell::Float(*x),
        Value::Bool(b) => Cell::Int(i64::from(*b)),
        Value::Str(s) => Cell::Text(s.to_string()),
        Value::Option(o) => match o.get() {
            None => Cell::Null,
            Some(v) => match scalar_cell(v)? {
                Cell::Null => return None,
                c => c,
            },
        },
        Value::Enum(e) if e.args().is_empty() => Cell::Text(e.variant().to_string()),
        _ => return None,
    })
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::Invalid, message)
}

/// The fields of the `struct` `name` (with the type arguments `args`), checking that it has `id: int`.
pub(crate) fn struct_fields(
    ty: &TypeArg,
    name: &str,
    args: &[Ty],
) -> Result<Vec<(yomi_core::Shared<str>, Ty)>, Error> {
    let decl = ty
        .decl(name)
        .ok_or_else(|| invalid(format!("{name} is not a struct")))?;
    let TypeKind::Struct { fields } = decl.kind_with(args).into_owned() else {
        return Err(invalid(format!("{name} is not a struct")));
    };
    if !fields.iter().any(|(f, t)| &**f == "id" && *t == Ty::Int) {
        return Err(invalid(format!("{name} has no field id: int")));
    }
    Ok(fields)
}

/// The row of a `struct` value.
pub(crate) fn to_record(v: &Value, ty: &TypeArg) -> Result<Record, Error> {
    let Ty::Struct(name, args) = ty.ty() else {
        return Err(invalid(format!("{} is not a struct", ty.ty().name())));
    };
    struct_fields(ty, name, args)?;
    let Value::Struct(s) = v else {
        return Err(invalid(format!("{name} is not a struct")));
    };
    Ok(s.fields()
        .map(|(f, v)| {
            let cell = scalar_cell(v).unwrap_or_else(|| Cell::Text(yomi_std::json::to_string(v)));
            (f.to_string(), cell)
        })
        .collect())
}

/// The `id` of a row.
pub(crate) fn record_id(r: &Record) -> i64 {
    r.iter()
        .find_map(|(f, c)| match (f.as_str(), c) {
            ("id", Cell::Int(n)) => Some(*n),
            _ => None,
        })
        .unwrap_or(0)
}

/// The `struct` value of the type `ty` decides, made from a row. Columns the `struct` does not have are left out, and
/// missing columns take the default value of the field (or `None`), as `json::from_str` does.
pub(crate) fn from_record(r: &Record, ty: &TypeArg, max_bytes: usize) -> Result<Value, Error> {
    let Ty::Struct(name, args) = ty.ty() else {
        return Err(invalid(format!("{} is not a struct", ty.ty().name())));
    };
    let fields = struct_fields(ty, name, args)?;
    let mut json = String::from("{");
    for (field, fty) in &fields {
        let Some((_, cell)) = r.iter().find(|(c, _)| **c == **field) else {
            continue;
        };
        let Some(text) = cell_json(cell, fty) else {
            continue;
        };
        if json.len() > 1 {
            json.push(',');
        }
        json.push_str(&quote(field));
        json.push(':');
        json.push_str(&text);
    }
    json.push('}');
    yomi_std::json::from_str(&json, ty, max_bytes).map_err(|e| {
        invalid(format!(
            "column {} of {name} does not fit: {:?}",
            e.path, e.kind
        ))
    })
}

/// The value of the type `ty` decides, made from one cell.
pub(crate) fn cell_value(cell: &Cell, ty: &TypeArg, max_bytes: usize) -> Result<Value, Error> {
    let text = cell_json(cell, ty.ty())
        .ok_or_else(|| invalid(format!("NULL is not a {}", ty.ty().name())))?;
    yomi_std::json::from_str(&text, ty, max_bytes).map_err(|e| {
        invalid(format!(
            "the column does not fit {}: {:?}",
            ty.ty().name(),
            e.kind
        ))
    })
}

/// The JSON of a cell as a value of `ty`. `None` for `Null` in a field that is not an `Option` (the field is then
/// missing).
fn cell_json(cell: &Cell, ty: &Ty) -> Option<String> {
    Some(match (cell, ty) {
        (Cell::Null, Ty::Option(_)) => "null".to_string(),
        (Cell::Null, _) => return None,
        (c, Ty::Option(inner)) => return cell_json(c, inner),
        (Cell::Int(n), Ty::Bool) => (*n != 0).to_string(),
        (Cell::Int(n), _) => n.to_string(),
        (Cell::Float(x), _) => format!("{x:?}"),
        (Cell::Text(s), Ty::Str) => quote(s),
        (Cell::Text(s), Ty::Enum(..)) if !s.starts_with(['{', '"']) => quote(s),
        (Cell::Text(s), _) => s.clone(),
    })
}

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
