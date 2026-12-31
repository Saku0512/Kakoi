//! Reachable payloads for scalar inputs with non-singleton support.
//! The first pass owns names, declared types, nominal identity and closed
//! obligations. This pass keeps alternatives aligned across operands and
//! combines them only at an obligation, never at a control-flow join.
use super::*;
use std::collections::{BTreeMap, HashSet};
const MAX_PATHS: usize = 4096;
mod floats;
mod guards;
mod numbers;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Fact {
    Int(Arc<IntegerSet>),
    Rational(Arc<RationalSet>),
    Exact(Value),
    Either,
    Float(Arc<IntegerSet>),
    // Empty domains have no extrema and must never become unbounded.
    Empty,
    Char(Arc<IntegerSet>),
    // String rules witnessed on this path only.
    Text(TextSites),
    Array(Arc<[Option<Fact>]>),
    Record(Vec<Option<Fact>>),
    // Predicate stages proven for this exact unchanged payload by a declared
    // domain or a successful explicit membership test.
    Validated(Box<Fact>, Arc<Vec<(usize, usize)>>, Arc<Vec<String>>),
}
// Each site records whether the predicate held for this value.
type TextSites = Arc<Vec<(usize, bool)>>;
type Values = Vec<Option<Fact>>;
fn nonempty(set: &IntegerSet) -> bool {
    set.inverted() || set.minimum().is_some()
}

fn singleton_value(fact: &Fact, domain: &Domain<'_>) -> Option<Value> {
    match (fact.raw(), domain.ty) {
        (Fact::Int(set), Type::Int) if set.cardinality().as_ref() == Some(&BigInt::from(1u8)) => {
            Some(Value::Int(set.minimum()?.clone()))
        }
        (Fact::Char(set), Type::Char) if set.cardinality().as_ref() == Some(&BigInt::from(1u8)) => {
            Some(Value::Char(rank_char(set.minimum()?)))
        }
        (Fact::Rational(set), Type::Rational) if set.finite() => {
            let mut points = set.points.iter().filter(|(_, (included, _))| *included);
            let (value, _) = points.next()?;
            points
                .next()
                .is_none()
                .then(|| Value::Rational(value.clone()))
        }
        (Fact::Exact(value), _) if value.ty() == domain.ty => Some(value.clone()),
        (Fact::Array(parts), Type::Array(ty)) => {
            let element = domain.element.as_deref()?;
            let values = parts
                .iter()
                .map(|part| singleton_value(part.as_ref()?, element))
                .collect::<Option<Vec<_>>>()?;
            Some(Value::Array(ty, values.into()))
        }
        (Fact::Record(parts), Type::Record(owner)) => {
            let fields = domain.fields.as_ref()?;
            if fields.len() != parts.len() {
                return None;
            }
            let values = parts
                .iter()
                .zip(fields.iter())
                .map(|(part, (_, field))| singleton_value(part.as_ref()?, field))
                .collect::<Option<Vec<_>>>()?;
            Some(Value::Record(owner, values.into()))
        }
        _ => None,
    }
}

// Represent the possible projections of a finite population without assuming
// correlations between its members. Variable-length arrays remain unknown.
fn finite_support(values: &[&Value]) -> Option<Fact> {
    let first = *values.first()?;
    if values.iter().all(|value| *value == first) {
        return Some(Fact::exact(first.clone()));
    }
    match first {
        Value::Int(_) => {
            let intervals = values
                .iter()
                .map(|value| match value {
                    Value::Int(n) => Some((n.clone(), n.clone())),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Fact::Int(Arc::new(IntegerSet::from_intervals(intervals))))
        }
        Value::Char(_) => {
            let intervals = values
                .iter()
                .map(|value| match value {
                    Value::Char(c) => {
                        let n = scalar_rank(*c);
                        Some((n.clone(), n))
                    }
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Fact::Char(Arc::new(IntegerSet::from_intervals(intervals))))
        }
        Value::Bool(_) if values.iter().all(|v| matches!(v, Value::Bool(_))) => Some(Fact::Either),
        Value::Array(ty, parts) => {
            let arrays = values
                .iter()
                .map(|value| match value {
                    Value::Array(other_ty, other)
                        if other_ty == ty && other.len() == parts.len() =>
                    {
                        Some(other)
                    }
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Fact::Array(
                (0..parts.len())
                    .map(|i| {
                        finite_support(&arrays.iter().map(|array| &array[i]).collect::<Vec<_>>())
                    })
                    .collect(),
            ))
        }
        Value::Record(owner, parts) => {
            let records = values
                .iter()
                .map(|value| match value {
                    Value::Record(other_owner, other)
                        if other_owner == owner && other.len() == parts.len() =>
                    {
                        Some(other)
                    }
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Fact::Record(
                (0..parts.len())
                    .map(|i| {
                        finite_support(&records.iter().map(|record| &record[i]).collect::<Vec<_>>())
                    })
                    .collect(),
            ))
        }
        _ => None,
    }
}

impl Fact {
    fn exact(v: Value) -> Self {
        match v {
            Value::Rational(n) => Self::Rational(Arc::new(RationalSet::point(n))),
            Value::Int(n) => Self::Int(Arc::new(numbers::interval(n.clone(), n))),
            Value::Array(_, items) => Self::Array(
                items
                    .iter()
                    .cloned()
                    .map(|v| Some(Self::exact(v)))
                    .collect(),
            ),
            Value::Record(_, fields) => Self::Record(
                fields
                    .iter()
                    .cloned()
                    .map(|v| Some(Self::exact(v)))
                    .collect(),
            ),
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

    fn raw(&self) -> &Self {
        match self {
            Self::Validated(value, ..) => value.raw(),
            value => value,
        }
    }

    fn raw_mut(&mut self) -> &mut Self {
        match self {
            Self::Validated(value, ..) => value.raw_mut(),
            value => value,
        }
    }

    fn witnesses(&self) -> &[(usize, usize)] {
        match self {
            Self::Validated(_, witnesses, _) => witnesses,
            _ => &[],
        }
    }

    fn constraint_witnesses(&self) -> &[String] {
        match self {
            Self::Validated(_, _, witnesses) => witnesses,
            _ => &[],
        }
    }

    fn with_witnesses(self, required: &[Span], constraints: &[String]) -> Self {
        if required.is_empty() && constraints.is_empty() {
            return self;
        }
        let mut witnesses = self.witnesses().to_vec();
        witnesses.extend(required.iter().map(|span| (span.0, span.1)));
        witnesses.sort_unstable();
        witnesses.dedup();
        let mut proven_constraints = self.constraint_witnesses().to_vec();
        proven_constraints.extend_from_slice(constraints);
        proven_constraints.sort();
        proven_constraints.dedup();
        let raw = match self {
            Self::Validated(value, ..) => *value,
            value => value,
        };
        Self::Validated(
            Box::new(raw),
            Arc::new(witnesses),
            Arc::new(proven_constraints),
        )
    }

    fn proves(&self, required: &[Span], required_constraints: &[String]) -> bool {
        let witnesses = self.witnesses();
        let predicates = required
            .iter()
            .all(|stage| witnesses.contains(&(stage.0, stage.1)));
        predicates
            && required_constraints
                .iter()
                .all(|rule| self.constraint_witnesses().binary_search(rule).is_ok())
    }
}

#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Path<'a> {
    // Pending left operands travel with their path through a split in
    // the right operand. A runtime failure has no normal continuation.
    saved: Vec<Option<Fact>>,
    stopped: bool,
    // Keep failed paths only for diagnostics when no normal path remains.
    failed: bool,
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
        1 + self.saved.len() + self.frames.iter().map(|f| 1 + f.len()).sum::<usize>()
    }
}

struct Flow<'c, 'a> {
    c: &'c mut Checker<'a>,
    work: usize,
    // Lower bounds for an unfinished operation and any future back edge.
    pending: usize,
    enclosing: usize,
    replay: usize,
    // Back edges reachable through a sibling arm or short-circuit exit.
    suspended: usize,
    ranks: Vec<u32>,
    invalid: HashSet<Span>,
    witnesses: HashMap<usize, text::TextRules>,
    metadata: HashMap<Span, Option<Fact>>,
    random_support: HashMap<Span, Fact>,
    closed: HashSet<(Span, &'static str)>,
}

// Check reachable writes and report whether any path reaches the end.
// Reuse the ordinary guard splits, loop ranks and joins. Calls are never
// executed and an unknown result cannot establish a return.
pub(super) fn function_body<'a>(
    c: &mut Checker<'a>,
    body: &[Stmt<'a>],
    parameters: &[Parameter<'a>],
    domains: &[Option<Domain<'a>>],
) -> Result<bool> {
    let mut path = Path::default();
    path.frames.push(BTreeMap::new());
    let mut flow = new_flow(c);
    for (param, domain) in parameters.iter().zip(domains) {
        let fact = domain.as_ref().map(|d| flow.declared(param.name.1, d));
        path.bind(param.name.0, fact);
    }
    Ok(!flow.block(body, vec![path], None)?.is_empty())
}

fn new_flow<'c, 'a>(c: &'c mut Checker<'a>) -> Flow<'c, 'a> {
    Flow {
        witnesses: HashMap::new(),
        metadata: HashMap::new(),
        random_support: HashMap::new(),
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
        pending: 0,
        enclosing: usize::MAX,
        replay: usize::MAX,
        suspended: usize::MAX,
        c,
        work: 1_048_576,
        ranks: vec![],
    }
}

pub(super) fn analyze<'a>(c: &mut Checker<'a>, body: &[Stmt<'a>]) -> Result<()> {
    let mut flow = new_flow(c);
    if let Err(limit) = flow.block(body, vec![Path::default()], None) {
        // A future error can only outrank an existing flow diagnostic
        // at a strictly earlier source site. A tie belongs to the earlier
        // rank. Structural and closed checks are already complete.
        let from = flow.pending.min(flow.replay);
        let first = Pending {
            checker: flow.c,
            from,
        }
        .body(body)
        .min(flow.enclosing);
        flow.c.errors.retain(|e| e.phase != 7 || e.span.0 <= first);
        if !flow.c.errors.iter().any(|e| e.phase != 0) {
            return Err(limit);
        }
    }
    Ok(())
}

// Only needed on exhaustion. Find the earliest still possible phase 7
// obligation in source order. A closed guard, skipped Boolean operand or
// empty loop can rule out an otherwise earlier site on every future rank.
struct Pending<'c, 'a> {
    checker: &'c Checker<'a>,
    from: usize,
}

impl Pending<'_, '_> {
    fn site(&self, span: Span) -> usize {
        if span.0 >= self.from && self.checker.flow_sites.contains(&span.0) {
            span.0
        } else {
            usize::MAX
        }
    }

    fn expr(&self, e: &Expr) -> usize {
        if e.span.1 <= self.from {
            return usize::MAX;
        }
        let here = self.site(e.span);
        let children = match &e.node {
            Node::Logic { and, terms, .. } => {
                let mut first = usize::MAX;
                for term in terms {
                    first = first.min(self.expr(term));
                    if self
                        .checker
                        .known_guards
                        .get(&term.span)
                        .is_some_and(|value| value != and)
                    {
                        break;
                    }
                }
                first
            }
            Node::Apply(_, op, args) => self.site(*op).min(self.args(args)),
            Node::Membership(_, lhs, _) => self.expr(lhs),
            Node::Select(value, _, _) => self.expr(value),
            Node::Record(entries) => entries
                .iter()
                .map(|(_, value)| self.expr(value))
                .min()
                .unwrap_or(usize::MAX),
            Node::Array(args) | Node::Call(_, args) | Node::Unsupported(_, _, args) => {
                self.args(args)
            }
            _ => usize::MAX,
        };
        here.min(children)
    }

    fn args(&self, args: &[Expr]) -> usize {
        args.iter()
            .map(|arg| self.expr(arg))
            .min()
            .unwrap_or(usize::MAX)
    }

    fn body(&self, body: &[Stmt]) -> usize {
        for stmt in body {
            let first = match stmt {
                Stmt::Bind(_, name, _, rhs) | Stmt::Set(name, _, rhs) => {
                    self.site(name.1).min(self.expr(rhs))
                }
                Stmt::Update(name, selectors, _, rhs) => selectors
                    .iter()
                    .filter_map(|selector| match selector {
                        Selector::Index(index, _) => Some(self.expr(index)),
                        Selector::Field(..) => None,
                    })
                    .chain([self.site(name.1), self.expr(rhs)])
                    .min()
                    .unwrap_or(usize::MAX),
                Stmt::Call(_, args) => self.args(args),
                Stmt::Return(_, result) => {
                    return result.as_ref().map_or(usize::MAX, |e| self.expr(e));
                }
                Stmt::For(at, _, _, inner) => {
                    if self.checker.empty_loops.contains(at) {
                        continue;
                    }
                    self.body(inner)
                }
                Stmt::If(_, arms) => {
                    for arm in arms {
                        let take = if let Some(test) = &arm.condition {
                            let site = self.expr(test);
                            if site != usize::MAX {
                                return site;
                            }
                            self.checker.known_guards.get(&test.span).copied()
                        } else {
                            Some(true)
                        };
                        if take != Some(false) {
                            let site = self.body(&arm.body);
                            if site != usize::MAX {
                                return site;
                            }
                        }
                        if take == Some(true) {
                            break;
                        }
                    }
                    usize::MAX
                }
            };
            if first != usize::MAX {
                return first;
            }
        }
        usize::MAX
    }
}

impl<'a> Flow<'_, 'a> {
    fn random_support(&mut self, at: Span, domain: &Domain<'a>) -> Result<Fact> {
        if let Some(fact) = self.random_support.get(&at) {
            return Ok(fact.clone());
        }
        let plain_int = domain.ty == Type::Int
            && domain.integer.is_none()
            && !domain.stages.has_predicates()
            && !domain.stages.has_sets();
        let plain_bool =
            domain.ty == Type::Bool && !domain.stages.has_predicates() && !domain.stages.has_sets();
        let fact = if plain_int || plain_bool {
            self.declared(at, domain)
        } else {
            let mut enriched = domain.clone();
            domains::add_enum_aliases(&mut enriched, &self.c.types);
            let functions = self.c.predicate_functions.clone();
            let values =
                domains::finite::values(&enriched, &functions, at, &mut self.c.budget, true)?;
            values
                .as_ref()
                .and_then(|values| finite_support(&values.iter().collect::<Vec<_>>()))
                .unwrap_or_else(|| self.declared(at, domain))
        };
        self.random_support.insert(at, fact.clone());
        Ok(fact)
    }

    // A random policy runs only for candidates that fail the destination.
    // Preserve the incoming facts when all candidates are known to pass.
    fn random_keeps_input(&mut self, at: Span, fact: &Fact, domain: &Domain<'a>) -> Result<bool> {
        match (fact.raw(), domain.ty) {
            (Fact::Either | Fact::Exact(Value::Bool(_)), Type::Bool)
                if !domain.stages.has_predicates() && !domain.stages.has_sets() =>
            {
                return Ok(true);
            }
            (Fact::Int(input), Type::Int)
                if domain.integer.is_none()
                    && !domain.stages.has_predicates()
                    && !domain.stages.has_sets() =>
            {
                if let Some(target) = &domain.bounds {
                    self.cost(at, input.cost() + target.cost())?;
                    return Ok(!nonempty(&input.difference(target)));
                }
            }
            _ => {}
        }
        if let (Fact::Int(input), Type::Int) = (fact.raw(), domain.ty) {
            if !input.inverted() {
                if let Some(size) = input.cardinality() {
                    let size = usize::try_from(size).map_err(|_| at.limit())?;
                    self.c.budget.charge_domain(size, at)?;
                    let mut domain = domain.clone();
                    domains::add_enum_aliases(&mut domain, &self.c.types);
                    let functions = self.c.predicate_functions.clone();
                    let mut admitted = true;
                    for (lo, hi) in input.runs() {
                        let mut value = lo.clone();
                        while value <= hi {
                            admitted &= domains::finite::admits(
                                &Value::Int(value.clone()),
                                &domain,
                                &functions,
                                at,
                                &mut self.c.budget,
                            )? == Some(true);
                            value += 1u8;
                        }
                    }
                    return Ok(admitted);
                }
            }
        }
        let Some(candidate) = singleton_value(fact, domain) else {
            return Ok(false);
        };
        let mut domain = domain.clone();
        domains::add_enum_aliases(&mut domain, &self.c.types);
        let functions = self.c.predicate_functions.clone();
        Ok(
            domains::finite::admits(&candidate, &domain, &functions, at, &mut self.c.budget)?
                == Some(true),
        )
    }

    // None is reserved for a failed prerequisite, never an open signature.
    fn declared(&mut self, at: Span, domain: &Domain<'a>) -> Fact {
        if domain.bounds.as_deref().is_some_and(|s| !nonempty(s)) {
            return Fact::Empty;
        }
        let fact = match domain.ty {
            Type::Bool => Fact::Either,
            Type::Float => floats::unrestricted(),
            Type::String => {
                self.remember_text(at, domain);
                Fact::Text(Arc::new(vec![(at.0, true)]))
            }
            Type::Char => Fact::Char(domain.bounds.clone().unwrap_or_else(|| {
                Arc::new(numbers::interval(BigInt::ZERO, scalar_rank(char::MAX)))
            })),
            Type::Int => Fact::Int(
                domain
                    .bounds
                    .clone()
                    .unwrap_or_else(|| Arc::new(IntegerSet::all())),
            ),
            Type::Record(_) => Fact::Record(
                domain
                    .fields
                    .as_ref()
                    .map(|fields| {
                        fields
                            .iter()
                            .map(|(_, field)| Some(self.declared(at, field)))
                            .collect()
                    })
                    .unwrap_or_default(),
            ),
            Type::Rational => Fact::Rational(
                domain
                    .rational
                    .clone()
                    .unwrap_or_else(|| Arc::new(RationalSet::all())),
            ),
            Type::Enum(_) | Type::Array(_) => Fact::Either,
        };
        let predicates = domain.stages.predicate_ids().collect::<Vec<_>>();
        let constraints = domain.flow_constraints();
        fact.with_witnesses(&predicates, &constraints)
    }

    // The first pass checks nominal identity. Keep only the payload rules.
    fn remember_text(&mut self, at: Span, domain: &Domain) {
        self.witnesses
            .entry(at.0)
            .or_insert_with(|| domain.text.clone());
    }

    fn text_rules(&mut self, sites: &TextSites, at: Span) -> Result<text::TextRules> {
        self.cost(at, sites.len())?;
        let mut rules = text::TextRules::default();
        for (site, positive) in sites.iter() {
            if *positive {
                rules.include(&self.witnesses[site], at, &mut self.c.budget)?;
            }
        }
        Ok(rules)
    }

    fn custom_action_image(
        &mut self,
        at: Span,
        expr: &Expr<'a>,
        input: &IntegerSet,
        domain: &Domain<'a>,
        path: &Path<'a>,
    ) -> Result<(IntegerSet, bool)> {
        // Evaluate a finite image exactly when the action calls a pure
        // helper. The ordinary interval evaluator cannot infer the helper's
        // body from its signature alone. Keep the budget small; an
        // unevaluated helper cannot prove a valid correction image.
        if predicates::calls_closed_function(expr, &self.c.predicate_functions) {
            let size = input
                .cardinality()
                .and_then(|count| usize::try_from(count).ok())
                .filter(|size| *size <= 256)
                .ok_or_else(|| {
                    at.error(
                        DiagnosticCode::ResourceLimit,
                        "custom correction image exceeds 256 candidates",
                    )
                })?;
            let functions = Rc::clone(&self.c.predicate_functions);
            let mut image = Vec::with_capacity(size);
            let mut complete = true;
            for rank in 0..size {
                self.cost(at, 1)?;
                let raw = Value::Int(input.select(&BigInt::from(rank)).unwrap());
                let evaluated = predicates::evaluate_closed_value(
                    expr,
                    &raw,
                    domain,
                    &functions,
                    &mut self.c.budget,
                );
                match evaluated {
                    Ok(Some(Value::Int(value))) => image.push((value.clone(), value)),
                    Ok(_) => {
                        complete = false;
                        break;
                    }
                    Err(error) if error.code == "ResourceLimit" => return Err(error),
                    Err(error) => {
                        self.report(
                            at.error(
                                DiagnosticCode::InvalidCorrection,
                                "correction evaluation failed",
                            )
                            .related(error.span, &error.message)
                            .in_flow(true),
                        );
                        return Ok((input.clone(), true));
                    }
                }
            }
            if complete {
                return Ok((IntegerSet::from_intervals(image), false));
            }
            return Err(at.error(
                DiagnosticCode::ResourceLimit,
                "custom correction helper is outside the closed evaluation subset",
            ));
        }
        let mut paths = vec![path.clone()];
        paths[0].frames.push(BTreeMap::new());
        paths[0].bind("value", Some(Fact::Int(Arc::new(input.clone()))));
        let pending = self.pending;
        let enclosing = self.enclosing;
        let before = self.c.errors.len();
        let result = self.expr(expr, &mut paths);
        self.pending = pending;
        self.enclosing = enclosing;
        let values = result?;
        let mut failed = false;
        for error in self.c.errors.split_off(before) {
            if error.code == "ResourceLimit" {
                self.c.errors.push(error);
            } else if !failed {
                self.report(
                    at.error(
                        DiagnosticCode::InvalidCorrection,
                        "correction evaluation failed",
                    )
                    .related(error.span, &error.message)
                    .in_flow(true),
                );
                failed = true;
            }
        }
        let mut image = IntegerSet::from_intervals(vec![]);
        for value in values.into_iter().flatten() {
            let Fact::Int(set) = value.raw() else {
                return Ok((input.clone(), failed));
            };
            image = image.union(set);
        }
        Ok((image, failed))
    }

    fn directional_action_image(
        &mut self,
        at: Span,
        input: IntegerSet,
        action_and_fallback: (Option<&(BoundaryAction<'a>, Span)>, BigInt),
        target: &IntegerSet,
        domain: &Domain<'a>,
        path: &Path<'a>,
    ) -> Result<IntegerSet> {
        let (action, fallback) = action_and_fallback;
        Ok(match action.map(|(action, _)| action) {
            Some(BoundaryAction::Builtin(kind)) if input.minimum().is_some() => {
                numbers::image(*kind, &input, target)
            }
            Some(BoundaryAction::Respawn(expr)) if input.minimum().is_some() => match &expr.node {
                Node::Lit(Value::Int(value)) => {
                    IntegerSet::from_intervals(vec![(value.clone(), value.clone())])
                }
                _ => input,
            },
            Some(BoundaryAction::Custom(expr)) => {
                let fallback = IntegerSet::from_intervals(vec![(fallback.clone(), fallback)]);
                if !input.contains(fallback.minimum().unwrap()) {
                    self.custom_action_image(at, expr, &fallback, domain, path)?;
                }
                if input.minimum().is_none() {
                    return Ok(input);
                }
                let (image, correction_failed) =
                    self.custom_action_image(at, expr, &input, domain, path)?;
                if image.minimum().is_none() && !correction_failed {
                    self.report(
                        at.error(
                            DiagnosticCode::InvalidCorrection,
                            "correction has no successful result",
                        )
                        .in_flow(true),
                    );
                }
                let outside = image.difference(target);
                if nonempty(&outside) {
                    self.report(
                        at.error(
                            DiagnosticCode::InvalidCorrection,
                            "correction may produce a value outside its destination",
                        )
                        .in_flow(true),
                    );
                    image.intersection(target)
                } else {
                    image
                }
            }
            _ => input,
        })
    }

    fn directional_image(
        &mut self,
        at: Span,
        input: &IntegerSet,
        target: &IntegerSet,
        policy: &BoundaryPolicy<'a>,
        domain: &Domain<'a>,
        path: &Path<'a>,
    ) -> Result<Option<IntegerSet>> {
        if input.inverted() || !target.contiguous() {
            return Ok(None);
        }
        let (Some(lo), Some(hi)) = (target.minimum().cloned(), target.maximum()) else {
            return Ok(None);
        };
        let mut under = Vec::new();
        let mut inside = Vec::new();
        let mut over = Vec::new();
        for (start, end) in input.runs() {
            if start < &lo {
                under.push((start.clone(), end.clone().min(&lo - 1u8)));
            }
            let middle_lo = start.clone().max(lo.clone());
            let middle_hi = end.clone().min(hi.clone());
            if middle_lo <= middle_hi {
                inside.push((middle_lo, middle_hi));
            }
            if end > hi {
                over.push((start.clone().max(&hi + 1u8), end));
            }
        }
        let inside = IntegerSet::from_intervals(inside);
        Ok(Some(
            inside
                .union(&self.directional_action_image(
                    at,
                    IntegerSet::from_intervals(under),
                    (policy.underflow.as_ref(), &lo - 1u8),
                    target,
                    domain,
                    path,
                )?)
                .union(&self.directional_action_image(
                    at,
                    IntegerSet::from_intervals(over),
                    (policy.overflow.as_ref(), hi + 1u8),
                    target,
                    domain,
                    path,
                )?),
        ))
    }

    // An operation can precede its unfinished operand in source order.
    // Restore the previous bound on success only. On exhaustion we still
    // need the earliest enclosing obligation, even after the cursor moved.
    fn enter_site(&mut self, at: Span) -> usize {
        let outer = self.enclosing;
        if self.c.flow_sites.contains(&at.0) {
            self.enclosing = outer.min(at.0);
        }
        outer
    }

    fn suspend(&mut self, paths: &[Path]) {
        if self.replay < self.suspended && paths.iter().any(|p| !p.failed && !p.stopped) {
            self.suspended = self.replay;
        }
    }

    // Diagnostic recovery continues past a failed prerequisite, but that
    // path cannot start another rank. Independent alternatives still can.
    fn retire_failed(&mut self, paths: &[Path]) {
        if self.replay < self.suspended && paths.iter().all(|p| p.failed || p.stopped) {
            self.replay = self.suspended;
        }
    }

    fn cost(&mut self, at: Span, n: usize) -> Result<()> {
        self.work = self.work.checked_sub(n).ok_or_else(|| {
            at.error(
                DiagnosticCode::ResourceLimit,
                "flow analysis exceeded 1048576 work units",
            )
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

    fn join(&mut self, at: Span, paths: &mut Paths<'a>) -> Result<()> {
        paths.retain(|p| !p.stopped);
        if paths.iter().any(|p| !p.failed) {
            paths.retain(|p| !p.failed);
        }
        if paths.len() > 1 {
            self.cost(at, paths.iter().map(Path::cost).sum())?;
            paths.sort_unstable();
            paths.dedup();
            if paths.len() > MAX_PATHS {
                return Err(at.error(
                    DiagnosticCode::ResourceLimit,
                    "flow join exceeded 4096 distinct alternatives",
                ));
            }
        }
        Ok(())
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
            let incoming = paths.len();
            match stmt {
                Stmt::Bind(_, name, _, rhs) | Stmt::Set(name, _, rhs) => {
                    if !self.ranks.is_empty() && matches!(stmt, Stmt::Set(..)) {
                        self.c.reached_writes.insert(name.1, self.c.ranks);
                    }
                    let outer = self.enter_site(name.1);
                    let mut values = self.expr(rhs, &mut paths)?;
                    if let Stmt::Set(_, Some((op, at)), _) = stmt {
                        let left = paths.iter().map(|p| p.get(name.0)).collect();
                        values = self.calculate(*at, *op, left, values, &mut paths)?;
                    }
                    if self.c.destinations.contains_key(&name.1) {
                        self.write(name.1, &mut values, &mut paths)?;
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
                    self.enclosing = outer;
                    if paths.len() > incoming {
                        self.join(name.1, &mut paths)?;
                    }
                }
                Stmt::Update(name, selectors, op, rhs) => {
                    let outer = self.enter_site(name.1);
                    let rejected = self.c.failed_writes.contains(&name.1);
                    let mut selected: Values = paths.iter().map(|path| path.get(name.0)).collect();
                    for selector in selectors {
                        selected = match selector {
                            Selector::Field(member, _) => {
                                let index = self.c.selections.get(&member.1).copied();
                                selected
                                    .into_iter()
                                    .map(|value| match (value.as_ref().map(Fact::raw), index) {
                                        (Some(Fact::Record(parts)), Some(index)) => {
                                            parts.get(index).cloned().flatten()
                                        }
                                        _ => None,
                                    })
                                    .collect()
                            }
                            Selector::Index(index, at) => {
                                for (path, value) in paths.iter_mut().zip(selected) {
                                    path.saved.push(value);
                                }
                                let indices = self.expr(index, &mut paths)?;
                                let arrays = paths
                                    .iter_mut()
                                    .map(|path| path.saved.pop().unwrap())
                                    .collect();
                                self.index(*at, *at, arrays, indices, &mut paths)?
                            }
                        };
                    }
                    if op.is_some() {
                        for (path, value) in paths.iter_mut().zip(selected) {
                            path.saved.push(value);
                        }
                    }
                    let mut values = self.expr(rhs, &mut paths)?;
                    if let Some((operator, at)) = op {
                        selected = paths
                            .iter_mut()
                            .map(|path| path.saved.pop().unwrap())
                            .collect();
                        values = self.calculate(*at, *operator, selected, values, &mut paths)?;
                    }
                    if self.c.destinations.contains_key(&rhs.span) {
                        self.write(rhs.span, &mut values, &mut paths)?;
                    }
                    values.fill(None);
                    for selector in selectors.iter().rev() {
                        let at = match selector {
                            Selector::Field(_, at) | Selector::Index(_, at) => *at,
                        };
                        if self.c.destinations.contains_key(&at) {
                            self.write(at, &mut values, &mut paths)?;
                        }
                    }
                    if !rejected {
                        for path in &mut paths {
                            path.assign(name.0, None);
                        }
                    }
                    self.enclosing = outer;
                    if paths.len() > incoming {
                        self.join(name.1, &mut paths)?;
                    }
                }
                Stmt::Call(name, args) => {
                    self.pending = name.1.0;
                    self.cost(name.1, paths.len())?;
                    for arg in args {
                        let outer = self.enter_site(arg.span);
                        let count = paths.len();
                        let mut values = self.expr(arg, &mut paths)?;
                        self.write(arg.span, &mut values, &mut paths)?;
                        self.enclosing = outer;
                        if paths.len() > count {
                            self.join(arg.span, &mut paths)?;
                        }
                    }
                }
                Stmt::Return(at, expr) => {
                    self.pending = at.0;
                    if let Some(expr) = expr {
                        let mut values = self.expr(expr, &mut paths)?;
                        self.write(expr.span, &mut values, &mut paths)?;
                    }
                    paths.clear();
                }
                Stmt::If(at, arms) => {
                    self.pending = at.0;
                    self.cost(*at, paths.len())?;
                    let outer = self.suspended;
                    let mut exits = vec![];
                    for (i, arm) in arms.iter().enumerate() {
                        if paths.is_empty() {
                            break;
                        }
                        let (yes, no) = if let Some(test) = &arm.condition {
                            self.pending = test.span.0;
                            let (yes, no, mut unknown) = self.split(test, paths)?;
                            self.pending = test.span.1;
                            if !unknown.is_empty() {
                                // A failed guard selects neither arm. Retain
                                // facts unrelated to any possible assignment.
                                let keys = loops::arm_changes(&arms[i..], self.c);
                                self.cost(*at, arms.len() - i + unknown.len() * (1 + keys.len()))?;
                                for path in &mut unknown {
                                    for &key in &keys {
                                        path.assign(key, None);
                                    }
                                }
                                self.suspend(&unknown);
                                exits.extend(unknown);
                            }
                            (yes, no)
                        } else {
                            (paths, vec![])
                        };
                        if !yes.is_empty() {
                            let previous = self.suspended;
                            self.suspend(&no);
                            let completed = self.block(&arm.body, yes, None)?;
                            self.suspended = previous;
                            self.suspend(&completed);
                            exits.extend(completed);
                        }
                        paths = no;
                    }
                    self.suspended = outer;
                    paths.extend(exits);
                    self.retire_failed(&paths);
                    self.join(*at, &mut paths)?;
                }
                Stmt::For(at, name, ty, body) => {
                    self.pending = at.0;
                    self.cost(*at, 1 + body.len())?;
                    if loops::output_only(body) {
                        continue;
                    }
                    let Some(set) = ty
                        .as_ref()
                        .and_then(|t| self.c.domain(t))
                        .filter(|d| d.ty == Type::Int && d.integer.is_none())
                        .and_then(|d| d.bounds)
                        .filter(|s| !s.inverted())
                    else {
                        // No normal transfer can be inferred for an unsupported domain.
                        let writes = loops::changes(body, self.c);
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
                    let mut writes = loops::outer_writes(body);
                    writes.remove(name.0);
                    let last = set.maximum();
                    let entry = self.c.ranks;
                    let mut rank = 0;
                    'runs: for (lo, hi) in set.runs() {
                        let mut n = lo.clone();
                        while n <= hi && !paths.is_empty() {
                            self.pending = at.0;
                            if self.c.ranks == 0 {
                                return Err(at.error(
                                    DiagnosticCode::ResourceLimit,
                                    "loop analysis exceeded 65536 explicit ranks",
                                ));
                            }
                            self.c.ranks -= 1;
                            self.cost(*at, paths.len() * (1 + writes.len()))?;
                            self.c.charge_integer(name.1, &n)?;
                            for path in &paths {
                                for &key in &writes {
                                    if let Some(Fact::Int(input)) = path.get(key) {
                                        if input.inverted() {
                                            self.cost(*at, input.cost())?;
                                            continue;
                                        }
                                        let lo = input.minimum().unwrap();
                                        self.c.charge_integer(*at, lo)?;
                                        let hi = input.maximum().unwrap();
                                        if lo != &hi {
                                            self.c.charge_integer(*at, &hi)?;
                                        }
                                    }
                                }
                            }
                            // On the last rank this loop has no back edge.
                            // An enclosing loop can still revisit its body.
                            let outer = self.replay;
                            if last.as_ref() != Some(&n) && paths.iter().any(|p| !p.failed) {
                                self.replay = outer.min(at.0);
                            }
                            self.ranks.push(rank);
                            paths = self.block(
                                body,
                                paths,
                                Some((name.0, Fact::exact(Value::Int(n.clone())))),
                            )?;
                            self.ranks.pop();
                            self.replay = outer;
                            // One failing path cannot stop another from
                            // reaching an earlier source site at a later rank.
                            if paths.iter().all(|p| p.failed) {
                                self.replay = self.suspended;
                                // Syntactic writes count towards the budget,
                                // but an unreachable write or self-copy cannot
                                // invalidate an independent diagnostic.
                                let mut changed = loops::reached(body, self.c, entry);
                                changed.remove(name.0);
                                for path in &mut paths {
                                    for &key in &changed {
                                        path.assign(key, None);
                                    }
                                }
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
            paths.retain(|p| !p.stopped);
            if paths.iter().any(|p| !p.failed) {
                paths.retain(|p| !p.failed);
            }
        }
        for p in &mut paths {
            p.frames.pop();
        }
        Ok(paths)
    }

    fn operands(&mut self, args: &[Expr<'a>], paths: &mut Paths<'a>) -> Result<(Values, Values)> {
        let left = self.expr(&args[0], paths)?;
        if args.len() == 1 {
            return Ok((left.clone(), left));
        }
        // With no successful left operand, the right side still needs
        // independent diagnostics but cannot complete any enclosing write
        // or arithmetic operation.
        let outer = self.enclosing;
        if left.iter().all(Option::is_none) {
            self.enclosing = usize::MAX;
        }
        for (p, value) in paths.iter_mut().zip(left) {
            p.saved.push(value);
        }
        let right = self.expr(&args[1], paths)?;
        self.enclosing = outer;
        let left = paths.iter_mut().map(|p| p.saved.pop().unwrap()).collect();
        Ok((left, right))
    }

    fn expr(&mut self, e: &Expr<'a>, paths: &mut Paths<'a>) -> Result<Values> {
        self.pending = e.span.0;
        let result = self.evaluate(e, paths)?;
        self.pending = e.span.1;
        Ok(result)
    }

    fn evaluate(&mut self, e: &Expr<'a>, paths: &mut Paths<'a>) -> Result<Values> {
        self.cost(e.span, paths.len())?;
        // Keep vector positions aligned while excluding alternatives on
        // which an earlier operand would have stopped execution.
        let same = |v: Option<Fact>| {
            paths
                .iter()
                .map(|p| if p.stopped { None } else { v.clone() })
                .collect::<Values>()
        };
        Ok(match &e.node {
            Node::Lit(v) => same(Some(Fact::exact(v.clone()))),
            Node::Read(name) => paths
                .iter()
                .map(|p| if p.stopped { None } else { p.get(name.0) })
                .collect(),
            Node::Draw(at, ty, count) => {
                let domain = self.c.draw_domain(ty);
                let fact = domain.as_ref().map(|domain| self.declared(*at, domain));
                let fact = match count {
                    None => fact,
                    Some(count) => {
                        let count = usize::try_from(count).map_err(|_| at.limit())?;
                        self.cost(*at, count)?;
                        Some(Fact::Array(vec![fact; count].into()))
                    }
                };
                same(fact)
            }
            Node::Metadata(name, member) => {
                if let Some(cached) = self.metadata.get(&e.span) {
                    return Ok(same(cached.clone()));
                }
                if let Ok(Some(d)) = resolve(&self.c.types, *name) {
                    if let Some(set) = d.rational {
                        return Ok(same(set.metadata(member.0).map(Fact::exact)));
                    }
                }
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
                let value = value.map(|n| Fact::exact(Value::Int(n)));
                self.metadata.insert(e.span, value.clone());
                same(value)
            }
            Node::Call(name, args) => {
                let result = self.c.call_sigs.get(name.0).map(|sig| sig.result.clone());
                let mut out = None;
                for arg in args {
                    let outer = self.enter_site(arg.span);
                    let mut v = self.expr(arg, paths)?;
                    if name.0 == "rational" && args.len() == 1 {
                        for fact in v.iter_mut().flatten() {
                            if let Fact::Int(input) = fact.raw() {
                                let set = self.rational_conversion(arg.span, input)?;
                                *fact = Fact::Rational(Arc::new(set));
                            }
                        }
                        out = Some(v);
                    } else if (name.0 == "base"
                        && args.len() == 1
                        && !self.invalid.contains(&name.1))
                        || self.c.destinations.contains_key(&arg.span)
                    {
                        self.write(arg.span, &mut v, paths)?;
                        if result.is_none() {
                            out = Some(v);
                        }
                    }
                    self.enclosing = outer;
                }
                if let Some(result) = result {
                    let fact = result.as_ref().map(|d| self.declared(name.1, d));
                    paths
                        .iter()
                        .map(|path| if path.stopped { None } else { fact.clone() })
                        .collect()
                } else {
                    out.unwrap_or_else(|| vec![None; paths.len()])
                }
            }
            Node::Unsupported(_, _, args) => {
                for arg in args {
                    self.expr(arg, paths)?;
                }
                vec![None; paths.len()]
            }
            Node::Array(_) | Node::Record(_) => {
                let entries = match &e.node {
                    Node::Array(items) => items.iter().collect::<Vec<_>>(),
                    Node::Record(fields) => fields.iter().map(|(_, field)| field).collect(),
                    _ => unreachable!(),
                };
                for &value in &entries {
                    let outer = self.enter_site(value.span);
                    let mut values = self.expr(value, paths)?;
                    if self.c.destinations.contains_key(&value.span) {
                        self.write(value.span, &mut values, paths)?;
                    }
                    self.enclosing = outer;
                    for (path, fact) in paths.iter_mut().zip(values) {
                        path.saved.push(fact);
                    }
                }
                let order = self.c.record_orders.get(&e.span);
                paths
                    .iter_mut()
                    .map(|path| {
                        let mut parts = (0..entries.len())
                            .map(|_| path.saved.pop().unwrap())
                            .collect::<Vec<_>>();
                        parts.reverse();
                        if path.stopped || parts.iter().any(Option::is_none) {
                            None
                        } else if matches!(e.node, Node::Array(_)) {
                            Some(Fact::Array(parts.into()))
                        } else if let Some(order) = order {
                            Some(Fact::Record(
                                order
                                    .iter()
                                    .map(|&i| parts.get(i).cloned().flatten())
                                    .collect(),
                            ))
                        } else {
                            Some(Fact::Record(parts))
                        }
                    })
                    .collect()
            }
            Node::Select(value, _, _) => {
                if let Some(value) = self.c.enum_selections.get(&e.span).cloned() {
                    let mut values = same(Some(Fact::exact(value)));
                    self.write(e.span, &mut values, paths)?;
                    return Ok(values);
                }
                let values = self.expr(value, paths)?;
                let index = self.c.selections.get(&e.span).copied();
                values
                    .into_iter()
                    .map(|value| match (value.as_ref().map(Fact::raw), index) {
                        (Some(Fact::Record(parts)), Some(index)) => {
                            parts.get(index).cloned().flatten()
                        }
                        _ => None,
                    })
                    .collect()
            }
            Node::Apply(Op::Index, at, args) => {
                let (arrays, indices) = self.operands(args, paths)?;
                self.index(e.span, *at, arrays, indices, paths)?
            }
            Node::Apply(op, at, args)
                if matches!(
                    op,
                    Op::Add | Op::Sub | Op::Neg | Op::Mul | Op::Div | Op::Rem
                ) =>
            {
                let outer = self.enter_site(*at);
                let (left, right) = self.operands(args, paths)?;
                let result = self.calculate(*at, *op, left, right, paths)?;
                self.enclosing = outer;
                result
            }
            Node::Logic { .. } | Node::Membership(..) | Node::Apply(..) => {
                self.boolean_values(e, paths)?
            }
        })
    }

    fn index(
        &mut self,
        site: Span,
        at: Span,
        arrays: Values,
        indices: Values,
        paths: &mut Paths<'a>,
    ) -> Result<Values> {
        let element = self.c.index_elements.get(&site).cloned();
        let declared = element.map(|d| self.declared(at, &d));
        let mut out = Vec::with_capacity(paths.len());
        let mut alternatives = Vec::new();
        let mut invalid = Vec::new();
        let mut possible = false;
        for ((array, index), path) in arrays.iter().zip(&indices).zip(paths.iter()) {
            if path.stopped || path.failed {
                out.push(None);
                continue;
            }
            let index = index.as_ref().map(Fact::raw);
            if array.is_some()
                && matches!(index, Some(Fact::Int(set)) if set.maximum().is_some_and(|n| n < BigInt::ZERO))
            {
                invalid.push(out.len());
                out.push(None);
                continue;
            }
            let (Some(Fact::Array(parts)), Some(Fact::Int(set))) =
                (array.as_ref().map(Fact::raw), index)
            else {
                out.push(declared.clone());
                possible = true;
                continue;
            };
            self.cost(at, parts.len() + set.cost())?;
            let mut candidates = parts
                .iter()
                .enumerate()
                .filter(|(i, _)| set.contains(&BigInt::from(*i)))
                .map(|(_, v)| v.as_ref());
            let Some(first) = candidates.next() else {
                invalid.push(out.len());
                out.push(None);
                continue;
            };
            possible = true;
            let mut merged = first.cloned();
            // Fact ordering ignores IntegerSet's lazily populated caches.
            #[allow(clippy::mutable_key_type)]
            let mut distinct = std::collections::BTreeSet::new();
            for other in candidates {
                match (merged.as_ref(), other) {
                    (Some(Fact::Int(a)), Some(Fact::Int(b))) => {
                        self.cost(at, a.cost() + b.cost())?;
                        merged = Some(Fact::Int(Arc::new(a.union(b))));
                    }
                    (a, b) if a == b => {}
                    (_, b) if distinct.insert(b) => {
                        // Keep structural and scalar alternatives intact so
                        // subsequent selectors can use their component facts.
                        if paths.len() + alternatives.len() >= MAX_PATHS {
                            return Err(at.limit());
                        }
                        self.cost(at, path.cost())?;
                        alternatives.push((path.clone(), b.cloned()));
                    }
                    _ => {}
                }
            }
            out.push(merged);
        }
        if !invalid.is_empty() && !possible {
            self.report(
                at.error(
                    DiagnosticCode::ConstraintViolation,
                    "array index is out of bounds",
                )
                .in_flow(true),
            );
        }
        for i in invalid {
            if possible {
                paths[i].stopped = true;
            } else {
                paths[i].failed = true;
            }
        }
        for (path, value) in alternatives {
            paths.push(path);
            out.push(value);
        }
        self.retire_failed(paths);
        Ok(out)
    }

    fn rational_conversion(&mut self, at: Span, input: &IntegerSet) -> Result<RationalSet> {
        let Some(count) = input.cardinality() else {
            return Ok(RationalSet::all());
        };
        self.cost(at, usize::try_from(count).map_err(|_| at.limit())?)?;
        let mut image = RationalSet::default();
        for (lo, hi) in input.runs() {
            let mut n = lo.clone();
            while n <= hi {
                self.c.charge_integer(at, &n)?;
                image.points.insert(n.clone().into(), (true, false));
                n += 1;
            }
        }
        Ok(image)
    }

    fn rational_arithmetic(
        &mut self,
        at: Span,
        op: Op,
        a: &RationalSet,
        b: &RationalSet,
    ) -> Result<RationalSet> {
        if !a.finite() || !b.finite() {
            return Ok(RationalSet::all());
        }
        let right_len = if op == Op::Neg { 1 } else { b.points.len() };
        self.cost(at, a.points.len().saturating_mul(right_len))?;
        let mut image = RationalSet::default();
        for x in a.points.keys() {
            if op == Op::Neg {
                let n = -x;
                self.c.charge_integer(at, n.numer())?;
                self.c.charge_integer(at, n.denom())?;
                image.points.insert(n, (true, false));
                continue;
            }
            let x = Value::Rational(x.clone());
            for y in b.points.keys() {
                let y = Value::Rational(y.clone());
                let args = [&x, &y];
                let result = match op.eval(&args) {
                    Ok(value) => value,
                    Err("ZeroDivisor") => continue,
                    Err(_) => unreachable!("checked rational operator"),
                };
                self.c.charge_fact(at, Some(&result))?;
                let Value::Rational(n) = result else {
                    unreachable!("rational arithmetic result")
                };
                image.points.insert(n, (true, false));
            }
        }
        Ok(image)
    }

    fn calculate(
        &mut self,
        at: Span,
        op: Op,
        left: Values,
        right: Values,
        paths: &mut [Path],
    ) -> Result<Values> {
        if self.invalid.contains(&at) {
            return Ok(vec![None; paths.len()]);
        }
        let mut out = vec![];
        let mut zero = vec![];
        for (l, r) in left.into_iter().zip(right) {
            let operands = (l.as_ref().map(Fact::raw), r.as_ref().map(Fact::raw));
            if let (Some(Fact::Rational(a)), Some(Fact::Rational(b))) = operands {
                if op == Op::Div && b.singleton().is_some_and(|v| v.numer() == &BigInt::ZERO) {
                    zero.push(out.len());
                    out.push(None);
                } else {
                    let image = self.rational_arithmetic(at, op, a, b)?;
                    out.push(Some(Fact::Rational(Arc::new(image))));
                }
                continue;
            }
            if let (
                Some(Fact::Exact(a @ Value::Float(_))),
                Some(Fact::Exact(b @ Value::Float(_))),
            ) = operands
            {
                let args = [a, b];
                let value = op.eval(if op == Op::Neg { &args[..1] } else { &args });
                out.push(value.ok().map(Fact::exact));
                continue;
            }
            if let (Some(left), Some(right)) = operands {
                if let (Some(a), Some(b)) = (floats::domain(left), floats::domain(right)) {
                    self.cost(at, a.cost() + b.cost())?;
                    out.push(Some(floats::calculate(op, &a, &b)));
                    continue;
                }
            }
            let (Some(Fact::Int(a)), Some(Fact::Int(b))) = operands else {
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
            // No finite hull exists. Keep both guard outcomes feasible
            // until a membership test or a correction supplies bounds.
            if a.inverted() || b.inverted() {
                self.cost(at, a.cost() + b.cost())?;
                out.push(Some(Fact::Int(Arc::new(IntegerSet::all()))));
                continue;
            }
            let set = self.arithmetic(at, op, a, b)?;
            self.c.charge_integer(at, set.minimum().unwrap())?;
            self.c.charge_integer(at, &set.maximum().unwrap())?;
            out.push(Some(Fact::Int(Arc::new(set))));
        }
        if !zero.is_empty() && out.iter().all(Option::is_none) {
            for index in zero {
                paths[index].failed = true;
            }
            self.report(
                at.error(DiagnosticCode::ZeroDivisor, "division or remainder by zero")
                    .in_flow(true),
            );
        } else {
            // A possible runtime failure has no normal continuation. The
            // first pass still checks independent structural and closed errors.
            for index in zero {
                paths[index].stopped = true;
            }
        }
        self.retire_failed(paths);
        Ok(out)
    }

    // Union the evidence at this occurrence across *all* incoming paths.
    // A strict write with partial overlap cannot publish even its good half.
    fn write(&mut self, at: Span, values: &mut Values, paths: &mut [Path<'a>]) -> Result<()> {
        if self.c.failed_writes.contains(&at) {
            return Ok(());
        }
        let Some((name, d)) = self.c.destinations.get(&at).cloned() else {
            return Ok(());
        };
        if d.policy_guarantees_all() {
            let predicates = d.stages.predicate_ids().collect::<Vec<_>>();
            let constraints = d.flow_constraints();
            let random = d
                .policy
                .as_ref()
                .is_some_and(|policy| matches!(policy.fallback, Some((BoundaryAction::Random, _))));
            for (slot, path) in values.iter_mut().zip(paths.iter()) {
                if path.stopped || path.failed || slot.is_none() {
                    continue;
                }
                let original = slot.as_ref().unwrap();
                let keeps_input = random && self.random_keeps_input(at, original, &d)?;
                let corrected = match (random, keeps_input, d.ty, d.bounds.as_ref()) {
                    (true, true, _, _) => original.clone(),
                    (true, false, _, _) => self.random_support(at, &d)?,
                    (false, _, Type::Int, Some(bounds)) => Fact::Int(Arc::clone(bounds)),
                    _ => slot.as_ref().unwrap().clone(),
                };
                *slot = Some(corrected.with_witnesses(&predicates, &constraints));
            }
            return Ok(());
        }
        if d.stages.has_predicates() && d.correction.is_some() {
            return Ok(());
        }
        let needs_proof = self.c.proof_sites.contains(&at);
        let required_predicates = d.stages.predicate_ids().collect::<Vec<_>>();
        let required_constraints = d.flow_constraints();
        let mut unknown = needs_proof
            && values
                .iter()
                .zip(paths.iter())
                .any(|(value, path)| value.is_none() && !path.stopped && !path.failed);
        let mut good = false;
        let mut failure = None;
        for (slot, path) in values.iter_mut().zip(paths.iter_mut()) {
            let Some(fact) = slot else { continue };
            let predicates_proven =
                !needs_proof || fact.proves(&required_predicates, &required_constraints);
            let (inside, outside) = match fact.raw_mut() {
                Fact::Int(_) if d.ty == Type::Int && d.bounds.is_none() => (true, false),
                Fact::Float(_) if d.ty == Type::Float => (true, false),
                Fact::Int(input) if d.ty == Type::Int => {
                    let Some(target) = &d.bounds else {
                        continue;
                    };
                    self.cost(at, input.cost() + target.cost())?;
                    if !d.stages.has_predicates() {
                        if let Some(image) = match d.policy.as_ref() {
                            Some(policy) => {
                                self.directional_image(at, input, target, policy, &d, path)?
                            }
                            None => None,
                        } {
                            *input = Arc::new(image);
                        }
                        if !input.inverted() && input.minimum().is_none() {
                            path.failed = true;
                            *slot = None;
                            continue;
                        }
                    }
                    if let Some(kind) = d.correction {
                        *input = if input.inverted() && matches!(kind, Correction::Clamp) {
                            // Both tails reach an endpoint. Interior holes survive.
                            let lo = target.minimum().unwrap().clone();
                            let hi = target.maximum().unwrap();
                            let ends = IntegerSet::from_intervals(vec![
                                (lo.clone(), lo),
                                (hi.clone(), hi),
                            ]);
                            Arc::new(input.intersection(target).union(&ends))
                        } else if input.inverted() {
                            Arc::clone(target)
                        } else {
                            Arc::new(numbers::image(kind, input, target))
                        };
                        continue;
                    }
                    let inside = nonempty(&input.intersection(target));
                    let outside = nonempty(&input.difference(target));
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
                                DiagnosticCode::ConstraintViolation,
                                format!("'{}' requires {expected}, got {actual}", name.0),
                            )
                            .with_evidence(name.0, expected, actual),
                        );
                    }
                    (inside, outside)
                }
                Fact::Rational(input) if d.ty == Type::Rational => {
                    let Some(target) = &d.rational else {
                        good |= predicates_proven;
                        unknown |= !predicates_proven;
                        continue;
                    };
                    self.cost(at, input.points.len() + target.points.len())?;
                    let inside = !input.combine(target, SetOp::Intersection).empty();
                    let outside = !input.combine(target, SetOp::Difference).empty();
                    if outside && failure.is_none() {
                        failure = Some(if let Some(n) = input.singleton() {
                            d.rational_violation(name, n)
                        } else {
                            at.error(
                                DiagnosticCode::ConstraintViolation,
                                format!("'{}' may fall outside its rational bounds", name.0),
                            )
                        });
                    }
                    if !inside && !outside {
                        continue;
                    }
                    (inside, outside)
                }
                Fact::Char(_) if d.ty == Type::Char && d.bounds.is_none() => (true, false),
                Fact::Char(input) if d.ty == Type::Char => {
                    let Some(target) = &d.bounds else {
                        continue;
                    };
                    self.cost(at, input.cost() + target.cost())?;
                    let inside = nonempty(&input.intersection(target));
                    let outside = nonempty(&input.difference(target));
                    if outside && failure.is_none() {
                        let actual = format!("char scalar ranks [{input}]");
                        let expected =
                            format!("{} scalar ranks [{target}]", d.name.unwrap_or("char"));
                        failure = Some(
                            at.error(
                                DiagnosticCode::ConstraintViolation,
                                format!("'{}' requires {expected}, got {actual}", name.0),
                            )
                            .with_evidence(name.0, expected, actual),
                        );
                    }
                    (inside, outside)
                }
                Fact::Text(sites) if needs_proof && !path.stopped && !path.failed => {
                    let rules = self.text_rules(sites, at)?;
                    if rules.implies(&d.text, at, &mut self.c.budget)? && predicates_proven {
                        good = true;
                    } else {
                        unknown = true;
                    }
                    continue;
                }
                Fact::Array(_) if matches!(d.ty, Type::Array(_)) => (true, false),
                Fact::Either if matches!(d.ty, Type::Array(_)) => {
                    unknown |= !predicates_proven;
                    good |= predicates_proven;
                    continue;
                }
                Fact::Record(_) if matches!(d.ty, Type::Record(_)) => (true, false),
                Fact::Exact(v) if v.ty() == d.ty => {
                    let invalid = match v {
                        Value::Char(c)
                            if d.bounds
                                .as_ref()
                                .is_some_and(|s| !s.contains(&scalar_rank(*c))) =>
                        {
                            Some(
                                at.error(
                                    DiagnosticCode::ConstraintViolation,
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
            if outside {
                // A wholly disjoint alternative cannot reach another rank.
                // A partial candidate never supplies a proven payload.
                path.failed |= !inside;
                *slot = None;
            }
            if inside && !predicates_proven {
                unknown = true;
            }
            good |= inside && predicates_proven;
            debug_assert!(inside || outside);
        }
        if let Some(mut error) = failure {
            if good || unknown {
                error.code = DiagnosticCode::MissingEvidence.name();
                error.message = format!("cannot prove that every candidate satisfies '{}'", name.0);
            }
            self.report(error.in_flow(true));
            self.retire_failed(paths);
            // The write failed as a whole. Preserve unrelated facts on
            // surviving paths, never the accepted subset of this binding.
            values.fill(None);
        } else if unknown {
            self.report(
                at.error(
                    DiagnosticCode::MissingEvidence,
                    format!("cannot prove that every candidate satisfies '{}'", name.0),
                )
                .in_flow(true),
            );
            values.fill(None);
        }
        Ok(())
    }
}
