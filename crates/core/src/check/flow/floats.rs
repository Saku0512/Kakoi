//! Binary64 representations in numeric order, followed by Kakoi's sole NaN.
//! Signed zeros occupy adjacent ranks. Preserve both until an operation
//! decides whether their signs matter.
use super::*;
use crate::Binary64;

const SIGN: u64 = 1 << 63;
const FIRST: u64 = !f64::NEG_INFINITY.to_bits();
const INFINITY: u64 = f64::INFINITY.to_bits() ^ SIGN;
const NAN: u64 = INFINITY + 1;

fn rank(value: f64) -> u64 {
    let bits = value.to_bits();
    if value.is_nan() {
        NAN
    } else if value.is_sign_negative() {
        !bits
    } else {
        bits ^ SIGN
    }
}

fn value(rank: u64) -> Value {
    let n = if rank == NAN {
        f64::NAN
    } else {
        f64::from_bits(if rank & SIGN != 0 { rank ^ SIGN } else { !rank })
    };
    Value::Float(Binary64::new(n))
}

fn span(lo: u64, hi: u64) -> IntegerSet {
    IntegerSet::from_intervals(vec![(lo.into(), hi.into())])
}

pub(super) fn unrestricted() -> Fact {
    Fact::Float(Arc::new(span(FIRST, NAN)))
}
pub(super) fn nan() -> IntegerSet {
    span(NAN, NAN)
}

pub(super) fn domain(fact: &Fact) -> Option<Arc<IntegerSet>> {
    match fact {
        Fact::Float(values) => Some(values.clone()),
        Fact::Exact(Value::Float(n)) => {
            let p = rank(n.get());
            Some(Arc::new(span(p, p)))
        }
        _ => None,
    }
}

pub(super) fn fact(values: Arc<IntegerSet>) -> Fact {
    if let Some(lo) = values.minimum() {
        if values.maximum().as_ref() == Some(lo) {
            return Fact::Exact(value(u64::try_from(lo).expect("binary64 rank")));
        }
    }
    Fact::Float(values)
}

pub(super) fn reversed(op: Op) -> Op {
    match op {
        Op::Lt => Op::Gt,
        Op::Le => Op::Ge,
        Op::Gt => Op::Lt,
        Op::Ge => Op::Le,
        _ => op,
    }
}

pub(super) fn compared_to(op: Op, bound: f64) -> IntegerSet {
    if bound.is_nan() {
        return if op == Op::Ne {
            span(FIRST, NAN)
        } else {
            IntegerSet::from_intervals(vec![])
        };
    }
    let (lo, hi) = if bound == 0.0 {
        (rank(-0.0), rank(0.0))
    } else {
        (rank(bound), rank(bound))
    };
    match op {
        Op::Eq => span(lo, hi),
        Op::Ne => span(FIRST, NAN).difference(&span(lo, hi)),
        Op::Lt => span(FIRST, lo - 1),
        Op::Le => span(FIRST, hi),
        Op::Gt => span(hi + 1, INFINITY),
        Op::Ge => span(lo, INFINITY),
        _ => unreachable!("comparison operator"),
    }
}

// Finite guard refinements, especially +/-0, can have distinct arithmetic
// results. Evaluate small Cartesian products without enumerating large spans.
pub(super) fn calculate(op: Op, a: &IntegerSet, b: &IntegerSet) -> Fact {
    fn small(set: &IntegerSet) -> Option<Vec<Value>> {
        let count = usize::try_from(set.cardinality()?).ok()?;
        if count > 2 {
            return None;
        }
        (0..count)
            .map(|i| Some(value(u64::try_from(set.select(&i.into()).ok()?).ok()?)))
            .collect()
    }
    let (Some(xs), Some(ys)) = (small(a), small(b)) else {
        return unrestricted();
    };
    let mut points = vec![];
    for x in &xs {
        for y in &ys {
            let args = [x, y];
            let Ok(Value::Float(n)) = op.eval(if op == Op::Neg { &args[..1] } else { &args })
            else {
                unreachable!("checked float arithmetic");
            };
            let p = rank(n.get());
            points.push((p.into(), p.into()));
        }
    }
    fact(Arc::new(IntegerSet::from_intervals(points)))
}
