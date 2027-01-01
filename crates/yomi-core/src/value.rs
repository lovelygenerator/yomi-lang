//! Values and types.

use crate::prelude::*;

pub(crate) mod evolution;
mod ty;
pub use ty::*;

mod composite;
mod dyns;
mod fiber;
pub use fiber::{ChannelId, FiberId};
pub(crate) mod fixed;
mod iter;
mod list;
mod map;
pub(crate) mod numeric;
pub(crate) mod saved;
pub(crate) mod schema;
mod str;
pub(crate) mod strops;

pub use composite::{EnumValue, StructShape, StructValue};
pub(crate) use composite::{NameCache, ValueNames};
pub use fixed::{Fixed, checked_lerp_int};
pub(crate) use iter::IterNode;
pub use iter::IterValue;
pub use list::{ListData, ListIter};
pub use map::{MapData, MapEntries};
pub use str::StrValue;
mod type_arg;
pub use type_arg::TypeArg;
mod shared;
pub use crate::base::shared::Shared;
pub use shared::{OptionValue, ResultValue};

use alloc::sync::Arc;
use serde::{Deserialize, Serialize};

/// The built-in type `Identity` (the identity of quote lines; `案内人` and `"案内人"` in `identity 案内人 = "案内人"`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Identity {
    /// The declared name (`案内人`).
    pub(crate) id: String,
    /// The display name given in the declaration (`"案内人"`).
    pub(crate) name: String,
}

impl Identity {
    /// The identity declared as `id` with the display name `name` (`identity 案内人 = "案内人"`).
    pub fn new(id: impl Into<String>, name: impl Into<String>) -> Identity {
        Identity {
            id: id.into(),
            name: name.into(),
        }
    }

    /// The declared name (`案内人`).
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The display name given in the declaration (`"案内人"`).
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// A value.
///
/// `==` compares contents. `map`s are equal if they have the same values for the same keys, regardless of insertion order
/// (other types are equal only if order and names match too).
#[non_exhaustive]
#[derive(Clone, Serialize, Deserialize)]
pub enum Value {
    /// No return value.
    Unit,
    /// An integer.
    Int(i64),
    /// A floating point number. Finite, and never `-0.0` (normalized to `0.0`).
    Float(f64),
    /// A fixed-point number.
    Fixed(Fixed),
    /// A boolean.
    Bool(bool),
    /// A Unicode scalar value (`char`).
    Char(char),
    /// A string. The contents are shared (cloning only copies the `Arc`; strings are never modified).
    Str(StrValue),
    /// An `Identity` (shared; the contents live behind an `Arc` to keep `Value` small).
    Identity(Shared<Identity>),
    /// `list<T>`. The elements are a [`ListData`] (cloning shares them; an update copies the contents if shared).
    List(ListData),
    /// `map<K, V>`. Holds pairs of keys and values in insertion order (keys do not repeat).
    Map(MapData),
    /// `Option<T>` (`None` is `None`). The contents are shared (cloning only copies the `Arc`); to modify them, use
    /// `Arc::make_mut`, which copies first if shared.
    Option(OptionValue),
    /// `Result<T, E>` (`Ok` or `Err`). The contents are shared like those of [`Value::Option`] (behind an `Arc` to keep
    /// `Value` small).
    Result(ResultValue),
    /// A `struct` value (shared; the contents live behind an `Arc` to keep `Value` small). To modify it, use
    /// `Arc::make_mut`, which copies first if shared, and [`StructValue::set`].
    Struct(Shared<StructValue>),
    /// An `enum` value (shared; the contents live behind an `Arc` to keep `Value` small).
    Enum(Shared<EnumValue>),
    /// A tuple value. Its contents are a [`StructValue`] whose shape is [`StructShape::tuple`] (fields `0`, `1`, ...), so
    /// reading and changing elements works as for `struct` fields.
    Tuple(Shared<StructValue>),
    /// A function value (a reference to a `fn`, or a closure made by a lambda). Saves keep it by name (with
    /// the captured values), so it cannot be serialized by itself.
    #[serde(skip)]
    Fn(Shared<FnValue>),
    /// An iterator value (`Iter<T>`). It does not go into saves, so it cannot be serialized.
    #[serde(skip)]
    Iter(Shared<IterValue>),
    /// A fiber handle (`Fiber<T>`): the number of the fiber that `spawn` started. Saves keep it in their own form, so it
    /// cannot be serialized by itself.
    #[serde(skip)]
    Fiber(FiberId),
    /// The sending handle of a channel (`Sender<T>`). Like [`Value::Fiber`], it cannot be serialized by itself.
    #[serde(skip)]
    Sender(ChannelId),
    /// The receiving handle of a channel (`Receiver<T>`). Like [`Value::Fiber`], it cannot be serialized by itself.
    #[serde(skip)]
    Receiver(ChannelId),
    /// A label value (`label(int) -> str`): a declared label, to `call` or `spawn` later. Like a function value, saves keep
    /// it by name, so it cannot be serialized by itself.
    #[serde(skip)]
    Label(LabelId),
}

/// The label a label value refers to (meaningful only within the same program).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LabelId(pub(crate) u32);

/// The contents of a function value.
#[derive(Debug, Clone, PartialEq)]
pub struct FnValue {
    /// The function to call (a sequential number within the program; meaningful only within the same program).
    pub(crate) f: u32,
    /// The values captured when it was made (by value).
    pub(crate) captures: Box<[Value]>,
}

/// `struct`s and `enum`s are shown with their fields, without showing the inner `Arc` (`Struct { ty, fields }`).
impl core::fmt::Debug for Value {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Value::Unit => f.write_str("Unit"),
            Value::Int(n) => f.debug_tuple("Int").field(n).finish(),
            Value::Float(x) => f.debug_tuple("Float").field(x).finish(),
            Value::Fixed(x) => f.debug_tuple("Fixed").field(&x.to_string()).finish(),
            Value::Bool(b) => f.debug_tuple("Bool").field(b).finish(),
            Value::Char(c) => f.debug_tuple("Char").field(c).finish(),
            Value::Str(s) => f.debug_tuple("Str").field(s).finish(),
            Value::Identity(i) => f.debug_tuple("Identity").field(i).finish(),
            Value::List(items) => f.debug_tuple("List").field(items).finish(),
            Value::Map(entries) => f.debug_tuple("Map").field(entries).finish(),
            Value::Option(v) => f.debug_tuple("Option").field(v).finish(),
            Value::Result(r) => f.debug_tuple("Result").field(r).finish(),
            Value::Tuple(st) => f.debug_tuple("Tuple").field(&st.values()).finish(),
            Value::Struct(st) => f
                .debug_struct("Struct")
                .field("ty", &st.ty())
                .field("fields", &st.fields().collect::<Vec<_>>())
                .finish(),
            Value::Enum(e) => f
                .debug_struct("Enum")
                .field("ty", &e.ty())
                .field("variant", &e.variant())
                .field("args", &e.args())
                .finish(),
            Value::Fn(fv) => f.debug_tuple("Fn").field(&fv.f).finish(),
            Value::Iter(_) => f.write_str("Iter"),
            Value::Fiber(id) => f.debug_tuple("Fiber").field(&id.0).finish(),
            Value::Sender(id) => f.debug_tuple("Sender").field(&id.0).finish(),
            Value::Receiver(id) => f.debug_tuple("Receiver").field(&id.0).finish(),
            Value::Label(id) => f.debug_tuple("Label").field(&id.0).finish(),
        }
    }
}

/// The notation of `${}` in scripts, the same as [`Value::to_text`].
impl core::fmt::Display for Value {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.pad(&self.to_text())
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Unit, Value::Unit) => true,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Fixed(a), Value::Fixed(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Char(a), Value::Char(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Identity(a), Value::Identity(b)) => a == b,
            (Value::List(a), Value::List(b)) => a == b,
            (Value::Map(a), Value::Map(b)) => a == b,
            (Value::Option(a), Value::Option(b)) => a == b,
            (Value::Result(a), Value::Result(b)) => a == b,
            (Value::Struct(a), Value::Struct(b)) | (Value::Tuple(a), Value::Tuple(b)) => a == b,
            (Value::Enum(a), Value::Enum(b)) => a == b,
            // Function values cannot be compared with `==` (rejected by type checking). Only checks whether they are the same value
            (Value::Fn(a), Value::Fn(b)) => Shared::ptr_eq(a, b),
            (Value::Iter(a), Value::Iter(b)) => Shared::ptr_eq(a, b),
            (Value::Fiber(a), Value::Fiber(b)) => a == b,
            (Value::Label(a), Value::Label(b)) => a == b,
            (Value::Sender(a), Value::Sender(b)) | (Value::Receiver(a), Value::Receiver(b)) => {
                a == b
            }
            _ => false,
        }
    }
}

impl Value {
    /// `None`.
    pub fn none() -> Value {
        Value::Option(OptionValue::NONE)
    }

    /// The `int`, or `None` for another kind of value.
    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }

    /// The `float`, or `None` for another kind of value.
    pub fn as_float(&self) -> Option<f64> {
        match self {
            Value::Float(x) => Some(*x),
            _ => None,
        }
    }

    /// The `fixed`, or `None` for another kind of value.
    pub fn as_fixed(&self) -> Option<Fixed> {
        match self {
            Value::Fixed(x) => Some(*x),
            _ => None,
        }
    }

    /// The `bool`, or `None` for another kind of value.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// The `char`, or `None` for another kind of value.
    pub fn as_char(&self) -> Option<char> {
        match self {
            Value::Char(c) => Some(*c),
            _ => None,
        }
    }

    /// The text of a `str`, or `None` for another kind of value.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// The `Identity`, or `None` for another kind of value.
    pub fn as_identity(&self) -> Option<&Identity> {
        match self {
            Value::Identity(i) => Some(i),
            _ => None,
        }
    }

    /// The items of a `list`, or `None` for another kind of value.
    pub fn as_list(&self) -> Option<&ListData> {
        match self {
            Value::List(items) => Some(items),
            _ => None,
        }
    }

    /// The entries of a `map`, or `None` for another kind of value.
    pub fn as_map(&self) -> Option<&MapData> {
        match self {
            Value::Map(m) => Some(m),
            _ => None,
        }
    }

    /// The contents of an `Option`, or `None` for another kind of value.
    pub fn as_option(&self) -> Option<&OptionValue> {
        match self {
            Value::Option(o) => Some(o),
            _ => None,
        }
    }

    /// The contents of a `Result`, or `None` for another kind of value.
    pub fn as_result(&self) -> Option<&ResultValue> {
        match self {
            Value::Result(r) => Some(r),
            _ => None,
        }
    }

    /// The contents of a `struct`, or `None` for another kind of value.
    pub fn as_struct(&self) -> Option<&StructValue> {
        match self {
            Value::Struct(s) => Some(s),
            _ => None,
        }
    }

    /// The contents of a tuple, or `None` for another kind of value.
    pub fn as_tuple(&self) -> Option<&StructValue> {
        match self {
            Value::Tuple(t) => Some(t),
            _ => None,
        }
    }

    /// The contents of an `enum`, or `None` for another kind of value.
    pub fn as_enum(&self) -> Option<&EnumValue> {
        match self {
            Value::Enum(e) => Some(e),
            _ => None,
        }
    }

    /// `Some(value)`.
    pub fn some(value: Value) -> Value {
        Value::Option(OptionValue(Some(Shared::new(value))))
    }

    /// `Some(value)` or `None`.
    pub fn option(value: Option<Value>) -> Value {
        Value::Option(OptionValue(value.map(Shared::new)))
    }

    /// `Ok(value)`.
    pub fn ok(value: Value) -> Value {
        Value::result(Ok(value))
    }

    /// `Err(value)`.
    pub fn err(value: Value) -> Value {
        Value::result(Err(value))
    }

    /// `Ok` or `Err` of `result`.
    pub fn result(result: Result<Value, Value>) -> Value {
        Value::Result(ResultValue(Shared::new(result)))
    }

    /// A tuple of `values` (0 to 12 of them). No values make `()` ([`Value::Unit`]).
    ///
    /// # Panics
    ///
    /// If there are more than `MAX_TUPLE` values.
    pub fn tuple(values: Vec<Value>) -> Value {
        if values.is_empty() {
            return Value::Unit;
        }
        assert!(
            (MIN_TUPLE..=MAX_TUPLE).contains(&values.len()),
            "a tuple has 0 to 12 elements"
        );
        Value::Tuple(Shared::new(StructValue::new(
            StructShape::tuple(values.len()),
            values,
        )))
    }
}

/// Turns the result of a floating point operation into a script value. `None` for `NaN` or `±∞`. `-0.0` becomes `0.0`.
pub(crate) fn finite_float(x: f64) -> Option<f64> {
    if !x.is_finite() {
        None
    } else if x == 0.0 {
        Some(0.0)
    } else {
        Some(x)
    }
}

/// The string form of a floating point number (the shortest round trip of Rust's `{}`; integer values in the form `1.0`).
pub(crate) fn float_text(x: f64) -> String {
    let mut s = x.to_string();
    if !s.contains('.') {
        s.push_str(".0");
    }
    s
}

/// Why a value made outside the VM does not follow the rules of script values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unfit {
    /// It holds `NaN` or `±∞`.
    NonFinite,
    /// Its strings are larger than the budget.
    TooLarge,
}

impl Value {
    /// Makes floating point numbers finite with `-0.0` normalized to `0.0` (also inside nesting). `None` if it contains `NaN`
    /// or `±∞`.
    pub(crate) fn normalized(self) -> Option<Value> {
        let mut room = usize::MAX;
        self.normalized_within(&mut room).ok()
    }

    /// [`Value::normalized`], also taking the bytes of each string (inside nesting too) from `budget`.
    pub(crate) fn normalized_within(self, budget: &mut usize) -> Result<Value, Unfit> {
        // Nearly every value is normal already, and taking a nested one apart to build it again is slow
        let mut left = *budget;
        if self.is_normal(&mut left)? {
            *budget = left;
            return Ok(self);
        }
        let mut each = |v: Value| v.normalized_within(budget);
        Ok(match self {
            Value::Float(x) => Value::Float(finite_float(x).ok_or(Unfit::NonFinite)?),
            Value::Str(s) => {
                *budget = budget.checked_sub(s.len()).ok_or(Unfit::TooLarge)?;
                Value::Str(s)
            }
            Value::List(items) => Value::List(
                items
                    .into_vec()
                    .into_iter()
                    .map(each)
                    .collect::<Result<Vec<_>, _>>()?
                    .into(),
            ),
            Value::Map(entries) => Value::Map(MapData::from_pairs(
                entries
                    .into_entries()
                    .into_iter()
                    .map(|(k, v)| Ok((each(k)?, each(v)?)))
                    .collect::<Result<Vec<_>, _>>()?,
            )),
            Value::Option(OptionValue(Some(v))) => Value::some(each(Shared::unwrap_or_clone(v))?),
            Value::Result(r) => Value::result(match r.into_result() {
                Ok(v) => Ok(each(v)?),
                Err(v) => Err(each(v)?),
            }),
            Value::Struct(st) => {
                Value::Struct(Shared::new(Shared::unwrap_or_clone(st).try_map(each)?))
            }
            Value::Tuple(st) => {
                Value::Tuple(Shared::new(Shared::unwrap_or_clone(st).try_map(each)?))
            }
            Value::Enum(e) => Value::Enum(Shared::new(Shared::unwrap_or_clone(e).try_map(each)?)),
            other => other,
        })
    }

    /// Whether [`Value::normalized_within`] would leave the value as it is, taking the bytes of each string from `budget`.
    /// Stops at the first `-0.0`.
    fn is_normal(&self, budget: &mut usize) -> Result<bool, Unfit> {
        let mut all = |values: &[Value]| {
            for v in values {
                if !v.is_normal(budget)? {
                    return Ok(false);
                }
            }
            Ok(true)
        };
        match self {
            Value::Float(x) => {
                let normal = finite_float(*x).ok_or(Unfit::NonFinite)?;
                Ok(normal.to_bits() == x.to_bits())
            }
            Value::Str(s) => {
                *budget = budget.checked_sub(s.len()).ok_or(Unfit::TooLarge)?;
                Ok(true)
            }
            Value::List(items) => all(items.as_slice()),
            Value::Map(entries) => {
                for (k, v) in entries.entries() {
                    if !k.is_normal(budget)? || !v.is_normal(budget)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Value::Option(o) => o.get().map_or(Ok(true), |v| v.is_normal(budget)),
            Value::Result(r) => match r.get() {
                Ok(v) | Err(v) => v.is_normal(budget),
            },
            Value::Struct(st) | Value::Tuple(st) => all(st.values()),
            Value::Enum(e) => all(e.args()),
            _ => Ok(true),
        }
    }

    /// The type of the value (as far as can be known). The element type of an empty `list` and the content type of `None`
    /// cannot be decided, so they are returned as `()`, and the type arguments of `struct`s and `enum`s are left empty.
    /// Use [`Value::matches`] to check types.
    pub fn ty(&self) -> Ty {
        match self {
            Value::Unit => Ty::Unit,
            Value::Int(_) => Ty::Int,
            Value::Float(_) => Ty::Float,
            Value::Fixed(_) => Ty::Fixed,
            Value::Bool(_) => Ty::Bool,
            Value::Char(_) => Ty::Char,
            Value::Str(_) => Ty::Str,
            Value::Identity(_) => Ty::Identity,
            Value::List(items) => Ty::list(items.as_slice().first().map_or(Ty::Unit, Value::ty)),
            Value::Map(entries) => Ty::map(
                entries.entries().next().map_or(Ty::Unit, |(k, _)| k.ty()),
                entries.entries().next().map_or(Ty::Unit, |(_, v)| v.ty()),
            ),
            Value::Option(inner) => Ty::option(inner.get().map_or(Ty::Unit, Value::ty)),
            Value::Result(r) => match r.get() {
                Ok(v) => Ty::result(v.ty(), Ty::Unit),
                Err(v) => Ty::result(Ty::Unit, v.ty()),
            },
            // The type arguments are not known from the value
            Value::Struct(st) => Ty::Struct(st.ty().into(), Shared::default()),
            Value::Tuple(st) => Ty::Tuple(st.values().iter().map(Value::ty).collect()),
            Value::Enum(e) => Ty::Enum(e.ty().into(), Shared::default()),
            // Function values do not carry parameter and return types
            Value::Fn(_) => Ty::Fn(Shared::default(), Shared::new(Ty::Unit)),
            Value::Label(_) => Ty::Label(Shared::default(), Shared::new(Ty::Unit)),
            Value::Iter(_) => Ty::Struct(ITER_TYPE.into(), Shared::default()),
            Value::Fiber(_) => Ty::Struct(FIBER_TYPE.into(), Shared::default()),
            Value::Sender(_) => Ty::Struct(SENDER_TYPE.into(), Shared::default()),
            Value::Receiver(_) => Ty::Struct(RECEIVER_TYPE.into(), Shared::default()),
        }
    }

    /// Whether the value matches type `ty` (`list` and `Option` are checked down to their contents). For `struct`s and
    /// `enum`s, only the type name is checked (to check fields too, use [`Value::matches_in`]).
    pub fn matches(&self, ty: &Ty) -> bool {
        self.matches_in(ty, &[])
    }

    /// Whether the value matches type `ty`. For `struct`s and `enum`s declared in `types`, names and types of fields and
    /// arguments are checked too (without a declaration, only the type name).
    pub fn matches_in(&self, ty: &Ty, types: &[TypeDecl]) -> bool {
        match (self, ty) {
            (Value::Unit, Ty::Unit)
            | (Value::Int(_), Ty::Int)
            | (Value::Float(_), Ty::Float)
            | (Value::Fixed(_), Ty::Fixed)
            | (Value::Bool(_), Ty::Bool)
            | (Value::Char(_), Ty::Char)
            | (Value::Str(_), Ty::Str)
            | (Value::Identity(_), Ty::Identity) => true,
            (Value::List(items), Ty::List(t)) => {
                items.as_slice().iter().all(|v| v.matches_in(t, types))
            }
            (Value::Map(entries), Ty::Map(kt, vt)) => entries
                .iter()
                .all(|(k, v)| k.matches_in(kt, types) && v.matches_in(vt, types)),
            (Value::Option(OptionValue(None)), Ty::Option(_))
            | (Value::Fn(_), Ty::Fn(..))
            | (Value::Label(_), Ty::Label(..)) => true,
            (Value::Iter(_), Ty::Struct(n, _)) if &n[..] == ITER_TYPE => true,
            (Value::Fiber(_), Ty::Struct(n, _)) if &n[..] == FIBER_TYPE => true,
            (Value::Sender(_), Ty::Struct(n, _)) if &n[..] == SENDER_TYPE => true,
            (Value::Receiver(_), Ty::Struct(n, _)) if &n[..] == RECEIVER_TYPE => true,
            // Which kinds implement the trait is known to the program (`Program::fits`)
            (
                Value::Int(_)
                | Value::Float(_)
                | Value::Fixed(_)
                | Value::Bool(_)
                | Value::Char(_)
                | Value::Str(_)
                | Value::Identity(_)
                | Value::Struct(_)
                | Value::Enum(_)
                | Value::List(_)
                | Value::Map(_)
                | Value::Option(_)
                | Value::Result(_),
                Ty::Dyn(_),
            ) => true,
            (Value::Option(OptionValue(Some(v))), Ty::Option(t)) => v.matches_in(t, types),
            (Value::Result(r), Ty::Result(t, e)) => match r.get() {
                Ok(v) => v.matches_in(t, types),
                Err(v) => v.matches_in(e, types),
            },
            (Value::Tuple(st), Ty::Tuple(ts)) => {
                ts.len() == st.values().len()
                    && st
                        .values()
                        .iter()
                        .zip(ts.iter())
                        .all(|(v, t)| v.matches_in(t, types))
            }
            (Value::Struct(st), Ty::Struct(tn, targs)) => {
                st.ty() == &tn[..]
                    && match find_type(types, tn).map(|d| d.kind_with(targs)).as_deref() {
                        Some(TypeKind::Struct { fields: decl }) => {
                            decl.len() == st.values().len()
                                && decl.iter().zip(st.fields()).all(|((dn, dt), (fnm, fv))| {
                                    &**dn == fnm && fv.matches_in(dt, types)
                                })
                        }
                        Some(_) => false,
                        None => true,
                    }
            }
            (Value::Enum(e), Ty::Enum(tn, targs)) => {
                let (variant, args) = (e.variant(), e.args());
                e.ty() == &tn[..]
                    && match find_type(types, tn).map(|d| d.kind_with(targs)).as_deref() {
                        Some(TypeKind::Enum { variants }) => variants
                            .iter()
                            .find(|v| *v.name == *variant)
                            .is_some_and(|v| {
                                v.args.len() == args.len()
                                    && e.field_names().is_none_or(|ns| {
                                        v.fields.as_ref().is_some_and(|fs| {
                                            fs.iter().zip(ns).all(|(f, n)| **f == **n)
                                        })
                                    })
                                    && v.args
                                        .iter()
                                        .zip(args.iter())
                                        .all(|(t, a)| a.matches_in(t, types))
                            }),
                        Some(_) => false,
                        None => true,
                    }
            }
            _ => false,
        }
    }

    /// The nesting depth of the value (scalars are 1).
    pub fn depth(&self) -> u32 {
        match self {
            Value::List(items) => 1 + items.as_slice().iter().map(Value::depth).max().unwrap_or(0),
            Value::Map(entries) => {
                1 + entries
                    .iter()
                    .map(|(k, v)| k.depth().max(v.depth()))
                    .max()
                    .unwrap_or(0)
            }
            Value::Option(OptionValue(Some(v))) => 1 + v.depth(),
            Value::Result(r) => 1 + r.get().unwrap_or_else(|e| e).depth(),
            Value::Struct(st) | Value::Tuple(st) => {
                1 + st.values().iter().map(Value::depth).max().unwrap_or(0)
            }
            Value::Enum(e) => 1 + e.args().iter().map(Value::depth).max().unwrap_or(0),
            _ => 1,
        }
    }

    /// Whether the nesting depth is at most `limit` ([`MAX_VALUE_DEPTH`]). It looks no deeper than `limit`, so it does not
    /// exhaust the stack even for a value built deeper by the host.
    pub fn depth_within(&self, limit: u32) -> bool {
        let Some(inner) = limit.checked_sub(1) else {
            return false;
        };
        match self {
            Value::List(items) => items.as_slice().iter().all(|v| v.depth_within(inner)),
            Value::Map(m) => m
                .entries()
                .all(|(k, v)| k.depth_within(inner) && v.depth_within(inner)),
            Value::Option(OptionValue(Some(v))) => v.depth_within(inner),
            Value::Result(r) => r.get().unwrap_or_else(|e| e).depth_within(inner),
            Value::Struct(s) | Value::Tuple(s) => s.values().iter().all(|v| v.depth_within(inner)),
            Value::Enum(e) => e.args().iter().all(|v| v.depth_within(inner)),
            Value::Fn(f) => f.captures.iter().all(|v| v.depth_within(inner)),
            Value::Iter(it) => it.0.0.depth_within(inner),
            _ => true,
        }
    }

    /// An approximate size of the value (bytes). Used to check `VmConfig::max_value_bytes`. Scalars are 8, strings are length
    /// + 24, and `list`, `struct`, `enum` and `Option` are 24 + the sum of their contents.
    #[inline]
    pub fn approx_bytes(&self) -> usize {
        match self {
            Value::Unit
            | Value::Int(_)
            | Value::Float(_)
            | Value::Fixed(_)
            | Value::Bool(_)
            | Value::Char(_) => 8,
            _ => self.approx_bytes_composite(),
        }
    }

    /// The non-number part of `approx_bytes` (not inlined into callers, to keep the number case fast).
    #[inline(never)]
    fn approx_bytes_composite(&self) -> usize {
        match self {
            Value::Unit
            | Value::Int(_)
            | Value::Float(_)
            | Value::Fixed(_)
            | Value::Bool(_)
            | Value::Char(_) => 8,
            Value::Str(s) => 24 + s.len(),
            Value::Identity(i) => 48 + i.id.len() + i.name.len(),
            // The size of the contents is held by `ListData` and `MapData` (not recounted on every read)
            Value::List(items) => 24 + items.content_bytes(),
            Value::Map(entries) => 24 + entries.content_bytes(),
            Value::Option(OptionValue(None)) => 8,
            Value::Option(OptionValue(Some(v))) => 8 + v.approx_bytes(),
            Value::Result(r) => 8 + r.get().unwrap_or_else(|e| e).approx_bytes(),
            // The size of the contents is held by `StructValue` and `EnumValue` too
            Value::Struct(st) | Value::Tuple(st) => 24 + st.content_bytes(),
            Value::Enum(e) => 24 + e.content_bytes(),
            Value::Fn(fv) => 24 + fv.captures.iter().map(Value::approx_bytes).sum::<usize>(),
            Value::Iter(it) => 24 + it.0.0.approx_bytes(),
            Value::Fiber(_) | Value::Sender(_) | Value::Receiver(_) | Value::Label(_) => 8,
        }
    }

    /// The value as a string (used for `${expr}` interpolation).
    pub fn to_text(&self) -> String {
        self.render(false, None)
    }

    /// [`Value::to_text`] leaving out the private fields (type name → field names) of `struct`s, followed by `..`.
    pub(crate) fn to_text_hiding(
        &self,
        private: &crate::base::hash::HashMap<String, Vec<String>>,
    ) -> String {
        self.render(false, (!private.is_empty()).then_some(private))
    }

    /// The display string for the REPL and `:vars` (section 7.2.4 of spec/host/07-repl/). Same as the `${expr}` form
    /// ([`Value::to_text`]), except that `str` is enclosed in `"` including inside nesting (escaped as in a string literal), and
    /// `Identity` is written `Identity { id: "…", name: "…" }`.
    pub fn to_repl_text(&self) -> String {
        self.render(true, None)
    }

    /// The body of `to_text` (`repl` false) and `to_repl_text` (true).
    fn render(
        &self,
        repl: bool,
        private: Option<&crate::base::hash::HashMap<String, Vec<String>>>,
    ) -> String {
        self.render_with(repl, private, &mut |_| None)
    }

    /// [`Value::render`] where `hook` gives the text of the values it knows (the `Display` of scripts), at any depth.
    pub(crate) fn render_with(
        &self,
        repl: bool,
        private: Option<&crate::base::hash::HashMap<String, Vec<String>>>,
        hook: &mut dyn FnMut(&Value) -> Option<String>,
    ) -> String {
        if let Some(t) = hook(self) {
            return t;
        }
        match self {
            Value::Unit => "()".to_string(),
            Value::Int(n) => n.to_string(),
            Value::Float(x) => float_text(*x),
            Value::Fixed(x) => x.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Char(c) if repl => quoted_char(*c),
            Value::Char(c) => c.to_string(),
            Value::Str(s) if repl => quoted_text(s),
            Value::Str(s) => s.to_string(),
            Value::Identity(i) if repl => format!(
                "Identity {{ id: {}, name: {} }}",
                quoted_text(&i.id),
                quoted_text(&i.name)
            ),
            Value::Identity(i) => i.name.clone(),
            Value::List(items) => {
                let parts: Vec<String> = items
                    .as_slice()
                    .iter()
                    .map(|v| v.render_with(repl, private, hook))
                    .collect();
                format!("[{}]", parts.join(", "))
            }
            Value::Map(entries) => {
                if entries.is_empty() {
                    return "map {}".to_string();
                }
                let parts: Vec<String> = entries
                    .iter()
                    .map(|(k, v)| {
                        format!(
                            "{}: {}",
                            k.render_with(repl, private, hook),
                            v.render_with(repl, private, hook)
                        )
                    })
                    .collect();
                format!("map {{ {} }}", parts.join(", "))
            }
            Value::Option(OptionValue(None)) => "None".to_string(),
            Value::Option(OptionValue(Some(v))) => {
                format!("Some({})", v.render_with(repl, private, hook))
            }
            Value::Result(r) => match r.get() {
                Ok(v) => format!("Ok({})", v.render_with(repl, private, hook)),
                Err(v) => format!("Err({})", v.render_with(repl, private, hook)),
            },
            Value::Tuple(st) => {
                let parts: Vec<String> = st
                    .values()
                    .iter()
                    .map(|v| v.render_with(repl, private, hook))
                    .collect();
                let comma = if parts.len() == 1 { "," } else { "" };
                format!("({}{comma})", parts.join(", "))
            }
            // A `dyn` value with the table of its methods is written as the value
            Value::Struct(st) if st.ty() == DYN_TABLE_TYPE => {
                st.values()[0].render_with(repl, private, hook)
            }
            // The built-in `Range` is written as in scripts (`0..3`)
            Value::Struct(st)
                if st.ty() == "Range"
                    && let [Value::Int(a), Value::Int(b)] = st.values() =>
            {
                format!("{a}..{b}")
            }
            // A tuple struct (its fields are named by position)
            Value::Struct(st)
                if !st.values().is_empty()
                    && st
                        .fields()
                        .enumerate()
                        .all(|(i, (n, _))| *n == i.to_string()) =>
            {
                let ty = st.ty();
                let hidden = private.and_then(|p| p.get(ty));
                let mut parts: Vec<String> = st
                    .fields()
                    .filter(|(n, _)| !hidden.is_some_and(|h| h.iter().any(|f| f == n)))
                    .map(|(_, v)| v.render_with(repl, private, hook))
                    .collect();
                if hidden.is_some() {
                    parts.push("..".to_string());
                }
                format!("{}({})", short_type_name(ty), parts.join(", "))
            }
            Value::Struct(st) => {
                let ty = st.ty();
                let hidden = private.and_then(|p| p.get(ty));
                let mut parts: Vec<String> = st
                    .fields()
                    .filter(|(n, _)| !hidden.is_some_and(|h| h.iter().any(|f| f == n)))
                    .map(|(n, v)| format!("{n}: {}", v.render_with(repl, private, hook)))
                    .collect();
                if hidden.is_some() {
                    parts.push("..".to_string());
                }
                if parts.is_empty() {
                    format!("{} {{ }}", short_type_name(ty))
                } else {
                    format!("{} {{ {} }}", short_type_name(ty), parts.join(", "))
                }
            }
            Value::Enum(e) => {
                let (ty, variant, args) = (e.ty(), e.variant(), e.args());
                if let Some(names) = e.field_names() {
                    let parts: Vec<String> = names
                        .iter()
                        .zip(args)
                        .map(|(n, v)| format!("{n}: {}", v.render_with(repl, private, hook)))
                        .collect();
                    if parts.is_empty() {
                        format!("{}::{variant} {{ }}", short_type_name(ty))
                    } else {
                        format!(
                            "{}::{variant} {{ {} }}",
                            short_type_name(ty),
                            parts.join(", ")
                        )
                    }
                } else if args.is_empty() {
                    format!("{}::{variant}", short_type_name(ty))
                } else {
                    let parts: Vec<String> = args
                        .iter()
                        .map(|v| v.render_with(repl, private, hook))
                        .collect();
                    format!("{}::{variant}({})", short_type_name(ty), parts.join(", "))
                }
            }
            Value::Fn(_) => "<fn>".to_string(),
            Value::Iter(_) => "<iter>".to_string(),
            Value::Fiber(id) => format!("<fiber {}>", id.0),
            Value::Sender(id) => format!("<sender {}>", id.0),
            Value::Receiver(id) => format!("<receiver {}>", id.0),
            Value::Label(_) => "<label>".to_string(),
        }
    }
}

/// Turns a string into string literal form (enclosed in `"`, escaped with `\"`, `\\`, `\n`, `\t`, `\r`, `\0`, `\$`, and
/// `\u{…}` for other control characters).
fn quoted_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        push_escaped(&mut out, c);
    }
    out.push('"');
    out
}

/// `c` as a character literal (`'a'`, `'\\n'`, `'\\''`).
pub(crate) fn quoted_char(c: char) -> String {
    let mut out = String::from("'");
    match c {
        '\'' => out.push_str("\\'"),
        '"' => out.push('"'),
        '$' => out.push('$'),
        c if invisible_char(c) => out.push_str(&format!("\\u{{{:x}}}", u32::from(c))),
        c => push_escaped(&mut out, c),
    }
    out.push('\'');
    out
}

/// Whether `c` shows nothing (or nothing of its own) when written alone: controls, whitespace other than a space, format
/// characters, variation selectors, combining marks of the basic block, private use and noncharacters. A character
/// literal writes these as `\u{…}`.
fn invisible_char(c: char) -> bool {
    let n = u32::from(c);
    (c.is_whitespace() && c != ' ')
        || c.is_control()
        || matches!(n,
            0x00AD | 0x034F | 0x061C | 0x115F | 0x1160 | 0x180B..=0x180F | 0x200B..=0x200F | 0x202A..=0x202E
            | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFFB
            | 0x0300..=0x036F | 0xE000..=0xF8FF | 0xFDD0..=0xFDEF | 0xE0000..=0xE0FFF | 0xF0000..=0x10FFFF)
        || n & 0xFFFE == 0xFFFE
}

/// Writes `c` as it is written in a string literal.
pub(crate) fn push_escaped(out: &mut String, c: char) {
    match c {
        '"' => out.push_str("\\\""),
        '\\' => out.push_str("\\\\"),
        '\n' => out.push_str("\\n"),
        '\t' => out.push_str("\\t"),
        '\r' => out.push_str("\\r"),
        '\0' => out.push_str("\\0"),
        '$' => out.push_str("\\$"),
        c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", u32::from(c))),
        c => out.push(c),
    }
}

impl Value {
    /// A type-tagged string of a value that can be a key. Two keys are equal exactly when these strings are equal (used to
    /// check for duplicate keys in saved `map`s).
    pub(crate) fn key_repr(&self) -> String {
        let mut out = String::new();
        self.key_repr_into(&mut out);
        out
    }

    /// Appends the `key_repr` string to `out`.
    fn key_repr_into(&self, out: &mut String) {
        use core::fmt::Write;
        match self {
            Value::Int(n) => {
                let _ = write!(out, "i{n};");
            }
            Value::Bool(b) => out.push_str(if *b { "b1;" } else { "b0;" }),
            Value::Char(c) => {
                let _ = write!(out, "c{};", u32::from(*c));
            }
            Value::Str(t) => {
                let _ = write!(out, "s{}:{t};", t.len());
            }
            Value::Identity(i) => {
                let _ = write!(out, "I{}:{}{}:{};", i.id.len(), i.id, i.name.len(), i.name);
            }
            Value::Tuple(st) => {
                out.push_str("T(");
                for v in st.values() {
                    v.key_repr_into(out);
                }
                out.push_str(");");
            }
            Value::Struct(st) => {
                let ty = st.ty();
                let _ = write!(out, "S{}:{ty}(", ty.len());
                for v in st.values() {
                    v.key_repr_into(out);
                }
                out.push_str(");");
            }
            Value::Enum(e) => {
                let (ty, variant, args) = (e.ty(), e.variant(), e.args());
                let _ = write!(out, "E{}:{ty}{}:{variant}(", ty.len(), variant.len());
                for a in args.iter() {
                    a.key_repr_into(out);
                }
                out.push_str(");");
            }
            // Types that cannot be keys (rejected by type checking)
            other => {
                let t = other.to_text();
                let _ = write!(out, "?{}:{t};", t.len());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `inner` inside every kind of value that holds others.
    fn nested(inner: Value) -> Value {
        let st = StructValue::from_pairs("P", [("x", inner), ("name", Value::Str("ab".into()))]);
        let e = EnumValue::new("E", "V", vec![Value::Struct(Shared::new(st))]);
        let pairs = vec![(Value::Str("cde".into()), Value::Enum(Shared::new(e)))];
        let map = Value::Map(MapData::from_pairs(pairs));
        Value::List(vec![Value::Int(1), Value::some(Value::result(Ok(map)))].into())
    }

    #[test]
    fn normal_values_are_kept_without_rebuilding() {
        let v = nested(Value::Float(1.5));
        let Value::List(before) = &v else {
            unreachable!()
        };
        let mut budget = 8;
        let Ok(Value::List(after)) = v.clone().normalized_within(&mut budget) else {
            panic!("the value is normal")
        };
        assert!(after.shares_storage_with(before));
        assert_eq!(budget, 3);
        assert_eq!(
            v.normalized_within(&mut 4).err(),
            Some(Unfit::TooLarge),
            "5 bytes of strings"
        );
    }

    #[test]
    fn negative_zero_and_non_finite_floats_inside_nesting_are_handled() {
        let mut budget = 8;
        let fixed = nested(Value::Float(-0.0))
            .normalized_within(&mut budget)
            .expect("only -0.0 has to change");
        // `==` does not tell the zeros apart
        assert_eq!(
            format!("{fixed:?}"),
            format!("{:?}", nested(Value::Float(0.0)))
        );
        assert_eq!(budget, 3, "the strings are taken from the budget once");
        for x in [f64::NAN, f64::INFINITY] {
            let r = nested(Value::Float(x)).normalized_within(&mut 8);
            assert_eq!(r.err(), Some(Unfit::NonFinite));
        }
    }

    #[test]
    fn values_are_checked_against_expected_type_including_nesting() {
        let list = Value::List(vec![Value::Str("a".into()), Value::Str("b".into())].into());
        assert!(list.matches(&Ty::list(Ty::Str)));
        assert!(!list.matches(&Ty::list(Ty::Int)));
        assert!(!list.matches(&Ty::Str));
        // An empty list matches any element type
        assert!(Value::List(vec![].into()).matches(&Ty::list(Ty::Int)));
        let some = Value::some(Value::Identity(Shared::new(Identity::default())));
        assert!(some.matches(&Ty::option(Ty::Identity)));
        assert!(Value::Option(OptionValue(None)).matches(&Ty::option(Ty::Int)));
        assert!(!some.matches(&Ty::option(Ty::Str)));
    }

    #[test]
    fn display_form_quotes_and_escapes_nested_strings() {
        let list = Value::List(vec![Value::Str("お面".into()), Value::Str("a\"b".into())].into());
        assert_eq!(list.to_text(), "[お面, a\"b]");
        assert_eq!(list.to_repl_text(), "[\"お面\", \"a\\\"b\"]");
        let s = Value::Str("x\\y\n\t$1".into());
        assert_eq!(s.to_repl_text(), "\"x\\\\y\\n\\t\\$1\"");
        let some = Value::some(Value::Str("a".into()));
        assert_eq!(some.to_repl_text(), "Some(\"a\")");
        assert_eq!(Value::Int(-3).to_repl_text(), "-3");
        assert_eq!(Value::Float(3.0).to_repl_text(), "3.0");
        let id = Value::Identity(Shared::new(Identity {
            id: "案内人".into(),
            name: "リオン".into(),
        }));
        assert_eq!(id.to_text(), "リオン");
        assert_eq!(
            id.to_repl_text(),
            "Identity { id: \"案内人\", name: \"リオン\" }"
        );
    }

    #[test]
    fn type_names_use_script_notation() {
        assert_eq!(Ty::Identity.name(), "Identity");
        assert_eq!(Ty::list(Ty::Str).name(), "list<str>");
        assert_eq!(Ty::option(Ty::Int).name(), "Option<int>");
    }

    #[test]
    fn values_round_trip_through_postcard_including_identity() {
        let id = Identity {
            id: "案内人".into(),
            name: "案内人".into(),
        };
        let bytes = postcard::to_allocvec(&id).unwrap();
        let back: Identity = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(back, id);
    }
}

// Elements copied because a shared `list` or `map` was changed (copy on write). The VM takes it after an update to add the
// cost (`spec/host/01-execution/`, 1.9). Per thread with `std`; without it there is no thread-local storage, so one count
// is shared (VMs running at once on several cores would only mix their costs, never their results).
#[cfg(feature = "std")]
std::thread_local! {
    static COPIED: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

#[cfg(not(feature = "std"))]
static COPIED: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// Records that `n` elements are copied by copy on write.
pub(crate) fn note_copy(n: usize) {
    #[cfg(feature = "std")]
    COPIED.with(|c| c.set(c.get().saturating_add(n as u64)));
    #[cfg(not(feature = "std"))]
    COPIED.fetch_add(n, core::sync::atomic::Ordering::Relaxed);
}

/// Takes the number of elements copied since the last call.
pub(crate) fn take_copied() -> u64 {
    #[cfg(feature = "std")]
    return COPIED.with(|c| c.replace(0));
    #[cfg(not(feature = "std"))]
    return COPIED.swap(0, core::sync::atomic::Ordering::Relaxed) as u64;
}
