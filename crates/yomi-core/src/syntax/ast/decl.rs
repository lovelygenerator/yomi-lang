//! The syntax tree of declarations: variables, labels, types, traits, imports and modules.

use super::*;

/// The declaration of a module variable (`save var` and `persistent var`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VarDecl {
    pub name: String,
    pub ty: TyName,
    pub init: Expr,
    /// Whether it is a `persistent var` (false means `save var`).
    pub persistent: bool,
    pub pos: Pos,
}

/// A parameter of a label.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Param {
    pub name: String,
    pub pos: Pos,
    /// Where `&mut` is, for a parameter that rewrites the caller's place (`p: &mut T`).
    pub mut_ref: Option<Pos>,
    /// Where `mut` is, for a parameter the body can rewrite (`mut n: int`, `mut self`).
    pub mutable: Option<Pos>,
    /// Where `&` is, written before the type (`name: &str`) or `self` (`&self`): the same as the value (kept for the
    /// formatter).
    pub amp: Option<Pos>,
    pub ty: TyName,
    /// The default value (`= constant`).
    pub default: Option<Expr>,
}

/// The declaration of a label (`fn` declarations have the same form).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LabelDecl {
    pub name: String,
    /// The type parameters of a `fn` (`fn f<T>(…)`).
    pub type_params: Vec<TypeParamAst>,
    pub params: Vec<Param>,
    /// The return type (`-> type`).
    pub ret: Option<TyName>,
    /// `yields` / `yields(type, …)`: the label takes a block that `yield` runs with values of these types.
    pub yields: Option<Vec<TyName>>,
    pub body: Vec<Stmt>,
    pub pos: Pos,
    /// Where `infix` is, for an `infix fn`.
    pub infix: Option<Pos>,
    /// Where `const` is, for a `const fn`.
    pub const_fn: Option<Pos>,
}

/// A type parameter with its constraints (`T: Ord + Key`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypeParamAst {
    pub name: String,
    pub pos: Pos,
    pub constraints: Vec<(crate::value::Constraint, Pos)>,
    /// For the operator traits among `constraints` (by index): the right-hand side and `Output` written in `<…>`.
    pub op_args: Vec<OpArgsAst>,
    /// For the traits with type parameters among `constraints` (by index): the type arguments written in `<…>`.
    pub trait_args: Vec<(usize, Vec<TyName>)>,
    /// The type used when a call decides no type for it (`T: Real = float`). Only a `fn` has one.
    pub default: Option<TyName>,
}

/// `<Rhs, Output = T>` written after an operator trait in a constraint.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OpArgsAst {
    pub index: usize,
    pub rhs: Option<TyName>,
    pub output: Option<TyName>,
}

/// A `trait` declaration.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TraitDecl {
    pub name: String,
    pub pos: Pos,
    /// The type parameters (`trait Convert<T>`).
    pub type_params: Vec<(String, Pos)>,
    /// The type parameters with their constraints (`trait Fill<T: Make>`, `where T: Make`), in the same order.
    pub bounds: Vec<TypeParamAst>,
    pub methods: Vec<MethodAst>,
    /// The supertraits (`trait Shape: Display + Named`), as the constraints of a type parameter `Self`.
    pub supers: Option<TypeParamAst>,
    /// The associated types (`type Item;`).
    pub assoc_types: Vec<AssocTypeAst>,
}

/// `type Item: Bound;` in a trait. The bounds are those of a type parameter `Self::Item`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AssocTypeAst {
    pub name: String,
    pub pos: Pos,
    pub bounds: TypeParamAst,
}

/// A method of a `trait` or `impl`. The body, if any, is a `fn` of the module (`fns[body]`) whose first parameter is
/// `self`; the parameters here leave `self` out.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MethodAst {
    pub name: String,
    pub pos: Pos,
    /// Whether the first parameter is `self` (an associated `fn` is called as `Type::name()`).
    pub has_self: bool,
    /// The method's own type parameters (`fn wrap<T: Display>(&self, x: T)`).
    pub type_params: Vec<TypeParamAst>,
    /// Where `&mut` is, for `&mut self`.
    pub self_mut: Option<Pos>,
    /// Where `mut` is, for `mut self`.
    pub self_mutable: Option<Pos>,
    pub params: Vec<Param>,
    pub ret: Option<TyName>,
    pub body: Option<usize>,
    /// An associated constant (`const MAX: int = 10`): a `fn` without parameters whose value `Type::MAX` reads.
    pub is_const: bool,
}

/// An `impl Trait for Type` declaration.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ImplDecl {
    pub pos: Pos,
    pub type_params: Vec<TypeParamAst>,
    /// The trait as written (`Describe`, `quest::Describe`).
    pub trait_name: String,
    pub trait_pos: Pos,
    /// The type in `<…>` after the trait (the right-hand side of an operator trait: `impl Mul<float> for Vec2`).
    pub trait_arg: Option<TyName>,
    /// All the types in `<…>` after the trait (the type arguments of a trait with type parameters).
    pub trait_args: Vec<TyName>,
    pub target: TyName,
    pub methods: Vec<MethodAst>,
    /// `type Output = T` in the body (the result type of an operator trait), with the position of `type`.
    pub outputs: Vec<(String, TyName, Pos)>,
    /// `by self.field`: the trait's methods not written in the body call the field's (delegation), with the position
    /// of `by`.
    pub by: Option<(String, Pos)>,
    /// With `by`: the trait's methods that could not be passed on, with why (the `reason` of `cannot_delegate`).
    pub blocked: Vec<(String, &'static str)>,
}

/// An inherent `impl Type { … }` (no trait).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InherentImplDecl {
    pub pos: Pos,
    pub type_params: Vec<TypeParamAst>,
    pub target: TyName,
    pub fns: Vec<InherentFnAst>,
    /// Associated constants (`const NAME: type = value`), with where `pub` would go for the private ones (written without
    /// `pub`).
    pub consts: Vec<(ConstDecl, Option<Pos>, Option<VisScope>)>,
}

/// The scope of `pub(crate)`, `pub(super)`, `pub(self)` and `pub(in path)` (a declaration written with it is private
/// outside that scope).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VisScope {
    Crate,
    Super,
    SelfModule,
    /// `pub(in path)`: the segments of the path (starting with `crate`, `self` or `super`).
    In(Vec<String>),
}

impl VisScope {
    /// The visibility as written in the canonical form (`pub(crate)`, `pub(in crate::story)`).
    #[cfg(feature = "fmt")]
    pub(crate) fn text(&self) -> String {
        match self {
            VisScope::Crate => "pub(crate)".to_string(),
            VisScope::Super => "pub(super)".to_string(),
            VisScope::SelfModule => "pub(self)".to_string(),
            VisScope::In(path) => format!("pub(in {})", path.join("::")),
        }
    }

    /// The visibility written before a declaration: `pub` for none.
    #[cfg(feature = "fmt")]
    pub(crate) fn text_of(scope: Option<&VisScope>) -> String {
        scope.map_or_else(|| "pub".to_string(), VisScope::text)
    }
}

/// A `fn` of an inherent `impl`. Its body is the `fn` of the module `fns[body]` (named `Type.name`, which scripts cannot
/// write); a method's first parameter there is `self`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct InherentFnAst {
    pub name: String,
    pub pos: Pos,
    /// Where `pub` would go, when the `fn` is private (written without `pub`, or with `pub(…)`).
    pub private: Option<Pos>,
    /// The scope of `pub(…)`.
    pub scope: Option<VisScope>,
    pub has_self: bool,
    pub body: usize,
}

/// A `struct` / `enum` declaration.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypeDeclAst {
    pub name: String,
    pub pos: Pos,
    pub type_params: Vec<TypeParamAst>,
    pub kind: TypeDeclKind,
    /// The private fields (written without `pub`), with where `pub` would go.
    pub private_fields: Vec<(String, Pos)>,
    /// The fields written with `pub(…)` (also in `private_fields`), with the scope and where it is.
    pub field_scopes: Vec<(String, VisScope, Pos)>,
    /// The default values of fields (`name: type = constant expression`), used by `Type { .., }`.
    pub field_defaults: Vec<(String, Expr)>,
}

/// The contents of the declaration.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TypeDeclKind {
    Struct(Vec<(String, Pos, TyName)>),
    Enum(Vec<VariantAst>),
}

/// Variants of an `enum`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VariantAst {
    pub name: String,
    pub pos: Pos,
    pub args: Vec<TyName>,
    /// The field names of `name { field: type, … }` (`args` holds their types).
    pub fields: Option<Vec<(String, Pos)>>,
    /// The default values written as `field: type = expression`.
    pub defaults: Vec<(String, Expr)>,
    /// The discriminant written as `Name = expression` (only in an `enum` whose variants have no fields).
    pub disc: Option<Expr>,
}

/// One name of an `use`. `use a::{b, c as d}` expands to two: `a::b` and `a::c` (alias `d`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Import {
    /// The path of the module (or package), joined with `::` (`story::ch1`).
    pub path: String,
    /// The name used in the script. The alias if there is one, otherwise the last word of the path.
    pub local: String,
    /// Whether an alias was given with `as`.
    pub aliased: bool,
    /// The first word of the path written for this name (inside `{…}`, the first word after the group's prefix).
    pub pos: Pos,
    /// The last word of the path (`*` for `use path::*`).
    pub leaf: Pos,
    /// Where the `use` starts (where `pub` goes).
    pub decl_at: Pos,
    /// `pub use` (`Some(None)`) or `pub(…) use` (`Some(Some(scope))`): what it brings in is public from the module.
    pub reexport: Option<Option<VisScope>>,
    /// Whether it is in the lowering of a block embedding (it may repeat another `use` of the module).
    pub lowered: bool,
}

impl Import {
    #[cfg(feature = "repl")]
    /// The form written in the script (`story::ch1`, or `story::ch1 as c` with an alias).
    pub fn shown(&self) -> String {
        if self.aliased {
            format!("{} as {}", self.path, self.local)
        } else {
            self.path.clone()
        }
    }
}

/// `identity name = "display name"`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct IdentityDecl {
    pub name: String,
    pub display: String,
    /// The position of the name.
    pub pos: Pos,
    /// The display name as parsed (for where its characters are) and the position of its opening `"`.
    pub display_parts: Vec<StrPart>,
    pub display_at: Pos,
}

/// `const name: type = constant expression` (the type can be omitted).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ConstDecl {
    pub name: String,
    pub ty: Option<TyName>,
    pub value: Expr,
    pub pos: Pos,
}

/// `type name<params> = type`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypeAliasDecl {
    pub name: String,
    pub params: Vec<TypeParamAst>,
    pub ty: TyName,
    pub pos: Pos,
}

/// A module.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Module {
    pub imports: Vec<Import>,
    /// The paths of `use path::*` (`local` is `*`).
    pub globs: Vec<Import>,
    pub identities: Vec<IdentityDecl>,
    pub vars: Vec<VarDecl>,
    pub consts: Vec<ConstDecl>,
    /// The names of the private declarations (written without `pub`; labels of script DSL files are public), and where
    /// `pub` would go.
    pub privates: Vec<(String, Pos)>,
    /// The declarations written with `pub(…)` (also in `privates`), with the scope and where it is.
    pub scopes: Vec<(String, VisScope, Pos)>,
    pub labels: Vec<LabelDecl>,
    /// `fn` declarations (in the order written; same form as labels).
    pub fns: Vec<LabelDecl>,
    /// `struct` and `enum` declarations (in the order written).
    pub types: Vec<TypeDeclAst>,
    /// Type aliases (in the order written).
    pub aliases: Vec<TypeAliasDecl>,
    /// `trait` declarations (in the order written).
    pub traits: Vec<TraitDecl>,
    /// `impl` declarations (in the order written).
    pub impls: Vec<ImplDecl>,
    /// Inherent `impl` declarations (in the order written).
    pub inherent_impls: Vec<InherentImplDecl>,
    /// Names of declarations that failed to parse (`let`, `save var`, labels). Type checking does not report these names as
    /// "undeclared" (to avoid cascading errors).
    pub poisoned: crate::base::hash::HashSet<String>,
    /// Held only by the REPL module: the order of declarations (`(kind, index within that kind)`; kinds are 1: identity,
    /// 2: `fn`, 3: label). It gathers declarations from multiple inputs whose positions are per input, so the declaration
    /// order is kept here.
    pub repl_order: Vec<(u8, usize)>,
    /// The content of the `script { }` embeddings, read as script DSL lines: from the start of the first line to the start
    /// of the closing line (positions, so that the formatter compares modules without them).
    pub script_lines: Vec<(Pos, Pos)>,
    /// The declarations written with `#[deprecated]`, `#[non_exhaustive]`, `#[requires]` or `#[ensures]`
    /// (`spec/language/03-items/README.md`).
    pub attrs: Vec<ItemAttrs>,
    /// The conditions of `#![invariant(…)]`, in the order written.
    pub invariants: Vec<CondAttr>,
}

/// The condition of a contract attribute (`#[requires(…)]`, `#[ensures(|r| …)]`, `#![invariant(…)]`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CondAttr {
    /// The condition; for `#[ensures]`, the lambda that takes the return value.
    pub expr: Expr,
    /// The condition as written (inside the parentheses), for runtime errors.
    pub text: String,
    /// Where the attribute starts.
    pub pos: Pos,
}

/// The attributes of one declaration.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ItemAttrs {
    pub target: AttrTarget,
    pub deprecated: Option<Deprecation>,
    pub non_exhaustive: bool,
    /// `#[history(local)]`.
    pub local_history: bool,
    /// `#[explore(skip)]`.
    pub explore_skip: bool,
    /// The seed of the random numbers of the test, when it has `#[test]`.
    pub test: Option<u64>,
    pub requires: Vec<CondAttr>,
    pub ensures: Vec<CondAttr>,
    /// From the first attribute line to the start of the line after the declaration (uses inside are not reported as
    /// deprecated).
    pub span: (Pos, Pos),
}

/// The declaration that attributes are written on.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum AttrTarget {
    /// A top-level declaration of the module, by name.
    Item(String),
    /// An item of an inherent `impl` (`Type::name`) or of a `trait` (`Trait::name`).
    Member(String, String),
}

/// `#[deprecated]`, with `since` and `note` when written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Deprecation {
    pub since: Option<String>,
    pub note: Option<String>,
}

/// One field of `let { ... } = expr`: the field, and the name it is bound to (`field as name`; the same as the field if
/// there is no `as`).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldBind {
    pub field: String,
    pub field_pos: Pos,
    pub name: String,
    pub name_pos: Pos,
    /// Where `mut` is (`let { mut hp } = s`).
    pub mutable: Option<Pos>,
}
