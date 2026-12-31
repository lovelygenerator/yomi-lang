//! The shape of values in saves (`SavedValue`; nesting is flattened into a sequence of nodes and read back within the depth
//! limit).

use crate::prelude::*;
use crate::value::OptionValue;

use super::*;

/// One node of a value put into saves. A value is held as a sequence of nodes (in postfix order: children first, then the
/// parent). It is not a recursive type so that reading a broken save does not exhaust the stack with deep nesting (reading
/// builds it with its own stack and checks the depth).
#[derive(Serialize, Deserialize, Clone)]
pub(crate) enum SavedNode {
    Unit,
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(Arc<String>),
    /// `identity` (stable ID and name).
    Identity {
        id: String,
        name: String,
    },
    /// A `list` whose elements are the previous `n` values.
    List(u32),
    /// A `map` (in insertion order) of the previous `2 * n` values, lined up as key, value.
    Map(u32),
    None,
    /// A `Some` wrapping the previous value.
    Some,
    /// A `struct` whose fields (in declaration order; names in `names`) are the previous `names.len()` values.
    Struct {
        ty: Shared<str>,
        names: Shared<[Shared<str>]>,
    },
    /// An `enum` value whose arguments are the previous `n` values.
    Enum {
        ty: Shared<str>,
        variant: Shared<str>,
        n: u32,
    },
    /// An `Ok` wrapping the previous value.
    Ok,
    /// An `Err` wrapping the previous value.
    Err,
    /// A `fixed` (its internal integer). After the older nodes, so that they keep their numbers.
    Fixed(i64),
    /// A tuple whose elements are the previous `n` values.
    Tuple(u32),
    /// A function value of `fn` number `f` capturing the previous `n` values. Only in compiled programs (constants); a save
    /// that has it is broken.
    Fn {
        f: u32,
        n: u32,
    },
    /// A function value of a save: the `fn` named `key` (its name, or where a lambda is written; `FnCode::site`) capturing
    /// the previous `n` values.
    FnRef {
        key: String,
        n: u32,
    },
    /// An `enum` value of a variant with named fields, whose fields (in declaration order; names in `names`) are the
    /// previous `names.len()` values.
    EnumNamed {
        ty: Shared<str>,
        variant: Shared<str>,
        names: Shared<[Shared<str>]>,
    },
    /// A fiber handle.
    Fiber(u32),
    /// A channel handle: `send` for a `Sender`.
    Channel {
        id: u32,
        send: bool,
    },
    /// A `char`.
    Char(char),
    /// In bytes only: a `struct` whose fields are the previous values, of the declaration `ty` of the schema table (read
    /// back as `Struct`).
    StructRef {
        ty: u32,
    },
    /// In bytes only: an `enum` value of the variant at `variant` of the declaration `ty` of the schema table (read back as
    /// `Enum` or `EnumNamed`).
    EnumRef {
        ty: u32,
        variant: u32,
    },
    /// In bytes only: a `dyn` value with its method table (the previous 2 values; read back as the `struct` that holds
    /// them).
    Dyn,
    /// A label value of label number `0`. Only in compiled programs, like `Fn`.
    Label(u32),
    /// A label value of a save: the full name of the label.
    LabelRef(String),
}

/// What a function value or a label value refers to.
#[derive(Clone, Copy)]
pub(crate) enum Code<T> {
    Fn(T),
    Label(T),
}

/// How function and label values are written.
#[derive(Clone, Copy)]
enum FnOut<'k> {
    /// As `()` (they are not kept).
    Drop,
    /// By number (constants of compiled programs).
    Number,
    /// By name (saves): the name of each `fn` and label (`None` when it has none).
    Named(&'k dyn Fn(Code<u32>) -> Option<String>),
}

/// Finds the `fn` or label that a saved value names, by its name and captured values.
pub(crate) type FindCode<'f> = dyn Fn(Code<&str>, &[Value]) -> Option<u32> + 'f;

/// How function and label values are read back.
#[derive(Clone, Copy)]
enum FnIn<'r> {
    /// Named ones become `()` (when only checking that the value is not broken).
    Skip,
    /// By number (whoever reads it checks that the program has it).
    Number,
    /// By name: the `fn` of that name that can capture the values, or the label (`None` if there is none).
    Named(&'r FindCode<'r>),
}

/// Whether a value can be saved with its function values named: it holds no iterators, and every function value in it has
/// a name.
pub(crate) fn nameable(v: &Value, name: &dyn Fn(Code<u32>) -> Option<String>) -> bool {
    let mut todo = vec![v];
    while let Some(v) = todo.pop() {
        match v {
            Value::Iter(_) => return false,
            Value::Fn(fv) => {
                if name(Code::Fn(fv.f)).is_none() {
                    return false;
                }
                todo.extend(fv.captures.iter());
            }
            Value::Label(id) if name(Code::Label(id.0)).is_none() => return false,
            Value::List(items) => todo.extend(items.as_slice().iter()),
            Value::Map(entries) => {
                for (k, v) in entries {
                    todo.push(k);
                    todo.push(v);
                }
            }
            Value::Option(OptionValue(Some(inner))) => todo.push(inner),
            Value::Result(r) => match r.get() {
                Ok(v) | Err(v) => todo.push(v),
            },
            Value::Struct(st) | Value::Tuple(st) => todo.extend(st.values().iter()),
            Value::Enum(e) => todo.extend(e.args().iter()),
            _ => {}
        }
    }
    true
}

/// A value put into saves.
#[derive(Serialize, Deserialize, Clone, Default)]
pub(crate) struct SavedValue(pub(crate) Vec<SavedNode>);

/// Appends a value to a sequence of nodes for saving (with nesting expanded, from the start).
pub(super) fn encode(v: &Value, out: &mut Vec<SavedNode>) {
    encode_inner(v, out, FnOut::Drop);
}

/// `encode`, writing function values as `fns` says.
fn encode_inner(v: &Value, out: &mut Vec<SavedNode>, fns: FnOut<'_>) {
    let encode = |v: &Value, out: &mut Vec<SavedNode>| encode_inner(v, out, fns);
    match v {
        Value::Fn(fv) if matches!(fns, FnOut::Number) => {
            fv.captures.iter().for_each(|c| encode(c, out));
            out.push(SavedNode::Fn {
                f: fv.f,
                n: fv.captures.len() as u32,
            });
        }
        Value::Fn(fv)
            if let FnOut::Named(name) = fns
                && let Some(key) = name(Code::Fn(fv.f)) =>
        {
            fv.captures.iter().for_each(|c| encode(c, out));
            out.push(SavedNode::FnRef {
                key,
                n: fv.captures.len() as u32,
            });
        }
        Value::Label(id) if matches!(fns, FnOut::Number) => out.push(SavedNode::Label(id.0)),
        Value::Label(id)
            if let FnOut::Named(name) = fns
                && let Some(key) = name(Code::Label(id.0)) =>
        {
            out.push(SavedNode::LabelRef(key));
        }
        // Iterators, and function values that are not kept, are restored by replaying (or not used after the stop point)
        Value::Unit | Value::Fn(_) | Value::Label(_) | Value::Iter(_) => out.push(SavedNode::Unit),
        Value::Fiber(id) => out.push(SavedNode::Fiber(id.0)),
        Value::Sender(id) => out.push(SavedNode::Channel {
            id: id.0,
            send: true,
        }),
        Value::Receiver(id) => out.push(SavedNode::Channel {
            id: id.0,
            send: false,
        }),
        Value::Int(n) => out.push(SavedNode::Int(*n)),
        Value::Float(x) => out.push(SavedNode::Float(*x)),
        Value::Fixed(x) => out.push(SavedNode::Fixed(x.to_bits())),
        Value::Bool(b) => out.push(SavedNode::Bool(*b)),
        Value::Char(c) => out.push(SavedNode::Char(*c)),
        Value::Str(t) => out.push(SavedNode::Str(t.shared().clone())),
        Value::Identity(i) => out.push(SavedNode::Identity {
            id: i.id.clone(),
            name: i.name.clone(),
        }),
        Value::List(items) => {
            items.as_slice().iter().for_each(|i| encode(i, out));
            out.push(SavedNode::List(items.len() as u32));
        }
        Value::Map(entries) => {
            for (k, v) in entries {
                encode(k, out);
                encode(v, out);
            }
            out.push(SavedNode::Map(entries.len() as u32));
        }
        Value::Option(OptionValue(None)) => out.push(SavedNode::None),
        Value::Option(OptionValue(Some(inner))) => {
            encode(inner, out);
            out.push(SavedNode::Some);
        }
        Value::Result(r) => match r.get() {
            Ok(v) => {
                encode(v, out);
                out.push(SavedNode::Ok);
            }
            Err(v) => {
                encode(v, out);
                out.push(SavedNode::Err);
            }
        },
        Value::Struct(st) => {
            st.values().iter().for_each(|v| encode(v, out));
            out.push(SavedNode::Struct {
                ty: st.shape().shared_name().clone(),
                names: st.shape().shared_fields().clone(),
            });
        }
        Value::Tuple(st) => {
            st.values().iter().for_each(|v| encode(v, out));
            out.push(SavedNode::Tuple(st.values().len() as u32));
        }
        Value::Enum(e) => {
            e.args().iter().for_each(|a| encode(a, out));
            if let Some(names) = e.shared_names() {
                out.push(SavedNode::EnumNamed {
                    ty: e.ty_arc().clone(),
                    variant: e.variant_arc().clone(),
                    names: names.clone(),
                });
                return;
            }
            out.push(SavedNode::Enum {
                ty: e.ty_arc().clone(),
                variant: e.variant_arc().clone(),
                n: e.args().len() as u32,
            });
        }
    }
}

impl SavedValue {
    /// Turns a value into the form for saving.
    pub(crate) fn from_value(v: &Value) -> Self {
        let mut nodes = Vec::new();
        encode(v, &mut nodes);
        Self(nodes)
    }

    /// Turns a constant of a compiled program into this form, keeping function values.
    pub(crate) fn from_const(v: &Value) -> Self {
        let mut nodes = Vec::new();
        encode_inner(v, &mut nodes, FnOut::Number);
        Self(nodes)
    }

    /// Turns a value into the form for saving, writing function values by the names `name` gives (`()` for those without
    /// one; check with [`nameable`] first).
    pub(crate) fn from_value_named(v: &Value, name: &dyn Fn(Code<u32>) -> Option<String>) -> Self {
        let mut nodes = Vec::new();
        encode_inner(v, &mut nodes, FnOut::Named(name));
        Self(nodes)
    }

    /// Turns a saved value back, finding the `fn`s of function values with `find` (by name, given the captured values).
    /// `None` if broken, or if a function value cannot be found.
    pub(crate) fn holds_sender(&self) -> bool {
        let sender = |n: &SavedNode| matches!(n, SavedNode::Channel { send: true, .. });
        self.0.iter().any(sender)
    }

    pub(crate) fn decode_named(&self, find: &FindCode) -> Option<Value> {
        self.decode_inner(FnIn::Named(find))
    }

    /// Turns it back into a value. `NaN`, `±∞`, nesting that is too deep, and sequences with the wrong number of nodes are
    /// broken (`None`). `-0.0` is normalized to `0.0`. Does not use recursion.
    pub(crate) fn decode(&self) -> Option<Value> {
        self.decode_inner(FnIn::Skip)
    }

    /// Turns a constant of a compiled program back into a value.
    pub(crate) fn decode_const(&self) -> Option<Value> {
        self.decode_inner(FnIn::Number)
    }

    fn decode_inner(&self, fns: FnIn<'_>) -> Option<Value> {
        // (value, nesting depth)
        let mut stack: Vec<(Value, u32)> = Vec::new();
        // Values of the same type share one shape
        let mut shapes: Vec<Shared<StructShape>> = Vec::new();
        for node in &self.0 {
            let (v, depth) = match node {
                SavedNode::Unit => (Value::Unit, 1),
                SavedNode::Int(n) => (Value::Int(*n), 1),
                SavedNode::Float(x) => (Value::Float(finite_float(*x)?), 1),
                SavedNode::Fixed(x) => (Value::Fixed(super::Fixed::from_bits(*x)), 1),
                SavedNode::Bool(b) => (Value::Bool(*b), 1),
                SavedNode::Char(c) => (Value::Char(*c), 1),
                SavedNode::Str(t) => (Value::Str(t.clone().into()), 1),
                SavedNode::Identity { id, name } => (
                    Value::Identity(Shared::new(Identity {
                        id: id.clone(),
                        name: name.clone(),
                    })),
                    1,
                ),
                SavedNode::None => (Value::Option(OptionValue(None)), 1),
                SavedNode::Some => {
                    let (inner, d) = stack.pop()?;
                    (Value::some(inner), d + 1)
                }
                SavedNode::Ok => {
                    let (inner, d) = stack.pop()?;
                    (Value::ok(inner), d + 1)
                }
                SavedNode::Err => {
                    let (inner, d) = stack.pop()?;
                    (Value::err(inner), d + 1)
                }
                SavedNode::List(n) => {
                    let (items, d) = take_children(&mut stack, *n as usize)?;
                    (Value::List(items.into()), d + 1)
                }
                SavedNode::Map(n) => {
                    let (flat, d) = take_children(&mut stack, (*n as usize).checked_mul(2)?)?;
                    // The index is not saved. It is rebuilt here
                    let mut entries = super::MapData::new();
                    let mut it = flat.into_iter();
                    while let (Some(k), Some(v)) = (it.next(), it.next()) {
                        // Duplicate keys mean it is broken
                        if !entries.push_new(k, v) {
                            return None;
                        }
                    }
                    (Value::Map(entries), d + 1)
                }
                SavedNode::Struct { ty, names } => {
                    let (vals, d) = take_children(&mut stack, names.len())?;
                    let shape = match shapes
                        .iter()
                        .find(|s| s.name() == &**ty && s.fields() == &names[..])
                    {
                        Some(s) => s.clone(),
                        None => {
                            let s = StructShape::shared(ty.clone(), names.clone());
                            shapes.push(s.clone());
                            s
                        }
                    };
                    (
                        Value::Struct(Shared::new(StructValue::new(shape, vals))),
                        d + 1,
                    )
                }
                SavedNode::Fn { f, n } => {
                    if !matches!(fns, FnIn::Number) {
                        return None;
                    }
                    let (captures, d) = take_children(&mut stack, *n as usize)?;
                    (
                        Value::Fn(Shared::new(super::FnValue {
                            f: *f,
                            captures: captures.into(),
                        })),
                        d + 1,
                    )
                }
                SavedNode::FnRef { key, n } => {
                    let (captures, d) = take_children(&mut stack, *n as usize)?;
                    match fns {
                        FnIn::Skip => (Value::Unit, d + 1),
                        FnIn::Number => return None,
                        FnIn::Named(find) => {
                            let f = find(Code::Fn(key), &captures)?;
                            (
                                Value::Fn(Shared::new(super::FnValue {
                                    f,
                                    captures: captures.into(),
                                })),
                                d + 1,
                            )
                        }
                    }
                }
                SavedNode::Label(l) => {
                    if !matches!(fns, FnIn::Number) {
                        return None;
                    }
                    (Value::Label(super::LabelId(*l)), 1)
                }
                SavedNode::LabelRef(key) => match fns {
                    FnIn::Skip => (Value::Unit, 1),
                    FnIn::Number => return None,
                    FnIn::Named(find) => {
                        let l = find(Code::Label(key), &[])?;
                        (Value::Label(super::LabelId(l)), 1)
                    }
                },
                SavedNode::Fiber(id) => (Value::Fiber(FiberId(*id)), 1),
                SavedNode::Channel { id, send: true } => (Value::Sender(ChannelId(*id)), 1),
                SavedNode::Channel { id, send: false } => (Value::Receiver(ChannelId(*id)), 1),
                SavedNode::Tuple(n) => {
                    let n = *n as usize;
                    if !(super::MIN_TUPLE..=super::MAX_TUPLE).contains(&n) {
                        return None;
                    }
                    let (vals, d) = take_children(&mut stack, n)?;
                    (Value::tuple(vals), d + 1)
                }
                SavedNode::EnumNamed { ty, variant, names } => {
                    let (args, d) = take_children(&mut stack, names.len())?;
                    (
                        Value::Enum(Shared::new(
                            EnumValue::new(ty.clone(), variant.clone(), args)
                                .with_names(Some(names.clone())),
                        )),
                        d + 1,
                    )
                }
                SavedNode::StructRef { .. } | SavedNode::EnumRef { .. } | SavedNode::Dyn => {
                    return None;
                }
                SavedNode::Enum { ty, variant, n } => {
                    let (args, d) = take_children(&mut stack, *n as usize)?;
                    (
                        Value::Enum(Shared::new(EnumValue::new(
                            ty.clone(),
                            variant.clone(),
                            args,
                        ))),
                        d + 1,
                    )
                }
            };
            if depth > MAX_VALUE_DEPTH {
                return None;
            }
            stack.push((v, depth));
        }
        match stack.len() {
            1 => stack.pop().map(|(v, _)| v),
            _ => None,
        }
    }

    /// Turns it back into a value (`()` if broken; check with `decode` before reading).
    pub(crate) fn into_value(self) -> Value {
        self.decode().unwrap_or(Value::Unit)
    }
}

/// Takes the last `n` entries of the stack (the sequence of values, and the depth of the deepest child).
pub(super) fn take_children(stack: &mut Vec<(Value, u32)>, n: usize) -> Option<(Vec<Value>, u32)> {
    let at = stack.len().checked_sub(n)?;
    let children = stack.split_off(at);
    let depth = children.iter().map(|(_, d)| *d).max().unwrap_or(0);
    Some((children.into_iter().map(|(v, _)| v).collect(), depth))
}

#[cfg(test)]
mod tests;
