mod aggregate;
mod arrays;
mod blocks;
mod control;
mod domains;
mod families;
mod flow;
mod functions;
mod loops;
mod predicates;
mod text;
use crate::{BigInt, Diagnostic, DiagnosticCode, Result, Span, ir::*, parse::*};
use crate::{integer_set::IntegerSet, rational_set::RationalSet, sampling::Population};
use domains::{Budget, Domain, Types, declarations, domain, resolve};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::Arc,
};

fn record<T>(errors: &mut Vec<Diagnostic>, result: Result<T>) -> Option<T> {
    result.map_err(|e| errors.push(e)).ok()
}
// A failed guard can invalidate a payload without changing its declared
// type. Combining operands preserves the least precise available evidence.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Knowledge {
    Constant,
    Flow,
    TypeOnly,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Candidate<'a> {
    id: Reg,
    width: Option<FixedInt>,
    name: Option<&'a str>,
    pending: bool,
    knowledge: Knowledge,
}
enum UpdateFrame<'a> {
    Field {
        receiver: Candidate<'a>,
        domain: Domain<'a>,
        index: usize,
        at: Span,
    },
    Index {
        receiver: Candidate<'a>,
        domain: Domain<'a>,
        index: Candidate<'a>,
        at: Span,
    },
}
#[derive(Clone)]
struct Local<'a> {
    // None reserves a conflicting or unresolved binding during recovery.
    // Such a slot shadows outer names but cannot justify a call/write error.
    mutable: Option<bool>,
    span: Span,
    domain: Option<Domain<'a>>,
    value: Option<Candidate<'a>>,
}

#[derive(Clone)]
struct CallSig<'a> {
    index: usize,
    parameters: Vec<(Name<'a>, Domain<'a>)>,
    result: Option<Domain<'a>>,
}
// A declaration owns its slot (identified in diagnostics by its source span).
// Within an arm, writes target the nearest slot. The arm's frame is
// popped before its outer writes are compared with the incoming scope.
#[derive(Clone, Default)]
struct Scopes<'a>(Vec<HashMap<&'a str, Local<'a>>>);
impl<'a> Scopes<'a> {
    fn get(&self, name: &str) -> Option<&Local<'a>> {
        self.0.iter().rev().find_map(|frame| frame.get(name))
    }
    fn get_mut(&mut self, name: &str) -> Option<&mut Local<'a>> {
        self.0
            .iter_mut()
            .rev()
            .find_map(|frame| frame.get_mut(name))
    }
    fn current(&mut self) -> &mut HashMap<&'a str, Local<'a>> {
        self.0.last_mut().expect("entry scope")
    }
    fn insert(&mut self, name: &'a str, local: Local<'a>) {
        self.current().insert(name, local);
    }
}
enum DrawPlan {
    Scalar(Population, Value),
    Catalog(Vec<Value>, Option<Vec<BigInt>>),
}

struct Checker<'a> {
    module: bool,
    terminated: bool,
    return_domain: Option<Domain<'a>>,
    call_sigs: HashMap<&'a str, CallSig<'a>>,
    // Valid typed expressions whose payload needs flow evidence at a strict
    // boundary. An unknown flow value cannot discharge these obligations.
    proof_sites: HashSet<Span>,
    // In control flow and domain queries, retain a gap as a fallback while
    // checking independent obligations. Never emit a partial program.
    recover_gaps: bool,
    gap: Option<Diagnostic>,
    skipped: bool,
    speculative_set_rhs: bool,
    scope_budget: usize,
    ranks: usize,
    // Remaining rank budget at the last visit to each assignment.
    reached_writes: HashMap<Span, usize>,
    rank_path: Vec<u32>,
    symbolic: bool,
    // Source offsets where the scalar flow pass can raise a phase 7
    // diagnostic. An incomplete rank may revisit any of these sites.
    flow_sites: HashSet<usize>,
    constants: HashSet<Span>,
    metadata_values: HashMap<Span, Value>,
    known_guards: HashMap<Span, bool>,
    empty_loops: HashSet<Span>,
    invalid_exprs: HashSet<Span>,
    destinations: HashMap<Span, (Name<'a>, Domain<'a>)>,
    // Writes already rejected by closed validation must not receive a second
    // flow diagnostic for the same destination.
    failed_writes: HashSet<Span>,
    loop_work: usize,
    loop_site: Option<Span>,
    loop_domains: HashMap<usize, Option<Domain<'a>>>,
    budget: Budget,
    recovering_entry: bool,
    errors: Vec<Diagnostic>,
    types: Types<'a>,
    functions: HashMap<&'a str, Option<Span>>,
    predicate_functions: Rc<predicates::ClosedFunctions<'a>>,
    locals: Scopes<'a>,
    program: Program,
    // A draw has a type placeholder here. The flow pass owns its payload
    // evidence. KIR always contains the operation, never the placeholder.
    facts: Vec<Option<Value>>,
    family_origins: HashMap<Reg, Reg>,
    aggregate_domains: HashMap<Reg, Domain<'a>>,
    index_elements: HashMap<Span, Rc<Domain<'a>>>,
    selections: HashMap<Span, usize>,
    enum_selections: HashMap<Span, Value>,
    record_orders: HashMap<Span, Vec<usize>>,
    record_membership_sources: HashMap<Span, Domain<'a>>,
    bits: u64,
}
impl<'a> Checker<'a> {
    fn placeholder(domain: &Domain<'a>) -> Value {
        match domain.ty {
            Type::Int => Value::Int(BigInt::ZERO),
            Type::Rational => Value::Rational(BigInt::ZERO.into()),
            Type::Float => Value::Float(crate::Binary64::new(0.0)),
            Type::Bool => Value::Bool(false),
            Type::Char => Value::Char('\0'),
            Type::String => Value::String("".into()),
            Type::Array(ty) => Value::Array(ty, Arc::from([])),
            Type::Record(owner) => Value::Record(
                owner,
                domain
                    .fields
                    .as_ref()
                    .map(|fields| {
                        fields
                            .iter()
                            .map(|(_, field)| Self::placeholder(field))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
                    .into(),
            ),
            Type::Enum(owner) => Value::Enum(owner, "".into()),
        }
    }

    fn record_literal(
        &mut self,
        e: &Expr<'a>,
        expected: Option<&Domain<'a>>,
    ) -> Option<Candidate<'a>> {
        let Node::Record(entries) = &e.node else {
            return self.expr(e);
        };
        // A field is a destination: finish its write before evaluating the
        // next entry, so corrections and failures occur in source order.
        let mut checked_entries = Vec::with_capacity(entries.len());
        let values = entries
            .iter()
            .map(|(name, value)| {
                let field = expected
                    .and_then(|d| d.fields.as_ref())
                    .and_then(|fields| fields.iter().find(|(key, _)| *key == name.0))
                    .map(|(_, field)| field);
                let candidate = self.contextual(value, field);
                let inferred = if expected.is_none() {
                    candidate.and_then(|candidate| self.infer(candidate))
                } else {
                    None
                };
                let checked = match (field.or(inferred.as_ref()), candidate) {
                    (Some(field), Some(candidate)) => {
                        let result = self.write(Name(name.0, value.span), field, candidate);
                        record(&mut self.errors, result)
                    }
                    _ => None,
                };
                checked_entries.push(checked);
                candidate
            })
            .collect::<Vec<_>>();
        let domain = if let Some(expected) = expected {
            if !matches!(expected.ty, Type::Record(_)) {
                return None;
            }
            expected.clone()
        } else {
            let mut fields = entries
                .iter()
                .zip(&values)
                .map(|((name, _), value)| Some((name.0, self.infer((*value)?)?)))
                .collect::<Option<Vec<_>>>()?;
            Domain {
                ty: self.budget.record_layout(e.span, &mut fields),
                width: None,
                name: None,
                annotation: None,
                element: None,
                fields: Some(Rc::new(fields)),
                variants: None,
                enum_weights: None,
                enum_names: Arc::new(vec![]),
                enum_origin: None,
                family_members: None,
                family_root: None,
                structure: None,
                stages: Default::default(),
                post_predicate_constraints: false,
                rational: None,
                bounds: None,
                integer: None,
                float: None,
                correction: None,
                policy: None,
                text: Default::default(),
            }
        };
        let fields = domain.fields.as_ref()?;
        self.record_orders.insert(
            e.span,
            fields
                .iter()
                .map(|(name, _)| {
                    entries
                        .iter()
                        .position(|(entry, _)| entry.0 == *name)
                        .unwrap_or(usize::MAX)
                })
                .collect(),
        );
        let mut regs = vec![0; fields.len()];
        let mut knowledge = Knowledge::Constant;
        let write_order = self
            .budget
            .record_write_order
            .get(&domain.annotation.unwrap_or(e.span))
            .cloned();
        for position in 0..fields.len() {
            let slot = write_order
                .as_ref()
                .map_or(position, |order| order[position]);
            let (name, _) = &fields[slot];
            let (index, _) = entries
                .iter()
                .enumerate()
                .find(|(_, (entry, _))| entry.0 == *name)?;
            let checked = checked_entries[index]?;
            knowledge = knowledge.max(checked.knowledge);
            regs[slot] = checked.id;
        }
        if entries.len() != fields.len() {
            return None;
        }
        let owner = match domain.ty {
            Type::Record(owner) => owner,
            _ => unreachable!(),
        };
        let layout = fields.iter().map(|(_, field)| field.ty).collect();
        let fact = Value::Record(
            owner,
            regs.iter()
                .map(|&id| self.fact(id).clone())
                .collect::<Vec<_>>()
                .into(),
        );
        let result = self.push(
            e.span,
            Inst::Record {
                owner,
                fields: regs,
                layout,
            },
            Some(fact),
        );
        let id = record(&mut self.errors, result)?;
        self.aggregate_domains.insert(id, domain.clone());
        Some(Candidate {
            id,
            width: domain.width,
            name: domain.name,
            pending: false,
            knowledge,
        })
    }

    fn retag_record(
        &mut self,
        at: Span,
        destination: &Domain<'a>,
        value: Candidate<'a>,
    ) -> Result<Candidate<'a>> {
        let Some(source) = self.aggregate_domains.get(&value.id).cloned() else {
            return Ok(value);
        };
        let (Some(want), Some(have)) = (destination.fields.as_ref(), source.fields.as_ref()) else {
            return Ok(value);
        };
        if value.name.is_some() || want.len() != have.len() {
            return Ok(value);
        }
        let mut order = Vec::with_capacity(want.len());
        for (name, field) in want.iter() {
            let Some((index, (_, actual))) = have
                .iter()
                .enumerate()
                .find(|(_, (other, _))| other == name)
            else {
                return Ok(value);
            };
            if !field.same_component(actual) {
                return Ok(value);
            }
            order.push(index);
        }
        let Type::Record(owner) = destination.ty else {
            return Ok(value);
        };
        let source_layout = have.iter().map(|(_, d)| d.ty).collect::<Vec<_>>();
        let mut fields = Vec::with_capacity(order.len());
        for index in order {
            let fact = match self.fact(value.id) {
                Value::Record(_, values) => values[index].clone(),
                _ => Self::placeholder(&have[index].1),
            };
            fields.push(self.push(
                at,
                Inst::Field {
                    record: value.id,
                    index,
                    layout: source_layout.clone(),
                },
                Some(fact),
            )?);
        }
        let fact = Value::Record(
            owner,
            fields
                .iter()
                .map(|&id| self.fact(id).clone())
                .collect::<Vec<_>>()
                .into(),
        );
        let layout = want.iter().map(|(_, d)| d.ty).collect();
        let id = self.push(
            at,
            Inst::Record {
                owner,
                fields,
                layout,
            },
            Some(fact),
        )?;
        self.aggregate_domains.insert(id, destination.clone());
        Ok(Candidate {
            id,
            width: destination.width,
            name: destination.name,
            pending: false,
            knowledge: value.knowledge,
        })
    }

    fn new(
        types: Types<'a>,
        functions: HashMap<&'a str, Option<Span>>,
        predicate_functions: Rc<predicates::ClosedFunctions<'a>>,
        errors: Vec<Diagnostic>,
        budget: Budget,
    ) -> Self {
        Self {
            module: false,
            terminated: false,
            return_domain: None,
            call_sigs: HashMap::new(),
            proof_sites: HashSet::new(),
            recover_gaps: false,
            gap: None,
            skipped: false,
            speculative_set_rhs: false,
            scope_budget: 1_048_576,
            ranks: 65536,
            reached_writes: HashMap::new(),
            rank_path: vec![],
            symbolic: false,
            flow_sites: HashSet::new(),
            constants: HashSet::new(),
            metadata_values: HashMap::new(),
            known_guards: HashMap::new(),
            empty_loops: HashSet::new(),
            invalid_exprs: HashSet::new(),
            destinations: HashMap::new(),
            failed_writes: HashSet::new(),
            loop_work: 1_048_576,
            loop_site: None,
            loop_domains: HashMap::new(),
            budget,
            recovering_entry: false,
            errors,
            types,
            functions,
            predicate_functions,
            locals: Scopes::default(),
            program: Program::default(),
            facts: vec![],
            family_origins: HashMap::new(),
            aggregate_domains: HashMap::new(),
            index_elements: HashMap::new(),
            selections: HashMap::new(),
            enum_selections: HashMap::new(),
            record_orders: HashMap::new(),
            record_membership_sources: HashMap::new(),
            bits: 0,
        }
    }

    fn fact(&self, id: Reg) -> &Value {
        self.facts[id].as_ref().unwrap()
    }
    fn charge_fact(&mut self, span: Span, fact: Option<&Value>) -> Result<()> {
        if let Some(Value::Int(n)) = fact {
            self.charge_integer(span, n)?;
        } else if let Some(Value::Rational(r)) = fact {
            self.charge_integer(span, r.numer())?;
            self.charge_integer(span, r.denom())?;
        }
        Ok(())
    }
    fn charge_integer(&mut self, span: Span, n: &BigInt) -> Result<()> {
        self.bits += n.bits();
        if n.bits() > 1_048_576 || self.bits > 67_108_864 {
            self.budget.exhausted = Some(span);
            return Err(span.error(
                DiagnosticCode::ResourceLimit,
                if n.bits() > 1_048_576 {
                    "integer computation exceeded 1048576 magnitude bits"
                } else {
                    "integer analysis exceeded 67108864 cumulative bits"
                },
            ));
        }
        Ok(())
    }
    fn push(&mut self, span: Span, inst: Inst, fact: Option<Value>) -> Result<Reg> {
        self.charge_fact(span, fact.as_ref())?;
        let id = self.facts.len();
        self.program.0.push(Step {
            span,
            ty: fact.as_ref().map(Value::ty),
            inst,
        });
        self.facts.push(fact);
        Ok(id)
    }
    fn constant(&mut self, span: Span, v: Value) -> Result<Reg> {
        self.push(span, Inst::Const(v.clone()), Some(v))
    }
    fn apply(&mut self, span: Span, op: Op, args: Vec<Reg>) -> Result<Reg> {
        let values = args.iter().map(|&id| self.fact(id)).collect::<Vec<_>>();
        let types = values.iter().map(|v| v.ty()).collect::<Vec<_>>();
        let Some(result_type) = op.result(&types) else {
            return Err(span.error(
                DiagnosticCode::InvalidOperation,
                format!("cannot apply {op:?} to {types:?}"),
            ));
        };
        let value = match op.eval(&values) {
            Ok(value) => value,
            Err("ZeroDivisor") if self.speculative_set_rhs => {
                Self::placeholder(&Domain::plain(result_type, None))
            }
            Err(code) => {
                return Err(span.error(
                    DiagnosticCode::from_name(code).unwrap_or(DiagnosticCode::InternalError),
                    if code == "ResourceLimit" {
                        "compiler work budget exceeded"
                    } else {
                        "division or remainder by zero"
                    },
                ));
            }
        };
        self.push(span, Inst::Apply(op, args), Some(value))
    }
    fn check_comparison_components(&mut self, span: Span, domain: &Domain<'a>) -> Result<()> {
        let components = domain.element.iter().map(Rc::as_ref).chain(
            domain
                .fields
                .iter()
                .flat_map(|fields| fields.iter().map(|(_, field)| field)),
        );
        for field in components {
            self.budget.charge_domain(1, span)?;
            if field.ty == Type::Float {
                let nan = Value::Float(crate::Binary64::new(f64::NAN));
                match self.check_predicate_stages(Name("component", span), field, nan) {
                    Err(error) if error.code == "ConstraintViolation" => {}
                    Err(error) => return Err(error),
                    Ok(()) => {
                        return Err(span.error(
                            DiagnosticCode::InvalidOperation,
                            "aggregate comparison requires float components to exclude NaN",
                        ));
                    }
                }
            } else {
                self.check_comparison_components(span, field)?;
            }
        }
        Ok(())
    }
    fn operation(&mut self, op: Op, span: Span, args: &[Candidate<'a>]) -> Result<Candidate<'a>> {
        if matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge)
            && matches!(self.fact(args[0].id), Value::Array(..))
        {
            if let Some((a, b)) = self.infer(args[0]).zip(self.infer(args[1])) {
                self.check_comparison_components(span, &a)?;
                self.check_comparison_components(span, &b)?;
                if !a.comparison_compatible(&b, !matches!(op, Op::Eq | Op::Ne)) {
                    return Err(span.error(
                        DiagnosticCode::InvalidOperation,
                        "incompatible array comparison",
                    ));
                }
            }
        }
        let mut name = None;
        for arg in args {
            if matches!(op, Op::Eq | Op::Ne) && matches!(self.fact(arg.id), Value::Record(..)) {
                if let Some(domain) = self.infer(*arg) {
                    self.check_comparison_components(span, &domain)?;
                }
            }
            if let Some(n) = arg.name {
                if name.is_some_and(|x| x != n) {
                    return Err(span.error(
                        DiagnosticCode::WrongType,
                        format!("incompatible names {} and {n}", name.unwrap()),
                    ));
                }
                name = Some(n)
            }
        }
        if matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem) {
            if let Some(family) = name.and_then(|name| {
                self.types
                    .get(name)
                    .and_then(Option::as_ref)
                    .filter(|domain| domain.family_members.is_some())
            }) {
                let tagged = args
                    .iter()
                    .filter(|arg| arg.name == family.name)
                    .collect::<Vec<_>>();
                if tagged.len() > 1 {
                    let first = tagged[0];
                    let first_origin = self
                        .family_origins
                        .get(&first.id)
                        .copied()
                        .unwrap_or(first.id);
                    let first_tag = self.family_tag(family, first_origin);
                    if tagged[1..].iter().any(|arg| {
                        let other = self.family_origins.get(&arg.id).copied().unwrap_or(arg.id);
                        other != first_origin
                            && (first_tag.is_none() || self.family_tag(family, other) != first_tag)
                    }) {
                        return Err(span.error(
                            DiagnosticCode::InvalidOrigin,
                            "family operands need provably equal origin tags",
                        ));
                    }
                }
            }
        }
        let knowledge = args.iter().map(|a| a.knowledge).max().unwrap();
        let origin = name.and_then(|family| {
            args.iter()
                .find(|arg| arg.name == Some(family))
                .map(|arg| self.family_origins.get(&arg.id).copied().unwrap_or(arg.id))
        });
        // A variable dividend cannot make a closed nonzero divisor fail
        // on a later rank. A closed zero can still be a flow error.
        if self.symbolic
            && knowledge != Knowledge::Constant
            && matches!(op, Op::Div | Op::Rem)
            && matches!(self.fact(args[1].id).ty(), Type::Int | Type::Rational)
            && (args[1].knowledge != Knowledge::Constant || self.fact(args[1].id).is_zero())
        {
            self.flow_sites.insert(span.0);
        }
        let flow = knowledge == Knowledge::Flow;
        let regs = args.iter().map(|a| a.id).collect::<Vec<_>>();
        let id = if knowledge == Knowledge::TypeOnly || (self.skipped && flow) {
            // Only the result type is needed. A placeholder in an unselected
            // arm or after a failed guard must never justify a payload check.
            let types = regs.iter().map(|&i| self.fact(i).ty()).collect::<Vec<_>>();
            let placeholder = match op.result(&types) {
                Some(Type::Bool) => Value::Bool(false),
                Some(Type::Int) => Value::Int(BigInt::ZERO),
                Some(Type::Rational) => Value::Rational(BigInt::ZERO.into()),
                Some(Type::Float) => Value::Float(crate::Binary64::new(0.0)),
                _ => {
                    return Err(span.error(
                        DiagnosticCode::InvalidOperation,
                        format!("cannot apply {op:?} to {types:?}"),
                    ));
                }
            };
            self.push(span, Inst::Apply(op, regs), Some(placeholder))?
        } else {
            self.apply(span, op, regs).map_err(|e| e.in_flow(flow))?
        };
        if matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge) {
            name = None
        }
        if let Some(origin) = origin.filter(|_| name.is_some()) {
            self.family_origins.insert(id, origin);
        }
        Ok(Candidate {
            id,
            name,
            width: None,
            pending: name.is_some(),
            knowledge,
        })
    }
    fn family_route(
        &mut self,
        dest: Name<'a>,
        family: &Domain<'a>,
        candidate: Candidate<'a>,
        previous: Option<Reg>,
    ) -> Result<Candidate<'a>> {
        let members = family.family_members.as_ref().unwrap();
        let origin = self
            .family_origins
            .get(&candidate.id)
            .copied()
            .or(previous)
            .unwrap_or(candidate.id);
        let exact_candidate = self.closed_value(candidate.id);
        let exact_origin = self.closed_value(origin);
        if exact_candidate.is_none() || exact_origin.is_none() {
            return self.family_route_dynamic(dest, family, candidate, origin);
        }
        let Some(Value::Int(value)) = exact_candidate else {
            return Err(dest.1.error(
                DiagnosticCode::WrongType,
                "family routing requires an integer",
            ));
        };
        self.facts[candidate.id] = Some(Value::Int(value.clone()));
        let candidate = Candidate {
            knowledge: Knowledge::Constant,
            ..candidate
        };
        let start = candidate
            .name
            .and_then(|name| members.iter().position(|(member, _)| member.0 == name))
            .or_else(|| self.family_tag(family, origin))
            .ok_or_else(|| {
                dest.1.error(
                    DiagnosticCode::InvalidOperation,
                    "family update has no starting member",
                )
            })?;
        let mut current = start;
        let mut visited = vec![false; members.len()];
        if family.family_root != family.name {
            let (member_name, member) = &members[current];
            let mut strict = member.clone();
            strict.policy = None;
            strict.correction = None;
            let checked = self.write(
                Name(member_name.0, dest.1),
                &strict,
                Candidate {
                    name: None,
                    pending: false,
                    ..candidate
                },
            )?;
            return self.write(
                dest,
                family,
                Candidate {
                    name: family.name,
                    pending: false,
                    ..checked
                },
            );
        }
        loop {
            if visited[current] {
                return Err(dest.1.error(
                    DiagnosticCode::InvalidCorrection,
                    "family transition revisits a member",
                ));
            }
            visited[current] = true;
            let (member_name, member) = &members[current];
            let mut strict = member.clone();
            strict.policy = None;
            strict.correction = None;
            if member
                .bounds
                .as_ref()
                .is_some_and(|bounds| bounds.contains(&value))
            {
                let checked = self.write(
                    Name(member_name.0, dest.1),
                    &strict,
                    Candidate {
                        name: None,
                        pending: false,
                        ..candidate
                    },
                )?;
                return self.write(
                    dest,
                    family,
                    Candidate {
                        name: family.name,
                        pending: false,
                        ..checked
                    },
                );
            }
            let bounds = member.bounds.as_ref().unwrap();
            let action = if bounds.minimum().is_some_and(|lo| value < *lo) {
                member
                    .policy
                    .as_ref()
                    .and_then(|policy| policy.underflow.as_ref())
            } else if bounds.maximum().is_some_and(|hi| value > hi) {
                member
                    .policy
                    .as_ref()
                    .and_then(|policy| policy.overflow.as_ref())
            } else {
                None
            };
            let Some((action, at)) = action else {
                return self.write(
                    Name(member_name.0, dest.1),
                    &strict,
                    Candidate {
                        name: None,
                        pending: false,
                        ..candidate
                    },
                );
            };
            match action {
                BoundaryAction::Evolve(target) => {
                    current = members
                        .iter()
                        .position(|(name, _)| name.0 == target.0)
                        .ok_or_else(|| {
                            at.error(
                                DiagnosticCode::InvalidPolicy,
                                "transition target is outside the family",
                            )
                        })?;
                }
                BoundaryAction::Strict => {
                    return self.write(
                        Name(member_name.0, dest.1),
                        &strict,
                        Candidate {
                            name: None,
                            pending: false,
                            ..candidate
                        },
                    );
                }
                BoundaryAction::Builtin(kind) => {
                    let lo = self.constant(*at, Value::Int(bounds.minimum().unwrap().clone()))?;
                    let hi = self.constant(*at, Value::Int(bounds.maximum().unwrap()))?;
                    let id = self.apply(*at, kind.op(), vec![candidate.id, lo, hi])?;
                    let corrected = self.write(
                        Name(member_name.0, dest.1),
                        &strict,
                        Candidate {
                            id,
                            name: None,
                            pending: false,
                            ..candidate
                        },
                    )?;
                    return self.write(
                        dest,
                        family,
                        Candidate {
                            name: family.name,
                            pending: false,
                            ..corrected
                        },
                    );
                }
                BoundaryAction::Respawn(expr) => {
                    let replacement = self.reset_expression(*at, expr, candidate, member)?;
                    let corrected =
                        self.write(Name(member_name.0, dest.1), &strict, replacement)?;
                    return self.write(
                        dest,
                        family,
                        Candidate {
                            name: family.name,
                            pending: false,
                            ..corrected
                        },
                    );
                }
                BoundaryAction::Custom(expr) => {
                    let replacement = self.boundary_expression(*at, expr, candidate, member)?;
                    let corrected =
                        self.write(Name(member_name.0, dest.1), &strict, replacement)?;
                    return self.write(
                        dest,
                        family,
                        Candidate {
                            name: family.name,
                            pending: false,
                            ..corrected
                        },
                    );
                }
                BoundaryAction::Random => {
                    return Err(at.error(
                        DiagnosticCode::InvalidPolicy,
                        "random requires a whole-type policy",
                    ));
                }
            }
        }
    }

    fn closed_value(&self, id: Reg) -> Option<Value> {
        let mut values = HashMap::<Reg, Value>::new();
        let mut pending = vec![(id, false)];
        while let Some((current, ready)) = pending.pop() {
            if values.contains_key(&current) {
                continue;
            }
            match &self.program.0[current].inst {
                Inst::Const(value) => {
                    values.insert(current, value.clone());
                }
                Inst::Apply(op, args) if ready => {
                    let args = args
                        .iter()
                        .map(|arg| values.get(arg))
                        .collect::<Option<Vec<_>>>()?;
                    values.insert(current, op.eval(&args).ok()?);
                }
                Inst::Apply(_, args) => {
                    pending.push((current, true));
                    pending.extend(args.iter().map(|&arg| (arg, false)));
                }
                _ => return None,
            }
        }
        values.remove(&id)
    }

    fn write(
        &mut self,
        Name(dest, span): Name<'a>,
        d: &Domain<'a>,
        v: Candidate<'a>,
    ) -> Result<Candidate<'a>> {
        self.write_with_origin(Name(dest, span), d, v, None)
    }

    fn write_with_origin(
        &mut self,
        Name(dest, span): Name<'a>,
        d: &Domain<'a>,
        v: Candidate<'a>,
        previous: Option<Reg>,
    ) -> Result<Candidate<'a>> {
        if d.family_members.is_some() && (v.pending || v.name.is_none() && previous.is_some()) {
            return self.family_route(Name(dest, span), d, v, previous);
        }
        let v = if d.family_members.as_ref().is_some_and(|members| {
            !v.pending && members.iter().any(|(member, _)| Some(member.0) == v.name)
        }) {
            Candidate { name: d.name, ..v }
        } else {
            v
        };
        let v = if matches!(
            (d.ty, self.fact(v.id).ty()),
            (Type::Record(_), Type::Record(_))
        ) && d.ty != self.fact(v.id).ty()
        {
            self.retag_record(span, d, v)?
        } else {
            v
        };
        if let Some((expected, actual)) = d.element.as_ref().zip(
            self.aggregate_domains
                .get(&v.id)
                .and_then(|d| d.element.as_ref()),
        ) {
            if !expected.same_component(actual) {
                return Err(span.error(
                    DiagnosticCode::WrongType,
                    "completed array has incompatible element type",
                ));
            }
        }
        let mut id = v.id;
        let actual_ty = self.fact(id).ty();
        if d.ty != actual_ty || v.name.is_some() && v.name != d.name {
            let describe = |name: Option<&str>, ty: Type| {
                let base = match ty {
                    Type::Int => "int",
                    Type::Rational => "rational",
                    Type::Float => "float",
                    Type::Bool => "bool",
                    Type::String => "string",
                    Type::Char => "char",
                    Type::Array(_) => "array",
                    Type::Record(_) => "record",
                    Type::Enum(_) => "enum",
                };
                name.map_or_else(|| base.into(), |n| format!("{n} ({base})"))
            };
            let expected = describe(d.name, d.ty);
            let actual = describe(v.name, actual_ty);
            return Err(span
                .error(
                    DiagnosticCode::WrongType,
                    format!("'{dest}' expects {expected}, got {actual}"),
                )
                .with_evidence(dest, expected, actual));
        }
        if d.policy.is_some() {
            if self.symbolic
                && d.policy.as_ref().is_some_and(|policy| {
                    matches!(policy.fallback, Some((BoundaryAction::Random, _)))
                })
            {
                self.destinations
                    .insert(span, (Name(dest, span), d.clone()));
            }
            if let Some(result) = self.declared_policy(Name(dest, span), d, v) {
                return result;
            }
        }
        let value = self.facts[id].as_ref().unwrap();
        if self.symbolic {
            if v.knowledge != Knowledge::Constant
                && d.correction.is_none()
                && (d.bounds.is_some()
                    || d.integer.is_some()
                    || d.rational.is_some()
                    || d.float.is_some()
                    || !d.text.unrestricted()
                    || d.stages.has_array_rules())
            {
                self.flow_sites.insert(span.0);
                if d.stages.has_array_rules() {
                    self.proof_sites.insert(span);
                }
            }
            self.destinations
                .insert(span, (Name(dest, span), d.clone()));
        }
        if d.stages.has_predicates() || d.stages.has_sets() {
            if d.correction.is_none() && v.knowledge == Knowledge::Constant {
                if let Err(error) =
                    self.check_predicate_stages(Name(dest, span), d, self.fact(id).clone())
                {
                    self.failed_writes.insert(span);
                    return Err(error);
                }
            } else if self.symbolic && d.correction.is_none() {
                self.flow_sites.insert(span.0);
                self.proof_sites.insert(span);
            } else {
                self.defer_predicate(span)?;
            }
            return Ok(Candidate {
                id,
                width: d.width,
                name: d.name,
                pending: false,
                knowledge: v.knowledge,
            });
        }
        if v.knowledge == Knowledge::Constant {
            if let Value::Array(_, values) = value {
                for stage in d.stages.ordered(span, &mut self.budget)? {
                    if let domains::ValidationStage::Array(rules) = stage {
                        if let Some(reason) = rules.violation(values) {
                            let expected = d.name.unwrap_or("array constraint");
                            return Err(span
                                .error(
                                    DiagnosticCode::ConstraintViolation,
                                    format!("'{dest}' requires {expected}: {reason}"),
                                )
                                .with_evidence(dest, expected.to_owned(), reason));
                        }
                    }
                }
            }
        }
        // Type-only inputs still need an executable correction instruction.
        if v.knowledge == Knowledge::TypeOnly && d.correction.is_none() {
            return Ok(Candidate {
                width: d.width,
                name: d.name,
                pending: false,
                ..v
            });
        }
        let flow = v.knowledge == Knowledge::Flow;
        if let Value::String(s) = value {
            if !(self.skipped && flow) {
                d.text
                    .check(s, d.name, dest, span, &mut self.budget)
                    .map_err(|e| e.in_flow(flow))?;
            }
        } else if let (Value::Rational(n), Some(set)) = (value, d.rational.as_ref()) {
            if !(self.skipped && flow || set.contains(n)) {
                return Err(d.rational_violation(Name(dest, span), n).in_flow(flow));
            }
        } else if let (Value::Float(n), Some(predicate)) = (value, d.float.as_ref()) {
            self.budget.charge_domain(predicate.cost(), span)?;
            if !(self.skipped && flow || predicate.contains(*n)) {
                let expected = d.name.unwrap_or("float range constraint");
                return Err(span
                    .error(
                        DiagnosticCode::ConstraintViolation,
                        format!("'{dest}' requires {expected}, got value {n}"),
                    )
                    .with_evidence(dest, expected.to_owned(), n.to_string())
                    .in_flow(flow));
            }
        } else if let Some(predicate) = d.integer.as_ref() {
            let measure = match value {
                Value::Int(n) => n.clone(),
                Value::Char(c) => scalar_rank(*c),
                _ => unreachable!(),
            };
            self.budget.charge_domain(predicate.cost(), span)?;
            if !(self.skipped && flow || predicate.contains(&measure)) {
                let expected = d.name.unwrap_or("range constraint");
                return Err(span
                    .error(
                        DiagnosticCode::ConstraintViolation,
                        format!("'{dest}' requires {expected}, got value {measure}"),
                    )
                    .with_evidence(dest, expected.to_owned(), measure.to_string())
                    .in_flow(flow));
            }
        } else if let Some(set) = d.bounds.as_deref() {
            let (measure, base) = match value {
                Value::Int(n) => (n.clone(), "int"),
                Value::Char(c) => (scalar_rank(*c), "char"),
                _ => unreachable!(),
            };
            if let Some(kind) = d.correction {
                let a = self.constant(span, Value::Int(set.minimum().unwrap().clone()))?;
                let b = self.constant(span, Value::Int(set.maximum().unwrap()))?;
                id = self.apply(span, kind.op(), vec![id, a, b])?;
            } else if !(self.skipped && v.knowledge == Knowledge::Flow || set.contains(&measure)) {
                self.budget.charge_domain(set.cost(), span)?;
                let name = d.name.unwrap_or(base);
                let expected = if !set.inverted() && set.minimum().is_none() {
                    format!("{name} (empty domain)")
                } else if d.ty == Type::Char {
                    let runs = set
                        .runs()
                        .map(|(a, b)| format!("{:?}..{:?}", rank_char(a), rank_char(&b)))
                        .collect::<Vec<_>>();
                    format!("{name}[{}]", runs.join(" | "))
                } else {
                    format!("{name}[{set}]")
                };
                let actual = match value {
                    Value::Char(c) => format!("{c:?}"),
                    _ => measure.to_string(),
                };
                return Err(span
                    .error(
                        DiagnosticCode::ConstraintViolation,
                        format!("'{dest}' requires {expected}, got value {actual}"),
                    )
                    .with_evidence(dest, expected, actual)
                    .in_flow(flow));
            }
        }
        Ok(Candidate {
            id,
            width: d.width,
            name: d.name,
            pending: false,
            knowledge: v.knowledge,
        })
    }

    fn defer_predicate(&self, span: Span) -> Result<()> {
        // The declaration-level gap already prevents lowering. When that gap
        // was removed for the closed subset, an unresolved value must still
        // stop compilation rather than be treated as a successful check.
        if self.errors.iter().any(|error| {
            error.code == "UnsupportedCore"
                && error.message == "predicate is outside the supported compiler subset"
        }) {
            Ok(())
        } else {
            Err(span.gap("predicate evaluation"))
        }
    }

    fn check_predicate_stages(
        &mut self,
        Name(dest, span): Name<'a>,
        d: &Domain<'a>,
        candidate: Value,
    ) -> Result<()> {
        use domains::ValidationStage;
        let mut enriched = d.clone();
        domains::add_enum_aliases(&mut enriched, &self.types);
        let d = &enriched;
        for stage in d.stages.ordered(span, &mut self.budget)? {
            match stage {
                ValidationStage::Bounds(set) => {
                    let measure = match &candidate {
                        Value::Int(n) => n.clone(),
                        Value::Char(c) => scalar_rank(*c),
                        _ => return self.defer_predicate(span),
                    };
                    self.budget.charge_domain(set.cost(), span)?;
                    if !set.contains(&measure) {
                        let expected = format!("{}[{set}]", d.name.unwrap_or("value"));
                        let actual = match &candidate {
                            Value::Char(c) => format!("{c:?}"),
                            _ => measure.to_string(),
                        };
                        return Err(span
                            .error(
                                DiagnosticCode::ConstraintViolation,
                                format!("'{dest}' requires {expected}, got {actual}"),
                            )
                            .with_evidence(dest, expected, actual));
                    }
                }
                ValidationStage::Integer(predicate) => {
                    let measure = match &candidate {
                        Value::Int(n) => n.clone(),
                        Value::Char(c) => scalar_rank(*c),
                        _ => return self.defer_predicate(span),
                    };
                    self.budget.charge_domain(predicate.cost(), span)?;
                    if !predicate.contains(&measure) {
                        let expected = d.name.unwrap_or("range constraint");
                        return Err(span
                            .error(
                                DiagnosticCode::ConstraintViolation,
                                format!("'{dest}' requires {expected}, got value {measure}"),
                            )
                            .with_evidence(dest, expected.to_owned(), measure.to_string()));
                    }
                }
                ValidationStage::Float(predicate) => {
                    let Value::Float(value) = &candidate else {
                        return self.defer_predicate(span);
                    };
                    self.budget.charge_domain(predicate.cost(), span)?;
                    if !predicate.contains(*value) {
                        let expected = d.name.unwrap_or("float range constraint");
                        return Err(span
                            .error(
                                DiagnosticCode::ConstraintViolation,
                                format!("'{dest}' requires {expected}, got value {value}"),
                            )
                            .with_evidence(dest, expected.to_owned(), value.to_string()));
                    }
                }
                ValidationStage::Rational(set) => {
                    let Value::Rational(n) = &candidate else {
                        return self.defer_predicate(span);
                    };
                    if !set.contains(n) {
                        return Err(d.rational_violation(Name(dest, span), n));
                    }
                }
                ValidationStage::Text(rules) => {
                    let Value::String(text) = &candidate else {
                        return self.defer_predicate(span);
                    };
                    rules.check(text, d.name, dest, span, &mut self.budget)?;
                }
                ValidationStage::Array(rules) => {
                    let Value::Array(_, values) = &candidate else {
                        return self.defer_predicate(span);
                    };
                    if let Some(reason) = rules.violation(values) {
                        let expected = d.name.unwrap_or("array constraint");
                        return Err(span
                            .error(
                                DiagnosticCode::ConstraintViolation,
                                format!("'{dest}' requires {expected}: {reason}"),
                            )
                            .with_evidence(dest, expected.to_owned(), reason));
                    }
                }
                ValidationStage::Set(op, left, right) => {
                    let admitted = |checker: &mut Self, domain: &Domain<'a>| -> Result<bool> {
                        match checker.check_predicate_stages(
                            Name(dest, span),
                            domain,
                            candidate.clone(),
                        ) {
                            Ok(()) => Ok(true),
                            Err(error) if error.code == "ConstraintViolation" => Ok(false),
                            Err(error) => Err(error),
                        }
                    };
                    let lhs = admitted(self, left)?;
                    let valid = match op {
                        SetOp::Union if lhs => true,
                        SetOp::Intersection | SetOp::Difference if !lhs => false,
                        SetOp::Union | SetOp::Intersection => admitted(self, right)?,
                        SetOp::Difference => !admitted(self, right)?,
                    };
                    if !valid {
                        let expected = d.name.unwrap_or("set constraint");
                        return Err(span.error(
                            DiagnosticCode::ConstraintViolation,
                            format!("'{dest}' requires {expected}"),
                        ));
                    }
                }
                ValidationStage::Predicate(predicate_at, predicate) => {
                    match predicates::evaluate_closed(
                        predicate,
                        &candidate,
                        d,
                        &self.predicate_functions,
                        &mut self.budget,
                    ) {
                        Ok(Some(true)) => {}
                        Ok(Some(false)) => {
                            let expected =
                                format!("{} satisfying its predicate", d.name.unwrap_or("value"));
                            let actual = match &candidate {
                                Value::String(text) if text.len() > 128 => {
                                    format!("a string of {} UTF-8 bytes", text.len())
                                }
                                Value::String(text) => format!("{text:?}"),
                                Value::Array(..) => "an array".into(),
                                Value::Record(..) => "a record".into(),
                                _ => candidate.to_string(),
                            };
                            return Err(span
                                .error(
                                    DiagnosticCode::ConstraintViolation,
                                    format!("'{dest}' requires {expected}, got {actual}"),
                                )
                                .with_evidence(dest, expected, actual)
                                .related(*predicate_at, "predicate returned false"));
                        }
                        Ok(None) => return self.defer_predicate(span),
                        Err(error) if error.code == "ResourceLimit" => return Err(error),
                        Err(error) => {
                            return Err(span
                                .error(
                                    DiagnosticCode::PredicateError,
                                    "predicate evaluation failed",
                                )
                                .related(error.span, &error.message));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn boundary_expression(
        &mut self,
        at: Span,
        expr: &Expr<'a>,
        value: Candidate<'a>,
        domain: &Domain<'a>,
    ) -> Result<Candidate<'a>> {
        let before = self.errors.len();
        self.locals.0.push(HashMap::new());
        self.locals.insert(
            "value",
            Local {
                mutable: Some(false),
                span: at,
                domain: Some(domain.clone()),
                value: Some(Candidate {
                    name: None,
                    pending: false,
                    ..value
                }),
            },
        );
        let module = self.module;
        if !self.call_sigs.is_empty()
            && predicates::calls_closed_function(expr, &self.predicate_functions)
        {
            self.module = true;
        }
        let mut result = self.expr(expr);
        self.module = module;
        self.locals.0.pop();
        let action_errors = self.errors.split_off(before);
        if let Some(error) = action_errors.into_iter().next() {
            return Err(error);
        }
        // The structural function pass needs the actual value of a pure
        // closed helper to prove a correction of a known candidate. The KIR
        // expression above still checks the call's signature and argument
        // types; only a successfully evaluated pure expression is folded.
        if value.knowledge == Knowledge::Constant
            && predicates::calls_closed_function(expr, &self.predicate_functions)
        {
            if let Some(candidate) = result {
                let raw = self.fact(value.id).clone();
                let functions = Rc::clone(&self.predicate_functions);
                let evaluated = predicates::evaluate_closed_value(
                    expr,
                    &raw,
                    domain,
                    &functions,
                    &mut self.budget,
                )?;
                if let Some(closed) = evaluated {
                    if closed.ty() == self.fact(candidate.id).ty() {
                        let id = self.constant(expr.span, closed)?;
                        result = Some(Candidate {
                            id,
                            knowledge: Knowledge::Constant,
                            ..candidate
                        });
                    }
                } else {
                    return Err(at.error(
                        DiagnosticCode::ResourceLimit,
                        "custom correction helper is outside the closed evaluation subset",
                    ));
                }
            }
        }
        result.ok_or_else(|| at.gap("boundary action evaluation"))
    }

    fn reset_expression(
        &mut self,
        at: Span,
        expr: &Expr<'a>,
        value: Candidate<'a>,
        domain: &Domain<'a>,
    ) -> Result<Candidate<'a>> {
        let mut replacement = self.boundary_expression(at, expr, value, domain)?;
        if domain.ty == Type::Rational && self.fact(replacement.id).ty() == Type::Int {
            replacement.id = self.apply(at, Op::ToRational, vec![replacement.id])?;
        }
        Ok(replacement)
    }

    fn declared_policy(
        &mut self,
        name: Name<'a>,
        domain: &Domain<'a>,
        candidate: Candidate<'a>,
    ) -> Option<Result<Candidate<'a>>> {
        let policy = domain.policy.as_ref()?;
        if candidate.knowledge != Knowledge::Constant {
            return self.dynamic_declared_policy(name, domain, candidate);
        }
        let original = self.fact(candidate.id).clone();
        let failure = match self.check_predicate_stages(name, domain, original.clone()) {
            Ok(()) => {
                return Some(Ok(Candidate {
                    width: domain.width,
                    name: domain.name,
                    pending: false,
                    ..candidate
                }));
            }
            Err(error) => error,
        };
        let directional = match (&original, domain.bounds.as_deref()) {
            (Value::Int(value), Some(bounds)) => {
                let lo = bounds.minimum().expect("validated policy lower bound");
                let hi = bounds.maximum().expect("validated policy upper bound");
                if value < lo {
                    policy.underflow.as_ref()
                } else if value > &hi {
                    policy.overflow.as_ref()
                } else {
                    None
                }
            }
            _ => None,
        };
        let Some((action, at)) = directional.or(policy.fallback.as_ref()) else {
            return Some(Err(failure));
        };
        if matches!(action, BoundaryAction::Random) && failure.code != "ConstraintViolation" {
            return Some(Err(failure));
        }
        let replacement = match action {
            BoundaryAction::Strict => return Some(Err(failure)),
            BoundaryAction::Evolve(_) => {
                return Some(Err(at.error(
                    DiagnosticCode::InvalidPolicy,
                    "evolve requires a family destination",
                )));
            }
            BoundaryAction::Random => {
                let Some(plan) = self.draw_plan(*at, domain) else {
                    return Some(Err(self.errors.pop().unwrap_or_else(|| at.limit())));
                };
                let Some(id) = self.emit_draw(*at, domain, &plan) else {
                    return Some(Err(self.errors.pop().unwrap_or_else(|| at.limit())));
                };
                return Some(Ok(Candidate {
                    id,
                    width: domain.width,
                    name: domain.name,
                    knowledge: Knowledge::TypeOnly,
                    pending: false,
                }));
            }
            BoundaryAction::Builtin(kind) => {
                let bounds = domain.bounds.as_deref().expect("validated built-in policy");
                let lo = match self.constant(*at, Value::Int(bounds.minimum().unwrap().clone())) {
                    Ok(id) => id,
                    Err(error) => return Some(Err(error)),
                };
                let hi = match self.constant(*at, Value::Int(bounds.maximum().unwrap())) {
                    Ok(id) => id,
                    Err(error) => return Some(Err(error)),
                };
                let id = match self.apply(*at, kind.op(), vec![candidate.id, lo, hi]) {
                    Ok(id) => id,
                    Err(error) => return Some(Err(error)),
                };
                Candidate { id, ..candidate }
            }
            BoundaryAction::Respawn(expr) => {
                match self.reset_expression(*at, expr, candidate, domain) {
                    Ok(value) => value,
                    Err(error) => return Some(Err(error)),
                }
            }
            BoundaryAction::Custom(expr) => {
                match self.boundary_expression(*at, expr, candidate, domain) {
                    Ok(value) => value,
                    Err(error) => {
                        return Some(Err(
                            if error.code == "ResourceLimit" || matches!(error.phase, 4 | 5) {
                                error
                            } else {
                                name.1
                                    .error(
                                        DiagnosticCode::InvalidCorrection,
                                        "correction evaluation failed",
                                    )
                                    .related(error.span, &error.message)
                            },
                        ));
                    }
                }
            }
        };
        let mut strict = domain.clone();
        strict.policy = None;
        strict.correction = None;
        let symbolic = self.symbolic;
        self.symbolic = false;
        let result = self.write(name, &strict, replacement).map_err(|error| {
            if matches!(
                error.code,
                "ConstraintViolation" | "MissingEvidence" | "PredicateError"
            ) {
                error.recode(DiagnosticCode::InvalidCorrection)
            } else {
                error
            }
        });
        self.symbolic = symbolic;
        Some(result)
    }

    fn dynamic_declared_policy(
        &mut self,
        name: Name<'a>,
        domain: &Domain<'a>,
        candidate: Candidate<'a>,
    ) -> Option<Result<Candidate<'a>>> {
        let policy = domain.policy.as_ref()?;
        if let Some((BoundaryAction::Random, at)) = &policy.fallback {
            self.destinations.insert(name.1, (name, domain.clone()));
            let valid = match self.membership(*at, candidate, domain.clone()) {
                Ok(value) => value,
                Err(error) => return Some(Err(error)),
            };
            let branch = self.mark(
                *at,
                Inst::Branch(
                    valid.id,
                    Edge {
                        target: 0,
                        args: vec![],
                    },
                    Edge {
                        target: 0,
                        args: vec![],
                    },
                ),
            );
            let failure = self.mark(*at, Inst::Block);
            let Some(plan) = self.draw_plan(*at, domain) else {
                return Some(Err(self.errors.pop().unwrap_or_else(|| at.limit())));
            };
            let Some(replacement) = self.emit_draw(*at, domain, &plan) else {
                return Some(Err(self.errors.pop().unwrap_or_else(|| at.limit())));
            };
            let join = self.program.0.len() + 1;
            self.mark(
                *at,
                Inst::Jump(Edge {
                    target: join,
                    args: vec![replacement],
                }),
            );
            self.mark(*at, Inst::Block);
            self.program.0[branch].inst = Inst::Branch(
                valid.id,
                Edge {
                    target: join,
                    args: vec![candidate.id],
                },
                Edge {
                    target: failure,
                    args: vec![],
                },
            );
            let fact = self.fact(replacement).clone();
            let id = match self.push(*at, Inst::Param, Some(fact)) {
                Ok(id) => id,
                Err(error) => return Some(Err(error)),
            };
            if matches!(domain.ty, Type::Array(_) | Type::Record(_)) {
                self.aggregate_domains.insert(id, domain.clone());
            }
            return Some(Ok(Candidate {
                id,
                width: domain.width,
                name: domain.name,
                knowledge: Knowledge::TypeOnly,
                pending: false,
            }));
        }
        let value = if let Some((BoundaryAction::Respawn(expr), at)) = &policy.fallback {
            let valid = match self.validation_stages(*at, candidate, domain, None) {
                Ok(valid) => valid,
                Err(error) => return Some(Err(error)),
            };
            let replacement = match self.reset_expression(*at, expr, candidate, domain) {
                Ok(value) => value,
                Err(error) => return Some(Err(error)),
            };
            match self.apply(*at, Op::Choose, vec![valid, candidate.id, replacement.id]) {
                Ok(id) => Candidate { id, ..candidate },
                Err(error) => return Some(Err(error)),
            }
        } else {
            if domain.stages.has_predicates()
                || !domain.bounds.as_deref().is_some_and(IntegerSet::contiguous)
            {
                return None;
            }
            let bounds = domain.bounds.as_deref().unwrap();
            let lo = match self.constant(name.1, Value::Int(bounds.minimum().unwrap().clone())) {
                Ok(id) => id,
                Err(error) => return Some(Err(error)),
            };
            let hi = match self.constant(name.1, Value::Int(bounds.maximum().unwrap())) {
                Ok(id) => id,
                Err(error) => return Some(Err(error)),
            };
            let under_fallback =
                match self.constant(name.1, Value::Int(bounds.minimum().unwrap().clone() - 1u8)) {
                    Ok(id) => id,
                    Err(error) => return Some(Err(error)),
                };
            let over_fallback =
                match self.constant(name.1, Value::Int(bounds.maximum().unwrap() + 1u8)) {
                    Ok(id) => id,
                    Err(error) => return Some(Err(error)),
                };
            let lower = match self.apply(name.1, Op::Lt, vec![candidate.id, lo]) {
                Ok(id) => id,
                Err(error) => return Some(Err(error)),
            };
            let upper = match self.apply(name.1, Op::Gt, vec![candidate.id, hi]) {
                Ok(id) => id,
                Err(error) => return Some(Err(error)),
            };
            let mut replacement =
                |action: Option<&(BoundaryAction<'a>, Span)>, condition, fallback| match action {
                    None | Some((BoundaryAction::Strict, _)) => Ok(candidate),
                    Some((BoundaryAction::Random, at)) => Err(at.error(
                        DiagnosticCode::InvalidPolicy,
                        "random requires a whole-type policy",
                    )),
                    Some((BoundaryAction::Evolve(_), at)) => Err(at.error(
                        DiagnosticCode::InvalidPolicy,
                        "evolve requires a family destination",
                    )),
                    Some((BoundaryAction::Builtin(kind), at)) => self
                        .apply(*at, kind.op(), vec![candidate.id, lo, hi])
                        .map(|id| Candidate { id, ..candidate }),
                    Some((BoundaryAction::Respawn(expr), at)) => {
                        self.reset_expression(*at, expr, candidate, domain)
                    }
                    Some((BoundaryAction::Custom(expr), at)) => {
                        let masked = self
                            .apply(*at, Op::Choose, vec![condition, candidate.id, fallback])
                            .map(|id| Candidate { id, ..candidate })?;
                        self.boundary_expression(*at, expr, masked, domain)
                            .map_err(|error| {
                                if error.code == "ResourceLimit" || matches!(error.phase, 4 | 5) {
                                    error
                                } else {
                                    name.1
                                        .error(
                                            DiagnosticCode::InvalidCorrection,
                                            "correction evaluation failed",
                                        )
                                        .related(error.span, &error.message)
                                }
                            })
                    }
                };
            let under = match replacement(policy.underflow.as_ref(), lower, under_fallback) {
                Ok(value) => value,
                Err(error) => return Some(Err(error)),
            };
            let over = match replacement(policy.overflow.as_ref(), upper, over_fallback) {
                Ok(value) => value,
                Err(error) => return Some(Err(error)),
            };
            let over_at = policy.overflow.as_ref().map_or(name.1, |(_, at)| *at);
            let under_at = policy.underflow.as_ref().map_or(name.1, |(_, at)| *at);
            let upper_value =
                match self.apply(over_at, Op::Choose, vec![upper, over.id, candidate.id]) {
                    Ok(id) => id,
                    Err(error) => return Some(Err(error)),
                };
            let id = match self.apply(under_at, Op::Choose, vec![lower, under.id, upper_value]) {
                Ok(id) => id,
                Err(error) => return Some(Err(error)),
            };
            Candidate { id, ..candidate }
        };
        Some(Ok(Candidate {
            width: domain.width,
            name: domain.name,
            pending: false,
            ..value
        }))
    }

    // A module name can resolve successfully without denoting a local
    // variable. Never turn an invalid type declaration into an unknown use.
    fn missing_local(&mut self, Name(name, span): Name<'a>) {
        let error = match self.types.get(name) {
            Some(None) => return,
            Some(Some(_)) => span.error(
                DiagnosticCode::InvalidOperation,
                format!("type '{name}' is not a value"),
            ),
            None if matches!(name, "print" | "main") || self.functions.contains_key(name) => span
                .error(
                    DiagnosticCode::InvalidOperation,
                    format!("function '{name}' is not a value"),
                ),
            None => span.error(
                DiagnosticCode::UnknownName,
                format!("unknown value '{name}'"),
            ),
        };
        self.errors.push(error);
    }

    fn read(&mut self, Name(name, span): Name<'a>) -> Option<Candidate<'a>> {
        match self.locals.get(name) {
            Some(local) => local.value.map(|mut v| {
                if local.mutable == Some(true) {
                    v.knowledge = v.knowledge.max(Knowledge::Flow);
                }
                v
            }),
            None => {
                self.missing_local(Name(name, span));
                None
            }
        }
    }

    // Visit every sibling even when an earlier operand failed. Only combine
    // values when all prerequisites succeeded.
    fn operands(&mut self, args: &[Expr<'a>]) -> Vec<Candidate<'a>> {
        args.iter().filter_map(|e| self.expr(e)).collect()
    }

    fn call(
        &mut self,
        Name(name, span): Name<'a>,
        args: &[Expr<'a>],
        used: bool,
    ) -> Option<Candidate<'a>> {
        let signature = self.call_sigs.get(name).cloned();
        let constructor = self.types.get(name).cloned().flatten();
        let prepare_parameters = self.module
            && self.locals.get(name).is_none()
            && signature
                .as_ref()
                .is_some_and(|sig| sig.parameters.len() == args.len());
        let mut inputs = Vec::with_capacity(args.len());
        let values = args
            .iter()
            .enumerate()
            .filter_map(|(i, arg)| {
                let expected = signature
                    .as_ref()
                    .and_then(|sig| sig.parameters.get(i))
                    .map(|(_, d)| d)
                    .or(constructor.as_ref());
                let value = self.contextual(arg, expected);
                if prepare_parameters {
                    let (param, domain) = &signature.as_ref().unwrap().parameters[i];
                    let checked = value.and_then(|value| {
                        let result = self.write(Name(param.0, arg.span), domain, value);
                        record(&mut self.errors, result)
                    });
                    inputs.push(checked.map(|candidate| candidate.id));
                }
                value
            })
            .collect::<Vec<_>>();
        // Test bodies are checked by the function pass and are never lowered
        // here. Reaching either contextual action in executable code therefore
        // means it was used outside `test fn`.
        if matches!(name, "assert" | "assert_eq") {
            self.errors.push(span.error(
                DiagnosticCode::InvalidOperation,
                format!("'{name}' is available only inside test fn"),
            ));
            return None;
        }
        if let Some(local) = self.locals.get(name) {
            if local.mutable.is_some() {
                self.errors.push(span.error(
                    DiagnosticCode::InvalidOperation,
                    format!("'{name}' is not callable"),
                ));
            }
            return None;
        }
        if self.module {
            if let Some(sig) = self.call_sigs.get(name).cloned() {
                if values.len() != args.len() {
                    return None;
                }
                if args.len() != sig.parameters.len() {
                    self.errors.push(span.error(
                        DiagnosticCode::WrongArity,
                        format!(
                            "{name} expects {} arguments, got {}",
                            sig.parameters.len(),
                            args.len()
                        ),
                    ));
                    return None;
                }
                let inputs = inputs.into_iter().collect::<Option<Vec<_>>>()?;
                if used && sig.result.is_none() {
                    self.errors.push(span.error(
                        DiagnosticCode::InvalidOperation,
                        format!("void function '{name}' cannot supply a value"),
                    ));
                    return None;
                }
                let inst = Inst::Call {
                    function: sig.index,
                    args: inputs,
                };
                if let Some(result) = sig.result {
                    let fact = Self::placeholder(&result);
                    let pushed = self.push(span, inst, Some(fact));
                    let id = record(&mut self.errors, pushed)?;
                    if matches!(result.ty, Type::Record(_) | Type::Array(_)) {
                        self.aggregate_domains.insert(id, result.clone());
                    }
                    return Some(Candidate {
                        id,
                        width: result.width,
                        name: result.name,
                        pending: false,
                        knowledge: Knowledge::Flow,
                    });
                }
                self.mark(span, inst);
                return None;
            }
        }
        if name == "print" {
            self.errors.push(span.error(
                DiagnosticCode::InvalidOperation,
                "'print' cannot supply a call result",
            ));
            return None;
        }
        if name == "main"
            && !self.recovering_entry
            && self.functions.get(name).is_some_and(Option::is_some)
        {
            if !args.is_empty() {
                self.errors.push(span.error(
                    DiagnosticCode::WrongArity,
                    format!("main expects 0 arguments, got {}", args.len()),
                ));
            }
            if used {
                self.errors.push(span.error(
                    DiagnosticCode::InvalidOperation,
                    "void function 'main' cannot supply a value",
                ));
            }
        }
        if name == "main" || self.functions.contains_key(name) {
            return self.unsupported(span, "function call");
        }
        if name == "typeof" {
            let [arg] = args else {
                self.errors.push(span.error(
                    DiagnosticCode::WrongArity,
                    format!("typeof expects one argument, got {}", args.len()),
                ));
                return None;
            };
            let mut value = *values.first()?;
            if value.pending {
                let domain = value
                    .name
                    .and_then(|name| self.types.get(name))
                    .and_then(Option::as_ref)?
                    .clone();
                let completed = self.write(Name(domain.name.unwrap(), arg.span), &domain, value);
                value = record(&mut self.errors, completed)?;
            }
            let family = value
                .name
                .and_then(|name| self.types.get(name))
                .and_then(Option::as_ref)
                .and_then(|domain| domain.family_members.clone());
            let Some(members) = family else {
                self.errors.push(
                    arg.span
                        .error(DiagnosticCode::WrongType, "typeof requires a family value"),
                );
                return None;
            };
            let mut result = None;
            for (member, domain) in members.iter().rev() {
                let text = self.constant(span, Value::String(member.0.into()));
                let text = record(&mut self.errors, text)?;
                result = Some(match result {
                    None => text,
                    Some(other) => {
                        let condition = self.membership(
                            span,
                            Candidate {
                                name: None,
                                ..value
                            },
                            domain.clone(),
                        );
                        let condition = record(&mut self.errors, condition)?.id;
                        let chosen = self.apply(span, Op::Choose, vec![condition, text, other]);
                        record(&mut self.errors, chosen)?
                    }
                });
            }
            return Some(Candidate {
                id: result?,
                width: None,
                name: None,
                pending: false,
                knowledge: value.knowledge,
            });
        }
        let target = if name == "base" {
            None
        } else {
            match resolve(&self.types, Name(name, span)) {
                Ok(Some(d)) => Some(d),
                Ok(None) => return None,
                Err(_) => {
                    self.errors.push(span.error(
                        DiagnosticCode::UnknownName,
                        format!("unknown callee '{name}'"),
                    ));
                    return None;
                }
            }
        };
        let [arg] = args else {
            self.errors.push(span.error(
                DiagnosticCode::WrongArity,
                format!("{name} expects one argument, got {}", args.len()),
            ));
            return None;
        };
        let v = *values.first()?;
        if name == "rational" && v.name.is_none() && self.fact(v.id).ty() == Type::Int {
            let converted = self.operation(Op::ToRational, span, &[v]);
            return record(&mut self.errors, converted);
        }
        if let Some(d) = target {
            let result = self.write(Name(name, arg.span), &d, v);
            record(&mut self.errors, result)
        } else {
            Some(Candidate {
                id: v.id,
                width: v.width,
                name: None,
                pending: false,
                knowledge: v.knowledge,
            })
        }
    }

    fn unsupported(&mut self, span: Span, feature: &str) -> Option<Candidate<'a>> {
        // A duplicate or invalid entry is already rejected. An implementation
        // gap encountered only during recovery cannot change that verdict.
        if !self.recovering_entry {
            if self.recover_gaps {
                self.gap.get_or_insert_with(|| span.gap(feature));
            } else {
                self.errors.push(span.gap(feature));
            }
        }
        None
    }

    fn expr(&mut self, e: &Expr<'a>) -> Option<Candidate<'a>> {
        let result = self.check_expr(e);
        if self.symbolic {
            // A singleton flow domain alone cannot certify a constant.
            match result {
                Some(v) if v.knowledge == Knowledge::Constant => {
                    self.constants.insert(e.span);
                    if let Value::Bool(value) = self.fact(v.id) {
                        self.known_guards.insert(e.span, *value);
                    }
                }
                None => {
                    self.invalid_exprs.insert(e.span);
                }
                _ => {}
            }
        }
        result
    }
    fn check_expr(&mut self, e: &Expr<'a>) -> Option<Candidate<'a>> {
        if self.budget.exhausted.is_some() {
            return None;
        }
        if !self.loop_step() {
            return None;
        }
        let result = match &e.node {
            Node::Unsupported(span, feature, operands) => {
                if self.recover_gaps {
                    self.operands(operands);
                }
                return self.unsupported(*span, feature);
            }
            Node::Array(elements) => return self.array_literal(e.span, elements, None),
            Node::Apply(Op::Index, at, args) => return self.index(e.span, *at, args),
            Node::Record(_) => return self.record_literal(e, None),
            Node::Select(value, member, at) => {
                if let Node::Read(type_name) = value.node {
                    if self.locals.get(type_name.0).is_none() {
                        if let Some(Some(domain)) = self.types.get(type_name.0).cloned() {
                            if let Some(variants) = &domain.variants {
                                if variants.contains(&member.0) {
                                    let owner = match domain.ty {
                                        Type::Enum(owner) => owner,
                                        _ => unreachable!(),
                                    };
                                    let fact = Value::Enum(owner, member.0.into());
                                    let constant = self.constant(e.span, fact.clone());
                                    let id = record(&mut self.errors, constant)?;
                                    self.enum_selections.insert(e.span, fact);
                                    let candidate = Candidate {
                                        id,
                                        width: None,
                                        name: domain.name,
                                        pending: false,
                                        knowledge: Knowledge::Constant,
                                    };
                                    let checked =
                                        self.write(Name(type_name.0, e.span), &domain, candidate);
                                    return record(&mut self.errors, checked);
                                }
                                self.errors.push(member.1.error(
                                    DiagnosticCode::UnknownName,
                                    format!("unknown enum variant '{}.{}'", type_name.0, member.0),
                                ));
                                return None;
                            }
                        }
                    }
                }
                let receiver = self.expr(value)?;
                let domain = self
                    .aggregate_domains
                    .get(&receiver.id)
                    .cloned()
                    .or_else(|| {
                        receiver
                            .name
                            .and_then(|name| self.types.get(name).cloned().flatten())
                    });
                let Some(domain) = domain else {
                    return self.unsupported(*at, "member selection");
                };
                let Some(fields) = domain.fields.as_ref() else {
                    return self.unsupported(*at, "member selection");
                };
                let index = fields.iter().position(|(name, _)| *name == member.0)?;
                self.selections.insert(e.span, index);
                let selected = fields[index].1.clone();
                let layout = fields.iter().map(|(_, field)| field.ty).collect();
                let fact = if let Value::Record(_, values) = self.fact(receiver.id) {
                    values[index].clone()
                } else {
                    Self::placeholder(&selected)
                };
                let result = self.push(
                    e.span,
                    Inst::Field {
                        record: receiver.id,
                        index,
                        layout,
                    },
                    Some(fact),
                );
                let id = record(&mut self.errors, result)?;
                if matches!(selected.ty, Type::Record(_) | Type::Array(_)) {
                    self.aggregate_domains.insert(id, selected.clone());
                }
                return Some(Candidate {
                    id,
                    width: selected.width,
                    name: selected.name,
                    pending: false,
                    knowledge: receiver.knowledge,
                });
            }
            Node::Draw(at, ty, count) => {
                let domain = self.draw_domain(ty)?;
                let plan = self.draw_plan(*at, &domain)?;
                return if let Some(count) = count {
                    let count = match usize::try_from(count) {
                        Ok(count) => count,
                        Err(_) => {
                            self.errors.push(at.limit());
                            return None;
                        }
                    };
                    let charged = self.budget.charge_domain(count, *at);
                    record(&mut self.errors, charged)?;
                    let mut elements = Vec::with_capacity(count);
                    let mut facts = Vec::with_capacity(count);
                    for _ in 0..count {
                        let id = self.emit_draw(*at, &domain, &plan)?;
                        facts.push(self.fact(id).clone());
                        elements.push(id);
                    }
                    let ty = ArrayType::of(domain.ty);
                    let result = self.push(
                        *at,
                        Inst::Array { ty, elements },
                        Some(Value::Array(ty, facts.into())),
                    );
                    let id = record(&mut self.errors, result)?;
                    self.aggregate_domains.insert(id, Domain::array(domain));
                    Some(Candidate {
                        id,
                        width: None,
                        name: None,
                        knowledge: Knowledge::TypeOnly,
                        pending: false,
                    })
                } else {
                    let id = self.emit_draw(*at, &domain, &plan)?;
                    Some(Candidate {
                        id,
                        width: domain.width,
                        name: domain.name,
                        knowledge: Knowledge::TypeOnly,
                        pending: false,
                    })
                };
            }
            Node::Lit(v) => self.constant(e.span, v.clone()).map(|id| Candidate {
                id,
                width: None,
                name: None,
                pending: false,
                knowledge: Knowledge::Constant,
            }),
            Node::Logic {
                and,
                operators,
                terms,
            } => return self.logic(*and, operators, terms),
            Node::Metadata(name, member) => return self.metadata(*name, *member, e.span),
            Node::Membership(at, expr, ty) => {
                // The target must be resolved even if the observation failed.
                let candidate = self.expr(expr);
                let d = self.domain(ty);
                self.membership(*at, candidate?, d?)
            }
            Node::Read(name) => return self.read(*name),
            Node::Call(name, args) => return self.call(*name, args, true),
            Node::Apply(op, span, args) => {
                let values = self.operands(args);
                if values.len() != args.len() {
                    return None;
                }
                self.operation(*op, *span, &values)
            }
        };
        record(&mut self.errors, result)
    }

    fn reserve(&mut self, Name(name, span): Name<'a>) -> bool {
        if let Some(first) = self.locals.current().get_mut(name) {
            self.errors.push(
                span.error(
                    DiagnosticCode::DuplicateBinding,
                    format!("duplicate '{name}'"),
                )
                .related(first.span, "first binding"),
            );
            first.mutable = None;
            first.domain = None;
            first.value = None;
            return false;
        }
        true
    }

    fn block(&mut self, binder: Option<(Name<'a>, Local<'a>)>, body: &[Stmt<'a>]) {
        self.locals.0.push(HashMap::new());
        if let Some((name, slot)) = binder {
            self.locals.insert(name.0, slot);
        }
        self.statements(body);
        self.locals.0.pop();
    }

    fn statements(&mut self, body: &[Stmt<'a>]) {
        for stmt in body {
            if self.module && self.terminated {
                break;
            }
            if !self.loop_step() {
                break;
            }
            self.stmt(stmt);
            if self.budget.exhausted.is_some() {
                break;
            }
        }
    }

    fn export_values(
        &mut self,
        (source, exports): (&str, &mut Vec<Option<String>>),
    ) -> std::result::Result<(), Vec<Diagnostic>> {
        // Feed the final values through ordinary block liveness and
        // register remapping. The session intercepts this one observation
        // as typed data before any display formatting.
        let mut slots: Vec<_> = self.locals.current().values().collect();
        slots.sort_by_key(|local| local.span.0);
        let mut regs = Vec::with_capacity(slots.len());
        for local in slots {
            let Some(value) = local.value else {
                return Err(vec![
                    local
                        .span
                        .error(DiagnosticCode::InternalError, "missing session value"),
                ]);
            };
            exports.push(
                value
                    .name
                    .map(str::to_owned)
                    .or_else(|| {
                        value.width.map(|width| match width {
                            FixedInt::Signed(bits) => format!("i{bits}"),
                            FixedInt::Unsigned(bits) => format!("u{bits}"),
                        })
                    })
                    .or_else(|| {
                        let domain = local.domain.as_ref()?;
                        domain.element.as_ref()?;
                        domain.session_type(source)
                    }),
            );
            regs.push(value.id);
        }
        self.mark(crate::repl::EXPORT, Inst::Print(regs));
        Ok(())
    }

    fn draw_plan(&mut self, at: Span, domain: &Domain<'a>) -> Option<DrawPlan> {
        if domain.ty == Type::Int
            && domain.integer.is_none()
            && !domain.stages.has_predicates()
            && !domain.stages.has_sets()
        {
            let set = domain
                .bounds
                .clone()
                .unwrap_or_else(|| Arc::new(IntegerSet::all()));
            if set.minimum().is_none() {
                self.errors.push(at.error(
                    DiagnosticCode::InvalidDomain,
                    "a draw requires a finite nonempty integer domain",
                ));
                return Some(DrawPlan::Scalar(
                    Population::Int(set),
                    Value::Int(BigInt::ZERO),
                ));
            }
            return Some(DrawPlan::Scalar(
                Population::Int(set.clone()),
                Value::Int(set.minimum().unwrap().clone()),
            ));
        }
        if domain.ty == Type::Bool && !domain.stages.has_predicates() && !domain.stages.has_sets() {
            return Some(DrawPlan::Scalar(Population::Bool, Value::Bool(false)));
        }
        let values = self.finite_draw_values(at, domain)?;
        let ends = if matches!(domain.ty, Type::Enum(_)) {
            let names = domain.variants.as_ref()?;
            let weights = domain.enum_weights.as_ref()?;
            let mut total = BigInt::ZERO;
            let mut ends = Vec::with_capacity(values.len());
            for value in &values {
                let Value::Enum(_, name) = value else {
                    return None;
                };
                let index = names.iter().position(|variant| *variant == name.as_ref())?;
                total += &weights[index];
                let charged = self.charge_integer(at, &total);
                record(&mut self.errors, charged)?;
                ends.push(total.clone());
            }
            Some(ends)
        } else {
            None
        };
        Some(DrawPlan::Catalog(values, ends))
    }

    fn emit_draw(&mut self, at: Span, domain: &Domain<'a>, plan: &DrawPlan) -> Option<Reg> {
        match plan {
            DrawPlan::Scalar(population, placeholder) => {
                let result = self.push(
                    at,
                    Inst::Draw(population.clone()),
                    Some(placeholder.clone()),
                );
                record(&mut self.errors, result)
            }
            DrawPlan::Catalog(values, ends) => {
                let elements = values
                    .iter()
                    .map(|value| self.emit_value(at, value))
                    .collect();
                let elements = record(&mut self.errors, elements)?;
                let array_type = ArrayType::of(domain.ty);
                let catalog = self.push(
                    at,
                    Inst::Array {
                        ty: array_type,
                        elements,
                    },
                    Some(Value::Array(array_type, values.clone().into())),
                );
                let catalog = record(&mut self.errors, catalog)?;
                let max = ends.as_ref().map_or_else(
                    || BigInt::from(values.len() - 1),
                    |ends| ends.last().unwrap() - 1u8,
                );
                let indices = IntegerSet::from_intervals(vec![(BigInt::ZERO, max)]);
                let rank = self.push(
                    at,
                    Inst::Draw(Population::Int(Arc::new(indices))),
                    Some(Value::Int(BigInt::ZERO)),
                );
                let rank = record(&mut self.errors, rank)?;
                let index = if let Some(ends) = ends {
                    let initial = self.constant(at, Value::Int((values.len() - 1).into()));
                    let mut index = record(&mut self.errors, initial)?;
                    for i in (0..values.len() - 1).rev() {
                        let bound = self.constant(at, Value::Int(ends[i].clone()));
                        let bound = record(&mut self.errors, bound)?;
                        let below = self.apply(at, Op::Lt, vec![rank, bound]);
                        let below = record(&mut self.errors, below)?;
                        let choice = self.constant(at, Value::Int(i.into()));
                        let choice = record(&mut self.errors, choice)?;
                        let next = self.apply(at, Op::Choose, vec![below, choice, index]);
                        index = record(&mut self.errors, next)?;
                    }
                    index
                } else {
                    rank
                };
                let id = self.apply(at, Op::Index, vec![catalog, index]);
                let id = record(&mut self.errors, id)?;
                if matches!(domain.ty, Type::Array(_) | Type::Record(_)) {
                    self.aggregate_domains.insert(id, domain.clone());
                }
                Some(id)
            }
        }
    }

    fn finite_draw_values(&mut self, at: Span, domain: &Domain<'a>) -> Option<Vec<Value>> {
        let functions = self.predicate_functions.clone();
        let mut domain = domain.clone();
        domains::add_enum_aliases(&mut domain, &self.types);
        let values = record(
            &mut self.errors,
            domains::finite::values(&domain, &functions, at, &mut self.budget, true),
        )?;
        let Some(values) = values else {
            self.errors.push(at.error(
                if domains::finite::missing_finite_evidence(&domain) {
                    DiagnosticCode::MissingEvidence
                } else {
                    DiagnosticCode::InvalidDomain
                },
                "a draw requires a proven finite domain",
            ));
            return None;
        };
        if values.is_empty() || values.iter().any(domains::finite::contains_nan) {
            self.errors.push(at.error(
                DiagnosticCode::InvalidDomain,
                "a draw requires a nonempty domain with equality",
            ));
            return None;
        }
        Some(values)
    }

    // A one-sided integer range on all integers or a cofinite base
    // is provably infinite. Preserve its nominal type for recovery.
    // Bounded refinements and compound sets still need full resolution.
    fn draw_domain(&mut self, ty: &TypeExpr<'a>) -> Option<Domain<'a>> {
        if let [
            TypePart::Atom(
                base,
                Some(Constraint::Extended {
                    base: Type::Int,
                    unbounded: true,
                    ..
                }),
            ),
        ] = ty.0.as_slice()
        {
            if let Ok(Some(d)) = resolve(&self.types, *base) {
                if d.ty == Type::Int && d.bounds.as_deref().is_none_or(IntegerSet::inverted) {
                    return Some(d);
                }
            }
        }
        self.domain(ty)
    }

    fn domain(&mut self, ty: &TypeExpr<'a>) -> Option<Domain<'a>> {
        if self.loop_site.is_none() && !self.symbolic {
            return domains::domain_with_functions(
                &self.types,
                ty,
                &mut self.errors,
                &mut self.budget,
                &self.predicate_functions,
            );
        }
        // A type expression starts at a unique source atom. Its domain
        // depends only on module types, never on the current rank. Reuse
        // normalized inline sets rather than sorting them on each visit.
        let TypePart::Atom(Name(_, Span(start, _)), _) = &ty.0[0] else {
            return domains::domain_with_functions(
                &self.types,
                ty,
                &mut self.errors,
                &mut self.budget,
                &self.predicate_functions,
            );
        };
        if let Some(d) = self.loop_domains.get(start) {
            return d.clone();
        }
        let before = self.errors.len();
        let d = domains::domain_with_functions(
            &self.types,
            ty,
            &mut self.errors,
            &mut self.budget,
            &self.predicate_functions,
        );
        // A feature gap cannot end the trace before an independent source
        // error at a later rank. Keep other diagnostics at their normal phase.
        if self.errors[before..]
            .iter()
            .all(|e| e.code == "UnsupportedCore")
        {
            for gap in self.errors.drain(before..) {
                self.gap.get_or_insert(gap);
            }
            self.loop_domains.insert(*start, d.clone());
        }
        d
    }

    fn stmt(&mut self, stmt: &Stmt<'a>) {
        match stmt {
            Stmt::If(span, arms) => self.conditional(*span, arms),
            Stmt::For(span, name, ty, body) => {
                if let Err(e) = self.integer_loop(*span, *name, ty.as_ref(), body) {
                    self.errors.push(e);
                }
            }
            Stmt::Return(span, result) => {
                if self.module {
                    let value = result
                        .as_ref()
                        .and_then(|expr| {
                            let domain = self.return_domain.clone();
                            self.contextual(expr, domain.as_ref())
                        })
                        .and_then(|v| {
                            if let Some(domain) = self.return_domain.clone() {
                                let done = self.write(
                                    Name("return", result.as_ref().unwrap().span),
                                    &domain,
                                    v,
                                );
                                record(&mut self.errors, done).map(|v| v.id)
                            } else {
                                None
                            }
                        });
                    self.mark(*span, Inst::Return(value));
                    self.terminated = true;
                    self.skipped = true;
                    return;
                }
                self.unsupported(*span, "return");
                if let Some(expr) = result {
                    let entry = !self.recovering_entry && self.functions.contains_key("main");
                    if self.expr(expr).is_some() && entry {
                        self.errors.push(expr.span.error(
                            DiagnosticCode::WrongType,
                            "void function cannot return a value",
                        ));
                    }
                }
                self.skipped = true;
            }
            Stmt::Bind(mutable, dest @ Name(name, span), annotation, expr) => {
                let before = self.errors.len();
                let annotated = match annotation {
                    Annotation::Scalar(ty) => self.domain(ty),
                    _ => None,
                };
                let candidate = self.contextual(expr, annotated.as_ref());
                let valid_kind = !matches!(annotation, Annotation::Scalar(_))
                    && self.recover_gaps
                    && self.errors.len() == before;
                let domain = match annotation {
                    Annotation::Scalar(_) => annotated,
                    Annotation::Unsupported => None,
                };
                if !self.reserve(*dest) {
                    return;
                }
                let value = domain.as_ref().zip(candidate).and_then(|(d, v)| {
                    let result = self.write(*dest, d, v);
                    record(&mut self.errors, result)
                });
                self.locals.insert(
                    name,
                    Local {
                        span: *span,
                        mutable: (domain.is_some() || valid_kind).then_some(*mutable),
                        domain,
                        value,
                    },
                );
            }
            Stmt::Set(dest, op, expr) => {
                if self.loop_site.is_some() && !self.skipped {
                    self.reached_writes.insert(dest.1, self.ranks);
                }
                let expected = self
                    .locals
                    .get(dest.0)
                    .and_then(|local| local.domain.clone());
                let rhs = self.contextual(expr, expected.as_ref());
                let Some(local) = self.locals.get_mut(dest.0) else {
                    self.missing_local(*dest);
                    return;
                };
                if local.mutable == Some(false) {
                    local.value = None;
                    self.errors.push(
                        dest.1
                            .error(
                                DiagnosticCode::NotMutable,
                                format!("'{}' is immutable", dest.0),
                            )
                            .related(local.span, "immutable binding"),
                    );
                    return;
                }
                let Some(d) = local.domain.clone() else {
                    return;
                };
                let previous = local.value;
                let candidate = match op {
                    Some((op, span)) => self.read(*dest).zip(rhs).and_then(|(old, v)| {
                        let result = self.operation(*op, *span, &[old, v]);
                        record(&mut self.errors, result)
                    }),
                    None => rhs,
                };
                let mut correction_failed = false;
                let value = candidate.and_then(|v| {
                    let result = self.write_with_origin(*dest, &d, v, previous.map(|p| p.id));
                    match result {
                        Ok(value) => Some(value),
                        Err(error) => {
                            correction_failed = error.code == "InvalidCorrection";
                            self.errors.push(error);
                            None
                        }
                    }
                });
                self.locals.get_mut(dest.0).unwrap().value =
                    if correction_failed { previous } else { value };
            }
            Stmt::Update(dest, selectors, op, expr) => {
                self.update(*dest, selectors, *op, expr);
            }
            Stmt::Call(Name(callee, span), args)
                if callee.is_empty()
                    || *callee == "print" && self.locals.get("print").is_none() =>
            {
                let mut regs = vec![];
                for e in args {
                    let Some(mut v) = self.expr(e) else { continue };
                    if v.pending {
                        let name = v.name.unwrap();
                        let d = self.types[name].clone().unwrap();
                        let result = self.write(Name(name, e.span), &d, v);
                        let Some(done) = record(&mut self.errors, result) else {
                            continue;
                        };
                        v = done;
                    }
                    regs.push(v.id);
                }
                if regs.len() == args.len() {
                    let result = self.push(*span, Inst::Print(regs), None);
                    record(&mut self.errors, result);
                }
            }
            Stmt::Call(name, args) => {
                self.call(*name, args, false);
            }
        }
    }

    fn infer(&self, v: Candidate<'a>) -> Option<Domain<'a>> {
        match v.name {
            Some(n) => self.types[n].clone(),
            None if self.aggregate_domains.contains_key(&v.id) => {
                self.aggregate_domains.get(&v.id).cloned()
            }
            None => Some(Domain::plain(self.fact(v.id).ty(), v.width)),
        }
    }

    fn selected_field(
        &mut self,
        receiver: Candidate<'a>,
        domain: &Domain<'a>,
        index: usize,
        at: Span,
    ) -> Option<Candidate<'a>> {
        let fields = domain.fields.as_ref()?;
        let selected = fields.get(index)?.1.clone();
        self.selections.insert(at, index);
        let fact = match self.fact(receiver.id) {
            Value::Record(_, values) => values
                .get(index)
                .cloned()
                .unwrap_or_else(|| Self::placeholder(&selected)),
            _ => Self::placeholder(&selected),
        };
        let result = self.push(
            at,
            Inst::Field {
                record: receiver.id,
                index,
                layout: fields.iter().map(|(_, field)| field.ty).collect(),
            },
            Some(fact),
        );
        let id = record(&mut self.errors, result)?;
        if selected.fields.is_some() || selected.element.is_some() {
            self.aggregate_domains.insert(id, selected.clone());
        }
        Some(Candidate {
            id,
            width: selected.width,
            name: selected.name,
            pending: false,
            knowledge: receiver.knowledge,
        })
    }

    fn selected_index(
        &mut self,
        receiver: Candidate<'a>,
        domain: &Domain<'a>,
        index: Candidate<'a>,
        at: Span,
    ) -> Option<Candidate<'a>> {
        let element = domain.element.as_ref()?;
        self.index_elements.insert(at, Rc::clone(element));
        if self.fact(index.id).ty() != Type::Int || index.name.is_some() {
            self.errors.push(at.error(
                DiagnosticCode::WrongType,
                "an array index must be an unnamed integer",
            ));
            return None;
        }
        let knowledge = receiver.knowledge.max(index.knowledge);
        let fact = Op::Index.eval(&[self.fact(receiver.id), self.fact(index.id)]);
        let known_length = receiver.knowledge == Knowledge::Constant
            || matches!(self.program.0[receiver.id].inst, Inst::Array { .. })
                && receiver.knowledge != Knowledge::TypeOnly;
        let negative = matches!(self.fact(index.id), Value::Int(n) if n < &BigInt::ZERO);
        if fact.is_err()
            && (knowledge != Knowledge::TypeOnly && !self.skipped
                || index.knowledge == Knowledge::Constant && (known_length || negative))
        {
            self.errors.push(at.error(
                DiagnosticCode::ConstraintViolation,
                "array index is out of bounds",
            ));
            return None;
        }
        let selected = fact.unwrap_or_else(|_| Self::placeholder(element));
        let result = self.push(
            at,
            Inst::Apply(Op::Index, vec![receiver.id, index.id]),
            Some(selected),
        );
        let id = record(&mut self.errors, result)?;
        if element.fields.is_some() || element.element.is_some() {
            self.aggregate_domains.insert(id, element.as_ref().clone());
        }
        Some(Candidate {
            id,
            width: element.width,
            name: element.name,
            pending: false,
            knowledge,
        })
    }

    fn rebuild_field(
        &mut self,
        receiver: Candidate<'a>,
        domain: &Domain<'a>,
        index: usize,
        replacement: Candidate<'a>,
        at: Span,
    ) -> Option<Candidate<'a>> {
        let fields = domain.fields.as_ref()?;
        let mut regs = Vec::with_capacity(fields.len());
        let mut knowledge = replacement.knowledge.max(receiver.knowledge);
        for field in 0..fields.len() {
            if field == index {
                regs.push(replacement.id);
            } else {
                let selected = self.selected_field(receiver, domain, field, at)?;
                regs.push(selected.id);
                knowledge = knowledge.max(selected.knowledge);
            }
        }
        let Type::Record(owner) = domain.ty else {
            return None;
        };
        let fact = Value::Record(
            owner,
            regs.iter()
                .map(|&id| self.fact(id).clone())
                .collect::<Vec<_>>()
                .into(),
        );
        let result = self.push(
            at,
            Inst::Record {
                owner,
                fields: regs,
                layout: fields.iter().map(|(_, field)| field.ty).collect(),
            },
            Some(fact),
        );
        let id = record(&mut self.errors, result)?;
        self.aggregate_domains.insert(id, domain.clone());
        Some(Candidate {
            id,
            width: None,
            name: domain.name,
            pending: false,
            knowledge,
        })
    }

    fn rebuild_index(
        &mut self,
        receiver: Candidate<'a>,
        domain: &Domain<'a>,
        index: Candidate<'a>,
        replacement: Candidate<'a>,
        at: Span,
    ) -> Option<Candidate<'a>> {
        let knowledge = receiver
            .knowledge
            .max(index.knowledge)
            .max(replacement.knowledge);
        let fact = Op::ArraySet.eval(&[
            self.fact(receiver.id),
            self.fact(index.id),
            self.fact(replacement.id),
        ]);
        let fact = fact.unwrap_or_else(|_| Self::placeholder(domain));
        let result = self.push(
            at,
            Inst::Apply(Op::ArraySet, vec![receiver.id, index.id, replacement.id]),
            Some(fact),
        );
        let id = record(&mut self.errors, result)?;
        self.aggregate_domains.insert(id, domain.clone());
        Some(Candidate {
            id,
            width: None,
            name: domain.name,
            pending: false,
            knowledge,
        })
    }

    fn update(
        &mut self,
        dest: Name<'a>,
        selectors: &[Selector<'a>],
        op: Option<(Op, Span)>,
        expr: &Expr<'a>,
    ) {
        if self.loop_site.is_some() && !self.skipped {
            self.reached_writes.insert(dest.1, self.ranks);
        }
        let Some(local) = self.locals.get(dest.0).cloned() else {
            self.missing_local(dest);
            return;
        };
        if local.mutable == Some(false) {
            self.errors.push(
                dest.1
                    .error(
                        DiagnosticCode::NotMutable,
                        format!("'{}' is immutable", dest.0),
                    )
                    .related(local.span, "immutable binding"),
            );
            return;
        }
        let Some(root_domain) = local.domain else {
            return;
        };
        let Some(mut current) = local.value else {
            return;
        };
        let mut domain = root_domain.clone();
        let mut frames = Vec::with_capacity(selectors.len());
        for selector in selectors {
            match selector {
                Selector::Field(member, at) => {
                    let Some(fields) = domain.fields.as_ref() else {
                        self.errors.push(at.error(
                            DiagnosticCode::InvalidOperation,
                            "member update requires a record value",
                        ));
                        return;
                    };
                    let Some(index) = fields.iter().position(|(name, _)| *name == member.0) else {
                        self.errors.push(member.1.error(
                            DiagnosticCode::UnknownName,
                            format!("unknown field '{}'", member.0),
                        ));
                        return;
                    };
                    let next = fields[index].1.clone();
                    let parent = domain;
                    let Some(selected) = self.selected_field(current, &parent, index, member.1)
                    else {
                        return;
                    };
                    frames.push(UpdateFrame::Field {
                        receiver: current,
                        domain: parent,
                        index,
                        at: *at,
                    });
                    current = selected;
                    domain = next;
                }
                Selector::Index(index_expr, at) => {
                    let Some(element) = domain.element.as_ref().cloned() else {
                        self.errors.push(at.error(
                            DiagnosticCode::InvalidOperation,
                            "indexed update requires an array value",
                        ));
                        return;
                    };
                    let Some(index) = self.expr(index_expr) else {
                        return;
                    };
                    let parent = domain;
                    let Some(selected) = self.selected_index(current, &parent, index, *at) else {
                        return;
                    };
                    frames.push(UpdateFrame::Index {
                        receiver: current,
                        domain: parent,
                        index,
                        at: *at,
                    });
                    current = selected;
                    domain = element.as_ref().clone();
                }
            }
        }
        let Some(rhs) = self.contextual(expr, Some(&domain)) else {
            return;
        };
        let candidate = match op {
            Some((operator, at)) => {
                let result = self.operation(operator, at, &[current, rhs]);
                let Some(value) = record(&mut self.errors, result) else {
                    return;
                };
                value
            }
            None => rhs,
        };
        let result = self.write_with_origin(
            Name(dest.0, expr.span),
            &domain,
            candidate,
            Some(current.id),
        );
        let Some(mut replacement) = record(&mut self.errors, result) else {
            return;
        };
        for frame in frames.into_iter().rev() {
            let (rebuilt, parent, site) = match frame {
                UpdateFrame::Field {
                    receiver,
                    domain,
                    index,
                    at,
                } => match self.rebuild_field(receiver, &domain, index, replacement, at) {
                    Some(value) => (value, domain, at),
                    None => return,
                },
                UpdateFrame::Index {
                    receiver,
                    domain,
                    index,
                    at,
                } => match self.rebuild_index(receiver, &domain, index, replacement, at) {
                    Some(value) => (value, domain, at),
                    None => return,
                },
            };
            let result = self.write(Name(dest.0, dest.1), &parent, rebuilt);
            let Some(checked) = record(&mut self.errors, result) else {
                return;
            };
            // A nested update can cross several independently constrained
            // aggregate boundaries. Give each symbolic obligation its own
            // source site instead of overwriting every parent at the root
            // name span.
            if self.symbolic {
                if let Some(boundary) = self.destinations.remove(&dest.1) {
                    self.destinations.insert(site, boundary);
                }
                if self.proof_sites.remove(&dest.1) {
                    self.proof_sites.insert(site);
                }
                if self.flow_sites.remove(&dest.1.0) {
                    self.flow_sites.insert(site.0);
                }
            }
            replacement = checked;
        }
        self.locals.get_mut(dest.0).unwrap().value = Some(replacement);
    }
}

// Only a declaration or name error before all unvisited source can already
// be primary. Otherwise return one incomplete check, never a partial verdict.
fn stop_at_limit(errors: &mut Vec<Diagnostic>, span: Span, frontier: usize) {
    errors.retain(|e| e.phase == 4 && e.span.0 < frontier);
    if errors.is_empty() {
        errors.push(span.limit());
    }
}

pub fn lower(file: File) -> std::result::Result<Program, Vec<Diagnostic>> {
    lower_with_exports(file, None)
}

fn module_syntax(body: &[Stmt<'_>]) -> bool {
    body.iter().any(|stmt| match stmt {
        Stmt::Return(..) => true,
        Stmt::Call(Name("main", _), _) => true,
        Stmt::If(_, arms) => arms.iter().any(|arm| module_syntax(&arm.body)),
        Stmt::For(_, _, _, body) => module_syntax(body),
        _ => false,
    })
}

fn lower_module<'a>(
    file: &File<'a>,
    types: Types<'a>,
    functions: HashMap<&'a str, Option<Span>>,
    mut budget: Budget,
    mut exports: Option<(&str, &mut Vec<Option<String>>)>,
) -> std::result::Result<Program, Vec<Diagnostic>> {
    let mut errors = Vec::new();
    let predicate_functions = Rc::new(predicates::closed_functions(file));
    let signatures = file
        .functions
        .iter()
        .filter(|fun| !fun.test)
        .enumerate()
        .map(|(index, fun)| {
            let parameters = fun
                .parameters
                .iter()
                .filter_map(|param| {
                    param
                        .ty
                        .as_ref()
                        .and_then(|ty| {
                            domains::domain_with_functions(
                                &types,
                                ty,
                                &mut errors,
                                &mut budget,
                                &predicate_functions,
                            )
                        })
                        .map(|d| (param.name, d))
                })
                .collect::<Vec<_>>();
            let result = match &fun.result {
                ReturnType::Scalar(ty) => domains::domain_with_functions(
                    &types,
                    ty,
                    &mut errors,
                    &mut budget,
                    &predicate_functions,
                ),
                _ => None,
            };
            (
                fun.name.0,
                CallSig {
                    index,
                    parameters,
                    result,
                },
            )
        })
        .collect::<HashMap<_, _>>();
    if !errors.is_empty() || budget.exhausted.is_some() {
        return Err(ordered_diagnostics(errors));
    }
    let mut program = Program::default();
    for fun in file.functions.iter().filter(|fun| !fun.test) {
        let signature = &signatures[fun.name.0];
        let mut c = Checker::new(
            types.clone(),
            functions.clone(),
            Rc::clone(&predicate_functions),
            vec![],
            budget,
        );
        c.module = true;
        c.symbolic = true;
        c.skipped = true;
        c.return_domain = signature.result.clone();
        c.call_sigs = signatures.clone();
        c.locals.0.push(HashMap::new());
        for &(name, ref d) in &signature.parameters {
            let fact = Checker::placeholder(d);
            let pushed = c.push(name.1, Inst::Param, Some(fact));
            if let Some(id) = record(&mut c.errors, pushed) {
                if matches!(d.ty, Type::Record(_) | Type::Array(_)) {
                    c.aggregate_domains.insert(id, d.clone());
                }
                c.locals.insert(
                    name.0,
                    Local {
                        mutable: Some(false),
                        span: name.1,
                        domain: Some(d.clone()),
                        value: Some(Candidate {
                            id,
                            width: d.width,
                            name: d.name,
                            pending: false,
                            knowledge: Knowledge::Flow,
                        }),
                    },
                );
            }
        }
        let body = fun.body.as_ref().or_else(|| file.entries.first());
        if let Some(body) = body {
            if fun.name.0 == "main" && exports.is_some() {
                // Keep the implicit entry scope alive through value capture.
                c.statements(&body.body);
            } else {
                c.block(None, &body.body);
            }
            if fun.name.0 == "main" {
                if let Err(limit) = flow::analyze(&mut c, &body.body) {
                    c.errors.push(limit);
                }
                if c.errors.is_empty() && c.budget.exhausted.is_none() {
                    if let Some(names) = exports.take() {
                        c.export_values(names)?;
                    }
                }
            }
            if !c.terminated {
                c.mark(
                    body.end,
                    if signature.result.is_some() {
                        Inst::Trap
                    } else {
                        Inst::Return(None)
                    },
                );
            }
        }
        budget = c.budget;
        if let Some(span) = budget.exhausted {
            errors.push(span.limit());
        }
        errors.extend(c.errors);
        if !errors.is_empty() {
            return Err(ordered_diagnostics(errors));
        }
        let piece = blocks::finish_function(c.program).map_err(|e| vec![e])?;
        let offset = program.0.len() + 1;
        program.0.push(Step {
            span: fun.name.1,
            ty: None,
            inst: Inst::Function {
                name: fun.name.0.to_owned(),
                parameters: signature.parameters.iter().map(|(_, d)| d.ty).collect(),
                result: signature.result.as_ref().map(|d| d.ty),
            },
        });
        for mut step in piece.0 {
            let remap = |edge: &mut Edge| {
                edge.target += offset;
                for reg in &mut edge.args {
                    *reg += offset;
                }
            };
            match &mut step.inst {
                Inst::Jump(edge) => remap(edge),
                Inst::Branch(cond, yes, no) => {
                    *cond += offset;
                    remap(yes);
                    remap(no);
                }
                Inst::Apply(_, args)
                | Inst::Print(args)
                | Inst::Call { args, .. }
                | Inst::Array { elements: args, .. }
                | Inst::Record { fields: args, .. } => {
                    for reg in args {
                        *reg += offset;
                    }
                }
                Inst::Field { record, .. } => *record += offset,
                Inst::Return(Some(reg)) => *reg += offset,
                _ => {}
            }
            program.0.push(step);
        }
    }
    program
        .verify()
        .map_err(|message| vec![file.end.error(DiagnosticCode::InternalError, message)])?;
    Ok(program)
}

pub(crate) fn declarations_only(mut file: File) -> std::result::Result<(), Vec<Diagnostic>> {
    let mut errors = std::mem::take(&mut file.errors);
    if let Some((span, _)) = file.decls.iter().find_map(|decl| decl.predicate.as_ref()) {
        errors.push(span.gap("predicate"));
    }
    aggregate::validate(&file, &mut errors);
    let mut budget = Budget::default();
    let modules = functions::register(&file, &mut errors);
    let types = declarations(
        &file,
        &mut errors,
        &mut budget,
        &modules.invalid_types,
        false,
    );
    functions::validate(&file, &types, &modules, &mut errors, &mut budget, true);
    let late_complete = predicate_late_checks_complete(&file, &types);
    if late_complete {
        errors.retain(|error| {
            !(error.code == "UnsupportedCore"
                && error.message == "predicate is outside the supported compiler subset")
        });
    }
    if let Some(gap) = file.family_gap.take() {
        errors.push(gap);
    }
    if let Some(at) = budget.exhausted {
        errors.push(at.limit());
    }
    // Declaration-only checks can accept a structurally valid aggregate
    // schema. Values still require the later aggregate lowering work.
    if file
        .functions
        .iter()
        .all(|f| f.parameters.is_empty() && matches!(f.result, ReturnType::Void))
        && file.entries.iter().all(|entry| entry.body.is_empty())
    {
        errors.retain(|error| {
            !matches!(
                error.message.as_str(),
                "record type execution is outside the supported compiler subset"
                    | "enum type execution is outside the supported compiler subset"
            )
        });
    }
    if !late_complete {
        errors.retain(|error| error.phase == 0 || error.phase < 6);
    }
    let errors = ordered_diagnostics(errors);
    if errors.is_empty() {
        // The structural function pass cannot establish a routed family
        // update from its union envelope alone. Verify those bodies through
        // the same transition lowering used by executable checking, even
        // when this fragment has no main entry.
        if types
            .values()
            .any(|domain| domain.as_ref().is_some_and(|d| d.family_members.is_some()))
        {
            if file.main.is_none() {
                let marker = file.families.first().expect("family declaration").1;
                file.functions.push(Function {
                    name: Name("main", marker),
                    parameters: vec![],
                    result: ReturnType::Void,
                    test: false,
                    body: Some(Entry {
                        end: marker,
                        draw: None,
                        recovery: false,
                        recover_gaps: false,
                        gap: None,
                        type_uses: vec![],
                        parameters: vec![],
                        body: vec![],
                    }),
                });
            }
            return lower_module(&file, types, modules.functions, budget, None).map(drop);
        }
        Ok(())
    } else {
        Err(errors)
    }
}

pub(crate) fn lower_with_exports(
    mut file: File,
    exports: Option<(&str, &mut Vec<Option<String>>)>,
) -> std::result::Result<Program, Vec<Diagnostic>> {
    let mut errors = std::mem::take(&mut file.errors);
    if let Some((span, _)) = file.decls.iter().find_map(|decl| decl.predicate.as_ref()) {
        errors.push(span.gap("predicate"));
    }
    aggregate::validate(&file, &mut errors);
    let family_gap = file.family_gap.take();
    let mut budget = Budget::default();
    let modules = functions::register(&file, &mut errors);
    let types = declarations(
        &file,
        &mut errors,
        &mut budget,
        &modules.invalid_types,
        true,
    );
    let late_complete = predicate_late_checks_complete(&file, &types);
    if late_complete {
        errors.retain(|error| {
            !(error.code == "UnsupportedCore"
                && error.message == "predicate is outside the supported compiler subset")
        });
    }
    if budget.exhausted.is_some() {
        errors.sort_by(|a, b| a.order().cmp(&b.order()));
        return Err(errors);
    }
    let session = exports.is_some() && !file.functions.is_empty();
    let function_gap = functions::validate(
        &file,
        &types,
        &modules,
        &mut errors,
        &mut budget,
        session || file.main.is_none(),
    );
    if budget.exhausted.is_some() {
        errors.sort_by(|a, b| a.order().cmp(&b.order()));
        return Err(errors);
    }
    // Effect validation gives a definite error for the same action. An
    // incomplete closed evaluation of that impure action is not the cause.
    let invalid_effects = errors
        .iter()
        .filter(|error| error.code == "InvalidEffect")
        .map(|error| error.span)
        .collect::<HashSet<_>>();
    errors.retain(|error| error.code != "ResourceLimit" || !invalid_effects.contains(&error.span));
    // Function validation already checked all bodies and the entry for
    // definite structural errors. Retrying an invalid module without its
    // signatures would add a misleading action failure.
    if function_gap.is_some() && errors.iter().any(|error| (1..=5).contains(&error.phase)) {
        return Err(ordered_diagnostics(errors));
    }
    // An unsupported closed helper leaves its correction image unproved.
    // Do not retry the entry in the non-module checker without call
    // signatures: that recovery path would mislabel it InvalidCorrection.
    if let Some(index) = errors
        .iter()
        .position(|error| error.code == "ResourceLimit")
    {
        let limit = errors.remove(index);
        errors.retain(|error| error.phase == 4 && error.span.0 < limit.span.0);
        if errors.is_empty() {
            errors.push(limit);
        }
        return Err(ordered_diagnostics(errors));
    }
    if session {
        if !errors.is_empty() {
            if !late_complete {
                errors.retain(|error| error.phase == 0 || error.phase < 6);
            }
            return Err(ordered_diagnostics(errors));
        }
        // Add the private entry only after resolution. A stored function
        // cannot call the submission or see its local bindings.
        file.functions.push(Function {
            name: Name("main", crate::repl::EXPORT),
            parameters: vec![],
            result: ReturnType::Void,
            test: false,
            body: None,
        });
    }
    if file.main.is_none() && function_gap.is_some() && errors.is_empty() && family_gap.is_none() {
        return Err(vec![
            file.end
                .error(DiagnosticCode::InvalidEntry, "missing fn main()"),
        ]);
    }
    if (exports.is_none() || session)
        && family_gap.is_none()
        && errors.is_empty()
        && file.main.is_some()
        && (types
            .values()
            .any(|domain| domain.as_ref().is_some_and(|d| d.family_members.is_some()))
            || file.functions.iter().any(|f| f.name.0 != "main")
            || file
                .entries
                .iter()
                .any(|entry| !entry.recovery && module_syntax(&entry.body)))
    {
        return lower_module(&file, types, modules.functions, budget, exports);
    }
    let predicate_flow = types.values().any(|domain| {
        domain.as_ref().is_some_and(|domain| {
            domain.stages.has_predicates()
                || domain.policy.as_ref().is_some_and(|policy| {
                    matches!(policy.fallback, Some((BoundaryAction::Random, _)))
                })
        })
    });
    let predicate_functions = Rc::new(predicates::closed_functions(&file));
    let mut c = Checker::new(
        types,
        modules.functions,
        predicate_functions,
        errors,
        budget,
    );
    'entries: for entry in file.entries {
        // Only valid programs contain exactly one parameterless entry.
        // In recovery, names never leak across duplicate entry bodies.
        c.recovering_entry = entry.recovery;
        // The structural pass visits even unreachable source. For a symbolic
        // entry the alternative pass owns all reachable payload obligations.
        c.symbolic = (entry.draw.is_some() || predicate_flow) && !entry.recovery;
        c.skipped = c.symbolic;
        c.recover_gaps = entry.recover_gaps;
        if c.recover_gaps {
            for name in entry.type_uses {
                record(&mut c.errors, resolve(&c.types, name));
            }
        }
        if !entry.recovery {
            c.gap = entry.gap;
        }
        c.locals.0.clear();
        c.locals.0.push(HashMap::new());
        for param in entry.parameters {
            if c.reserve(param) {
                c.locals.insert(
                    param.0,
                    Local {
                        span: param.1,
                        // Even without argument values, scope checking
                        // knows that a parameter cannot be reassigned.
                        mutable: Some(false),
                        domain: None,
                        value: None,
                    },
                );
            }
        }
        for stmt in &entry.body {
            c.stmt(stmt);
            if let Some(span) = c.budget.exhausted {
                stop_at_limit(&mut c.errors, span, span.0);
                break 'entries;
            }
        }
        if c.symbolic {
            if let Err(limit) = flow::analyze(&mut c, &entry.body) {
                c.errors.push(limit);
                break 'entries;
            }
        }
    }
    for gap in [function_gap, family_gap].into_iter().flatten() {
        c.gap = Some(match c.gap {
            Some(previous) if previous.order() < gap.order() => previous,
            _ => gap,
        });
    }
    if c.errors.is_empty() {
        if let Some(error) = c.gap {
            return Err(vec![error]);
        }
        if let Some(exports) = exports {
            c.export_values(exports)?;
        }
        return blocks::finish(c.program).map_err(|e| vec![e]);
    }
    if !late_complete {
        c.errors.retain(|error| error.phase == 0 || error.phase < 6);
    }
    Err(ordered_diagnostics(c.errors))
}

fn predicate_late_checks_complete(file: &File<'_>, types: &Types<'_>) -> bool {
    fn complete(domain: &Domain<'_>) -> bool {
        (!domain.stages.has_predicates() || domain.correction.is_none())
            && domain
                .fields
                .as_ref()
                .is_none_or(|fields| fields.iter().all(|(_, field)| complete(field)))
    }
    if file.decls.iter().all(|decl| decl.predicate.is_none()) {
        return true;
    }
    types
        .values()
        .all(|domain| domain.as_ref().is_none_or(complete))
}

// Both modes retain distinct evidence for later ranks at the same site.
fn ordered_diagnostics(mut diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    // A domain can be recognized as unsupported only after resolving its
    // operands. A phase-zero feature gap must not outrank a source error.
    if diagnostics.iter().any(|e| e.phase != 0) {
        diagnostics.retain(|e| e.code != "UnsupportedCore");
    }
    diagnostics.sort_by(|a, b| a.order().cmp(&b.order()));
    let mut seen = HashMap::<_, usize>::new();
    let mut errors: Vec<Diagnostic> = vec![];
    let mut details = HashSet::new();
    for mut d in diagnostics {
        if let Some(&i) = seen.get(&(d.code, d.span)) {
            let first = &mut errors[i];
            // A shared diagnostic message need not imply identical
            // candidate evidence. Keep each detail tied to its own rank.
            let evidence = d
                .evidence
                .take()
                .filter(|ev| Some(ev) != first.evidence.as_ref());
            let detail = if let Some(ev) = &evidence {
                Some(format!(
                    "'{}' requires {}, got {}",
                    ev.destination, ev.expected, ev.actual
                ))
            } else if d.message != first.message {
                Some(std::mem::take(&mut d.message))
            } else {
                None
            };
            if let Some(message) = detail {
                if let Some(index) = d.note_details.iter().position(|n| !n.ranks.is_empty()) {
                    d.related[index].message.push_str(&format!(", {message}"));
                    d.note_details[index].evidence = evidence;
                } else {
                    d.push_related(
                        crate::Related {
                            span: d.span,
                            message,
                        },
                        crate::NoteDetail {
                            evidence,
                            ..Default::default()
                        },
                    );
                }
            }
            for (note, info) in d.related.into_iter().zip(d.note_details) {
                if details.insert((i, note.span, note.message.clone())) {
                    first.push_related(note, info);
                }
            }
        } else {
            let i = errors.len();
            seen.insert((d.code, d.span), i);
            details.extend(d.related.iter().map(|n| (i, n.span, n.message.clone())));
            errors.push(d);
        }
    }
    errors
}
