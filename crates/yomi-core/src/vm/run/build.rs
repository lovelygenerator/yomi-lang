//! VM: building and reading values.

use crate::value::{EnumValue, StructValue};
use crate::vm::*;

/// The shape of the `struct` type `ty`. Loading checked that the `order`s of the instructions name its fields.
fn struct_shape(program: &Program, ty: u32) -> Result<Shared<crate::value::StructShape>, Corrupt> {
    program
        .value_names
        .get(ty as usize)
        .and_then(|n| n.shape.clone())
        .ok_or(Corrupt)
}

/// Makes a `struct` value, taking the values from `given` (in the order written; `order` is which declared field each is).
pub(in crate::vm) fn make_struct(
    program: &Program,
    ty: u32,
    order: &[u32],
    given: &mut [Value],
) -> Result<Value, Corrupt> {
    let shape = struct_shape(program, ty)?;
    let n = shape.fields().len();
    let take = |v: &mut Value| core::mem::replace(v, Value::Unit);
    let values = if given.len() == n
        && order.len() == n
        && order.iter().enumerate().all(|(i, &di)| i == di as usize)
    {
        given.iter_mut().map(take).collect()
    } else {
        let mut values = vec![Value::Unit; n];
        for (v, &di) in given.iter_mut().zip(order) {
            values[di as usize] = take(v);
        }
        values
    };
    Ok(Value::Struct(Shared::new(StructValue::new_typed(
        shape, values,
    ))))
}

/// Makes a `struct` value from the values in the order written (`order` is which declared field each is).
pub(in crate::vm) fn make_struct_from(
    program: &Program,
    ty: u32,
    order: &[u32],
    given: impl Iterator<Item = Value>,
) -> Result<Value, Corrupt> {
    let shape = struct_shape(program, ty)?;
    let n = shape.fields().len();
    // Loading checked that `order` has as many fields as `given` has values
    let values = if order.len() == n && order.iter().enumerate().all(|(i, &di)| i == di as usize) {
        given.collect()
    } else {
        let mut values = vec![Value::Unit; n];
        for (v, &di) in given.zip(order) {
            values[di as usize] = v;
        }
        values
    };
    Ok(Value::Struct(Shared::new(StructValue::new_typed(
        shape, values,
    ))))
}

/// Makes an `enum` value.
pub(in crate::vm) fn make_enum(
    program: &Program,
    ty: u32,
    variant: u32,
    args: Vec<Value>,
) -> Result<Value, Corrupt> {
    let names = program.value_names.get(ty as usize).ok_or(Corrupt)?;
    let (Some(name), Some(fields)) = (
        names.variants.get(variant as usize),
        names.variant_fields.get(variant as usize),
    ) else {
        return Err(Corrupt);
    };
    Ok(Value::Enum(Shared::new(
        EnumValue::new_typed(names.ty.clone(), name.clone(), args).with_names(fields.clone()),
    )))
}

/// Makes a `map` from values lined up as key, value. If a key repeats, the later value updates it (the position stays the
/// first one).
pub(in crate::vm) fn make_map(flat: Vec<Value>) -> Value {
    let mut pairs: Vec<(Value, Value)> = Vec::with_capacity(flat.len() / 2);
    let mut it = flat.into_iter();
    while let (Some(k), Some(v)) = (it.next(), it.next()) {
        pairs.push((k, v));
    }
    Value::Map(MapData::from_pairs(pairs))
}

/// Reads by index (`int` for `list`, the key for `map`). Out of range or a missing key is a runtime error.
pub(in crate::vm) fn index(base: &Value, k: &Value) -> Result<Value, VmErrorKind> {
    keyed_item(base, k).cloned()
}

/// [`index`] without copying the element.
pub(in crate::vm) fn keyed_item<'v>(base: &'v Value, k: &Value) -> Result<&'v Value, VmErrorKind> {
    match base {
        Value::List(items) => {
            let Value::Int(k) = k else {
                return Err(VmErrorKind::CorruptProgram);
            };
            let len = items.len();
            usize::try_from(*k)
                .ok()
                .and_then(|i| items.at(i))
                .ok_or_else(|| VmErrorKind::IndexOutOfRange {
                    index: *k,
                    len: len as i64,
                })
        }
        Value::Map(entries) => entries
            .get(k)
            .ok_or_else(|| VmErrorKind::KeyNotFound { key: k.to_text() }),
        _ => Err(VmErrorKind::CorruptProgram),
    }
}
