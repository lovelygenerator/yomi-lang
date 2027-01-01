//! `dyn` values with the table of their methods: walking a value by its type to them.

use alloc::vec::Vec;

use super::{
    DYN_TABLE_TYPE, MapData, OptionValue, Shared, Ty, TypeDecl, TypeKind, Value, find_type,
};

/// What `Value::map_dyn` calls on each value of a `dyn` type, with the trait's name.
type OnDyn<'f> = dyn FnMut(Value, &str) -> Value + 'f;

impl Value {
    /// Whether it is a `dyn` value with a table (the value and its methods).
    pub(crate) fn has_table(&self) -> bool {
        matches!(self, Value::Struct(st) if st.ty() == DYN_TABLE_TYPE)
    }

    /// This value of the type `ty`, with each `dyn` value in it as the value alone.
    #[cfg(feature = "compiler")]
    pub(crate) fn without_tables(self, ty: &Ty, types: &[TypeDecl]) -> Value {
        self.map_dyn(ty, types, &mut |v, _| match &v {
            Value::Struct(st) if v.has_table() => st.values()[0].clone(),
            _ => v,
        })
    }

    /// This value of the type `ty`, with each `dyn` value in it changed by `f`.
    pub(crate) fn map_dyn(self, ty: &Ty, types: &[TypeDecl], f: &mut OnDyn<'_>) -> Value {
        let kind = |n: &str, args: &[Ty]| find_type(types, n).map(|d| d.kind_with(args));
        match (self, ty) {
            (v, Ty::Dyn(t)) => f(v, t),
            (Value::List(xs), Ty::List(t)) => {
                let items = xs.as_slice().iter().cloned();
                let items: Vec<Value> = items.map(|x| x.map_dyn(t, types, f)).collect();
                Value::List(items.into())
            }
            (Value::Map(m), Ty::Map(_, t)) => {
                let entries = m.entries();
                Value::Map(MapData::from_pairs(
                    entries
                        .map(|(k, x)| (k.clone(), x.clone().map_dyn(t, types, f)))
                        .collect(),
                ))
            }
            (Value::Option(OptionValue(Some(x))), Ty::Option(t)) => {
                Value::some(Shared::unwrap_or_clone(x).map_dyn(t, types, f))
            }
            (Value::Result(r), Ty::Result(a, b)) => Value::result(match r.get() {
                Ok(x) => Ok(x.clone().map_dyn(a, types, f)),
                Err(x) => Err(x.clone().map_dyn(b, types, f)),
            }),
            (Value::Tuple(st), Ty::Tuple(ts)) => {
                let fields = map_all(ts.iter(), types, f);
                Value::Tuple(match Shared::unwrap_or_clone(st).try_map(fields) {
                    Ok(st) => Shared::new(st),
                    Err(e) => match e {},
                })
            }
            (Value::Struct(st), Ty::Struct(n, args)) => match kind(n, args).as_deref() {
                Some(TypeKind::Struct { fields }) => {
                    let fields = map_all(fields.iter().map(|(_, t)| t), types, f);
                    Value::Struct(match Shared::unwrap_or_clone(st).try_map(fields) {
                        Ok(st) => Shared::new(st),
                        Err(e) => match e {},
                    })
                }
                _ => Value::Struct(st),
            },
            (Value::Enum(e), Ty::Enum(n, args)) => match kind(n, args).as_deref() {
                Some(TypeKind::Enum { variants }) => {
                    let of = variants.iter().find(|x| *x.name == *e.variant());
                    let tys = of.map_or(&[][..], |x| &x.args[..]);
                    let args = map_all(tys.iter(), types, f);
                    Value::Enum(match Shared::unwrap_or_clone(e).try_map(args) {
                        Ok(e) => Shared::new(e),
                        Err(e) => match e {},
                    })
                }
                _ => Value::Enum(e),
            },
            (v, _) => v,
        }
    }
}

/// [`Value::map_dyn`] for the fields of a value in order, whose types are `tys`.
fn map_all<'t>(
    mut tys: impl Iterator<Item = &'t Ty>,
    types: &[TypeDecl],
    f: &mut OnDyn<'_>,
) -> impl FnMut(Value) -> Result<Value, core::convert::Infallible> {
    move |x| {
        Ok(match tys.next() {
            Some(t) => x.map_dyn(t, types, f),
            None => x,
        })
    }
}
