//! The type a call decides for the type parameter of a generic command (`spec/host/02-registry.md`, 2.4b and 2.4c).

use crate::prelude::*;

use serde::{Deserialize, Serialize};

use crate::value::{Ty, TypeDecl, Value};

/// The type decided for the type parameter `T` of a generic query ([`crate::PackageReg::query_generic`]) at one call, with
/// the declarations of the `struct`s and `enum`s it reaches and the default values of their fields.
///
/// The compiler decides it from the arguments and the type expected where the call is, so it is a type without type
/// parameters, except where the call is in the body of a generic `fn` and `T` is given that `fn`'s type parameter (then
/// [`TypeArg::ty`] has [`Ty::Param`]; a query whose return type has `T` cannot be called so).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypeArg {
    ty: Ty,
    types: Vec<TypeDecl>,
    defaults: Vec<(String, String, Value)>,
}

impl TypeArg {
    #[cfg(feature = "compiler")]
    pub(crate) fn new(
        ty: Ty,
        types: Vec<TypeDecl>,
        defaults: Vec<(String, String, Value)>,
    ) -> Self {
        Self {
            ty,
            types,
            defaults,
        }
    }

    /// The decided type.
    pub fn ty(&self) -> &Ty {
        &self.ty
    }

    /// The declarations of the `struct`s and `enum`s that [`TypeArg::ty`] reaches (through fields, variant arguments and
    /// type arguments), by full name. Their uses of their own type parameters are [`Ty::Param`]
    /// ([`TypeDecl::kind_with`] puts the type arguments in).
    pub fn types(&self) -> &[TypeDecl] {
        &self.types
    }

    /// The declaration of the `struct` or `enum` named `name` (its full name, `main::Item`) among [`TypeArg::types`].
    pub fn decl(&self, name: &str) -> Option<&TypeDecl> {
        crate::value::find_type(&self.types, name)
    }

    /// The default value the declaration gives to `field` of the `struct` named `ty` (`struct Item { tags: list<str> = [] }`).
    pub fn field_default(&self, ty: &str, field: &str) -> Option<&Value> {
        self.defaults
            .iter()
            .find(|(t, f, _)| t == ty && f == field)
            .map(|(_, _, v)| v)
    }

    /// The hidden argument the compiler adds to the call (a string, so that programs keep it as a constant).
    #[cfg(feature = "compiler")]
    pub(crate) fn encode(&self) -> Value {
        let bytes = postcard::to_allocvec(self).unwrap_or_default();
        let mut hex = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            hex.push(char::from(HEX[usize::from(b >> 4)]));
            hex.push(char::from(HEX[usize::from(b & 15)]));
        }
        Value::Str(hex.into())
    }

    /// The bytes kept in a stop point of a generic stop command.
    #[cfg(feature = "compiler")]
    pub(crate) fn to_bytes(&self) -> Box<[u8]> {
        postcard::to_allocvec(self)
            .unwrap_or_default()
            .into_boxed_slice()
    }

    /// Reads [`TypeArg::to_bytes`] back. `None` when they are not one (a broken program).
    pub(crate) fn from_bytes(bytes: &[u8]) -> Option<Box<Self>> {
        postcard::from_bytes(bytes).ok().map(Box::new)
    }

    /// Reads the hidden argument back. `None` when it is not one (a broken program).
    pub(crate) fn decode(v: &Value) -> Option<Self> {
        let Value::Str(s) = v else {
            return None;
        };
        let digit = |c: u8| HEX.iter().position(|&h| h == c).map(|d| d as u8);
        let bytes = s
            .as_bytes()
            .chunks(2)
            .map(|p| match p {
                [a, b] => Some(digit(*a)? << 4 | digit(*b)?),
                _ => None,
            })
            .collect::<Option<Vec<u8>>>()?;
        postcard::from_bytes(&bytes).ok()
    }
}

const HEX: &[u8; 16] = b"0123456789abcdef";
