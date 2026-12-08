//! VM: building and reading values.

use crate::value::{EnumValue, StructValue};
use crate::vm::*;

/// Makes a `struct` value, taking the values from `given` (in the order written; `order` is which declared field each is).
pub(in crate::vm) fn make_struct(
    program: &Program,
    ty: u32,
    order: &[u32],
    given: &mut [Value],
) -> Value {
    let shape = program.value_names[ty as usize]
        .shape
        .clone()
        .expect("struct の宣言のはず");
    let n = shape.fields().len();
    let take = |v: &mut Value| std::mem::replace(v, Value::Unit);
    let values = if order.len() == n && order.iter().enumerate().all(|(i, &di)| i == di as usize) {
        given.iter_mut().map(take).collect()
    } else {
        let mut values = vec![Value::Unit; n];
        for (v, &di) in given.iter_mut().zip(order) {
            values[di as usize] = take(v);
        }
        values
    };
    Value::Struct(Arc::new(StructValue::new_typed(shape, values)))
}

/// Makes a `struct` value from the values in the order written (`order` is which declared field each is).
pub(in crate::vm) fn make_struct_from(
    program: &Program,
    ty: u32,
    order: &[u32],
    given: impl Iterator<Item = Value>,
) -> Value {
    let shape = program.value_names[ty as usize]
        .shape
        .clone()
        .expect("struct の宣言のはず");
    let n = shape.fields().len();
    let values = if order.len() == n && order.iter().enumerate().all(|(i, &di)| i == di as usize) {
        given.collect()
    } else {
        let mut values = vec![Value::Unit; n];
        for (v, &di) in given.zip(order) {
            values[di as usize] = v;
        }
        values
    };
    Value::Struct(Arc::new(StructValue::new_typed(shape, values)))
}

/// Makes an `enum` value.
pub(in crate::vm) fn make_enum(
    program: &Program,
    ty: u32,
    variant: u32,
    args: Vec<Value>,
) -> Value {
    let names = &program.value_names[ty as usize];
    Value::Enum(Arc::new(EnumValue::new_typed(
        names.ty.clone(),
        names.variants[variant as usize].clone(),
        args,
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
    match base {
        Value::List(items) => {
            let Value::Int(k) = k else {
                unreachable!("添字は整数のはず")
            };
            let len = items.len();
            usize::try_from(*k)
                .ok()
                .and_then(|i| items.get(i).cloned())
                .ok_or_else(|| VmErrorKind::IndexOutOfRange {
                    index: *k,
                    len: len as i64,
                })
        }
        Value::Map(entries) => entries
            .get(k)
            .cloned()
            .ok_or_else(|| VmErrorKind::KeyNotFound { key: k.to_text() }),
        other => unreachable!("list か map のはず: {other:?}"),
    }
}
