//! The correspondence between script types and Rust types (`YomiType`, `IntoValue`, `FromValue`), and argument lists
//! (`YomiArgs`, `FromArgs`).

use crate::value::OptionValue;

use super::*;

/// The script type corresponding to a Rust type.
///
/// Types corresponding to `struct`s and `enum`s are made with `#[derive(YomiType)]` (or a hand-written implementation of
/// [`YomiDecl`]).
pub trait YomiType {
    /// The type in scripts.
    fn ty() -> Ty;
}

/// A Rust type that can be put into a registry as a `struct` or `enum` usable from scripts (implemented by
/// `#[derive(YomiType)]`).
///
/// Register it with [`Registry::ty`] or [`PackageReg::ty`]. The type name is `namespace.TypeName`, and scripts `use`
/// the namespace and write `namespace.TypeName` (section 2.5 of `spec/host/02-registry.md`).
pub trait YomiDecl: YomiType {
    /// The type declaration (the name is `namespace.TypeName`; the types of fields and variants refer by name to types
    /// registered first).
    fn decl() -> TypeDecl;

    /// The fields that scripts outside the package's source cannot use (`#[yomi(private)]`; `spec/host/02-registry.md`
    /// 2.5).
    fn private_fields() -> &'static [&'static str] {
        &[]
    }
}

impl YomiType for i64 {
    fn ty() -> Ty {
        Ty::Int
    }
}
impl YomiType for f64 {
    fn ty() -> Ty {
        Ty::Float
    }
}
impl YomiType for crate::value::Fixed {
    fn ty() -> Ty {
        Ty::Fixed
    }
}
impl YomiType for bool {
    fn ty() -> Ty {
        Ty::Bool
    }
}
impl YomiType for char {
    fn ty() -> Ty {
        Ty::Char
    }
}
impl YomiType for String {
    fn ty() -> Ty {
        Ty::Str
    }
}
impl YomiType for () {
    fn ty() -> Ty {
        Ty::Unit
    }
}
impl YomiType for Identity {
    fn ty() -> Ty {
        Ty::Identity
    }
}
/// A `Box<T>` is the same type as `T` in scripts (for Rust types that contain themselves directly).
impl<T: YomiType> YomiType for Box<T> {
    fn ty() -> Ty {
        T::ty()
    }
}
impl<T: YomiType> YomiType for Vec<T> {
    fn ty() -> Ty {
        Ty::list(T::ty())
    }
}
impl<T: YomiType> YomiType for Option<T> {
    fn ty() -> Ty {
        Ty::option(T::ty())
    }
}
impl<T: YomiType, E: YomiType> YomiType for Result<T, E> {
    fn ty() -> Ty {
        Ty::result(T::ty(), E::ty())
    }
}

/// The Rust type corresponding to `map<K, V>` in scripts. Holds pairs of keys and values in **insertion order** (not a
/// `HashMap`, because the iteration order of `map` in scripts is defined as insertion order). When converted to a script
/// value with `IntoValue`, if a key repeats, the later value updates it (the position stays the first one).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct YomiMap<K, V>(pub Vec<(K, V)>);

impl<K: YomiType, V: YomiType> YomiType for YomiMap<K, V> {
    fn ty() -> Ty {
        Ty::map(K::ty(), V::ty())
    }
}

/// Conversion from Rust values to script values (command return values, initial values of host-declared variables).
///
/// [`Value`] itself converts to itself. It has no fixed script type (no [`YomiType`]), so it cannot be the return type of a
/// command.
pub trait IntoValue {
    /// Makes a script value.
    fn into_value(self) -> Value;
}

/// Conversion from script values to Rust values (command arguments).
///
/// [`Value`] itself takes any value as it is, also inside other types: `<(Value, Vec<Event>)>::from_value(&v)`. It has no
/// fixed script type (no [`YomiType`]), so it cannot be the argument type of a command.
///
/// Of the integer types, only `i64` converts (the `int` of scripts):
///
/// ```
/// let mut registry = yomi_core::Registry::new();
/// registry.stop::<(i64,), ()>("game::roll").unwrap();
/// ```
///
/// A command cannot take `i32`, `usize` or the other integer types:
///
/// ```compile_fail
/// let mut registry = yomi_core::Registry::new();
/// registry.stop::<(i32,), ()>("game::roll").unwrap();
/// ```
///
/// ```compile_fail
/// let mut registry = yomi_core::Registry::new();
/// registry.stop::<(usize,), ()>("game::roll").unwrap();
/// ```
// @spec: host-type.unsupported-ints
pub trait FromValue: Sized {
    /// `None` if the type does not match.
    fn from_value(v: &Value) -> Option<Self>;
}

impl IntoValue for Value {
    fn into_value(self) -> Value {
        self
    }
}
impl FromValue for Value {
    fn from_value(v: &Value) -> Option<Self> {
        Some(v.clone())
    }
}

impl IntoValue for i64 {
    fn into_value(self) -> Value {
        Value::Int(self)
    }
}
impl FromValue for i64 {
    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }
}
impl IntoValue for f64 {
    fn into_value(self) -> Value {
        Value::Float(self)
    }
}
impl FromValue for f64 {
    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Float(x) => Some(*x),
            _ => None,
        }
    }
}
impl IntoValue for crate::value::Fixed {
    fn into_value(self) -> Value {
        Value::Fixed(self)
    }
}
impl FromValue for crate::value::Fixed {
    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Fixed(x) => Some(*x),
            _ => None,
        }
    }
}
impl IntoValue for bool {
    fn into_value(self) -> Value {
        Value::Bool(self)
    }
}
impl FromValue for bool {
    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }
}
impl IntoValue for char {
    fn into_value(self) -> Value {
        Value::Char(self)
    }
}
impl FromValue for char {
    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Char(c) => Some(*c),
            _ => None,
        }
    }
}
impl IntoValue for String {
    fn into_value(self) -> Value {
        Value::Str(self.into())
    }
}
impl FromValue for String {
    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Str(s) => Some(s.to_string()),
            _ => None,
        }
    }
}
impl IntoValue for () {
    fn into_value(self) -> Value {
        Value::Unit
    }
}
impl FromValue for () {
    fn from_value(v: &Value) -> Option<Self> {
        matches!(v, Value::Unit).then_some(())
    }
}
impl IntoValue for Identity {
    fn into_value(self) -> Value {
        Value::Identity(self.into())
    }
}
impl FromValue for Identity {
    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Identity(i) => Some((**i).clone()),
            _ => None,
        }
    }
}
impl<T: IntoValue> IntoValue for Box<T> {
    fn into_value(self) -> Value {
        (*self).into_value()
    }
}
impl<T: FromValue> FromValue for Box<T> {
    fn from_value(v: &Value) -> Option<Self> {
        T::from_value(v).map(Box::new)
    }
}
impl<T: IntoValue> IntoValue for Vec<T> {
    fn into_value(self) -> Value {
        Value::List(self.into_iter().map(IntoValue::into_value).collect())
    }
}
impl<T: FromValue> FromValue for Vec<T> {
    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::List(items) => items.as_slice().iter().map(T::from_value).collect(),
            _ => None,
        }
    }
}
impl<K: IntoValue, V: IntoValue> IntoValue for YomiMap<K, V> {
    fn into_value(self) -> Value {
        let pairs: Vec<(Value, Value)> = self
            .0
            .into_iter()
            .map(|(k, v)| (k.into_value(), v.into_value()))
            .collect();
        Value::Map(pairs.into())
    }
}
impl<K: FromValue, V: FromValue> FromValue for YomiMap<K, V> {
    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Map(entries) => entries
                .iter()
                .map(|(k, v)| Some((K::from_value(k)?, V::from_value(v)?)))
                .collect::<Option<Vec<_>>>()
                .map(YomiMap),
            _ => None,
        }
    }
}
impl<T: IntoValue> IntoValue for Option<T> {
    fn into_value(self) -> Value {
        Value::Option(OptionValue(self.map(|v| Shared::new(v.into_value()))))
    }
}
impl<T: FromValue> FromValue for Option<T> {
    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Option(OptionValue(None)) => Some(None),
            Value::Option(OptionValue(Some(inner))) => T::from_value(inner).map(Some),
            _ => None,
        }
    }
}
impl<T: IntoValue, E: IntoValue> IntoValue for Result<T, E> {
    fn into_value(self) -> Value {
        Value::result(match self {
            Ok(v) => Ok(v.into_value()),
            Err(e) => Err(e.into_value()),
        })
    }
}
impl<T: FromValue, E: FromValue> FromValue for Result<T, E> {
    fn from_value(v: &Value) -> Option<Self> {
        match v {
            Value::Result(r) => match r.get() {
                Ok(v) => T::from_value(v).map(Ok),
                Err(e) => E::from_value(e).map(Err),
            },
            _ => None,
        }
    }
}

/// An argument of a command that rewrites the caller's place: scripts pass it with `&mut place` (`spec/host/02-registry.md`,
/// 2.4). The function reads and changes the value through [`Mut::borrow`] and [`Mut::borrow_mut`]; after it returns, the
/// value is written back to the place (not when it returns an error).
pub struct Mut<T>(alloc::rc::Rc<core::cell::RefCell<T>>);

impl<T> Mut<T> {
    /// Reads the value.
    pub fn borrow(&self) -> core::cell::Ref<'_, T> {
        self.0.borrow()
    }

    /// Changes the value.
    pub fn borrow_mut(&self) -> core::cell::RefMut<'_, T> {
        self.0.borrow_mut()
    }

    /// Replaces the value, returning the old one.
    pub fn replace(&self, value: T) -> T {
        self.0.replace(value)
    }
}

/// The type of an argument of a command function: a value (`T`), or a place to rewrite ([`Mut<T>`]).
pub trait ArgOf: Sized {
    /// The type in scripts.
    fn arg_ty() -> Ty;
    /// Whether scripts pass it with `&mut`.
    fn is_mut() -> bool {
        false
    }
    /// Makes it from an evaluated argument. For a place to rewrite, also adds to `back` what reads the value to write back.
    fn from_arg(v: &Value, back: &mut Vec<Box<dyn FnOnce() -> Value>>) -> Option<Self>;
}

impl<T: FromValue + YomiType> ArgOf for T {
    fn arg_ty() -> Ty {
        T::ty()
    }
    fn from_arg(v: &Value, _: &mut Vec<Box<dyn FnOnce() -> Value>>) -> Option<Self> {
        T::from_value(v)
    }
}

impl<T: FromValue + IntoValue + YomiType + Clone + 'static> ArgOf for Mut<T> {
    fn arg_ty() -> Ty {
        T::ty()
    }
    fn is_mut() -> bool {
        true
    }
    fn from_arg(v: &Value, back: &mut Vec<Box<dyn FnOnce() -> Value>>) -> Option<Self> {
        let cell = alloc::rc::Rc::new(core::cell::RefCell::new(T::from_value(v)?));
        let kept = alloc::rc::Rc::clone(&cell);
        back.push(Box::new(move || kept.borrow().clone().into_value()));
        Some(Mut(cell))
    }
}

/// A list of parameter types (a tuple of 0 to 10).
pub trait YomiArgs {
    /// The list of types in scripts.
    fn types() -> Vec<Ty>;
}

/// Conversion from a list of evaluated arguments to a tuple.
pub trait FromArgs: YomiArgs + Sized {
    /// `None` if the count or types do not match.
    fn from_values(args: &[Value]) -> Option<Self>;
}

/// A macro that implements `YomiArgs` for argument tuples (0 to 10 elements).
macro_rules! impl_args {
    ($n:expr; $($A:ident $i:tt),*) => {
        impl<$($A: YomiType),*> YomiArgs for ($($A,)*) {
            fn types() -> Vec<Ty> {
                vec![$($A::ty()),*]
            }
        }
        impl<$($A: FromValue + YomiType),*> FromArgs for ($($A,)*) {
            fn from_values(args: &[Value]) -> Option<Self> {
                if args.len() != $n {
                    return None;
                }
                Some(($($A::from_value(&args[$i])?,)*))
            }
        }
    };
}

impl_args!(0;);
impl_args!(1; A 0);
impl_args!(2; A 0, B 1);
impl_args!(3; A 0, B 1, C 2);
impl_args!(4; A 0, B 1, C 2, D 3);
impl_args!(5; A 0, B 1, C 2, D 3, E 4);
impl_args!(6; A 0, B 1, C 2, D 3, E 4, F 5);
impl_args!(7; A 0, B 1, C 2, D 3, E 4, F 5, G 6);
impl_args!(8; A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);
impl_args!(9; A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8);
impl_args!(10; A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9);

/// A macro that implements `YomiType`, `IntoValue` and `FromValue` for Rust tuples (1 to 12 elements), which are tuples
/// in scripts (`()` is the unit type, implemented above).
macro_rules! impl_tuple {
    ($n:expr; $($A:ident $i:tt),*) => {
        impl<$($A: YomiType),*> YomiType for ($($A,)*) {
            fn ty() -> Ty {
                Ty::Tuple(vec![$($A::ty()),*].into())
            }
        }
        impl<$($A: IntoValue),*> IntoValue for ($($A,)*) {
            fn into_value(self) -> Value {
                Value::tuple(vec![$(self.$i.into_value()),*])
            }
        }
        impl<$($A: FromValue),*> FromValue for ($($A,)*) {
            fn from_value(v: &Value) -> Option<Self> {
                let Value::Tuple(t) = v else {
                    return None;
                };
                let values = t.values();
                if values.len() != $n {
                    return None;
                }
                Some(($($A::from_value(&values[$i])?,)*))
            }
        }
    };
}

impl_tuple!(1; A 0);
impl_tuple!(2; A 0, B 1);
impl_tuple!(3; A 0, B 1, C 2);
impl_tuple!(4; A 0, B 1, C 2, D 3);
impl_tuple!(5; A 0, B 1, C 2, D 3, E 4);
impl_tuple!(6; A 0, B 1, C 2, D 3, E 4, F 5);
impl_tuple!(7; A 0, B 1, C 2, D 3, E 4, F 5, G 6);
impl_tuple!(8; A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);
impl_tuple!(9; A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8);
impl_tuple!(10; A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9);
impl_tuple!(11; A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10);
impl_tuple!(12; A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7, I 8, J 9, K 10, L 11);
