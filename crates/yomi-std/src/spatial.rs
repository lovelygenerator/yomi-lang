//! The `spatial` package: finds near points, pairs of points within a distance and pairs of overlapping circles. Query
//! commands only (`spec/packages/spatial.md`).
//!
//! Pairs are found through a temporary grid made at each call (the cell size is the distance searched for; the points are
//! sorted by cell), so that only points in the same or neighbouring cells are compared. Distances are compared exactly in 128 bits, and results are
//! sorted, so the result does not depend on which points the grid compares.

use crate::prelude::*;

use yomi_core::{CommandError, Ctx, DiagArg, Fixed, Package, PackageReg, Value, YomiType};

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
        register_for::<i64>(reg, "int");
        register_for::<Fixed>(reg, "fixed");
        reg.source(include_str!("spatial.yomi"));
    }
}

/// A coordinate type of the commands (`int` or `fixed`). `fixed` values are compared by their internal integers, which
/// keep their order and equality.
trait Coord:
    yomi_core::FromValue + yomi_core::IntoValue + yomi_core::YomiType + Copy + 'static
{
    fn bits(self) -> i64;
    /// The value in an error's arguments.
    fn arg(self) -> DiagArg;
}

impl Coord for i64 {
    fn bits(self) -> i64 {
        self
    }
    fn arg(self) -> DiagArg {
        self.into()
    }
}

impl Coord for Fixed {
    fn bits(self) -> i64 {
        self.to_bits()
    }
    fn arg(self) -> DiagArg {
        Value::Fixed(self).to_text().into()
    }
}

fn bits<C: Coord>(v: &[C]) -> Vec<i64> {
    v.iter().map(|c| c.bits()).collect()
}

/// Registers the internal commands `spatial::<name>_<suffix>` that the source's generic functions (`spatial.yomi`) call.
fn register_for<C: Coord>(reg: &mut PackageReg<'_, Spatial>, suffix: &str) {
    reg.query(
        &format!("spatial::pairs_within_{suffix}"),
        |ctx: &Ctx<Spatial>, xs: Vec<C>, ys: Vec<C>, r: C| {
            let cmd = "spatial::pairs_within";
            let (xs, ys) = (bits(&xs), bits(&ys));
            same_lengths(cmd, &xs, &ys, &[])?;
            let r = radius(cmd, r)?;
            let limit = r * r;
            with_found(ctx, |f| pairs(f, &xs, &ys, r, |_, _, d| d <= limit))
        },
    )
    .charge_by_size()
    .param_names(&["xs", "ys", "r"])
    .internal();
    reg.query(
        &format!("spatial::overlaps_{suffix}"),
        |ctx: &Ctx<Spatial>, xs: Vec<C>, ys: Vec<C>, rs: Vec<C>| {
            let cmd = "spatial::overlaps";
            let (xs, ys) = (bits(&xs), bits(&ys));
            same_lengths(cmd, &xs, &ys, &[("rs", &bits(&rs))])?;
            let rs = rs
                .iter()
                .map(|&r| radius(cmd, r))
                .collect::<Result<Vec<u128>, _>>()?;
            let cell = 2 * rs.iter().copied().max().unwrap_or(0);
            with_found(ctx, |f| {
                pairs(f, &xs, &ys, cell, |a, b, d| {
                    let s = rs[a] + rs[b];
                    d < s * s
                })
            })
        },
    )
    .charge_by_size()
    .param_names(&["xs", "ys", "rs"])
    .internal();
    reg.query(
        &format!("spatial::within_{suffix}"),
        |_: &Ctx<Spatial>, xs: Vec<C>, ys: Vec<C>, x: C, y: C, r: C| {
            let cmd = "spatial::within";
            let (xs, ys, x, y) = (bits(&xs), bits(&ys), x.bits(), y.bits());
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
    .param_names(&["xs", "ys", "x", "y", "r"])
    .internal();
    reg.query(
        &format!("spatial::nearest_{suffix}"),
        |_: &Ctx<Spatial>, xs: Vec<C>, ys: Vec<C>, x: C, y: C, r: C| {
            let cmd = "spatial::nearest";
            let (xs, ys, x, y) = (bits(&xs), bits(&ys), x.bits(), y.bits());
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
    .param_names(&["xs", "ys", "x", "y", "r"])
    .internal();
    reg.query(
        &format!("spatial::in_rect_{suffix}"),
        |_: &Ctx<Spatial>, xs: Vec<C>, ys: Vec<C>, x: C, y: C, w: C, h: C| {
            let cmd = "spatial::in_rect";
            let (xs, ys) = (bits(&xs), bits(&ys));
            same_lengths(cmd, &xs, &ys, &[])?;
            size(cmd, w, h)?;
            let (x, y, w, h) = (x.bits(), y.bits(), w.bits(), h.bits());
            Ok::<_, CommandError>(
                (0..xs.len())
                    .filter(|&i| spans_overlap(x, w, xs[i], 1) && spans_overlap(y, h, ys[i], 1))
                    .map(|i| i as i64)
                    .collect::<Vec<i64>>(),
            )
        },
    )
    .charge_by_size()
    .param_names(&["xs", "ys", "x", "y", "w", "h"])
    .internal();
    reg.query(
        &format!("spatial::rect_overlaps_{suffix}"),
        |ctx: &Ctx<Spatial>, xs: Vec<C>, ys: Vec<C>, ws: Vec<C>, hs: Vec<C>| {
            let cmd = "spatial::rect_overlaps";
            same_lengths(
                cmd,
                &bits(&xs),
                &bits(&ys),
                &[("ws", &bits(&ws)), ("hs", &bits(&hs))],
            )?;
            for i in 0..xs.len() {
                size(cmd, ws[i], hs[i])?;
            }
            with_found(ctx, |f| {
                rect_pairs(f, &bits(&xs), &bits(&ys), &bits(&ws), &bits(&hs))
            })
        },
    )
    .charge_by_size()
    .param_names(&["xs", "ys", "ws", "hs"])
    .internal();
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
fn size<C: Coord>(cmd: &str, w: C, h: C) -> Result<(), CommandError> {
    if w.bits() >= 0 && h.bits() >= 0 {
        return Ok(());
    }
    Err(CommandError::with_code(
        "spatial.negative_size",
        [("command", cmd.into()), ("w", w.arg()), ("h", h.arg())],
    ))
}

/// Whether the half-open ranges `[a, a + aw)` and `[b, b + bw)` overlap (exactly, in `i128`).
fn spans_overlap(a: i64, aw: i64, b: i64, bw: i64) -> bool {
    let (a, aw, b, bw) = (a as i128, aw as i128, b as i128, bw as i128);
    aw > 0 && bw > 0 && a < b + bw && b < a + aw
}

/// The pairs found so far, and the cost of the comparisons made to find them: many points in one place give a number of
/// pairs, and of comparisons, that grows with the square of the points.
struct Found<'a> {
    pairs: Vec<Pair>,
    /// Comparisons not charged yet (one unit for every 16).
    compared: u64,
    charge: &'a dyn Fn(u64) -> Result<(), CommandError>,
    /// The most pairs that a value can hold. Once there are more, the search ends, and the VM refuses the result.
    most: usize,
}

/// The size of a pair in a script (`Value::approx_bytes`).
const PAIR_BYTES: usize = 40;

/// Runs `find` with the charges and the size limit of a call.
fn with_found(
    ctx: &Ctx<Spatial>,
    find: impl FnOnce(&mut Found<'_>) -> Result<(), CommandError>,
) -> Result<Vec<Pair>, CommandError> {
    let charge = |n| ctx.charge(n);
    let mut found = Found {
        pairs: Vec::new(),
        compared: 0,
        charge: &charge,
        most: ctx.max_value_bytes() / PAIR_BYTES,
    };
    find(&mut found)?;
    found.pairs.sort_unstable();
    Ok(found.pairs)
}

impl Found<'_> {
    /// Adds the cost of `n` comparisons about to be made.
    fn compare(&mut self, n: usize) -> Result<(), CommandError> {
        self.compared += n as u64;
        let units = self.compared / 16;
        self.compared %= 16;
        (self.charge)(units)
    }

    fn push(&mut self, i: usize, j: usize) {
        let (a, b) = (i.min(j) as i64, i.max(j) as i64);
        self.pairs.push(Pair { a, b });
    }

    fn full(&self) -> bool {
        self.pairs.len() > self.most
    }
}

/// The pairs `(a, b)` (`a < b`) of overlapping rectangles, in ascending order. Sweeps along `x`: the rectangles sorted by
/// their left edge, keeping those whose right edge is still ahead.
fn rect_pairs(
    found: &mut Found<'_>,
    xs: &[i64],
    ys: &[i64],
    ws: &[i64],
    hs: &[i64],
) -> Result<(), CommandError> {
    let mut order: Vec<usize> = (0..xs.len()).filter(|&i| ws[i] > 0 && hs[i] > 0).collect();
    order.sort_unstable_by_key(|&i| (xs[i], i));
    let right = |i: usize| xs[i] as i128 + ws[i] as i128;
    let mut active: Vec<usize> = Vec::new();
    for &i in &order {
        found.compare(active.len())?;
        active.retain(|&j| right(j) > xs[i] as i128);
        for &j in &active {
            if spans_overlap(ys[i], hs[i], ys[j], hs[j]) {
                found.push(i, j);
            }
        }
        if found.full() {
            break;
        }
        active.push(i);
    }
    Ok(())
}

fn radius<C: Coord>(cmd: &str, r: C) -> Result<u128, CommandError> {
    u128::try_from(r.bits()).map_err(|_| {
        CommandError::with_code(
            "spatial.negative_radius",
            [("command", cmd.into()), ("r", r.arg())],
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
    found: &mut Found<'_>,
    xs: &[i64],
    ys: &[i64],
    reach: u128,
    keep: impl Fn(usize, usize, u128) -> bool,
) -> Result<(), CommandError> {
    // The points sorted by their cell (and index): the points of a row of three neighbouring cells are a contiguous
    // range, found by binary search, so no table is made
    let cell = i128::try_from(reach.max(1)).unwrap_or(i128::MAX);
    // The cell number is at most the coordinate in size, so it fits in an `i64`
    let key = |v: i64| (v as i128).div_euclid(cell) as i64;
    let mut order: Vec<(i64, i64, u32)> = (0..xs.len())
        .map(|i| (key(xs[i]), key(ys[i]), i as u32))
        .collect();
    order.sort_unstable();
    let mut start = 0;
    while start < order.len() {
        let (cx, cy, _) = order[start];
        let end = start + order[start..].partition_point(|&(x, y, _)| (x, y) == (cx, cy));
        for nx in cx.saturating_sub(1)..=cx.saturating_add(1) {
            let (y0, y1) = (cy.saturating_sub(1), cy.saturating_add(1));
            let lo = order.partition_point(|&(x, y, _)| (x, y) < (nx, y0));
            let hi = order.partition_point(|&(x, y, _)| (x, y) <= (nx, y1));
            for &(_, _, a) in &order[start..end] {
                found.compare(hi - lo)?;
                let a = a as usize;
                for &(_, _, b) in &order[lo..hi] {
                    let b = b as usize;
                    if b > a
                        && let Some(d) = dist2(xs[a], ys[a], xs[b], ys[b])
                        && keep(a, b, d)
                    {
                        found.push(a, b);
                    }
                }
                if found.full() {
                    return Ok(());
                }
            }
        }
        start = end;
    }
    Ok(())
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

    /// The pairs of a search without limits.
    fn all(find: impl FnOnce(&mut Found<'_>) -> Result<(), CommandError>) -> Vec<Pair> {
        let mut found = Found {
            pairs: Vec::new(),
            compared: 0,
            charge: &|_| Ok(()),
            most: usize::MAX,
        };
        find(&mut found).unwrap();
        found.pairs.sort_unstable();
        found.pairs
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
            assert_eq!(
                all(|f| rect_pairs(f, &xs, &ys, &ws, &hs)),
                expected,
                "seed {seed}"
            );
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
                all(|f| pairs(f, &xs, &ys, r, |_, _, d| d <= r * r)),
                brute(&xs, &ys, |_, _, d| d <= r * r),
                "seed {seed}"
            );
            let rs: Vec<u128> = (0..xs.len()).map(|i| (i as u128 * 7) % (r + 1)).collect();
            let reach = 2 * rs.iter().copied().max().unwrap_or(0);
            let overlap = |a: usize, b: usize, d: u128| d < (rs[a] + rs[b]) * (rs[a] + rs[b]);
            assert_eq!(
                all(|f| pairs(f, &xs, &ys, reach, overlap)),
                brute(&xs, &ys, overlap),
                "seed {seed}"
            );
        }
    }
}
