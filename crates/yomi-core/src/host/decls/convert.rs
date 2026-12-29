//! Conversion between values (defaults and constants) and JSON in declaration files.

use crate::value::OptionValue;

use super::*;
use crate::value::{EnumValue, StructValue};

/// Turns a value into JSON in the default form of `serde_json` (`Option` is `null` or the value, `Result` is `{"Ok": v}` or
/// `{"Err": v}`, `enum` is `"Name"` or `{"Name": payload}`, a tuple struct is its value or an array). Maps with keys other
/// than `str` and `int` are arrays of `[key, value]` pairs, and `Identity` is `{id, name}`.
pub(super) fn value_json(v: &Value) -> Json {
    match v {
        Value::Unit
        | Value::Fn(_)
        | Value::Label(_)
        | Value::Iter(_)
        | Value::Fiber(_)
        | Value::Sender(_)
        | Value::Receiver(_) => Json::Null,
        Value::Int(n) => Json::from(*n),
        Value::Float(x) => Json::from(*x),
        Value::Fixed(x) => s(&x.to_string()),
        Value::Bool(b) => Json::Bool(*b),
        Value::Char(c) => s(&c.to_string()),
        Value::Str(t) => s(t),
        Value::Identity(i) => obj(vec![("id".into(), s(&i.id)), ("name".into(), s(&i.name))]),
        Value::List(items) => Json::Array(items.as_slice().iter().map(value_json).collect()),
        Value::Map(entries) => match entries
            .iter()
            .map(|(k, _)| match k {
                Value::Str(t) => Some(t.to_string()),
                Value::Char(c) => Some(c.to_string()),
                Value::Int(n) => Some(n.to_string()),
                _ => None,
            })
            .collect::<Option<Vec<_>>>()
        {
            Some(keys) => Json::Object(
                keys.into_iter()
                    .zip(entries.iter().map(|(_, v)| value_json(v)))
                    .collect(),
            ),
            None => Json::Array(
                entries
                    .iter()
                    .map(|(k, v)| Json::Array(vec![value_json(k), value_json(v)]))
                    .collect(),
            ),
        },
        Value::Option(OptionValue(None)) => Json::Null,
        Value::Option(OptionValue(Some(inner))) => value_json(inner),
        Value::Result(r) => match r.get() {
            Ok(v) => obj(vec![("Ok".into(), value_json(v))]),
            Err(v) => obj(vec![("Err".into(), value_json(v))]),
        },
        Value::Tuple(st) => Json::Array(st.values().iter().map(value_json).collect()),
        Value::Struct(st) if is_tuple_struct(st.fields().map(|(n, _)| n)) => match st.values() {
            [x] => value_json(x),
            xs => Json::Array(xs.iter().map(value_json).collect()),
        },
        Value::Struct(st) => obj(st
            .fields()
            .map(|(n, v)| (n.to_string(), value_json(v)))
            .collect()),
        Value::Enum(e) => {
            let payload = match (e.field_names(), e.args()) {
                (_, []) => return s(e.variant()),
                (Some(names), xs) => obj(names
                    .iter()
                    .zip(xs)
                    .map(|(n, v)| (n.to_string(), value_json(v)))
                    .collect()),
                (None, [x]) => value_json(x),
                (None, xs) => Json::Array(xs.iter().map(value_json).collect()),
            };
            obj(vec![(e.variant().to_string(), payload)])
        }
    }
}

/// Whether the fields are those of a tuple struct (`0`, `1`, … and at least one).
fn is_tuple_struct<'a>(names: impl Iterator<Item = &'a str>) -> bool {
    let mut n = 0;
    for name in names {
        if name != n.to_string() {
            return false;
        }
        n += 1;
    }
    n > 0
}

/// Reads the elements of an array, one for each type (`InvalidValue` if the counts differ).
fn items(j: &Json, ts: &[&Ty], types: &[TypeDecl], path: &str) -> JResult<Vec<Value>> {
    let Json::Array(items) = j else {
        return Err(err(DeclErrorKind::WrongType, path));
    };
    if items.len() != ts.len() {
        return Err(err(DeclErrorKind::InvalidValue, path));
    }
    items
        .iter()
        .zip(ts)
        .enumerate()
        .map(|(i, (v, t))| json_value(v, t, types, &join(path, &format!("[{i}]"))))
        .collect()
}

/// Reads named fields from an object. A missing field is `None` if it is an `Option`, otherwise `MissingField`.
fn fields<'a>(
    j: &Json,
    fields: impl Iterator<Item = (&'a Shared<str>, &'a Ty)>,
    types: &[TypeDecl],
    path: &str,
) -> JResult<Vec<(String, Value)>> {
    let Json::Object(_) = j else {
        return Err(err(DeclErrorKind::WrongType, path));
    };
    let mut out = Vec::new();
    for (fname, ft) in fields {
        let p = join(path, fname);
        let v = match (j.get(&**fname), ft) {
            (Some(fj), _) => json_value(fj, ft, types, &p)?,
            (None, Ty::Option(_)) => Value::Option(OptionValue(None)),
            (None, _) => return Err(err(DeclErrorKind::MissingField, &p)),
        };
        out.push((fname.to_string(), v));
    }
    Ok(out)
}

/// Reads JSON as a value of type `ty`. `types` are the declarations of registered types.
pub(super) fn json_value(j: &Json, ty: &Ty, types: &[TypeDecl], path: &str) -> JResult<Value> {
    let wrong = || err(DeclErrorKind::WrongType, path);
    let invalid = || err(DeclErrorKind::InvalidValue, path);
    Ok(match ty {
        // Declaration files cannot have values of function types
        Ty::Fn(..) | Ty::Label(..) | Ty::Param(_) | Ty::Dyn(_) | Ty::MutRef(_) => {
            return Err(wrong());
        }
        Ty::Unit => match j {
            Json::Null => Value::Unit,
            _ => return Err(wrong()),
        },
        Ty::Int => match j {
            // Decimal and exponent forms (`1.0`, `1e3`) and values outside the range of `i64` are not read as integers
            Json::Number(n) => Value::Int(n.as_i64().ok_or_else(invalid)?),
            _ => return Err(wrong()),
        },
        Ty::Float => match j {
            Json::Number(n) => {
                let x = n.as_f64().ok_or_else(invalid)?;
                Value::Float(crate::value::finite_float(x).ok_or_else(invalid)?)
            }
            _ => return Err(wrong()),
        },
        Ty::Fixed => match j {
            Json::String(t) => {
                Value::Fixed(crate::value::Fixed::parse_decimal(t).ok_or_else(invalid)?)
            }
            Json::Number(x) => Value::Fixed(
                crate::value::Fixed::parse_decimal(&x.to_string()).ok_or_else(invalid)?,
            ),
            _ => return Err(wrong()),
        },
        Ty::Bool => match j {
            Json::Bool(b) => Value::Bool(*b),
            _ => return Err(wrong()),
        },
        Ty::Str => match j {
            Json::String(t) => Value::Str(t.clone().into()),
            _ => return Err(wrong()),
        },
        Ty::Char => match j {
            Json::String(t) => {
                let mut cs = t.chars();
                match (cs.next(), cs.next()) {
                    (Some(c), None) => Value::Char(c),
                    _ => return Err(invalid()),
                }
            }
            _ => return Err(wrong()),
        },
        Ty::Identity => match j {
            Json::Object(_) => {
                let id = match j.get("id") {
                    Some(Json::String(t)) => t.clone(),
                    Some(_) => return Err(err(DeclErrorKind::WrongType, &join(path, "id"))),
                    None => return Err(err(DeclErrorKind::MissingField, &join(path, "id"))),
                };
                let name = match j.get("name") {
                    Some(Json::String(t)) => t.clone(),
                    Some(_) => return Err(err(DeclErrorKind::WrongType, &join(path, "name"))),
                    None => return Err(err(DeclErrorKind::MissingField, &join(path, "name"))),
                };
                Value::Identity(Shared::new(Identity { id, name }))
            }
            _ => return Err(wrong()),
        },
        Ty::List(t) => match j {
            Json::Array(items) => Value::List(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| json_value(v, t, types, &join(path, &format!("[{i}]"))))
                    .collect::<JResult<Vec<_>>>()?
                    .into(),
            ),
            _ => return Err(wrong()),
        },
        Ty::Map(kt, vt) if matches!(**kt, Ty::Str | Ty::Int) => match j {
            Json::Object(m) => {
                let mut entries = crate::value::MapData::new();
                for (k, v) in m {
                    let p = join(path, k);
                    let key = match **kt {
                        Ty::Int => Value::Int(
                            int_key(k).ok_or_else(|| err(DeclErrorKind::InvalidValue, &p))?,
                        ),
                        _ => Value::Str(k.as_str().into()),
                    };
                    let v = json_value(v, vt, types, &p)?;
                    if !entries.push_new(key, v) {
                        return Err(err(DeclErrorKind::InvalidValue, &p));
                    }
                }
                Value::Map(entries)
            }
            _ => return Err(wrong()),
        },
        Ty::Map(kt, vt) => match j {
            Json::Object(m) if m.is_empty() => Value::Map(crate::value::MapData::new()),
            Json::Array(items) => {
                let mut entries = crate::value::MapData::new();
                for (i, pair) in items.iter().enumerate() {
                    let p = join(path, &format!("[{i}]"));
                    let Json::Array(kv) = pair else {
                        return Err(err(DeclErrorKind::WrongType, &p));
                    };
                    let [k, v] = kv.as_slice() else {
                        return Err(err(DeclErrorKind::InvalidValue, &p));
                    };
                    let k = json_value(k, kt, types, &join(&p, "[0]"))?;
                    let v = json_value(v, vt, types, &join(&p, "[1]"))?;
                    if !entries.push_new(k, v) {
                        return Err(err(DeclErrorKind::InvalidValue, &p));
                    }
                }
                Value::Map(entries)
            }
            _ => return Err(wrong()),
        },
        Ty::Tuple(ts) => Value::tuple(items(j, &ts.iter().collect::<Vec<_>>(), types, path)?),
        Ty::Result(t, e) => match j {
            Json::Object(m) if m.len() == 1 => match (j.get("Ok"), j.get("Err")) {
                (Some(v), _) => Value::ok(json_value(v, t, types, &join(path, "Ok"))?),
                (_, Some(v)) => Value::err(json_value(v, e, types, &join(path, "Err"))?),
                _ => return Err(invalid()),
            },
            _ => return Err(wrong()),
        },
        Ty::Option(t) => match j {
            Json::Null => Value::Option(OptionValue(None)),
            _ => Value::some(json_value(j, t, types, path)?),
        },
        Ty::Struct(n, _) => {
            let Some(TypeKind::Struct { fields: fs }) =
                crate::value::find_type(types, &n[..]).map(|d| &d.kind)
            else {
                return Err(invalid());
            };
            if is_tuple_struct(fs.iter().map(|(f, _)| f.as_ref())) {
                let ts: Vec<&Ty> = fs.iter().map(|(_, t)| t).collect();
                let values = match ts.as_slice() {
                    [t] => vec![json_value(j, t, types, path)?],
                    _ => items(j, &ts, types, path)?,
                };
                let pairs: Vec<_> = fs.iter().map(|(f, _)| f.to_string()).zip(values).collect();
                return Ok(Value::Struct(Shared::new(StructValue::from_pairs(
                    &n[..],
                    pairs,
                ))));
            }
            let out = fields(j, fs.iter().map(|(f, t)| (f, t)), types, path)?;
            Value::Struct(Shared::new(StructValue::from_pairs(&n[..], out)))
        }
        Ty::Enum(n, _) => {
            let Some(TypeKind::Enum { variants }) =
                crate::value::find_type(types, &n[..]).map(|d| &d.kind)
            else {
                return Err(invalid());
            };
            let (vname, payload) = match j {
                Json::String(v) => (v, None),
                Json::Object(m) if m.len() == 1 => {
                    let (k, v) = m.iter().next().ok_or_else(wrong)?;
                    (k, Some(v))
                }
                _ => return Err(wrong()),
            };
            let Some(v) = variants.iter().find(|v| *v.name == *(*vname)) else {
                return Err(invalid());
            };
            let p = join(path, vname);
            let args = match (&v.fields, v.args.as_slice(), payload) {
                (_, [], None) => Vec::new(),
                (_, [], Some(_)) | (_, _, None) => return Err(wrong()),
                (Some(names), _, Some(pj)) => {
                    let out = fields(pj, names.iter().zip(&v.args), types, &p)?;
                    let names = names.iter().cloned().collect();
                    let args = out.into_iter().map(|(_, v)| v).collect();
                    return Ok(Value::Enum(Shared::new(
                        EnumValue::new(&n[..], vname.as_str(), args).with_names(Some(names)),
                    )));
                }
                (None, [t], Some(pj)) => vec![json_value(pj, t, types, &p)?],
                (None, ts, Some(pj)) => items(pj, &ts.iter().collect::<Vec<_>>(), types, &p)?,
            };
            Value::Enum(Shared::new(EnumValue::new(&n[..], vname.as_str(), args)))
        }
    })
}

/// A key of `map<int, V>`: an integer written as `-` and digits without extra leading zeros.
fn int_key(k: &str) -> Option<i64> {
    let digits = k.strip_prefix('-').unwrap_or(k);
    let canonical = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (digits == "0" || !digits.starts_with('0'))
        && k != "-0";
    canonical.then(|| k.parse().ok()).flatten()
}
