//! A value register is the step index of its definition. In block form
//! every live-in must be a parameter, including on loop back edges.
//! Nominal checks happen before lowering. Integer correction stays explicit in the IR.
use crate::{
    BigInt, Binary64, Span,
    sampling::{Choices, Population},
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    fmt,
    io::{self, Write},
    sync::Arc,
};

thread_local! {
    // Bound retained descriptors and their keys independently of input size.
    static PATTERNS: RefCell<VecDeque<(Arc<str>, Arc<crate::lex::matcher::CompiledPattern>)>> = const { RefCell::new(VecDeque::new()) };
    static CHAR_SETS: RefCell<VecDeque<(Arc<str>, Arc<CharSet>)>> = const { RefCell::new(VecDeque::new()) };
    static PREDICATE_CACHE: RefCell<Option<PredicateCache>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct PredicateCache {
    limit: usize,
    patterns: HashMap<Arc<str>, Arc<crate::lex::matcher::CompiledPattern>>,
    chars: HashMap<Arc<str>, Arc<CharSet>>,
}

/// Bound cached immutable descriptors by the number of instructions in the
/// current program. Descriptors are still compiled lazily, preserving errors
/// and work limits for predicates that are never reached.
pub struct PredicateScope(
    Option<PredicateCache>,
    std::marker::PhantomData<std::rc::Rc<()>>,
);

pub fn predicate_scope(instructions: usize) -> PredicateScope {
    let next = PredicateCache {
        limit: instructions,
        ..PredicateCache::default()
    };
    PredicateScope(
        PREDICATE_CACHE.with_borrow_mut(|cache| cache.replace(next)),
        std::marker::PhantomData,
    )
}

impl Drop for PredicateScope {
    fn drop(&mut self) {
        // The native runtime can also be torn down by thread-local cleanup.
        let _ = PREDICATE_CACHE.try_with(|cache| *cache.borrow_mut() = self.0.take());
    }
}

struct CharSet {
    inverse: bool,
    ranges: Vec<(u32, u32)>,
}

fn char_set(source: &str) -> Result<Arc<CharSet>, &'static str> {
    if let Some(found) = PREDICATE_CACHE.with_borrow(|cache| {
        cache
            .as_ref()
            .and_then(|cache| cache.chars.get(source).cloned())
    }) {
        return Ok(found);
    }
    if let Some(found) = CHAR_SETS.with_borrow(|cache| {
        cache
            .iter()
            .find(|(key, _)| key.as_ref() == source)
            .map(|(_, value)| Arc::clone(value))
    }) {
        return Ok(found);
    }
    let mut pieces = source.split(';');
    let inverse = match pieces.next() {
        Some("0") => false,
        Some("1") => true,
        _ => return Err("InvalidOperation"),
    };
    let mut ranges = Vec::new();
    for part in pieces {
        let (lo, hi) = part.split_once(',').ok_or("InvalidOperation")?;
        let lo: u32 = lo.parse().map_err(|_| "InvalidOperation")?;
        let hi: u32 = hi.parse().map_err(|_| "InvalidOperation")?;
        if lo > hi || hi > 0x10f7ff || ranges.last().is_some_and(|(_, prev)| *prev >= lo) {
            return Err("InvalidOperation");
        }
        ranges.push((lo, hi));
    }
    let set = Arc::new(CharSet { inverse, ranges });
    let scoped = PREDICATE_CACHE.with_borrow_mut(|cache| {
        if let Some(cache) = cache {
            if cache.chars.len() < cache.limit {
                cache.chars.insert(Arc::from(source), Arc::clone(&set));
            }
            true
        } else {
            false
        }
    });
    if scoped {
        return Ok(set);
    }
    if source.len() <= 4096 {
        CHAR_SETS.with_borrow_mut(|cache| {
            if cache.len() == 8 {
                cache.pop_front();
            }
            cache.push_back((Arc::from(source), Arc::clone(&set)));
        });
    }
    Ok(set)
}

fn compiled_pattern(
    source: &str,
) -> Result<Arc<crate::lex::matcher::CompiledPattern>, &'static str> {
    if source.len() >= 1_048_576 {
        return Err("ResourceLimit");
    }
    if let Some(found) = PREDICATE_CACHE.with_borrow(|cache| {
        cache
            .as_ref()
            .and_then(|cache| cache.patterns.get(source).cloned())
    }) {
        return Ok(found);
    }
    if let Some(found) = PATTERNS.with_borrow(|cache| {
        cache
            .iter()
            .find(|(key, _)| key.as_ref() == source)
            .map(|(_, value)| Arc::clone(value))
    }) {
        return Ok(found);
    }
    let parsed = crate::lex::pattern::parse(source).ok_or("InvalidOperation")?;
    let compiled = Arc::new(parsed.compile_for_runtime().map_err(|_| "ResourceLimit")?);
    let scoped = PREDICATE_CACHE.with_borrow_mut(|cache| {
        if let Some(cache) = cache {
            if cache.patterns.len() < cache.limit {
                cache
                    .patterns
                    .insert(Arc::from(source), Arc::clone(&compiled));
            }
            true
        } else {
            false
        }
    });
    if scoped {
        return Ok(compiled);
    }
    if source.len() <= 4096 {
        PATTERNS.with_borrow_mut(|cache| {
            if cache.len() == 8 {
                cache.pop_front();
            }
            cache.push_back((Arc::from(source), Arc::clone(&compiled)));
        });
    }
    Ok(compiled)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Type {
    Int,
    Rational,
    Float,
    Bool,
    Char,
    String,
    Array(ArrayType),
    Record(usize),
    Enum(usize),
}
// Keep register types copyable while retaining the element type of empty
// and nested arrays across function signatures and block transfers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Leaf {
    Int,
    Float,
    Rational,
    Bool,
    Char,
    String,
    Record(usize),
    Enum(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ArrayType {
    pub leaf: Leaf,
    pub depth: usize,
}

impl ArrayType {
    pub fn of(element: Type) -> Self {
        let leaf = match element {
            Type::Array(a) => {
                return Self {
                    depth: a.depth + 1,
                    ..a
                };
            }
            Type::Int => Leaf::Int,
            Type::Rational => Leaf::Rational,
            Type::Float => Leaf::Float,
            Type::Bool => Leaf::Bool,
            Type::Char => Leaf::Char,
            Type::String => Leaf::String,
            Type::Record(id) => Leaf::Record(id),
            Type::Enum(id) => Leaf::Enum(id),
        };
        Self { depth: 1, leaf }
    }

    pub fn element(self) -> Type {
        if self.depth > 1 {
            return Type::Array(Self {
                depth: self.depth - 1,
                ..self
            });
        }
        match self.leaf {
            Leaf::Int => Type::Int,
            Leaf::Rational => Type::Rational,
            Leaf::Float => Type::Float,
            Leaf::Bool => Type::Bool,
            Leaf::Char => Type::Char,
            Leaf::String => Type::String,
            Leaf::Record(id) => Type::Record(id),
            Leaf::Enum(id) => Type::Enum(id),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Value {
    Int(BigInt),
    Rational(crate::Rational),
    Float(Binary64),
    Bool(bool),
    Char(char),
    String(Arc<str>),
    Array(ArrayType, Arc<[Value]>),
    Record(usize, Arc<[Value]>),
    Enum(usize, Arc<str>),
}
impl Value {
    pub(crate) fn is_zero(&self) -> bool {
        match self {
            Self::Int(n) => n == &BigInt::ZERO,
            Self::Rational(n) => n.numer() == &BigInt::ZERO,
            _ => false,
        }
    }

    pub fn ty(&self) -> Type {
        match self {
            Self::Int(_) => Type::Int,
            Self::Rational(_) => Type::Rational,
            Self::Float(_) => Type::Float,
            Self::Bool(_) => Type::Bool,
            Self::Char(_) => Type::Char,
            Self::String(_) => Type::String,
            Self::Array(ty, _) => Type::Array(*ty),
            Self::Record(id, _) => Type::Record(*id),
            Self::Enum(id, _) => Type::Enum(*id),
        }
    }
}
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(n) => n.fmt(f),
            Self::Rational(n) => n.fmt(f),
            Self::Float(n) => n.fmt(f),
            Self::Bool(b) => b.fmt(f),
            Self::Char(c) => c.fmt(f),
            Self::String(s) => s.fmt(f),
            Self::Record(_, fields) | Self::Array(_, fields) => {
                let (open, close) = if matches!(self, Self::Array(..)) {
                    ("[", "]")
                } else {
                    ("{", "}")
                };
                f.write_str(open)?;
                for (index, field) in fields.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    field.fmt(f)?;
                }
                f.write_str(close)
            }
            Self::Enum(_, variant) => f.write_str(variant),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    ToRational,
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
    Clamp,
    Bounce,
    Choose,
    Index,
    ArraySet,
    ArrayLen,
    ArrayUnique,
    ArraySortedAsc,
    ArraySortedDesc,
    ScalarRank,
    ByteCount,
    StartsWith,
    EndsWith,
    CharsIn,
    PatternMatches,
    Both,
    ScalarCount,
    Between,
    // Union of two pure interval comparisons on one saved candidate.
    Either,
}
// Rust's signed remainder follows the dividend. Periodic corrections
// need a nonnegative offset from the lower endpoint, even below it.
fn offset(n: &BigInt, lo: &BigInt, period: &BigInt) -> BigInt {
    let r = (n - lo) % period;
    if r < BigInt::ZERO { r + period } else { r }
}

// Remove the surrogate gap so U+D7FF and U+E000 have adjacent ranks.
pub(crate) fn scalar_rank(c: char) -> BigInt {
    let n = u32::from(c);
    BigInt::from(if n >= 0xe000 { n - 0x800 } else { n })
}

pub(crate) fn rank_char(rank: &BigInt) -> char {
    let n = u32::try_from(rank).expect("scalar rank");
    char::from_u32(if n >= 0xd800 { n + 0x800 } else { n }).expect("scalar endpoint")
}

impl Op {
    pub fn result(self, args: &[Type]) -> Option<Type> {
        use Op::*;
        use Type::*;
        match (self, args) {
            (Index, [Array(ty), Int]) => Some(ty.element()),
            (ArraySet, [Array(ty), Int, value]) if ty.element() == *value => Some(Array(*ty)),
            (ArrayLen, [Array(_)]) => Some(Int),
            (ArrayUnique | ArraySortedAsc | ArraySortedDesc, [Array(_)]) => Some(Bool),
            (ToRational, [Int])
            | (Neg, [Rational])
            | (Add | Sub | Mul | Div, [Rational, Rational]) => Some(Rational),
            (Neg, [Float]) | (Add | Sub | Mul | Div, [Float, Float]) => Some(Float),
            (Neg, [Int])
            | (Add | Sub | Mul | Div | Rem, [Int, Int])
            | (Wrap | Clamp | Bounce, [Int, Int, Int]) => Some(Int),
            (Choose, [Bool, a, b]) if a == b => Some(*a),
            (ScalarCount | ByteCount, [String]) | (ScalarRank, [Char]) => Some(Int),
            (StartsWith | EndsWith | CharsIn | PatternMatches, [String, String]) => Some(Bool),
            (Not, [Bool]) | (Between, [Int, Int, Int]) | (Both | Either, [Bool, Bool]) => {
                Some(Bool)
            }
            (Eq | Ne, [a, b]) if a == b => Some(Bool),
            (Lt | Le | Gt | Ge, [a, b])
                if a == b
                    && !matches!(
                        a,
                        Type::Record(_)
                            | Type::Array(ArrayType {
                                leaf: Leaf::Record(_) | Leaf::Enum(_),
                                ..
                            })
                    ) =>
            {
                Some(Bool)
            }
            _ => None,
        }
    }
    pub fn eval(self, args: &[&Value]) -> Result<Value, &'static str> {
        use Op::*;
        use Value::*;
        match (self, args) {
            (Index, [Array(_, items), Int(i)]) => usize::try_from(i)
                .ok()
                .and_then(|i| items.get(i))
                .cloned()
                .ok_or("IndexOutOfBounds"),
            (ArraySet, [Array(ty, items), Int(i), value]) => {
                let index = usize::try_from(i).map_err(|_| "IndexOutOfBounds")?;
                if index >= items.len() || value.ty() != ty.element() {
                    return Err("IndexOutOfBounds");
                }
                let mut updated = items.to_vec();
                updated[index] = (*value).clone();
                Ok(Array(*ty, updated.into()))
            }
            (ArrayLen, [Array(_, items)]) => Ok(Int(items.len().into())),
            (ArrayUnique, [Array(ty, items)]) => {
                // Values with no floating-point or record leaves have the
                // same equality as their derived ordering, including nested
                // arrays and nominal enum identities.
                if !matches!(ty.leaf, Leaf::Float | Leaf::Record(_)) {
                    let mut seen = BTreeSet::new();
                    return Ok(Bool(items.iter().all(|value| seen.insert(value))));
                }
                // IEEE NaNs are unequal to every value, even themselves;
                // signed zeros compare equal. Do not use Binary64's
                // representation-identity ordering for source comparisons.
                if ty.leaf == Leaf::Float && ty.depth == 1 {
                    let mut seen = HashSet::new();
                    for value in items.iter() {
                        let Float(value) = value else {
                            return Err("InvalidOperation");
                        };
                        let value = value.get();
                        if !value.is_nan()
                            && !seen.insert(if value == 0.0 { 0 } else { value.to_bits() })
                        {
                            return Ok(Bool(false));
                        }
                    }
                    return Ok(Bool(true));
                }
                for (i, value) in items.iter().enumerate() {
                    for other in &items[..i] {
                        if Op::Eq.eval(&[value, other])? == Bool(true) {
                            return Ok(Bool(false));
                        }
                    }
                }
                Ok(Bool(true))
            }
            (ArraySortedAsc | ArraySortedDesc, [Array(_, items)]) => {
                let comparison = if self == ArraySortedAsc {
                    Op::Le
                } else {
                    Op::Ge
                };
                for pair in items.windows(2) {
                    if comparison.eval(&[&pair[0], &pair[1]])? != Bool(true) {
                        return Ok(Bool(false));
                    }
                }
                Ok(Bool(true))
            }
            (ToRational, [Int(a)]) => Ok(Rational(crate::Rational::from_integer(a.clone()))),
            (Neg, [Rational(a)]) => Ok(Rational(-a)),
            (Add, [Rational(a), Rational(b)]) => Ok(Rational(a + b)),
            (Sub, [Rational(a), Rational(b)]) => Ok(Rational(a - b)),
            (Mul, [Rational(a), Rational(b)]) => Ok(Rational(a * b)),
            (Div, [Rational(_), Rational(b)]) if b.numer() == &BigInt::ZERO => Err("ZeroDivisor"),
            (Div, [Rational(a), Rational(b)]) => Ok(Rational(a / b)),
            (Neg, [Int(a)]) => Ok(Int(-a)),
            (Neg, [Float(a)]) => Ok(Float(Binary64::new(-a.get()))),
            (op, [Float(a), Float(b)]) => {
                let (a, b) = (a.get(), b.get());
                match op {
                    Add => Ok(Float(Binary64::new(a + b))),
                    Sub => Ok(Float(Binary64::new(a - b))),
                    Mul => Ok(Float(Binary64::new(a * b))),
                    Div => Ok(Float(Binary64::new(a / b))),
                    Eq => Ok(Bool(a == b)),
                    Ne => Ok(Bool(a != b)),
                    Lt => Ok(Bool(a < b)),
                    Le => Ok(Bool(a <= b)),
                    Gt => Ok(Bool(a > b)),
                    Ge => Ok(Bool(a >= b)),
                    _ => Err("InvalidOperation"),
                }
            }
            (Not, [Bool(a)]) => Ok(Bool(!a)),
            (ScalarRank, [Char(c)]) => Ok(Int(scalar_rank(*c))),
            (ByteCount, [String(s)]) => Ok(Int(s.len().into())),
            (StartsWith, [String(s), String(p)]) => Ok(Bool(s.starts_with(p.as_ref()))),
            (EndsWith, [String(s), String(p)]) => Ok(Bool(s.ends_with(p.as_ref()))),
            (PatternMatches, [String(s), String(pattern)]) => {
                let pattern = compiled_pattern(pattern)?;
                pattern.is_match(s).map(Bool).map_err(|_| "ResourceLimit")
            }
            (CharsIn, [String(s), String(encoded)]) => {
                let set = char_set(encoded)?;
                Ok(Bool(s.chars().all(|ch| {
                    let n = u32::from(ch);
                    let rank = if n >= 0xe000 { n - 0x800 } else { n };
                    let i = set.ranges.partition_point(|(lo, _)| *lo <= rank);
                    set.inverse ^ (i > 0 && rank <= set.ranges[i - 1].1)
                })))
            }
            (Both, [Bool(a), Bool(b)]) => Ok(Bool(*a && *b)),
            (ScalarCount, [String(s)]) => Ok(Int(s.chars().count().into())),
            (Between, [Int(x), Int(lo), Int(hi)]) => Ok(Bool(lo <= x && x <= hi)),
            (Either, [Bool(a), Bool(b)]) => Ok(Bool(*a || *b)),
            (Add, [Int(a), Int(b)]) => Ok(Int(a + b)),
            (Sub, [Int(a), Int(b)]) => Ok(Int(a - b)),
            (Mul, [Int(a), Int(b)]) => Ok(Int(a * b)),
            (Div | Rem, [Int(_), Int(b)]) if b == &BigInt::ZERO => Err("ZeroDivisor"),
            (Div, [Int(a), Int(b)]) => Ok(Int(a / b)),
            (Rem, [Int(a), Int(b)]) => Ok(Int(a % b)),
            (Wrap, [Int(n), Int(lo), Int(hi)]) if lo <= hi => {
                let width = hi - lo + 1u8;
                Ok(Int(lo + offset(n, lo, &width)))
            }
            (Clamp, [Int(n), Int(lo), Int(hi)]) if lo <= hi => Ok(Int(n.clamp(lo, hi).clone())),
            (Bounce, [Int(n), Int(lo), Int(hi)]) if lo <= hi => {
                if lo == hi {
                    return Ok(Int(lo.clone()));
                }
                // A round trip visits each endpoint once.
                let period = (hi - lo) * 2u8;
                let r = offset(n, lo, &period);
                let back = period - &r;
                Ok(Int(lo + r.min(back)))
            }
            (Choose, [Bool(condition), yes, no]) => Ok(if *condition {
                (*yes).clone()
            } else {
                (*no).clone()
            }),
            (op @ (Eq | Ne | Lt | Le | Gt | Ge), [Array(ty, a), Array(other, b)])
                if ty == other =>
            {
                for (x, y) in a.iter().zip(b.iter()) {
                    if Op::Eq.eval(&[x, y])? != Bool(true) {
                        return op.eval(&[x, y]);
                    }
                }
                Ok(Bool(match op {
                    Eq => a.len() == b.len(),
                    Ne => a.len() != b.len(),
                    Lt => a.len() < b.len(),
                    Le => a.len() <= b.len(),
                    Gt => a.len() > b.len(),
                    Ge => a.len() >= b.len(),
                    _ => unreachable!(),
                }))
            }
            (Eq | Ne, [Record(owner, a), Record(other, b)]) if owner == other => {
                let equal = a.len() == b.len()
                    && a.iter()
                        .zip(b.iter())
                        .all(|(x, y)| Op::Eq.eval(&[x, y]) == Ok(Bool(true)));
                Ok(Bool(if self == Eq { equal } else { !equal }))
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
pub struct Edge {
    /// Step index of the target Block, never the entry.
    pub target: usize,
    /// Passed simultaneously, in target parameter order.
    pub args: Vec<Reg>,
}

impl fmt::Display for Edge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "bb{}(", self.target)?;
        for (i, r) in self.args.iter().enumerate() {
            if i > 0 {
                write!(f, ", ")?;
            }
            write!(f, "%{r}")?;
        }
        write!(f, ")")
    }
}

#[derive(Debug)]
pub enum Inst {
    /// A function starts a new register and block namespace. Function IDs are
    /// the source-order ordinal of these markers, including the entry.
    Function {
        name: String,
        parameters: Vec<Type>,
        result: Option<Type>,
    },
    Block,
    Param,
    Call {
        function: usize,
        args: Vec<Reg>,
    },
    Return(Option<Reg>),
    /// A structurally reachable edge disproved by source flow analysis.
    Trap,
    Jump(Edge),
    Branch(Reg, Edge, Edge),
    Exit,
    Const(Value),
    /// A copied aggregate owns its field values. Layout is checked by the
    /// verifier at each creation, selection, call and control-flow edge.
    Array {
        ty: ArrayType,
        elements: Vec<Reg>,
    },
    Record {
        owner: usize,
        fields: Vec<Reg>,
        layout: Vec<Type>,
    },
    Field {
        record: Reg,
        index: usize,
        layout: Vec<Type>,
    },
    /// One fresh choice when control reaches this instruction.
    Draw(Population),
    Apply(Op, Vec<Reg>),
    Print(Vec<Reg>),
}
#[derive(Debug)]
pub struct Step {
    pub span: Span,
    pub ty: Option<Type>,
    pub inst: Inst,
}

/// Maximum simultaneous function invocations in either engine, including main.
pub const MAX_CALL_FRAMES: usize = 256;

/// Distinguish execution failures from writes to the output stream.
#[derive(Debug)]
pub struct RuntimeError(&'static str);
impl RuntimeError {
    pub fn exit_status(&self) -> u8 {
        if self.0 == "ResourceLimit" { 4 } else { 1 }
    }
}
impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for RuntimeError {}

#[derive(Debug, Default)]
pub struct Program(pub Vec<Step>);
impl Program {
    pub fn has_functions(&self) -> bool {
        matches!(
            self.0.first().map(|step| &step.inst),
            Some(Inst::Function { .. })
        )
    }

    /// Each draw refers to immutable data named after its first use.
    /// Resolve shared named domains by address before comparing full sets.
    /// Addresses never enter the dump and all sets live for this traversal.
    pub fn draw_globals(&self) -> BTreeMap<Reg, Reg> {
        let mut shared = BTreeMap::new();
        let mut canonical = BTreeMap::new();
        let mut globals = BTreeMap::new();
        for (id, step) in self.0.iter().enumerate() {
            if let Inst::Draw(population) = &step.inst {
                let key = match population {
                    Population::Int(set) => Some(Arc::as_ptr(set)),
                    Population::Bool => None,
                };
                let global = *shared.entry(key).or_insert_with(|| {
                    let value = match population {
                        Population::Int(set) => Some(set.structural_key()),
                        Population::Bool => None,
                    };
                    *canonical.entry(value).or_insert(id)
                });
                globals.insert(id, global);
            }
        }
        globals
    }

    pub fn has_blocks(&self) -> bool {
        self.has_functions() || matches!(self.0.first().map(|step| &step.inst), Some(Inst::Block))
    }

    // The shape pass establishes the boundaries used by both interpreters.
    // All blocks must be reachable. Cycles are allowed, without requiring
    // termination, but there must be a path to an explicit exit.
    fn verify_blocks(&self) -> Result<(), String> {
        let mut reached = vec![false; self.0.len()];
        let mut work = vec![0];
        let mut exit = false;
        while let Some(start) = work.pop() {
            if !matches!(self.0.get(start).map(|s| &s.inst), Some(Inst::Block)) {
                return Err(format!("invalid block target bb{start}"));
            }
            if reached[start] {
                continue;
            }
            reached[start] = true;
            let mut params = start != 0;
            let mut id = start + 1;
            loop {
                let bad = || format!("missing terminator in bb{start}");
                let step = self.0.get(id).ok_or_else(bad)?;
                match &step.inst {
                    Inst::Block => return Err(bad()),
                    Inst::Param if !params => return Err(format!("misplaced parameter at %{id}")),
                    Inst::Param => {}
                    Inst::Jump(e) => {
                        work.push(e.target);
                        break;
                    }
                    Inst::Branch(_, a, b) => {
                        work.extend([a.target, b.target]);
                        break;
                    }
                    Inst::Exit => {
                        exit = true;
                        break;
                    }
                    _ => params = false,
                }
                id += 1;
            }
            if self
                .0
                .get(id + 1)
                .is_some_and(|s| !matches!(s.inst, Inst::Block))
            {
                return Err(format!("instruction after terminator at %{id}"));
            }
        }
        if !exit {
            return Err("no reachable exit".into());
        }
        for (id, step) in self.0.iter().enumerate() {
            if matches!(step.inst, Inst::Block) && !reached[id] {
                return Err(format!("unreachable block bb{id}"));
            }
        }
        Ok(())
    }

    /// Verify the IR contract without evaluating it. Registers are step
    /// indices, not runtime handles. Spans can overlap or repeat (e.g. wrap).
    pub fn verify(&self) -> Result<(), String> {
        if self.has_functions() {
            return self.verify_functions();
        }
        let blocks = self.has_blocks();
        if blocks {
            self.verify_blocks()?;
        }
        let mut block_start = 0;
        let mut layouts: HashMap<usize, Vec<Type>> = HashMap::new();
        for (id, step) in self.0.iter().enumerate() {
            if matches!(step.inst, Inst::Block) {
                block_start = id;
            }
            let fail = || format!("invalid instruction at %{id}");
            let Span(start, end) = step.span;
            if start >= end || end > isize::MAX as usize {
                return Err(format!("invalid source span at %{id}: {start}..{end}"));
            }
            let input = |&reg: &Reg| {
                // The only way to refer to a predecessor value is to
                // transfer it into a block parameter on every incoming edge.
                if reg < block_start {
                    return Err(format!("non-local operand %{reg} at %{id}"));
                }
                self.0[..id]
                    .get(reg)
                    .and_then(|s| s.ty)
                    .ok_or_else(|| format!("invalid operand %{reg} at %{id}"))
            };
            let transfer = |e: &Edge| -> Result<(), String> {
                if e.target == 0 {
                    return Err(format!("edge to entry at %{id}"));
                }
                // verify_blocks has already checked every reachable target.
                let mut params = self.0[e.target + 1..]
                    .iter()
                    .take_while(|s| matches!(s.inst, Inst::Param));
                for reg in &e.args {
                    if params.next().and_then(|s| s.ty) != Some(input(reg)?) {
                        return Err(fail());
                    }
                }
                if params.next().is_some() {
                    return Err(fail());
                }
                Ok(())
            };
            let ty = match &step.inst {
                Inst::Block | Inst::Exit if blocks => None,
                Inst::Param if blocks => Some(step.ty.ok_or_else(fail)?),
                Inst::Jump(e) if blocks => {
                    transfer(e)?;
                    None
                }
                Inst::Branch(cond, a, b) if blocks => {
                    if input(cond)? != Type::Bool {
                        return Err(fail());
                    }
                    transfer(a)?;
                    transfer(b)?;
                    None
                }
                Inst::Const(Value::Array(..)) => return Err(fail()),
                Inst::Const(v) => {
                    if let Value::Record(owner, fields) = v {
                        let fields = fields.iter().map(Value::ty).collect::<Vec<_>>();
                        if layouts
                            .insert(*owner, fields.clone())
                            .is_some_and(|old| old != fields)
                        {
                            return Err(fail());
                        }
                    }
                    Some(v.ty())
                }
                Inst::Array { ty, elements } => {
                    if ty.depth == 0 || elements.iter().any(|r| input(r) != Ok(ty.element())) {
                        return Err(fail());
                    }
                    Some(Type::Array(*ty))
                }
                Inst::Record {
                    owner,
                    fields,
                    layout,
                } => {
                    if fields.len() != layout.len()
                        || fields.iter().zip(layout).any(|(r, t)| input(r) != Ok(*t))
                    {
                        return Err(fail());
                    }
                    if layouts
                        .insert(*owner, layout.clone())
                        .is_some_and(|old| old != *layout)
                    {
                        return Err(fail());
                    }
                    Some(Type::Record(*owner))
                }
                Inst::Field {
                    record,
                    index,
                    layout,
                } => {
                    let Type::Record(owner) = input(record)? else {
                        return Err(fail());
                    };
                    if layouts
                        .insert(owner, layout.clone())
                        .is_some_and(|old| old != *layout)
                    {
                        return Err(fail());
                    }
                    Some(*layout.get(*index).ok_or_else(fail)?)
                }
                Inst::Draw(population) if population.valid() => Some(population.ty()),
                Inst::Apply(op, args) => {
                    // No scalar operation takes more than three operands.
                    let mut types = [Type::Int; 3];
                    let signature = types.get_mut(..args.len()).ok_or_else(fail)?;
                    for (slot, reg) in signature.iter_mut().zip(args) {
                        *slot = input(reg)?;
                    }
                    let result = op.result(signature).ok_or_else(fail)?;
                    if matches!(op, Op::Wrap | Op::Clamp | Op::Bounce) {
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
                _ => return Err(fail()),
            };
            if ty != step.ty {
                return Err(fail());
            }
        }
        Ok(())
    }

    fn verify_functions(&self) -> Result<(), String> {
        let starts = self
            .0
            .iter()
            .enumerate()
            .filter_map(|(i, step)| matches!(step.inst, Inst::Function { .. }).then_some(i))
            .collect::<Vec<_>>();
        let mut names = HashSet::new();
        let mut layouts: HashMap<usize, Vec<Type>> = HashMap::new();
        let mut main = 0;
        for &start in &starts {
            let step = &self.0[start];
            let Span(a, b) = step.span;
            if a >= b || b > isize::MAX as usize || step.ty.is_some() {
                return Err(format!("invalid function marker at %{start}"));
            }
            let Inst::Function {
                name,
                parameters,
                result,
            } = &self.0[start].inst
            else {
                unreachable!()
            };
            if name.is_empty() || !names.insert(name.as_str()) {
                return Err(format!("duplicate function {name}"));
            }
            if name == "main" {
                main += 1;
                if !parameters.is_empty() || result.is_some() {
                    return Err("invalid main signature".into());
                }
            }
        }
        if main != 1 {
            return Err("expected exactly one main function".into());
        }
        for (index, &start) in starts.iter().enumerate() {
            let end = starts.get(index + 1).copied().unwrap_or(self.0.len());
            let Inst::Function {
                parameters, result, ..
            } = &self.0[start].inst
            else {
                unreachable!()
            };
            let entry = start + 1;
            let mut reached = HashSet::new();
            let mut work = vec![entry];
            let mut returned = false;
            while let Some(block) = work.pop() {
                if block <= start || block >= end || !matches!(self.0[block].inst, Inst::Block) {
                    return Err(format!("invalid function block target bb{block}"));
                }
                if !reached.insert(block) {
                    continue;
                }
                let mut id = block + 1;
                let mut params = true;
                loop {
                    let step = self
                        .0
                        .get(id)
                        .filter(|_| id < end)
                        .ok_or_else(|| format!("missing terminator in bb{block}"))?;
                    match &step.inst {
                        Inst::Block | Inst::Function { .. } => {
                            return Err(format!("missing terminator in bb{block}"));
                        }
                        Inst::Param if !params => {
                            return Err(format!("misplaced parameter at %{id}"));
                        }
                        Inst::Param => {}
                        Inst::Jump(edge) => {
                            work.push(edge.target);
                            break;
                        }
                        Inst::Branch(_, yes, no) => {
                            work.extend([yes.target, no.target]);
                            break;
                        }
                        Inst::Return(_) | Inst::Exit => {
                            returned = true;
                            break;
                        }
                        Inst::Trap => break,
                        _ => params = false,
                    }
                    id += 1;
                }
                if id + 1 < end && !matches!(self.0[id + 1].inst, Inst::Block) {
                    return Err(format!("instruction after terminator at %{id}"));
                }
            }
            if !returned {
                return Err(format!("no reachable return in function {index}"));
            }
            for (id, step) in self.0[entry..end].iter().enumerate() {
                if matches!(step.inst, Inst::Block) && !reached.contains(&(entry + id)) {
                    return Err(format!("unreachable block bb{}", entry + id));
                }
            }
            let mut block_start = entry;
            let mut entry_param = 0;
            for id in entry..end {
                let step = &self.0[id];
                if matches!(step.inst, Inst::Block) {
                    block_start = id;
                }
                let fail = || format!("invalid instruction at %{id}");
                let input = |&reg: &Reg| -> Result<Type, String> {
                    if reg < block_start || reg >= id {
                        return Err(format!("non-local operand %{reg} at %{id}"));
                    }
                    self.0[reg]
                        .ty
                        .ok_or_else(|| format!("invalid operand %{reg} at %{id}"))
                };
                let transfer = |edge: &Edge| -> Result<(), String> {
                    if edge.target <= entry
                        || edge.target >= end
                        || !matches!(self.0[edge.target].inst, Inst::Block)
                    {
                        return Err(format!("invalid function edge at %{id}"));
                    }
                    let mut target = self.0[edge.target + 1..end]
                        .iter()
                        .take_while(|s| matches!(s.inst, Inst::Param));
                    for reg in &edge.args {
                        if target.next().and_then(|s| s.ty) != Some(input(reg)?) {
                            return Err(fail());
                        }
                    }
                    if target.next().is_some() {
                        return Err(fail());
                    }
                    Ok(())
                };
                let Span(a, b) = step.span;
                if a >= b || b > isize::MAX as usize {
                    return Err(format!("invalid source span at %{id}: {a}..{b}"));
                }
                let ty = match &step.inst {
                    Inst::Block | Inst::Trap => None,
                    Inst::Exit if result.is_none() => None,
                    Inst::Param => {
                        if block_start == entry {
                            if parameters.get(entry_param) != step.ty.as_ref() {
                                return Err(fail());
                            }
                            entry_param += 1;
                        }
                        Some(step.ty.ok_or_else(fail)?)
                    }
                    Inst::Jump(edge) => {
                        transfer(edge)?;
                        None
                    }
                    Inst::Branch(cond, yes, no) => {
                        if input(cond)? != Type::Bool {
                            return Err(fail());
                        }
                        transfer(yes)?;
                        transfer(no)?;
                        None
                    }
                    Inst::Return(value) => {
                        if value.map(|reg| input(&reg)).transpose()? != *result {
                            return Err(fail());
                        }
                        None
                    }
                    Inst::Call { function, args } => {
                        let Some(&callee) = starts.get(*function) else {
                            return Err(fail());
                        };
                        let Inst::Function {
                            parameters: expected,
                            result,
                            ..
                        } = &self.0[callee].inst
                        else {
                            unreachable!()
                        };
                        if args.len() != expected.len() {
                            return Err(fail());
                        }
                        for (arg, ty) in args.iter().zip(expected) {
                            if input(arg)? != *ty {
                                return Err(fail());
                            }
                        }
                        *result
                    }
                    Inst::Const(Value::Array(..)) => return Err(fail()),
                    Inst::Const(value) => {
                        if let Value::Record(owner, fields) = value {
                            let fields = fields.iter().map(Value::ty).collect::<Vec<_>>();
                            if layouts
                                .insert(*owner, fields.clone())
                                .is_some_and(|old| old != fields)
                            {
                                return Err(fail());
                            }
                        }
                        Some(value.ty())
                    }
                    Inst::Array { ty, elements } => {
                        if ty.depth == 0 || elements.iter().any(|r| input(r) != Ok(ty.element())) {
                            return Err(fail());
                        }
                        Some(Type::Array(*ty))
                    }
                    Inst::Record {
                        owner,
                        fields,
                        layout,
                    } => {
                        if fields.len() != layout.len()
                            || fields.iter().zip(layout).any(|(r, t)| input(r) != Ok(*t))
                        {
                            return Err(fail());
                        }
                        if layouts
                            .insert(*owner, layout.clone())
                            .is_some_and(|old| old != *layout)
                        {
                            return Err(fail());
                        }
                        Some(Type::Record(*owner))
                    }
                    Inst::Field {
                        record,
                        index,
                        layout,
                    } => {
                        let Type::Record(owner) = input(record)? else {
                            return Err(fail());
                        };
                        if layouts
                            .insert(owner, layout.clone())
                            .is_some_and(|old| old != *layout)
                        {
                            return Err(fail());
                        }
                        Some(*layout.get(*index).ok_or_else(fail)?)
                    }
                    Inst::Draw(population) if population.valid() => Some(population.ty()),
                    Inst::Apply(op, args) => {
                        let mut types = [Type::Int; 3];
                        let sig = types.get_mut(..args.len()).ok_or_else(fail)?;
                        for (slot, reg) in sig.iter_mut().zip(args) {
                            *slot = input(reg)?;
                        }
                        let result = op.result(sig).ok_or_else(fail)?;
                        if matches!(op, Op::Wrap | Op::Clamp | Op::Bounce) {
                            match (&self.0[args[1]].inst, &self.0[args[2]].inst) {
                                (Inst::Const(Value::Int(a)), Inst::Const(Value::Int(b)))
                                    if a <= b => {}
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
                    _ => return Err(fail()),
                };
                if ty != step.ty {
                    return Err(fail());
                }
            }
            if entry_param != parameters.len() {
                return Err("missing function parameters".into());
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

    pub fn interpret(&self, out: impl Write) -> io::Result<()> {
        self.interpret_with(out, &mut Choices::from_env())
    }

    /// Use the supplied stream in execution order. Verification is independent
    /// of the stream and completes before the first observable effect.
    pub fn interpret_with(&self, out: impl Write, choices: &mut Choices) -> io::Result<()> {
        if !choices.has_program() {
            choices
                .bind_program(crate::sampling::trace_fingerprint(
                    self.to_string().as_bytes(),
                ))
                .map_err(|code| io::Error::other(RuntimeError(code)))?;
        }
        self.execute(out, choices, None)?;
        choices
            .finish()
            .map_err(|code| io::Error::other(RuntimeError(code)))
    }

    pub(crate) fn execute(
        &self,
        mut out: impl Write,
        choices: &mut Choices,
        capture: Option<Span>,
    ) -> io::Result<Vec<Value>> {
        self.verify()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let _predicate_scope = predicate_scope(self.0.len());
        if self.has_functions() {
            return self.execute_functions(out, choices, capture);
        }
        let mut regs: Vec<Option<Value>> = Vec::new();
        let mut pc = 0;
        let mut start = 0;
        let mut incoming = Vec::new();
        while let Some(step) = self.0.get(pc) {
            let get = |i: &usize| regs[*i - start].as_ref().unwrap();
            let result = match &step.inst {
                Inst::Block => None,
                Inst::Param => incoming.pop(),
                Inst::Exit => break,
                Inst::Jump(_) | Inst::Branch(..) => {
                    let edge = match &step.inst {
                        Inst::Jump(e) => e,
                        Inst::Branch(cond, yes, no) => {
                            if matches!(get(cond), Value::Bool(true)) {
                                yes
                            } else {
                                no
                            }
                        }
                        _ => unreachable!(),
                    };
                    // Stage all arguments before dropping any old value.
                    // Reverse once so parameters can pop in order, reusing
                    // the same buffer on every trip around a loop.
                    debug_assert!(incoming.is_empty());
                    incoming.extend(edge.args.iter().rev().map(get).cloned());
                    regs.clear();
                    start = edge.target;
                    pc = start;
                    continue;
                }
                Inst::Const(v) => Some(v.clone()),
                Inst::Array { ty, elements } => Some(Value::Array(
                    *ty,
                    elements.iter().map(get).cloned().collect::<Vec<_>>().into(),
                )),
                Inst::Record { owner, fields, .. } => Some(Value::Record(
                    *owner,
                    fields.iter().map(get).cloned().collect::<Vec<_>>().into(),
                )),
                Inst::Field { record, index, .. } => {
                    let Value::Record(_, fields) = get(record) else {
                        unreachable!()
                    };
                    Some(fields[*index].clone())
                }
                Inst::Apply(..) | Inst::Draw(_) => {
                    let value = match &step.inst {
                        Inst::Apply(op, args) => op.eval(&args.iter().map(get).collect::<Vec<_>>()),
                        Inst::Draw(population) => choices.draw(population),
                        _ => unreachable!(),
                    };
                    match value {
                        Ok(value) => Some(value),
                        Err(code) => {
                            // Match the runtime's error order for buffered writers.
                            out.flush()?;
                            return Err(io::Error::other(RuntimeError(code)));
                        }
                    }
                }
                Inst::Print(args) if capture == Some(step.span) => {
                    out.flush()?;
                    return Ok(args.iter().map(get).cloned().collect());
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
                Inst::Function { .. } | Inst::Call { .. } | Inst::Return(_) | Inst::Trap => {
                    unreachable!()
                }
            };
            regs.push(result);
            pc += 1;
        }
        out.flush()?;
        if capture.is_some() {
            return Err(io::Error::other("missing session result"));
        }
        Ok(Vec::new())
    }

    fn execute_functions(
        &self,
        mut out: impl Write,
        choices: &mut Choices,
        capture: Option<Span>,
    ) -> io::Result<Vec<Value>> {
        struct Frame {
            pc: usize,
            start: usize,
            regs: Vec<Option<Value>>,
            incoming: Vec<Value>,
        }
        let starts = self
            .0
            .iter()
            .enumerate()
            .filter_map(|(id, step)| matches!(step.inst, Inst::Function { .. }).then_some(id))
            .collect::<Vec<_>>();
        let main = starts
            .iter()
            .copied()
            .find(|&id| matches!(&self.0[id].inst, Inst::Function { name, .. } if name == "main"))
            .unwrap();
        let mut frame = Frame {
            pc: main + 1,
            start: main + 1,
            regs: Vec::new(),
            incoming: Vec::new(),
        };
        let mut callers: Vec<Frame> = Vec::new();
        loop {
            let step = &self.0[frame.pc];
            let get = |i: &usize| frame.regs[*i - frame.start].as_ref().unwrap();
            let result = match &step.inst {
                Inst::Block => None,
                Inst::Param => frame.incoming.pop(),
                Inst::Return(value) => {
                    // No register in the returning frame will be read again.
                    let result = value.map(|reg| frame.regs[reg - frame.start].take().unwrap());
                    let Some(mut caller) = callers.pop() else {
                        out.flush()?;
                        return Ok(Vec::new());
                    };
                    caller.regs.push(result);
                    caller.pc += 1;
                    frame = caller;
                    continue;
                }
                Inst::Exit => {
                    let Some(mut caller) = callers.pop() else {
                        out.flush()?;
                        return Ok(Vec::new());
                    };
                    caller.regs.push(None);
                    caller.pc += 1;
                    frame = caller;
                    continue;
                }
                Inst::Trap => {
                    out.flush()?;
                    return Err(io::Error::other(RuntimeError("InternalError")));
                }
                Inst::Call { function, args } => {
                    // The active frame is held separately from its callers.
                    if callers.len() + 1 >= MAX_CALL_FRAMES {
                        out.flush()?;
                        return Err(io::Error::other(RuntimeError("RecursionLimit")));
                    }
                    let incoming = args.iter().rev().map(get).cloned().collect();
                    let start = starts[*function] + 1;
                    callers.push(frame);
                    frame = Frame {
                        pc: start,
                        start,
                        regs: Vec::new(),
                        incoming,
                    };
                    continue;
                }
                Inst::Jump(_) | Inst::Branch(..) => {
                    let edge = match &step.inst {
                        Inst::Jump(edge) => edge,
                        Inst::Branch(cond, yes, no) => {
                            if matches!(get(cond), Value::Bool(true)) {
                                yes
                            } else {
                                no
                            }
                        }
                        _ => unreachable!(),
                    };
                    let incoming = edge.args.iter().rev().map(get).cloned().collect();
                    frame.regs.clear();
                    frame.incoming = incoming;
                    frame.start = edge.target;
                    frame.pc = edge.target;
                    continue;
                }
                Inst::Const(value) => Some(value.clone()),
                Inst::Array { ty, elements } => Some(Value::Array(
                    *ty,
                    elements.iter().map(get).cloned().collect::<Vec<_>>().into(),
                )),
                Inst::Record { owner, fields, .. } => Some(Value::Record(
                    *owner,
                    fields.iter().map(get).cloned().collect::<Vec<_>>().into(),
                )),
                Inst::Field { record, index, .. } => {
                    let Value::Record(_, fields) = get(record) else {
                        unreachable!()
                    };
                    Some(fields[*index].clone())
                }
                Inst::Apply(op, args) => match op.eval(&args.iter().map(get).collect::<Vec<_>>()) {
                    Ok(value) => Some(value),
                    Err(code) => {
                        out.flush()?;
                        return Err(io::Error::other(RuntimeError(code)));
                    }
                },
                Inst::Draw(population) => match choices.draw(population) {
                    Ok(value) => Some(value),
                    Err(code) => {
                        out.flush()?;
                        return Err(io::Error::other(RuntimeError(code)));
                    }
                },
                Inst::Print(args) if callers.is_empty() && capture == Some(step.span) => {
                    out.flush()?;
                    return Ok(args.iter().map(get).cloned().collect());
                }
                Inst::Print(args) => {
                    for (i, value) in args.iter().map(get).enumerate() {
                        if i > 0 {
                            out.write_all(b" ")?;
                        }
                        write!(out, "{value}")?;
                    }
                    writeln!(out)?;
                    None
                }
                Inst::Function { .. } => unreachable!(),
            };
            frame.regs.push(result);
            frame.pc += 1;
        }
    }
}
impl fmt::Display for Program {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let globals = self.draw_globals();
        for (&site, &first) in &globals {
            if site == first {
                match &self.0[first].inst {
                    Inst::Draw(Population::Int(set)) => {
                        writeln!(f, "@population{first} = int[{set}]")?
                    }
                    Inst::Draw(Population::Bool) => writeln!(f, "@population{first} = bool")?,
                    _ => unreachable!(),
                }
            }
        }
        for (i, step) in self.0.iter().enumerate() {
            if let Some(ty) = step.ty {
                write!(f, "%{i}: {ty:?} = ")?
            }
            let args = match &step.inst {
                Inst::Function {
                    name,
                    parameters,
                    result,
                } => {
                    write!(f, "fn {name}({parameters:?}) -> {result:?}:")?;
                    &[][..]
                }
                Inst::Block => {
                    write!(f, "bb{i}:")?;
                    &[][..]
                }
                Inst::Param => {
                    write!(f, "param")?;
                    &[][..]
                }
                Inst::Exit => {
                    write!(f, "exit")?;
                    &[][..]
                }
                Inst::Trap => {
                    write!(f, "trap")?;
                    &[][..]
                }
                Inst::Call { function, args } => {
                    write!(f, "call fn{function}")?;
                    args
                }
                Inst::Return(value) => {
                    write!(f, "return")?;
                    if let Some(reg) = value {
                        write!(f, " %{reg}")?;
                    }
                    &[][..]
                }
                Inst::Jump(e) => {
                    write!(f, "jump {e}")?;
                    &[][..]
                }
                Inst::Branch(cond, a, b) => {
                    write!(f, "branch %{cond}, {a}, {b}")?;
                    &[][..]
                }
                Inst::Draw(_) => {
                    write!(f, "draw @population{}", globals[&i])?;
                    &[][..]
                }
                Inst::Const(v) => {
                    write!(f, "const {v:?}")?;
                    &[][..]
                }
                Inst::Record {
                    owner,
                    fields,
                    layout,
                } => {
                    write!(f, "record {owner} {layout:?}")?;
                    fields
                }
                Inst::Array { ty, elements } => {
                    write!(f, "array {:?}", ty.element())?;
                    elements
                }
                Inst::Field { record, index, .. } => {
                    write!(f, "field %{record} {index}")?;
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

#[cfg(test)]
mod predicate_cache_tests {
    use super::*;

    #[test]
    fn execution_scope_reuses_many_and_long_descriptors_and_restores_outer_scope() {
        let _scope = predicate_scope(16);
        let patterns: Vec<_> = (0..9).map(|n| format!("a{{500}}x{n}")).collect();
        let first: Vec<_> = patterns
            .iter()
            .map(|p| compiled_pattern(p).unwrap())
            .collect();
        let long = "a{1}".repeat(1025);
        assert!(long.len() > 4096);
        let long_compiled = compiled_pattern(&long).unwrap();
        for (p, original) in patterns.iter().zip(&first) {
            assert!(Arc::ptr_eq(original, &compiled_pattern(p).unwrap()));
        }
        assert!(Arc::ptr_eq(
            &long_compiled,
            &compiled_pattern(&long).unwrap()
        ));
        let chars: Vec<_> = (0..9).map(|n| format!("0;{n},{n}")).collect();
        let first_chars: Vec<_> = chars.iter().map(|c| char_set(c).unwrap()).collect();
        for (c, original) in chars.iter().zip(&first_chars) {
            assert!(Arc::ptr_eq(original, &char_set(c).unwrap()));
        }
        {
            let _inner = predicate_scope(1);
            assert!(!Arc::ptr_eq(
                &first[0],
                &compiled_pattern(&patterns[0]).unwrap()
            ));
        }
        assert!(Arc::ptr_eq(
            &first[0],
            &compiled_pattern(&patterns[0]).unwrap()
        ));
        assert_eq!(
            compiled_pattern("a{999999999999999999999}").err(),
            Some("ResourceLimit")
        );
    }

    #[test]
    fn scope_bounds_retained_entries() {
        let _scope = predicate_scope(2);
        for p in ["a{8}", "a{9}", "a{10}"] {
            compiled_pattern(p).unwrap();
        }
        PREDICATE_CACHE.with_borrow(|cache| assert_eq!(cache.as_ref().unwrap().patterns.len(), 2));
    }
}
