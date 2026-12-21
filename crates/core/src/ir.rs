//! Each instruction defines its own register. Print has no result.
//! Nominal checks happen before lowering. Wrap stays explicit in the IR.
use crate::{BigInt, Span};
use std::{
    fmt,
    io::{self, Write},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Int,
    Bool,
    String,
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Value {
    Int(BigInt),
    Bool(bool),
    String(Arc<str>),
}
impl Value {
    pub fn ty(&self) -> Type {
        match self {
            Self::Int(_) => Type::Int,
            Self::Bool(_) => Type::Bool,
            Self::String(_) => Type::String,
        }
    }
}
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(n) => n.fmt(f),
            Self::Bool(b) => b.fmt(f),
            Self::String(s) => s.fmt(f),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Neg,
    Not,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Wrap,
}
impl Op {
    pub fn result(self, args: &[Type]) -> Option<Type> {
        use Op::*;
        use Type::*;
        match (self, args) {
            (Neg, [Int]) | (Add | Sub | Mul | Div | Rem, [Int, Int]) | (Wrap, [Int, Int, Int]) => {
                Some(Int)
            }
            (Not, [Bool]) => Some(Bool),
            (Eq | Ne | Lt | Le | Gt | Ge, [a, b]) if a == b => Some(Bool),
            _ => None,
        }
    }
    pub fn eval(self, args: &[&Value]) -> Result<Value, &'static str> {
        use Op::*;
        use Value::*;
        match (self, args) {
            (Neg, [Int(a)]) => Ok(Int(-a)),
            (Not, [Bool(a)]) => Ok(Bool(!a)),
            (Add, [Int(a), Int(b)]) => Ok(Int(a + b)),
            (Sub, [Int(a), Int(b)]) => Ok(Int(a - b)),
            (Mul, [Int(a), Int(b)]) => Ok(Int(a * b)),
            (Div | Rem, [Int(_), Int(b)]) if b == &BigInt::ZERO => Err("ZeroDivisor"),
            (Div, [Int(a), Int(b)]) => Ok(Int(a / b)),
            (Rem, [Int(a), Int(b)]) => Ok(Int(a % b)),
            (Wrap, [Int(n), Int(lo), Int(hi)]) if lo <= hi => {
                let width = hi - lo + 1u8;
                let r = (n - lo) % &width;
                Ok(Int(lo + if r < BigInt::ZERO { r + width } else { r }))
            }
            (op, [a, b]) if a.ty() == b.ty() => Ok(Bool(match op {
                Eq => a == b,
                Ne => a != b,
                Lt => a < b,
                Le => a <= b,
                Gt => a > b,
                Ge => a >= b,
                _ => return Err("InvalidOperation"),
            })),
            _ => Err("InvalidOperation"),
        }
    }
}

pub type Reg = usize;
#[derive(Debug)]
pub enum Inst {
    Const(Value),
    Apply(Op, Vec<Reg>),
    Print(Vec<Reg>),
}
#[derive(Debug)]
pub struct Step {
    pub span: Span,
    pub ty: Option<Type>,
    pub inst: Inst,
}
#[derive(Debug, Default)]
pub struct Program(pub Vec<Step>);
impl Program {
    /// Verify the IR contract without evaluating it. Registers are step
    /// indices, not runtime handles. Spans can overlap or repeat (e.g. wrap).
    pub fn verify(&self) -> Result<(), String> {
        for (id, step) in self.0.iter().enumerate() {
            let fail = || format!("invalid instruction at %{id}");
            let Span(start, end) = step.span;
            if start >= end || end > isize::MAX as usize {
                return Err(format!("invalid source span at %{id}: {start}..{end}"));
            }
            let input = |&reg: &Reg| {
                self.0[..id]
                    .get(reg)
                    .and_then(|s| s.ty)
                    .ok_or_else(|| format!("invalid operand %{reg} at %{id}"))
            };
            let ty = match &step.inst {
                Inst::Const(v) => Some(v.ty()),
                Inst::Apply(op, args) => {
                    // No scalar operation takes more than three operands.
                    let mut types = [Type::Int; 3];
                    let signature = types.get_mut(..args.len()).ok_or_else(fail)?;
                    for (slot, reg) in signature.iter_mut().zip(args) {
                        *slot = input(reg)?;
                    }
                    let result = op.result(signature).ok_or_else(fail)?;
                    if *op == Op::Wrap {
                        match (&self.0[args[1]].inst, &self.0[args[2]].inst) {
                            (Inst::Const(Value::Int(a)), Inst::Const(Value::Int(b))) if a <= b => {}
                            _ => return Err(fail()),
                        }
                    }
                    Some(result)
                }
                Inst::Print(args) => {
                    for reg in args {
                        input(reg)?;
                    }
                    None
                }
            };
            if ty != step.ty {
                return Err(fail());
            }
        }
        Ok(())
    }

    /// Source-relative properties can only be checked while the source exists.
    pub fn verify_source(&self, source: &str) -> Result<(), String> {
        self.verify()?;
        for (id, step) in self.0.iter().enumerate() {
            let Span(start, end) = step.span;
            if source.get(start..end).is_none() {
                return Err(format!(
                    "invalid UTF-8 source range at %{id}: {start}..{end}"
                ));
            }
        }
        Ok(())
    }

    pub fn interpret(&self, mut out: impl Write) -> io::Result<()> {
        self.verify()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let mut regs: Vec<Option<Value>> = Vec::new();
        for step in &self.0 {
            let get = |i: &usize| regs[*i].as_ref().unwrap();
            let result = match &step.inst {
                Inst::Const(v) => Some(v.clone()),
                Inst::Apply(op, args) => {
                    match op.eval(&args.iter().map(get).collect::<Vec<_>>()) {
                        Ok(value) => Some(value),
                        Err(code) => {
                            // Match the runtime's error order for buffered writers.
                            out.flush()?;
                            return Err(io::Error::other(code));
                        }
                    }
                }
                Inst::Print(args) => {
                    for (i, v) in args.iter().map(get).enumerate() {
                        if i > 0 {
                            out.write_all(b" ")?
                        }
                        write!(out, "{v}")?;
                    }
                    writeln!(out)?;
                    None
                }
            };
            regs.push(result);
        }
        out.flush()
    }
}
impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, step) in self.0.iter().enumerate() {
            if let Some(ty) = step.ty {
                write!(f, "%{i}: {ty:?} = ")?
            }
            let args = match &step.inst {
                Inst::Const(v) => {
                    write!(f, "const {v:?}")?;
                    &[][..]
                }
                Inst::Apply(op, args) => {
                    write!(f, "{op:?}")?;
                    args
                }
                Inst::Print(args) => {
                    write!(f, "print")?;
                    args
                }
            };
            for reg in args {
                write!(f, " %{reg}")?
            }
            writeln!(f, "  ; bytes {}..{}", step.span.0, step.span.1)?;
        }
        Ok(())
    }
}
