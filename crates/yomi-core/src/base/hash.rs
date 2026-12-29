//! Hash maps and sets without the standard library. The hasher is fixed (not seeded per process), so iteration orders do
//! not change between runs; saves still never depend on them.

pub(crate) type HashMap<K, V> = hashbrown::HashMap<K, V, rustc_hash::FxBuildHasher>;
pub(crate) type HashSet<T> = hashbrown::HashSet<T, rustc_hash::FxBuildHasher>;
