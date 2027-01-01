//! Random numbers. xoshiro256++ (`rand_xoshiro`). The state is 4 `u64`s, and it returns the same sequence on every
//! platform.
//!
//! The OS random source is not used. It is made from a seed (`VmConfig::seed`), and the state is included in saves.

use crate::prelude::*;

use rand_core::{Rng as _, SeedableRng};
use rand_xoshiro::Xoshiro256PlusPlus;

/// xoshiro256++. A random generator with serializable state, used by `random` in scripts and by package commands
/// ([`Ctx::rng`](crate::Ctx::rng)).
#[derive(Debug, Clone)]
pub struct Rng {
    inner: Xoshiro256PlusPlus,
    /// Not part of the state (not saved, not compared): lets the explorer tell whether a script drew at all.
    draws: u64,
}

impl PartialEq for Rng {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

impl Eq for Rng {}

impl Rng {
    /// Makes one from a seed (the state is made with splitmix64). The same seed gives the same sequence, which is that of
    /// the main stream of a VM with this [`VmConfig::seed`](crate::VmConfig::seed).
    pub fn from_seed(seed: u64) -> Self {
        Self {
            inner: Xoshiro256PlusPlus::seed_from_u64(seed),
            draws: 0,
        }
    }

    /// Makes one from a state ([`Rng::state`]). An all-zero state is rejected, because its sequence would be all zeros.
    pub fn from_state(s: [u64; 4]) -> Option<Self> {
        if s == [0; 4] {
            return None;
        }
        let mut bytes = [0u8; 32];
        for (i, word) in s.iter().enumerate() {
            bytes[i * 8..(i + 1) * 8].copy_from_slice(&word.to_le_bytes());
        }
        Some(Self {
            inner: Xoshiro256PlusPlus::from_seed(bytes),
            draws: 0,
        })
    }

    /// The state, which [`Rng::from_state`] turns back into a generator that continues the same sequence.
    pub fn state(&self) -> [u64; 4] {
        let bytes = self.inner.state();
        core::array::from_fn(|i| {
            u64::from_le_bytes(bytes[i * 8..i * 8 + 8].try_into().expect("8 バイトずつ"))
        })
    }

    /// The next 64 bits.
    pub fn next_u64(&mut self) -> u64 {
        self.draws += 1;
        self.inner.next_u64()
    }

    /// Goes on as if [`Rng::next_u64`] had been called 2^128 times (the standard jump of xoshiro256++). Generators jumped
    /// different numbers of times from one seed give sequences that do not overlap for 2^128 draws each.
    pub fn jump(&mut self) {
        self.draws += 1;
        self.inner.jump();
    }

    /// A decimal in [0.0, 1.0) (uses the upper 53 bits; the same state gives the same value on every platform).
    pub fn unit_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// An integer in `min..=max` (both ends included). If `min > max`, returns `min` (the generator does not advance).
    ///
    /// Maps into the range with Lemire's method (multiplication with rejection) to avoid bias. On every platform, the same
    /// state gives the same value and consumes the same number of outputs.
    pub fn range_inclusive(&mut self, min: i64, max: i64) -> i64 {
        if min > max {
            return min;
        }
        // The size of the range (when it cannot be represented in `u64`, it is 2^64, which becomes 0)
        let span = (max as u64).wrapping_sub(min as u64).wrapping_add(1);
        if span == 0 {
            return self.next_u64() as i64;
        }
        let mut m = u128::from(self.next_u64()) * u128::from(span);
        let mut low = m as u64;
        if low < span {
            let threshold = span.wrapping_neg() % span;
            while low < threshold {
                m = u128::from(self.next_u64()) * u128::from(span);
                low = m as u64;
            }
        }
        min.wrapping_add((m >> 64) as u64 as i64)
    }
}

/// The most named random streams one VM can hold.
pub(crate) const MAX_STREAMS: usize = 64;
/// The longest name of a random stream (bytes).
pub(crate) const MAX_STREAM_NAME: usize = 64;

/// Why a named random stream could not be lent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StreamError {
    /// The name is empty or longer than [`MAX_STREAM_NAME`] bytes.
    InvalidName(String),
    /// Making the stream would exceed [`MAX_STREAMS`].
    TooMany,
}

/// The main random generator and the named streams of one VM. Included in saves and undone by rollback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RngSet {
    pub main: Rng,
    /// Named streams are made from this when first used, so it is saved too (a stream made after loading must not depend
    /// on the seed of the loading VM).
    seed: u64,
    streams: alloc::collections::BTreeMap<Box<str>, Rng>,
}

impl RngSet {
    pub(crate) fn from_seed(seed: u64) -> Self {
        Self {
            main: Rng::from_seed(seed),
            seed,
            streams: alloc::collections::BTreeMap::new(),
        }
    }

    /// Rebuilds one from saved states. `None` if a state is all zero, a name is invalid, the names repeat or there are
    /// too many.
    pub(crate) fn from_parts(
        main: [u64; 4],
        seed: u64,
        streams: &[(String, [u64; 4])],
    ) -> Option<Self> {
        if streams.len() > MAX_STREAMS {
            return None;
        }
        let mut map = alloc::collections::BTreeMap::new();
        for (name, state) in streams {
            if !valid_stream_name(name)
                || map
                    .insert(name.as_str().into(), Rng::from_state(*state)?)
                    .is_some()
            {
                return None;
            }
        }
        Some(Self {
            main: Rng::from_state(main)?,
            seed,
            streams: map,
        })
    }

    pub(crate) fn seed(&self) -> u64 {
        self.seed
    }

    #[cfg(feature = "dev")]
    /// How many times the generators were drawn from since they were made (copies carry the count).
    pub(crate) fn draws(&self) -> u64 {
        self.streams
            .values()
            .fold(self.main.draws, |n, r| n.saturating_add(r.draws))
    }

    /// The states of the named streams, in name order.
    pub(crate) fn stream_states(&self) -> Vec<(String, [u64; 4])> {
        self.streams
            .iter()
            .map(|(n, r)| (n.to_string(), r.state()))
            .collect()
    }

    /// The named stream `name`, made on first use.
    pub(crate) fn stream(&mut self, name: &str) -> Result<&mut Rng, StreamError> {
        if !valid_stream_name(name) {
            return Err(StreamError::InvalidName(name.to_string()));
        }
        if !self.streams.contains_key(name) {
            if self.streams.len() >= MAX_STREAMS {
                return Err(StreamError::TooMany);
            }
            let rng = Rng::from_seed(self.seed ^ stream_key(name));
            self.streams.insert(name.into(), rng);
        }
        Ok(self.streams.get_mut(name).expect("inserted above"))
    }
}

fn valid_stream_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_STREAM_NAME
}

/// FNV-1a (64 bits) of `"yomi-rng-stream:" + name`. Fixed by the specification, so the same name gives the same stream on
/// every platform.
fn stream_key(name: &str) -> u64 {
    b"yomi-rng-stream:"
        .iter()
        .chain(name.as_bytes())
        .fold(0xcbf2_9ce4_8422_2325, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    // @spec: rand.prng
    #[test]
    fn the_sequence_is_xoshiro256_plus_plus_seeded_by_splitmix64_and_mapped_by_multiplication() {
        // Worked out by hand from the published algorithms, so a change of the generator or of the mapping shows here
        let mut r = Rng::from_seed(1);
        assert_eq!(
            r.state(),
            [
                0x910a_2dec_8902_5cc1,
                0xbeeb_8da1_658e_ec67,
                0xf893_a2ee_fb32_555e,
                0x71c1_8690_ee42_c90b
            ]
        );
        assert_eq!(r.next_u64(), 0xcfc5_d07f_6f03_c29b);
        assert_eq!(r.next_u64(), 0xbf42_4132_963f_e08d);
        assert_eq!(r.next_u64(), 0x19a3_7d57_57aa_f520);

        let mut r = Rng::from_seed(1);
        let dice: Vec<i64> = (0..8).map(|_| r.range_inclusive(1, 6)).collect();
        assert_eq!(dice, [5, 5, 1, 5, 2, 4, 6, 4]);
    }

    #[test]
    fn same_seed_returns_same_sequence_and_different_seed_different_one() {
        let mut a = Rng::from_seed(1);
        let mut b = Rng::from_seed(1);
        let mut c = Rng::from_seed(2);
        let xs: Vec<u64> = (0..8).map(|_| a.next_u64()).collect();
        let ys: Vec<u64> = (0..8).map(|_| b.next_u64()).collect();
        let zs: Vec<u64> = (0..8).map(|_| c.next_u64()).collect();
        assert_eq!(xs, ys);
        assert_ne!(xs, zs);
    }

    #[test]
    fn state_is_never_zero_even_with_seed_0() {
        let r = Rng::from_seed(0);
        assert_ne!(r.state(), [0; 4]);
        assert!(Rng::from_state([0; 4]).is_none());
    }

    #[test]
    fn rebuilding_from_state_gives_same_continuing_sequence() {
        let mut a = Rng::from_seed(5);
        a.next_u64();
        let mut b = Rng::from_state(a.state()).expect("0 でない状態");
        let xs: Vec<u64> = (0..8).map(|_| a.next_u64()).collect();
        let ys: Vec<u64> = (0..8).map(|_| b.next_u64()).collect();
        assert_eq!(xs, ys);
    }

    #[test]
    fn range_random_includes_both_ends_and_stays_in_range() {
        let mut r = Rng::from_seed(7);
        let mut seen = [false; 6];
        for _ in 0..2_000 {
            let v = r.range_inclusive(1, 6);
            assert!((1..=6).contains(&v));
            seen[(v - 1) as usize] = true;
        }
        assert!(
            seen.iter().all(|&s| s),
            "両端を含む 1 から 6 のすべてが出る"
        );
    }

    #[test]
    fn single_value_range_returns_that_value() {
        let mut r = Rng::from_seed(3);
        for _ in 0..10 {
            assert_eq!(r.range_inclusive(5, 5), 5);
            assert_eq!(r.range_inclusive(i64::MIN, i64::MIN), i64::MIN);
            assert_eq!(r.range_inclusive(i64::MAX, i64::MAX), i64::MAX);
        }
    }

    #[test]
    fn works_over_full_and_negative_integer_ranges() {
        let mut r = Rng::from_seed(11);
        for _ in 0..200 {
            let _ = r.range_inclusive(i64::MIN, i64::MAX);
            let v = r.range_inclusive(-10, -3);
            assert!((-10..=-3).contains(&v));
            let w = r.range_inclusive(i64::MIN, i64::MIN + 2);
            assert!((i64::MIN..=i64::MIN + 2).contains(&w));
        }
    }

    #[test]
    fn sequence_from_fixed_seed_does_not_change() {
        // The sequence must be the same across platforms and versions (fixed for each format version).
        let mut r = Rng::from_seed(0);
        let first: Vec<u64> = (0..3).map(|_| r.next_u64()).collect();
        let mut again = Rng::from_seed(0);
        let second: Vec<u64> = (0..3).map(|_| again.next_u64()).collect();
        assert_eq!(first, second);
        assert_eq!(
            first,
            vec![FIXED[0], FIXED[1], FIXED[2]],
            "実測値: {first:x?}"
        );
    }

    #[test]
    fn named_streams_are_independent_of_each_other_and_of_main() {
        let mut a = RngSet::from_seed(9);
        let mut b = RngSet::from_seed(9);
        for _ in 0..5 {
            a.main.next_u64();
            a.stream("other").expect("valid").next_u64();
        }
        let xs: Vec<u64> = (0..4)
            .map(|_| a.stream("drop").expect("valid").next_u64())
            .collect();
        let ys: Vec<u64> = (0..4)
            .map(|_| b.stream("drop").expect("valid").next_u64())
            .collect();
        assert_eq!(xs, ys);
        assert_ne!(xs[0], RngSet::from_seed(9).main.next_u64());
    }

    #[test]
    fn stream_names_and_count_are_limited() {
        let mut r = RngSet::from_seed(1);
        assert!(matches!(r.stream(""), Err(StreamError::InvalidName(_))));
        assert!(r.stream(&"a".repeat(65)).is_err());
        assert!(r.stream(&"a".repeat(64)).is_ok());
        for i in 0..63 {
            r.stream(&format!("s{i}")).expect("under the limit");
        }
        assert!(matches!(r.stream("one-more"), Err(StreamError::TooMany)));
        assert!(r.stream("s0").is_ok(), "existing streams are still lent");
    }

    #[test]
    fn rebuilding_from_parts_keeps_streams() {
        let mut a = RngSet::from_seed(4);
        a.stream("x").expect("valid").next_u64();
        let mut b =
            RngSet::from_parts(a.main.state(), a.seed(), &a.stream_states()).expect("valid parts");
        assert_eq!(a, b);
        assert_eq!(
            a.stream("x").expect("valid").next_u64(),
            b.stream("x").expect("valid").next_u64()
        );
        assert!(RngSet::from_parts(a.main.state(), 4, &[("".into(), [1, 2, 3, 4])]).is_none());
    }

    #[test]
    fn stream_key_is_fnv1a_of_prefixed_name() {
        assert_eq!(stream_key("drop"), 0xb43e374ddc8aa89d);
    }

    /// The first 3 outputs of `Rng::from_seed(0)` (matching the reference implementation; if the implementation changes,
    /// increase the format version).
    const FIXED: [u64; 3] = [
        0x5317_5d61_490b_23df,
        0x61da_6f3d_c380_d507,
        0x5c0f_df91_ec9a_7bfc,
    ];
}
