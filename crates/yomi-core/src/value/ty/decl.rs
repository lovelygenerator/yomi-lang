//! Declarations of user types: their fields and variants, type parameters and constraints.

use super::*;

/// The declaration of a type declared by users.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TypeDecl {
    /// `module.TypeName`.
    pub(crate) name: Shared<str>,
    /// The type parameters (`A` and `B` in `struct Pair<A, B>`). Their uses in `kind` are [`Ty::Param`]. Types registered by
    /// the host have none, except those registered with `PackageReg::ty_with_params` (whose fields do not use them).
    pub(crate) params: Vec<TypeParam>,
    /// Contents.
    pub(crate) kind: TypeKind,
    /// Old names and default values of fields, for reading values saved under an older shape.
    #[serde(default)]
    pub(crate) evolution: crate::value::evolution::Evolution,
    /// The associated types of type parameters used in `kind` (`B::Item` in `struct Holder<B: Bag> { last:
    /// Option<B::Item> }`). Their uses in `kind` are [`Ty::Param`] with their names. They are not type arguments: each
    /// is decided by the type given to its parameter.
    #[serde(default)]
    pub(crate) projections: Vec<Projection>,
}

/// An associated type of a type parameter of a declaration (`B::Item`), decided by the type given to the parameter.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Projection {
    /// The name (`B::Item`) and the bounds of the associated type.
    pub(crate) param: TypeParam,
    /// What it is the associated type of: an index into the type parameters, then into the projections before it
    /// (`B::Item::Key` is of `B::Item`).
    pub(crate) owner: u32,
    /// The types that the `impl`s give it, one per type implementing the trait.
    pub(crate) entries: Vec<ProjectionEntry>,
}

/// One `impl`'s associated type: for a type of the form `target` (with the type parameters `vars` of the `impl`), the
/// type `ty` (`impl<T> Bag for Boxed<T> { type Item = T }` is `Boxed<T>` to `T`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ProjectionEntry {
    pub(crate) vars: Vec<Shared<str>>,
    pub(crate) target: Ty,
    pub(crate) ty: Ty,
}

impl Projection {
    /// The associated type for the owner's type `owner`: a type parameter's own (`U::Item`), or the one an entry gives.
    /// `None` if no entry fits (the type parameter is left in place).
    pub(crate) fn resolve(&self, owner: &Ty, owner_name: &str) -> Option<Ty> {
        let item = self.param.name.strip_prefix(owner_name)?;
        if let Ty::Param(u) = owner {
            return Some(Ty::Param(alloc::format!("{u}{item}").into()));
        }
        self.entries.iter().find_map(|e| {
            let mut got: Vec<(Shared<str>, Ty)> = Vec::new();
            matches_pattern(&e.target, &e.vars, owner, &mut got).then(|| {
                let map: Vec<(&str, &Ty)> = got.iter().map(|(n, t)| (n.as_ref(), t)).collect();
                e.ty.put_params(&map)
            })
        })
    }
}

/// Whether `t` has the form `pattern`, whose type parameters `vars` stand for any type (bound in `got`).
pub(super) fn matches_pattern(
    pattern: &Ty,
    vars: &[Shared<str>],
    t: &Ty,
    got: &mut Vec<(Shared<str>, Ty)>,
) -> bool {
    let all = |ps: &[Ty], ts: &[Ty], got: &mut Vec<(Shared<str>, Ty)>| {
        ps.len() == ts.len()
            && ps
                .iter()
                .zip(ts)
                .all(|(p, t)| matches_pattern(p, vars, t, got))
    };
    match (pattern, t) {
        (Ty::Param(n), _) if vars.contains(n) => match got.iter().find(|(m, _)| m == n) {
            Some((_, old)) => old == t,
            None => {
                got.push((n.clone(), t.clone()));
                true
            }
        },
        (Ty::List(p), Ty::List(t)) | (Ty::Option(p), Ty::Option(t)) => {
            matches_pattern(p, vars, t, got)
        }
        (Ty::Map(a, b), Ty::Map(c, d)) | (Ty::Result(a, b), Ty::Result(c, d)) => {
            matches_pattern(a, vars, c, got) && matches_pattern(b, vars, d, got)
        }
        (Ty::Struct(a, ps), Ty::Struct(b, ts)) | (Ty::Enum(a, ps), Ty::Enum(b, ts)) => {
            a == b && all(ps, ts, got)
        }
        (Ty::Tuple(ps), Ty::Tuple(ts)) => all(ps, ts, got),
        (Ty::Fn(ps, p), Ty::Fn(ts, t)) | (Ty::Label(ps, p), Ty::Label(ts, t)) => {
            all(ps, ts, got) && matches_pattern(p, vars, t, got)
        }
        _ => pattern == t,
    }
}

/// A type parameter of a declaration, with its constraints.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TypeParam {
    /// The name (`T`).
    pub(crate) name: Shared<str>,
    /// The constraints (`T: Ord + Key`), in the order written.
    pub(crate) constraints: Vec<Constraint>,
}

/// A constraint on a type parameter.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Constraint {
    /// Can be compared with `==` and `!=` (types without function types).
    Eq,
    /// Can be a sort key (`int`, `float`, `str`, `bool`). Includes [`Constraint::Eq`].
    Ord,
    /// Can be a key of a `map`. Includes [`Constraint::Eq`].
    Key,
    /// Can be written as JSON and read back (`spec/packages/json.md`): numbers, `bool`, `str`, and `list`, tuples,
    /// `Option`, `Result`, `map` with `str` or `int` keys, `struct`s and `enum`s made of them, without private fields.
    Serializable,
    /// Implements the trait declared by a script (`module.Trait`).
    Trait(String),
    /// Has the operator of an operator trait (`Add<Rhs, Output = T>`): `rhs` is the right-hand side (`None` for the unary
    /// `Neg`, `Not` and `Pos`), `output` the result.
    Op {
        /// The trait (`Add`, …, `Pos`).
        name: String,
        /// The type of the right-hand side.
        rhs: Option<Ty>,
        /// The type of the result.
        output: Ty,
    },
    /// Implements the trait `trait_name` with the associated type `name` being `ty` (`T: Iterator<Item = int>`; the
    /// trait itself is another constraint).
    Assoc {
        /// The trait (`module.Trait`) that declares the associated type.
        trait_name: String,
        /// The associated type (`Item`).
        name: String,
        /// The type it must be.
        ty: Ty,
    },
}

impl Constraint {
    /// The name in scripts (`Eq`, `Ord`, `Key`, `Serializable`, or `module.Trait`).
    pub fn name(&self) -> &str {
        match self {
            Constraint::Eq => "Eq",
            Constraint::Ord => "Ord",
            Constraint::Key => "Key",
            Constraint::Serializable => "Serializable",
            Constraint::Trait(name)
            | Constraint::Op { name, .. }
            | Constraint::Assoc {
                trait_name: name, ..
            } => name,
        }
    }

    /// The built-in constraint that Rust's trait name `name` stands for (`PartialEq` is `Eq`, `PartialOrd` is `Ord`,
    /// `Hash` is `Key`).
    pub fn std_alias(name: &str) -> Option<&'static str> {
        match name {
            "PartialEq" => Some("Eq"),
            "PartialOrd" => Some("Ord"),
            "Hash" => Some("Key"),
            _ => None,
        }
    }

    /// The constraint written as `name` in scripts.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "Eq" => Some(Constraint::Eq),
            "Ord" => Some(Constraint::Ord),
            "Key" => Some(Constraint::Key),
            "Serializable" => Some(Constraint::Serializable),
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
    /// A type parameter `name` with its constraints.
    pub fn new(name: impl Into<Shared<str>>, constraints: Vec<Constraint>) -> TypeParam {
        TypeParam {
            name: name.into(),
            constraints,
        }
    }

    /// The name (`T`).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The constraints (`T: Ord + Key`), in the order written.
    pub fn constraints(&self) -> &[Constraint] {
        &self.constraints
    }

    /// Whether the parameter meets `c` (through one of its constraints).
    pub fn meets(&self, c: &Constraint) -> bool {
        self.constraints.iter().any(|own| own.implies(c))
    }

    /// The parameter as written in scripts (`T`, `T: Ord + Key`).
    pub fn text(&self) -> String {
        if self.constraints.is_empty() {
            return self.name.to_string();
        }
        let cs: Vec<&str> = self.constraints.iter().map(|c| c.name()).collect();
        format!("{}: {}", self.name, cs.join(" + "))
    }
}

/// The contents of a type declaration.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TypeKind {
    /// A `struct`. Fields are in declaration order.
    Struct {
        /// Fields (name and type).
        fields: Vec<(Shared<str>, Ty)>,
    },
    /// An `enum`. Variants are in declaration order.
    Enum {
        /// Variants.
        variants: Vec<VariantDecl>,
    },
}

impl TypeKind {
    /// The types of the fields of a `struct`, or the argument types of all variants of an `enum`, in declaration order.
    pub(crate) fn field_types(&self) -> impl Iterator<Item = &Ty> {
        let (fields, variants): (&[(Shared<str>, Ty)], &[VariantDecl]) = match self {
            TypeKind::Struct { fields } => (fields, &[]),
            TypeKind::Enum { variants } => (&[], variants),
        };
        fields
            .iter()
            .map(|(_, t)| t)
            .chain(variants.iter().flat_map(|v| &v.args))
    }
}

/// The declaration of an `enum` variant.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VariantDecl {
    /// The name of the variant.
    pub(crate) name: Shared<str>,
    /// The argument types (empty if none). For a variant with named fields, the field types in declaration order.
    pub(crate) args: Vec<Ty>,
    /// The field names of a variant written with `{ name: type, … }` (in declaration order; `None` for a variant with
    /// positional arguments or none).
    #[serde(default)]
    pub(crate) fields: Option<Vec<Shared<str>>>,
}

impl VariantDecl {
    /// The name of the variant.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The argument types (empty if none). For a variant with named fields, the field types in declaration order.
    pub fn args(&self) -> &[Ty] {
        &self.args
    }

    /// The field names of a variant with named fields (in declaration order), or `None`.
    pub fn field_names(&self) -> Option<&[Shared<str>]> {
        self.fields.as_deref()
    }

    /// A variant with positional arguments (`name(type, …)`, or none).
    pub fn positional(name: impl Into<Shared<str>>, args: Vec<Ty>) -> VariantDecl {
        VariantDecl {
            name: name.into(),
            args,
            fields: None,
        }
    }

    /// A variant with named fields (`name { field: type, … }`).
    pub fn named(name: impl Into<Shared<str>>, fields: Vec<(Shared<str>, Ty)>) -> VariantDecl {
        let (names, args) = fields.into_iter().unzip();
        VariantDecl {
            name: name.into(),
            args,
            fields: Some(names),
        }
    }

    /// The shape as written in a declaration (`Move { x: int }`, `Gold(int)`, `Quit`).
    fn shape(&self) -> String {
        match &self.fields {
            Some(names) if names.is_empty() => format!("{} {{}}", self.name),
            Some(names) => {
                let a: Vec<String> = names
                    .iter()
                    .zip(&self.args)
                    .map(|(n, t)| format!("{n}: {}", t.name()))
                    .collect();
                format!("{} {{ {} }}", self.name, a.join(", "))
            }
            None if self.args.is_empty() => self.name.to_string(),
            None => {
                let a: Vec<String> = self.args.iter().map(Ty::name).collect();
                format!("{}({})", self.name, a.join(", "))
            }
        }
    }
}

impl TypeDecl {
    /// A declaration of the type `name` (`module::TypeName`) with its type parameters and contents.
    pub fn new(name: impl Into<Shared<str>>, params: Vec<TypeParam>, kind: TypeKind) -> TypeDecl {
        TypeDecl {
            name: name.into(),
            params,
            kind,
            evolution: Default::default(),
            projections: Vec::new(),
        }
    }

    /// `module::TypeName`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The type parameters (`A` and `B` in `struct Pair<A, B>`). Their uses in [`TypeDecl::kind`] are [`Ty::Param`].
    pub fn params(&self) -> &[TypeParam] {
        &self.params
    }

    /// The contents.
    pub fn kind(&self) -> &TypeKind {
        &self.kind
    }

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
    pub fn kind_with(&self, args: &[Ty]) -> alloc::borrow::Cow<'_, TypeKind> {
        if self.params.is_empty() || self.params.len() != args.len() {
            return alloc::borrow::Cow::Borrowed(&self.kind);
        }
        // The associated types (`B::Item`) follow from the arguments
        let decided = self.projected(args);
        let map: Vec<(&str, &Ty)> = self
            .params
            .iter()
            .map(|p| p.name.as_ref())
            .zip(args)
            .chain(
                self.projections
                    .iter()
                    .zip(&decided)
                    .filter_map(|(p, t)| Some((p.param.name.as_ref(), t.as_ref()?))),
            )
            .collect();
        let put = |t: &Ty| t.put_params(&map);
        alloc::borrow::Cow::Owned(match &self.kind {
            TypeKind::Struct { fields } => TypeKind::Struct {
                fields: fields.iter().map(|(n, t)| (n.clone(), put(t))).collect(),
            },
            TypeKind::Enum { variants } => TypeKind::Enum {
                variants: variants
                    .iter()
                    .map(|v| VariantDecl {
                        name: v.name.clone(),
                        args: v.args.iter().map(put).collect(),
                        fields: v.fields.clone(),
                    })
                    .collect(),
            },
        })
    }

    /// The types of the associated types of the parameters (`B::Item`) for the type arguments `args` (`None` for one
    /// that no `impl` gives).
    pub(crate) fn projected(&self, args: &[Ty]) -> Vec<Option<Ty>> {
        let mut out: Vec<Option<Ty>> = Vec::with_capacity(self.projections.len());
        for p in &self.projections {
            let o = p.owner as usize;
            let (owner, name) = match self.params.get(o) {
                Some(tp) => (args.get(o).cloned(), tp.name.clone()),
                None => {
                    let i = o - self.params.len();
                    (
                        out.get(i).cloned().flatten(),
                        self.projections[i].param.name.clone(),
                    )
                }
            };
            out.push(owner.and_then(|t| p.resolve(&t, &name)));
        }
        out
    }

    /// The type of the declaration with its own type parameters as the arguments (`Tree<T>` for `enum Tree<T>`).
    pub(crate) fn own_ty(&self) -> Ty {
        self.ty_with(
            self.params
                .iter()
                .map(|p| Ty::Param(p.name.clone()))
                .collect(),
        )
    }

    /// The type of the declaration with the type arguments `args`.
    pub(crate) fn ty_with(&self, args: Shared<[Ty]>) -> Ty {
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
                let parts: Vec<String> = variants.iter().map(VariantDecl::shape).collect();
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
        self.kind
            .field_types()
            .for_each(|t| t.collect_user(&mut out));
        out
    }
}

/// Finds a type declaration by name.
pub fn find_type<'a>(types: &'a [TypeDecl], name: &str) -> Option<&'a TypeDecl> {
    types.iter().find(|t| *t.name == *name)
}

/// Every value of `ty`, when they can be listed: both of `bool`, and the variants of an `enum` whose variants carry no data.
/// `find` finds the declaration of a type by name.
pub(crate) fn values_of<'a>(
    ty: &Ty,
    find: impl FnOnce(&str) -> Option<&'a TypeDecl>,
) -> Option<Vec<Value>> {
    match ty {
        Ty::Unit => Some(vec![Value::Unit]),
        Ty::Bool => Some(vec![Value::Bool(true), Value::Bool(false)]),
        Ty::Enum(name, _) => {
            let TypeKind::Enum { variants } = find(name)?.kind() else {
                return None;
            };
            let value = |v: &VariantDecl| {
                let value = EnumValue::new(&name[..], v.name(), Vec::new());
                v.args().is_empty().then(|| Value::Enum(Shared::new(value)))
            };
            variants.iter().map(value).collect()
        }
        _ => None,
    }
}

/// The index of the type declaration named `name`.
pub(crate) fn type_index(types: &[TypeDecl], name: &str) -> Option<usize> {
    types.iter().position(|t| *t.name == *name)
}

/// The current declaration of the type that a save or a frozen schema calls `name` (with the shape `signature`): the type
/// with that name, or the one that has it as an old name.
///
/// A type of the scripts that a package has too is `crate::gfx::Shape` ([`SCRIPT_CRATE`](crate::base::ident::SCRIPT_CRATE)),
/// but it was `gfx::Shape` before the package had it. Unless `saved` has a declaration of the new name as well, `name` is
/// the scripts' type, except when the host declared it (`host`) or only the package's type has its shape.
pub(crate) fn current_type<'t>(
    types: &'t [TypeDecl],
    (name, host): (&str, bool),
    signature: impl Fn() -> String,
    saved: impl Fn(&str) -> bool,
) -> Option<&'t TypeDecl> {
    if let Some(t) = types.iter().find(|t| t.aliases().contains(&name)) {
        return Some(t);
    }
    let same = find_type(types, name);
    let own = crate::base::ident::join(crate::base::ident::SCRIPT_CRATE, name);
    match find_type(types, &own) {
        Some(o) if !host && !saved(&own) => {
            let shape = signature();
            let package =
                same.is_some_and(|t| t.signature() == shape && plain_signature(o) != shape);
            if package { same } else { Some(o) }
        }
        _ => same,
    }
}

/// The signature of a declaration with the names its types had before a package had types of those names.
pub(crate) fn plain_signature(t: &TypeDecl) -> String {
    t.signature().replace("crate::", "")
}

/// The part of a type name without the module (`main::Chara` → `Chara`).
pub(crate) fn short_type_name(name: &str) -> &str {
    crate::base::ident::last_name(name)
}

/// `t` with the type parameters of `d` replaced by `args`.
pub(crate) fn subst(t: &Ty, d: &TypeDecl, args: &[Ty]) -> Ty {
    let all = |ts: &[Ty]| -> Shared<[Ty]> { ts.iter().map(|x| subst(x, d, args)).collect() };
    let one = |x: &Ty| Shared::new(subst(x, d, args));
    match t {
        Ty::Param(p) => d
            .params
            .iter()
            .position(|q| *q.name == **p)
            .and_then(|k| args.get(k).cloned())
            .unwrap_or_else(|| t.clone()),
        Ty::List(x) => Ty::List(one(x)),
        Ty::Option(x) => Ty::Option(one(x)),
        Ty::Map(k, v) => Ty::Map(one(k), one(v)),
        Ty::Result(k, v) => Ty::Result(one(k), one(v)),
        Ty::Tuple(ts) => Ty::Tuple(all(ts)),
        Ty::Struct(n, ts) => Ty::Struct(n.clone(), all(ts)),
        Ty::Enum(n, ts) => Ty::Enum(n.clone(), all(ts)),
        Ty::Fn(ps, r) => Ty::Fn(all(ps), one(r)),
        Ty::Label(ps, r) => Ty::Label(all(ps), one(r)),
        Ty::MutRef(x) => Ty::MutRef(one(x)),
        other => other.clone(),
    }
}
