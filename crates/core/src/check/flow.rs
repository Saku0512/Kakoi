//! Reachable payloads for scalar inputs with non-singleton support.
//! The first pass owns names, declared types, nominal identity and closed
//! obligations. This pass keeps alternatives aligned across operands and
//! combines them only at an obligation, never at a control-flow join.
use super::*;
use std::{
    cell::Cell,
    collections::{BTreeMap, HashSet},
};
const MAX_PATHS: usize = 4096;
mod guards;
mod numbers;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Fact {
    Int(Rc<IntegerSet>),
    Exact(Value),
    Either,
}
type Values = Vec<Option<Fact>>;
impl Fact {
    fn exact(v: Value) -> Self {
        match v {
            Value::Int(n) => Self::Int(Rc::new(numbers::interval(n.clone(), n))),
            other => Self::Exact(other),
        }
    }

    fn truth(yes: bool, no: bool) -> Option<Self> {
        match (yes, no) {
            (true, true) => Some(Self::Either),
            (false, false) => None,
            _ => Some(Self::Exact(Value::Bool(yes))),
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Path<'a> {
    // Map Boolean expression results back to their incoming alternative.
    origin: usize,
    stopped: Cell<bool>,
    frames: Vec<BTreeMap<&'a str, Option<Fact>>>,
}
type Paths<'a> = Vec<Path<'a>>;
impl<'a> Path<'a> {
    fn get(&self, key: &str) -> Option<Fact> {
        self.frames
            .iter()
            .rev()
            .find_map(|frame| frame.get(key))
            .cloned()
            .flatten()
    }
    fn assign(&mut self, key: &str, value: Option<Fact>) {
        if let Some(slot) = self
            .frames
            .iter_mut()
            .rev()
            .find_map(|frame| frame.get_mut(key))
        {
            *slot = value;
        }
    }
    fn bind(&mut self, key: &'a str, value: Option<Fact>) {
        self.frames.last_mut().unwrap().insert(key, value);
    }
    fn cost(&self) -> usize {
        1 + self.frames.iter().map(|f| 1 + f.len()).sum::<usize>()
    }
}

struct Flow<'c, 'a> {
    c: &'c mut Checker<'a>,
    work: usize,
    ranks: Vec<u32>,
    invalid: HashSet<Span>,
    closed: HashSet<(Span, &'static str)>,
}

pub(super) fn analyze<'a>(c: &mut Checker<'a>, body: &[Stmt<'a>]) -> Result<()> {
    let mut flow = Flow {
        invalid: c
            .errors
            .iter()
            .filter(|e| e.phase == 5)
            .map(|e| e.span)
            .collect(),
        closed: c
            .errors
            .iter()
            .filter(|e| e.phase == 6)
            .map(|e| (e.span, e.code))
            .collect(),
        c,
        work: 1_048_576,
        ranks: vec![],
    };
    flow.block(body, vec![Path::default()], None)?;
    Ok(())
}

impl<'a> Flow<'_, 'a> {
    fn cost(&mut self, at: Span, n: usize) -> Result<()> {
        self.work = self.work.checked_sub(n).ok_or_else(|| {
            at.error("ResourceLimit", "flow analysis exceeded 1048576 work units")
        })?;
        Ok(())
    }
    fn report(&mut self, mut error: Diagnostic) {
        // A closed error already has its earlier phase and evidence.
        if self.closed.contains(&(error.span, error.code)) {
            return;
        }
        error.set_ranks(&self.ranks);
        self.c.errors.push(error);
    }

    fn block(
        &mut self,
        body: &[Stmt<'a>],
        mut paths: Paths<'a>,
        binder: Option<(&'a str, Fact)>,
    ) -> Result<Paths<'a>> {
        for p in &mut paths {
            p.frames.push(BTreeMap::new());
            if let Some((name, value)) = &binder {
                p.bind(name, Some(value.clone()));
            }
        }
        for stmt in body {
            if paths.is_empty() {
                break;
            }
            match stmt {
                Stmt::Bind(_, name, _, rhs) | Stmt::Set(name, _, rhs) => {
                    let mut values = self.expr(rhs, &paths)?;
                    if let Stmt::Set(_, Some((op, at)), _) = stmt {
                        let left = paths.iter().map(|p| p.get(name.0)).collect();
                        values = self.calculate(*at, *op, left, values, &paths)?;
                    }
                    if self.c.destinations.contains_key(&name.1) {
                        self.write(name.1, &mut values)?;
                    } else {
                        values.fill(None);
                    }
                    for (path, value) in paths.iter_mut().zip(values) {
                        if matches!(stmt, Stmt::Bind(..)) {
                            path.bind(name.0, value);
                        } else {
                            path.assign(name.0, value);
                        }
                    }
                }
                Stmt::Call(name, args) => {
                    self.cost(name.1, paths.len())?;
                    for arg in args {
                        let mut values = self.expr(arg, &paths)?;
                        self.write(arg.span, &mut values)?;
                    }
                }
                Stmt::Return(_, expr) => {
                    if let Some(expr) = expr {
                        self.expr(expr, &paths)?;
                    }
                    paths.clear();
                }
                Stmt::If(at, arms) => {
                    self.cost(*at, paths.len())?;
                    let mut exits = vec![];
                    for arm in arms {
                        if paths.is_empty() {
                            break;
                        }
                        let (yes, no) = if let Some(test) = &arm.condition {
                            self.split(test, paths)?
                        } else {
                            (paths, vec![])
                        };
                        if !yes.is_empty() {
                            exits.extend(self.block(&arm.body, yes, None)?);
                        }
                        paths = no;
                    }
                    paths.extend(exits);
                    // Equal states are interchangeable. Never merge partially
                    // equal frames or independent bindings at a join.
                    if paths.len() > 1 {
                        self.cost(*at, paths.iter().map(Path::cost).sum())?;
                        paths.sort_unstable();
                        paths.dedup();
                        if paths.len() > MAX_PATHS {
                            return Err(at.limit());
                        }
                    }
                }
                Stmt::For(at, name, ty, body) => {
                    if loops::output_only(body) {
                        continue;
                    }
                    let Some(set) = ty
                        .as_ref()
                        .and_then(|t| self.c.domain(t))
                        .filter(|d| d.ty == Type::Int)
                        .and_then(|d| d.bounds)
                        .filter(|s| !s.inverted())
                    else {
                        // No normal transfer can be inferred for an unsupported domain.
                        let writes = loops::outer_writes(body);
                        self.cost(*at, paths.len() * writes.len())?;
                        for path in &mut paths {
                            for &key in &writes {
                                if key != name.0 {
                                    path.assign(key, None);
                                }
                            }
                        }
                        continue;
                    };
                    let mut rank = 0;
                    'runs: for (lo, hi) in set.runs() {
                        let mut n = lo.clone();
                        while n <= hi && !paths.is_empty() {
                            if self.c.ranks == 0 {
                                return Err(at.limit());
                            }
                            self.c.ranks -= 1;
                            self.cost(*at, paths.len())?;
                            self.c.charge_fact(name.1, Some(&Value::Int(n.clone())))?;
                            self.ranks.push(rank);
                            let before = self.c.errors.len();
                            paths = self.block(
                                body,
                                paths,
                                Some((name.0, Fact::exact(Value::Int(n.clone())))),
                            )?;
                            self.ranks.pop();
                            if self.c.errors.len() != before {
                                paths.clear();
                                break 'runs;
                            }
                            rank += 1;
                            n += 1u8;
                        }
                        if paths.is_empty() {
                            break;
                        }
                    }
                }
            }
            paths.retain(|p| !p.stopped.get());
        }
        for p in &mut paths {
            p.frames.pop();
        }
        Ok(paths)
    }

    fn expr(&mut self, e: &Expr<'a>, paths: &[Path<'a>]) -> Result<Values> {
        self.cost(e.span, paths.len())?;
        // Keep vector positions aligned while excluding alternatives on
        // which an earlier operand would have stopped execution.
        let same = |v: Option<Fact>| {
            paths
                .iter()
                .map(|p| if p.stopped.get() { None } else { v.clone() })
                .collect::<Values>()
        };
        Ok(match &e.node {
            Node::Lit(v) => same(Some(Fact::exact(v.clone()))),
            Node::Read(name) => paths
                .iter()
                .map(|p| if p.stopped.get() { None } else { p.get(name.0) })
                .collect(),
            Node::Draw(_, ty) => same(self.c.domain(ty).and_then(|d| match d.ty {
                Type::Int => d.bounds.filter(|s| s.minimum().is_some()).map(Fact::Int),
                Type::Bool => Some(Fact::Either),
                _ => None,
            })),
            Node::Metadata(name, member) => {
                let value = resolve(&self.c.types, *name)
                    .ok()
                    .flatten()
                    .filter(|d| d.ty == Type::Int)
                    .and_then(|d| d.bounds)
                    .and_then(|s| match member.0 {
                        "min" => s.minimum().cloned(),
                        "max" => s.maximum(),
                        _ => s.cardinality(),
                    });
                same(value.map(|n| Fact::exact(Value::Int(n))))
            }
            Node::Call(name, args) => {
                let mut out = same(None);
                for arg in args {
                    let mut v = self.expr(arg, paths)?;
                    if (name.0 == "base" && args.len() == 1 && !self.invalid.contains(&name.1))
                        || self.c.destinations.contains_key(&arg.span)
                    {
                        self.write(arg.span, &mut v)?;
                        out = v;
                    }
                }
                out
            }
            Node::Unsupported(_, _, args) => {
                for arg in args {
                    self.expr(arg, paths)?;
                }
                same(None)
            }
            Node::Apply(op, at, args)
                if matches!(
                    op,
                    Op::Add | Op::Sub | Op::Neg | Op::Mul | Op::Div | Op::Rem
                ) =>
            {
                let left = self.expr(&args[0], paths)?;
                let right = if args.len() == 1 {
                    left.clone()
                } else {
                    self.expr(&args[1], paths)?
                };
                self.calculate(*at, *op, left, right, paths)?
            }
            Node::Logic { .. } | Node::Membership(..) | Node::Apply(..) => {
                self.boolean_values(e, paths)?
            }
        })
    }

    fn calculate(
        &mut self,
        at: Span,
        op: Op,
        left: Values,
        right: Values,
        paths: &[Path],
    ) -> Result<Values> {
        if self.invalid.contains(&at) {
            return Ok(vec![None; paths.len()]);
        }
        let mut out = vec![];
        let mut zero = vec![];
        for (l, r) in left.into_iter().zip(right) {
            let (Some(Fact::Int(a)), Some(Fact::Int(b))) = (l, r) else {
                out.push(None);
                continue;
            };
            if matches!(op, Op::Div | Op::Rem)
                && b.contiguous()
                && b.minimum() == Some(&BigInt::ZERO)
                && b.maximum() == Some(BigInt::ZERO)
            {
                zero.push(out.len());
                out.push(None);
                continue;
            }
            let set = self.arithmetic(at, op, &a, &b)?;
            self.c
                .charge_fact(at, Some(&Value::Int(set.minimum().unwrap().clone())))?;
            self.c
                .charge_fact(at, Some(&Value::Int(set.maximum().unwrap())))?;
            out.push(Some(Fact::Int(Rc::new(set))));
        }
        if !zero.is_empty() && out.iter().all(Option::is_none) {
            self.report(
                at.error("ZeroDivisor", "division or remainder by zero")
                    .in_flow(true),
            );
        } else {
            // A possible runtime failure has no normal continuation. The
            // first pass still checks independent structural and closed errors.
            for index in zero {
                paths[index].stopped.set(true);
            }
        }
        Ok(out)
    }

    // Union the evidence at this occurrence across *all* incoming paths.
    // A strict write with partial overlap cannot publish even its good half.
    fn write(&mut self, at: Span, values: &mut Values) -> Result<()> {
        let Some((name, d)) = self.c.destinations.get(&at).cloned() else {
            return Ok(());
        };
        let mut good = false;
        let mut failure = None;
        for fact in values.iter_mut().flatten() {
            let (inside, outside) = match fact {
                Fact::Int(input) if d.ty == Type::Int => {
                    let Some(target) = &d.bounds else {
                        continue;
                    };
                    self.cost(at, input.cost() + target.cost())?;
                    if let Some(kind) = d.correction {
                        *input = Rc::new(numbers::image(kind, input, target));
                        continue;
                    }
                    let inside = input.intersection(target).minimum().is_some();
                    let outside = input.difference(target).minimum().is_some();
                    if outside && failure.is_none() {
                        let actual =
                            if input.contiguous() && input.minimum() == input.maximum().as_ref() {
                                input.minimum().unwrap().to_string()
                            } else {
                                format!("int[{input}]")
                            };
                        let expected = format!("{}[{target}]", d.name.unwrap_or("int"));
                        failure = Some(
                            at.error(
                                "ConstraintViolation",
                                format!("'{}' requires {expected}, got {actual}", name.0),
                            )
                            .with_evidence(name.0, expected, actual),
                        );
                    }
                    (inside, outside)
                }
                Fact::Exact(v) if v.ty() == d.ty => {
                    let invalid = match v {
                        Value::Char(c)
                            if d.bounds
                                .as_ref()
                                .is_some_and(|s| !s.contains(&scalar_rank(*c))) =>
                        {
                            Some(
                                at.error(
                                    "ConstraintViolation",
                                    format!("'{}' does not admit {c:?}", name.0),
                                )
                                .with_evidence(
                                    name.0,
                                    d.name.unwrap_or("char").to_owned(),
                                    format!("{c:?}"),
                                ),
                            )
                        }
                        Value::String(s) => d
                            .text
                            .check(s, d.name, name.0, at, &mut self.c.budget)
                            .err(),
                        _ => None,
                    };
                    if let Some(e) = invalid {
                        if e.code == "ResourceLimit" {
                            return Err(e);
                        }
                        failure.get_or_insert(e);
                        (false, true)
                    } else {
                        (true, false)
                    }
                }
                _ => continue,
            };
            good |= inside;
            debug_assert!(inside || outside);
        }
        if let Some(mut error) = failure {
            if good {
                error.code = "MissingEvidence";
                error.message = format!("cannot prove that every candidate satisfies '{}'", name.0);
            }
            self.report(error.in_flow(true));
            values.fill(None);
        }
        Ok(())
    }
}
