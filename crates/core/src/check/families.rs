//! Runtime family routing keeps the original candidate until a member accepts it.
//! A branch evaluates only the selected member action, and the destination
//! receives the selected value after its final family check.
use super::*;

#[derive(Clone)]
struct FamilyRange {
    lo: Option<BigInt>,
    hi: Option<BigInt>,
}

impl FamilyRange {
    fn unknown() -> Self {
        Self { lo: None, hi: None }
    }

    fn from_domain(domain: &Domain<'_>) -> Self {
        Self {
            lo: domain
                .bounds
                .as_ref()
                .and_then(|set| set.minimum().cloned()),
            hi: domain.bounds.as_ref().and_then(|set| set.maximum()),
        }
    }

    fn less_than(&self, bound: &BigInt) -> Option<Self> {
        if self.lo.as_ref().is_some_and(|lo| lo >= bound) {
            return None;
        }
        let hi = bound - 1u8;
        Some(Self {
            lo: self.lo.clone(),
            hi: Some(
                self.hi
                    .as_ref()
                    .map_or(hi.clone(), |old| old.min(&hi).clone()),
            ),
        })
    }

    fn greater_than(&self, bound: &BigInt) -> Option<Self> {
        if self.hi.as_ref().is_some_and(|hi| hi <= bound) {
            return None;
        }
        let lo = bound + 1u8;
        Some(Self {
            lo: Some(
                self.lo
                    .as_ref()
                    .map_or(lo.clone(), |old| old.max(&lo).clone()),
            ),
            hi: self.hi.clone(),
        })
    }

    fn add(&self, other: &Self) -> Self {
        Self {
            lo: self.lo.as_ref().zip(other.lo.as_ref()).map(|(a, b)| a + b),
            hi: self.hi.as_ref().zip(other.hi.as_ref()).map(|(a, b)| a + b),
        }
    }

    fn sub(&self, other: &Self) -> Self {
        Self {
            lo: self.lo.as_ref().zip(other.hi.as_ref()).map(|(a, b)| a - b),
            hi: self.hi.as_ref().zip(other.lo.as_ref()).map(|(a, b)| a - b),
        }
    }

    fn neg(&self) -> Self {
        Self {
            lo: self.hi.as_ref().map(|n| -n),
            hi: self.lo.as_ref().map(|n| -n),
        }
    }

    fn mul(&self, other: &Self) -> Self {
        let (Some(a), Some(b), Some(c), Some(d)) = (&self.lo, &self.hi, &other.lo, &other.hi)
        else {
            return Self::unknown();
        };
        let values = [a * c, a * d, b * c, b * d];
        Self {
            lo: values.iter().min().cloned(),
            hi: values.iter().max().cloned(),
        }
    }

    fn hull(&self, other: &Self) -> Self {
        Self {
            lo: self
                .lo
                .as_ref()
                .zip(other.lo.as_ref())
                .map(|(a, b)| a.min(b).clone()),
            hi: self
                .hi
                .as_ref()
                .zip(other.hi.as_ref())
                .map(|(a, b)| a.max(b).clone()),
        }
    }
}

impl<'a> Checker<'a> {
    // Keep a small exact image when the KIR proves one. An interval hull loses
    // holes in a draw such as 10|30, which matter to custom corrections.
    fn family_values(
        &mut self,
        id: Reg,
        origin: Reg,
        member: &Domain<'a>,
        depth: usize,
    ) -> Result<Option<Vec<BigInt>>> {
        const MAX_VALUES: usize = 256;
        if depth > 256 {
            return Err(self.program.0[id].span.limit());
        }
        self.budget.charge_domain(1, self.program.0[id].span)?;
        if let Some(Value::Int(value)) = self.closed_value(id) {
            return Ok(Some(vec![value]));
        }
        let enumerate = |set: &IntegerSet| -> Option<Vec<BigInt>> {
            let size = usize::try_from(set.cardinality()?).ok()?;
            if size > MAX_VALUES {
                return None;
            }
            (0..size)
                .map(|rank| set.select(&BigInt::from(rank)).ok())
                .collect()
        };
        if id == origin {
            if member.stages.has_predicates() {
                return Ok(domains::finite::values(
                    member,
                    &self.predicate_functions,
                    self.program.0[id].span,
                    &mut self.budget,
                    true,
                )?
                .filter(|values| values.len() <= MAX_VALUES)
                .and_then(|values| {
                    values
                        .into_iter()
                        .map(|value| match value {
                            Value::Int(value) => Some(value),
                            _ => None,
                        })
                        .collect::<Option<Vec<_>>>()
                }));
            }
            return Ok(member.bounds.as_deref().and_then(enumerate));
        }
        let result = match &self.program.0[id].inst {
            Inst::Draw(Population::Int(set)) => enumerate(set),
            Inst::Param => self
                .locals
                .0
                .iter()
                .flat_map(|frame| frame.values())
                .find(|local| local.value.is_some_and(|value| value.id == id))
                .and_then(|local| local.domain.as_ref())
                .and_then(|domain| domain.bounds.as_deref())
                .and_then(enumerate),
            Inst::Call { function, .. } => self
                .call_sigs
                .values()
                .find(|sig| sig.index == *function)
                .and_then(|sig| sig.result.as_ref())
                .and_then(|domain| domain.bounds.as_deref())
                .and_then(enumerate),
            Inst::Apply(op, args) => {
                let op = *op;
                let args = args.clone();
                if op == Op::Choose {
                    let yes = self.family_values(args[1], origin, member, depth + 1)?;
                    let no = self.family_values(args[2], origin, member, depth + 1)?;
                    yes.zip(no)
                        .map(|(mut yes, no)| {
                            yes.extend(no);
                            yes.sort();
                            yes.dedup();
                            yes
                        })
                        .filter(|values| values.len() <= MAX_VALUES)
                } else if matches!(
                    op,
                    Op::Neg | Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem
                ) {
                    let left = self.family_values(args[0], origin, member, depth + 1)?;
                    let right = if args.len() == 2 {
                        self.family_values(args[1], origin, member, depth + 1)?
                    } else {
                        Some(vec![BigInt::ZERO])
                    };
                    left.zip(right).and_then(|(left, right)| {
                        if left.len().saturating_mul(right.len()) > MAX_VALUES {
                            return None;
                        }
                        let mut values = Vec::new();
                        for a in &left {
                            for b in &right {
                                let operands = if op == Op::Neg {
                                    vec![Value::Int(a.clone())]
                                } else {
                                    vec![Value::Int(a.clone()), Value::Int(b.clone())]
                                };
                                let refs = operands.iter().collect::<Vec<_>>();
                                let Value::Int(value) = op.eval(&refs).ok()? else {
                                    return None;
                                };
                                values.push(value);
                            }
                        }
                        values.sort();
                        values.dedup();
                        Some(values)
                    })
                } else {
                    None
                }
            }
            _ => None,
        };
        Ok(result)
    }

    pub(super) fn family_tag(&self, family: &Domain<'a>, id: Reg) -> Option<usize> {
        let Value::Int(value) = self.closed_value(id)? else {
            return None;
        };
        family
            .family_members
            .as_ref()?
            .iter()
            .position(|(_, member)| {
                let mut budget = Budget::default();
                domains::finite::admits(
                    &Value::Int(value.clone()),
                    member,
                    &self.predicate_functions,
                    self.program.0[id].span,
                    &mut budget,
                )
                .ok()
                    == Some(Some(true))
            })
    }

    fn family_range(
        &mut self,
        id: Reg,
        origin: Reg,
        member: &Domain<'a>,
        depth: usize,
    ) -> Result<FamilyRange> {
        if depth > 256 {
            return Err(self.program.0[id].span.limit());
        }
        self.budget.charge_domain(1, self.program.0[id].span)?;
        if let Some(Value::Int(value)) = self.closed_value(id) {
            return Ok(FamilyRange {
                lo: Some(value.clone()),
                hi: Some(value),
            });
        }
        if id == origin {
            return Ok(FamilyRange::from_domain(member));
        }
        let range = match &self.program.0[id].inst {
            Inst::Const(Value::Int(value)) => FamilyRange {
                lo: Some(value.clone()),
                hi: Some(value.clone()),
            },
            Inst::Draw(Population::Int(set)) => FamilyRange {
                lo: set.minimum().cloned(),
                hi: set.maximum(),
            },
            Inst::Param => self
                .locals
                .0
                .iter()
                .flat_map(|frame| frame.values())
                .find(|local| local.value.is_some_and(|value| value.id == id))
                .and_then(|local| local.domain.as_ref())
                .map(FamilyRange::from_domain)
                .unwrap_or_else(FamilyRange::unknown),
            Inst::Call { function, .. } => self
                .call_sigs
                .values()
                .find(|sig| sig.index == *function)
                .and_then(|sig| sig.result.as_ref())
                .map(FamilyRange::from_domain)
                .unwrap_or_else(FamilyRange::unknown),
            Inst::Apply(op, args) => {
                let op = *op;
                let args = args.clone();
                let left = self.family_range(args[0], origin, member, depth + 1)?;
                match op {
                    Op::Neg => left.neg(),
                    Op::Add | Op::Sub | Op::Mul => {
                        let right = self.family_range(args[1], origin, member, depth + 1)?;
                        match op {
                            Op::Add => left.add(&right),
                            Op::Sub => left.sub(&right),
                            _ => left.mul(&right),
                        }
                    }
                    Op::Choose => {
                        let yes = self.family_range(args[1], origin, member, depth + 1)?;
                        let no = self.family_range(args[2], origin, member, depth + 1)?;
                        yes.hull(&no)
                    }
                    _ => FamilyRange::unknown(),
                }
            }
            _ => FamilyRange::unknown(),
        };
        Ok(range)
    }

    fn family_route_proven(
        &mut self,
        members: &[(Name<'a>, Domain<'a>)],
        index: usize,
        range: &FamilyRange,
        visited: &mut Vec<usize>,
        at: Span,
        refined: bool,
    ) -> Result<bool> {
        self.budget.charge_domain(1, at)?;
        if visited.contains(&index) {
            return Ok(false);
        }
        visited.push(index);
        let (_, member) = &members[index];
        let bounds = member.bounds.as_ref().unwrap();
        let lo = bounds.minimum();
        let hi = bounds.maximum();
        let under = lo.and_then(|lo| range.less_than(lo));
        let over = hi.as_ref().and_then(|hi| range.greater_than(hi));
        let mut proven = true;
        for (side, action) in [
            (
                under,
                member
                    .policy
                    .as_ref()
                    .and_then(|policy| policy.underflow.as_ref()),
            ),
            (
                over,
                member
                    .policy
                    .as_ref()
                    .and_then(|policy| policy.overflow.as_ref()),
            ),
        ] {
            if let Some(side) = side {
                match action {
                    Some((BoundaryAction::Evolve(target), _)) if !refined => {
                        let next = members.iter().position(|(name, _)| name.0 == target.0);
                        proven &= if let Some(next) = next {
                            self.family_route_proven(members, next, &side, visited, at, refined)?
                        } else {
                            false
                        };
                    }
                    Some((BoundaryAction::Builtin(kind), _)) if !refined => {
                        if member.stages.has_predicates()
                            || member.integer.is_some()
                            || member.stages.has_sets()
                            || !bounds.contiguous()
                        {
                            proven &= match (&side.lo, &side.hi) {
                                (Some(a), Some(b)) if a == b => {
                                    let lo = bounds.minimum().unwrap().clone();
                                    let hi = bounds.maximum().unwrap();
                                    let corrected = kind.op().eval(&[
                                        &Value::Int(a.clone()),
                                        &Value::Int(lo),
                                        &Value::Int(hi),
                                    ]);
                                    match corrected {
                                        Ok(value) => predicates::replacement_satisfies(
                                            &value,
                                            member,
                                            &self.predicate_functions,
                                            &mut self.budget,
                                        )?,
                                        Err(_) => false,
                                    }
                                }
                                _ => false,
                            };
                        }
                    }
                    Some((BoundaryAction::Respawn(expr), _)) if !refined => {
                        proven &= match &expr.node {
                            Node::Lit(Value::Int(value)) => predicates::replacement_satisfies(
                                &Value::Int(value.clone()),
                                member,
                                &self.predicate_functions,
                                &mut self.budget,
                            )?,
                            _ => false,
                        };
                    }
                    Some((BoundaryAction::Custom(expr), _)) if !refined => {
                        proven &= match (&side.lo, &side.hi) {
                            (Some(a), Some(b)) if a == b => {
                                let result = predicates::evaluate_closed_value(
                                    expr,
                                    &Value::Int(a.clone()),
                                    member,
                                    &self.predicate_functions,
                                    &mut self.budget,
                                )?;
                                match result {
                                    Some(value) => predicates::replacement_satisfies(
                                        &value,
                                        member,
                                        &self.predicate_functions,
                                        &mut self.budget,
                                    )?,
                                    None => false,
                                }
                            }
                            _ => false,
                        };
                    }
                    _ => proven = false,
                }
            }
        }
        // An interior gap is a strict failure even when neither endpoint
        // action applies. Check the whole possible interval, not its edges.
        let interior_lo = match (&range.lo, lo) {
            (Some(a), Some(b)) => Some(a.max(b).clone()),
            (Some(a), None) => Some(a.clone()),
            (None, Some(b)) => Some(b.clone()),
            (None, None) => None,
        };
        let interior_hi = match (&range.hi, &hi) {
            (Some(a), Some(b)) => Some(a.min(b).clone()),
            (Some(a), None) => Some(a.clone()),
            (None, Some(b)) => Some(b.clone()),
            (None, None) => None,
        };
        if let (Some(a), Some(b)) = (interior_lo, interior_hi) {
            if a <= b {
                if member.stages.has_predicates()
                    || member.integer.is_some()
                    || member.stages.has_sets()
                {
                    proven &= if a == b {
                        predicates::replacement_satisfies(
                            &Value::Int(a.clone()),
                            member,
                            &self.predicate_functions,
                            &mut self.budget,
                        )?
                    } else {
                        false
                    };
                }
                let interior = IntegerSet::from_intervals(vec![(a, b)]);
                let gap = interior.difference(bounds);
                self.budget.charge_domain(gap.cost(), at)?;
                proven &= gap.minimum().is_none();
            }
        } else {
            proven = false;
        }
        visited.pop();
        Ok(proven)
    }

    // An exact candidate can establish a final family predicate even when
    // the transition itself is dynamic. Follow only the selected actions and
    // keep the original candidate through evolve edges.
    fn family_final_value(
        &mut self,
        members: &[(Name<'a>, Domain<'a>)],
        mut index: usize,
        value: &BigInt,
        refined: bool,
    ) -> Result<Option<Value>> {
        let mut visited = vec![false; members.len()];
        loop {
            self.budget.charge_domain(1, members[index].0.1)?;
            if visited[index] {
                return Ok(None);
            }
            visited[index] = true;
            let member = &members[index].1;
            let candidate = Value::Int(value.clone());
            if predicates::replacement_satisfies(
                &candidate,
                member,
                &self.predicate_functions,
                &mut self.budget,
            )? {
                return Ok(Some(candidate));
            }
            let bounds = member.bounds.as_ref().unwrap();
            let action = if bounds.minimum().is_some_and(|lo| value < lo) {
                member.policy.as_ref().and_then(|p| p.underflow.as_ref())
            } else if bounds.maximum().is_some_and(|hi| value > &hi) {
                member.policy.as_ref().and_then(|p| p.overflow.as_ref())
            } else {
                None
            };
            if refined {
                return Ok(None);
            }
            match action.map(|(action, _)| action) {
                Some(BoundaryAction::Evolve(target)) => {
                    let Some(next) = members.iter().position(|(name, _)| name.0 == target.0) else {
                        return Ok(None);
                    };
                    index = next;
                }
                Some(BoundaryAction::Builtin(kind)) => {
                    let Some(corrected) = kind
                        .op()
                        .eval(&[
                            &candidate,
                            &Value::Int(bounds.minimum().unwrap().clone()),
                            &Value::Int(bounds.maximum().unwrap()),
                        ])
                        .ok()
                    else {
                        return Ok(None);
                    };
                    return Ok(predicates::replacement_satisfies(
                        &corrected,
                        member,
                        &self.predicate_functions,
                        &mut self.budget,
                    )?
                    .then_some(corrected));
                }
                Some(BoundaryAction::Respawn(expr)) => {
                    let Node::Lit(replacement @ Value::Int(_)) = &expr.node else {
                        return Ok(None);
                    };
                    return Ok(predicates::replacement_satisfies(
                        replacement,
                        member,
                        &self.predicate_functions,
                        &mut self.budget,
                    )?
                    .then(|| replacement.clone()));
                }
                Some(BoundaryAction::Custom(expr)) => {
                    let result = predicates::evaluate_closed_value(
                        expr,
                        &candidate,
                        member,
                        &self.predicate_functions,
                        &mut self.budget,
                    )?;
                    let Some(result) = result else {
                        return Ok(None);
                    };
                    return Ok(predicates::replacement_satisfies(
                        &result,
                        member,
                        &self.predicate_functions,
                        &mut self.budget,
                    )?
                    .then_some(result));
                }
                _ => return Ok(None),
            }
        }
    }

    pub(super) fn family_route_dynamic(
        &mut self,
        dest: Name<'a>,
        family: &Domain<'a>,
        candidate: Candidate<'a>,
        origin: Reg,
    ) -> Result<Candidate<'a>> {
        let members = family.family_members.as_ref().unwrap();
        let refined = family.family_root != family.name;
        let start = candidate
            .name
            .and_then(|name| members.iter().position(|(member, _)| member.0 == name))
            .or_else(|| self.family_tag(family, origin));
        let starts = if let Some(start) = start {
            vec![start]
        } else {
            (0..members.len()).collect()
        };
        for index in starts {
            let exact = self.family_values(candidate.id, origin, &members[index].1, 0)?;
            if family.stages.has_predicates() {
                let proven = if let Some(values) = &exact {
                    let mut all = true;
                    for value in values {
                        let final_value =
                            self.family_final_value(members, index, value, refined)?;
                        all &= match final_value {
                            Some(final_value) => predicates::replacement_satisfies(
                                &final_value,
                                family,
                                &self.predicate_functions,
                                &mut self.budget,
                            )?,
                            None => false,
                        };
                    }
                    all
                } else {
                    false
                };
                if !proven {
                    return Err(dest
                        .1
                        .error(
                            DiagnosticCode::MissingEvidence,
                            "cannot prove a dynamic family predicate after routing",
                        )
                        .in_flow(true));
                }
            }
            let ranges = if let Some(values) = exact {
                values
                    .into_iter()
                    .map(|value| FamilyRange {
                        lo: Some(value.clone()),
                        hi: Some(value),
                    })
                    .collect::<Vec<_>>()
            } else {
                vec![self.family_range(candidate.id, origin, &members[index].1, 0)?]
            };
            let mut proven = true;
            for range in &ranges {
                let refinement_proven = !refined
                    || match (&range.lo, &range.hi, &family.bounds) {
                        (Some(lo), Some(hi), Some(bounds)) => {
                            let possible =
                                IntegerSet::from_intervals(vec![(lo.clone(), hi.clone())]);
                            let outside = possible.difference(bounds);
                            self.budget.charge_domain(outside.cost(), dest.1)?;
                            outside.cardinality() == Some(BigInt::ZERO)
                        }
                        _ => false,
                    };
                proven &= refinement_proven
                    && self.family_route_proven(
                        members,
                        index,
                        range,
                        &mut Vec::new(),
                        dest.1,
                        refined,
                    )?;
            }
            if !proven {
                return Err(dest
                    .1
                    .error(
                        DiagnosticCode::MissingEvidence,
                        "cannot prove every family transition route is valid",
                    )
                    .in_flow(true));
            }
        }
        BranchRouter {
            c: self,
            dest,
            members,
            candidate,
            jumps: Vec::new(),
            refined,
        }
        .route(start, origin, family)
    }
}

// Custom corrections can fail or call a pure helper. Evaluate them only on
// the selected path; eager `Choose` operands would execute an inactive action.
struct BranchRouter<'c, 'a> {
    c: &'c mut Checker<'a>,
    dest: Name<'a>,
    members: &'c [(Name<'a>, Domain<'a>)],
    candidate: Candidate<'a>,
    jumps: Vec<usize>,
    refined: bool,
}

impl<'a> BranchRouter<'_, 'a> {
    fn succeed(&mut self, value: Reg) {
        let jump = self.c.mark(
            self.dest.1,
            Inst::Jump(Edge {
                target: 0,
                args: vec![value],
            }),
        );
        self.jumps.push(jump);
    }

    fn select(&mut self, condition: Reg) -> (usize, usize) {
        let branch = self.c.mark(
            self.dest.1,
            Inst::Branch(
                condition,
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
        let yes = self.c.mark(self.dest.1, Inst::Block);
        (branch, yes)
    }

    fn otherwise(&mut self, condition: Reg, branch: usize, yes: usize) {
        let no = self.c.mark(self.dest.1, Inst::Block);
        self.c.program.0[branch].inst = Inst::Branch(
            condition,
            Edge {
                target: yes,
                args: vec![],
            },
            Edge {
                target: no,
                args: vec![],
            },
        );
    }

    fn checked_result(&mut self, value: Reg, member: &Domain<'a>) -> Result<()> {
        let corrected = Candidate {
            id: value,
            name: None,
            pending: false,
            ..self.candidate
        };
        let valid = self
            .c
            .membership(self.dest.1, corrected, member.clone())?
            .id;
        let (branch, yes) = self.select(valid);
        self.succeed(value);
        self.otherwise(valid, branch, yes);
        self.c.mark(self.dest.1, Inst::Trap);
        Ok(())
    }

    fn action(
        &mut self,
        index: usize,
        action: Option<(BoundaryAction<'a>, Span)>,
        visited: &mut Vec<usize>,
    ) -> Result<()> {
        let member = self.members[index].1.clone();
        match action {
            Some((BoundaryAction::Evolve(target), _)) => {
                let next = self
                    .members
                    .iter()
                    .position(|(name, _)| name.0 == target.0)
                    .ok_or_else(|| {
                        target.1.error(
                            DiagnosticCode::InvalidPolicy,
                            "transition target is outside the family",
                        )
                    })?;
                self.member(next, visited)
            }
            Some((BoundaryAction::Builtin(kind), at)) => {
                let bounds = member.bounds.as_ref().unwrap();
                let lo = self
                    .c
                    .constant(at, Value::Int(bounds.minimum().unwrap().clone()))?;
                let hi = self.c.constant(at, Value::Int(bounds.maximum().unwrap()))?;
                let value = self
                    .c
                    .apply(at, kind.op(), vec![self.candidate.id, lo, hi])?;
                self.checked_result(value, &member)
            }
            Some((BoundaryAction::Respawn(expr), at)) => {
                let result = self
                    .c
                    .reset_expression(at, &expr, self.candidate, &member)?;
                self.checked_result(result.id, &member)
            }
            Some((BoundaryAction::Custom(expr), at)) => {
                let result = self
                    .c
                    .boundary_expression(at, &expr, self.candidate, &member)?;
                self.checked_result(result.id, &member)
            }
            _ => {
                self.c.mark(self.dest.1, Inst::Trap);
                Ok(())
            }
        }
    }

    fn member(&mut self, index: usize, visited: &mut Vec<usize>) -> Result<()> {
        self.c.budget.charge_domain(1, self.dest.1)?;
        if visited.contains(&index) {
            self.c.mark(self.dest.1, Inst::Trap);
            return Ok(());
        }
        visited.push(index);
        let member = self.members[index].1.clone();
        let raw = Candidate {
            name: None,
            pending: false,
            ..self.candidate
        };
        let fits = self.c.membership(self.dest.1, raw, member.clone())?.id;
        let (branch, yes) = self.select(fits);
        self.succeed(self.candidate.id);
        self.otherwise(fits, branch, yes);
        let bounds = member.bounds.as_ref().unwrap();
        if let Some(lo) = bounds.minimum() {
            let boundary = self.c.constant(self.dest.1, Value::Int(lo.clone()))?;
            let below = self
                .c
                .apply(self.dest.1, Op::Lt, vec![self.candidate.id, boundary])?;
            let (branch, yes) = self.select(below);
            self.action(
                index,
                if self.refined {
                    None
                } else {
                    member.policy.as_ref().and_then(|p| p.underflow.clone())
                },
                visited,
            )?;
            self.otherwise(below, branch, yes);
        }
        if let Some(hi) = bounds.maximum() {
            let boundary = self.c.constant(self.dest.1, Value::Int(hi))?;
            let above = self
                .c
                .apply(self.dest.1, Op::Gt, vec![self.candidate.id, boundary])?;
            let (branch, yes) = self.select(above);
            self.action(
                index,
                if self.refined {
                    None
                } else {
                    member.policy.as_ref().and_then(|p| p.overflow.clone())
                },
                visited,
            )?;
            self.otherwise(above, branch, yes);
        }
        // A hole inside the interval has neither directional action.
        self.c.mark(self.dest.1, Inst::Trap);
        visited.pop();
        Ok(())
    }

    fn route(
        mut self,
        start: Option<usize>,
        origin: Reg,
        family: &Domain<'a>,
    ) -> Result<Candidate<'a>> {
        if let Some(start) = start {
            self.member(start, &mut Vec::new())?;
        } else {
            for index in 0..self.members.len() {
                let member = self.members[index].1.clone();
                let origin_value = Candidate {
                    id: origin,
                    name: None,
                    ..self.candidate
                };
                let selected = self.c.membership(self.dest.1, origin_value, member)?.id;
                let (branch, yes) = self.select(selected);
                self.member(index, &mut Vec::new())?;
                self.otherwise(selected, branch, yes);
            }
            self.c.mark(self.dest.1, Inst::Trap);
        }
        let join = self.c.mark(self.dest.1, Inst::Block);
        for &jump in &self.jumps {
            let Inst::Jump(edge) = &mut self.c.program.0[jump].inst else {
                unreachable!()
            };
            edge.target = join;
        }
        let merged = self
            .c
            .push(self.dest.1, Inst::Param, Some(Value::Int(BigInt::ZERO)))?;
        let completed = Candidate {
            id: merged,
            name: None,
            pending: false,
            ..self.candidate
        };
        let valid = self
            .c
            .membership(self.dest.1, completed, family.clone())?
            .id;
        let (branch, yes) = self.select(valid);
        self.succeed(merged);
        self.otherwise(valid, branch, yes);
        self.c.mark(self.dest.1, Inst::Trap);
        let final_block = self.c.mark(self.dest.1, Inst::Block);
        let Inst::Jump(edge) = &mut self.c.program.0[*self.jumps.last().unwrap()].inst else {
            unreachable!()
        };
        edge.target = final_block;
        let id = self
            .c
            .push(self.dest.1, Inst::Param, Some(Value::Int(BigInt::ZERO)))?;
        Ok(Candidate {
            id,
            width: family.width,
            name: family.name,
            pending: false,
            knowledge: Knowledge::TypeOnly,
        })
    }
}
