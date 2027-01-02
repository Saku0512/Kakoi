//! Exact integer sets for closed ranges, points and their set operations.
//! Sorted cuts toggle membership at each boundary. [a..b] contributes a
//! and b + 1. The initial state also represents int and cofinite sets.
use crate::BigInt;
use std::{cmp::Ordering, sync::OnceLock};

#[derive(Clone, Debug, Default)]
pub struct IntegerSet {
    outside: bool,
    cuts: Vec<BigInt>,
    // Cache the cost of traversing all boundary words. Repeated references
    // to the same large type should not need a scan just to check the limit.
    words: usize,
    // A draw checks the population size before selecting a rank. Cache the
    // total independently so a size-only query need not allocate a prefix.
    total: OnceLock<BigInt>,
    // Populated only when ranks in a multi-interval set are selected.
    prefix: OnceLock<Vec<BigInt>>,
}

impl PartialEq for IntegerSet {
    fn eq(&self, other: &Self) -> bool {
        self.outside == other.outside && self.cuts == other.cuts
    }
}
impl Eq for IntegerSet {}
impl PartialOrd for IntegerSet {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for IntegerSet {
    fn cmp(&self, other: &Self) -> Ordering {
        (&self.outside, &self.cuts).cmp(&(&other.outside, &other.cuts))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RankError {
    Infinite,
    OutOfRange,
}

impl IntegerSet {
    pub fn all() -> Self {
        Self {
            outside: true,
            ..Self::default()
        }
    }

    pub fn from_intervals(mut ranges: Vec<(BigInt, BigInt)>) -> Self {
        ranges.sort_unstable();
        let mut cuts: Vec<BigInt> = vec![];
        for (lo, hi) in ranges {
            if hi < lo {
                continue;
            }
            let end = hi + 1u8;
            if let Some(last) = cuts.last_mut() {
                if lo <= *last {
                    if end > *last {
                        *last = end;
                    }
                    continue;
                }
            }
            cuts.extend([lo, end]);
        }
        Self::from_cuts(false, cuts)
    }

    fn from_cuts(outside: bool, cuts: Vec<BigInt>) -> Self {
        let words = cuts.iter().map(|n| 1 + (n.bits() / 64) as usize).sum();
        Self {
            outside,
            cuts,
            words,
            total: OnceLock::new(),
            prefix: OnceLock::new(),
        }
    }

    pub fn contains(&self, value: &BigInt) -> bool {
        self.outside ^ (self.cuts.partition_point(|n| n <= value) % 2 == 1)
    }

    pub fn cardinality(&self) -> Option<BigInt> {
        if self.outside {
            return None;
        }
        Some(
            self.total
                .get_or_init(|| self.pairs().map(|(a, b)| b - a).sum())
                .clone(),
        )
    }

    pub fn minimum(&self) -> Option<&BigInt> {
        if self.outside {
            None
        } else {
            self.cuts.first()
        }
    }

    pub fn maximum(&self) -> Option<BigInt> {
        if self.outside {
            None
        } else {
            self.cuts.last().map(|n| n - 1u8)
        }
    }

    /// Select a zero-based rank in ascending order without walking the values.
    pub fn select(&self, rank: &BigInt) -> Result<BigInt, RankError> {
        if self.outside {
            return Err(RankError::Infinite);
        }
        if rank < &BigInt::ZERO {
            return Err(RankError::OutOfRange);
        }
        if self.cuts.len() > 2 {
            let prefix = self.prefix.get_or_init(|| {
                let mut sum = BigInt::ZERO;
                self.pairs()
                    .map(|(lo, end)| {
                        sum += end - lo;
                        sum.clone()
                    })
                    .collect()
            });
            let index = prefix.partition_point(|total| total <= rank);
            if index == prefix.len() {
                return Err(RankError::OutOfRange);
            }
            let offset = if index == 0 {
                rank.clone()
            } else {
                rank - &prefix[index - 1]
            };
            return Ok(&self.cuts[index * 2] + offset);
        }
        let mut offset = rank.clone();
        for (lo, end) in self.pairs() {
            let count = end - lo;
            if offset < count {
                return Ok(lo + offset);
            }
            offset -= count;
        }
        Err(RankError::OutOfRange)
    }

    pub fn union(&self, other: &Self) -> Self {
        self.combine(other, |a, b| a || b)
    }
    pub fn intersection(&self, other: &Self) -> Self {
        self.combine(other, |a, b| a && b)
    }
    pub fn difference(&self, other: &Self) -> Self {
        self.combine(other, |a, b| a && !b)
    }

    // Consume equal cuts together so adjacent runs never produce a gap.
    fn combine(&self, other: &Self, op: fn(bool, bool) -> bool) -> Self {
        let (mut a, mut b) = (self.outside, other.outside);
        let outside = op(a, b);
        let mut cuts = Vec::new();
        let (mut x, mut y) = (self.cuts.as_slice(), other.cuts.as_slice());
        while !x.is_empty() || !y.is_empty() {
            let cut = match (x.first(), y.first()) {
                (Some(l), Some(r)) => l.min(r),
                (Some(n), None) | (None, Some(n)) => n,
                _ => break,
            };
            let before = op(a, b);
            if x.first() == Some(cut) {
                a = !a;
                x = &x[1..];
            }
            if y.first() == Some(cut) {
                b = !b;
                y = &y[1..];
            }
            if op(a, b) != before {
                cuts.push(cut.clone());
            }
        }
        Self::from_cuts(outside, cuts)
    }

    fn pairs(&self) -> impl Iterator<Item = (&BigInt, &BigInt)> {
        self.cuts.chunks_exact(2).map(|p| (&p[0], &p[1]))
    }
    pub(crate) fn runs(&self) -> impl Iterator<Item = (&BigInt, BigInt)> {
        self.pairs().map(|(lo, end)| (lo, end - 1u8))
    }
    pub(crate) fn inverted(&self) -> bool {
        self.outside
    }
    pub(crate) fn structural_key(&self) -> (bool, &[BigInt]) {
        (self.outside, &self.cuts)
    }
    pub(crate) fn contiguous(&self) -> bool {
        !self.outside && self.cuts.len() == 2
    }
    pub(crate) fn cost(&self) -> usize {
        self.words + 1
    }
}

impl std::fmt::Display for IntegerSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.cuts.is_empty() {
            return f.write_str(if self.outside { "all" } else { "empty" });
        }
        if self.outside {
            f.write_str("all except ")?;
        }
        for (i, (lo, hi)) in self.runs().enumerate() {
            if i > 0 {
                f.write_str(" | ")?;
            }
            write!(f, "{lo}..{hi}")?;
        }
        Ok(())
    }
}
