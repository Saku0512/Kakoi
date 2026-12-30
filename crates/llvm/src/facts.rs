//! Conservative facts reconstructed from verified KIR. These are optimization
//! hints, never a replacement for source checking or runtime error handling.
use kakoi_core::{
    BigInt,
    integer_set::IntegerSet,
    ir::{Edge, Inst, Op, Program, Value},
    sampling::Population,
};
use std::collections::{BTreeMap, VecDeque};

const MAX_EXACT_MEMBERS: u8 = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IntFact {
    pub lower: Option<BigInt>,
    pub upper: Option<BigInt>,
    pub set: Option<IntegerSet>,
    pub nonzero: bool,
}

impl IntFact {
    fn top() -> Self {
        Self {
            lower: None,
            upper: None,
            set: None,
            nonzero: false,
        }
    }

    fn from_set(set: &IntegerSet) -> Self {
        let exact = set
            .cardinality()
            .is_some_and(|size| size <= BigInt::from(MAX_EXACT_MEMBERS));
        Self {
            lower: set.minimum().cloned(),
            upper: set.maximum(),
            set: exact.then(|| set.clone()),
            nonzero: !set.contains(&BigInt::ZERO),
        }
    }

    fn point(value: BigInt) -> Self {
        Self::from_set(&IntegerSet::from_intervals(vec![(value.clone(), value)]))
    }

    pub(crate) fn singleton(&self) -> Option<&BigInt> {
        self.lower
            .as_ref()
            .filter(|lo| Some(*lo) == self.upper.as_ref())
    }

    pub(crate) fn fits_signed(&self, bits: u8) -> bool {
        let low = BigInt::from(-(1_i128 << (bits - 1)));
        let high = BigInt::from((1_i128 << (bits - 1)) - 1);
        self.lower.as_ref().is_some_and(|n| n >= &low)
            && self.upper.as_ref().is_some_and(|n| n <= &high)
    }

    pub(crate) fn fits_unsigned(&self, bits: u8) -> bool {
        let high = BigInt::from((1_u128 << bits) - 1);
        self.lower.as_ref().is_some_and(|n| n >= &BigInt::ZERO)
            && self.upper.as_ref().is_some_and(|n| n <= &high)
    }

    fn join(&self, other: &Self) -> Self {
        let lower = match (&self.lower, &other.lower) {
            (Some(a), Some(b)) => Some(a.min(b).clone()),
            _ => None,
        };
        let upper = match (&self.upper, &other.upper) {
            (Some(a), Some(b)) => Some(a.max(b).clone()),
            _ => None,
        };
        let set = match (&self.set, &other.set) {
            (Some(a), Some(b)) => {
                let union = a.union(b);
                union
                    .cardinality()
                    .is_some_and(|size| size <= BigInt::from(MAX_EXACT_MEMBERS))
                    .then_some(union)
            }
            _ => None,
        };
        Self {
            lower,
            upper,
            set,
            nonzero: self.nonzero && other.nonzero,
        }
    }

    fn refine(&self, op: Op, point: &BigInt) -> Fact {
        use Op::*;
        let mut next = self.clone();
        match op {
            Eq => {
                if next.set.as_ref().is_some_and(|set| !set.contains(point)) {
                    return Fact::Unreachable;
                }
                if next.lower.as_ref().is_some_and(|lo| point < lo)
                    || next.upper.as_ref().is_some_and(|hi| point > hi)
                {
                    return Fact::Unreachable;
                }
                return Fact::Int(Self::point(point.clone()));
            }
            Ne => {
                if let Some(set) = &next.set {
                    let reduced = set.difference(&IntegerSet::from_intervals(vec![(
                        point.clone(),
                        point.clone(),
                    )]));
                    if reduced.minimum().is_none() {
                        return Fact::Unreachable;
                    }
                    next = Self::from_set(&reduced);
                }
                if point == &BigInt::ZERO {
                    next.nonzero = true;
                }
            }
            Lt | Le => {
                let hi = if op == Lt { point - 1u8 } else { point.clone() };
                next.upper = Some(next.upper.map_or(hi.clone(), |old| old.min(hi)));
            }
            Gt | Ge => {
                let lo = if op == Gt { point + 1u8 } else { point.clone() };
                next.lower = Some(next.lower.map_or(lo.clone(), |old| old.max(lo)));
            }
            _ => return Fact::Int(next),
        }
        if next
            .lower
            .as_ref()
            .zip(next.upper.as_ref())
            .is_some_and(|(lo, hi)| lo > hi)
        {
            return Fact::Unreachable;
        }
        if let Some(set) = &next.set {
            let subset = set.intersection(&IntegerSet::from_intervals(vec![(
                next.lower
                    .clone()
                    .unwrap_or_else(|| set.minimum().unwrap().clone()),
                next.upper.clone().unwrap_or_else(|| set.maximum().unwrap()),
            )]));
            if subset.minimum().is_none() {
                return Fact::Unreachable;
            }
            next = Self::from_set(&subset);
        }
        next.nonzero |= next.lower.as_ref().is_some_and(|lo| lo > &BigInt::ZERO)
            || next.upper.as_ref().is_some_and(|hi| hi < &BigInt::ZERO);
        Fact::Int(next)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fact {
    Unreachable,
    Unknown,
    Int(IntFact),
    Bool(Option<bool>),
}

impl Fact {
    pub(crate) fn join(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Unreachable, x) | (x, Self::Unreachable) => x.clone(),
            (Self::Int(a), Self::Int(b)) => Self::Int(a.join(b)),
            (Self::Bool(a), Self::Bool(b)) if a == b => Self::Bool(*a),
            (Self::Bool(_), Self::Bool(_)) => Self::Bool(None),
            _ => Self::Unknown,
        }
    }

    pub(crate) fn as_int(&self) -> Option<&IntFact> {
        if let Self::Int(value) = self {
            Some(value)
        } else {
            None
        }
    }

    fn boolean(&self) -> Option<bool> {
        if let Self::Bool(value) = self {
            *value
        } else {
            None
        }
    }
}

fn operation(op: Op, args: &[Fact]) -> Fact {
    use Op::*;
    match (op, args) {
        (Div | Rem, [_, Fact::Int(divisor)]) if divisor.singleton() == Some(&BigInt::ZERO) => {
            Fact::Unreachable
        }
        (Not, [a]) => Fact::Bool(a.boolean().map(|b| !b)),
        (Both | Either, [a, b]) => {
            let (a, b) = (a.boolean(), b.boolean());
            let result = if op == Both {
                match (a, b) {
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    (Some(true), x) | (x, Some(true)) => x,
                    _ => None,
                }
            } else {
                match (a, b) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), x) | (x, Some(false)) => x,
                    _ => None,
                }
            };
            Fact::Bool(result)
        }
        (Choose, [condition, yes, no]) => match condition.boolean() {
            Some(true) => yes.clone(),
            Some(false) => no.clone(),
            None => yes.join(no),
        },
        (Neg, [Fact::Int(a)]) => Fact::Int(IntFact {
            lower: a.upper.as_ref().map(|n| -n),
            upper: a.lower.as_ref().map(|n| -n),
            set: a.singleton().map(|n| IntFact::point(-n).set.unwrap()),
            nonzero: a.nonzero,
        }),
        (Add | Sub, [Fact::Int(a), Fact::Int(b)]) => {
            let (lo, hi) = if op == Add {
                (
                    a.lower.as_ref().zip(b.lower.as_ref()).map(|(a, b)| a + b),
                    a.upper.as_ref().zip(b.upper.as_ref()).map(|(a, b)| a + b),
                )
            } else {
                (
                    a.lower.as_ref().zip(b.upper.as_ref()).map(|(a, b)| a - b),
                    a.upper.as_ref().zip(b.lower.as_ref()).map(|(a, b)| a - b),
                )
            };
            let set = lo
                .as_ref()
                .zip(hi.as_ref())
                .and_then(|(lo, hi)| (lo == hi).then(|| IntFact::point(lo.clone()).set.unwrap()));
            let nonzero = lo.as_ref().is_some_and(|lo| lo > &BigInt::ZERO)
                || hi.as_ref().is_some_and(|hi| hi < &BigInt::ZERO);
            Fact::Int(IntFact {
                lower: lo,
                upper: hi,
                set,
                nonzero,
            })
        }
        (Mul, [Fact::Int(a), Fact::Int(b)]) => {
            let bounds = a
                .lower
                .as_ref()
                .zip(a.upper.as_ref())
                .zip(b.lower.as_ref().zip(b.upper.as_ref()));
            let (lower, upper) = if let Some(((al, ah), (bl, bh))) = bounds {
                let products = [al * bl, al * bh, ah * bl, ah * bh];
                (
                    products.iter().min().cloned(),
                    products.iter().max().cloned(),
                )
            } else {
                (None, None)
            };
            let set = lower
                .as_ref()
                .zip(upper.as_ref())
                .and_then(|(lo, hi)| (lo == hi).then(|| IntFact::point(lo.clone()).set.unwrap()));
            Fact::Int(IntFact {
                lower,
                upper,
                set,
                nonzero: a.nonzero && b.nonzero,
            })
        }
        // On every successful division the absolute quotient and remainder
        // are at most the absolute numerator. Keep the possible zero-divisor
        // failure separate from this result bound.
        (Div | Rem, [Fact::Int(a), Fact::Int(b)]) => {
            let (Some(lo), Some(hi)) = (&a.lower, &a.upper) else {
                return Fact::Unknown;
            };
            let zero = BigInt::ZERO;
            let (lower, upper) = if op == Rem || b.lower.as_ref().is_some_and(|n| n > &zero) {
                (lo.min(&zero).clone(), hi.max(&zero).clone())
            } else if b.upper.as_ref().is_some_and(|n| n < &zero) {
                ((-hi).min(zero.clone()), (-lo).max(zero.clone()))
            } else {
                let magnitude = (-lo).max(hi.clone());
                (-&magnitude, magnitude)
            };
            Fact::Int(IntFact {
                lower: Some(lower),
                upper: Some(upper),
                set: None,
                nonzero: false,
            })
        }
        (Eq | Ne | Lt | Le | Gt | Ge, [Fact::Int(a), Fact::Int(b)]) => {
            let constant = a.singleton().zip(b.singleton()).map(|(a, b)| match op {
                Eq => a == b,
                Ne => a != b,
                Lt => a < b,
                Le => a <= b,
                Gt => a > b,
                Ge => a >= b,
                _ => unreachable!(),
            });
            Fact::Bool(constant)
        }
        (Between, [Fact::Int(x), Fact::Int(lo), Fact::Int(hi)]) => Fact::Bool(
            x.singleton()
                .zip(lo.singleton())
                .zip(hi.singleton())
                .map(|((x, lo), hi)| lo <= x && x <= hi),
        ),
        (Wrap | Clamp | Bounce, [_, Fact::Int(lo), Fact::Int(hi)]) => {
            match (lo.singleton(), hi.singleton()) {
                (Some(lo), Some(hi)) if lo <= hi => Fact::Int(IntFact::from_set(
                    &IntegerSet::from_intervals(vec![(lo.clone(), hi.clone())]),
                )),
                _ => Fact::Unknown,
            }
        }
        _ => Fact::Unknown,
    }
}

fn invert(op: Op) -> Op {
    use Op::*;
    match op {
        Eq => Ne,
        Ne => Eq,
        Lt => Ge,
        Le => Gt,
        Gt => Le,
        Ge => Lt,
        _ => op,
    }
}

fn swapped(op: Op) -> Op {
    use Op::*;
    match op {
        Lt => Gt,
        Le => Ge,
        Gt => Lt,
        Ge => Le,
        _ => op,
    }
}

fn edge_facts(ir: &Program, local: &[Fact], cond: usize, truth: bool, edge: &Edge) -> Vec<Fact> {
    let mut values = edge
        .args
        .iter()
        .map(|r| local[*r].clone())
        .collect::<Vec<_>>();
    if let Inst::Apply(op @ (Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge), args) =
        &ir.0[cond].inst
    {
        let mut op = if truth { *op } else { invert(*op) };
        let (variable, point) = match args.as_slice() {
            [a, b] if local[*b].as_int().and_then(IntFact::singleton).is_some() => (*a, *b),
            [a, b] if local[*a].as_int().and_then(IntFact::singleton).is_some() => {
                op = swapped(op);
                (*b, *a)
            }
            _ => return values,
        };
        if let Some(point) = local[point].as_int().and_then(IntFact::singleton) {
            let current = match local[variable].as_int() {
                Some(current) => current.clone(),
                None if ir.0[variable].ty == Some(kakoi_core::ir::Type::Int)
                    && local[variable] == Fact::Unknown =>
                {
                    IntFact::top()
                }
                _ => return values,
            };
            for (index, reg) in edge.args.iter().enumerate() {
                if *reg == variable {
                    values[index] = current.refine(op, point);
                }
            }
        }
    }
    values
}

/// Back edges widen parameters to unknown immediately. This loses precision
/// but guarantees termination and never reuses a previous iteration's proof.
fn analyze_once(ir: &Program, entries: &BTreeMap<usize, Vec<Fact>>, returns: &[Fact]) -> Vec<Fact> {
    let mut result = vec![Fact::Unreachable; ir.0.len()];
    if ir.0.is_empty() {
        return result;
    }
    let blocks: Vec<_> = if ir.has_blocks() {
        ir.0.iter()
            .enumerate()
            .filter_map(|(id, step)| matches!(step.inst, Inst::Block).then_some(id))
            .collect()
    } else {
        vec![0]
    };
    let mut starts = BTreeMap::new();
    for (index, &start) in blocks.iter().enumerate() {
        starts.insert(
            start,
            (index, blocks.get(index + 1).copied().unwrap_or(ir.0.len())),
        );
    }
    let mut incoming: BTreeMap<usize, Vec<Fact>> = BTreeMap::new();
    let mut queue = VecDeque::new();
    if ir.has_blocks() {
        for &start in &blocks {
            if start == 0 || (start > 0 && matches!(ir.0[start - 1].inst, Inst::Function { .. })) {
                let count = ir.0[start + 1..]
                    .iter()
                    .take_while(|s| matches!(s.inst, Inst::Param))
                    .count();
                incoming.insert(
                    start,
                    entries
                        .get(&start)
                        .cloned()
                        .unwrap_or_else(|| vec![Fact::Unknown; count]),
                );
                queue.push_back(start);
            }
        }
    } else {
        incoming.insert(0, vec![]);
        queue.push_back(0);
    }
    while let Some(start) = queue.pop_front() {
        let (_, end) = starts[&start];
        // Verified KIR operands precede their uses. Update only this block's
        // facts; cloning the whole program for every block makes branch-heavy
        // programs quadratic in the number of steps.
        let local = &mut result;
        let mut parameter = 0;
        let mut alive = true;
        for id in start..end {
            let step = &ir.0[id];
            local[id] = if !alive {
                Fact::Unreachable
            } else {
                match &step.inst {
                    Inst::Param => {
                        let value = incoming[&start][parameter].clone();
                        parameter += 1;
                        value
                    }
                    Inst::Const(Value::Int(n)) => Fact::Int(IntFact::point(n.clone())),
                    Inst::Const(Value::Bool(b)) => Fact::Bool(Some(*b)),
                    Inst::Draw(Population::Int(set)) => Fact::Int(IntFact::from_set(set)),
                    Inst::Draw(Population::Bool) => Fact::Bool(None),
                    Inst::Apply(op, args) => operation(
                        *op,
                        &args.iter().map(|r| local[*r].clone()).collect::<Vec<_>>(),
                    ),
                    Inst::Jump(edge) => {
                        propagate(
                            &mut incoming,
                            &mut queue,
                            edge.target,
                            start,
                            edge.args.iter().map(|r| local[*r].clone()).collect(),
                        );
                        Fact::Unknown
                    }
                    Inst::Branch(cond, yes, no) => {
                        let known = local[*cond].boolean();
                        if known != Some(false) {
                            propagate(
                                &mut incoming,
                                &mut queue,
                                yes.target,
                                start,
                                edge_facts(ir, &local, *cond, true, yes),
                            );
                        }
                        if known != Some(true) {
                            propagate(
                                &mut incoming,
                                &mut queue,
                                no.target,
                                start,
                                edge_facts(ir, &local, *cond, false, no),
                            );
                        }
                        Fact::Unknown
                    }
                    Inst::Call { function, .. } => {
                        returns.get(*function).cloned().unwrap_or(Fact::Unknown)
                    }
                    Inst::Return(Some(reg)) => local[*reg].clone(),
                    Inst::Block
                    | Inst::Function { .. }
                    | Inst::Exit
                    | Inst::Return(None)
                    | Inst::Trap
                    | Inst::Print(_) => Fact::Unknown,
                    Inst::Const(_)
                    | Inst::Array { .. }
                    | Inst::Record { .. }
                    | Inst::Field { .. } => Fact::Unknown,
                }
            };
            if local[id] == Fact::Unreachable {
                alive = false;
            }
            if matches!(step.inst, Inst::Exit | Inst::Return(_) | Inst::Trap) {
                alive = false;
            }
        }
    }
    result
}

/// Propagate exact call-site facts through acyclic functions. Recursive entry
/// parameters and results stay unknown, so an induction hypothesis is never
/// inferred from an unproved recursive call. Each pass starts from fresh
/// intraprocedural state; if convergence is not reached, use the conservative
/// unknown-entry analysis instead.
pub(crate) fn analyze(ir: &Program) -> Vec<Fact> {
    let starts =
        ir.0.iter()
            .enumerate()
            .filter_map(|(id, step)| matches!(step.inst, Inst::Function { .. }).then_some(id))
            .collect::<Vec<_>>();
    if starts.is_empty() {
        return analyze_once(ir, &BTreeMap::new(), &[]);
    }
    let calls = starts
        .iter()
        .enumerate()
        .map(|(index, &start)| {
            let end = starts.get(index + 1).copied().unwrap_or(ir.0.len());
            ir.0[start + 1..end]
                .iter()
                .filter_map(|step| {
                    if let Inst::Call { function, .. } = step.inst {
                        Some(function)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let recursive = (0..starts.len())
        .map(|origin| {
            let mut seen = vec![false; starts.len()];
            let mut pending = calls[origin].clone();
            while let Some(next) = pending.pop() {
                if next == origin {
                    return true;
                }
                if !seen[next] {
                    seen[next] = true;
                    pending.extend(&calls[next]);
                }
            }
            false
        })
        .collect::<Vec<_>>();
    let mut entries = BTreeMap::new();
    let mut returns = vec![Fact::Unknown; starts.len()];
    for _ in 0..starts.len() * 4 + 4 {
        let facts = analyze_once(ir, &entries, &returns);
        let mut next_entries = BTreeMap::new();
        let mut next_returns = vec![Fact::Unknown; starts.len()];
        for (index, &start) in starts.iter().enumerate() {
            if recursive[index] {
                continue;
            }
            let end = starts.get(index + 1).copied().unwrap_or(ir.0.len());
            let mut result = Fact::Unreachable;
            for (id, step) in ir.0[start + 1..end].iter().enumerate() {
                if matches!(step.inst, Inst::Return(Some(_))) {
                    result = result.join(&facts[start + 1 + id]);
                }
            }
            if result != Fact::Unreachable {
                next_returns[index] = result;
            }
            let entry = start + 1;
            let count = ir.0[entry + 1..]
                .iter()
                .take_while(|step| matches!(step.inst, Inst::Param))
                .count();
            if count == 0 {
                continue;
            }
            let mut incoming = None::<Vec<Fact>>;
            for (id, step) in ir.0.iter().enumerate() {
                if let Inst::Call { function, args } = &step.inst {
                    if *function != index || facts[id] == Fact::Unreachable {
                        continue;
                    }
                    let values = args
                        .iter()
                        .map(|&reg| facts[reg].clone())
                        .collect::<Vec<_>>();
                    incoming = Some(match incoming {
                        Some(previous) => previous
                            .into_iter()
                            .zip(values)
                            .map(|(a, b)| a.join(&b))
                            .collect(),
                        None => values,
                    });
                }
            }
            if let Some(incoming) = incoming {
                next_entries.insert(entry, incoming);
            }
        }
        if entries == next_entries && returns == next_returns {
            return facts;
        }
        entries = next_entries;
        returns = next_returns;
    }
    analyze_once(ir, &BTreeMap::new(), &vec![Fact::Unknown; starts.len()])
}

fn propagate(
    incoming: &mut BTreeMap<usize, Vec<Fact>>,
    queue: &mut VecDeque<usize>,
    target: usize,
    source: usize,
    mut values: Vec<Fact>,
) {
    if values.iter().any(|fact| *fact == Fact::Unreachable) {
        return;
    }
    if target <= source {
        values.fill(Fact::Unknown);
    }
    let changed = match incoming.get_mut(&target) {
        Some(old) => {
            let joined = old
                .iter()
                .zip(values)
                .map(|(a, b)| a.join(&b))
                .collect::<Vec<_>>();
            if *old == joined {
                false
            } else {
                *old = joined;
                true
            }
        }
        None => {
            incoming.insert(target, values);
            true
        }
    };
    if changed && !queue.contains(&target) {
        queue.push_back(target);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kakoi_core::{
        Span,
        ir::{Step, Type},
    };
    use std::sync::Arc;

    fn step(inst: Inst, ty: Option<Type>) -> Step {
        Step {
            span: Span(0, 1),
            ty,
            inst,
        }
    }
    fn edge(target: usize, args: &[usize]) -> Edge {
        Edge {
            target,
            args: args.to_vec(),
        }
    }
    fn int(n: BigInt) -> Step {
        step(Inst::Const(Value::Int(n)), Some(Type::Int))
    }

    #[test]
    fn gapped_huge_draw_and_branch_refinement_survive_join() {
        let huge = BigInt::parse_bytes(b"100000000000000000000000000000000", 10).unwrap();
        let set = IntegerSet::from_intervals(vec![
            (-&huge, -&huge),
            (0.into(), 0.into()),
            (huge.clone(), huge.clone()),
        ]);
        let ir = Program(vec![
            step(Inst::Block, None),
            step(
                Inst::Draw(Population::Int(Arc::new(set.clone()))),
                Some(Type::Int),
            ),
            int(0.into()),
            step(Inst::Apply(Op::Ne, vec![1, 2]), Some(Type::Bool)),
            step(Inst::Branch(3, edge(5, &[1]), edge(8, &[1])), None),
            step(Inst::Block, None),
            step(Inst::Param, Some(Type::Int)),
            step(Inst::Jump(edge(11, &[6])), None),
            step(Inst::Block, None),
            step(Inst::Param, Some(Type::Int)),
            step(Inst::Jump(edge(11, &[9])), None),
            step(Inst::Block, None),
            step(Inst::Param, Some(Type::Int)),
            step(Inst::Print(vec![12]), None),
            step(Inst::Exit, None),
        ]);
        ir.verify().unwrap();
        let facts = analyze(&ir);
        let draw = facts[1].as_int().unwrap();
        assert_eq!(draw.set.as_ref(), Some(&set));
        assert!(!draw.fits_signed(64));
        assert!(!draw.nonzero);
        assert!(facts[6].as_int().unwrap().nonzero);
        assert_eq!(facts[9].as_int().unwrap().singleton(), Some(&BigInt::ZERO));
        assert_eq!(facts[12].as_int().unwrap().set.as_ref(), Some(&set));
    }

    #[test]
    fn backedge_widens_instead_of_reusing_initial_constant() {
        let ir = Program(vec![
            step(Inst::Block, None),
            int(0.into()),
            step(Inst::Jump(edge(3, &[1])), None),
            step(Inst::Block, None),
            step(Inst::Param, Some(Type::Int)),
            int(1.into()),
            step(Inst::Apply(Op::Add, vec![4, 5]), Some(Type::Int)),
            int(10.into()),
            step(Inst::Apply(Op::Lt, vec![6, 7]), Some(Type::Bool)),
            step(Inst::Branch(8, edge(3, &[6]), edge(10, &[6])), None),
            step(Inst::Block, None),
            step(Inst::Param, Some(Type::Int)),
            step(Inst::Print(vec![11]), None),
            step(Inst::Exit, None),
        ]);
        ir.verify().unwrap();
        let facts = analyze(&ir);
        assert_eq!(facts[4], Fact::Unknown);
        let exit = facts[11].as_int().unwrap();
        assert_eq!(exit.lower, Some(10.into()));
        assert_eq!(exit.upper, None);
        assert!(exit.nonzero);
    }

    #[test]
    fn many_branch_joins_keep_precise_bounds() {
        let source = format!(
            "fn main(){{let mut x:int=0;{}print(x);}}",
            "if(?bool){x+=1;}".repeat(300)
        );
        let ir = kakoi_core::check(source.as_bytes()).unwrap();
        let facts = analyze(&ir);
        let printed =
            ir.0.iter()
                .find_map(|step| match &step.inst {
                    Inst::Print(args) => Some(args[0]),
                    _ => None,
                })
                .unwrap();
        let value = facts[printed].as_int().unwrap();
        assert_eq!(value.lower, Some(0.into()));
        assert_eq!(value.upper, Some(300.into()));
    }

    #[test]
    fn failed_path_cannot_prove_later_values() {
        let ir = Program(vec![
            int(1.into()),
            int(0.into()),
            step(Inst::Apply(Op::Div, vec![0, 1]), Some(Type::Int)),
            int(3.into()),
        ]);
        ir.verify().unwrap();
        let facts = analyze(&ir);
        assert_eq!(facts[2], Fact::Unreachable);
        assert_eq!(facts[3], Fact::Unreachable);
    }

    #[test]
    fn multiplication_bounds_include_negative_extrema_without_wraparound() {
        let a = Fact::Int(IntFact::from_set(&IntegerSet::from_intervals(vec![(
            (-5).into(),
            (-2).into(),
        )])));
        let b = Fact::Int(IntFact::from_set(&IntegerSet::from_intervals(vec![(
            3.into(),
            4.into(),
        )])));
        let result = operation(Op::Mul, &[a, b]);
        let fact = result.as_int().unwrap();
        assert_eq!(fact.lower, Some((-20).into()));
        assert_eq!(fact.upper, Some((-6).into()));
        assert!(fact.nonzero);
    }

    #[test]
    fn unknown_integer_refines_only_on_its_reached_branch() {
        let ir = Program(vec![
            step(Inst::Param, Some(Type::Int)),
            int(0.into()),
            step(Inst::Apply(Op::Ne, vec![0, 1]), Some(Type::Bool)),
        ]);
        let local = vec![
            Fact::Unknown,
            Fact::Int(IntFact::point(0.into())),
            Fact::Bool(None),
        ];
        let yes = edge(4, &[0]);
        let no = edge(5, &[0]);
        assert!(
            edge_facts(&ir, &local, 2, true, &yes)[0]
                .as_int()
                .unwrap()
                .nonzero
        );
        assert_eq!(
            edge_facts(&ir, &local, 2, false, &no)[0]
                .as_int()
                .unwrap()
                .singleton(),
            Some(&BigInt::ZERO)
        );
        assert_eq!(local[0], Fact::Unknown);
    }
}
