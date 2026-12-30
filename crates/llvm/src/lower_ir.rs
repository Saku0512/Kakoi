//! A verified representation plan between semantic KIR and LLVM text. KIR
//! retains the language contract; this layer decides where boxing occurs.
use crate::facts::{self, Fact};
use kakoi_core::{
    BigInt,
    ir::{Inst, Op, Program, Type, Value},
};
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

fn integer_repr(fact: &Fact, value: &BigInt) -> Option<Repr> {
    let fact = fact
        .as_int()
        .filter(|fact| fact.singleton() == Some(value))?;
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

fn native_apply(op: Op, args: &[usize], reps: &[Option<Repr>], ir: &Program) -> Option<Repr> {
    use Op::*;
    let types = args.iter().map(|r| ir.0[*r].ty).collect::<Vec<_>>();
    let all = |repr| args.iter().all(|r| reps[*r] == Some(repr));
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

impl Plan {
    pub(crate) fn build(ir: &Program) -> Result<Self, String> {
        ir.verify()?;
        let facts = facts::analyze(ir);
        let mut steps = Vec::with_capacity(ir.0.len());
        let mut representations = Vec::with_capacity(ir.0.len());
        for (id, source) in ir.0.iter().enumerate() {
            let native_result = if let Inst::Apply(op, args) = &source.inst {
                native_apply(*op, args, &representations, ir)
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
                (Inst::Const(Value::Int(n)), _) if integer_repr(&facts[id], n).is_some() => {
                    (integer_repr(&facts[id], n), Kind::NativeConst)
                }
                (Inst::Apply(..), _) if native_result.is_some() => {
                    (native_result, Kind::NativeApply)
                }
                (_, ty) => (ty.map(runtime_repr), Kind::Runtime),
            };
            let uses = expected_uses(ir, id, kind, &steps, repr);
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
            let expected = expected_uses(ir, id, step.kind, previous, step.repr);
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
                (Inst::Const(Value::Int(n)), Kind::NativeConst) => {
                    step.repr == integer_repr(&step.fact, n)
                }
                (Inst::Apply(op, args), Kind::NativeApply) => {
                    native_apply(*op, args, &representations, ir) == step.repr
                }
                (_, Kind::Runtime) => step.repr == source.ty.map(runtime_repr),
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

fn expected_uses(
    ir: &Program,
    id: usize,
    kind: Kind,
    prior: &[Step],
    _repr: Option<Repr>,
) -> Vec<Use> {
    let inst = &ir.0[id].inst;
    let (values, direct): (Vec<usize>, usize) = match inst {
        Inst::Apply(_, args) => (
            args.clone(),
            if kind == Kind::NativeApply {
                args.len()
            } else {
                0
            },
        ),
        Inst::Jump(edge) => (edge.args.clone(), 0),
        Inst::Branch(cond, yes, no) => {
            let mut args = vec![*cond];
            args.extend(&yes.args);
            args.extend(&no.args);
            (args, usize::from(prior[*cond].repr == Some(Repr::Bool)))
        }
        Inst::Call { args, .. } | Inst::Print(args) => (args.clone(), 0),
        Inst::Return(Some(reg)) => (vec![*reg], 0),
        Inst::Array { elements, .. } => (elements.clone(), 0),
        Inst::Record { fields, .. } => (fields.clone(), 0),
        Inst::Field { record, .. } => (vec![*record], 0),
        _ => (vec![], 0),
    };
    values
        .into_iter()
        .enumerate()
        .map(|(index, reg)| Use {
            reg,
            conversion: if index < direct || !prior[reg].repr.is_some_and(Repr::native) {
                Conversion::Direct
            } else if prior[reg].kind == Kind::Runtime {
                Conversion::ReuseHandle
            } else {
                Conversion::Box
            },
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kakoi_core::{Span, ir::Step};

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
}
