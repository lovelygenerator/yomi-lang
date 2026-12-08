//! Types: `Ty`, the declarations of user types, type parameters and their constraints.

use super::*;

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
    /// A string.
    Str,
    /// The built-in `Identity` (`{ id: str, name: str }`).
    Identity,
    /// `list<T>`.
    List(Box<Ty>),
    /// `map<K, V>` (keys and values; iteration is in insertion order).
    Map(Box<Ty>, Box<Ty>),
    /// `Option<T>`.
    Option(Box<Ty>),
    /// `Result<T, E>`.
    Result(Box<Ty>, Box<Ty>),
    /// A `struct` declared by users. The name is `module.TypeName` (the declaration is a [`TypeDecl`]), followed by the
    /// type arguments (empty if the declaration has no type parameters).
    Struct(String, Vec<Ty>),
    /// An `enum` declared by users. The name is `module.TypeName` (the declaration is a [`TypeDecl`]), followed by the
    /// type arguments (empty if the declaration has no type parameters).
    Enum(String, Vec<Ty>),
    /// A tuple `(T, U, ...)` (2 to 12 elements).
    Tuple(Vec<Ty>),
    /// A function type `fn(parameter types, ...) -> return type`. Cannot be put into saves.
    Fn(Vec<Ty>, Box<Ty>),
    /// A value of any type that implements the trait (`dyn Describe`). The name is `module.Trait`. Only scripts use it (the
    /// host does not register it).
    Dyn(String),
    /// A type parameter (`T` in `fn first<T>(xs: list<T>)` and `struct Pair<A, B>`). Appears while scripts are checked,
    /// and in the fields and variants of a [`TypeDecl`] with type parameters.
    Param(String),
}

/// The fewest elements of a tuple.
pub const MIN_TUPLE: usize = 2;

/// The most elements of a tuple.
pub const MAX_TUPLE: usize = 12;

/// The maximum nesting depth of types (the depth following `list`, `Option`, `struct` fields and `enum` arguments; a
/// recursive part counts once).
pub const MAX_TYPE_DEPTH: u32 = 32;

/// The maximum nesting depth of values (a scalar is 1; a `list`, `map`, `Option`, `struct`, `enum` or function value is 1 +
/// the deepest value inside). The VM never holds a deeper value, so the recursion of drop, comparison and serialization
/// stays within the stack. Saved values deeper than this are treated as broken.
pub const MAX_VALUE_DEPTH: u32 = 64;

/// The declaration of a type declared by users.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeDecl {
    /// `module.TypeName`.
    pub name: String,
    /// The type parameters (`A` and `B` in `struct Pair<A, B>`). Their uses in `kind` are [`Ty::Param`]. Types registered by
    /// the host have none.
    pub params: Vec<TypeParam>,
    /// Contents.
    pub kind: TypeKind,
}

/// A type parameter of a declaration, with its constraints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeParam {
    /// The name (`T`).
    pub name: String,
    /// The constraints (`T: Ord + Key`), in the order written.
    pub constraints: Vec<Constraint>,
}

/// A constraint on a type parameter.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Constraint {
    /// Can be compared with `==` and `!=` (types without function types).
    Eq,
    /// Can be a sort key (`int`, `float`, `str`, `bool`). Includes [`Constraint::Eq`].
    Ord,
    /// Can be a key of a `map`. Includes [`Constraint::Eq`].
    Key,
    /// Implements the trait declared by a script (`module.Trait`).
    Trait(String),
}

impl Constraint {
    /// The name in scripts (`Eq`, `Ord`, `Key`, or `module.Trait`).
    pub fn name(&self) -> &str {
        match self {
            Constraint::Eq => "Eq",
            Constraint::Ord => "Ord",
            Constraint::Key => "Key",
            Constraint::Trait(name) => name,
        }
    }

    /// The constraint written as `name` in scripts.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "Eq" => Some(Constraint::Eq),
            "Ord" => Some(Constraint::Ord),
            "Key" => Some(Constraint::Key),
            _ => None,
        }
    }

    /// Whether a type parameter with this constraint also meets `other`.
    pub fn implies(&self, other: &Constraint) -> bool {
        self == other
            || (*other == Constraint::Eq && matches!(self, Constraint::Ord | Constraint::Key))
    }
}

impl TypeParam {
    /// Whether the parameter meets `c` (through one of its constraints).
    pub fn meets(&self, c: &Constraint) -> bool {
        self.constraints.iter().any(|own| own.implies(c))
    }

    /// The parameter as written in scripts (`T`, `T: Ord + Key`).
    pub fn text(&self) -> String {
        if self.constraints.is_empty() {
            return self.name.clone();
        }
        let cs: Vec<&str> = self.constraints.iter().map(|c| c.name()).collect();
        format!("{}: {}", self.name, cs.join(" + "))
    }
}

/// The contents of a type declaration.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeKind {
    /// A `struct`. Fields are in declaration order.
    Struct {
        /// Fields (name and type).
        fields: Vec<(String, Ty)>,
    },
    /// An `enum`. Variants are in declaration order.
    Enum {
        /// Variants.
        variants: Vec<VariantDecl>,
    },
}

/// The declaration of an `enum` variant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantDecl {
    /// The name of the variant.
    pub name: String,
    /// The argument types (empty if none).
    pub args: Vec<Ty>,
}

impl TypeDecl {
    /// A string describing the shape of the declaration (put into saves and compared with the script's declaration on load).
    pub fn signature(&self) -> String {
        let shape = self.shape();
        if self.params.is_empty() {
            return shape;
        }
        let ps: Vec<String> = self.params.iter().map(TypeParam::text).collect();
        let (kw, rest) = shape.split_once(' ').unwrap_or((&shape, ""));
        format!("{kw}<{}> {rest}", ps.join(", "))
    }

    /// The contents with the type parameters replaced by `args` (the contents as they are when the counts differ).
    pub fn kind_with(&self, args: &[Ty]) -> std::borrow::Cow<'_, TypeKind> {
        if self.params.is_empty() || self.params.len() != args.len() {
            return std::borrow::Cow::Borrowed(&self.kind);
        }
        let map: Vec<(&str, &Ty)> = self
            .params
            .iter()
            .map(|p| p.name.as_str())
            .zip(args)
            .collect();
        let put = |t: &Ty| t.put_params(&map);
        std::borrow::Cow::Owned(match &self.kind {
            TypeKind::Struct { fields } => TypeKind::Struct {
                fields: fields.iter().map(|(n, t)| (n.clone(), put(t))).collect(),
            },
            TypeKind::Enum { variants } => TypeKind::Enum {
                variants: variants
                    .iter()
                    .map(|v| VariantDecl {
                        name: v.name.clone(),
                        args: v.args.iter().map(put).collect(),
                    })
                    .collect(),
            },
        })
    }

    /// The type of the declaration with its own type parameters as the arguments (`Tree<T>` for `enum Tree<T>`).
    pub(crate) fn own_ty(&self) -> Ty {
        let args = self
            .params
            .iter()
            .map(|p| Ty::Param(p.name.clone()))
            .collect();
        match self.kind {
            TypeKind::Struct { .. } => Ty::Struct(self.name.clone(), args),
            TypeKind::Enum { .. } => Ty::Enum(self.name.clone(), args),
        }
    }

    fn shape(&self) -> String {
        match &self.kind {
            TypeKind::Struct { fields } => {
                let parts: Vec<String> = fields
                    .iter()
                    .map(|(n, t)| format!("{n}: {}", t.name()))
                    .collect();
                if parts.is_empty() {
                    "struct {}".to_string()
                } else {
                    format!("struct {{ {} }}", parts.join(", "))
                }
            }
            TypeKind::Enum { variants } => {
                let parts: Vec<String> = variants
                    .iter()
                    .map(|v| {
                        if v.args.is_empty() {
                            v.name.clone()
                        } else {
                            let a: Vec<String> = v.args.iter().map(Ty::name).collect();
                            format!("{}({})", v.name, a.join(", "))
                        }
                    })
                    .collect();
                format!("enum {{ {} }}", parts.join(", "))
            }
        }
    }

    /// The types whose default values the default value of this type with the arguments `args` needs: the types in the
    /// fields of a `struct`, or in the arguments of the first variant of an `enum`, outside `list`, `map` and `Option`
    /// (whose defaults are empty). A type that reaches itself through these cannot have a default value.
    pub(crate) fn default_deps(&self, args: &[Ty]) -> Vec<Ty> {
        let mut out = Vec::new();
        match &*self.kind_with(args) {
            TypeKind::Struct { fields } => {
                fields.iter().for_each(|(_, t)| t.collect_direct(&mut out))
            }
            TypeKind::Enum { variants } => {
                if let Some(v) = variants.first() {
                    v.args.iter().for_each(|t| t.collect_direct(&mut out));
                }
            }
        }
        out
    }

    pub(crate) fn used_types(&self) -> Vec<&str> {
        let mut out = Vec::new();
        match &self.kind {
            TypeKind::Struct { fields } => {
                fields.iter().for_each(|(_, t)| t.collect_user(&mut out))
            }
            TypeKind::Enum { variants } => variants
                .iter()
                .flat_map(|v| &v.args)
                .for_each(|t| t.collect_user(&mut out)),
        }
        out
    }
}

/// Finds a type declaration by name.
pub fn find_type<'a>(types: &'a [TypeDecl], name: &str) -> Option<&'a TypeDecl> {
    types.iter().find(|t| t.name == name)
}

/// The part of a type name without the module (`main::Chara` → `Chara`).
pub(crate) fn short_type_name(name: &str) -> &str {
    crate::base::ident::last_name(name)
}

impl Ty {
    /// The name of a type in scripts (`int`, `list<str>`, `Option<Identity>`, `main::Pair<int, str>`, and so on).
    pub fn name(&self) -> String {
        match self {
            Ty::Unit => "()".to_string(),
            Ty::Int => "int".to_string(),
            Ty::Float => "float".to_string(),
            Ty::Fixed => "fixed".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::Str => "str".to_string(),
            Ty::Identity => "Identity".to_string(),
            Ty::List(t) => format!("list<{}>", t.name()),
            Ty::Map(k, v) => format!("map<{}, {}>", k.name(), v.name()),
            Ty::Option(t) => format!("Option<{}>", t.name()),
            Ty::Result(t, e) => format!("Result<{}, {}>", t.name(), e.name()),
            Ty::Tuple(ts) => {
                let a: Vec<String> = ts.iter().map(Ty::name).collect();
                format!("({})", a.join(", "))
            }
            Ty::Struct(n, args) | Ty::Enum(n, args) if !args.is_empty() => {
                let a: Vec<String> = args.iter().map(Ty::name).collect();
                format!("{n}<{}>", a.join(", "))
            }
            Ty::Struct(n, _) | Ty::Enum(n, _) | Ty::Param(n) => n.clone(),
            Ty::Dyn(n) => format!("dyn {n}"),
            Ty::Fn(params, ret) => {
                let ps: Vec<String> = params.iter().map(Ty::name).collect();
                format!("fn({}) -> {}", ps.join(", "), ret.name())
            }
        }
    }

    /// The types directly inside (type arguments, element, key and value types, parameter and return types).
    fn inner(&self) -> Vec<&Ty> {
        match self {
            Ty::List(t) | Ty::Option(t) => vec![t],
            Ty::Map(k, v) | Ty::Result(k, v) => vec![k, v],
            Ty::Struct(_, args) | Ty::Enum(_, args) | Ty::Tuple(args) => args.iter().collect(),
            Ty::Fn(ps, r) => ps.iter().chain(std::iter::once(&**r)).collect(),
            _ => Vec::new(),
        }
    }

    /// The type with the type parameters in `map` replaced (the others are left as they are).
    pub(crate) fn put_params(&self, map: &[(&str, &Ty)]) -> Ty {
        let put = |t: &Ty| t.put_params(map);
        match self {
            Ty::Param(n) => map
                .iter()
                .find(|(p, _)| p == n)
                .map_or_else(|| self.clone(), |(_, t)| (*t).clone()),
            Ty::List(t) => Ty::List(Box::new(put(t))),
            Ty::Option(t) => Ty::Option(Box::new(put(t))),
            Ty::Map(k, v) => Ty::Map(Box::new(put(k)), Box::new(put(v))),
            Ty::Result(k, v) => Ty::Result(Box::new(put(k)), Box::new(put(v))),
            Ty::Struct(n, a) => Ty::Struct(n.clone(), a.iter().map(put).collect()),
            Ty::Enum(n, a) => Ty::Enum(n.clone(), a.iter().map(put).collect()),
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(put).collect()),
            Ty::Fn(ps, r) => Ty::Fn(ps.iter().map(put).collect(), Box::new(put(r))),
            other => other.clone(),
        }
    }

    /// The field types of a `struct`, or the argument types of all variants of an `enum`, with the type arguments put in.
    fn parts_in(&self, types: &[TypeDecl]) -> Vec<Ty> {
        let (Ty::Struct(n, args) | Ty::Enum(n, args)) = self else {
            return Vec::new();
        };
        match find_type(types, n).map(|d| d.kind_with(args)).as_deref() {
            Some(TypeKind::Struct { fields }) => fields.iter().map(|(_, t)| t.clone()).collect(),
            Some(TypeKind::Enum { variants }) => variants
                .iter()
                .flat_map(|v| v.args.iter().cloned())
                .collect(),
            None => Vec::new(),
        }
    }

    /// Whether it contains a function type (also looks inside `list`, `map`, `Option` and type arguments). Function values
    /// cannot be put into saves, so variables of a type for which this is true cannot be held across stop points. The
    /// fields of `struct`s and `enum`s cannot have function types.
    pub fn contains_fn(&self) -> bool {
        matches!(self, Ty::Fn(..)) || self.inner().iter().any(|t| t.contains_fn())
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
        matches!(self, Ty::Param(n) if n == name)
            || self.inner().iter().any(|t| t.mentions_param(name))
    }

    /// Whether it contains a type parameter.
    pub(crate) fn contains_param(&self) -> bool {
        matches!(self, Ty::Param(_)) || self.inner().iter().any(|t| t.contains_param())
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
            Ty::Fn(..) => false,
            _ => self
                .inner()
                .iter()
                .any(|t| t.reaches_cycle(types, path, done)),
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
            Ty::Str => Value::Str(String::new().into()),
            Ty::Identity => Value::Identity(Arc::default()),
            Ty::List(_) => Value::List(ListData::new()),
            Ty::Map(..) => Value::Map(MapData::new()),
            Ty::Option(_) => Value::Option(None),
            // Like the first variant of an `enum`
            Ty::Result(t, _) => Value::Result(Box::new(Ok(t.default_with(types, names)))),
            Ty::Tuple(ts) => {
                Value::tuple(ts.iter().map(|t| t.default_with(types, names)).collect())
            }
            // Variables of function types always have an initial value (the default is never used)
            Ty::Fn(..) | Ty::Param(_) | Ty::Dyn(_) => Value::Unit,
            Ty::Struct(n, args) | Ty::Enum(n, args) => {
                let Some(at) = types.iter().position(|t| t.name == *n) else {
                    return Value::Unit;
                };
                let shared = names.map(|ns| &ns[at]);
                match &*types[at].kind_with(args) {
                    TypeKind::Struct { fields } => {
                        let values = fields.iter().map(|(_, t)| t.default_with(types, names));
                        Value::Struct(Arc::new(match shared.and_then(|s| s.shape.clone()) {
                            Some(shape) => StructValue::new_typed(shape, values.collect()),
                            None => StructValue::from_pairs(
                                n.as_str(),
                                fields.iter().map(|(f, _)| f.as_str()).zip(values),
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
                            Value::Enum(Arc::new(match shared {
                                Some(s) => {
                                    EnumValue::new_typed(s.ty.clone(), s.variants[0].clone(), args)
                                }
                                None => EnumValue::new(n.as_str(), v.name.as_str(), args),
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
        self.depth_rec(types, 0, &mut Vec::new())
    }

    /// Counts the nesting depth of a type. `from` is the current depth, `path` the types being followed. Stops when the
    /// limit is exceeded.
    fn depth_rec(&self, types: &[TypeDecl], from: u32, path: &mut Vec<Ty>) -> u32 {
        if from > MAX_TYPE_DEPTH {
            return from;
        }
        match self {
            Ty::Struct(..) | Ty::Enum(..) => {
                if path.contains(self) {
                    return 1;
                }
                path.push(self.clone());
                let inner = self
                    .parts_in(types)
                    .iter()
                    .map(|t| t.depth_rec(types, from + 1, path))
                    .max()
                    .unwrap_or(0);
                path.pop();
                1 + inner
            }
            Ty::List(_)
            | Ty::Option(_)
            | Ty::Map(..)
            | Ty::Result(..)
            | Ty::Tuple(_)
            | Ty::Fn(..) => {
                1 + self
                    .inner()
                    .iter()
                    .map(|t| t.depth_rec(types, from + 1, path))
                    .max()
                    .unwrap_or(0)
            }
            _ => 1,
        }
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
        self.inner().iter().for_each(|t| t.collect_user(out));
    }

    /// Collects the user-defined types used by a type, with their type arguments (also inside type arguments).
    pub(crate) fn collect_uses<'a>(&'a self, out: &mut Vec<&'a Ty>) {
        if let Ty::Struct(..) | Ty::Enum(..) = self {
            out.push(self);
        }
        self.inner().iter().for_each(|t| t.collect_uses(out));
    }

    /// Whether the type can be a key of `map<K, V>` (section 3.1 of `spec/language/03-statements/`). `int`, `str`, `bool`,
    /// `Identity` (`{ id: str, name: str }`), and `struct`s and `enum`s whose fields (arguments) all have key types. `float`,
    /// `list`, `map` and `Option` cannot be keys.
    pub fn is_key_in(&self, types: &[TypeDecl]) -> bool {
        self.key_rec(types, 0, &mut Vec::new())
    }

    /// Checks whether the type can be a key of a `map`. A type met again while it is being checked (a recursive type)
    /// counts as a key type; the other parts decide.
    fn key_rec(&self, types: &[TypeDecl], from: u32, path: &mut Vec<Ty>) -> bool {
        if from > MAX_TYPE_DEPTH {
            return false;
        }
        match self {
            Ty::Int | Ty::Fixed | Ty::Str | Ty::Bool | Ty::Identity => true,
            Ty::Tuple(ts) => ts.iter().all(|t| t.key_rec(types, from + 1, path)),
            Ty::Struct(n, _) | Ty::Enum(n, _) => {
                if path.contains(self) {
                    return true;
                }
                if find_type(types, n).is_none() {
                    return false;
                }
                path.push(self.clone());
                let ok = self
                    .parts_in(types)
                    .iter()
                    .all(|t| t.key_rec(types, from + 1, path));
                path.pop();
                ok
            }
            _ => false,
        }
    }
}
