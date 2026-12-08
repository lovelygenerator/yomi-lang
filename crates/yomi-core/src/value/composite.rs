//! The contents of `struct` and `enum` values (`StructShape`, `StructValue`, `EnumValue`).

use super::*;

/// The shape of a `struct` type: its name and its field names in declaration order. Values of the same type share one
/// shape, so building a value does not copy the names.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct StructShape {
    name: Arc<str>,
    fields: Box<[String]>,
}

impl StructShape {
    /// A shape with the type name (`namespace::Name`) and the field names in declaration order.
    pub fn new(
        name: impl Into<Arc<str>>,
        fields: impl IntoIterator<Item = impl Into<String>>,
    ) -> Arc<StructShape> {
        Arc::new(StructShape {
            name: name.into(),
            fields: fields.into_iter().map(Into::into).collect(),
        })
    }

    /// The shape of tuples of `n` elements (`MIN_TUPLE..=MAX_TUPLE`): no type name, and fields `0`, `1`, ... . One shape
    /// per size is shared by every tuple.
    pub fn tuple(n: usize) -> Arc<StructShape> {
        static SHAPES: std::sync::OnceLock<Vec<Arc<StructShape>>> = std::sync::OnceLock::new();
        let shapes = SHAPES.get_or_init(|| {
            (0..=MAX_TUPLE)
                .map(|n| StructShape::new("", (0..n).map(|i| i.to_string())))
                .collect()
        });
        shapes[n].clone()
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
    pub fn fields(&self) -> &[String] {
        &self.fields
    }

    /// The position of a field.
    pub fn index_of(&self, field: &str) -> Option<usize> {
        self.fields.iter().position(|f| f == field)
    }
}

/// The contents of a `struct` value: its shape and the values of its fields in declaration order.
///
/// It keeps the size of its values (the estimate of [`Value::approx_bytes`]), so changing a field goes through
/// [`StructValue::set`].
#[derive(Clone)]
pub struct StructValue {
    shape: Arc<StructShape>,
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
    pub fn new(shape: Arc<StructShape>, values: Vec<Value>) -> StructValue {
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
    pub(crate) fn new_typed(shape: Arc<StructShape>, values: Vec<Value>) -> StructValue {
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
        ty: impl Into<Arc<str>>,
        pairs: impl IntoIterator<Item = (impl Into<String>, Value)>,
    ) -> StructValue {
        let (names, values): (Vec<String>, Vec<Value>) =
            pairs.into_iter().map(|(n, v)| (n.into(), v)).unzip();
        StructValue::new(StructShape::new(ty, names), values)
    }

    /// The type name.
    pub fn ty(&self) -> &str {
        &self.shape.name
    }

    /// The shape.
    pub fn shape(&self) -> &Arc<StructShape> {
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
            .map(String::as_str)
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
        let old = std::mem::replace(&mut self.values[i], value);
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
    pub(crate) fn try_map(self, f: impl FnMut(Value) -> Option<Value>) -> Option<StructValue> {
        let values = self.values.into_iter().map(f).collect::<Option<Vec<_>>>()?;
        let typed = self.typed;
        Some(StructValue {
            typed,
            ..StructValue::new(self.shape, values)
        })
    }
}

impl PartialEq for StructValue {
    fn eq(&self, other: &Self) -> bool {
        (Arc::ptr_eq(&self.shape, &other.shape) || self.shape == other.shape)
            && self.values == other.values
    }
}

/// The same as the form before shapes were shared (`StructValue { ty, fields: [(name, value), …] }`).
impl std::fmt::Debug for StructValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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
    ty: Arc<str>,
    variant: Arc<str>,
    args: Vec<Value>,
    /// The total size of `args` (not including the 24 of the `enum` itself).
    bytes: usize,
    /// Made by the VM from a typed script (as `StructValue`).
    typed: bool,
}

impl EnumValue {
    /// A value of the variant `variant` of the type `ty` (`namespace::Name`) with the arguments.
    pub fn new(
        ty: impl Into<Arc<str>>,
        variant: impl Into<Arc<str>>,
        args: Vec<Value>,
    ) -> EnumValue {
        let bytes = args.iter().map(Value::approx_bytes).sum();
        EnumValue {
            ty: ty.into(),
            variant: variant.into(),
            args,
            bytes,
            typed: false,
        }
    }

    /// `new` for a value whose arguments the compiler has checked against the declaration.
    pub(crate) fn new_typed(ty: Arc<str>, variant: Arc<str>, args: Vec<Value>) -> EnumValue {
        EnumValue {
            typed: true,
            ..EnumValue::new(ty, variant, args)
        }
    }

    pub(crate) fn is_typed(&self) -> bool {
        self.typed
    }

    pub(crate) fn ty_arc(&self) -> &Arc<str> {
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

    /// Takes the arguments out.
    pub fn into_args(self) -> Vec<Value> {
        self.args
    }

    pub(crate) fn content_bytes(&self) -> usize {
        self.bytes
    }

    /// A value of the same variant whose arguments are mapped by `f` (`None` if `f` gives `None` for any).
    pub(crate) fn try_map(self, f: impl FnMut(Value) -> Option<Value>) -> Option<EnumValue> {
        let args = self.args.into_iter().map(f).collect::<Option<Vec<_>>>()?;
        let typed = self.typed;
        Some(EnumValue {
            typed,
            ..EnumValue::new(self.ty, self.variant, args)
        })
    }
}

impl PartialEq for EnumValue {
    fn eq(&self, other: &Self) -> bool {
        self.ty == other.ty && self.variant == other.variant && self.args == other.args
    }
}

impl std::fmt::Debug for EnumValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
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
}

#[derive(Deserialize)]
#[serde(rename = "EnumValue")]
struct EnumIn {
    ty: String,
    variant: String,
    args: Vec<Value>,
}

impl Serialize for EnumValue {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        EnumOut {
            ty: &self.ty,
            variant: &self.variant,
            args: &self.args,
        }
        .serialize(s)
    }
}

impl<'de> Deserialize<'de> for EnumValue {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let EnumIn { ty, variant, args } = EnumIn::deserialize(d)?;
        Ok(EnumValue::new(ty, variant, args))
    }
}

/// The names a value of one declared type carries.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ValueNames {
    pub ty: Arc<str>,
    /// The shape of a `struct` (`None` for an `enum`).
    pub shape: Option<Arc<StructShape>>,
    /// The variant names of an `enum` (empty for a `struct`).
    pub variants: Vec<Arc<str>>,
}

impl ValueNames {
    pub(crate) fn of(types: &[TypeDecl], cache: &mut NameCache) -> Vec<ValueNames> {
        types
            .iter()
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
            })
            .collect()
    }
}

/// The names and shapes made while compiling, so that constants and the values the VM builds share them.
#[derive(Debug, Default)]
pub(crate) struct NameCache {
    names: std::collections::HashMap<String, Arc<str>>,
    shapes: std::collections::HashMap<String, Arc<StructShape>>,
}

impl NameCache {
    pub(crate) fn name(&mut self, s: &str) -> Arc<str> {
        if let Some(a) = self.names.get(s) {
            return a.clone();
        }
        let a: Arc<str> = s.into();
        self.names.insert(s.to_string(), a.clone());
        a
    }

    /// The shape of a `struct` declaration (the field names do not depend on type arguments).
    pub(crate) fn shape(&mut self, d: &TypeDecl) -> Arc<StructShape> {
        if let Some(s) = self.shapes.get(&d.name) {
            return s.clone();
        }
        let fields: Vec<&str> = match &d.kind {
            TypeKind::Struct { fields } => fields.iter().map(|(n, _)| n.as_str()).collect(),
            _ => Vec::new(),
        };
        let s = StructShape::new(self.name(&d.name), fields);
        self.shapes.insert(d.name.clone(), s.clone());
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
        assert!(Arc::ptr_eq(p.shape(), q.shape()));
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
            serde_json::json!({"ty": "a::E", "variant": "V", "args": [{"Bool": true}]})
        );
        assert_eq!(serde_json::from_value::<EnumValue>(j).unwrap(), e);
    }
}
