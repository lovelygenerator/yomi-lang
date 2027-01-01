//! How the fields of a program are written as bytes (`Program::to_bytes`).

use super::*;
use crate::value::saved::SavedValue;

impl Program {
    /// For each `fn`, the default values of its local variables after the parameters.
    pub(crate) fn make_fn_defaults(&self) -> Vec<Box<[Value]>> {
        self.fns
            .iter()
            .map(|f| {
                f.locals[f.params as usize..]
                    .iter()
                    .map(|l| self.default_value(&l.ty))
                    .collect()
            })
            .collect()
    }
}

/// A constant (function values are kept as the number of their `fn`; `verify` checks the number).
pub(crate) mod const_value {
    use super::*;

    pub(crate) fn serialize<S: serde::Serializer>(v: &Value, s: S) -> Result<S::Ok, S::Error> {
        serde::Serialize::serialize(&SavedValue::from_const(v), s)
    }

    pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Value, D::Error> {
        let saved: SavedValue = serde::Deserialize::deserialize(d)?;
        saved
            .decode_const()
            .ok_or_else(|| serde::de::Error::custom("broken value"))
    }
}

/// Calls and declarations for tools, whose constants may be function values: what `Serialize` of [`Value`] refuses, as
/// outside a program their number means nothing. The constants are written apart, as in [`const_opt_values`].
pub(crate) mod with_consts {
    use super::*;
    use crate::tooling::source_map::{CommandCall, UnitCall, UnitDecl};

    pub(crate) trait Consts {
        fn consts(&mut self) -> impl Iterator<Item = &mut Option<Value>>;
    }

    impl Consts for CommandCall {
        fn consts(&mut self) -> impl Iterator<Item = &mut Option<Value>> {
            self.args.iter_mut().map(|a| &mut a.value)
        }
    }

    impl Consts for UnitCall {
        fn consts(&mut self) -> impl Iterator<Item = &mut Option<Value>> {
            self.args.iter_mut().map(|a| &mut a.value)
        }
    }

    impl Consts for UnitDecl {
        fn consts(&mut self) -> impl Iterator<Item = &mut Option<Value>> {
            self.params.iter_mut().map(|p| &mut p.default)
        }
    }

    #[derive(serde::Serialize, serde::Deserialize)]
    struct Apart<T> {
        items: Vec<T>,
        #[serde(with = "super::const_opt_values")]
        consts: Vec<Option<Value>>,
    }

    pub(crate) fn serialize<T, S>(items: &[T], s: S) -> Result<S::Ok, S::Error>
    where
        T: Consts + Clone + serde::Serialize,
        S: serde::Serializer,
    {
        let mut items = items.to_vec();
        let consts = items
            .iter_mut()
            .flat_map(Consts::consts)
            .map(Option::take)
            .collect();
        serde::Serialize::serialize(&Apart { items, consts }, s)
    }

    pub(crate) fn deserialize<'de, T, D>(d: D) -> Result<Vec<T>, D::Error>
    where
        T: Consts + serde::Deserialize<'de>,
        D: serde::Deserializer<'de>,
    {
        let Apart::<T> { mut items, consts } = serde::Deserialize::deserialize(d)?;
        let places = items.iter_mut().flat_map(Consts::consts);
        for (place, v) in places.zip(consts) {
            *place = v;
        }
        Ok(items)
    }
}

/// Constants (`Option` of each).
pub(crate) mod const_opt_values {
    use super::*;

    pub(crate) fn serialize<S: serde::Serializer>(
        vs: &[Option<Value>],
        s: S,
    ) -> Result<S::Ok, S::Error> {
        let saved: Vec<Option<SavedValue>> = vs
            .iter()
            .map(|v| v.as_ref().map(SavedValue::from_const))
            .collect();
        serde::Serialize::serialize(&saved, s)
    }

    pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<Vec<Option<Value>>, D::Error> {
        let saved: Vec<Option<SavedValue>> = serde::Deserialize::deserialize(d)?;
        saved
            .iter()
            .map(|v| match v {
                Some(v) => v.decode_const().map(Some),
                None => Some(None),
            })
            .collect::<Option<_>>()
            .ok_or_else(|| serde::de::Error::custom("broken value"))
    }
}

/// The table of constants of a body.
pub(crate) mod const_pool {
    use super::*;
    use crate::base::pool::Pool;

    pub(crate) fn serialize<S: serde::Serializer>(
        p: &Pool<Value>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        let saved: Vec<SavedValue> = p.items().iter().map(SavedValue::from_const).collect();
        serde::Serialize::serialize(&saved, s)
    }

    pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> Result<Pool<Value>, D::Error> {
        let saved: Vec<SavedValue> = serde::Deserialize::deserialize(d)?;
        let mut pool = Pool::new();
        for v in &saved {
            let v = v
                .decode_const()
                .ok_or_else(|| serde::de::Error::custom("broken value"))?;
            pool.push(v);
        }
        Ok(pool)
    }
}

/// A map written in the order of its keys' bytes, so that the same program gives the same bytes.
pub(crate) mod sorted_map {
    use crate::base::hash::HashMap;
    use crate::prelude::*;
    use core::hash::Hash;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(crate) fn serialize<K: Serialize, V: Serialize, S: Serializer>(
        m: &HashMap<K, V>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        let mut entries: Vec<(Vec<u8>, &K, &V)> = m
            .iter()
            .map(|(k, v)| (postcard::to_allocvec(k).unwrap_or_default(), k, v))
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let pairs: Vec<(&K, &V)> = entries.into_iter().map(|(_, k, v)| (k, v)).collect();
        pairs.serialize(s)
    }

    pub(crate) fn deserialize<'de, K, V, D>(d: D) -> Result<HashMap<K, V>, D::Error>
    where
        K: Deserialize<'de> + Eq + Hash,
        V: Deserialize<'de>,
        D: Deserializer<'de>,
    {
        let pairs: Vec<(K, V)> = Vec::deserialize(d)?;
        let n = pairs.len();
        let m: HashMap<K, V> = pairs.into_iter().collect();
        if m.len() != n {
            return Err(serde::de::Error::custom("duplicate key"));
        }
        Ok(m)
    }
}

/// [`sorted_map`] for each map of a sequence.
pub(crate) mod sorted_maps {
    use crate::base::hash::HashMap;
    use crate::prelude::*;
    use core::hash::Hash;
    use serde::{Deserialize, Deserializer, Serializer};

    #[derive(serde::Serialize)]
    struct Ser<'a, K: serde::Serialize, V: serde::Serialize>(
        #[serde(with = "super::sorted_map")] &'a HashMap<K, V>,
    );

    #[derive(serde::Deserialize)]
    #[serde(bound = "K: Deserialize<'de> + Eq + Hash, V: Deserialize<'de>")]
    struct De<K, V>(#[serde(with = "super::sorted_map")] HashMap<K, V>);

    pub(crate) fn serialize<K: serde::Serialize, V: serde::Serialize, S: Serializer>(
        ms: &[HashMap<K, V>],
        s: S,
    ) -> Result<S::Ok, S::Error> {
        s.collect_seq(ms.iter().map(Ser))
    }

    pub(crate) fn deserialize<'de, K, V, D>(d: D) -> Result<Vec<HashMap<K, V>>, D::Error>
    where
        K: Deserialize<'de> + Eq + Hash,
        V: Deserialize<'de>,
        D: Deserializer<'de>,
    {
        let ms: Vec<De<K, V>> = Vec::deserialize(d)?;
        Ok(ms.into_iter().map(|m| m.0).collect())
    }
}
