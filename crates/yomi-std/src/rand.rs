//! The `rand` package: integers in a range, chances, weighted picks and picks without repeats. Random queries only
//! (`spec/packages/rand.md`), so scripts call them in expressions and in `fn`.
//!
//! Every function takes `stream` last: the empty string is the main stream (the one `random` uses), any other name a
//! named stream of the core.

use std::collections::HashSet;

use yomi_core::{CommandError, Ctx, Fixed, Package, PackageReg, Rng, Rngs, Value};

/// The `rand` package.
pub struct Rand;

impl Package for Rand {
    const NAME: &'static str = "rand";
    const STD: bool = true;
    const RULES_VERSION: u32 = 1;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        let stream = || [("stream", Value::Str("".into()))];
        reg.query_random(
            "rand::between",
            |_: &Ctx<Rand>, rngs: &mut Rngs, min: i64, max: i64, stream: String| {
                if min > max {
                    return Err(CommandError::with_code(
                        "rand.bounds_reversed",
                        [("min", min.into()), ("max", max.into())],
                    ));
                }
                Ok(rngs.main_or_stream(&stream)?.range_inclusive(min, max))
            },
        )
        .doc("min 以上 max 以下の整数（両端を含む）")
        .param_names(&["min", "max", "stream"])
        .defaults(&stream());
        reg.query_random(
            "rand::unit",
            |_: &Ctx<Rand>, rngs: &mut Rngs, stream: String| {
                Ok::<_, CommandError>(rngs.main_or_stream(&stream)?.unit_f64())
            },
        )
        .doc("0.0 以上 1.0 未満の小数")
        .param_names(&["stream"])
        .defaults(&stream());
        reg.query_random(
            "rand::unit_fx",
            |_: &Ctx<Rand>, rngs: &mut Rngs, stream: String| {
                let bits = rngs.main_or_stream(&stream)?.next_u64() >> 48;
                Ok::<_, CommandError>(Fixed::from_bits(bits as i64))
            },
        )
        .doc("0 以上 1 未満の固定小数点")
        .param_names(&["stream"])
        .defaults(&stream());
        reg.query_random(
            "rand::ratio",
            |_: &Ctx<Rand>, rngs: &mut Rngs, n: i64, d: i64, stream: String| {
                if d <= 0 || n < 0 || n > d {
                    return Err(CommandError::with_code(
                        "rand.invalid_ratio",
                        [("n", n.into()), ("d", d.into())],
                    ));
                }
                Ok(rngs.main_or_stream(&stream)?.range_inclusive(0, d - 1) < n)
            },
        )
        .doc("確率 n / d で true")
        .param_names(&["n", "d", "stream"])
        .defaults(&stream());
        reg.query_random(
            "rand::weighted",
            |_: &Ctx<Rand>, rngs: &mut Rngs, weights: Vec<i64>, stream: String| {
                let total = total_weight(&weights)?;
                let r = rngs.main_or_stream(&stream)?.range_inclusive(0, total - 1);
                Ok::<_, CommandError>(pick_weighted(&weights, r))
            },
        )
        .charge_by_size()
        .doc("重みに比例して添字を 1 つ選ぶ")
        .param_names(&["weights", "stream"])
        .defaults(&stream());
        reg.query_random(
            "rand::sample",
            |_: &Ctx<Rand>, rngs: &mut Rngs, n: i64, k: i64, stream: String| {
                if n < 0 || k < 0 || k > n {
                    return Err(CommandError::with_code(
                        "rand.invalid_sample",
                        [("n", n.into()), ("k", k.into())],
                    ));
                }
                if k == 0 {
                    return Ok(Vec::new());
                }
                Ok(sample(rngs.main_or_stream(&stream)?, n, k))
            },
        )
        .charge_by_size()
        .doc("0 以上 n 未満から重ならない k 個を、引いた順に返す")
        .param_names(&["n", "k", "stream"])
        .defaults(&stream());
    }
}

/// The sum of the weights, checked: no negative weight, at least one positive, and it fits in `int`.
fn total_weight(weights: &[i64]) -> Result<i64, CommandError> {
    let len = || ("len", (weights.len() as i64).into());
    let mut total: i64 = 0;
    for (i, &w) in weights.iter().enumerate() {
        if w < 0 {
            return Err(CommandError::with_code(
                "rand.negative_weight",
                [("index", (i as i64).into()), ("weight", w.into())],
            ));
        }
        total = total
            .checked_add(w)
            .ok_or_else(|| CommandError::with_code("rand.weights_too_large", [len()]))?;
    }
    if total == 0 {
        return Err(CommandError::with_code("rand.no_weight", [len()]));
    }
    Ok(total)
}

/// The first index where the running sum of the weights goes past `r` (`0 <= r < total`).
fn pick_weighted(weights: &[i64], r: i64) -> i64 {
    let mut sum = 0;
    for (i, &w) in weights.iter().enumerate() {
        sum += w;
        if sum > r {
            return i as i64;
        }
    }
    unreachable!("r is below the total of the weights")
}

/// Floyd's method: `k` distinct values in `0..n`, in the order drawn (`0 < k <= n`).
fn sample(rng: &mut Rng, n: i64, k: i64) -> Vec<i64> {
    let mut picked = Vec::with_capacity(k as usize);
    let mut seen = HashSet::with_capacity(k as usize);
    for j in n - k..n {
        let t = rng.range_inclusive(0, j);
        let v = if seen.contains(&t) { j } else { t };
        seen.insert(v);
        picked.push(v);
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weighted_pick_follows_running_sums_and_skips_zero_weights() {
        let ws = [0, 3, 0, 2];
        let picks: Vec<i64> = (0..5).map(|r| pick_weighted(&ws, r)).collect();
        assert_eq!(picks, [1, 1, 1, 3, 3]);
    }

    #[test]
    fn total_weight_rejects_bad_weights() {
        assert_eq!(total_weight(&[1, 2]), Ok(3));
        assert_eq!(total_weight(&[]).unwrap_err().code(), "rand.no_weight");
        assert_eq!(total_weight(&[0, 0]).unwrap_err().code(), "rand.no_weight");
        assert_eq!(
            total_weight(&[1, -1]).unwrap_err().code(),
            "rand.negative_weight"
        );
        assert_eq!(
            total_weight(&[i64::MAX, 1]).unwrap_err().code(),
            "rand.weights_too_large"
        );
    }
}
