//! Finite covers are candidates, not admitted members. In particular a union
//! must test both original operands in source order after deduplication.
use super::*;
use std::cmp::Ordering;

fn same_integer_predicate(a: &IntegerPredicate, b: &IntegerPredicate) -> bool {
    match (a, b) {
        (IntegerPredicate::Set(a), IntegerPredicate::Set(b)) => a == b,
        (IntegerPredicate::Ranges(a), IntegerPredicate::Ranges(b)) => a == b,
        (
            IntegerPredicate::Combine(a_op, a_left, a_right),
            IntegerPredicate::Combine(b_op, b_left, b_right),
        ) => {
            std::mem::discriminant(a_op) == std::mem::discriminant(b_op)
                && same_integer_predicate(a_left, b_left)
                && same_integer_predicate(a_right, b_right)
        }
        _ => false,
    }
}

// Outside the finitely many endpoints, a strided integer predicate repeats
// with the least common multiple of its strides. If neither tail contains a
// member, the bounded middle is an exact finite cover.
fn periodic_integer_cover(
    predicate: &IntegerPredicate,
    char_type: bool,
    at: Span,
    budget: &mut Budget,
) -> Result<Option<Vec<Value>>> {
    fn collect(predicate: &IntegerPredicate, endpoints: &mut Vec<BigInt>, period: &mut BigInt) {
        match predicate {
            IntegerPredicate::Set(set) => {
                for (lo, hi) in set.runs() {
                    endpoints.extend([lo.clone(), hi]);
                }
            }
            IntegerPredicate::Ranges(ranges) => {
                for range in ranges.iter() {
                    endpoints.extend(range.lo.iter().chain(&range.hi).cloned());
                    if let Some(step) = &range.step {
                        let mut a = period.clone();
                        let mut b = step.clone();
                        while b != BigInt::ZERO {
                            let remainder = &a % &b;
                            a = b;
                            b = remainder;
                        }
                        *period = (&*period / a) * step;
                    }
                }
            }
            IntegerPredicate::Combine(_, left, right) => {
                collect(left, endpoints, period);
                collect(right, endpoints, period);
            }
        }
    }
    let mut endpoints = Vec::new();
    let mut period = BigInt::from(1u8);
    collect(predicate, &mut endpoints, &mut period);
    if endpoints.is_empty() && char_type {
        endpoints.extend([BigInt::ZERO, BigInt::from(0x10f7ffu32)]);
    }
    budget.charge_domain(endpoints.len(), at)?;
    let period_size = count(&period, at, budget)?;
    let mut tail = |start: BigInt| -> Result<bool> {
        let mut value = start;
        for _ in 0..period_size {
            budget.charge_domain(1, at)?;
            if predicate.contains(&value) {
                return Ok(true);
            }
            value += 1u8;
        }
        Ok(false)
    };
    if endpoints.is_empty() {
        return if tail(BigInt::ZERO)? {
            Ok(None)
        } else {
            Ok(Some(vec![]))
        };
    }
    let lo = endpoints.iter().min().unwrap().clone();
    let hi = endpoints.iter().max().unwrap().clone();
    if !char_type && (tail(&lo - &period)? || tail(&hi + 1u8)?) {
        return Ok(None);
    }
    let mut cuts = vec![lo.clone(), &hi + 1u8];
    for endpoint in endpoints {
        cuts.push(endpoint.clone());
        cuts.push(endpoint + 1u8);
    }
    cuts.sort_unstable();
    cuts.dedup();
    budget.charge_domain(cuts.len(), at)?;
    let mut values = Vec::new();
    for cell in cuts.windows(2) {
        let start = if char_type {
            cell[0].clone().max(BigInt::ZERO)
        } else {
            cell[0].clone()
        };
        let end = if char_type {
            cell[1].clone().min(BigInt::from(0x10f800u32))
        } else {
            cell[1].clone()
        };
        if start >= end {
            continue;
        }
        let width = &end - &start;
        let samples = if width < period {
            usize::try_from(width).expect("cell shorter than budgeted period")
        } else {
            period_size
        };
        budget.charge_domain(samples, at)?;
        let mut sample = start;
        for _ in 0..samples {
            if predicate.contains(&sample) {
                let repetitions = count(&((&end - &sample - 1u8) / &period + 1u8), at, budget)?;
                let mut member = sample.clone();
                for _ in 0..repetitions {
                    values.push(if char_type {
                        Value::Char(crate::ir::rank_char(&member))
                    } else {
                        Value::Int(member.clone())
                    });
                    member += &period;
                }
            }
            sample += 1u8;
        }
    }
    Ok(Some(values))
}

fn count(n: &BigInt, at: Span, budget: &mut Budget) -> Result<usize> {
    let size = usize::try_from(n.clone()).map_err(|_| {
        budget.exhausted.get_or_insert(at);
        at.limit()
    })?;
    budget.charge_domain(size, at)?;
    Ok(size)
}

fn integer_cover(
    set: &IntegerSet,
    char_type: bool,
    at: Span,
    budget: &mut Budget,
) -> Result<Option<Vec<Value>>> {
    let Some(size) = set.cardinality() else {
        return Ok(None);
    };
    let size = count(&size, at, budget)?;
    let mut values = Vec::with_capacity(size);
    for (lo, hi) in set.runs() {
        let mut current = lo.clone();
        while current <= hi {
            values.push(if char_type {
                Value::Char(crate::ir::rank_char(&current))
            } else {
                Value::Int(current.clone())
            });
            current += 1u8;
        }
    }
    Ok(Some(values))
}

fn predicate_cover(
    predicate: &IntegerPredicate,
    char_type: bool,
    at: Span,
    budget: &mut Budget,
) -> Result<Option<Vec<Value>>> {
    fn estimate(predicate: &IntegerPredicate) -> Option<BigInt> {
        match predicate {
            IntegerPredicate::Set(set) => set.cardinality(),
            IntegerPredicate::Ranges(ranges) => {
                ranges.iter().try_fold(BigInt::ZERO, |sum, range| {
                    let (Some(lo), Some(hi)) = (&range.lo, &range.hi) else {
                        return None;
                    };
                    let step = range.step.as_ref().cloned().unwrap_or_else(|| 1.into());
                    let first = if range.include_lo {
                        lo.clone()
                    } else {
                        lo + &step
                    };
                    let last = if range.include_hi {
                        hi.clone()
                    } else {
                        hi - 1u8
                    };
                    Some(if last < first {
                        sum
                    } else {
                        sum + (last - first) / step + 1u8
                    })
                })
            }
            IntegerPredicate::Combine(op, left, right) => match op {
                SetOp::Union => Some(estimate(left)? + estimate(right)?),
                SetOp::Intersection => match (estimate(left), estimate(right)) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                },
                SetOp::Difference => estimate(left),
            },
        }
    }
    match predicate {
        IntegerPredicate::Set(set) => integer_cover(set, char_type, at, budget),
        IntegerPredicate::Ranges(ranges) => {
            if ranges
                .iter()
                .any(|range| range.lo.is_none() || range.hi.is_none())
            {
                return Ok(None);
            }
            let mut output = Vec::new();
            for range in ranges.iter() {
                let (Some(lo), Some(hi)) = (&range.lo, &range.hi) else {
                    return Ok(None);
                };
                let step = range.step.clone().unwrap_or_else(|| BigInt::from(1u8));
                let mut first = lo.clone();
                if !range.include_lo {
                    first += &step;
                }
                let last = if range.include_hi {
                    hi.clone()
                } else {
                    hi - 1u8
                };
                if first > last {
                    continue;
                }
                let size = (&last - &first) / &step + 1u8;
                count(&size, at, budget)?;
                while first <= last {
                    if char_type {
                        if first >= BigInt::ZERO && first <= BigInt::from(0x10f7ffu32) {
                            output.push(Value::Char(crate::ir::rank_char(&first)));
                        }
                    } else {
                        output.push(Value::Int(first.clone()));
                    }
                    first += &step;
                }
            }
            Ok(Some(output))
        }
        IntegerPredicate::Combine(op, left, right) => match op {
            SetOp::Union => {
                let (first, second) = if estimate(right).is_none() && estimate(left).is_some() {
                    (right, left)
                } else {
                    (left, right)
                };
                let Some(mut first) = predicate_cover(first, char_type, at, budget)? else {
                    return Ok(None);
                };
                let Some(second) = predicate_cover(second, char_type, at, budget)? else {
                    return Ok(None);
                };
                first.extend(second);
                Ok(Some(first))
            }
            SetOp::Difference if same_integer_predicate(left, right) => Ok(Some(vec![])),
            SetOp::Difference => match predicate_cover(left, char_type, at, budget)? {
                Some(left) => Ok(Some(left)),
                None if estimate(right).is_some() => Ok(None),
                None => periodic_integer_cover(predicate, char_type, at, budget),
            },
            SetOp::Intersection => {
                let (left, right) = if estimate(right).is_some_and(|right_size| {
                    estimate(left).is_none_or(|left_size| right_size < left_size)
                }) {
                    (right, left)
                } else {
                    (left, right)
                };
                let mut trial = budget.clone();
                match predicate_cover(left, char_type, at, &mut trial) {
                    Ok(Some(values)) => {
                        *budget = trial;
                        Ok(Some(values))
                    }
                    Ok(None) => match predicate_cover(right, char_type, at, budget)? {
                        Some(values) => Ok(Some(values)),
                        None => periodic_integer_cover(predicate, char_type, at, budget),
                    },
                    Err(error) if error.code == "ResourceLimit" => {
                        match predicate_cover(right, char_type, at, budget)? {
                            Some(values) => Ok(Some(values)),
                            None => periodic_integer_cover(predicate, char_type, at, budget)
                                .or(Err(error)),
                        }
                    }
                    Err(error) => Err(error),
                }
            }
        },
    }
}

fn float_key(n: f64) -> u64 {
    let bits = n.to_bits();
    if bits >> 63 != 0 {
        !bits
    } else {
        bits ^ (1u64 << 63)
    }
}

fn float_from_key(key: u64) -> f64 {
    f64::from_bits(if key >> 63 != 0 {
        key ^ (1u64 << 63)
    } else {
        !key
    })
}

fn float_cover(predicate: &FloatPredicate, at: Span, budget: &mut Budget) -> Result<Vec<Value>> {
    fn span_size(predicate: &FloatPredicate) -> u128 {
        match predicate {
            FloatPredicate::Intersection(a, b) => span_size(a).min(span_size(b)),
            FloatPredicate::Ranges(ranges) => ranges.iter().fold(0u128, |total, range| {
                let lo = range
                    .lo
                    .map_or(float_key(f64::NEG_INFINITY), |n| float_key(n.get()));
                let hi = range
                    .hi
                    .map_or(float_key(f64::INFINITY), |n| float_key(n.get()));
                let span = if hi < lo {
                    0
                } else {
                    (hi as u128 - lo as u128) + 1
                };
                total.saturating_add(span)
            }),
        }
    }
    match predicate {
        FloatPredicate::Intersection(left, right) => {
            // Either side covers the intersection. Choose before charging.
            if span_size(left) <= span_size(right) {
                float_cover(left, at, budget)
            } else {
                float_cover(right, at, budget)
            }
        }
        FloatPredicate::Ranges(ranges) => {
            let mut values = Vec::new();
            for range in ranges.iter() {
                let lo = range
                    .lo
                    .map_or(float_key(f64::NEG_INFINITY), |n| float_key(n.get()));
                let hi = range
                    .hi
                    .map_or(float_key(f64::INFINITY), |n| float_key(n.get()));
                if hi < lo {
                    continue;
                }
                let length = (hi as u128 - lo as u128) + 1;
                let size = usize::try_from(length).map_err(|_| {
                    budget.exhausted.get_or_insert(at);
                    at.limit()
                })?;
                budget.charge_domain(size, at)?;
                for key in lo..=hi {
                    values.push(Value::Float(crate::Binary64::new(float_from_key(key))));
                }
            }
            Ok(values)
        }
    }
}

fn product(parts: &[Vec<Value>], at: Span, budget: &mut Budget) -> Result<Vec<Vec<Value>>> {
    let mut rows = vec![vec![]];
    for choices in parts {
        let size = rows.len().checked_mul(choices.len()).ok_or_else(|| {
            budget.exhausted.get_or_insert(at);
            at.limit()
        })?;
        budget.charge_domain(size, at)?;
        let mut next = Vec::with_capacity(size);
        for row in rows {
            for choice in choices {
                let mut extended = row.clone();
                extended.push(choice.clone());
                next.push(extended);
            }
        }
        rows = next;
    }
    Ok(rows)
}

fn structural_cover<'a>(
    domain: &Domain<'a>,
    stages: &[&ValidationStage<'a>],
    at: Span,
    budget: &mut Budget,
) -> Result<Option<Vec<Value>>> {
    match domain.ty {
        Type::String => {
            let (upper, alphabet) = domain.text.finite_evidence();
            if alphabet
                .as_deref()
                .is_some_and(|set| set.cardinality() == Some(BigInt::ZERO))
            {
                return Ok(Some(vec![Value::String("".into())]));
            }
            let Some(upper) = upper else { return Ok(None) };
            if upper < BigInt::ZERO {
                return Ok(Some(vec![]));
            }
            let upper = count(&upper, at, budget)?;
            let all = IntegerSet::from_intervals(vec![(0.into(), 0x10f7ffu32.into())]);
            let mut characters = if upper == 0 {
                vec![]
            } else {
                let Some(values) =
                    integer_cover(alphabet.as_deref().unwrap_or(&all), true, at, budget)?
                else {
                    unreachable!()
                };
                values
                    .into_iter()
                    .map(|v| match v {
                        Value::Char(c) => c,
                        _ => unreachable!(),
                    })
                    .collect::<Vec<_>>()
            };
            characters.sort_unstable();
            let mut output = vec![Value::String("".into())];
            let mut level = vec![String::new()];
            for _ in 0..upper {
                let size = level.len().checked_mul(characters.len()).ok_or_else(|| {
                    budget.exhausted.get_or_insert(at);
                    at.limit()
                })?;
                budget.charge_domain(size, at)?;
                let mut next = Vec::with_capacity(size);
                for prefix in &level {
                    for c in &characters {
                        let mut word = prefix.clone();
                        word.push(*c);
                        output.push(Value::String(word.clone().into()));
                        next.push(word);
                    }
                }
                level = next;
            }
            Ok(Some(output))
        }
        Type::Array(ty) => {
            let mut upper: Option<BigInt> = None;
            let mut unique = false;
            for stage in stages {
                if let ValidationStage::Array(rules) = stage {
                    if let Some((_, hi)) = &rules.len {
                        upper = Some(upper.map_or_else(|| hi.clone(), |old| old.min(hi.clone())));
                    }
                    unique |= rules.unique;
                }
            }
            if upper.as_ref().is_some_and(|bound| *bound <= BigInt::ZERO) {
                return Ok(Some(
                    if upper.as_ref().is_some_and(|bound| *bound < BigInt::ZERO) {
                        vec![]
                    } else {
                        vec![Value::Array(ty, Arc::from([]))]
                    },
                ));
            }
            let Some(element) = domain.element.as_deref() else {
                return Ok(None);
            };
            let elements = cover(element, at, budget)?;
            if elements.as_ref().is_some_and(Vec::is_empty) {
                return Ok(Some(vec![Value::Array(ty, Arc::from([]))]));
            }
            let upper = match (upper, elements.as_ref()) {
                (Some(upper), _) => upper,
                (None, Some(values)) if unique || values.is_empty() => values.len().into(),
                _ => return Ok(None),
            };
            if upper < BigInt::ZERO {
                return Ok(Some(vec![]));
            }
            let upper = count(&upper, at, budget)?;
            let Some(elements) = elements else {
                return if upper == 0 {
                    Ok(Some(vec![Value::Array(ty, Arc::from([]))]))
                } else {
                    Ok(None)
                };
            };
            let mut output = vec![Value::Array(ty, Arc::from([]))];
            let mut level = vec![vec![]];
            for _ in 0..upper {
                let rows = product(
                    &[
                        level
                            .into_iter()
                            .map(|row| Value::Array(ty, row.into()))
                            .collect(),
                        elements.clone(),
                    ],
                    at,
                    budget,
                )?;
                level = rows
                    .into_iter()
                    .map(|mut row| {
                        let Value::Array(_, previous) = row.remove(0) else {
                            unreachable!()
                        };
                        let mut next = previous.to_vec();
                        next.push(row.remove(0));
                        next
                    })
                    .collect();
                output.extend(
                    level
                        .iter()
                        .cloned()
                        .map(|row| Value::Array(ty, row.into())),
                );
            }
            Ok(Some(output))
        }
        _ => Ok(None),
    }
}

fn set_cover<'a>(
    op: SetOp,
    left: &Domain<'a>,
    right: &Domain<'a>,
    at: Span,
    budget: &mut Budget,
) -> Result<Option<Vec<Value>>> {
    match op {
        SetOp::Union => {
            if provably_infinite(left) || provably_infinite(right) {
                return Ok(None);
            }
            let Some(mut left) = cover(left, at, budget)? else {
                return Ok(None);
            };
            let Some(right) = cover(right, at, budget)? else {
                return Ok(None);
            };
            left.extend(right);
            Ok(Some(left))
        }
        SetOp::Intersection => {
            let left = cover(left, at, budget)?;
            if left.is_some() {
                Ok(left)
            } else {
                cover(right, at, budget)
            }
        }
        SetOp::Difference => cover(left, at, budget),
    }
}

pub(super) fn cover(
    domain: &Domain<'_>,
    at: Span,
    budget: &mut Budget,
) -> Result<Option<Vec<Value>>> {
    let set_stages = domain
        .stages
        .has_sets()
        .then(|| domain.stages.ordered(at, budget))
        .transpose()?;
    let mut operand_limit = None;
    if let Some(stages) = &set_stages {
        if let Some((op, left, right)) = stages.iter().find_map(|stage| match stage {
            ValidationStage::Set(op, left, right) => Some((op, left, right)),
            _ => None,
        }) {
            let mut trial = budget.clone();
            match set_cover(*op, left, right, at, &mut trial) {
                Ok(Some(values)) => {
                    *budget = trial;
                    return Ok(Some(values));
                }
                Ok(None) => {}
                Err(error) if error.code == "ResourceLimit" => {
                    operand_limit = Some((error, trial));
                }
                Err(error) => return Err(error),
            }
        }
    }
    if matches!(domain.ty, Type::Int | Type::Char) {
        if let Some(predicate) = domain.integer.as_deref() {
            if let Some(values) = predicate_cover(predicate, domain.ty == Type::Char, at, budget)? {
                return Ok(Some(values));
            }
        }
        if let Some(set) = domain.bounds.as_deref().filter(|set| !set.inverted()) {
            return integer_cover(set, domain.ty == Type::Char, at, budget);
        }
    }
    if domain.ty == Type::Rational {
        if let Some(set) = domain.rational.as_deref().filter(|set| set.finite()) {
            let mut values = Vec::new();
            for (point, (at_point, _)) in &set.points {
                if *at_point {
                    values.push(Value::Rational(point.clone()));
                }
            }
            budget.charge_domain(values.len(), at)?;
            return Ok(Some(values));
        }
    }
    if domain.ty == Type::Float {
        if let Some(predicate) = domain.float.as_deref() {
            return float_cover(predicate, at, budget).map(Some);
        }
    }
    let stages = match set_stages {
        Some(stages) => stages,
        None => domain.stages.ordered(at, budget)?,
    };
    if matches!(domain.ty, Type::String | Type::Array(_)) {
        let mut trial = budget.clone();
        match structural_cover(domain, &stages, at, &mut trial) {
            Ok(Some(values)) => {
                *budget = trial;
                return Ok(Some(values));
            }
            Ok(None) => {}
            Err(error) if error.code == "ResourceLimit" => {
                *budget = trial;
                return Err(error);
            }
            Err(error) => return Err(error),
        }
    }
    if let Some((error, trial)) = operand_limit {
        *budget = trial;
        return Err(error);
    }
    match domain.ty {
        Type::Int => match domain.bounds.as_deref() {
            Some(set) => integer_cover(set, false, at, budget),
            None => Ok(None),
        },
        Type::Char => {
            let all = IntegerSet::from_intervals(vec![(0.into(), 0x10f7ffu32.into())]);
            integer_cover(domain.bounds.as_deref().unwrap_or(&all), true, at, budget)
        }
        Type::Rational => match domain.rational.as_deref() {
            Some(set) if set.finite() => {
                let mut values = Vec::new();
                for (point, (at_point, _)) in &set.points {
                    if *at_point {
                        values.push(Value::Rational(point.clone()));
                    }
                }
                budget.charge_domain(values.len(), at)?;
                Ok(Some(values))
            }
            _ => Ok(None),
        },
        Type::Bool => Ok(Some(vec![Value::Bool(false), Value::Bool(true)])),
        Type::Enum(owner) => Ok(domain.variants.as_ref().map(|variants| {
            variants
                .iter()
                .map(|variant| Value::Enum(owner, (*variant).into()))
                .collect()
        })),
        Type::Float => domain.float.as_deref().map_or(Ok(None), |predicate| {
            float_cover(predicate, at, budget).map(Some)
        }),
        Type::String | Type::Array(_) => Ok(None),
        Type::Record(owner) => {
            let Some(fields) = domain.fields.as_ref() else {
                return Ok(None);
            };
            let mut parts = Vec::new();
            let mut unknown = false;
            for (_, field) in fields.iter() {
                match cover(field, at, budget)? {
                    Some(values) if values.is_empty() => return Ok(Some(vec![])),
                    Some(values) => parts.push(values),
                    None => unknown = true,
                }
            }
            if unknown {
                return Ok(None);
            }
            Ok(Some(
                product(&parts, at, budget)?
                    .into_iter()
                    .map(|fields| Value::Record(owner, fields.into()))
                    .collect(),
            ))
        }
    }
}

// Set operands retain their own constraints and predicates. Carry known
// aliases of the same enum into those operands when evaluating membership.
fn admits_operand<'a>(
    value: &Value,
    parent: &Domain<'a>,
    operand: &Domain<'a>,
    functions: &predicates::ClosedFunctions<'a>,
    at: Span,
    budget: &mut Budget,
) -> Result<Option<bool>> {
    fn inherit<'a>(
        source: &Domain<'a>,
        target: &mut Domain<'a>,
        at: Span,
        budget: &mut Budget,
    ) -> Result<()> {
        budget.charge_domain(1, at)?;
        if source.enum_origin.is_some() && source.enum_origin == target.enum_origin {
            for name in source.enum_names.iter() {
                if !target.enum_names.contains(name) {
                    Arc::make_mut(&mut target.enum_names).push(*name);
                }
            }
        }
        if let (Some(source), Some(target)) = (&source.element, &mut target.element) {
            inherit(source, Rc::make_mut(target), at, budget)?;
        }
        if let (Some(source), Some(target)) = (&source.fields, &mut target.fields) {
            for (name, field) in Rc::make_mut(target) {
                if let Some((_, source)) = source.iter().find(|(key, _)| key == name) {
                    inherit(source, field, at, budget)?;
                }
            }
        }
        Ok(())
    }
    let mut enriched = operand.clone();
    inherit(parent, &mut enriched, at, budget)?;
    admits(value, &enriched, functions, at, budget)
}

pub(crate) fn admits<'a>(
    value: &Value,
    domain: &Domain<'a>,
    functions: &predicates::ClosedFunctions<'a>,
    at: Span,
    budget: &mut Budget,
) -> Result<Option<bool>> {
    let stages = domain.stages.ordered(at, budget)?;
    let is_set = stages
        .iter()
        .any(|stage| matches!(stage, ValidationStage::Set(..)));
    if !is_set {
        match (value, domain.ty) {
            (Value::Array(_, values), Type::Array(_)) => {
                let Some(element) = domain.element.as_deref() else {
                    return Ok(None);
                };
                for value in values.iter() {
                    match admits(value, element, functions, at, budget)? {
                        Some(true) => {}
                        other => return Ok(other),
                    }
                }
            }
            (Value::Record(_, values), Type::Record(_)) => {
                let Some(fields) = domain.fields.as_ref() else {
                    return Ok(None);
                };
                if fields.len() != values.len() {
                    return Ok(Some(false));
                }
                for ((_, field), value) in fields.iter().zip(values.iter()) {
                    match admits(value, field, functions, at, budget)? {
                        Some(true) => {}
                        other => return Ok(other),
                    }
                }
            }
            (Value::Enum(_, _), Type::Enum(_)) => {}
            _ if value.ty() != domain.ty => return Ok(Some(false)),
            _ => {}
        }
    }
    for stage in stages {
        budget.charge_domain(1, at)?;
        let valid = match stage {
            ValidationStage::Bounds(set) => match value {
                Value::Int(n) => set.contains(n),
                Value::Char(c) => set.contains(&crate::ir::scalar_rank(*c)),
                _ => false,
            },
            ValidationStage::Integer(predicate) => match value {
                Value::Int(n) => predicate.contains(n),
                Value::Char(c) => predicate.contains(&crate::ir::scalar_rank(*c)),
                _ => false,
            },
            ValidationStage::Float(predicate) => {
                matches!(value, Value::Float(n) if predicate.contains(*n))
            }
            ValidationStage::Rational(set) => {
                matches!(value, Value::Rational(n) if set.contains(n))
            }
            ValidationStage::Text(rules) => match value {
                Value::String(s) => match rules.check(s, domain.name, "value", at, budget) {
                    Ok(()) => true,
                    Err(error) if error.code == "ConstraintViolation" => false,
                    Err(error) => return Err(error),
                },
                _ => false,
            },
            ValidationStage::Array(rules) => {
                matches!(value, Value::Array(_, values) if rules.violation(values).is_none())
            }
            ValidationStage::Set(op, left, right) => {
                let Some(lhs) = admits_operand(value, domain, left, functions, at, budget)? else {
                    return Ok(None);
                };
                match op {
                    SetOp::Union if lhs => true,
                    SetOp::Intersection | SetOp::Difference if !lhs => false,
                    SetOp::Union | SetOp::Intersection => {
                        let Some(rhs) =
                            admits_operand(value, domain, right, functions, at, budget)?
                        else {
                            return Ok(None);
                        };
                        rhs
                    }
                    SetOp::Difference => {
                        let Some(rhs) =
                            admits_operand(value, domain, right, functions, at, budget)?
                        else {
                            return Ok(None);
                        };
                        !rhs
                    }
                }
            }
            ValidationStage::Predicate(_, predicate) => {
                let outcome =
                    predicates::evaluate_closed(predicate, value, domain, functions, budget)
                        .map_err(|error| {
                            if error.code == "ResourceLimit" {
                                error
                            } else {
                                at.error(
                                    DiagnosticCode::PredicateError,
                                    "predicate evaluation failed",
                                )
                                .related(error.span, &error.message)
                            }
                        })?;
                let Some(known) = outcome else {
                    return Ok(None);
                };
                known
            }
        };
        if !valid {
            return Ok(Some(false));
        }
    }
    Ok(Some(true))
}

fn compare(a: &Value, b: &Value, domain: Option<&Domain<'_>>, metadata: bool) -> Ordering {
    match (a, b) {
        (Value::Float(a), Value::Float(b)) => a.get().total_cmp(&b.get()),
        (Value::String(a), Value::String(b)) if !metadata => a
            .chars()
            .count()
            .cmp(&b.chars().count())
            .then_with(|| a.cmp(b)),
        (Value::Array(_, a), Value::Array(_, b)) => {
            let child = domain.and_then(|domain| domain.element.as_deref());
            let lex = a
                .iter()
                .zip(b.iter())
                .map(|(a, b)| compare(a, b, child, metadata))
                .find(|order| *order != Ordering::Equal)
                .unwrap_or_else(|| a.len().cmp(&b.len()));
            if metadata {
                lex
            } else {
                a.len().cmp(&b.len()).then(lex)
            }
        }
        (Value::Record(_, a), Value::Record(_, b)) => a
            .iter()
            .zip(b.iter())
            .enumerate()
            .map(|(index, (a, b))| {
                let child = domain
                    .and_then(|domain| domain.fields.as_ref())
                    .and_then(|fields| fields.get(index))
                    .map(|(_, field)| field);
                compare(a, b, child, false)
            })
            .find(|order| *order != Ordering::Equal)
            .unwrap_or(Ordering::Equal),
        (Value::Enum(_, a), Value::Enum(_, b)) => domain
            .and_then(|domain| domain.variants.as_deref())
            .map_or_else(
                || a.cmp(b),
                |variants| {
                    let rank = |name: &str| {
                        variants
                            .iter()
                            .position(|v| *v == name)
                            .unwrap_or(usize::MAX)
                    };
                    rank(a).cmp(&rank(b))
                },
            ),
        _ => a.cmp(b),
    }
}

fn equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Float(a), Value::Float(b)) => a.get() == b.get(),
        (Value::Array(_, a), Value::Array(_, b)) | (Value::Record(_, a), Value::Record(_, b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| equal(a, b))
        }
        (Value::Enum(_, a), Value::Enum(_, b)) => a == b,
        _ => a == b,
    }
}

fn in_domain(value: Value, domain: &Domain<'_>) -> Value {
    match (value, domain.ty) {
        (Value::Array(_, values), Type::Array(ty)) => {
            let Some(element) = domain.element.as_deref() else {
                return Value::Array(ty, values);
            };
            Value::Array(
                ty,
                values
                    .iter()
                    .cloned()
                    .map(|value| in_domain(value, element))
                    .collect(),
            )
        }
        (Value::Record(_, values), Type::Record(owner)) => {
            let Some(fields) = domain.fields.as_ref() else {
                return Value::Record(owner, values);
            };
            Value::Record(
                owner,
                values
                    .iter()
                    .cloned()
                    .zip(fields.iter())
                    .map(|(value, (_, field))| in_domain(value, field))
                    .collect(),
            )
        }
        (Value::Enum(_, name), Type::Enum(owner)) => Value::Enum(owner, name),
        (value, _) => value,
    }
}

fn positive_zeros(value: Value) -> Value {
    match value {
        Value::Float(n) if n.get() == 0.0 => Value::Float(crate::Binary64::new(0.0)),
        Value::Array(ty, values) => {
            Value::Array(ty, values.iter().cloned().map(positive_zeros).collect())
        }
        Value::Record(owner, values) => {
            Value::Record(owner, values.iter().cloned().map(positive_zeros).collect())
        }
        value => value,
    }
}

pub(crate) fn values<'a>(
    domain: &Domain<'a>,
    functions: &predicates::ClosedFunctions<'a>,
    at: Span,
    budget: &mut Budget,
    require_representative: bool,
) -> Result<Option<Vec<Value>>> {
    let Some(mut candidates) = cover(domain, at, budget)? else {
        return Ok(None);
    };
    candidates.sort_by(|a, b| compare(a, b, Some(domain), false));
    candidates.dedup();
    let mut admitted = Vec::new();
    for candidate in candidates {
        match admits(&candidate, domain, functions, at, budget)? {
            Some(true) => {
                let original = in_domain(candidate, domain);
                let canonical = positive_zeros(original.clone());
                if require_representative && canonical != original {
                    match admits(&canonical, domain, functions, at, budget)? {
                        Some(true) => {}
                        Some(false) => {
                            return Err(at.error(
                                DiagnosticCode::InvalidDomain,
                                "positive-zero representative is outside the domain",
                            ));
                        }
                        None => {
                            return Err(at.error(
                                DiagnosticCode::MissingEvidence,
                                "positive-zero representative cannot be proved",
                            ));
                        }
                    }
                }
                admitted.push(canonical);
            }
            Some(false) => {}
            None => {
                return Err(at.error(
                    DiagnosticCode::MissingEvidence,
                    "finite membership cannot be proved",
                ));
            }
        }
    }
    admitted.sort_by(|a, b| compare(a, b, Some(domain), false));
    admitted.dedup_by(|a, b| equal(a, b));
    Ok(Some(admitted))
}

pub(super) fn extremum(values: &[Value], domain: &Domain<'_>, min: bool) -> Option<Value> {
    if min {
        values
            .iter()
            .min_by(|a, b| compare(a, b, Some(domain), true))
            .cloned()
    } else {
        values
            .iter()
            .max_by(|a, b| compare(a, b, Some(domain), true))
            .cloned()
    }
}

pub(crate) fn contains_nan(value: &Value) -> bool {
    match value {
        Value::Float(n) => n.get().is_nan(),
        Value::Array(_, values) | Value::Record(_, values) => values.iter().any(contains_nan),
        _ => false,
    }
}

pub(super) fn orderable(domain: &Domain<'_>) -> bool {
    match domain.ty {
        Type::Enum(_) | Type::Record(_) => false,
        Type::Array(_) => domain.element.as_deref().is_some_and(orderable),
        _ => true,
    }
}

fn provably_infinite(domain: &Domain<'_>) -> bool {
    if domain.stages.has_predicates() || domain.text.has_pattern() {
        return false;
    }
    if let Some((op, left, right)) = domain.stages.set_nodes().first() {
        return domain.stages.len == 1
            && matches!(op, SetOp::Union)
            && (provably_infinite(left) || provably_infinite(right));
    }
    match domain.ty {
        Type::Int if domain.bounds.as_deref().is_none_or(IntegerSet::inverted) => {
            match domain.integer.as_deref() {
                None => true,
                Some(IntegerPredicate::Set(set)) => set.inverted(),
                Some(IntegerPredicate::Ranges(ranges)) => ranges
                    .iter()
                    .any(|range| range.lo.is_none() || range.hi.is_none()),
                Some(IntegerPredicate::Combine(..)) => false,
            }
        }
        Type::String => domain.text.unrestricted(),
        _ => false,
    }
}

// Failure to find a finite cover is not itself evidence of infinity. A
// predicate, a pattern, or a non-union set operation can remove all but a
// finite subset of an otherwise unbounded domain.
pub(crate) fn missing_finite_evidence(domain: &Domain<'_>) -> bool {
    if domain.stages.has_predicates() || domain.text.has_pattern() {
        return true;
    }
    let sets = domain.stages.set_nodes();
    if let Some((op, left, right)) = sets.first() {
        if domain.stages.len != 1 {
            return true;
        }
        return match op {
            SetOp::Union => {
                !provably_infinite(left)
                    && !provably_infinite(right)
                    && (missing_finite_evidence(left) || missing_finite_evidence(right))
            }
            SetOp::Intersection | SetOp::Difference => true,
        };
    }
    domain
        .element
        .as_deref()
        .is_some_and(missing_finite_evidence)
        || domain.fields.as_ref().is_some_and(|fields| {
            fields
                .iter()
                .any(|(_, field)| missing_finite_evidence(field))
        })
}

fn may_contain_zero(domain: &Domain<'_>) -> bool {
    match domain.ty {
        Type::Float => domain.float.as_deref().is_none_or(|predicate| {
            predicate.contains(crate::Binary64::new(0.0))
                || predicate.contains(crate::Binary64::new(-0.0))
        }),
        Type::Array(_) => domain.element.as_deref().is_some_and(may_contain_zero),
        Type::Record(_) => domain
            .fields
            .as_ref()
            .is_some_and(|fields| fields.iter().any(|(_, field)| may_contain_zero(field))),
        _ => false,
    }
}

fn has_predicate(domain: &Domain<'_>) -> bool {
    domain.stages.has_predicates()
        || domain.element.as_deref().is_some_and(has_predicate)
        || domain
            .fields
            .as_ref()
            .is_some_and(|fields| fields.iter().any(|(_, field)| has_predicate(field)))
}

fn zero_variants(value: &Value, at: Span, budget: &mut Budget) -> Result<Vec<Value>> {
    match value {
        Value::Float(n) if n.get() == 0.0 => Ok(vec![
            Value::Float(crate::Binary64::new(-0.0)),
            Value::Float(crate::Binary64::new(0.0)),
        ]),
        Value::Array(ty, items) => {
            let parts = items
                .iter()
                .map(|item| zero_variants(item, at, budget))
                .collect::<Result<Vec<_>>>()?;
            Ok(product(&parts, at, budget)?
                .into_iter()
                .map(|row| Value::Array(*ty, row.into()))
                .collect())
        }
        Value::Record(owner, fields) => {
            let parts = fields
                .iter()
                .map(|field| zero_variants(field, at, budget))
                .collect::<Result<Vec<_>>>()?;
            Ok(product(&parts, at, budget)?
                .into_iter()
                .map(|row| Value::Record(*owner, row.into()))
                .collect())
        }
        _ => Ok(vec![value.clone()]),
    }
}

pub(super) fn zero_invariant<'a>(
    domain: &Domain<'a>,
    functions: &predicates::ClosedFunctions<'a>,
    at: Span,
    budget: &mut Budget,
) -> Result<()> {
    if !may_contain_zero(domain) || !has_predicate(domain) {
        return Ok(());
    }
    let candidates = cover(domain, at, budget)?.ok_or_else(|| {
        at.error(
            DiagnosticCode::MissingEvidence,
            "signed-zero invariance needs a finite cover",
        )
    })?;
    for candidate in candidates {
        let mut outcome = None;
        for variant in zero_variants(&candidate, at, budget)? {
            let admitted = admits(&variant, domain, functions, at, budget)?.ok_or_else(|| {
                at.error(
                    DiagnosticCode::MissingEvidence,
                    "signed-zero invariance cannot be proved",
                )
            })?;
            if outcome.is_some_and(|prior| prior != admitted) {
                return Err(at.error(
                    DiagnosticCode::InvalidDomain,
                    "set operand distinguishes positive and negative zero",
                ));
            }
            outcome = Some(admitted);
        }
    }
    Ok(())
}
