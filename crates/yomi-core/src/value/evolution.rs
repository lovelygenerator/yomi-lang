//! What a type declaration keeps for reading values saved under an older shape of it: old names and the default values of
//! fields.

use crate::prelude::*;

use serde::{Deserialize, Serialize};

use super::{Shared, TypeDecl, TypeKind, Value};

/// A part of a declaration that can have an old name or a default value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Member {
    /// A field of a `struct`.
    Field(Shared<str>),
    /// A variant of an `enum`.
    Variant(Shared<str>),
    /// A field of a variant with named fields.
    VariantField(Shared<str>, Shared<str>),
}

/// A value kept in a declaration. Values never hold `NaN`, so equality is an equivalence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct DeclValue(pub Value);

impl PartialEq for DeclValue {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for DeclValue {}

/// Old names and default values of a declaration. Not part of its shape ([`TypeDecl::signature`]).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) struct Evolution {
    pub aliases: Vec<Shared<str>>,
    pub member_aliases: Vec<(Member, Shared<str>)>,
    pub defaults: Vec<(Member, DeclValue)>,
    /// In the declarations read from a save: whether the host declared the type.
    #[serde(skip)]
    pub host: bool,
}

impl Evolution {
    fn aliases_of(&self, m: &Member) -> Vec<&str> {
        self.member_aliases
            .iter()
            .filter(|(x, _)| x == m)
            .map(|(_, a)| &**a)
            .collect()
    }

    pub(crate) fn default_of(&self, m: &Member) -> Option<&Value> {
        self.defaults
            .iter()
            .find(|(x, _)| x == m)
            .map(|(_, v)| &v.0)
    }
}

impl TypeDecl {
    /// Adds an old name of the type (`namespace::OldName`). Loading reads values saved under the old name as values of this
    /// type.
    pub fn with_alias(mut self, old: impl Into<Shared<str>>) -> TypeDecl {
        self.evolution.aliases.push(old.into());
        self
    }

    /// Adds an old name of the field `field` of a `struct`.
    pub fn with_field_alias(mut self, field: &str, old: impl Into<Shared<str>>) -> TypeDecl {
        self.evolution
            .member_aliases
            .push((Member::Field(field.into()), old.into()));
        self
    }

    /// Adds an old name of the variant `variant` of an `enum`.
    pub fn with_variant_alias(mut self, variant: &str, old: impl Into<Shared<str>>) -> TypeDecl {
        self.evolution
            .member_aliases
            .push((Member::Variant(variant.into()), old.into()));
        self
    }

    /// Gives the field `field` of a `struct` a default value. Loading fills the field with it when a saved value has no
    /// such field.
    pub fn with_field_default(mut self, field: &str, value: Value) -> TypeDecl {
        self.evolution
            .defaults
            .retain(|(m, _)| *m != Member::Field(field.into()));
        self.evolution
            .defaults
            .push((Member::Field(field.into()), DeclValue(value)));
        self
    }

    /// The old names of the type.
    pub fn aliases(&self) -> Vec<&str> {
        self.evolution.aliases.iter().map(|a| &**a).collect()
    }

    /// Whether `name` is the name of the type or one of its old names.
    pub(crate) fn is_or_was(&self, name: &str) -> bool {
        *self.name == *name || self.evolution.aliases.iter().any(|a| **a == *name)
    }

    /// The old names of the field `field` of a `struct`.
    pub fn field_aliases(&self, field: &str) -> Vec<&str> {
        self.evolution.aliases_of(&Member::Field(field.into()))
    }

    /// The old names of the variant `variant` of an `enum`.
    pub fn variant_aliases(&self, variant: &str) -> Vec<&str> {
        self.evolution.aliases_of(&Member::Variant(variant.into()))
    }

    /// The default value of the field `field` of a `struct`, if the declaration gives one.
    pub fn field_default(&self, field: &str) -> Option<&Value> {
        self.evolution.default_of(&Member::Field(field.into()))
    }

    /// The default value of the field `field` of the variant `variant` (a variant with named fields).
    pub(crate) fn variant_field_default(&self, variant: &str, field: &str) -> Option<&Value> {
        self.evolution
            .default_of(&Member::VariantField(variant.into(), field.into()))
    }

    pub(crate) fn set_default(&mut self, m: Member, value: Value) {
        self.evolution.defaults.retain(|(x, _)| *x != m);
        self.evolution.defaults.push((m, DeclValue(value)));
    }

    /// Whether the members named by the old names and default values exist, and no old name is a current name.
    pub(crate) fn evolution_valid(&self) -> bool {
        let fields: Vec<&str> = match &self.kind {
            TypeKind::Struct { fields } => fields.iter().map(|(n, _)| &**n).collect(),
            TypeKind::Enum { .. } => Vec::new(),
        };
        let variants: Vec<&crate::value::VariantDecl> = match &self.kind {
            TypeKind::Enum { variants } => variants.iter().collect(),
            TypeKind::Struct { .. } => Vec::new(),
        };
        let exists = |m: &Member| match m {
            Member::Field(f) => fields.contains(&&**f),
            Member::Variant(v) => variants.iter().any(|x| x.name == *v),
            Member::VariantField(v, f) => variants.iter().any(|x| {
                x.name == *v
                    && x.fields
                        .as_ref()
                        .is_some_and(|fs| fs.iter().any(|n| n == f))
            }),
        };
        let current = |m: &Member, a: &str| match m {
            Member::Field(_) => fields.contains(&a),
            Member::Variant(_) => variants.iter().any(|x| *x.name == *a),
            Member::VariantField(v, _) => variants.iter().any(|x| {
                x.name == *v
                    && x.fields
                        .as_ref()
                        .is_some_and(|fs| fs.iter().any(|n| **n == *a))
            }),
        };
        self.evolution
            .member_aliases
            .iter()
            .all(|(m, a)| exists(m) && !current(m, a))
            && self.evolution.defaults.iter().all(|(m, _)| exists(m))
            && !self.evolution.aliases.contains(&self.name)
    }
}

/// The type with the names of its declared types renamed by `f` (`None` keeps a name).
pub(crate) fn rename_ty(t: &super::Ty, f: &dyn Fn(&str) -> Option<String>) -> super::Ty {
    use super::Ty;
    let all = |ts: &[Ty]| -> Shared<[Ty]> { ts.iter().map(|x| rename_ty(x, f)).collect() };
    let one = |x: &Ty| Shared::new(rename_ty(x, f));
    let name = |n: &Shared<str>| f(n).map_or_else(|| n.clone(), Shared::from);
    match t {
        Ty::List(x) => Ty::List(one(x)),
        Ty::Option(x) => Ty::Option(one(x)),
        Ty::Map(k, v) => Ty::Map(one(k), one(v)),
        Ty::Result(k, v) => Ty::Result(one(k), one(v)),
        Ty::Tuple(xs) => Ty::Tuple(all(xs)),
        Ty::Fn(ps, r) => Ty::Fn(all(ps), one(r)),
        Ty::Label(ps, r) => Ty::Label(all(ps), one(r)),
        Ty::MutRef(x) => Ty::MutRef(one(x)),
        Ty::Struct(n, args) => Ty::Struct(name(n), all(args)),
        Ty::Enum(n, args) => Ty::Enum(name(n), all(args)),
        other => other.clone(),
    }
}

/// The value with the names of the types of its `struct` and `enum` values renamed by `f`. Function values become `()`.
pub(crate) fn rename_value(v: &Value, f: &dyn Fn(&str) -> Option<String>) -> Value {
    use crate::value::saved::{SavedNode, SavedValue};
    let mut s = SavedValue::from_value(v);
    for node in &mut s.0 {
        if let SavedNode::Struct { ty, .. }
        | SavedNode::Enum { ty, .. }
        | SavedNode::EnumNamed { ty, .. } = node
            && let Some(n) = f(ty)
        {
            *ty = n.into();
        }
    }
    s.into_value()
}

impl TypeDecl {
    /// The declaration with its name and the names of the types it uses renamed by `f` (`None` keeps a name).
    pub(crate) fn renamed(&self, f: &dyn Fn(&str) -> Option<String>) -> TypeDecl {
        let kind = match &self.kind {
            TypeKind::Struct { fields } => TypeKind::Struct {
                fields: fields
                    .iter()
                    .map(|(n, t)| (n.clone(), rename_ty(t, f)))
                    .collect(),
            },
            TypeKind::Enum { variants } => TypeKind::Enum {
                variants: variants
                    .iter()
                    .map(|v| crate::value::VariantDecl {
                        name: v.name.clone(),
                        args: v.args.iter().map(|t| rename_ty(t, f)).collect(),
                        fields: v.fields.clone(),
                    })
                    .collect(),
            },
        };
        let mut evolution = self.evolution.clone();
        for (_, v) in &mut evolution.defaults {
            v.0 = rename_value(&v.0, f);
        }
        TypeDecl {
            name: f(&self.name).map_or_else(|| self.name.clone(), Shared::from),
            params: self.params.clone(),
            kind,
            evolution,
            projections: self
                .projections
                .iter()
                .map(|p| crate::value::ty::Projection {
                    param: p.param.clone(),
                    owner: p.owner,
                    entries: p
                        .entries
                        .iter()
                        .map(|e| crate::value::ty::ProjectionEntry {
                            vars: e.vars.clone(),
                            target: rename_ty(&e.target, f),
                            ty: rename_ty(&e.ty, f),
                        })
                        .collect(),
                })
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests;
