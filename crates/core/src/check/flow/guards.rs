//! Split feasible outcomes without joining the other live bindings.
//! Only a direct read can narrow the stored value. A second draw and the
//! inverse of a computed expression never receive a guard witness.
use super::*;

fn binding<'a>(e: &Expr<'a>) -> Option<&'a str> {
    match e.node {
        Node::Read(name) => Some(name.0),
        _ => None,
    }
}

#[derive(Default)]
struct Test<'a> {
    yes: bool,
    no: bool,
    update: Option<(&'a str, Option<Fact>, Option<Fact>)>,
}

impl<'a> Test<'a> {
    fn known(value: bool) -> Self {
        Self {
            yes: value,
            no: !value,
            update: None,
        }
    }
    fn restrict(key: Option<&'a str>, input: &IntegerSet, target: &IntegerSet) -> Self {
        Self::partition(key, input, target, Fact::Int)
    }

    fn partition(
        key: Option<&'a str>,
        input: &IntegerSet,
        target: &IntegerSet,
        make: fn(Arc<IntegerSet>) -> Fact,
    ) -> Self {
        let yes = input.intersection(target);
        let no = input.difference(target);
        Self {
            yes: nonempty(&yes),
            no: nonempty(&no),
            update: key.map(|k| (k, Some(make(Arc::new(yes))), Some(make(Arc::new(no))))),
        }
    }
    fn both() -> Self {
        Self {
            yes: true,
            no: true,
            update: None,
        }
    }

    fn boolean(key: Option<&'a str>, when_true: bool, when_false: bool) -> Self {
        Self {
            yes: when_true || when_false,
            no: !when_true || !when_false,
            update: key.map(|k| {
                (
                    k,
                    Fact::truth(when_true, when_false),
                    Fact::truth(!when_true, !when_false),
                )
            }),
        }
    }

    fn require_proofs(
        mut self,
        key: Option<&'a str>,
        original: &Fact,
        required: &[Span],
        required_constraints: &[String],
        known: Option<bool>,
    ) -> Self {
        if required.is_empty() && required_constraints.is_empty()
            || !self.yes
            || original.proves(required, required_constraints)
        {
            return self;
        }
        if known == Some(false) {
            return Self::known(false);
        }
        let narrowed = self
            .update
            .take()
            .and_then(|(_, yes, _)| yes)
            .unwrap_or_else(|| original.clone())
            .with_witnesses(required, required_constraints);
        self.yes = true;
        self.no = known != Some(true);
        self.update = key.map(|name| (name, Some(narrowed), Some(original.clone())));
        self
    }
}

impl<'a> Flow<'_, 'a> {
    fn float_test(
        &mut self,
        at: Span,
        binding: Option<&'a str>,
        values: &IntegerSet,
        op: Op,
        point: crate::Binary64,
    ) -> Result<Test<'a>> {
        let target = floats::compared_to(op, point.get());
        self.cost(at, values.cost() + target.cost())?;
        Ok(Test::partition(binding, values, &target, floats::fact))
    }

    fn record_test(
        &mut self,
        at: Span,
        fact: &Fact,
        domain: &Domain<'a>,
        source: Option<&Domain<'a>>,
    ) -> Result<(bool, bool, Fact)> {
        match (fact, domain.ty) {
            (Fact::Record(parts), Type::Record(_)) => {
                let Some(fields) = domain.fields.as_ref() else {
                    return Ok((true, true, fact.clone()));
                };
                if parts.len() != fields.len() {
                    return Ok((false, true, fact.clone()));
                }
                let mut yes = true;
                let mut no = false;
                let mut narrowed = parts.clone();
                for (name, field) in fields.iter() {
                    let source_fields = source.and_then(|d| d.fields.as_ref());
                    let index = source_fields
                        .and_then(|fields| fields.iter().position(|(key, _)| key == name))
                        .unwrap_or_else(|| fields.iter().position(|(key, _)| key == name).unwrap());
                    let part = &parts[index];
                    let source_field = source_fields
                        .and_then(|fields| fields.get(index))
                        .map(|(_, d)| d);
                    let (inside, outside, refined) = if let Some(part) = part {
                        self.record_test(at, part, field, source_field)?
                    } else {
                        (true, true, self.declared(at, field))
                    };
                    yes &= inside;
                    no |= outside;
                    narrowed[index] = Some(refined);
                }
                Ok((yes, no, Fact::Record(narrowed)))
            }
            (Fact::Rational(source), Type::Rational) => {
                let Some(target) = &domain.rational else {
                    return Ok((true, false, fact.clone()));
                };
                self.cost(at, source.points.len() + target.points.len())?;
                let yes = source.combine(target, SetOp::Intersection);
                let no = source.combine(target, SetOp::Difference);
                Ok((!yes.empty(), !no.empty(), Fact::Rational(Arc::new(yes))))
            }
            (Fact::Int(source), Type::Int) => {
                let Some(target) = domain.bounds.as_ref() else {
                    return Ok((true, false, fact.clone()));
                };
                self.cost(at, source.cost() + target.cost())?;
                let intersection = source.intersection(target);
                Ok((
                    nonempty(&intersection),
                    nonempty(&source.difference(target)),
                    Fact::Int(Arc::new(intersection)),
                ))
            }
            (Fact::Char(source), Type::Char) => {
                let Some(target) = domain.bounds.as_ref() else {
                    return Ok((true, false, fact.clone()));
                };
                self.cost(at, source.cost() + target.cost())?;
                let intersection = source.intersection(target);
                Ok((
                    nonempty(&intersection),
                    nonempty(&source.difference(target)),
                    Fact::Char(Arc::new(intersection)),
                ))
            }
            (Fact::Exact(Value::Bool(_)) | Fact::Either, Type::Bool) => {
                Ok((true, false, fact.clone()))
            }
            (Fact::Exact(Value::Char(value)), Type::Char) => {
                let inside = domain
                    .bounds
                    .as_ref()
                    .is_none_or(|set| set.contains(&scalar_rank(*value)));
                Ok((inside, !inside, fact.clone()))
            }
            (Fact::Exact(Value::String(s)), Type::String) => {
                let inside = match domain
                    .text
                    .check(s, domain.name, "in", at, &mut self.c.budget)
                {
                    Ok(()) => true,
                    Err(error) if error.code == "ResourceLimit" => return Err(error),
                    Err(_) => false,
                };
                Ok((inside, !inside, fact.clone()))
            }
            (Fact::Empty, _) => Ok((false, false, fact.clone())),
            (Fact::Text(sites), Type::String) => {
                let rules = self.text_rules(sites, at)?;
                let disjoint = rules.disjoint(&domain.text, at, &mut self.c.budget)?;
                let implied = rules.implies(&domain.text, at, &mut self.c.budget)?;
                Ok((!disjoint, !implied, self.declared(at, domain)))
            }
            _ => Ok((true, true, self.declared(at, domain))),
        }
    }

    // A cofinite operand reaches arbitrarily far in both directions.
    // Equality can still exclude a constant or pin a direct read to it.
    fn open_comparison(
        &self,
        args: &[Expr<'a>],
        op: Op,
        a: &IntegerSet,
        b: &IntegerSet,
    ) -> Test<'a> {
        if !matches!(op, Op::Eq | Op::Ne) {
            return Test::both();
        }
        if !nonempty(&a.intersection(b)) {
            return Test::known(op == Op::Ne);
        }
        for (i, input, other) in [(0, a, b), (1, b, a)] {
            if other.contiguous()
                && other.minimum() == other.maximum().as_ref()
                && self.c.constants.contains(&args[1 - i].span)
            {
                let key = binding(&args[i]);
                return if op == Op::Eq {
                    Test::restrict(key, input, other)
                } else {
                    Test::restrict(key, input, &IntegerSet::all().difference(other))
                };
            }
        }
        Test::both()
    }

    fn rational_comparison(
        &mut self,
        at: Span,
        args: &[Expr<'a>],
        op: Op,
        a: &RationalSet,
        b: &RationalSet,
    ) -> Result<Test<'a>> {
        self.cost(at, a.points.len() + b.points.len())?;
        for (i, input, other) in [(0, a, b), (1, b, a)] {
            if let Some(bound) = other.singleton() {
                let condition = RationalSet::comparison(op, bound.clone(), i == 1);
                let yes = input.combine(&condition, SetOp::Intersection);
                let no = input.combine(&condition, SetOp::Difference);
                let key =
                    binding(&args[i]).filter(|_| self.c.constants.contains(&args[1 - i].span));
                return Ok(Test {
                    yes: !yes.empty(),
                    no: !no.empty(),
                    update: key.map(|k| {
                        (
                            k,
                            Some(Fact::Rational(Arc::new(yes))),
                            Some(Fact::Rational(Arc::new(no))),
                        )
                    }),
                });
            }
        }
        if !a.finite() || !b.finite() {
            return Ok(Test::both());
        }
        let (Some((alo, _)), Some((ahi, _)), Some((blo, _)), Some((bhi, _))) = (
            a.points.first_key_value(),
            a.points.last_key_value(),
            b.points.first_key_value(),
            b.points.last_key_value(),
        ) else {
            return Ok(Test::default());
        };
        // Both finite sets have multiple points here. Ordering depends only on
        // their extrema, and equality is possible exactly on the intersection.
        let (yes, no) = match op {
            Op::Eq => (!a.combine(b, SetOp::Intersection).empty(), true),
            Op::Ne => (true, !a.combine(b, SetOp::Intersection).empty()),
            Op::Lt => (alo < bhi, ahi >= blo),
            Op::Le => (alo <= bhi, ahi > blo),
            Op::Gt => (ahi > blo, alo <= bhi),
            Op::Ge => (ahi >= blo, alo < bhi),
            _ => unreachable!("comparison operator"),
        };
        Ok(Test {
            yes,
            no,
            update: None,
        })
    }

    fn text_test(
        &mut self,
        args: &[Expr<'a>],
        i: usize,
        op: Op,
        at: Span,
        sites: TextSites,
        value: Value,
    ) -> Result<Test<'a>> {
        let Value::String(s) = &value else {
            return Ok(Test::both());
        };
        if !matches!(op, Op::Eq | Op::Ne) || !self.c.constants.contains(&args[1 - i].span) {
            return Ok(Test::both());
        }
        self.cost(at, sites.len())?;
        for (site, positive) in sites.iter() {
            let check = self.witnesses[site].check(s, None, "==", at, &mut self.c.budget);
            let matches = match check {
                Err(e) if e.code == "ResourceLimit" => return Err(e),
                result => result.is_ok(),
            };
            if matches != *positive {
                return Ok(Test::known(op == Op::Ne));
            }
        }
        let Some(key) = binding(&args[i]) else {
            return Ok(Test::both());
        };
        self.witnesses
            .entry(at.0)
            .or_insert_with(|| text::TextRules::literal(s));
        let mut other = sites;
        Arc::make_mut(&mut other).push((at.0, false));
        let mut yes = Some(Fact::Exact(value));
        let mut no = Some(Fact::Text(other));
        if op == Op::Ne {
            std::mem::swap(&mut yes, &mut no);
        }
        Ok(Test {
            update: Some((key, yes, no)),
            ..Test::both()
        })
    }

    // Keep surviving frames, including the refinements made by
    // short-circuiting. A Boolean value stays paired with its witnesses.
    pub(super) fn boolean_values(&mut self, e: &Expr<'a>, paths: &mut Paths<'a>) -> Result<Values> {
        let (mut yes, no, unknown) = self.split(e, std::mem::take(paths))?;
        if yes.len() + no.len() + unknown.len() > MAX_PATHS {
            return Err(e.span.error(
                DiagnosticCode::ResourceLimit,
                "Boolean evaluation exceeded 4096 alternatives",
            ));
        }
        let mut result = vec![Some(Fact::Exact(Value::Bool(true))); yes.len()];
        result.resize(yes.len() + no.len(), Some(Fact::Exact(Value::Bool(false))));
        result.resize(result.len() + unknown.len(), None);
        yes.extend(no);
        yes.extend(unknown);
        *paths = yes;
        Ok(result)
    }

    // A failed prerequisite is neither true nor false. Preserve that
    // alternative for independent diagnostics without selecting an arm.
    pub(super) fn split(
        &mut self,
        e: &Expr<'a>,
        paths: Paths<'a>,
    ) -> Result<(Paths<'a>, Paths<'a>, Paths<'a>)> {
        self.pending = e.span.0;
        let result = if self.c.invalid_exprs.contains(&e.span) || self.invalid.contains(&e.span) {
            self.cost(e.span, paths.iter().map(Path::cost).sum())?;
            self.outcomes(e, paths.clone())?;
            (vec![], vec![], paths)
        } else {
            self.outcomes(e, paths)?
        };
        self.pending = e.span.1;
        Ok(result)
    }

    fn outcomes(
        &mut self,
        e: &Expr<'a>,
        mut paths: Paths<'a>,
    ) -> Result<(Paths<'a>, Paths<'a>, Paths<'a>)> {
        self.cost(e.span, paths.len())?;
        let tests: Vec<Test> = match &e.node {
            Node::Logic {
                and,
                terms,
                operators,
            } => {
                let outer = self.suspended;
                let mut done = vec![];
                let mut unknown = vec![];
                for term in terms {
                    if paths.is_empty() {
                        break;
                    }
                    let (yes, no, failed) = self.split(term, paths)?;
                    self.suspend(&failed);
                    self.suspend(if *and { &no } else { &yes });
                    unknown.extend(failed);
                    if *and {
                        done.extend(no);
                        paths = yes;
                    } else {
                        done.extend(yes);
                        paths = no;
                    }
                    if done.len() + paths.len() + unknown.len() > MAX_PATHS {
                        return Err(e.span.error(
                            DiagnosticCode::ResourceLimit,
                            "short-circuit evaluation exceeded 4096 alternatives",
                        ));
                    }
                }
                self.suspended = outer;
                if operators.iter().any(|op| self.invalid.contains(op)) {
                    unknown.extend(paths);
                    unknown.extend(done);
                    return Ok((vec![], vec![], unknown));
                }
                return Ok(if *and {
                    (paths, done, unknown)
                } else {
                    (done, paths, unknown)
                });
            }
            Node::Apply(Op::Not, _, args) => {
                let (yes, no, unknown) = self.split(&args[0], paths)?;
                return Ok((no, yes, unknown));
            }
            Node::Membership(at, lhs, ty) => {
                let values = self.expr(lhs, &mut paths)?;
                let Some(domain) = self.c.domain(ty) else {
                    return Ok((vec![], vec![], paths));
                };
                let required = domain.stages.predicate_ids().collect::<Vec<_>>();
                let required_constraints = domain.flow_constraints();
                let known = self.c.known_guards.get(&e.span).copied();
                values
                    .into_iter()
                    .map(|fact| {
                        let Some(fact) = fact else {
                            return Ok(Test::default());
                        };
                        let test = match fact.raw() {
                            Fact::Rational(set) if domain.ty == Type::Rational => {
                                if let Some(target) = &domain.rational {
                                    self.cost(*at, set.points.len() + target.points.len())?;
                                    let yes = set.combine(target, SetOp::Intersection);
                                    let no = set.combine(target, SetOp::Difference);
                                    Test {
                                        yes: !yes.empty(),
                                        no: !no.empty(),
                                        update: binding(lhs).map(|k| {
                                            (
                                                k,
                                                Some(Fact::Rational(Arc::new(yes))),
                                                Some(Fact::Rational(Arc::new(no))),
                                            )
                                        }),
                                    }
                                } else {
                                    Test::known(true)
                                }
                            }
                            Fact::Int(set) if domain.ty == Type::Int => {
                                if let Some(target) = &domain.bounds {
                                    self.cost(*at, set.cost() + target.cost())?;
                                    Test::restrict(binding(lhs), set, target)
                                } else {
                                    Test::known(true)
                                }
                            }
                            Fact::Char(set) if domain.ty == Type::Char => {
                                if let Some(target) = &domain.bounds {
                                    self.cost(*at, set.cost() + target.cost())?;
                                    Test::partition(binding(lhs), set, target, Fact::Char)
                                } else {
                                    Test::known(true)
                                }
                            }
                            Fact::Text(previous) if domain.ty == Type::String => {
                                let mut rules = self.text_rules(previous, *at)?;
                                let budget = &mut self.c.budget;
                                if rules.disjoint(&domain.text, *at, budget)? {
                                    Test::known(false)
                                } else if rules.implies(&domain.text, *at, budget)? {
                                    Test::known(true)
                                } else {
                                    rules.include(&domain.text, *at, budget)?;
                                    let mut excluded = false;
                                    for (site, positive) in previous.iter() {
                                        let prior = &self.witnesses[site];
                                        excluded |=
                                            !positive && rules.implies(prior, *at, budget)?;
                                    }
                                    if excluded {
                                        Test::known(false)
                                    } else {
                                        let mut test = Test::both();
                                        if let Some(key) = binding(lhs) {
                                            self.remember_text(*at, &domain);
                                            let mut yes = previous.as_ref().clone();
                                            let mut no = Arc::clone(previous);
                                            yes.push((at.0, true));
                                            Arc::make_mut(&mut no).push((at.0, false));
                                            test.update = Some((
                                                key,
                                                Some(Fact::Text(Arc::new(yes))),
                                                Some(Fact::Text(no)),
                                            ));
                                        }
                                        test
                                    }
                                }
                            }
                            Fact::Exact(Value::Char(c)) if domain.ty == Type::Char => Test::known(
                                domain
                                    .bounds
                                    .as_ref()
                                    .is_none_or(|s| s.contains(&scalar_rank(*c))),
                            ),
                            Fact::Exact(Value::String(s)) if domain.ty == Type::String => {
                                match domain.text.check(
                                    s,
                                    domain.name,
                                    "in",
                                    *at,
                                    &mut self.c.budget,
                                ) {
                                    Err(e) if e.code == "ResourceLimit" => return Err(e),
                                    result => Test::known(result.is_ok()),
                                }
                            }
                            Fact::Exact(Value::Float(value)) if domain.ty == Type::Float => {
                                Test::known(
                                    domain
                                        .float
                                        .as_ref()
                                        .is_none_or(|predicate| predicate.contains(*value)),
                                )
                            }
                            Fact::Float(_) if domain.ty == Type::Float => {
                                if domain.float.is_some() {
                                    Test::both()
                                } else {
                                    Test::known(true)
                                }
                            }
                            Fact::Exact(Value::Bool(_)) | Fact::Either
                                if domain.ty == Type::Bool =>
                            {
                                Test::known(true)
                            }
                            raw @ Fact::Record(_) if matches!(domain.ty, Type::Record(_)) => {
                                let source = self.c.record_membership_sources.get(at).cloned();
                                let (yes, no, narrowed) =
                                    self.record_test(*at, raw, &domain, source.as_ref())?;
                                Test {
                                    yes,
                                    no,
                                    update: binding(lhs)
                                        .map(|key| (key, Some(narrowed), Some(fact.clone()))),
                                }
                            }
                            Fact::Array(_) | Fact::Either
                                if matches!(domain.ty, Type::Array(_)) =>
                            {
                                Test::both()
                            }
                            _ => Test::default(),
                        };
                        Ok(test.require_proofs(
                            binding(lhs),
                            &fact,
                            &required,
                            &required_constraints,
                            known,
                        ))
                    })
                    .collect::<Result<_>>()?
            }
            Node::Apply(op, at, args)
                if matches!(op, Op::Eq | Op::Ne | Op::Gt | Op::Ge | Op::Lt | Op::Le) =>
            {
                let (left, right) = self.operands(args, &mut paths)?;
                // Even equal base types cannot justify a branch when the
                // nominal comparison itself failed structural checking.
                if self.invalid.contains(at) {
                    return Ok((vec![], vec![], paths));
                }
                left.into_iter()
                    .zip(right)
                    .map(|(l, r)| {
                        let compare = |a: &Value, b: &Value| match op.eval(&[a, b]) {
                            Ok(Value::Bool(v)) => v,
                            _ => false,
                        };
                        let ranked = |fact| match fact {
                            Some(Fact::Exact(Value::Char(c))) => {
                                let k = scalar_rank(c);
                                Some(Fact::Char(Arc::new(numbers::interval(k.clone(), k))))
                            }
                            other => other,
                        };
                        let chars = matches!(l, Some(Fact::Char(_) | Fact::Exact(Value::Char(_))));
                        let make = if chars { Fact::Char } else { Fact::Int };
                        Ok(match (ranked(l), ranked(r)) {
                            (Some(Fact::Int(a)), Some(Fact::Int(b)))
                            | (Some(Fact::Char(a)), Some(Fact::Char(b))) => {
                                self.cost(*at, a.cost() + b.cost())?;
                                if a.inverted() || b.inverted() {
                                    return Ok(self.open_comparison(args, *op, &a, &b));
                                }
                                let (yes, no) = numbers::comparison(*op, &a, &b);
                                if yes && no {
                                    for (i, x, y) in [(0, &a, &b), (1, &b, &a)] {
                                        if let Some(key) = binding(&args[i]) {
                                            let k = y.minimum().unwrap();
                                            if self.c.constants.contains(&args[1 - i].span)
                                                && y.maximum().as_ref() == Some(k)
                                            {
                                                let range = numbers::restriction(x, *op, k, i == 1);
                                                return Ok(Test::partition(
                                                    Some(key),
                                                    x,
                                                    &range,
                                                    make,
                                                ));
                                            }
                                        }
                                    }
                                }
                                Test {
                                    yes,
                                    no,
                                    update: None,
                                }
                            }
                            (Some(Fact::Rational(a)), Some(Fact::Rational(b))) => {
                                self.rational_comparison(*at, args, *op, &a, &b)?
                            }
                            (Some(Fact::Exact(a)), Some(Fact::Exact(b))) if a.ty() == b.ty() => {
                                Test::known(compare(&a, &b))
                            }
                            (Some(Fact::Text(sites)), Some(Fact::Exact(v @ Value::String(_)))) => {
                                self.text_test(args, 0, *op, *at, sites, v)?
                            }
                            (Some(Fact::Exact(v @ Value::String(_))), Some(Fact::Text(sites))) => {
                                self.text_test(args, 1, *op, *at, sites, v)?
                            }
                            (Some(Fact::Float(values)), Some(Fact::Exact(Value::Float(point)))) => {
                                self.float_test(*at, binding(&args[0]), &values, *op, point)?
                            }
                            (Some(Fact::Exact(Value::Float(point))), Some(Fact::Float(values))) => {
                                self.float_test(
                                    *at,
                                    binding(&args[1]),
                                    &values,
                                    floats::reversed(*op),
                                    point,
                                )?
                            }
                            (Some(Fact::Float(values)), Some(Fact::Float(_)))
                                if binding(&args[0]).is_some()
                                    && binding(&args[0]) == binding(&args[1]) =>
                            {
                                // A repeated read of NaN is still unordered with itself.
                                let nan = floats::nan();
                                let target = match op {
                                    Op::Eq | Op::Le | Op::Ge => values.difference(&nan),
                                    Op::Ne => nan,
                                    _ => IntegerSet::from_intervals(vec![]),
                                };
                                self.cost(*at, values.cost() + target.cost())?;
                                Test::partition(binding(&args[0]), &values, &target, floats::fact)
                            }
                            (Some(Fact::Text(_)), Some(Fact::Text(_)))
                            | (Some(Fact::Float(_)), Some(Fact::Float(_)))
                            | (Some(Fact::Either), Some(Fact::Either)) => Test::both(),
                            (Some(Fact::Either), Some(Fact::Exact(b @ Value::Bool(_)))) => {
                                Test::boolean(
                                    binding(&args[0])
                                        .filter(|_| self.c.constants.contains(&args[1].span)),
                                    compare(&Value::Bool(true), &b),
                                    compare(&Value::Bool(false), &b),
                                )
                            }
                            (Some(Fact::Exact(a @ Value::Bool(_))), Some(Fact::Either)) => {
                                Test::boolean(
                                    binding(&args[1])
                                        .filter(|_| self.c.constants.contains(&args[0].span)),
                                    compare(&a, &Value::Bool(true)),
                                    compare(&a, &Value::Bool(false)),
                                )
                            }
                            _ => Test::default(),
                        })
                    })
                    .collect::<Result<_>>()?
            }
            _ => self
                .expr(e, &mut paths)?
                .into_iter()
                .map(|fact| match fact {
                    Some(Fact::Exact(Value::Bool(b))) => Test::known(b),
                    Some(Fact::Either) => Test::boolean(binding(e), true, false),
                    _ => Test::default(),
                })
                .collect(),
        };
        let (mut yes, mut no, mut unknown) = (vec![], vec![], vec![]);
        for (mut path, test) in paths.into_iter().zip(tests) {
            if path.stopped {
                continue;
            }
            if test.yes && test.no {
                self.cost(e.span, path.cost())?;
                let mut other = path.clone();
                if let Some((key, a, b)) = test.update {
                    path.assign(key, a);
                    other.assign(key, b);
                }
                yes.push(path);
                no.push(other);
            } else if test.yes {
                yes.push(path);
            } else if test.no {
                no.push(path);
            } else {
                unknown.push(path);
            }
        }
        Ok((yes, no, unknown))
    }
}
