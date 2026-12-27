//! At each endpoint a dense ordered domain can change membership twice:
//! once at the point itself, then again immediately to its right.
use crate::{
    Rational,
    ir::{Op, Type},
    parse::{Constraint, RationalRange, SetOp},
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RationalSet {
    pub(crate) initial: bool,
    pub(crate) points: BTreeMap<Rational, (bool, bool)>,
}

impl RationalSet {
    pub(crate) fn point(p: Rational) -> Self {
        Self {
            initial: false,
            points: BTreeMap::from([(p, (true, false))]),
        }
    }
    pub(crate) fn all() -> Self {
        Self {
            initial: true,
            points: BTreeMap::new(),
        }
    }

    // For a dense domain, an included open segment has infinitely many points.
    pub(crate) fn finite(&self) -> bool {
        !self.initial && self.points.values().all(|(_, after)| !after)
    }

    pub(crate) fn comparison(op: Op, bound: Rational, reversed: bool) -> Self {
        // Membership immediately before, at, and immediately after the bound.
        let (before, at, after) = match op {
            Op::Eq => (false, true, false),
            Op::Ne => (true, false, true),
            Op::Lt => (true, false, false),
            Op::Le => (true, true, false),
            Op::Gt => (false, false, true),
            Op::Ge => (false, true, true),
            _ => unreachable!("comparison operator"),
        };
        let (before, after) = if reversed {
            (after, before)
        } else {
            (before, after)
        };
        Self {
            initial: before,
            points: BTreeMap::from([(bound, (at, after))]),
        }
    }

    pub(crate) fn from_constraint(constraint: &Constraint) -> Option<(crate::Span, Self)> {
        match constraint {
            Constraint::Rational(span, ranges)
            | Constraint::Extended {
                span,
                rational: Some(ranges),
                ..
            } => Some((*span, Self::from_ranges(ranges))),
            Constraint::Bounds {
                span,
                base: Type::Int,
                ranges,
            } => {
                let spans = ranges
                    .iter()
                    .map(|(lo, hi)| RationalRange {
                        lo: Some(lo.clone().into()),
                        hi: Some(hi.clone().into()),
                        include_lo: true,
                        include_hi: true,
                    })
                    .collect::<Vec<_>>();
                Some((*span, Self::from_ranges(&spans)))
            }
            Constraint::Integer(span, Type::Int, ranges)
                if ranges.iter().all(|range| range.step.is_none()) =>
            {
                let spans = ranges
                    .iter()
                    .map(|range| RationalRange {
                        lo: range.lo.clone().map(Into::into),
                        hi: range.hi.clone().map(Into::into),
                        include_lo: range.include_lo,
                        include_hi: range.include_hi,
                    })
                    .collect::<Vec<_>>();
                Some((*span, Self::from_ranges(&spans)))
            }
            _ => None,
        }
    }

    pub(crate) fn from_ranges(ranges: &[RationalRange]) -> Self {
        // (starts including this point, starts excluding it, ends including
        // this point, ends excluding it). Overlaps count only once in the set.
        let mut events = BTreeMap::<_, [usize; 4]>::new();
        let mut count = 0;
        for r in ranges {
            if let (Some(lo), Some(hi)) = (&r.lo, &r.hi) {
                if lo > hi || lo == hi && !(r.include_lo && r.include_hi) {
                    continue;
                }
            }
            if let Some(lo) = &r.lo {
                events.entry(lo.clone()).or_default()[usize::from(!r.include_lo)] += 1;
            } else {
                count += 1;
            }
            if let Some(hi) = &r.hi {
                events.entry(hi.clone()).or_default()[2 + usize::from(!r.include_hi)] += 1;
            }
        }
        let mut result = Self {
            initial: count > 0,
            points: BTreeMap::new(),
        };
        for (p, [start_at, start_after, end_at, end_before]) in events {
            let at = count + start_at - end_before;
            let after = at + start_after - end_at;
            if (count > 0) != (at > 0) || (at > 0) != (after > 0) {
                result.points.insert(p, (at > 0, after > 0));
            }
            count = after;
        }
        result
    }

    pub(crate) fn contains(&self, n: &Rational) -> bool {
        match self.points.range(..=n).next_back() {
            Some((p, (at, _))) if p == n => *at,
            Some((_, (_, after))) => *after,
            None => self.initial,
        }
    }

    pub(crate) fn combine(&self, other: &Self, op: SetOp) -> Self {
        let apply = |a, b| match op {
            SetOp::Union => a || b,
            SetOp::Intersection => a && b,
            SetOp::Difference => a && !b,
        };
        let (mut a, mut b) = (self.initial, other.initial);
        let mut result = Self {
            initial: apply(a, b),
            points: BTreeMap::new(),
        };
        let mut left = self.points.iter().peekable();
        let mut right = other.points.iter().peekable();
        while left.peek().is_some() || right.peek().is_some() {
            let key = match (left.peek(), right.peek()) {
                (Some((l, _)), Some((r, _))) => l.min(r),
                (Some((l, _)), None) => l,
                (None, Some((r, _))) => r,
                (None, None) => unreachable!(),
            };
            let key = (*key).clone();
            let before = apply(a, b);
            let (at_a, after_a) = left
                .next_if(|(p, _)| **p == key)
                .map_or((a, a), |(_, v)| *v);
            let (at_b, after_b) = right
                .next_if(|(p, _)| **p == key)
                .map_or((b, b), |(_, v)| *v);
            a = after_a;
            b = after_b;
            let (at, after) = (apply(at_a, at_b), apply(a, b));
            if at != before || at != after {
                result.points.insert(key, (at, after));
            }
        }
        result
    }

    pub(crate) fn metadata(&self, member: &str) -> Option<crate::ir::Value> {
        use crate::ir::Value;
        match member {
            "min" if !self.initial => self
                .points
                .first_key_value()
                .filter(|(_, state)| state.0)
                .map(|(p, _)| Value::Rational(p.clone())),
            "max" => self
                .points
                .last_key_value()
                .filter(|(_, state)| **state == (true, false))
                .map(|(p, _)| Value::Rational(p.clone())),
            "size" if self.finite() => Some(Value::Int(self.points.len().into())),
            _ => None,
        }
    }

    pub(crate) fn empty(&self) -> bool {
        !self.initial && self.points.is_empty()
    }

    pub(crate) fn singleton(&self) -> Option<&Rational> {
        if !self.initial && self.points.len() == 1 {
            self.points
                .first_key_value()
                .and_then(|(p, state)| (*state == (true, false)).then_some(p))
        } else {
            None
        }
    }
}
