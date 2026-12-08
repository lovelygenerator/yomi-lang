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
}

/// A type parameter with its constraints (`T: Ord + Key`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypeParamAst {
    pub name: String,
    pub pos: Pos,
    pub constraints: Vec<(crate::value::Constraint, Pos)>,
}

/// A `trait` declaration.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TraitDecl {
    pub name: String,
    pub pos: Pos,
    pub methods: Vec<MethodAst>,
}

/// A method of a `trait` or `impl`. The body, if any, is a `fn` of the module (`fns[body]`) whose first parameter is
/// `self`; the parameters here leave `self` out.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MethodAst {
    pub name: String,
    pub pos: Pos,
    /// Where `&mut` is, for `&mut self`.
    pub self_mut: Option<Pos>,
    pub params: Vec<Param>,
    pub ret: Option<TyName>,
    pub body: Option<usize>,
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
    pub target: TyName,
    pub methods: Vec<MethodAst>,
    /// `type Output = T` in the body (the result type of an operator trait), with the position of `type`.
    pub outputs: Vec<(TyName, Pos)>,
}

/// A `struct` / `enum` declaration.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypeDeclAst {
    pub name: String,
    pub pos: Pos,
    pub type_params: Vec<TypeParamAst>,
    pub kind: TypeDeclKind,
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
    pub pos: Pos,
}

impl Import {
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

/// A module.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Module {
    pub imports: Vec<Import>,
    pub identities: Vec<IdentityDecl>,
    pub vars: Vec<VarDecl>,
    pub consts: Vec<ConstDecl>,
    /// The names of the declarations written with `private`, and where `private` is.
    pub privates: Vec<(String, Pos)>,
    pub labels: Vec<LabelDecl>,
    /// `fn` declarations (in the order written; same form as labels).
    pub fns: Vec<LabelDecl>,
    /// `struct` and `enum` declarations (in the order written).
    pub types: Vec<TypeDeclAst>,
    /// `trait` declarations (in the order written).
    pub traits: Vec<TraitDecl>,
    /// `impl` declarations (in the order written).
    pub impls: Vec<ImplDecl>,
    /// Names of declarations that failed to parse (`let`, `save var`, labels). Type checking does not report these names as
    /// "undeclared" (to avoid cascading errors).
    pub poisoned: std::collections::HashSet<String>,
    /// Held only by the REPL module: the order of declarations (`(kind, index within that kind)`; kinds are 1: identity,
    /// 2: `fn`, 3: label). It gathers declarations from multiple inputs whose positions are per input, so the declaration
    /// order is kept here.
    pub repl_order: Vec<(u8, usize)>,
}

/// One field of `let { ... } = expr`: the field, and the name it is bound to (`field as name`; the same as the field if
/// there is no `as`).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldBind {
    pub field: String,
    pub field_pos: Pos,
    pub name: String,
    pub name_pos: Pos,
}
