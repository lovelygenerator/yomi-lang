//! Fingerprints of the stop points of a label, and matching a saved list of them against the current script.

use crate::prelude::*;

use super::ResolvedBy;
use crate::base::record::record;
use crate::program::{LabelCode, StopInfo, StopKind, TextPart};

/// The largest distance between two `sim`s for which two bodies still count as similar.
pub(in crate::vm) const SIMILAR_DISTANCE: u32 = 16;
/// The largest product of the lengths for which the longest common subsequence is computed.
const LCS_LIMIT: usize = 4_194_304;

record! {
    /// The fingerprints of the stop points of one label, in script order.
    pub(super) struct LabelPrint {
        pub module: String,
        pub label: String,
        pub stops: Vec<StopPrint>,
    }
}

record! {
    /// The fingerprint of one stop point.
    #[derive(Clone, PartialEq, Eq, Debug)]
    pub(in crate::vm) struct StopPrint {
        pub hash: u64,
        /// `0` is an `@` command, `1` a plain line, `2` a quote line, `3` a choice.
        pub kind: u8,
        pub sim: Option<u64>,
    }
}

pub(in crate::vm) fn kind_code(kind: StopKind) -> u8 {
    match kind {
        StopKind::Plain => 1,
        StopKind::Quote => 2,
        StopKind::Choice => 3,
        _ => 0,
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn push_parts(out: &mut String, parts: &[TextPart]) {
    for p in parts {
        match p {
            TextPart::Lit(s) => out.push_str(s),
            TextPart::Interp => out.push('\u{1}'),
        }
    }
}

/// The body of a stop point for `sim`, or `None` for a stop point without one.
fn body_text(stop: &StopInfo) -> Option<String> {
    let mut out = String::new();
    match stop.kind {
        StopKind::Plain | StopKind::Quote => push_parts(&mut out, &stop.text),
        StopKind::Choice => {
            for o in &stop.choice.as_ref()?.options {
                push_parts(&mut out, &o.text);
                out.push('\u{2}');
            }
        }
        _ => {
            stop.text_arg?;
            push_parts(&mut out, &stop.text);
        }
    }
    Some(out)
}

/// The similarity fingerprint of a body: a majority vote of the hashes of its adjacent pairs of characters.
fn sim(text: &str) -> u64 {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() < 2 {
        return 0;
    }
    let mut counts = [0i32; 64];
    let mut buf = [0u8; 8];
    for w in chars.windows(2) {
        let a = w[0].encode_utf8(&mut buf).len();
        let mut bytes = [0u8; 8];
        bytes[..a].copy_from_slice(&buf[..a]);
        let b = w[1].encode_utf8(&mut buf).len();
        bytes[a..a + b].copy_from_slice(&buf[..b]);
        let h = fnv1a(&bytes[..a + b]);
        for (i, c) in counts.iter_mut().enumerate() {
            *c += if h >> i & 1 == 1 { 1 } else { -1 };
        }
    }
    counts
        .iter()
        .enumerate()
        .filter(|(_, c)| **c > 0)
        .fold(0u64, |acc, (i, _)| acc | 1 << i)
}

pub(in crate::vm) fn stop_print(stop: &StopInfo) -> StopPrint {
    StopPrint {
        hash: stop.hash,
        kind: kind_code(stop.kind),
        sim: body_text(stop).map(|t| sim(&t)),
    }
}

pub(super) fn label_stops(code: &LabelCode) -> Vec<StopPrint> {
    code.stops.iter().map(stop_print).collect()
}

/// Matches the saved stop points (`old`) against the current ones (`new`). For each saved stop point, the index of the
/// current one and how it was found (`Hash`, `Similar` or `Gap`).
pub(super) fn match_stops(
    old: &[StopPrint],
    new: &[StopPrint],
) -> Vec<Option<(usize, ResolvedBy)>> {
    let mut found: Vec<Option<(usize, ResolvedBy)>> = vec![None; old.len()];
    let mut taken = vec![false; new.len()];
    let link = |found: &mut Vec<Option<(usize, ResolvedBy)>>, taken: &mut [bool], o, n, by| {
        found[o] = Some((n, by));
        taken[n] = true;
    };

    // 1. The common head and tail
    let limit = old.len().min(new.len());
    let mut head = 0;
    while head < limit && old[head].hash == new[head].hash {
        link(&mut found, &mut taken, head, head, ResolvedBy::Hash);
        head += 1;
    }
    let mut tail = 0;
    while tail < limit - head && old[old.len() - 1 - tail].hash == new[new.len() - 1 - tail].hash {
        link(
            &mut found,
            &mut taken,
            old.len() - 1 - tail,
            new.len() - 1 - tail,
            ResolvedBy::Hash,
        );
        tail += 1;
    }

    // 2. The longest common subsequence of what is left
    let (o0, o1) = (head, old.len() - tail);
    let (n0, n1) = (head, new.len() - tail);
    let (ol, nl) = (o1 - o0, n1 - n0);
    if ol > 0 && nl > 0 && ol.saturating_mul(nl) <= LCS_LIMIT {
        let w = nl + 1;
        // `len[i * w + j]`: the length of the longest common subsequence of `old[o0..o0 + i]` and `new[n0..n0 + j]`
        let mut len = vec![0u32; (ol + 1) * w];
        for i in 1..=ol {
            for j in 1..=nl {
                len[i * w + j] = if old[o0 + i - 1].hash == new[n0 + j - 1].hash {
                    len[(i - 1) * w + j - 1] + 1
                } else {
                    len[(i - 1) * w + j].max(len[i * w + j - 1])
                };
            }
        }
        let (mut i, mut j) = (ol, nl);
        while i > 0 && j > 0 {
            if old[o0 + i - 1].hash == new[n0 + j - 1].hash {
                link(
                    &mut found,
                    &mut taken,
                    o0 + i - 1,
                    n0 + j - 1,
                    ResolvedBy::Hash,
                );
                i -= 1;
                j -= 1;
            } else if len[(i - 1) * w + j] >= len[i * w + j - 1] {
                i -= 1;
            } else {
                j -= 1;
            }
        }
    }

    // 3. Moved stop points
    for o in 0..old.len() {
        if found[o].is_some() {
            continue;
        }
        let best = (0..new.len())
            .filter(|&n| !taken[n] && new[n].hash == old[o].hash)
            .min_by_key(|&n| (n.abs_diff(o), n));
        if let Some(n) = best {
            link(&mut found, &mut taken, o, n, ResolvedBy::Hash);
        }
    }

    // 4. The gaps between the matched stop points. A stop point matched by moving does not separate gaps.
    let mut anchors: Vec<(usize, usize)> = Vec::new();
    for (o, f) in found.iter().enumerate() {
        if let Some((n, _)) = f
            && anchors.last().is_none_or(|&(_, last)| *n > last)
        {
            anchors.push((o, *n));
        }
    }
    let mut bounds = vec![(None, None)];
    bounds.extend(anchors.iter().map(|&(o, n)| (Some(o), Some(n))));
    for k in 0..bounds.len() {
        let (o_lo, n_lo) = (
            bounds[k].0.map_or(0, |o| o + 1),
            bounds[k].1.map_or(0, |n| n + 1),
        );
        let (o_hi, n_hi) = bounds.get(k + 1).map_or((old.len(), new.len()), |&(o, n)| {
            (o.unwrap_or(0), n.unwrap_or(0))
        });
        let old_gap: Vec<usize> = (o_lo..o_hi).filter(|&o| found[o].is_none()).collect();
        let new_gap: Vec<usize> = (n_lo..n_hi).filter(|&n| !taken[n]).collect();
        if old_gap.is_empty() || new_gap.is_empty() {
            continue;
        }
        let same_count = old_gap.len() == new_gap.len();
        // 4.1 Similar bodies
        let mut floor = 0;
        for &o in &old_gap {
            let Some(os) = old[o].sim else { continue };
            let best = new_gap
                .iter()
                .enumerate()
                .skip(floor)
                .filter(|&(_, &n)| {
                    new[n].kind == old[o].kind
                        && new[n]
                            .sim
                            .is_some_and(|s| (s ^ os).count_ones() <= SIMILAR_DISTANCE)
                })
                .min_by_key(|&(r, &n)| ((new[n].sim.unwrap_or(0) ^ os).count_ones(), r));
            if let Some((r, &n)) = best {
                link(&mut found, &mut taken, o, n, ResolvedBy::Similar);
                floor = r + 1;
            }
        }
        // 4.2 The same rank in a gap of the same size
        if same_count {
            for (r, &o) in old_gap.iter().enumerate() {
                let n = new_gap[r];
                if found[o].is_none() && !taken[n] && new[n].kind == old[o].kind {
                    link(&mut found, &mut taken, o, n, ResolvedBy::Gap);
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(hash: u64, text: &str) -> StopPrint {
        StopPrint {
            hash,
            kind: 1,
            sim: Some(sim(text)),
        }
    }

    #[test]
    fn identical_lists_match_by_hash() {
        let a = [p(1, "one"), p(2, "two"), p(3, "three")];
        let m = match_stops(&a, &a);
        assert!(
            m.iter()
                .enumerate()
                .all(|(i, f)| *f == Some((i, ResolvedBy::Hash)))
        );
    }

    #[test]
    fn an_inserted_line_does_not_shift_the_others() {
        let old = [p(1, "aa"), p(2, "bb"), p(3, "cc")];
        let new = [p(1, "aa"), p(9, "xx"), p(2, "bb"), p(3, "cc")];
        let m = match_stops(&old, &new);
        assert_eq!(m[1], Some((2, ResolvedBy::Hash)));
        assert_eq!(m[2], Some((3, ResolvedBy::Hash)));
    }

    #[test]
    fn a_rewritten_line_is_found_by_similarity_then_by_rank() {
        let old = [
            p(1, "start"),
            p(2, "おはよう、今日はいい天気ですね。散歩に行きませんか？"),
            p(3, "end"),
        ];
        let new = [
            p(1, "start"),
            p(7, "おはよう、今日はいい天気ですね。散歩に行きましょうか？"),
            p(3, "end"),
        ];
        assert_eq!(match_stops(&old, &new)[1], Some((1, ResolvedBy::Similar)));
        let new = [
            p(1, "start"),
            p(7, "宿屋の主人は黙って鍵を差し出した。"),
            p(3, "end"),
        ];
        assert_eq!(match_stops(&old, &new)[1], Some((1, ResolvedBy::Gap)));
    }

    #[test]
    fn an_ambiguous_gap_is_not_guessed() {
        let old = [
            p(1, "start"),
            p(2, "魔王を倒すために、私たちは北の塔へ向かう。"),
            p(3, "end"),
        ];
        let new = [
            p(1, "start"),
            p(7, "宿屋の主人は黙って鍵を差し出した。"),
            p(8, "その剣は、もう使えないんだ。"),
            p(3, "end"),
        ];
        assert_eq!(match_stops(&old, &new)[1], None);
    }

    #[test]
    fn a_moved_line_is_found_by_hash() {
        let old = [p(1, "a"), p(2, "b"), p(3, "c"), p(4, "d")];
        let new = [p(1, "a"), p(3, "c"), p(4, "d"), p(2, "b")];
        assert_eq!(match_stops(&old, &new)[1], Some((3, ResolvedBy::Hash)));
    }

    #[test]
    fn sim_of_a_short_body_is_zero_and_close_bodies_are_close() {
        assert_eq!(sim("a"), 0);
        assert_eq!(sim(""), 0);
        let d = (sim("おはよう、今日はいい天気ですね。")
            ^ sim("おはよう、今日は、いい天気ですね！"))
        .count_ones();
        assert!(d <= SIMILAR_DISTANCE);
    }

    #[test]
    fn every_stop_point_is_matched_once_and_all_equal_ones_are_found() {
        // Every pair of lists of up to four stop points out of three kinds of lines
        let lists: Vec<Vec<StopPrint>> = (0..=4u32)
            .flat_map(|len| (0..3u32.pow(len)).map(move |code| (len, code)))
            .map(|(len, code)| {
                (0..len)
                    .map(|i| StopPrint {
                        hash: u64::from(code / 3u32.pow(i) % 3),
                        kind: 1,
                        sim: None,
                    })
                    .collect()
            })
            .collect();
        for old in &lists {
            for new in &lists {
                let m = match_stops(old, new);
                let mut to: Vec<usize> = m.iter().flatten().map(|(n, _)| *n).collect();
                let matched = to.len();
                to.sort_unstable();
                to.dedup();
                assert_eq!(to.len(), matched, "{old:?} {new:?}: {m:?}");
                let by_hash = m.iter().flatten().filter(|f| f.1 == ResolvedBy::Hash);
                let count = |l: &[StopPrint], h| l.iter().filter(|p| p.hash == h).count();
                let equal: usize = (0..3).map(|h| count(old, h).min(count(new, h))).sum();
                assert_eq!(by_hash.count(), equal, "{old:?} {new:?}: {m:?}");
            }
        }
    }

    fn bare(hash: u64) -> StopPrint {
        StopPrint {
            hash,
            kind: 1,
            sim: None,
        }
    }

    fn bares(hashes: &[u64]) -> Vec<StopPrint> {
        hashes.iter().map(|h| bare(*h)).collect()
    }

    #[test]
    fn stop_points_in_the_same_order_are_matched_before_the_nearest_ones() {
        // `2 3` is in both in this order; the `3` nearest to the old one is before the `2`
        let m = match_stops(&bares(&[1, 2, 3, 4]), &bares(&[5, 3, 2, 3, 6]));
        assert_eq!(
            m,
            [
                None,
                Some((2, ResolvedBy::Hash)),
                Some((3, ResolvedBy::Hash)),
                Some((4, ResolvedBy::Gap)),
            ]
        );
    }

    /// The length of the longest common subsequence, by trying every choice.
    fn longest_common(a: &[StopPrint], b: &[StopPrint]) -> usize {
        match (a.split_first(), b.split_first()) {
            (Some((x, ar)), Some((y, br))) if x.hash == y.hash => 1 + longest_common(ar, br),
            (Some((_, ar)), Some((_, br))) => longest_common(ar, b).max(longest_common(a, br)),
            _ => 0,
        }
    }

    #[test]
    fn as_many_stop_points_as_possible_keep_their_order() {
        // Every pair of lists of up to five stop points out of three kinds of lines
        let lists: Vec<Vec<StopPrint>> = (0..=5u32)
            .flat_map(|len| (0..3u32.pow(len)).map(move |code| (len, code)))
            .map(|(len, code)| {
                (0..len)
                    .map(|i| bare(u64::from(code / 3u32.pow(i) % 3)))
                    .collect()
            })
            .collect();
        for old in &lists {
            for new in &lists {
                let to: Vec<usize> = match_stops(old, new)
                    .iter()
                    .flatten()
                    .filter(|(_, by)| *by == ResolvedBy::Hash)
                    .map(|(n, _)| *n)
                    .collect();
                // The longest run of matches that go forward in both lists
                let mut run = vec![1usize; to.len()];
                for i in 0..to.len() {
                    for j in 0..i {
                        if to[j] < to[i] {
                            run[i] = run[i].max(run[j] + 1);
                        }
                    }
                }
                let kept = run.into_iter().max().unwrap_or(0);
                assert_eq!(kept, longest_common(old, new), "{old:?} {new:?}: {to:?}");
            }
        }
    }

    #[test]
    fn the_common_end_is_matched_in_lists_too_long_to_compare_in_full() {
        let n = 2050;
        assert!(n * n > LCS_LIMIT);
        let mut old: Vec<StopPrint> = (0..n as u64).map(|i| bare(10_000 + i)).collect();
        old.push(bare(1));
        let mut new: Vec<StopPrint> = (0..n as u64).map(|i| bare(20_000 + i)).collect();
        // The same line is also nearer to where it was than the end is
        new.extend(bares(&[1, 30_001, 30_002, 30_003, 1]));
        let m = match_stops(&old, &new);
        assert_eq!(m[n], Some((n + 4, ResolvedBy::Hash)));
        assert!(m[..n].iter().all(Option::is_none));
    }

    #[test]
    fn the_most_similar_body_in_a_gap_is_taken() {
        let with_sim = |hash, sim| StopPrint {
            hash,
            kind: 1,
            sim: Some(sim),
        };
        let old = [with_sim(2, 0b1111)];
        // One bit away, though it has more bits set than the other
        let new = [with_sim(7, 0), with_sim(8, 0b1_1111)];
        assert_eq!(match_stops(&old, &new), [Some((1, ResolvedBy::Similar))]);
    }

    #[test]
    fn a_stop_point_of_another_kind_is_not_taken_by_its_rank() {
        let choice = StopPrint {
            hash: 7,
            kind: 3,
            sim: None,
        };
        assert_eq!(
            match_stops(&[bare(2)], core::slice::from_ref(&choice)),
            [None]
        );
        assert_eq!(
            match_stops(&[bare(1), bare(2)], &[bare(1), choice]),
            [Some((0, ResolvedBy::Hash)), None]
        );
        assert_eq!(
            match_stops(&[bare(2)], &[bare(7)]),
            [Some((0, ResolvedBy::Gap))]
        );
    }

    #[test]
    fn the_kinds_of_stop_points_have_their_own_codes() {
        let codes = [
            StopKind::Plain,
            StopKind::Quote,
            StopKind::Choice,
            StopKind::Command,
        ]
        .map(kind_code);
        assert_eq!(codes, [1, 2, 3, 0]);
    }
}
