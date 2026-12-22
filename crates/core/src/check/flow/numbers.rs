//! Integer transfer functions. Copies retain holes. Arithmetic first takes
//! each operand's hull, even when both reads refer to the same binding.
use super::*;

pub(super) fn interval(lo: BigInt, hi: BigInt) -> IntegerSet {
    IntegerSet::from_intervals(vec![(lo, hi)])
}

fn extrema(values: &[BigInt]) -> IntegerSet {
    interval(
        values.iter().min().unwrap().clone(),
        values.iter().max().unwrap().clone(),
    )
}

pub(super) fn comparison(op: Op, a: &IntegerSet, b: &IntegerSet) -> (bool, bool) {
    let (lo, hi) = (a.minimum().unwrap(), a.maximum().unwrap());
    let (l, h) = (b.minimum().unwrap(), b.maximum().unwrap());
    match op {
        Op::Eq | Op::Ne => {
            let equal = a.intersection(b).minimum().is_some();
            let different = lo != l || *lo != hi || *l != h;
            if op == Op::Eq {
                (equal, different)
            } else {
                (different, equal)
            }
        }
        Op::Lt => (lo < &h, &hi >= l),
        Op::Le => (lo <= &h, &hi > l),
        Op::Gt => (&hi > l, lo <= &h),
        Op::Ge => (&hi >= l, lo < &h),
        _ => unreachable!(),
    }
}

// Clip to the input hull first so that a half-line needs no sentinel.
pub(super) fn restriction(a: &IntegerSet, op: Op, k: &BigInt, reverse: bool) -> IntegerSet {
    let lo = a.minimum().unwrap().clone();
    let hi = a.maximum().unwrap();
    match (op, reverse) {
        (Op::Lt, false) | (Op::Gt, true) => interval(lo, k - 1u8),
        (Op::Le, false) | (Op::Ge, true) => interval(lo, k.clone()),
        (Op::Gt, false) | (Op::Lt, true) => interval(k + 1u8, hi),
        (Op::Ge, false) | (Op::Le, true) => interval(k.clone(), hi),
        (Op::Eq, _) => interval(k.clone(), k.clone()),
        (Op::Ne, _) => IntegerSet::all().difference(&interval(k.clone(), k.clone())),
        _ => unreachable!(),
    }
}

impl Flow<'_, '_> {
    pub(super) fn arithmetic(
        &mut self,
        at: Span,
        op: Op,
        a: &IntegerSet,
        b: &IntegerSet,
    ) -> Result<IntegerSet> {
        let (x, y) = (a.minimum().unwrap(), a.maximum().unwrap());
        let (u, v) = (b.minimum().unwrap(), b.maximum().unwrap());
        let z = BigInt::ZERO;
        // Divisors equal to zero have no successful result. The caller
        // handles the case where *all* alternatives require that failure.
        Ok(match op {
            Op::Neg => interval(-y, -x),
            Op::Add => interval(x + u, y + v),
            Op::Sub => interval(x - v, y - u),
            Op::Mul => extrema(&[x * u, x * &v, &y * u, &y * &v]),
            Op::Div | Op::Rem => {
                let (lo, hi) = if u > &z {
                    (u.clone(), v)
                } else if v < z {
                    (-v, -u)
                } else {
                    (1.into(), v.max(-u))
                };
                if op == Op::Div {
                    let mut ends = vec![];
                    for n in [x, &y] {
                        if u < &z {
                            ends.extend([-(n / &lo), -(n / &hi)]);
                        }
                        if b.maximum().unwrap() > z {
                            ends.extend([n / &lo, n / &hi]);
                        }
                    }
                    extrema(&ends)
                } else {
                    // For a fixed modulus, crossing a multiple gives the
                    // full remainder interval. Reflect negative dividends.
                    let mut ends = vec![];
                    if y >= z {
                        let (a, b) = self.remainders(at, x.max(&z), &y, &lo, &hi)?;
                        ends.extend([a, b]);
                    }
                    if x < &z {
                        let (a, b) = self.remainders(at, &(-y).max(z), &(-x), &lo, &hi)?;
                        ends.extend([-b, -a]);
                    }
                    extrema(&ends)
                }
            }
            _ => unreachable!(),
        })
    }

    fn remainders(
        &mut self,
        at: Span,
        a: &BigInt,
        b: &BigInt,
        lo: &BigInt,
        hi: &BigInt,
    ) -> Result<(BigInt, BigInt)> {
        let (mut min, mut max) = (b.clone(), BigInt::ZERO);
        let mut d = lo.clone();
        while &d <= hi {
            self.cost(at, 1 + ((b.bits() + d.bits()) / 64) as usize)?;
            if a / &d != b / &d {
                min = BigInt::ZERO;
                max = &d - 1u8;
            } else {
                min = min.min(a % &d);
                max = max.max(b % &d);
            }
            if &d > b {
                break;
            }
            d += 1u8;
        }
        Ok((min, max))
    }
}

// Images of contiguous input runs under the three total policies.
// A reflected interval reaches each turning point at most once before
// covering the full destination. No enumeration of the population is needed.
pub(super) fn image(kind: Correction, input: &IntegerSet, target: &IntegerSet) -> IntegerSet {
    let lo = target.minimum().unwrap();
    let hi = target.maximum().unwrap();
    let width = &hi - lo;
    let mut runs = vec![];
    let offset = |a: &BigInt, b: &BigInt| {
        let r = (a - lo) % b;
        if r < BigInt::ZERO { r + b } else { r }
    };
    for (a, b) in input.runs() {
        match kind {
            Correction::Clamp => {
                runs.push((a.clamp(lo, &hi).clone(), b.clamp(lo.clone(), hi.clone())))
            }
            Correction::Wrap => {
                let period = &width + 1u8;
                if &b - a >= width {
                    return interval(lo.clone(), hi);
                }
                let l = lo + offset(a, &period);
                let h = lo + offset(&b, &period);
                if l > h {
                    runs.extend([(lo.clone(), h), (l, hi.clone())]);
                } else {
                    runs.push((l, h));
                }
            }
            Correction::Bounce => {
                let period = &width * 2u8;
                if &b - a >= period {
                    return interval(lo.clone(), hi);
                }
                let start = offset(a, &period);
                let end = &start + (&b - a);
                let reflect = |n: &BigInt| {
                    let r = n % &period;
                    lo + (&period - &r).min(r)
                };
                let (x, y) = (reflect(&start), reflect(&end));
                let min = if end >= period {
                    lo.clone()
                } else {
                    x.clone().min(y.clone())
                };
                let max = if (start <= width && width <= end) || end >= &period + &width {
                    hi.clone()
                } else {
                    x.max(y)
                };
                runs.push((min, max));
            }
        }
    }
    IntegerSet::from_intervals(runs)
}
