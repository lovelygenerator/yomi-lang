//! Types: `Ty`, the declarations of user types, type parameters and their constraints.

use crate::prelude::*;
use crate::value::OptionValue;

use super::*;

mod decl;
mod size;
mod walk;

pub use decl::*;
pub(crate) use size::*;
pub(crate) use walk::*;

/// A type of the script language.
///
/// `int`, `float`, `bool`, `str`, `list<T>`, `map<K, V>`, `Option<T>`, and `struct`s and `enum`s declared by users can be
/// made by script expressions. `Identity` is a value that comes from quote line declarations
/// (`identity 案内人 = "案内人"`) and can also be written in type annotations.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Ty {
    /// No return value.
    Unit,
    /// A 64-bit integer.
    Int,
    /// A 64-bit floating point number. `NaN` and `±∞` never appear as values.
    Float,
    /// A fixed-point number ([`Fixed`]).
    Fixed,
    /// A boolean.
    Bool,
    /// A Unicode scalar value (`char`, as in Rust).
    Char,
    /// A string.
    Str,
    /// The built-in `Identity` (`{ id: str, name: str }`).
    Identity,
    /// `list<T>`.
    List(Shared<Ty>),
    /// `map<K, V>` (keys and values; iteration is in insertion order).
    Map(Shared<Ty>, Shared<Ty>),
    /// `Option<T>`.
    Option(Shared<Ty>),
    /// `Result<T, E>`.
    Result(Shared<Ty>, Shared<Ty>),
    /// A `struct` declared by users. The name is `module.TypeName` (the declaration is a [`TypeDecl`]), followed by the
    /// type arguments (empty if the declaration has no type parameters).
    Struct(Shared<str>, Shared<[Ty]>),
    /// An `enum` declared by users. The name is `module.TypeName` (the declaration is a [`TypeDecl`]), followed by the
    /// type arguments (empty if the declaration has no type parameters).
    Enum(Shared<str>, Shared<[Ty]>),
    /// A tuple `(T,)`, `(T, U, ...)` (1 to 12 elements; `()` is [`Ty::Unit`]).
    Tuple(Shared<[Ty]>),
    /// A function type `fn(parameter types, ...) -> return type`.
    Fn(Shared<[Ty]>, Shared<Ty>),
    /// A value of any type that implements the trait (`dyn Describe`). The name is `module.Trait`. Only scripts use it (the
    /// host does not register it).
    Dyn(Shared<str>),
    /// A type parameter (`T` in `fn first<T>(xs: list<T>)` and `struct Pair<A, B>`). Appears while scripts are checked,
    /// and in the fields and variants of a [`TypeDecl`] with type parameters.
    Param(Shared<str>),
    /// `&mut T`: a parameter of a [`Ty::Fn`] that rewrites the caller's place (`fn(&mut Pen)`). Appears only directly as a
    /// parameter of a function type, never as the type of a value.
    MutRef(Shared<Ty>),
    /// A label type `label(parameter types, ...) -> return type`: labels to `call` or `spawn`.
    Label(Shared<[Ty]>, Shared<Ty>),
}

/// The type name of a `dyn` value whose trait's methods take tables: the fields are the value and the list of the
/// function values of the methods. A reserved word, so no script type has it.
pub(crate) const DYN_TABLE_TYPE: &str = "dyn";

/// The name of the built-in type `Iter<T>` (a `struct` without fields whose values are [`Value::Iter`]).
pub const ITER_TYPE: &str = "Iter";

/// The name of the built-in type `Fiber<T>` (a `struct` without fields whose values are [`Value::Fiber`]).
pub const FIBER_TYPE: &str = "Fiber";
/// The built-in `enum` in the `Err` of `join`.
pub const JOIN_ERROR_TYPE: &str = "JoinError";

/// The name of the built-in type `Sender<T>` (values [`Value::Sender`](crate::Value::Sender)).
pub const SENDER_TYPE: &str = "Sender";

/// The name of the built-in type `Receiver<T>` (values [`Value::Receiver`](crate::Value::Receiver)).
pub const RECEIVER_TYPE: &str = "Receiver";

/// Whether `name` is a built-in handle type (`Fiber`, `Sender`, `Receiver`): no literals, no `impl`, kept out of saved
/// variables.
pub(crate) fn is_handle_type(name: &str) -> bool {
    name == FIBER_TYPE || name == SENDER_TYPE || name == RECEIVER_TYPE
}

/// The fewest elements of a tuple value ([`Value::Tuple`]). The tuple without elements, `()`, is [`Value::Unit`].
pub const MIN_TUPLE: usize = 1;

/// The most elements of a tuple.
pub const MAX_TUPLE: usize = 12;

/// The maximum nesting depth of types (the depth following `list`, `Option`, `struct` fields and `enum` arguments; a
/// recursive part counts once).
pub const MAX_TYPE_DEPTH: u32 = 32;

/// The maximum nesting depth of values (a scalar is 1; a `list`, `map`, `Option`, `struct`, `enum` or function value is 1 +
/// the deepest value inside). The VM never holds a deeper value, so the recursion of drop, comparison and serialization
/// stays within the stack. Saved values deeper than this are treated as broken.
pub const MAX_VALUE_DEPTH: u32 = 64;

impl Ty {
    /// `list<item>`.
    pub fn list(item: Ty) -> Ty {
        Ty::List(Shared::new(item))
    }

    /// `map<key, value>`.
    pub fn map(key: Ty, value: Ty) -> Ty {
        Ty::Map(Shared::new(key), Shared::new(value))
    }

    /// `Option<item>`.
    pub fn option(item: Ty) -> Ty {
        Ty::Option(Shared::new(item))
    }

    /// `Result<ok, err>`.
    pub fn result(ok: Ty, err: Ty) -> Ty {
        Ty::Result(Shared::new(ok), Shared::new(err))
    }

    /// The name of a type in scripts (`int`, `list<str>`, `Option<Identity>`, `main::Pair<int, str>`, and so on).
    pub fn name(&self) -> String {
        match self {
            Ty::Unit => "()".to_string(),
            Ty::Int => "int".to_string(),
            Ty::Float => "float".to_string(),
            Ty::Fixed => "fixed".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::Char => "char".to_string(),
            Ty::Str => "str".to_string(),
            Ty::Identity => "Identity".to_string(),
            Ty::List(t) => format!("list<{}>", t.name()),
            Ty::Map(k, v) => format!("map<{}, {}>", k.name(), v.name()),
            Ty::Option(t) => format!("Option<{}>", t.name()),
            Ty::Result(t, e) => format!("Result<{}, {}>", t.name(), e.name()),
            Ty::Tuple(ts) => {
                let a: Vec<String> = ts.iter().map(Ty::name).collect();
                let comma = if ts.len() == 1 { "," } else { "" };
                format!("({}{comma})", a.join(", "))
            }
            Ty::Struct(n, args) | Ty::Enum(n, args) if !args.is_empty() => {
                let a: Vec<String> = args.iter().map(Ty::name).collect();
                format!("{n}<{}>", a.join(", "))
            }
            Ty::Struct(n, _) | Ty::Enum(n, _) | Ty::Param(n) => n.to_string(),
            Ty::Dyn(n) => format!("dyn {n}"),
            Ty::Fn(params, ret) | Ty::Label(params, ret) => {
                let word = if matches!(self, Ty::Fn(..)) {
                    "fn"
                } else {
                    "label"
                };
                let ps: Vec<String> = params.iter().map(Ty::name).collect();
                if **ret == Ty::Unit {
                    return format!("{word}({})", ps.join(", "));
                }
                format!("{word}({}) -> {}", ps.join(", "), ret.name())
            }
            Ty::MutRef(t) => format!("&mut {}", t.name()),
        }
    }

    /// The types directly inside (type arguments, element, key and value types, parameter and return types).
    pub(crate) fn inner(&self) -> impl Iterator<Item = &Ty> {
        let (many, one, two): (&[Ty], Option<&Ty>, Option<&Ty>) = match self {
            Ty::List(t) | Ty::Option(t) | Ty::MutRef(t) => (&[], Some(t), None),
            Ty::Map(k, v) | Ty::Result(k, v) => (&[], Some(k), Some(v)),
            Ty::Struct(_, args) | Ty::Enum(_, args) | Ty::Tuple(args) => (args, None, None),
            Ty::Fn(ps, r) | Ty::Label(ps, r) => (ps, Some(r), None),
            _ => (&[], None, None),
        };
        many.iter().chain(one).chain(two)
    }

    /// The type with the type parameters in `map` replaced (the others are left as they are).
    pub(crate) fn put_params(&self, map: &[(&str, &Ty)]) -> Ty {
        let put = |t: &Ty| t.put_params(map);
        match self {
            Ty::Param(n) => map
                .iter()
                .find(|(p, _)| *p == &n[..])
                .map_or_else(|| self.clone(), |(_, t)| (*t).clone()),
            Ty::List(t) => Ty::list(put(t)),
            Ty::Option(t) => Ty::option(put(t)),
            Ty::Map(k, v) => Ty::map(put(k), put(v)),
            Ty::Result(k, v) => Ty::result(put(k), put(v)),
            Ty::Struct(n, a) => Ty::Struct(n.clone(), a.iter().map(put).collect()),
            Ty::Enum(n, a) => Ty::Enum(n.clone(), a.iter().map(put).collect()),
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(put).collect()),
            Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(put).collect(), Shared::new(put(r))),
            Ty::Label(ps, r) => Ty::Label(ps.iter().map(put).collect(), Shared::new(put(r))),
            Ty::MutRef(t) => Ty::MutRef(Shared::new(put(t))),
            other => other.clone(),
        }
    }

    /// The field types of a `struct`, or the argument types of all variants of an `enum`, with the type arguments put in.
    pub(crate) fn parts_in(&self, types: &[TypeDecl]) -> Vec<Ty> {
        let (Ty::Struct(n, args) | Ty::Enum(n, args)) = self else {
            return Vec::new();
        };
        match find_type(types, n) {
            Some(d) => d.kind_with(args).field_types().cloned().collect(),
            None => Vec::new(),
        }
    }

    /// Whether it contains a function type or a label type written in it (also looks inside `list`, `map`, `Option` and type arguments, but
    /// not inside the fields of `struct`s and `enum`s; see [`Ty::holds_fn`]).
    pub fn contains_fn(&self) -> bool {
        matches!(self, Ty::Fn(..) | Ty::Label(..))
            || matches!(self, Ty::Struct(n, _) if &n[..] == ITER_TYPE)
            || self.inner().any(|t| t.contains_fn())
    }

    /// Whether its values can hold function values: [`Ty::contains_fn`], also looking inside the fields of `struct`s and
    /// the arguments of `enum` variants (`types` are their declarations). Saves keep function
    /// values by name, and they cannot be compared.
    pub fn holds_fn(&self, types: &[TypeDecl]) -> bool {
        self.holds_in(types, Ty::contains_fn)
    }

    /// Whether it contains `Fiber` written in it (also looks inside `list`, `map`, `Option` and type arguments, but not inside
    /// function types, nor the fields of `struct`s and `enum`s).
    pub(crate) fn contains_fiber(&self) -> bool {
        match self {
            Ty::Struct(n, _) if is_handle_type(n) => true,
            Ty::Fn(..) | Ty::Label(..) => false,
            _ => self.inner().any(|t| t.contains_fiber()),
        }
    }

    /// Whether its values can hold function values or fiber handles, which cannot be compared ([`Ty::holds_fn`], and `Fiber` anywhere in it).
    pub(crate) fn holds_handle(&self, types: &[TypeDecl]) -> bool {
        self.holds_in(types, |t| t.contains_fn() || t.contains_fiber())
    }

    /// Whether it contains `Iter` written in it (also looks inside `list`, `map`, `Option` and type arguments, but not inside
    /// function types, nor the fields of `struct`s and `enum`s).
    pub(crate) fn contains_iter(&self) -> bool {
        match self {
            Ty::Struct(n, _) if &n[..] == ITER_TYPE => true,
            Ty::Fn(..) | Ty::Label(..) => false,
            _ => self.inner().any(|t| t.contains_iter()),
        }
    }

    /// Whether its values can hold iterators (`Iter`): [`Ty::contains_iter`], also looking inside the fields of `struct`s
    /// and the arguments of `enum` variants. Iterators keep where they are, so saves cannot hold them; a function value is
    /// saved by naming its function (and a lambda capturing an iterator cannot be).
    pub(crate) fn holds_iter(&self, types: &[TypeDecl]) -> bool {
        self.holds_in(types, Ty::contains_iter)
    }

    /// Whether its values can hold `dyn` values ([`Ty::contains_dyn`], also looking inside `struct`s and `enum`s).
    pub(crate) fn holds_dyn(&self, types: &[TypeDecl]) -> bool {
        self.holds_in(types, Ty::contains_dyn)
    }

    /// Whether its values can hold the handles of flows and channels (`Fiber`, `Sender`, `Receiver`).
    pub(crate) fn holds_fiber(&self, types: &[TypeDecl]) -> bool {
        self.holds_in(types, Ty::contains_fiber)
    }

    /// Whether `here` is true of the type or of a type its values can hold (looking into the fields of `struct`s and the
    /// arguments of `enum` variants, but not into function types).
    pub(crate) fn holds_in(&self, types: &[TypeDecl], here: impl Fn(&Ty) -> bool) -> bool {
        HoldsWalk::run_with(types, &here, false, self)
    }

    /// Whether values of the type can nest deeper than any fixed bound: it contains a function type (closures capture values)
    /// or reaches a recursive type. The compiler checks the depth only where such values are made or put in place.
    pub(crate) fn may_nest_deeply(&self, types: &[TypeDecl]) -> bool {
        self.contains_fn()
            || self.contains_param()
            || self.reaches_cycle(types, &mut Vec::new(), &mut Vec::new())
    }

    /// Whether it contains the type parameter `name`.
    pub(crate) fn mentions_param(&self, name: &str) -> bool {
        matches!(self, Ty::Param(n) if &n[..] == name)
            || self.inner().any(|t| t.mentions_param(name))
    }

    /// Whether it contains a type parameter whose name starts with `prefix` (`B::Item` for `B::`).
    pub(crate) fn mentions_param_prefix(&self, prefix: &str) -> bool {
        matches!(self, Ty::Param(n) if n.starts_with(prefix))
            || self.inner().any(|t| t.mentions_param_prefix(prefix))
    }

    /// Whether it contains a `dyn` type.
    pub(crate) fn contains_dyn(&self) -> bool {
        matches!(self, Ty::Dyn(_)) || self.inner().any(|t| t.contains_dyn())
    }

    /// Whether it contains a type parameter.
    pub(crate) fn contains_param(&self) -> bool {
        matches!(self, Ty::Param(_)) || self.inner().any(|t| t.contains_param())
    }

    fn reaches_cycle(&self, types: &[TypeDecl], path: &mut Vec<Ty>, done: &mut Vec<Ty>) -> bool {
        if path.len() as u32 > MAX_TYPE_DEPTH {
            return true;
        }
        match self {
            Ty::Struct(..) | Ty::Enum(..) => {
                if path.contains(self) {
                    return true;
                }
                if done.contains(self) {
                    return false;
                }
                path.push(self.clone());
                let found = self
                    .parts_in(types)
                    .iter()
                    .any(|t| t.reaches_cycle(types, path, done));
                path.pop();
                done.push(self.clone());
                found
            }
            Ty::Fn(..) | Ty::Label(..) => false,
            _ => self.inner().any(|t| t.reaches_cycle(types, path, done)),
        }
    }

    /// The default value of a type. `types` are the declarations of `struct`s and `enum`s (without them, user-defined types
    /// give `()`).
    ///
    /// A `struct` has default values for all fields. An `enum` is its first variant (with default arguments).
    pub fn default_in(&self, types: &[TypeDecl]) -> Value {
        self.default_with(types, None)
    }

    /// `default_in` that shares the names and shapes of `names` (in the same order as `types`).
    pub(crate) fn default_with(&self, types: &[TypeDecl], names: Option<&[ValueNames]>) -> Value {
        match self {
            Ty::Unit => Value::Unit,
            Ty::Int => Value::Int(0),
            Ty::Float => Value::Float(0.0),
            Ty::Fixed => Value::Fixed(Fixed::ZERO),
            Ty::Bool => Value::Bool(false),
            Ty::Char => Value::Char('\0'),
            Ty::Str => Value::Str(String::new().into()),
            Ty::Identity => Value::Identity(Shared::default()),
            Ty::List(_) => Value::List(ListData::new()),
            Ty::Map(..) => Value::Map(MapData::new()),
            Ty::Option(_) => Value::Option(OptionValue(None)),
            // Like the first variant of an `enum`
            Ty::Result(t, _) => Value::ok(t.default_with(types, names)),
            Ty::Tuple(ts) => {
                Value::tuple(ts.iter().map(|t| t.default_with(types, names)).collect())
            }
            // Variables of function types always have an initial value (the default is never used)
            Ty::Fn(..) | Ty::Label(..) | Ty::Param(_) | Ty::Dyn(_) | Ty::MutRef(_) => Value::Unit,
            // Handles of a flow that counts as cancelled and of a channel that counts as closed (never numbered so)
            Ty::Struct(n, _) if &n[..] == FIBER_TYPE => Value::Fiber(crate::value::FiberId::UNSET),
            Ty::Struct(n, _) if &n[..] == SENDER_TYPE => Value::Sender(crate::value::ChannelId(0)),
            Ty::Struct(n, _) if &n[..] == RECEIVER_TYPE => {
                Value::Receiver(crate::value::ChannelId(0))
            }
            Ty::Struct(n, args) | Ty::Enum(n, args) => {
                let Some(at) = crate::value::type_index(types, &n[..]) else {
                    return Value::Unit;
                };
                let shared = names.map(|ns| &ns[at]);
                match &*types[at].kind_with(args) {
                    TypeKind::Struct { fields } => {
                        let values = fields.iter().map(|(_, t)| t.default_with(types, names));
                        Value::Struct(Shared::new(match shared.and_then(|s| s.shape.clone()) {
                            Some(shape) => StructValue::new_typed(shape, values.collect()),
                            None => StructValue::from_pairs(
                                &n[..],
                                fields.iter().map(|(f, _)| f.as_ref()).zip(values),
                            ),
                        }))
                    }
                    TypeKind::Enum { variants } => match variants.first() {
                        Some(v) => {
                            let args = v
                                .args
                                .iter()
                                .map(|t| t.default_with(types, names))
                                .collect();
                            Value::Enum(Shared::new(match shared {
                                Some(s) => {
                                    EnumValue::new_typed(s.ty.clone(), s.variants[0].clone(), args)
                                        .with_names(s.variant_fields[0].clone())
                                }
                                None => EnumValue::new(&n[..], v.name.as_ref(), args).with_names(
                                    v.fields.as_ref().map(|fs| {
                                        fs.iter().map(|f| Shared::from(f.as_ref())).collect()
                                    }),
                                ),
                            }))
                        }
                        None => Value::Unit,
                    },
                }
            }
        }
    }

    /// The nesting depth (`list<int>` is 2, `int` is 1). For `struct`s and `enum`s, follows the declarations (`types`). A
    /// type met again while it is being followed (a recursive type) counts as 1.
    pub fn depth_in(&self, types: &[TypeDecl]) -> u32 {
        self.depth_in_with(types, &mut crate::base::hash::HashMap::default())
    }

    /// [`Ty::depth_in`], keeping the depths found that do not depend on where a type is reached from in `done`, for later
    /// calls with the same `types` (a `done` filled with other `types` gives wrong depths).
    pub(crate) fn depth_in_with(
        &self,
        types: &[TypeDecl],
        done: &mut crate::base::hash::HashMap<Ty, u32>,
    ) -> u32 {
        let mut walk = DepthWalk {
            types,
            path: Vec::new(),
            done,
        };
        walk.depth(self, 0).0
    }

    /// The user-defined types outside `list`, `map` and `Option` (see [`TypeDecl::default_deps`]).
    pub(crate) fn collect_direct(&self, out: &mut Vec<Ty>) {
        match self {
            Ty::Struct(..) | Ty::Enum(..) => out.push(self.clone()),
            // Its default is `Ok` of the default of `T` (like the first variant of an `enum`)
            Ty::Result(t, _) => t.collect_direct(out),
            Ty::Tuple(ts) => ts.iter().for_each(|t| t.collect_direct(out)),
            _ => {}
        }
    }

    /// Collects the names of user-defined types used by a type (also inside type arguments).
    pub(crate) fn collect_user<'a>(&'a self, out: &mut Vec<&'a str>) {
        if let Ty::Struct(n, _) | Ty::Enum(n, _) = self {
            out.push(n);
        }
        self.inner().for_each(|t| t.collect_user(out));
    }

    /// Collects the user-defined types used by a type, with their type arguments (also inside type arguments).
    pub(crate) fn collect_uses<'a>(&'a self, out: &mut Vec<&'a Ty>) {
        if let Ty::Struct(..) | Ty::Enum(..) = self {
            out.push(self);
        }
        self.inner().for_each(|t| t.collect_uses(out));
    }

    /// Whether the type can be a key of `map<K, V>` (section 4.3 of `spec/language/04-types/03-values.md`). `int`, `str`, `bool`,
    /// `Identity` (`{ id: str, name: str }`), and `struct`s and `enum`s whose fields (arguments) all have key types. `float`,
    /// `list`, `map` and `Option` cannot be keys. A type met again while it is being checked (a recursive type) counts as a
    /// key type; the other parts decide.
    pub fn is_key_in(&self, types: &[TypeDecl]) -> bool {
        !HoldsWalk::run_with(types, &Ty::not_key_here, true, self)
    }

    /// Whether the type itself, not its parts, keeps a type that holds it from being a key.
    fn not_key_here(&self) -> bool {
        match self {
            Ty::Unit
            | Ty::Int
            | Ty::Fixed
            | Ty::Str
            | Ty::Bool
            | Ty::Char
            | Ty::Identity
            | Ty::Tuple(_)
            | Ty::Param(_) => false,
            Ty::Struct(n, _) | Ty::Enum(n, _) => **n == *ITER_TYPE || is_handle_type(n),
            _ => true,
        }
    }
}

#[cfg(test)]
mod depth_tests;

#[cfg(test)]
mod holds_tests;
