//! Hit conditions of breakpoints: a comparison of the hit count with an integer.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// Every n-th hit.
    Every,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HitCondition {
    op: Op,
    n: u64,
}

impl HitCondition {
    /// Parses `N`, `== N`, `!= N`, `< N`, `<= N`, `> N`, `>= N` or `% N`. A bare `N` means `== N`.
    pub fn parse(source: &str) -> Option<HitCondition> {
        let s = source.trim();
        let (op, rest) = [
            ("==", Op::Eq),
            ("!=", Op::Ne),
            ("<=", Op::Le),
            (">=", Op::Ge),
            ("<", Op::Lt),
            (">", Op::Gt),
            ("%", Op::Every),
        ]
        .iter()
        .find_map(|(p, op)| s.strip_prefix(p).map(|r| (*op, r)))
        .unwrap_or((Op::Eq, s));
        let digits = rest.trim();
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n: u64 = digits.parse().ok()?;
        (op != Op::Every || n > 0).then_some(HitCondition { op, n })
    }

    /// Whether the `count`-th hit (counted from 1) stops.
    pub fn stops_at(&self, count: u64) -> bool {
        match self.op {
            Op::Eq => count == self.n,
            Op::Ne => count != self.n,
            Op::Lt => count < self.n,
            Op::Le => count <= self.n,
            Op::Gt => count > self.n,
            Op::Ge => count >= self.n,
            Op::Every => count.is_multiple_of(self.n),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stops(source: &str, counts: std::ops::RangeInclusive<u64>) -> Vec<u64> {
        let h = HitCondition::parse(source).expect("parses");
        counts.filter(|&c| h.stops_at(c)).collect()
    }

    #[test]
    fn a_bare_number_means_equal() {
        assert_eq!(stops("3", 1..=6), [3]);
        assert_eq!(stops(" == 3 ", 1..=6), [3]);
    }

    #[test]
    fn comparisons_and_every_nth_hit() {
        assert_eq!(stops(">= 4", 1..=6), [4, 5, 6]);
        assert_eq!(stops("< 3", 1..=6), [1, 2]);
        assert_eq!(stops("!= 2", 1..=3), [1, 3]);
        assert_eq!(stops("%2", 1..=6), [2, 4, 6]);
    }

    #[test]
    fn malformed_sources_are_refused() {
        for bad in [
            "", "x", "%", "% 0", "1.5", "-1", "> a", ">> 1", "= 1", "1 2",
        ] {
            assert!(HitCondition::parse(bad).is_none(), "{bad:?}");
        }
    }
}
