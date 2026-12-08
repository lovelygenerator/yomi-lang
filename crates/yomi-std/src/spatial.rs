//! The `spatial` package: finds near points, pairs of points within a distance and pairs of overlapping circles. Query
//! commands only (`spec/packages/spatial.md`).
//!
//! Pairs are found through a temporary grid made at each call (the cell size is the distance searched for; the points are
//! sorted by cell), so that only points in the same or neighbouring cells are compared. Distances are compared exactly in 128 bits, and results are
//! sorted, so the result does not depend on which points the grid compares.

use yomi_core::{CommandError, Ctx, DiagArg, Package, PackageReg, YomiType};

/// A pair of points, by their indices (`spatial.Pair`, `a < b`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, YomiType)]
#[yomi(namespace = "spatial")]
pub struct Pair {
    /// The smaller index.
    pub a: i64,
    /// The larger index.
    pub b: i64,
}

/// The `spatial` package.
pub struct Spatial;

impl Package for Spatial {
    const NAME: &'static str = "spatial";
    const STD: bool = true;
    const RULES_VERSION: u32 = 1;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        reg.ty::<Pair>();
        reg.query(
            "spatial::pairs_within",
            |_: &Ctx<Spatial>, xs: Vec<i64>, ys: Vec<i64>, r: i64| {
                let cmd = "spatial::pairs_within";
                same_lengths(cmd, &xs, &ys, &[])?;
                let r = radius(cmd, r)?;
                let limit = r * r;
                Ok::<_, CommandError>(pairs(&xs, &ys, r, |_, _, d| d <= limit))
            },
        )
        .charge_by_size()
        .doc("距離が r 以下の点の組すべて（(a, b) の昇順）")
        .param_names(&["xs", "ys", "r"]);
        reg.query(
            "spatial::overlaps",
            |_: &Ctx<Spatial>, xs: Vec<i64>, ys: Vec<i64>, rs: Vec<i64>| {
                let cmd = "spatial::overlaps";
                same_lengths(cmd, &xs, &ys, &[("rs", &rs)])?;
                let rs = rs
                    .iter()
                    .map(|&r| radius(cmd, r))
                    .collect::<Result<Vec<u128>, _>>()?;
                let cell = 2 * rs.iter().copied().max().unwrap_or(0);
                Ok::<_, CommandError>(pairs(&xs, &ys, cell, |a, b, d| {
                    let s = rs[a] + rs[b];
                    d < s * s
                }))
            },
        )
        .charge_by_size()
        .doc("半径 rs[i] の円が重なる組すべて（距離が半径の和より小さい。(a, b) の昇順）")
        .param_names(&["xs", "ys", "rs"]);
        reg.query(
            "spatial::within",
            |_: &Ctx<Spatial>, xs: Vec<i64>, ys: Vec<i64>, x: i64, y: i64, r: i64| {
                let cmd = "spatial::within";
                same_lengths(cmd, &xs, &ys, &[])?;
                let r = radius(cmd, r)?;
                Ok::<_, CommandError>(
                    (0..xs.len())
                        .filter(|&i| dist2(xs[i], ys[i], x, y).is_some_and(|d| d <= r * r))
                        .map(|i| i as i64)
                        .collect::<Vec<i64>>(),
                )
            },
        )
        .charge_by_size()
        .doc("点 (x, y) からの距離が r 以下の点の添字（昇順）")
        .param_names(&["xs", "ys", "x", "y", "r"]);
        reg.query(
            "spatial::nearest",
            |_: &Ctx<Spatial>, xs: Vec<i64>, ys: Vec<i64>, x: i64, y: i64, r: i64| {
                let cmd = "spatial::nearest";
                same_lengths(cmd, &xs, &ys, &[])?;
                let r = radius(cmd, r)?;
                Ok::<_, CommandError>(
                    (0..xs.len())
                        .filter_map(|i| Some((dist2(xs[i], ys[i], x, y)?, i)))
                        .filter(|&(d, _)| d <= r * r)
                        .min()
                        .map(|(_, i)| i as i64),
                )
            },
        )
        .charge_by_size()
        .doc("点 (x, y) からの距離が r 以下で最も近い点の添字（同じ距離なら添字の小さいほう）")
        .param_names(&["xs", "ys", "x", "y", "r"]);
        reg.query(
            "spatial::in_rect",
            |_: &Ctx<Spatial>, xs: Vec<i64>, ys: Vec<i64>, x: i64, y: i64, w: i64, h: i64| {
                let cmd = "spatial::in_rect";
                same_lengths(cmd, &xs, &ys, &[])?;
                size(cmd, w, h)?;
                Ok::<_, CommandError>(
                    (0..xs.len())
                        .filter(|&i| spans_overlap(x, w, xs[i], 1) && spans_overlap(y, h, ys[i], 1))
                        .map(|i| i as i64)
                        .collect::<Vec<i64>>(),
                )
            },
        )
        .charge_by_size()
        .doc("矩形 (x, y, w, h) が含む点の添字（昇順）")
        .param_names(&["xs", "ys", "x", "y", "w", "h"]);
        reg.query(
            "spatial::rect_overlaps",
            |_: &Ctx<Spatial>, xs: Vec<i64>, ys: Vec<i64>, ws: Vec<i64>, hs: Vec<i64>| {
                let cmd = "spatial::rect_overlaps";
                same_lengths(cmd, &xs, &ys, &[("ws", &ws), ("hs", &hs)])?;
                for i in 0..xs.len() {
                    size(cmd, ws[i], hs[i])?;
                }
                Ok::<_, CommandError>(rect_pairs(&xs, &ys, &ws, &hs))
            },
        )
        .charge_by_size()
        .doc("重なる矩形の組すべて（辺が接するだけの組は含まない。(a, b) の昇順）")
        .param_names(&["xs", "ys", "ws", "hs"]);
    }
}

/// Checks that `xs`, `ys` and the `others` (named `rs`, `ws` or `hs`) have the same length.
fn same_lengths(
    cmd: &str,
    xs: &[i64],
    ys: &[i64],
    others: &[(&str, &[i64])],
) -> Result<(), CommandError> {
    if xs.len() == ys.len() && others.iter().all(|(_, v)| v.len() == xs.len()) {
        return Ok(());
    }
    let len = |name: &str| {
        others
            .iter()
            .find(|(n, _)| *n == name)
            .map_or_else(|| DiagArg::from(""), |(_, v)| DiagArg::from(v.len() as i64))
    };
    Err(CommandError::with_code(
        "spatial.length_mismatch",
        [
            ("command", cmd.into()),
            ("xs", (xs.len() as i64).into()),
            ("ys", (ys.len() as i64).into()),
            ("rs", len("rs")),
            ("ws", len("ws")),
            ("hs", len("hs")),
        ],
    ))
}

/// Checks that a rectangle's size is not negative.
fn size(cmd: &str, w: i64, h: i64) -> Result<(), CommandError> {
    if w >= 0 && h >= 0 {
        return Ok(());
    }
    Err(CommandError::with_code(
        "spatial.negative_size",
        [("command", cmd.into()), ("w", w.into()), ("h", h.into())],
    ))
}

/// Whether the half-open ranges `[a, a + aw)` and `[b, b + bw)` overlap (exactly, in `i128`).
fn spans_overlap(a: i64, aw: i64, b: i64, bw: i64) -> bool {
    let (a, aw, b, bw) = (a as i128, aw as i128, b as i128, bw as i128);
    aw > 0 && bw > 0 && a < b + bw && b < a + aw
}

/// The pairs `(a, b)` (`a < b`) of overlapping rectangles, in ascending order. Sweeps along `x`: the rectangles sorted by
/// their left edge, keeping those whose right edge is still ahead.
fn rect_pairs(xs: &[i64], ys: &[i64], ws: &[i64], hs: &[i64]) -> Vec<Pair> {
    let mut order: Vec<usize> = (0..xs.len()).filter(|&i| ws[i] > 0 && hs[i] > 0).collect();
    order.sort_unstable_by_key(|&i| (xs[i], i));
    let right = |i: usize| xs[i] as i128 + ws[i] as i128;
    let mut active: Vec<usize> = Vec::new();
    let mut out = Vec::new();
    for &i in &order {
        active.retain(|&j| right(j) > xs[i] as i128);
        for &j in &active {
            if spans_overlap(ys[i], hs[i], ys[j], hs[j]) {
                let (a, b) = if i < j { (i, j) } else { (j, i) };
                out.push(Pair {
                    a: a as i64,
                    b: b as i64,
                });
            }
        }
        active.push(i);
    }
    out.sort_unstable();
    out
}

fn radius(cmd: &str, r: i64) -> Result<u128, CommandError> {
    u128::try_from(r).map_err(|_| {
        CommandError::with_code(
            "spatial.negative_radius",
            [("command", cmd.into()), ("r", r.into())],
        )
    })
}

/// The square of the distance between two points (`None` if it does not fit in 128 bits, which is farther than any
/// distance compared with it).
fn dist2(x1: i64, y1: i64, x2: i64, y2: i64) -> Option<u128> {
    let dx = (x1 as i128 - x2 as i128).unsigned_abs();
    let dy = (y1 as i128 - y2 as i128).unsigned_abs();
    (dx * dx).checked_add(dy * dy)
}

/// The pairs `(a, b)` (`a < b`) whose points are at most `reach` apart on each axis and for which `keep(a, b, distance²)`
/// holds, in ascending order.
fn pairs(
    xs: &[i64],
    ys: &[i64],
    reach: u128,
    keep: impl Fn(usize, usize, u128) -> bool,
) -> Vec<Pair> {
    // The points sorted by their cell (and index): the points of a row of three neighbouring cells are a contiguous
    // range, found by binary search, so no table is made
    let cell = i128::try_from(reach.max(1)).unwrap_or(i128::MAX);
    // The cell number is at most the coordinate in size, so it fits in an `i64`
    let key = |v: i64| (v as i128).div_euclid(cell) as i64;
    let mut order: Vec<(i64, i64, u32)> = (0..xs.len())
        .map(|i| (key(xs[i]), key(ys[i]), i as u32))
        .collect();
    order.sort_unstable();
    let mut out = Vec::new();
    let mut start = 0;
    while start < order.len() {
        let (cx, cy, _) = order[start];
        let end = start + order[start..].partition_point(|&(x, y, _)| (x, y) == (cx, cy));
        for nx in cx.saturating_sub(1)..=cx.saturating_add(1) {
            let (y0, y1) = (cy.saturating_sub(1), cy.saturating_add(1));
            let lo = order.partition_point(|&(x, y, _)| (x, y) < (nx, y0));
            let hi = order.partition_point(|&(x, y, _)| (x, y) <= (nx, y1));
            for &(_, _, a) in &order[start..end] {
                let a = a as usize;
                for &(_, _, b) in &order[lo..hi] {
                    let b = b as usize;
                    if b > a
                        && let Some(d) = dist2(xs[a], ys[a], xs[b], ys[b])
                        && keep(a, b, d)
                    {
                        out.push(Pair {
                            a: a as i64,
                            b: b as i64,
                        });
                    }
                }
            }
        }
        start = end;
    }
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(n: usize, spread: i64, seed: u64) -> (Vec<i64>, Vec<i64>) {
        let mut s = seed;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s % (2 * spread as u64 + 1)) as i64 - spread
        };
        (0..n).map(|_| (next(), next())).unzip()
    }

    fn brute(xs: &[i64], ys: &[i64], keep: impl Fn(usize, usize, u128) -> bool) -> Vec<Pair> {
        let mut out = Vec::new();
        for a in 0..xs.len() {
            for b in a + 1..xs.len() {
                if let Some(d) = dist2(xs[a], ys[a], xs[b], ys[b])
                    && keep(a, b, d)
                {
                    out.push(Pair {
                        a: a as i64,
                        b: b as i64,
                    });
                }
            }
        }
        out
    }

    #[test]
    fn sweep_finds_the_same_rectangle_pairs_as_comparing_all() {
        for (seed, spread, big) in [(1, 100, 20), (2, 1000, 300), (3, 1 << 40, 1 << 38)] {
            let (xs, ys) = points(300, spread, seed);
            let (ws, hs) = points(300, big, seed + 10);
            let (ws, hs): (Vec<i64>, Vec<i64>) = (
                ws.iter().map(|w| w.abs()).collect(),
                hs.iter().map(|h| h.abs()).collect(),
            );
            let mut expected = Vec::new();
            for a in 0..xs.len() {
                for b in a + 1..xs.len() {
                    if spans_overlap(xs[a], ws[a], xs[b], ws[b])
                        && spans_overlap(ys[a], hs[a], ys[b], hs[b])
                    {
                        expected.push(Pair {
                            a: a as i64,
                            b: b as i64,
                        });
                    }
                }
            }
            assert_eq!(rect_pairs(&xs, &ys, &ws, &hs), expected, "seed {seed}");
        }
    }

    #[test]
    fn rectangles_are_half_open_and_exact_at_the_edges() {
        assert!(!spans_overlap(0, 10, 10, 5));
        assert!(spans_overlap(0, 10, 9, 5));
        assert!(!spans_overlap(0, 0, 0, 5));
        assert!(spans_overlap(i64::MAX - 1, i64::MAX, i64::MAX, 1));
    }

    #[test]
    fn grid_finds_the_same_pairs_as_comparing_all() {
        for (seed, spread, r) in [
            (1, 1000, 0),
            (2, 1000, 1),
            (3, 1000, 77),
            (4, 50, 400),
            (5, 1 << 40, 1_i64 << 38),
        ] {
            let (xs, ys) = points(300, spread, seed);
            let r = r as u128;
            assert_eq!(
                pairs(&xs, &ys, r, |_, _, d| d <= r * r),
                brute(&xs, &ys, |_, _, d| d <= r * r),
                "seed {seed}"
            );
            let rs: Vec<u128> = (0..xs.len()).map(|i| (i as u128 * 7) % (r + 1)).collect();
            let reach = 2 * rs.iter().copied().max().unwrap_or(0);
            let overlap = |a: usize, b: usize, d: u128| d < (rs[a] + rs[b]) * (rs[a] + rs[b]);
            assert_eq!(
                pairs(&xs, &ys, reach, overlap),
                brute(&xs, &ys, overlap),
                "seed {seed}"
            );
        }
    }
}
