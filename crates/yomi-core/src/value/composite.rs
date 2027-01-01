//! The contents of `struct` and `enum` values (`StructShape`, `StructValue`, `EnumValue`).

use crate::prelude::*;

use super::*;

/// The shape of a `struct` type: its name and its field names in declaration order. Values of the same type share one
/// shape, so building a value does not copy the names.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct StructShape {
    name: Shared<str>,
    fields: Shared<[Shared<str>]>,
}

impl StructShape {
    /// A shape with the type name (`namespace::Name`) and the field names in declaration order.
    pub fn new(
        name: impl Into<Shared<str>>,
        fields: impl IntoIterator<Item = impl Into<Shared<str>>>,
    ) -> Shared<StructShape> {
        StructShape::shared(name.into(), fields.into_iter().map(Into::into).collect())
    }

    /// A shape sharing the name and the list of field names (saves hold the same `Arc`s).
    pub(crate) fn shared(name: Shared<str>, fields: Shared<[Shared<str>]>) -> Shared<StructShape> {
        Shared::new(StructShape { name, fields })
    }

    /// The shape of tuples of `n` elements (`MIN_TUPLE..=MAX_TUPLE`): no type name, and fields `0`, `1`, ... . One shape
    /// per size is shared by every tuple.
    pub fn tuple(n: usize) -> Shared<StructShape> {
        static SHAPES: [crate::base::shape_cell::OnceShared<Shared<StructShape>>; MAX_TUPLE + 1] =
            [const { crate::base::shape_cell::OnceShared::new() }; MAX_TUPLE + 1];
        SHAPES[n].get(|| StructShape::new("", (0..n).map(|i| i.to_string())))
    }

    /// Whether this is the shape of a tuple.
    pub fn is_tuple(&self) -> bool {
        self.name.is_empty()
    }

    /// The type name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The field names in declaration order.
    pub fn fields(&self) -> &[Shared<str>] {
        &self.fields
    }

    /// The shared type name.
    pub(crate) fn shared_name(&self) -> &Shared<str> {
        &self.name
    }

    /// The shared list of field names.
    pub(crate) fn shared_fields(&self) -> &Shared<[Shared<str>]> {
        &self.fields
    }

    /// The position of a field.
    pub fn index_of(&self, field: &str) -> Option<usize> {
        self.fields.iter().position(|f| **f == *field)
    }
}

/// The contents of a `struct` value: its shape and the values of its fields in declaration order.
///
/// It keeps the size of its values (the estimate of [`Value::approx_bytes`]), so changing a field goes through
/// [`StructValue::set`].
#[derive(Clone)]
pub struct StructValue {
    shape: Shared<StructShape>,
    values: Vec<Value>,
    /// The total size of `values` (not including the 24 of the `struct` itself).
    bytes: usize,
    /// Made by the VM from a typed script (its fields are of the declared types, so a check of its type can stop here).
    /// Values made or changed by the host do not have it.
    typed: bool,
}

impl StructValue {
    /// A value of the shape, with the values of its fields in declaration order.
    ///
    /// # Panics
    ///
    /// If the number of values differs from the number of fields.
    pub fn new(shape: Shared<StructShape>, values: Vec<Value>) -> StructValue {
        assert_eq!(
            shape.fields.len(),
            values.len(),
            "the values of {} must match its fields",
            shape.name
        );
        let bytes = values.iter().map(Value::approx_bytes).sum();
        StructValue {
            shape,
            values,
            bytes,
            typed: false,
        }
    }

    /// `new` for a value whose fields the compiler has checked against the declaration.
    pub(crate) fn new_typed(shape: Shared<StructShape>, values: Vec<Value>) -> StructValue {
        StructValue {
            typed: true,
            ..StructValue::new(shape, values)
        }
    }

    pub(crate) fn is_typed(&self) -> bool {
        self.typed
    }

    /// A value made from the type name and pairs of field names and values (in declaration order). Makes a new shape;
    /// to build many values of a type, make its shape once and use [`StructValue::new`].
    pub fn from_pairs(
        ty: impl Into<Shared<str>>,
        pairs: impl IntoIterator<Item = (impl Into<Shared<str>>, Value)>,
    ) -> StructValue {
        let (names, values): (Vec<Shared<str>>, Vec<Value>) =
            pairs.into_iter().map(|(n, v)| (n.into(), v)).unzip();
        StructValue::new(StructShape::new(ty, names), values)
    }

    /// The type name.
    pub fn ty(&self) -> &str {
        &self.shape.name
    }

    /// The shape.
    pub fn shape(&self) -> &Shared<StructShape> {
        &self.shape
    }

    /// The value of a field.
    pub fn get(&self, field: &str) -> Option<&Value> {
        self.shape.index_of(field).map(|i| &self.values[i])
    }

    /// The values of the fields in declaration order.
    pub fn values(&self) -> &[Value] {
        &self.values
    }

    /// The fields in declaration order (name and value).
    pub fn fields(&self) -> impl ExactSizeIterator<Item = (&str, &Value)> {
        self.shape
            .fields
            .iter()
            .map(|f| &**f)
            .zip(self.values.iter())
    }

    /// Replaces the value of the field at position `i` and returns the previous one.
    ///
    /// # Panics
    ///
    /// If `i` is not the position of a field.
    pub fn set(&mut self, i: usize, value: Value) -> Value {
        self.typed = false;
        self.set_typed(i, value)
    }

    /// `set` with a value of the declared type of the field.
    pub(crate) fn set_typed(&mut self, i: usize, value: Value) -> Value {
        self.bytes += value.approx_bytes();
        let old = core::mem::replace(&mut self.values[i], value);
        self.bytes = self.bytes.saturating_sub(old.approx_bytes());
        old
    }

    /// Takes the values of the fields out (in declaration order).
    pub fn into_values(self) -> Vec<Value> {
        self.values
    }

    /// The total size of the values of the fields.
    pub(crate) fn content_bytes(&self) -> usize {
        self.bytes
    }

    /// The field at position `i` in a mutable form. After modifying it, report the change in size with
    /// [`StructValue::adjust_bytes`].
    pub(crate) fn value_mut(&mut self, i: usize) -> &mut Value {
        &mut self.values[i]
    }

    /// After modifying fields (including inside nesting), corrects the total size.
    pub(crate) fn adjust_bytes(&mut self, shrink: usize, grow: usize) {
        self.bytes = (self.bytes + grow).saturating_sub(shrink);
    }

    /// A value with the same shape whose fields are mapped by `f` (`None` if `f` gives `None` for any).
    pub(crate) fn try_map<E>(
        self,
        f: impl FnMut(Value) -> Result<Value, E>,
    ) -> Result<StructValue, E> {
        let values = self
            .values
            .into_iter()
            .map(f)
            .collect::<Result<Vec<_>, E>>()?;
        let typed = self.typed;
        Ok(StructValue {
            typed,
            ..StructValue::new(self.shape, values)
        })
    }
}

impl PartialEq for StructValue {
    fn eq(&self, other: &Self) -> bool {
        (Shared::ptr_eq(&self.shape, &other.shape) || self.shape == other.shape)
            && self.values == other.values
    }
}

/// The same as the form before shapes were shared (`StructValue { ty, fields: [(name, value), …] }`).
impl core::fmt::Debug for StructValue {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("StructValue")
            .field("ty", &self.shape.name)
            .field("fields", &self.fields().collect::<Vec<_>>())
            .finish()
    }
}

#[derive(Serialize)]
#[serde(rename = "StructValue")]
struct StructOut<'a> {
    ty: &'a str,
    fields: Vec<(&'a str, &'a Value)>,
}

#[derive(Deserialize)]
#[serde(rename = "StructValue")]
struct StructIn {
    ty: String,
    fields: Vec<(String, Value)>,
}

/// Written as the type name and pairs of field names and values, whether or not the shape is shared.
impl Serialize for StructValue {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        StructOut {
            ty: self.ty(),
            fields: self.fields().collect(),
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for StructValue {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let StructIn { ty, fields } = StructIn::deserialize(d)?;
        Ok(StructValue::from_pairs(ty, fields))
    }
}

/// The contents of an `enum` value: the type name, the variant name and the arguments.
#[derive(Clone)]
pub struct EnumValue {
    ty: Shared<str>,
    variant: Shared<str>,
    args: Vec<Value>,
    /// The total size of `args` (not including the 24 of the `enum` itself).
    bytes: usize,
    /// Made by the VM from a typed script (as `StructValue`).
    typed: bool,
    /// The field names of a variant with named fields (in declaration order, one for each of `args`).
    names: Option<Shared<[Shared<str>]>>,
}

impl EnumValue {
    /// A value of the variant `variant` of the type `ty` (`namespace::Name`) with the arguments.
    pub fn new(
        ty: impl Into<Shared<str>>,
        variant: impl Into<Shared<str>>,
        args: Vec<Value>,
    ) -> EnumValue {
        let bytes = args.iter().map(Value::approx_bytes).sum();
        EnumValue {
            ty: ty.into(),
            variant: variant.into(),
            args,
            bytes,
            typed: false,
            names: None,
        }
    }

    /// A value of the variant `variant` (with named fields) of the type `ty`, with the fields in declaration order.
    pub fn named<N: Into<Shared<str>>>(
        ty: impl Into<Shared<str>>,
        variant: impl Into<Shared<str>>,
        fields: impl IntoIterator<Item = (N, Value)>,
    ) -> EnumValue {
        let (names, args): (Vec<Shared<str>>, Vec<Value>) =
            fields.into_iter().map(|(n, v)| (n.into(), v)).unzip();
        EnumValue::new(ty, variant, args).with_names(Some(names.into()))
    }

    pub(crate) fn with_names(mut self, names: Option<Shared<[Shared<str>]>>) -> EnumValue {
        self.names = names;
        self
    }

    /// The field names of a variant with named fields (in the order of [`EnumValue::args`]); `None` for a variant with
    /// positional arguments.
    pub fn field_names(&self) -> Option<&[Shared<str>]> {
        self.names.as_deref()
    }

    /// The shared list of field names ([`EnumValue::field_names`]).
    pub(crate) fn shared_names(&self) -> Option<&Shared<[Shared<str>]>> {
        self.names.as_ref()
    }

    /// The shared variant name.
    pub(crate) fn variant_arc(&self) -> &Shared<str> {
        &self.variant
    }

    /// `new` for a value whose arguments the compiler has checked against the declaration.
    pub(crate) fn new_typed(ty: Shared<str>, variant: Shared<str>, args: Vec<Value>) -> EnumValue {
        EnumValue {
            typed: true,
            ..EnumValue::new(ty, variant, args)
        }
    }

    pub(crate) fn is_typed(&self) -> bool {
        self.typed
    }

    pub(crate) fn ty_arc(&self) -> &Shared<str> {
        &self.ty
    }

    /// The type name.
    pub fn ty(&self) -> &str {
        &self.ty
    }

    /// The variant name.
    pub fn variant(&self) -> &str {
        &self.variant
    }

    /// The arguments.
    pub fn args(&self) -> &[Value] {
        &self.args
    }

    /// The `i`-th argument, to change in place ([`EnumValue::adjust_bytes`] when its size changes).
    pub(crate) fn arg_mut(&mut self, i: usize) -> Option<&mut Value> {
        self.args.get_mut(i)
    }

    /// Corrects the total size of the arguments after one of them changed in place.
    pub(crate) fn adjust_bytes(&mut self, shrink: usize, grow: usize) {
        self.bytes = self.bytes + grow - shrink;
    }

    /// Takes the arguments out.
    pub fn into_args(self) -> Vec<Value> {
        self.args
    }

    pub(crate) fn content_bytes(&self) -> usize {
        self.bytes
    }

    /// A value of the same variant whose arguments are mapped by `f` (`None` if `f` gives `None` for any).
    pub(crate) fn try_map<E>(
        self,
        f: impl FnMut(Value) -> Result<Value, E>,
    ) -> Result<EnumValue, E> {
        let args = self
            .args
            .into_iter()
            .map(f)
            .collect::<Result<Vec<_>, E>>()?;
        let (typed, names) = (self.typed, self.names);
        Ok(EnumValue {
            typed,
            names,
            ..EnumValue::new(self.ty, self.variant, args)
        })
    }
}

impl PartialEq for EnumValue {
    fn eq(&self, other: &Self) -> bool {
        self.ty == other.ty && self.variant == other.variant && self.args == other.args
    }
}

impl core::fmt::Debug for EnumValue {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("EnumValue")
            .field("ty", &self.ty)
            .field("variant", &self.variant)
            .field("args", &self.args)
            .finish()
    }
}

#[derive(Serialize)]
#[serde(rename = "EnumValue")]
struct EnumOut<'a> {
    ty: &'a str,
    variant: &'a str,
    args: &'a [Value],
    fields: Option<&'a [Shared<str>]>,
}

#[derive(Deserialize)]
#[serde(rename = "EnumValue")]
struct EnumIn {
    ty: String,
    variant: String,
    args: Vec<Value>,
    #[serde(default)]
    fields: Option<Vec<String>>,
}

impl Serialize for EnumValue {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        EnumOut {
            ty: &self.ty,
            variant: &self.variant,
            args: &self.args,
            fields: self.field_names(),
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for EnumValue {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let EnumIn {
            ty,
            variant,
            args,
            fields,
        } = EnumIn::deserialize(d)?;
        if fields.as_ref().is_some_and(|f| f.len() != args.len()) {
            return Err(serde::de::Error::custom(
                "the field names and the arguments differ in number",
            ));
        }
        let names = fields.map(|f| f.into_iter().map(Shared::from).collect());
        Ok(EnumValue::new(ty, variant, args).with_names(names))
    }
}

/// The names a value of one declared type carries.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ValueNames {
    pub ty: Shared<str>,
    /// The shape of a `struct` (`None` for an `enum`).
    pub shape: Option<Shared<StructShape>>,
    /// The variant names of an `enum` (empty for a `struct`).
    pub variants: Vec<Shared<str>>,
    /// The field names of each variant (`None` for positional ones; as `variants`).
    pub variant_fields: Vec<Option<Shared<[Shared<str>]>>>,
}

impl ValueNames {
    pub(crate) fn of<'a>(
        types: impl Iterator<Item = &'a TypeDecl>,
        cache: &mut NameCache,
    ) -> Vec<ValueNames> {
        types
            .map(|d| ValueNames {
                ty: cache.name(&d.name),
                shape: match &d.kind {
                    TypeKind::Struct { .. } => Some(cache.shape(d)),
                    _ => None,
                },
                variants: match &d.kind {
                    TypeKind::Enum { variants } => {
                        variants.iter().map(|v| cache.name(&v.name)).collect()
                    }
                    _ => Vec::new(),
                },
                variant_fields: match &d.kind {
                    TypeKind::Enum { variants } => variants
                        .iter()
                        .map(|v| {
                            v.fields
                                .as_ref()
                                .map(|fs| fs.iter().map(|f| cache.name(f)).collect())
                        })
                        .collect(),
                    _ => Vec::new(),
                },
            })
            .collect()
    }
}

/// The names and shapes made while compiling, so that constants and the values the VM builds share them.
#[derive(Debug, Default)]
pub(crate) struct NameCache {
    names: crate::base::hash::HashMap<String, Shared<str>>,
    shapes: crate::base::hash::HashMap<String, Shared<StructShape>>,
}

impl NameCache {
    pub(crate) fn name(&mut self, s: &str) -> Shared<str> {
        if let Some(a) = self.names.get(s) {
            return a.clone();
        }
        let a: Shared<str> = s.into();
        self.names.insert(s.to_string(), a.clone());
        a
    }

    /// The shape of a `struct` declaration (the field names do not depend on type arguments).
    pub(crate) fn shape(&mut self, d: &TypeDecl) -> Shared<StructShape> {
        if let Some(s) = self.shapes.get(&*d.name) {
            return s.clone();
        }
        let fields: Vec<Shared<str>> = match &d.kind {
            TypeKind::Struct { fields } => fields.iter().map(|(n, _)| n.clone()).collect(),
            _ => Vec::new(),
        };
        let s = StructShape::new(self.name(&d.name), fields);
        self.shapes.insert(d.name.to_string(), s.clone());
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_keeps_the_size_and_shapes_are_shared() {
        let shape = StructShape::new("a::P", ["x", "xs"]);
        let mut p = StructValue::new(
            shape.clone(),
            vec![Value::Int(1), Value::List(ListData::new())],
        );
        let q = StructValue::new(shape, vec![Value::Int(2), Value::List(ListData::new())]);
        assert!(Shared::ptr_eq(p.shape(), q.shape()));
        let old = p.set(1, Value::List(vec![Value::Int(1), Value::Int(2)].into()));
        assert_eq!(old, Value::List(ListData::new()));
        let recount: usize = p.values().iter().map(Value::approx_bytes).sum();
        assert_eq!(p.content_bytes(), recount);
        assert_eq!(p.get("x"), Some(&Value::Int(1)));
        assert_eq!(p.get("y"), None);
    }

    #[test]
    fn equal_with_or_without_a_shared_shape() {
        let a = StructValue::new(StructShape::new("a::P", ["x"]), vec![Value::Int(1)]);
        let b = StructValue::from_pairs("a::P", [("x", Value::Int(1))]);
        assert_eq!(a, b);
        assert_ne!(a, StructValue::from_pairs("a::P", [("y", Value::Int(1))]));
    }

    #[test]
    fn serialized_form_is_the_type_name_and_pairs() {
        let st = StructValue::from_pairs("a::P", [("x", Value::Int(1))]);
        let j = serde_json::to_value(&st).unwrap();
        assert_eq!(
            j,
            serde_json::json!({"ty": "a::P", "fields": [["x", {"Int": 1}]]})
        );
        assert_eq!(serde_json::from_value::<StructValue>(j).unwrap(), st);
        let e = EnumValue::new("a::E", "V", vec![Value::Bool(true)]);
        let j = serde_json::to_value(&e).unwrap();
        assert_eq!(
            j,
            serde_json::json!({"ty": "a::E", "variant": "V", "args": [{"Bool": true}], "fields": null})
        );
        assert_eq!(serde_json::from_value::<EnumValue>(j).unwrap(), e);
    }
}
