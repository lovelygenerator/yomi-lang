//! The `hash` package: a 64-bit FNV-1a hash of a value's contents, computed in the same steps on every machine
//! (`spec/packages/hash.md`). For finding where the states of two machines differ, not for security.

use crate::prelude::*;

use yomi_core::{Constraint, Ctx, Package, PackageReg, Ty, Value};

const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

/// The `hash` package.
pub struct HashPkg;

/// The hash of `value`, as `hash::of` gives it (FNV-1a over the bytes of the package's encoding, as two's complement).
pub fn of(value: &Value) -> i64 {
    let mut bytes = Vec::new();
    encode(value, &mut bytes);
    fnv1a(&bytes) as i64
}

fn fnv1a(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(OFFSET, |h, b| (h ^ u64::from(*b)).wrapping_mul(PRIME))
}

fn len(n: usize, out: &mut Vec<u8>) {
    out.extend_from_slice(&(n as u64).to_le_bytes());
}

fn text(s: &str, out: &mut Vec<u8>) {
    len(s.len(), out);
    out.extend_from_slice(s.as_bytes());
}

fn encode(v: &Value, out: &mut Vec<u8>) {
    match v {
        Value::Bool(b) => out.extend_from_slice(&[0x01, u8::from(*b)]),
        Value::Int(n) => {
            out.push(0x02);
            out.extend_from_slice(&n.to_le_bytes());
        }
        Value::Float(x) => {
            out.push(0x03);
            out.extend_from_slice(&x.to_bits().to_le_bytes());
        }
        Value::Fixed(x) => {
            out.push(0x04);
            out.extend_from_slice(&x.to_bits().to_le_bytes());
        }
        Value::Str(s) => {
            out.push(0x05);
            text(s, out);
        }
        Value::List(items) => {
            out.push(0x06);
            len(items.len(), out);
            for x in items.iter() {
                encode(&x, out);
            }
        }
        Value::Map(entries) => {
            out.push(0x07);
            len(entries.len(), out);
            // Sorted by the bytes of the key, so that the insertion order does not matter
            let mut pairs: Vec<(Vec<u8>, &Value)> = entries
                .iter()
                .map(|(k, x)| {
                    let mut key = Vec::new();
                    encode(k, &mut key);
                    (key, x)
                })
                .collect();
            pairs.sort_by(|a, b| a.0.cmp(&b.0));
            for (key, x) in pairs {
                out.extend_from_slice(&key);
                encode(x, out);
            }
        }
        Value::Option(o) => match o.get() {
            None => out.push(0x08),
            Some(x) => {
                out.push(0x09);
                encode(x, out);
            }
        },
        Value::Result(r) => {
            let (tag, x) = match r.get() {
                Ok(x) => (0x0a, x),
                Err(x) => (0x0b, x),
            };
            out.push(tag);
            encode(x, out);
        }
        Value::Struct(st) => {
            out.push(0x0c);
            text(st.ty(), out);
            len(st.values().len(), out);
            for (name, x) in st.fields() {
                text(name, out);
                encode(x, out);
            }
        }
        Value::Enum(e) => {
            out.push(0x0d);
            text(e.ty(), out);
            text(e.variant(), out);
            len(e.args().len(), out);
            for x in e.args() {
                encode(x, out);
            }
        }
        Value::Tuple(t) => {
            out.push(0x0e);
            len(t.values().len(), out);
            for x in t.values() {
                encode(x, out);
            }
        }
        Value::Unit => out.push(0x0f),
        Value::Char(c) => {
            out.push(0x10);
            out.extend_from_slice(&u32::from(*c).to_le_bytes());
        }
        // Not `Serializable`, so the type check keeps them out
        Value::Identity(_)
        | Value::Fn(_)
        | Value::Iter(_)
        | Value::Fiber(_)
        | Value::Sender(_)
        | Value::Receiver(_)
        | Value::Label(_) => out.push(0xff),
        // `Value` can get new kinds: each needs a tag of its own
        _ => {
            debug_assert!(false, "no bytes for {}", v.ty().name());
            out.push(0xff);
        }
    }
}

impl Package for HashPkg {
    const NAME: &'static str = "hash";
    const STD: bool = true;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.query_generic(
            "hash::of",
            Some(Constraint::Serializable),
            (vec![Ty::Param("T".into())], Ty::Int),
            |_: &Ctx<HashPkg>, _, args| Ok(Value::Int(of(&args[0]))),
        )
        .charge_by_size()
        .param_names(&["value"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a_matches_known_values() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }

    // @spec: pkg-hash.stable
    #[test]
    fn int_is_tag_then_little_endian() {
        let mut bytes = Vec::new();
        encode(&Value::Int(1), &mut bytes);
        assert_eq!(bytes, [0x02, 1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(of(&Value::Int(1)), fnv1a(&bytes) as i64);
    }
}
