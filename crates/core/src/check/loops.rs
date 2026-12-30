//! Check each reachable rank with exact incoming facts, but keep just one
//! copy of the body in KIR. The cursor walks normalized runs at runtime.
use super::*;
use std::collections::BTreeSet;

// Walk backwards: a declaration hides only assignments that follow it.
// Nested binders and branch-local declarations never escape their blocks.
pub(super) fn outer_writes<'a>(body: &[Stmt<'a>]) -> BTreeSet<&'a str> {
    assigned(body, Writes::All)
}

// For recovery an identity assignment leaves a known payload intact.
// Actual loop parameters must still include that slot for KIR and budgets.
pub(super) fn changes<'a>(body: &[Stmt<'a>], checker: &Checker<'a>) -> BTreeSet<&'a str> {
    assigned(body, Writes::Possible(checker))
}

pub(super) fn arm_changes<'a>(arms: &[Arm<'a>], checker: &Checker<'a>) -> BTreeSet<&'a str> {
    let mut changes = BTreeSet::new();
    for arm in arms {
        let take = arm
            .condition
            .as_ref()
            .map_or(Some(true), |e| checker.known_guards.get(&e.span).copied());
        if take != Some(false) {
            changes.extend(assigned(&arm.body, Writes::Possible(checker)));
        }
        if take == Some(true) {
            break;
        }
    }
    changes
}

// The shared rank counter decreases once per explicit transfer, including
// nested transfers. Comparing against the entry count excludes visits from
// previous invocations without storing a separate trace for every rank.
pub(super) fn reached<'a>(
    body: &[Stmt<'a>],
    checker: &Checker<'a>,
    entry: usize,
) -> BTreeSet<&'a str> {
    assigned(body, Writes::Reached(&checker.reached_writes, entry))
}

#[derive(Clone, Copy)]
enum Writes<'c, 'a> {
    All,
    Possible(&'c Checker<'a>),
    Reached(&'c HashMap<Span, usize>, usize),
}

fn assigned<'a>(body: &[Stmt<'a>], mode: Writes<'_, 'a>) -> BTreeSet<&'a str> {
    let mut writes = BTreeSet::new();
    for stmt in body.iter().rev() {
        match stmt {
            Stmt::Set(
                name,
                None,
                Expr {
                    node: Node::Read(src),
                    ..
                },
            ) if !matches!(mode, Writes::All) && name.0 == src.0 => {}
            Stmt::Set(name, ..) => {
                if let Writes::Reached(visits, entry) = mode {
                    if visits.get(&name.1).is_none_or(|rank| *rank >= entry) {
                        continue;
                    }
                }
                writes.insert(name.0);
            }
            Stmt::Update(name, ..) => {
                if let Writes::Reached(visits, entry) = mode {
                    if visits.get(&name.1).is_none_or(|rank| *rank >= entry) {
                        continue;
                    }
                }
                writes.insert(name.0);
            }
            Stmt::Bind(_, name, ..) => {
                writes.remove(name.0);
            }
            Stmt::If(_, arms) => {
                if let Writes::Possible(checker) = mode {
                    writes.extend(arm_changes(arms, checker));
                } else {
                    for arm in arms {
                        writes.extend(assigned(&arm.body, mode));
                    }
                }
            }
            Stmt::For(at, name, _, body) => {
                if matches!(mode, Writes::Possible(c) if c.empty_loops.contains(at)) {
                    continue;
                }
                let mut nested = assigned(body, mode);
                nested.remove(name.0);
                writes.extend(nested);
            }
            Stmt::Call(..) | Stmt::Return(..) => {}
        }
    }
    writes
}

fn edge(target: Reg, args: Vec<Reg>) -> Edge {
    Edge { target, args }
}

fn binder<'a>(name: Name<'a>, domain: Option<Domain<'a>>, id: Option<Reg>) -> Local<'a> {
    Local {
        span: name.1,
        mutable: Some(false),
        value: id.map(|id| Candidate {
            id,
            width: domain.as_ref().and_then(|d| d.width),
            name: domain.as_ref().and_then(|d| d.name),
            knowledge: Knowledge::Flow,
            pending: false,
        }),
        domain,
    }
}

// No assignments, calls producing values, pending corrections or arithmetic.
// Each reachable rank has the same typing obligations and no outgoing writes.
// Print effects still execute once per rank in both engines.
pub(super) fn output_only(body: &[Stmt]) -> bool {
    body.iter().all(|s| {
        matches!(s, Stmt::Call(Name("print", _), args)
        if args.iter().all(|a| matches!(a.node, Node::Read(_) | Node::Lit(_))))
    })
}

impl<'a> Checker<'a> {
    pub(super) fn loop_step(&mut self) -> bool {
        if let Some(at) = self.loop_site {
            if self.loop_work == 0 {
                self.budget.exhausted.get_or_insert(at);
                return false;
            }
            self.loop_work -= 1;
        }
        true
    }

    fn rewind(&mut self, pos: usize) {
        self.program.0.truncate(pos);
        self.facts.truncate(pos);
    }

    fn loop_slots(&self, name: Name<'a>, body: &[Stmt<'a>]) -> Vec<&'a str> {
        let mut writes = outer_writes(body);
        writes.remove(name.0);
        // Use the nearest binding. Unchanged values are ordinary live-ins,
        // not writes to invalidate when the loop occurs in an uncertain arm.
        writes
            .into_iter()
            .filter(|key| {
                self.locals
                    .get(key)
                    .is_some_and(|s| s.mutable == Some(true))
            })
            .collect()
    }

    // Give each destination its own identity even if two inputs currently
    // share a register. They can diverge after the first iteration.
    fn loop_params(
        &mut self,
        at: Span,
        slots: &[&str],
        inputs: &[Option<Candidate<'a>>],
    ) -> Result<Vec<Reg>> {
        let mut params = vec![];
        for (&key, input) in slots.iter().zip(inputs) {
            let fact = input.map(|v| self.fact(v.id).clone());
            let domain = input.and_then(|v| self.aggregate_domains.get(&v.id).cloned());
            let id = self.push(at, Inst::Param, fact)?;
            if let Some(domain) = domain {
                self.aggregate_domains.insert(id, domain);
            }
            if let Some(v) = &mut self.locals.get_mut(key).unwrap().value {
                v.id = id;
            }
            params.push(id);
        }
        Ok(params)
    }

    pub(super) fn integer_loop(
        &mut self,
        at: Span,
        name: Name<'a>,
        ty: Option<&TypeExpr<'a>>,
        body: &[Stmt<'a>],
    ) -> Result<()> {
        // A one-sided integer range on an infinite supported base
        // (all or cofinite) is still infinite. On a bounded base, the
        // same syntax may be finite and remains a feature gap.
        let mut deferred = false;
        let d = match ty.map(|t| t.0.as_slice()) {
            Some(
                [
                    TypePart::Atom(
                        base,
                        Some(Constraint::Extended {
                            base: kind,
                            unbounded,
                            at: token,
                            ..
                        }),
                    ),
                ],
            ) => {
                match resolve(&self.types, *base) {
                    Ok(Some(d)) if d.ty == *kind => {
                        if d.ty != Type::Int
                            || !unbounded
                            || d.bounds.as_deref().is_some_and(|s| !s.inverted())
                        {
                            self.unsupported(*token, "extended range");
                            deferred = true;
                        }
                        Some(d)
                    }
                    // Ordinary resolution records unknown names and incompatible
                    // constraints without skipping the rest of the body.
                    _ => ty.and_then(|t| self.domain(t)),
                }
            }
            _ => ty.and_then(|t| self.domain(t)),
        };
        let mut empty = false;
        let mut eligibility_limit = None;
        if let Some(domain) = d.as_ref().filter(|_| !deferred) {
            let plain_integer = domain.ty == Type::Int
                && domain.integer.is_none()
                && !domain.stages.has_predicates()
                && !domain
                    .stages
                    .ordered(at, &mut self.budget)?
                    .iter()
                    .any(|stage| matches!(stage, domains::ValidationStage::Set(..)));
            if let Some(set) = domain
                .bounds
                .as_deref()
                .filter(|s| plain_integer && !s.inverted())
            {
                self.budget.charge_domain(set.cost(), at)?;
                if set.minimum().is_some() {
                    let site = self.loop_site.replace(at);
                    let result = self.finite_loop(at, name, domain, set, body);
                    self.loop_site = site;
                    return result;
                }
                if self.symbolic {
                    self.empty_loops.insert(at);
                }
                empty = true;
            } else {
                let functions = self.predicate_functions.clone();
                let mut trial_budget = self.budget.clone();
                match domains::finite::values(domain, &functions, at, &mut trial_budget, true) {
                    Ok(Some(values)) if !values.is_empty() => {
                        self.budget = trial_budget;
                        let site = self.loop_site.replace(at);
                        let result = self.finite_values_loop(at, name, domain, &values, body);
                        self.loop_site = site;
                        return result;
                    }
                    Ok(Some(_)) => {
                        self.budget = trial_budget;
                        self.empty_loops.insert(at);
                        empty = true;
                    }
                    Ok(None) => self.errors.push(at.error(
                        if domains::finite::missing_finite_evidence(domain) {
                            DiagnosticCode::MissingEvidence
                        } else {
                            DiagnosticCode::InvalidDomain
                        },
                        "iteration requires a proven finite domain",
                    )),
                    Err(error) if error.code == "ResourceLimit" => {
                        eligibility_limit = Some(error);
                    }
                    Err(error) => self.errors.push(error),
                }
            }
        }

        // Even an empty domain requires structural and closed checks. The
        // typed placeholder cannot justify a flow-dependent diagnostic.
        let pos = self.facts.len();
        let mut outer = std::mem::take(&mut self.locals);
        let skipped = self.skipped;
        let terminated = self.terminated;
        let before = self.errors.len();
        if self.fork(at, &outer) {
            self.skipped = true;
            // Domain eligibility is independent of the binder's base
            // type and nominal identity. Keep both for structural errors.
            let id = d
                .as_ref()
                .map(|domain| {
                    let placeholder = Self::placeholder(domain);
                    self.constant(name.1, placeholder)
                })
                .transpose()?;
            let slots = if empty {
                vec![]
            } else {
                self.loop_slots(name, body)
            };
            let inputs = slots
                .iter()
                .map(|key| outer.get(key).unwrap().value)
                .collect::<Vec<_>>();
            let params = self.loop_params(at, &slots, &inputs)?;
            self.block(Some((name, binder(name, d, id))), body);
            // An unresolved loop may run more than once. Only an unchanged,
            // still known parameter proves that the entry fact survives.
            for (key, param) in slots.iter().zip(params) {
                let output = self.locals.get(key).unwrap().value;
                if !output.is_some_and(|v| v.id == param && v.knowledge != Knowledge::TypeOnly) {
                    outer.get_mut(key).unwrap().forget_payload();
                }
            }
        }
        self.locals = outer;
        self.skipped = skipped;
        self.terminated = terminated;
        self.rewind(pos);
        if let Some(limit) = eligibility_limit {
            if self.errors.len() == before {
                self.budget.exhausted.get_or_insert(at);
                self.errors.push(limit);
            }
        }
        Ok(())
    }

    fn finite_loop(
        &mut self,
        at: Span,
        name: Name<'a>,
        d: &Domain<'a>,
        set: &IntegerSet,
        body: &[Stmt<'a>],
    ) -> Result<()> {
        let slots = self.loop_slots(name, body);
        let carried = |scope: &Scopes<'a>| {
            slots
                .iter()
                .map(|key| scope.get(key).unwrap().value)
                .collect::<Vec<_>>()
        };
        let first = set.minimum().unwrap();
        let maximum = set.maximum().unwrap();
        let start = self.constant(at, Value::Int(first.clone()))?;
        let header = self.facts.len() + 1;
        let mut args = vec![start];
        let inputs = carried(&self.locals);
        args.extend(inputs.iter().flatten().map(|v| v.id));
        self.mark(at, Inst::Jump(edge(header, args)));
        self.mark(at, Inst::Block);
        let cursor = self.push(name.1, Inst::Param, Some(Value::Int(first.clone())))?;
        // A failed prerequisite can leave one slot without a value.
        // Keep its absence local to that slot while checking later ranks.
        // Such a program already has a diagnostic and cannot reach lowering.
        let params = self.loop_params(at, &slots, &inputs)?;
        let pos = self.facts.len();
        let skipped_on_entry = self.skipped;
        let summarize = skipped_on_entry || output_only(body);
        let before = self.errors.len();
        let entry = self.ranks;
        let mut rank = 0;
        'runs: for (lo, hi) in set.runs() {
            let mut n = lo.clone();
            loop {
                if !summarize {
                    if self.ranks == 0 {
                        self.budget.exhausted.get_or_insert(at);
                        return Err(at.limit());
                    }
                    self.ranks -= 1;
                }
                self.budget.charge_domain(1 + slots.len(), at)?;
                // The initial parameter was charged when it was emitted.
                if &n != first {
                    let next = Value::Int(n.clone());
                    self.charge_fact(name.1, Some(&next))?;
                    self.facts[cursor] = Some(next);
                }
                self.rank_path.push(rank);
                self.block(
                    Some((name, binder(name, Some(d.clone()), Some(cursor)))),
                    body,
                );
                for error in &mut self.errors[before..] {
                    error.set_ranks(&self.rank_path);
                }
                self.rank_path.pop();
                rank += 1;
                if self.budget.exhausted.is_some() || self.errors.len() != before {
                    // The failed transfer has no final state. Invalidate
                    // only destinations this loop could have written.
                    let changed = if summarize {
                        changes(body, self)
                    } else {
                        reached(body, self, entry)
                    };
                    for key in &slots {
                        if changed.contains(key) {
                            self.locals.get_mut(key).unwrap().forget_payload();
                        }
                    }
                    return Ok(());
                }
                if self.module && self.terminated {
                    return Ok(());
                }
                if !skipped_on_entry && self.skipped {
                    // A definite return has no back edge. Structural and
                    // closed checks have already visited the entire body.
                    return Ok(());
                }
                if summarize || n == maximum {
                    break 'runs;
                }
                // Stage simultaneously, including swaps and repeated arguments.
                // Rebuild the same instructions with the next rank's facts.
                let facts = carried(&self.locals)
                    .into_iter()
                    .map(|value| value.map(|v| self.fact(v.id).clone()))
                    .collect::<Vec<_>>();
                for fact in &facts {
                    self.charge_fact(at, fact.as_ref())?;
                }
                self.rewind(pos);
                for ((key, &id), fact) in slots.iter().zip(&params).zip(facts) {
                    self.facts[id] = fact;
                    if let Some(v) = &mut self.locals.get_mut(key).unwrap().value {
                        v.id = id;
                    }
                }
                if n == hi {
                    break;
                }
                n += 1u8;
            }
        }
        let outputs = carried(&self.locals);
        if skipped_on_entry {
            // Restore each unchanged input independently. A missing output
            // in another slot prevents lowering but cannot obscure this fact.
            for (((key, id), input), output) in slots.iter().zip(params).zip(inputs).zip(&outputs) {
                if output.is_some_and(|v| v.id == id && v.knowledge != Knowledge::TypeOnly) {
                    self.locals.get_mut(key).unwrap().value = input;
                }
            }
        }
        let Some(values) = outputs.into_iter().collect::<Option<Vec<_>>>() else {
            return Ok(());
        };
        self.latch(at, header, cursor, set, &values)
    }

    pub(super) fn emit_value(&mut self, at: Span, value: &Value) -> Result<Reg> {
        match value {
            Value::Array(ty, elements) => {
                let elements = elements
                    .iter()
                    .map(|value| self.emit_value(at, value))
                    .collect::<Result<Vec<_>>>()?;
                self.push(at, Inst::Array { ty: *ty, elements }, Some(value.clone()))
            }
            Value::Record(owner, fields) => {
                let parts = fields
                    .iter()
                    .map(|value| self.emit_value(at, value))
                    .collect::<Result<Vec<_>>>()?;
                self.push(
                    at,
                    Inst::Record {
                        owner: *owner,
                        fields: parts,
                        layout: fields.iter().map(Value::ty).collect(),
                    },
                    Some(value.clone()),
                )
            }
            _ => self.constant(at, value.clone()),
        }
    }

    fn finite_values_loop(
        &mut self,
        at: Span,
        name: Name<'a>,
        d: &Domain<'a>,
        values: &[Value],
        body: &[Stmt<'a>],
    ) -> Result<()> {
        let slots = self.loop_slots(name, body);
        let carried = |scope: &Scopes<'a>| {
            slots
                .iter()
                .map(|key| scope.get(key).unwrap().value)
                .collect::<Vec<_>>()
        };
        let elements = values
            .iter()
            .map(|value| self.emit_value(at, value))
            .collect::<Result<Vec<_>>>()?;
        let catalog_type = ArrayType::of(d.ty);
        let catalog_fact = Value::Array(catalog_type, values.to_vec().into());
        let catalog = self.push(
            at,
            Inst::Array {
                ty: catalog_type,
                elements,
            },
            Some(catalog_fact.clone()),
        )?;
        let zero = self.constant(at, Value::Int(BigInt::ZERO))?;
        let first = self.apply(at, Op::Index, vec![catalog, zero])?;
        let header = self.facts.len() + 1;
        let inputs = carried(&self.locals);
        let mut args = vec![zero, catalog, first];
        args.extend(inputs.iter().flatten().map(|v| v.id));
        self.mark(at, Inst::Jump(edge(header, args)));
        self.mark(at, Inst::Block);
        let cursor = self.push(at, Inst::Param, Some(Value::Int(BigInt::ZERO)))?;
        let choices = self.push(at, Inst::Param, Some(catalog_fact))?;
        let member = self.push(name.1, Inst::Param, Some(values[0].clone()))?;
        if matches!(d.ty, Type::Array(_) | Type::Record(_)) {
            self.aggregate_domains.insert(member, d.clone());
        }
        let params = self.loop_params(at, &slots, &inputs)?;
        let pos = self.facts.len();
        let skipped_on_entry = self.skipped;
        let summarize = skipped_on_entry || output_only(body);
        let before = self.errors.len();
        let entry = self.ranks;
        for (rank, value) in values.iter().enumerate() {
            if !summarize {
                if self.ranks == 0 {
                    self.budget.exhausted.get_or_insert(at);
                    return Err(at.limit());
                }
                self.ranks -= 1;
            }
            self.budget.charge_domain(1 + slots.len(), at)?;
            if rank != 0 {
                self.charge_fact(name.1, Some(value))?;
                self.facts[member] = Some(value.clone());
                self.facts[cursor] = Some(Value::Int(rank.into()));
            }
            self.rank_path.push(rank as u32);
            self.block(
                Some((name, binder(name, Some(d.clone()), Some(member)))),
                body,
            );
            for error in &mut self.errors[before..] {
                error.set_ranks(&self.rank_path);
            }
            self.rank_path.pop();
            if self.budget.exhausted.is_some() || self.errors.len() != before {
                let changed = if summarize {
                    changes(body, self)
                } else {
                    reached(body, self, entry)
                };
                for key in &slots {
                    if changed.contains(key) {
                        self.locals.get_mut(key).unwrap().forget_payload();
                    }
                }
                return Ok(());
            }
            if self.module && self.terminated {
                return Ok(());
            }
            if !skipped_on_entry && self.skipped {
                return Ok(());
            }
            if summarize || rank + 1 == values.len() {
                break;
            }
            let facts = carried(&self.locals)
                .into_iter()
                .map(|value| value.map(|v| self.fact(v.id).clone()))
                .collect::<Vec<_>>();
            for fact in &facts {
                self.charge_fact(at, fact.as_ref())?;
            }
            self.rewind(pos);
            for ((key, &id), fact) in slots.iter().zip(&params).zip(facts) {
                self.facts[id] = fact;
                if let Some(v) = &mut self.locals.get_mut(key).unwrap().value {
                    v.id = id;
                }
            }
        }
        let outputs = carried(&self.locals);
        if skipped_on_entry {
            for (((key, id), input), output) in slots.iter().zip(params).zip(inputs).zip(&outputs) {
                if output.is_some_and(|v| v.id == id && v.knowledge != Knowledge::TypeOnly) {
                    self.locals.get_mut(key).unwrap().value = input;
                }
            }
        }
        let Some(outputs) = outputs.into_iter().collect::<Option<Vec<_>>>() else {
            return Ok(());
        };
        let last = self.constant(at, Value::Int((values.len() - 1).into()))?;
        let done = self.apply(at, Op::Eq, vec![cursor, last])?;
        let exit_branch = self.mark(at, Inst::Branch(done, edge(0, vec![]), edge(0, vec![])));
        let advance = self.mark(at, Inst::Block);
        let mut single_advance = None;
        if values.len() > 1 {
            // The advance block is unreachable for the last compile-time
            // fact, but the checker still evaluates each instruction here.
            self.facts[cursor] = Some(Value::Int(BigInt::ZERO));
            let one = self.constant(at, Value::Int(1.into()))?;
            let next_rank = self.apply(at, Op::Add, vec![cursor, one])?;
            let next_value = self.apply(at, Op::Index, vec![choices, next_rank])?;
            let mut args = vec![next_rank, choices, next_value];
            args.extend(outputs.iter().map(|v| v.id));
            self.mark(at, Inst::Jump(edge(header, args)));
        } else {
            single_advance = Some(self.mark(at, Inst::Jump(edge(0, vec![]))));
        }
        let exit = self.mark(at, Inst::Block);
        if let Some(jump) = single_advance {
            self.program.0[jump].inst = Inst::Jump(edge(exit, vec![]));
        }
        self.program.0[exit_branch].inst =
            Inst::Branch(done, edge(exit, vec![]), edge(advance, vec![]));
        Ok(())
    }

    fn latch(
        &mut self,
        at: Span,
        header: Reg,
        cursor: Reg,
        set: &IntegerSet,
        values: &[Candidate<'a>],
    ) -> Result<()> {
        // Exit directly after the last rank. At a gap jump straight to the
        // following run, regardless of the number of absent integers.
        let back = |next| {
            edge(
                header,
                std::iter::once(next)
                    .chain(values.iter().map(|v| v.id))
                    .collect(),
            )
        };
        let last = self.constant(at, Value::Int(set.maximum().unwrap()))?;
        let done = self.apply(at, Op::Eq, vec![cursor, last])?;
        let end = self.mark(at, Inst::Branch(done, edge(0, vec![]), edge(0, vec![])));
        let advance = self.mark(at, Inst::Block);
        for ((_, hi), (lo, _)) in set.runs().zip(set.runs().skip(1)) {
            self.budget.charge_domain(1 + values.len(), at)?;
            let boundary = self.constant(at, Value::Int(hi))?;
            let test = self.apply(at, Op::Eq, vec![cursor, boundary])?;
            let next = self.constant(at, Value::Int(lo.clone()))?;
            let fallthrough = self.facts.len() + 1;
            self.mark(
                at,
                Inst::Branch(test, back(next), edge(fallthrough, vec![])),
            );
            self.mark(at, Inst::Block);
        }
        let one = self.constant(at, Value::Int(1.into()))?;
        let next = self.apply(at, Op::Add, vec![cursor, one])?;
        self.mark(at, Inst::Jump(back(next)));
        let exit = self.mark(at, Inst::Block);
        self.program.0[end].inst = Inst::Branch(done, edge(exit, vec![]), edge(advance, vec![]));
        Ok(())
    }
}
