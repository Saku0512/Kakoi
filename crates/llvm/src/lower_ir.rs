//! A verified representation plan between semantic KIR and LLVM text. KIR
//! retains the language contract; this layer decides where boxing occurs.
use crate::facts::{self, Fact};
use kakoi_core::ir::{Inst, Op, Program, Type, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Repr {
    Bool,
    UnicodeScalar,
    Binary64,
    EnumTag(usize),
    NativeInt { signed: bool, bits: u8 },
    BigInt,
    Rational,
    Aggregate,
    Reference,
    Arena,
}

impl Repr {
    pub(crate) fn native(self) -> bool {
        matches!(
            self,
            Self::Bool
                | Self::UnicodeScalar
                | Self::Binary64
                | Self::EnumTag(_)
                | Self::NativeInt { .. }
        )
    }

    pub(crate) fn llvm(self) -> &'static str {
        match self {
            Self::Bool => "i1",
            Self::UnicodeScalar | Self::EnumTag(_) => "i32",
            Self::Binary64 => "double",
            Self::NativeInt { bits: 8, .. } => "i8",
            Self::NativeInt { bits: 16, .. } => "i16",
            Self::NativeInt { bits: 32, .. } => "i32",
            Self::NativeInt { bits: 64, .. } => "i64",
            _ => unreachable!("only native values have LLVM scalar types"),
        }
    }

    fn matches(self, ty: Type) -> bool {
        match (self, ty) {
            (Self::Bool, Type::Bool)
            | (Self::UnicodeScalar, Type::Char)
            | (Self::Binary64, Type::Float)
            | (Self::BigInt, Type::Int)
            | (Self::Rational, Type::Rational)
            | (Self::Aggregate, Type::Array(_) | Type::Record(_))
            | (Self::Reference, Type::String | Type::Enum(_))
            | (Self::Arena, Type::Bool | Type::Char | Type::Float) => true,
            (Self::NativeInt { bits, .. }, Type::Int) => matches!(bits, 8 | 16 | 32 | 64),
            (Self::EnumTag(owner), Type::Enum(id)) => owner == id,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Conversion {
    Direct,
    ReuseHandle,
    Box,
    WidenOrNarrow,
    UnboxInt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Use {
    pub reg: usize,
    pub conversion: Conversion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    NativeConst,
    NativeApply,
    NativeParam,
    NativeCall,
    Runtime,
}

/// Semantic obligations whose order may not be changed by lowering. The
/// runtime fallback handles failure paths, atomic updates, and cleanup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    Pure,
    MayFail,
    Draw,
    Output,
    AtomicUpdate,
    Transition,
    CallDepth,
    Return,
    Trap,
    Cleanup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    ZeroDivisor,
    IndexOutOfBounds,
    ResourceLimit,
    InvalidOperation,
    ChoiceUnavailable,
    ChoiceExhausted,
    InvalidRank,
    RecursionLimit,
    Output,
    Internal,
}

fn failures(ir: &Program, id: usize) -> Vec<Failure> {
    match &ir.0[id].inst {
        Inst::Apply(Op::Div, args) if ir.0[args[0]].ty != Some(Type::Float) => {
            vec![Failure::ZeroDivisor]
        }
        Inst::Apply(Op::Rem, _) => vec![Failure::ZeroDivisor],
        Inst::Apply(Op::Index | Op::ArraySet, _) => vec![Failure::IndexOutOfBounds],
        Inst::Apply(Op::CharsIn, _) => vec![Failure::InvalidOperation],
        Inst::Apply(Op::PatternMatches, _) => {
            vec![Failure::InvalidOperation, Failure::ResourceLimit]
        }
        Inst::Draw(_) => vec![
            Failure::ChoiceUnavailable,
            Failure::ChoiceExhausted,
            Failure::InvalidRank,
        ],
        Inst::Call { .. } => vec![Failure::RecursionLimit],
        Inst::Print(_) | Inst::Exit => vec![Failure::Output],
        Inst::Trap => vec![Failure::Internal],
        _ => vec![],
    }
}

fn effect(ir: &Program, id: usize) -> Effect {
    match &ir.0[id].inst {
        Inst::Draw(_) => Effect::Draw,
        Inst::Print(_) => Effect::Output,
        Inst::Apply(Op::ArraySet, _) => Effect::AtomicUpdate,
        Inst::Apply(Op::Div, args) if ir.0[args[0]].ty == Some(Type::Float) => Effect::Pure,
        Inst::Apply(Op::Div | Op::Rem | Op::Index | Op::PatternMatches | Op::CharsIn, _) => {
            Effect::MayFail
        }
        Inst::Jump(_) | Inst::Branch(..) => Effect::Transition,
        Inst::Call { .. } => Effect::CallDepth,
        Inst::Return(_) => Effect::Return,
        Inst::Trap => Effect::Trap,
        Inst::Exit => Effect::Cleanup,
        _ => Effect::Pure,
    }
}

fn fallback(ty: Type) -> Repr {
    match ty {
        Type::Int => Repr::BigInt,
        Type::Rational => Repr::Rational,
        Type::Array(_) | Type::Record(_) => Repr::Aggregate,
        Type::Bool | Type::Char | Type::Float => Repr::Arena,
        _ => Repr::Reference,
    }
}

fn runtime_repr(ty: Type) -> Repr {
    match ty {
        Type::Bool => Repr::Bool,
        Type::Char => Repr::UnicodeScalar,
        Type::Float => Repr::Binary64,
        _ => fallback(ty),
    }
}

fn proven_runtime_repr(ty: Type, fact: &Fact) -> Repr {
    if ty == Type::Int {
        integer_repr(fact).unwrap_or(Repr::BigInt)
    } else {
        runtime_repr(ty)
    }
}

fn native_param_repr(ty: Type, fact: &Fact) -> Option<Repr> {
    match ty {
        Type::Bool => Some(Repr::Bool),
        Type::Char => Some(Repr::UnicodeScalar),
        Type::Float => Some(Repr::Binary64),
        Type::Int => integer_repr(fact),
        _ => None,
    }
}

pub(crate) fn integer_repr(fact: &Fact) -> Option<Repr> {
    let fact = fact.as_int()?;
    for bits in [8, 16, 32, 64] {
        if fact.fits_signed(bits) {
            return Some(Repr::NativeInt { signed: true, bits });
        }
        if fact.fits_unsigned(bits) {
            return Some(Repr::NativeInt {
                signed: false,
                bits,
            });
        }
    }
    None
}

fn integer_call_repr(ir: &Program, facts: &[Fact], function: usize) -> Option<Repr> {
    let mut result = None;
    for (id, step) in ir.0.iter().enumerate() {
        if matches!(&step.inst, Inst::Call { function: callee, .. } if *callee == function) {
            let repr = integer_repr(&facts[id])?;
            if result.is_some_and(|previous| previous != repr) {
                return None;
            }
            result = Some(repr);
        }
    }
    result
}

fn native_apply(
    op: Op,
    args: &[usize],
    reps: &[Option<Repr>],
    ir: &Program,
    fact: &Fact,
) -> Option<Repr> {
    use Op::*;
    let types = args.iter().map(|r| ir.0[*r].ty).collect::<Vec<_>>();
    let all = |repr| args.iter().all(|r| reps[*r] == Some(repr));
    let native_ints = || {
        args.iter()
            .all(|r| matches!(reps[*r], Some(Repr::NativeInt { .. })))
    };
    match (op, types.as_slice()) {
        (Not, [Some(Type::Bool)]) if all(Repr::Bool) => Some(Repr::Bool),
        (Both | Either, [Some(Type::Bool), Some(Type::Bool)]) if all(Repr::Bool) => {
            Some(Repr::Bool)
        }
        (Neg, [Some(Type::Float)]) if all(Repr::Binary64) => Some(Repr::Binary64),
        (Add | Sub | Mul | Div, [Some(Type::Float), Some(Type::Float)]) if all(Repr::Binary64) => {
            Some(Repr::Binary64)
        }
        (Eq | Ne | Lt | Le | Gt | Ge, [Some(Type::Float), Some(Type::Float)])
            if all(Repr::Binary64) =>
        {
            Some(Repr::Bool)
        }
        (Eq | Ne | Lt | Le | Gt | Ge, [Some(Type::Char), Some(Type::Char)])
            if all(Repr::UnicodeScalar) =>
        {
            Some(Repr::Bool)
        }
        (Eq | Ne | Lt | Le | Gt | Ge, [Some(Type::Bool), Some(Type::Bool)]) if all(Repr::Bool) => {
            Some(Repr::Bool)
        }
        (Eq | Ne | Lt | Le | Gt | Ge, [Some(Type::Enum(a)), Some(Type::Enum(b))])
            if a == b && all(Repr::EnumTag(*a)) =>
        {
            Some(Repr::Bool)
        }
        (Neg, [Some(Type::Int)]) if native_ints() => integer_repr(fact),
        (Add | Sub | Mul | Div | Rem, [Some(Type::Int), Some(Type::Int)]) if native_ints() => {
            integer_repr(fact)
        }
        (Wrap | Clamp | Bounce, [Some(Type::Int), Some(Type::Int), Some(Type::Int)])
            if native_ints() =>
        {
            integer_repr(fact)
        }
        (Eq | Ne | Lt | Le | Gt | Ge, [Some(Type::Int), Some(Type::Int)]) if native_ints() => {
            Some(Repr::Bool)
        }
        (Choose, [Some(Type::Bool), Some(a), Some(b)])
            if a == b
                && reps[args[0]] == Some(Repr::Bool)
                && reps[args[1]] == reps[args[2]]
                && reps[args[1]].is_some_and(|r| r.native() && !matches!(r, Repr::EnumTag(_))) =>
        {
            reps[args[1]]
        }
        _ => None,
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Step {
    pub repr: Option<Repr>,
    pub kind: Kind,
    pub effect: Effect,
    pub failures: Vec<Failure>,
    pub uses: Vec<Use>,
    pub fact: Fact,
}

pub(crate) struct Plan {
    pub steps: Vec<Step>,
}

/// A post-check, register-preserving rewrite of native scalar instructions.
/// All effectful and possibly failing KIR steps retain their original order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Rewrite {
    Keep,
    Constant(Value),
    Reuse(usize),
    Hoist { before: usize, args: Vec<usize> },
    Dead,
}

pub(crate) struct Rewrites(pub Vec<Rewrite>);

fn known_scalar(ir: &Program, plan: &Plan, id: usize) -> Option<Value> {
    match &ir.0[id].inst {
        Inst::Const(value @ (Value::Bool(_) | Value::Char(_) | Value::Int(_))) => {
            Some(value.clone())
        }
        _ => match &plan.steps[id].fact {
            Fact::Bool(Some(value)) => Some(Value::Bool(*value)),
            Fact::Int(fact) => fact
                .singleton()
                .and_then(|n| i64::try_from(n).ok())
                .map(|n| Value::Int(n.into())),
            _ => None,
        },
    }
}

fn folded(ir: &Program, plan: &Plan, id: usize) -> Option<Value> {
    let Inst::Apply(op, args) = &ir.0[id].inst else {
        return None;
    };
    if plan.steps[id].kind != Kind::NativeApply
        || plan.steps[id].effect != Effect::Pure
        || !plan.steps[id].failures.is_empty()
    {
        return None;
    }
    let values = args
        .iter()
        .map(|arg| known_scalar(ir, plan, *arg))
        .collect::<Option<Vec<_>>>()?;
    let refs = values.iter().collect::<Vec<_>>();
    let result = op.eval(&refs).ok()?;
    if result.ty() != ir.0[id].ty? {
        return None;
    }
    // Do not turn arbitrary-precision or host-dependent floating work into a
    // compile-time computation. Small exact integers and predicates are safe.
    match &result {
        Value::Int(n) if i64::try_from(n).is_ok() => {}
        Value::Bool(_) | Value::Char(_) => {}
        _ => return None,
    }
    Some(result)
}

fn forwarded_params(ir: &Program, anchor: usize) -> BTreeSet<usize> {
    let mut equivalent = BTreeSet::from([anchor]);
    loop {
        let mut changed = false;
        for (id, step) in ir.0.iter().enumerate() {
            if !matches!(step.inst, Inst::Param) || equivalent.contains(&id) {
                continue;
            }
            let Some(block) = (0..id).rev().find(|&n| matches!(ir.0[n].inst, Inst::Block)) else {
                continue;
            };
            let position = id - block - 1;
            let incoming =
                ir.0.iter()
                    .flat_map(|step| match &step.inst {
                        Inst::Jump(edge) if edge.target == block => vec![edge.args[position]],
                        Inst::Branch(_, yes, no) => [yes, no]
                            .into_iter()
                            .filter(|edge| edge.target == block)
                            .map(|edge| edge.args[position])
                            .collect(),
                        _ => vec![],
                    })
                    .collect::<Vec<_>>();
            if !incoming.is_empty() && incoming.iter().all(|reg| equivalent.contains(reg)) {
                changed |= equivalent.insert(id);
            }
        }
        if !changed {
            return equivalent;
        }
    }
}

fn hoist_candidate(ir: &Program, plan: &Plan, id: usize) -> Option<(usize, Vec<usize>)> {
    if plan.steps[id].kind != Kind::NativeApply
        || plan.steps[id].effect != Effect::Pure
        || !plan.steps[id].failures.is_empty()
    {
        return None;
    }
    let Inst::Apply(_, args) = &ir.0[id].inst else {
        return None;
    };
    if ir.0[id].ty == Some(Type::Float) || args.iter().any(|&arg| ir.0[arg].ty == Some(Type::Float))
    {
        return None;
    }
    let header = (0..id)
        .rev()
        .find(|&n| matches!(ir.0[n].inst, Inst::Block))?;
    let params = (header + 1..id)
        .take_while(|&n| matches!(ir.0[n].inst, Inst::Param))
        .collect::<Vec<_>>();
    let positions = args
        .iter()
        .map(|arg| params.iter().position(|p| p == arg))
        .collect::<Option<Vec<_>>>()?;
    let forwarded = args
        .iter()
        .map(|&param| forwarded_params(ir, param))
        .collect::<Vec<_>>();
    let entry = (0..header)
        .rev()
        .find(|&n| matches!(ir.0[n].inst, Inst::Function { .. }))
        .map_or(0, |n| n + 1);
    let mut before = None;
    let mut backedges = 0;
    for (source, step) in ir.0.iter().enumerate() {
        let edge = match &step.inst {
            Inst::Jump(edge) if edge.target == header => edge,
            Inst::Branch(_, yes, no) if yes.target == header || no.target == header => return None,
            _ => continue,
        };
        if source < header {
            if source < entry || before.replace((source, edge)).is_some() {
                return None;
            }
        } else {
            backedges += 1;
            if positions
                .iter()
                .zip(&forwarded)
                .any(|(&position, equivalent)| !equivalent.contains(&edge.args[position]))
            {
                return None;
            }
        }
    }
    let (before, edge) = before?;
    if backedges == 0 {
        return None;
    }
    // An external edge must dominate the header. Removing it must make the
    // header unreachable even through another later block or loop path.
    let mut seen = vec![false; ir.0.len()];
    let mut work = vec![entry];
    while let Some(block) = work.pop() {
        if block == header {
            return None;
        }
        if seen[block] {
            continue;
        }
        seen[block] = true;
        let terminator = (block + 1..ir.0.len()).find(|&n| {
            matches!(
                ir.0[n].inst,
                Inst::Jump(_)
                    | Inst::Branch(..)
                    | Inst::Exit
                    | Inst::Return(_)
                    | Inst::Trap
                    | Inst::Function { .. }
            )
        })?;
        if terminator == before {
            continue;
        }
        match &ir.0[terminator].inst {
            Inst::Jump(next) => work.push(next.target),
            Inst::Branch(_, yes, no) => work.extend([yes.target, no.target]),
            _ => {}
        }
    }
    let mapped = positions
        .iter()
        .map(|&position| edge.args[position])
        .collect::<Vec<_>>();
    if args.iter().zip(&mapped).any(|(param, source)| {
        plan.steps[*param].repr != plan.steps[*source].repr
            || !plan.steps[*source].repr.is_some_and(Repr::native)
    }) {
        return None;
    }
    Some((before, mapped))
}

impl Rewrites {
    pub(crate) fn build(ir: &Program, plan: &Plan) -> Result<Self, String> {
        plan.verify(ir)?;
        let mut actions = vec![Rewrite::Keep; ir.0.len()];
        let mut expressions: BTreeMap<(u8, Vec<usize>), usize> = BTreeMap::new();
        for (id, source) in ir.0.iter().enumerate() {
            if matches!(source.inst, Inst::Block | Inst::Function { .. }) {
                expressions.clear();
            }
            let Inst::Apply(op, args) = &source.inst else {
                continue;
            };
            if plan.steps[id].kind != Kind::NativeApply
                || plan.steps[id].effect != Effect::Pure
                || !plan.steps[id].failures.is_empty()
            {
                continue;
            }
            if let Some(value) = folded(ir, plan, id) {
                actions[id] = Rewrite::Constant(value);
                continue;
            }
            let key = (*op as u8, args.clone());
            if let Some(previous) = expressions.get(&key).copied() {
                if plan.steps[previous].repr == plan.steps[id].repr {
                    actions[id] = Rewrite::Reuse(previous);
                    continue;
                }
            }
            if let Some((before, args)) = hoist_candidate(ir, plan, id) {
                actions[id] = Rewrite::Hoist { before, args };
            }
            expressions.insert(key, id);
        }
        let mut used = vec![false; ir.0.len()];
        for step in &plan.steps {
            for operand in &step.uses {
                used[operand.reg] = true;
            }
        }
        for action in &actions {
            if let Rewrite::Reuse(previous) = action {
                used[*previous] = true;
            }
        }
        for (id, action) in actions.iter_mut().enumerate() {
            if !used[id]
                && matches!(plan.steps[id].kind, Kind::NativeConst | Kind::NativeApply)
                && plan.steps[id].effect == Effect::Pure
                && plan.steps[id].failures.is_empty()
            {
                *action = Rewrite::Dead;
            }
        }
        let result = Self(actions);
        result.verify(ir, plan)?;
        Ok(result)
    }

    pub(crate) fn verify(&self, ir: &Program, plan: &Plan) -> Result<(), String> {
        plan.verify(ir)?;
        if self.0.len() != ir.0.len() {
            return Err("rewrite length differs from KIR".into());
        }
        let mut block = 0;
        let mut blocks = vec![0; ir.0.len()];
        for (id, source) in ir.0.iter().enumerate() {
            if matches!(source.inst, Inst::Block | Inst::Function { .. }) {
                block = id;
            }
            blocks[id] = block;
        }
        for (id, action) in self.0.iter().enumerate() {
            match action {
                Rewrite::Keep => {}
                Rewrite::Constant(value) if folded(ir, plan, id).as_ref() == Some(value) => {}
                Rewrite::Reuse(previous)
                    if *previous < id
                        && blocks[*previous] == blocks[id]
                        && plan.steps[id].kind == Kind::NativeApply
                        && plan.steps[id].effect == Effect::Pure
                        && plan.steps[id].failures.is_empty()
                        && plan.steps[*previous].repr == plan.steps[id].repr
                        && matches!((&ir.0[*previous].inst, &ir.0[id].inst),
                        (Inst::Apply(a, x), Inst::Apply(b, y)) if a == b && x == y)
                        && self.0[*previous] != Rewrite::Dead => {}
                Rewrite::Hoist { before, args }
                    if hoist_candidate(ir, plan, id).as_ref() == Some(&(*before, args.clone())) => {
                }
                Rewrite::Dead
                    if matches!(plan.steps[id].kind, Kind::NativeConst | Kind::NativeApply)
                        && plan.steps[id].effect == Effect::Pure
                        && plan.steps[id].failures.is_empty()
                        && !plan
                            .steps
                            .iter()
                            .skip(id + 1)
                            .any(|step| step.uses.iter().any(|operand| operand.reg == id))
                        && !self.0.iter().any(
                            |other| matches!(other, Rewrite::Reuse(source) if *source == id),
                        ) => {}
                _ => return Err(format!("unproven scalar rewrite at %{id}")),
            }
        }
        Ok(())
    }
}

impl Plan {
    pub(crate) fn build(ir: &Program) -> Result<Self, String> {
        ir.verify()?;
        let facts = facts::analyze(ir);
        let mut steps = Vec::with_capacity(ir.0.len());
        let mut representations = Vec::with_capacity(ir.0.len());
        for (id, source) in ir.0.iter().enumerate() {
            let native_result = if let Inst::Apply(op, args) = &source.inst {
                native_apply(*op, args, &representations, ir, &facts[id])
            } else {
                None
            };
            let (repr, kind) = match (&source.inst, source.ty) {
                (Inst::Const(Value::Bool(_)), _) => (Some(Repr::Bool), Kind::NativeConst),
                (Inst::Const(Value::Char(_)), _) => (Some(Repr::UnicodeScalar), Kind::NativeConst),
                (Inst::Const(Value::Float(_)), _) => (Some(Repr::Binary64), Kind::NativeConst),
                (Inst::Const(Value::Enum(owner, _)), _) => {
                    (Some(Repr::EnumTag(*owner)), Kind::NativeConst)
                }
                (Inst::Const(Value::Int(_)), _) if integer_repr(&facts[id]).is_some() => {
                    (integer_repr(&facts[id]), Kind::NativeConst)
                }
                (Inst::Apply(..), _) if native_result.is_some() => {
                    (native_result, Kind::NativeApply)
                }
                (Inst::Param, Some(ty)) => match native_param_repr(ty, &facts[id]) {
                    Some(repr) => (Some(repr), Kind::NativeParam),
                    None => (Some(runtime_repr(ty)), Kind::Runtime),
                },
                (Inst::Call { function, .. }, Some(Type::Int))
                    if integer_call_repr(ir, &facts, *function).is_some() =>
                {
                    (integer_call_repr(ir, &facts, *function), Kind::NativeCall)
                }
                (Inst::Call { .. }, Some(ty @ (Type::Bool | Type::Char | Type::Float))) => {
                    (native_param_repr(ty, &facts[id]), Kind::NativeCall)
                }
                (_, ty) => (
                    ty.map(|ty| proven_runtime_repr(ty, &facts[id])),
                    Kind::Runtime,
                ),
            };
            let uses = expected_uses(ir, id, kind, &steps, &facts);
            representations.push(repr);
            steps.push(Step {
                repr,
                kind,
                effect: effect(ir, id),
                failures: failures(ir, id),
                uses,
                fact: facts[id].clone(),
            });
        }
        let plan = Self { steps };
        plan.verify(ir)?;
        Ok(plan)
    }

    pub(crate) fn verify(&self, ir: &Program) -> Result<(), String> {
        ir.verify()?;
        if self.steps.len() != ir.0.len() {
            return Err("lowered step count differs from KIR".into());
        }
        let proven_facts = facts::analyze(ir);
        let representations = self.steps.iter().map(|s| s.repr).collect::<Vec<_>>();
        for (id, (step, source)) in self.steps.iter().zip(&ir.0).enumerate() {
            if step.fact != proven_facts[id] {
                return Err(format!("unproven value fact at %{id}"));
            }
            if step.effect != effect(ir, id) {
                return Err(format!("effect mismatch at %{id}"));
            }
            if step.failures != failures(ir, id) {
                return Err(format!("failure obligation mismatch at %{id}"));
            }
            if step.repr.is_some() != source.ty.is_some()
                || step.repr.zip(source.ty).is_some_and(|(r, t)| !r.matches(t))
            {
                return Err(format!("representation mismatch at %{id}"));
            }
            let previous = &self.steps[..id];
            let expected = expected_uses(ir, id, step.kind, previous, &proven_facts);
            if step.uses != expected {
                return Err(format!("operand conversion mismatch at %{id}"));
            }
            let eligible = match (&source.inst, step.kind) {
                (Inst::Const(Value::Bool(_)), Kind::NativeConst) => step.repr == Some(Repr::Bool),
                (Inst::Const(Value::Char(_)), Kind::NativeConst) => {
                    step.repr == Some(Repr::UnicodeScalar)
                }
                (Inst::Const(Value::Float(_)), Kind::NativeConst) => {
                    step.repr == Some(Repr::Binary64)
                }
                (Inst::Const(Value::Enum(owner, _)), Kind::NativeConst) => {
                    step.repr == Some(Repr::EnumTag(*owner))
                }
                (Inst::Const(Value::Int(_)), Kind::NativeConst) => {
                    step.repr == integer_repr(&step.fact)
                }
                (Inst::Apply(op, args), Kind::NativeApply) => {
                    native_apply(*op, args, &representations, ir, &step.fact) == step.repr
                }
                (Inst::Param, Kind::NativeParam) => {
                    step.repr == source.ty.and_then(|ty| native_param_repr(ty, &step.fact))
                }
                (Inst::Call { function, .. }, Kind::NativeCall) => {
                    let expected = match source.ty {
                        Some(Type::Int) => integer_call_repr(ir, &proven_facts, *function),
                        Some(ty) => native_param_repr(ty, &step.fact),
                        None => None,
                    };
                    step.repr == expected
                }
                (_, Kind::Runtime) => {
                    let expected = if matches!(source.inst, Inst::Param) {
                        source.ty.map(runtime_repr)
                    } else {
                        source.ty.map(|ty| proven_runtime_repr(ty, &step.fact))
                    };
                    step.repr == expected
                }
                _ => false,
            };
            if !eligible {
                return Err(format!("invalid native operation or fallback at %{id}"));
            }
            if step
                .uses
                .iter()
                .any(|use_| use_.reg >= id || self.steps[use_.reg].repr.is_none())
            {
                return Err(format!("invalid lowered operand at %{id}"));
            }
        }
        Ok(())
    }

    pub(crate) fn dump(&self, ir: &Program) -> String {
        let mut out =
            String::from("; Verified native lowering plan (KIR semantics remain authoritative)\n");
        for (id, step) in self.steps.iter().enumerate() {
            writeln!(
                out,
                "%{id}: {:?} {:?} {:?} {:?} {:?} ; {:?}",
                step.kind, step.repr, step.effect, step.failures, step.uses, step.fact
            )
            .unwrap();
            let _ = &ir.0[id];
        }
        out
    }
}

fn expected_uses(ir: &Program, id: usize, kind: Kind, prior: &[Step], facts: &[Fact]) -> Vec<Use> {
    let inst = &ir.0[id].inst;
    let edge_uses = |edge: &kakoi_core::ir::Edge| {
        let params = (edge.target + 1..ir.0.len())
            .take_while(|&param| matches!(ir.0[param].inst, Inst::Param));
        edge.args
            .iter()
            .copied()
            .zip(params)
            .map(|(reg, param)| {
                (
                    reg,
                    ir.0[param]
                        .ty
                        .and_then(|ty| native_param_repr(ty, &facts[param])),
                )
            })
            .collect::<Vec<_>>()
    };
    let values: Vec<(usize, Option<Repr>)> = match inst {
        Inst::Apply(_, args) => args
            .iter()
            .map(|&reg| {
                (
                    reg,
                    (kind == Kind::NativeApply)
                        .then_some(prior[reg].repr)
                        .flatten(),
                )
            })
            .collect(),
        Inst::Jump(edge) => edge_uses(edge),
        Inst::Branch(cond, yes, no) => {
            let mut args = vec![(*cond, Some(Repr::Bool))];
            args.extend(edge_uses(yes));
            args.extend(edge_uses(no));
            args
        }
        Inst::Call { function, args } => {
            let start =
                ir.0.iter()
                    .enumerate()
                    .filter_map(|(index, step)| {
                        matches!(step.inst, Inst::Function { .. }).then_some(index)
                    })
                    .nth(*function)
                    .expect("verified callee");
            args.iter()
                .copied()
                .zip(start + 2..start + 2 + args.len())
                .map(|(reg, param)| {
                    (
                        reg,
                        ir.0[param]
                            .ty
                            .and_then(|ty| native_param_repr(ty, &facts[param])),
                    )
                })
                .collect()
        }
        Inst::Return(Some(reg)) => {
            let native = match ir.0[..id].iter().rev().find_map(|step| {
                if let Inst::Function { result, .. } = &step.inst {
                    Some(*result)
                } else {
                    None
                }
            }) {
                Some(Some(Type::Bool)) => Some(Repr::Bool),
                Some(Some(Type::Char)) => Some(Repr::UnicodeScalar),
                Some(Some(Type::Float)) => Some(Repr::Binary64),
                _ => None,
            };
            vec![(*reg, native)]
        }
        Inst::Print(args) => args.iter().map(|&reg| (reg, None)).collect(),
        Inst::Array { elements, .. } => elements.iter().map(|&reg| (reg, None)).collect(),
        Inst::Record { fields, .. } => fields.iter().map(|&reg| (reg, None)).collect(),
        Inst::Field { record, .. } => vec![(*record, None)],
        _ => vec![],
    };
    values
        .into_iter()
        .map(|(reg, target)| Use {
            reg,
            conversion: match (prior[reg].repr, target) {
                (Some(source), Some(target)) if source == target => Conversion::Direct,
                (Some(Repr::NativeInt { .. }), Some(Repr::NativeInt { .. })) => {
                    Conversion::WidenOrNarrow
                }
                (Some(Repr::BigInt), Some(Repr::NativeInt { .. })) => Conversion::UnboxInt,
                (Some(source), None) if source.native() && prior[reg].kind != Kind::Runtime => {
                    Conversion::Box
                }
                (Some(source), None) if source.native() => Conversion::ReuseHandle,
                _ => Conversion::Direct,
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kakoi_core::{Span, ir::Step, sampling::Population};

    #[test]
    fn scalar_rewrites_preserve_draw_and_reject_effect_changes() {
        let step = |inst, ty| Step {
            span: Span(0, 1),
            inst,
            ty,
        };
        let ir = Program(vec![
            step(Inst::Draw(Population::Bool), Some(Type::Bool)),
            step(Inst::Apply(Op::Not, vec![0]), Some(Type::Bool)),
            step(Inst::Apply(Op::Not, vec![0]), Some(Type::Bool)),
            step(Inst::Print(vec![2]), None),
            step(Inst::Const(Value::Int(4.into())), Some(Type::Int)),
            step(Inst::Const(Value::Int(5.into())), Some(Type::Int)),
            step(Inst::Apply(Op::Add, vec![4, 5]), Some(Type::Int)),
        ]);
        let plan = Plan::build(&ir).unwrap();
        let rewrites = Rewrites::build(&ir, &plan).unwrap();
        assert_eq!(rewrites.0[0], Rewrite::Keep);
        assert_eq!(rewrites.0[2], Rewrite::Reuse(1));
        assert_eq!(rewrites.0[6], Rewrite::Dead);
        let mut invalid = rewrites;
        invalid.0[0] = Rewrite::Dead;
        assert!(invalid.verify(&ir, &plan).is_err());
    }

    #[test]
    fn singleton_draw_value_propagates_but_draw_remains_live() {
        use kakoi_core::integer_set::IntegerSet;
        use std::sync::Arc;
        let set = IntegerSet::from_intervals(vec![(3.into(), 3.into())]);
        let step = |inst, ty| Step {
            span: Span(0, 1),
            inst,
            ty,
        };
        let ir = Program(vec![
            step(Inst::Draw(Population::Int(Arc::new(set))), Some(Type::Int)),
            step(Inst::Const(Value::Int(2.into())), Some(Type::Int)),
            step(Inst::Apply(Op::Add, vec![0, 1]), Some(Type::Int)),
            step(Inst::Print(vec![2]), None),
        ]);
        let plan = Plan::build(&ir).unwrap();
        let rewrites = Rewrites::build(&ir, &plan).unwrap();
        assert_eq!(rewrites.0[0], Rewrite::Keep);
        assert_eq!(rewrites.0[2], Rewrite::Constant(Value::Int(5.into())));
    }

    #[test]
    fn invariant_loop_expression_moves_to_dominating_edge() {
        let source = b"fn main(){let x:bool=?bool;for(i in int[1..3]){print(!x,i);}}";
        let ir = kakoi_core::check_all(source).unwrap();
        let plan = Plan::build(&ir).unwrap();
        let rewrites = Rewrites::build(&ir, &plan).unwrap();
        let (id, _) =
            ir.0.iter()
                .enumerate()
                .find(|(_, step)| matches!(step.inst, Inst::Apply(Op::Not, _)))
                .unwrap();
        assert!(
            matches!(rewrites.0[id], Rewrite::Hoist { .. }),
            "{:?}",
            rewrites.0[id]
        );
        assert!(
            rewrites
                .0
                .iter()
                .any(|action| matches!(action, Rewrite::Keep))
        );
        let mut invalid = rewrites;
        invalid.0[id] = Rewrite::Hoist {
            before: usize::MAX,
            args: vec![],
        };
        assert!(invalid.verify(&ir, &plan).is_err());
    }

    #[test]
    fn typed_kir_with_invalid_encoded_strings_retains_failure_obligations() {
        let string = |value: &str| Step {
            span: Span(0, 1),
            ty: Some(Type::String),
            inst: Inst::Const(Value::String(value.into())),
        };
        let source = string("abc");
        let invalid_chars = string("not-a-character-set");
        let invalid_pattern = string("[");
        let ir = Program(vec![
            source,
            invalid_chars,
            Step {
                span: Span(0, 1),
                ty: Some(Type::Bool),
                inst: Inst::Apply(Op::CharsIn, vec![0, 1]),
            },
            invalid_pattern,
            Step {
                span: Span(0, 1),
                ty: Some(Type::Bool),
                inst: Inst::Apply(Op::PatternMatches, vec![0, 3]),
            },
        ]);
        ir.verify().unwrap();
        let plan = Plan::build(&ir).unwrap();
        assert_eq!(plan.steps[2].effect, Effect::MayFail);
        assert_eq!(plan.steps[2].failures, vec![Failure::InvalidOperation]);
        assert_eq!(plan.steps[4].effect, Effect::MayFail);
        assert_eq!(
            plan.steps[4].failures,
            vec![Failure::InvalidOperation, Failure::ResourceLimit]
        );
        let values = [
            Value::String("abc".into()),
            Value::String("not-a-character-set".into()),
            Value::String("[".into()),
        ];
        assert_eq!(
            Op::CharsIn.eval(&[&values[0], &values[1]]),
            Err("InvalidOperation")
        );
        assert_eq!(
            Op::PatternMatches.eval(&[&values[0], &values[2]]),
            Err("InvalidOperation")
        );
    }

    #[test]
    fn draw_plan_records_entropy_and_rank_stream_failures() {
        let ir = kakoi_core::check(b"fn main(){print(?int[1..6]);}").unwrap();
        let plan = Plan::build(&ir).unwrap();
        let draw =
            ir.0.iter()
                .position(|step| matches!(step.inst, Inst::Draw(_)))
                .unwrap();
        assert_eq!(plan.steps[draw].effect, Effect::Draw);
        assert_eq!(
            plan.steps[draw].failures,
            vec![
                Failure::ChoiceUnavailable,
                Failure::ChoiceExhausted,
                Failure::InvalidRank,
            ]
        );
    }

    #[test]
    fn malformed_lowered_plan_is_rejected() {
        let ir = kakoi_core::check(b"fn main(){print(true,!false,1.5+2.0);}").unwrap();
        let mut plan = Plan::build(&ir).unwrap();
        let native = plan
            .steps
            .iter()
            .position(|s| s.kind == Kind::NativeApply)
            .unwrap();
        plan.steps[native].effect = Effect::Draw;
        assert!(plan.verify(&ir).unwrap_err().contains("effect mismatch"));
        plan.steps[native].effect = Effect::Pure;
        plan.steps[native].repr = Some(Repr::BigInt);
        assert!(plan.verify(&ir).is_err());
        plan.steps[native].repr = Some(Repr::Bool);
        plan.steps[native].uses[0].conversion = Conversion::Box;
        assert!(plan.verify(&ir).is_err());
        plan.steps[native].uses[0].conversion = Conversion::Direct;
        plan.steps[native].fact = Fact::Unknown;
        assert!(
            plan.verify(&ir)
                .unwrap_err()
                .contains("unproven value fact")
        );
        plan.steps[native].fact = facts::analyze(&ir)[native].clone();
        plan.steps[native].failures.push(Failure::ZeroDivisor);
        assert!(
            plan.verify(&ir)
                .unwrap_err()
                .contains("failure obligation mismatch")
        );
    }

    #[test]
    fn native_call_abi_and_range_facts_cannot_be_rewritten_by_a_plan() {
        let ir = kakoi_core::check_all(b"fn id(x:i8)->i8{return x;}fn main(){print(id(i8(7)));}")
            .unwrap();
        let plan = Plan::build(&ir).unwrap();
        let call = plan
            .steps
            .iter()
            .position(|step| step.kind == Kind::NativeCall)
            .unwrap();
        let mut invalid = Plan::build(&ir).unwrap();
        invalid.steps[call].repr = Some(Repr::NativeInt {
            signed: false,
            bits: 8,
        });
        assert!(invalid.verify(&ir).is_err());
        invalid = Plan::build(&ir).unwrap();
        invalid.steps[call].uses[0].conversion = Conversion::Box;
        assert!(invalid.verify(&ir).is_err());

        let constant = plan
            .steps
            .iter()
            .position(|step| {
                step.kind == Kind::NativeConst && step.repr.is_some_and(|r| r.matches(Type::Int))
            })
            .unwrap();
        invalid = plan;
        invalid.steps[constant].repr = Some(Repr::NativeInt {
            signed: false,
            bits: 64,
        });
        assert!(invalid.verify(&ir).is_err());
    }
}
