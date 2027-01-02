//! Resolve scalar annotations and named set declarations before lowering.
use super::*;
pub(super) mod finite;

#[derive(Clone)]
pub(super) enum ValidationStage<'a> {
    Bounds(Arc<IntegerSet>),
    Integer(Arc<IntegerPredicate>),
    Float(Arc<FloatPredicate>),
    Rational(Arc<RationalSet>),
    Text(text::TextRules),
    Array(Arc<ArrayRules>),
    Set(SetOp, Rc<Domain<'a>>, Rc<Domain<'a>>),
    Predicate(Span, Rc<Expr<'a>>),
}

#[derive(Clone)]
pub(super) enum FloatPredicate {
    Ranges(Arc<[FloatRange]>),
    Intersection(Arc<Self>, Arc<Self>),
}

impl FloatPredicate {
    pub(super) fn contains(&self, value: crate::Binary64) -> bool {
        match self {
            Self::Ranges(ranges) => ranges.iter().any(|range| {
                let value = value.get();
                !value.is_nan()
                    && range.lo.is_none_or(|lo| {
                        if range.include_lo {
                            value >= lo.get()
                        } else {
                            value > lo.get()
                        }
                    })
                    && range.hi.is_none_or(|hi| {
                        if range.include_hi {
                            value <= hi.get()
                        } else {
                            value < hi.get()
                        }
                    })
            }),
            Self::Intersection(left, right) => left.contains(value) && right.contains(value),
        }
    }

    pub(super) fn cost(&self) -> usize {
        match self {
            Self::Ranges(ranges) => 1 + 2 * ranges.len(),
            Self::Intersection(left, right) => 1 + left.cost() + right.cost(),
        }
    }
}

#[derive(Clone)]
pub(super) enum IntegerPredicate {
    Set(Arc<IntegerSet>),
    Ranges(Arc<[IntegerRange]>),
    Combine(SetOp, Arc<Self>, Arc<Self>),
}

impl IntegerPredicate {
    pub(super) fn contains(&self, value: &BigInt) -> bool {
        match self {
            Self::Set(set) => set.contains(value),
            Self::Ranges(ranges) => ranges.iter().any(|range| {
                if let Some(lo) = &range.lo {
                    if value < lo || value == lo && !range.include_lo {
                        return false;
                    }
                }
                if let Some(hi) = &range.hi {
                    if value > hi || value == hi && !range.include_hi {
                        return false;
                    }
                }
                range.step.as_ref().is_none_or(|step| {
                    let lo = range.lo.as_ref().expect("strided range lower bound");
                    (value - lo) % step == BigInt::ZERO
                })
            }),
            Self::Combine(op, left, right) => match op {
                SetOp::Union => left.contains(value) || right.contains(value),
                SetOp::Intersection => left.contains(value) && right.contains(value),
                SetOp::Difference => left.contains(value) && !right.contains(value),
            },
        }
    }

    pub(super) fn cost(&self) -> usize {
        match self {
            Self::Set(set) => set.cost(),
            Self::Ranges(ranges) => {
                1 + ranges
                    .iter()
                    .map(|range| {
                        range
                            .lo
                            .iter()
                            .chain(&range.hi)
                            .chain(&range.step)
                            .map(|n| 1 + n.bits() as usize / 64)
                            .sum::<usize>()
                    })
                    .sum::<usize>()
            }
            Self::Combine(_, left, right) => 1 + left.cost() + right.cost(),
        }
    }
}

#[derive(Clone, Default, Eq, PartialEq)]
pub(super) struct ArrayRules {
    pub(super) len: Option<(BigInt, BigInt)>,
    pub(super) unique: bool,
    pub(super) sorted: Option<ArrayOrder>,
}

impl ArrayRules {
    pub(super) fn key(&self) -> String {
        format!(
            "len:{:?};sorted:{:?};unique:{}",
            self.len, self.sorted, self.unique
        )
    }

    pub(super) fn violation(&self, values: &[Value]) -> Option<String> {
        if let Some((lo, hi)) = &self.len {
            let n = BigInt::from(values.len());
            if n < *lo || n > *hi {
                return Some(format!("length {n} is outside {lo}..{hi}"));
            }
        }
        if let Some(order) = self.sorted {
            let op = if order == ArrayOrder::Asc {
                Op::Le
            } else {
                Op::Ge
            };
            if values
                .windows(2)
                .any(|pair| op.eval(&[&pair[0], &pair[1]]) != Ok(Value::Bool(true)))
            {
                return Some(format!("elements are not sorted {order:?}").to_lowercase());
            }
        }
        if self.unique {
            for (i, value) in values.iter().enumerate() {
                if values[..i]
                    .iter()
                    .any(|other| Op::Eq.eval(&[value, other]) == Ok(Value::Bool(true)))
                {
                    return Some("elements are not unique".into());
                }
            }
        }
        None
    }
}

struct StageNode<'a> {
    previous: Option<Rc<StageNode<'a>>>,
    stage: ValidationStage<'a>,
}

impl Drop for StageNode<'_> {
    fn drop(&mut self) {
        let mut previous = self.previous.take();
        while let Some(node) = previous {
            match Rc::try_unwrap(node) {
                Ok(mut node) => previous = node.previous.take(),
                Err(_) => break,
            }
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct ValidationStages<'a> {
    tail: Option<Rc<StageNode<'a>>>,
    len: usize,
    predicate_count: usize,
}

impl<'a> ValidationStages<'a> {
    fn push(&mut self, stage: ValidationStage<'a>) {
        if matches!(&stage, ValidationStage::Predicate(..)) {
            self.predicate_count += 1;
        }
        self.tail = Some(Rc::new(StageNode {
            previous: self.tail.take(),
            stage,
        }));
        self.len += 1;
    }

    pub(super) fn has_predicates(&self) -> bool {
        self.predicate_count != 0
    }

    pub(super) fn has_sets(&self) -> bool {
        std::iter::successors(self.tail.as_deref(), |node| node.previous.as_deref())
            .any(|node| matches!(node.stage, ValidationStage::Set(..)))
    }

    fn set_nodes(&self) -> Vec<(SetOp, &Rc<Domain<'a>>, &Rc<Domain<'a>>)> {
        std::iter::successors(self.tail.as_deref(), |node| node.previous.as_deref())
            .filter_map(|node| match &node.stage {
                ValidationStage::Set(op, left, right) => Some((*op, left, right)),
                _ => None,
            })
            .collect()
    }

    fn same_sets(&self, other: &Self) -> bool {
        if self.shares_chain(other) {
            return true;
        }
        let left = self.set_nodes();
        let right = other.set_nodes();
        left.len() == right.len()
            && left
                .iter()
                .zip(right.iter())
                .all(|((op_a, a1, a2), (op_b, b1, b2))| {
                    std::mem::discriminant(op_a) == std::mem::discriminant(op_b)
                        && a1.same_component(b1)
                        && a2.same_component(b2)
                })
    }

    pub(super) fn has_array_rules(&self) -> bool {
        std::iter::successors(self.tail.as_deref(), |node| node.previous.as_deref())
            .any(|node| matches!(node.stage, ValidationStage::Array(_)))
    }

    pub(super) fn array_rule_keys(&self) -> Vec<String> {
        let mut keys = std::iter::successors(self.tail.as_deref(), |node| node.previous.as_deref())
            .filter_map(|node| match &node.stage {
                ValidationStage::Array(rules) => Some(rules.key()),
                _ => None,
            })
            .collect::<Vec<_>>();
        keys.sort();
        keys
    }

    pub(super) fn predicate_ids(&self) -> impl Iterator<Item = Span> + '_ {
        std::iter::successors(self.tail.as_deref(), |node| node.previous.as_deref()).filter_map(
            |node| match &node.stage {
                ValidationStage::Predicate(at, _) => Some(*at),
                _ => None,
            },
        )
    }

    fn same_predicates(&self, other: &Self) -> bool {
        if self.predicate_count != other.predicate_count {
            return false;
        }
        if self.predicate_count == 0 {
            return true;
        }
        if self
            .tail
            .as_ref()
            .zip(other.tail.as_ref())
            .is_some_and(|(a, b)| Rc::ptr_eq(a, b))
        {
            return true;
        }
        self.predicate_ids().eq(other.predicate_ids())
    }

    fn shares_chain(&self, other: &Self) -> bool {
        self.tail
            .as_ref()
            .zip(other.tail.as_ref())
            .is_some_and(|(a, b)| Rc::ptr_eq(a, b))
    }

    pub(super) fn ordered(
        &self,
        at: Span,
        budget: &mut Budget,
    ) -> Result<Vec<&ValidationStage<'a>>> {
        budget.charge_domain(self.len, at)?;
        let mut stages = Vec::with_capacity(self.len);
        let mut cursor = self.tail.as_deref();
        while let Some(node) = cursor {
            stages.push(&node.stage);
            cursor = node.previous.as_deref();
        }
        stages.reverse();
        Ok(stages)
    }
}

#[derive(Clone)]
pub(super) struct Domain<'a> {
    pub(super) ty: Type,
    pub(super) width: Option<FixedInt>,
    pub(super) name: Option<&'a str>,
    // Original aggregate annotation for persisting an inferred REPL binding.
    pub(super) annotation: Option<Span>,
    pub(super) element: Option<Rc<Domain<'a>>>,
    pub(super) fields: Option<Rc<Vec<(&'a str, Domain<'a>)>>>,
    pub(super) variants: Option<Arc<Vec<&'a str>>>,
    pub(super) enum_weights: Option<Arc<Vec<BigInt>>>,
    pub(super) enum_names: Arc<Vec<&'a str>>,
    pub(super) enum_origin: Option<usize>,
    pub(super) family_members: Option<Rc<Vec<(Name<'a>, Domain<'a>)>>>,
    pub(super) family_root: Option<&'a str>,
    pub(super) structure: Option<Arc<str>>,
    pub(super) stages: ValidationStages<'a>,
    pub(super) post_predicate_constraints: bool,
    pub(super) text: text::TextRules,
    pub(super) bounds: Option<Arc<IntegerSet>>,
    pub(super) integer: Option<Arc<IntegerPredicate>>,
    pub(super) float: Option<Arc<FloatPredicate>>,
    pub(super) rational: Option<Arc<RationalSet>>,
    pub(super) correction: Option<Correction>,
    pub(super) policy: Option<BoundaryPolicy<'a>>,
}
pub(super) fn add_enum_aliases<'a>(domain: &mut Domain<'a>, types: &Types<'a>) {
    if let Some(origin) = domain.enum_origin {
        for alias in types
            .values()
            .flatten()
            .filter(|alias| alias.enum_origin == Some(origin))
        {
            if let Some(name) = alias.name {
                if !domain.enum_names.contains(&name) {
                    Arc::make_mut(&mut domain.enum_names).push(name);
                }
            }
        }
    }
    if let Some(element) = &mut domain.element {
        add_enum_aliases(Rc::make_mut(element), types);
    }
    if let Some(fields) = &mut domain.fields {
        for (_, field) in Rc::make_mut(fields) {
            add_enum_aliases(field, types);
        }
    }
}
pub(super) fn integer_metadata(set: &IntegerSet, member: &str) -> Option<BigInt> {
    match member {
        "size" => set.cardinality(),
        "min" => set.minimum().cloned(),
        "max" => set.maximum(),
        _ => None,
    }
}

impl FixedInt {
    pub(super) fn bounds(self) -> Arc<IntegerSet> {
        let (lo, hi) = match self {
            Self::Signed(bits) => {
                let half = BigInt::from(1) << (bits - 1);
                (-&half, half - 1)
            }
            Self::Unsigned(bits) => (BigInt::ZERO, (BigInt::from(1) << bits) - 1),
        };
        Arc::new(IntegerSet::from_intervals(vec![(lo, hi)]))
    }
}

impl Domain<'_> {
    pub(super) fn policy_guarantees_all(&self) -> bool {
        self.policy.as_ref().is_some_and(|policy| {
            matches!(
                policy.fallback,
                Some((BoundaryAction::Respawn(_) | BoundaryAction::Random, _))
            ) || !self.stages.has_predicates()
                && self.bounds.as_deref().is_some_and(IntegerSet::contiguous)
                && policy.underflow.as_ref().is_some_and(|(action, _)| {
                    matches!(
                        action,
                        BoundaryAction::Builtin(_) | BoundaryAction::Respawn(_)
                    )
                })
                && policy.overflow.as_ref().is_some_and(|(action, _)| {
                    matches!(
                        action,
                        BoundaryAction::Builtin(_) | BoundaryAction::Respawn(_)
                    )
                })
        })
    }

    pub(super) fn flow_constraints(&self) -> Vec<String> {
        let mut keys = self.stages.array_rule_keys();
        // A refinement retains its inherited set stage. Identify that stage,
        // rather than the end of the chain, so the evidence survives adding
        // a separate constraint while never proving an unrelated set.
        for node in
            std::iter::successors(self.stages.tail.as_deref(), |node| node.previous.as_deref())
        {
            if matches!(node.stage, ValidationStage::Set(..)) {
                keys.push(format!("set:{node:p}"));
            }
        }
        if self.integer.is_some() || self.float.is_some() {
            if let Some(structure) = &self.structure {
                keys.push(format!("scalar:{structure}"));
            }
        }
        keys.sort();
        keys.dedup();
        keys
    }

    pub(super) fn array(element: Self) -> Self {
        let ty = Type::Array(ArrayType::of(element.ty));
        Self {
            element: Some(Rc::new(element)),
            ..Self::plain(ty, None)
        }
    }

    pub(super) fn rational_violation(
        &self,
        Name(dest, at): Name<'_>,
        n: &crate::Rational,
    ) -> Diagnostic {
        let expected = self.name.unwrap_or("rational constraint");
        at.error(
            DiagnosticCode::ConstraintViolation,
            format!("'{dest}' requires {expected}, got value {n}"),
        )
        .with_evidence(dest, expected.to_owned(), n.to_string())
    }

    pub(super) fn plain(ty: Type, width: Option<FixedInt>) -> Self {
        let bounds = width.map(FixedInt::bounds);
        let mut stages = ValidationStages::default();
        if let Some(set) = &bounds {
            stages.push(ValidationStage::Bounds(set.clone()));
        }
        Self {
            ty,
            width,
            element: None,
            annotation: None,
            name: None,
            fields: None,
            variants: None,
            enum_weights: None,
            enum_names: Arc::new(vec![]),
            enum_origin: None,
            family_members: None,
            family_root: None,
            structure: None,
            stages,
            post_predicate_constraints: false,
            rational: None,
            bounds,
            integer: None,
            float: None,
            correction: None,
            policy: None,
            text: Default::default(),
        }
    }

    fn has_pattern(&self) -> bool {
        self.text.has_pattern()
            || self.element.as_ref().is_some_and(|e| e.has_pattern())
            || self
                .fields
                .as_ref()
                .is_some_and(|fields| fields.iter().any(|(_, field)| field.has_pattern()))
    }
    pub(super) fn same_component(&self, other: &Self) -> bool {
        let same_type = self.ty == other.ty
            || matches!((self.ty, other.ty), (Type::Record(_), Type::Record(_)))
                && self.name.is_none()
                && other.name.is_none();
        if !same_type
            || self.width != other.width
            || self.name != other.name
            || self.structure != other.structure
            || self.variants != other.variants
            || self.enum_weights != other.enum_weights
            || self.enum_origin != other.enum_origin
            || self.family_root != other.family_root
            || self.bounds != other.bounds
            || self.rational != other.rational
            || self.integer.is_some() != other.integer.is_some()
            || self.float.is_some() != other.float.is_some()
            || self.post_predicate_constraints != other.post_predicate_constraints
            || !self.stages.same_predicates(&other.stages)
            || !self.stages.same_sets(&other.stages)
            || !self.text.same_structure(&other.text)
        {
            return false;
        }
        if let Some((a, b)) = self.element.as_ref().zip(other.element.as_ref()) {
            return a.same_component(b);
        }
        match (self.fields.as_ref(), other.fields.as_ref()) {
            (None, None) => true,
            (Some(a), Some(b)) => {
                a.len() == b.len()
                    && a.iter().all(|(name, field)| {
                        b.iter()
                            .find(|(other, _)| other == name)
                            .is_some_and(|(_, value)| field.same_component(value))
                    })
            }
            _ => false,
        }
    }

    // A signature or local annotation is a valid source of evidence only if
    // every value it admits also satisfies this strict destination.
    pub(super) fn guaranteed_by(
        &self,
        actual: &Self,
        at: Span,
        budget: &mut Budget,
    ) -> Result<bool> {
        let unnamed_record = matches!((self.ty, actual.ty), (Type::Record(_), Type::Record(_)))
            && actual.name.is_none();
        if !unnamed_record && self.ty != actual.ty
            || actual.name.is_some() && actual.name != self.name
        {
            return Ok(false);
        }
        if self.stages.has_predicates() && !self.stages.shares_chain(&actual.stages) {
            budget.charge_domain(self.stages.len.saturating_add(actual.stages.len), at)?;
            let known = actual.stages.predicate_ids().collect::<HashSet<_>>();
            if self.stages.predicate_ids().any(|at| !known.contains(&at)) {
                return Ok(false);
            }
        }
        if self.stages.has_sets() && !self.stages.shares_chain(&actual.stages) {
            return Ok(false);
        }
        if self.correction.is_some() || self.policy_guarantees_all() {
            return Ok(true);
        }
        if (self.integer.is_some() || self.float.is_some()) && self.structure != actual.structure {
            return Ok(false);
        }
        match self.ty {
            Type::Int | Type::Char => {
                let Some(target) = &self.bounds else {
                    return Ok(true);
                };
                let Some(source) = &actual.bounds else {
                    return Ok(false);
                };
                budget.charge_domain(source.cost().saturating_add(target.cost()), at)?;
                let outside = source.difference(target);
                Ok(!outside.inverted() && outside.minimum().is_none())
            }
            Type::Array(_) => {
                if self.stages.has_array_rules() && self.structure != actual.structure {
                    return Ok(false);
                }
                Ok(self
                    .element
                    .as_ref()
                    .zip(actual.element.as_ref())
                    .is_some_and(|(a, b)| a.same_component(b)))
            }
            Type::String => actual.text.implies(&self.text, at, budget),
            Type::Bool | Type::Float => Ok(true),
            Type::Rational => {
                let Some(target) = &self.rational else {
                    return Ok(true);
                };
                let all = RationalSet::all();
                let source = actual.rational.as_deref().unwrap_or(&all);
                budget.charge_domain(source.points.len() + target.points.len(), at)?;
                Ok(source.combine(target, SetOp::Difference).empty())
            }
            Type::Record(_) => {
                let Some((want, have)) = self.fields.as_ref().zip(actual.fields.as_ref()) else {
                    return Ok(false);
                };
                if want.len() != have.len() {
                    return Ok(false);
                }
                for ((name, expected), (other, source)) in want.iter().zip(have.iter()) {
                    if name != other
                        || expected.ty != source.ty
                        || expected.name != source.name
                        || !expected.guaranteed_by(source, at, budget)?
                    {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Type::Enum(_) => Ok(self.enum_origin == actual.enum_origin),
        }
    }
}
// None reserves a declared name whose prerequisites failed. It must not
// produce another UnknownType or expose an incomplete domain to a user.
pub(super) type Types<'a> = HashMap<&'a str, Option<Domain<'a>>>;
pub(super) fn resolve<'a>(
    types: &Types<'a>,
    Name(name, span): Name<'a>,
) -> Result<Option<Domain<'a>>> {
    let width = FixedInt::parse(name);
    let ty = match name {
        _ if width.is_some() => Type::Int,
        "void" => {
            return Err(span.error(
                DiagnosticCode::InvalidDeclaration,
                "void is not a value type",
            ));
        }
        "int" => Type::Int,
        "rational" => Type::Rational,
        "float" => Type::Float,
        "bool" => Type::Bool,
        "string" => Type::String,
        "char" => Type::Char,
        _ => {
            return types.get(name).cloned().ok_or_else(|| {
                span.error(
                    DiagnosticCode::UnknownType,
                    format!("unknown type '{name}'"),
                )
            });
        }
    };
    Ok(Some(Domain::plain(ty, width)))
}

// Account for work over interval boundaries, never over individual values.
// Aliases share immutable sets, including when scopes fork.
#[derive(Clone)]
pub(super) struct Budget {
    remaining: usize,
    record_layouts: HashMap<Vec<(String, Type)>, usize>,
    pub(super) record_write_order: HashMap<Span, Vec<usize>>,
    pub(super) exhausted: Option<Span>,
}
impl Default for Budget {
    fn default() -> Self {
        Self {
            remaining: 1_048_576,
            record_layouts: HashMap::new(),
            record_write_order: HashMap::new(),
            exhausted: None,
        }
    }
}
impl Budget {
    // Anonymous record positions must agree even across independent array
    // literals and function signatures. Nominal types are checked separately.
    pub(super) fn record_layout(&mut self, at: Span, fields: &mut [(&str, Domain<'_>)]) -> Type {
        if !fields.windows(2).all(|pair| pair[0].0 <= pair[1].0) {
            let names: Vec<_> = fields.iter().map(|(name, _)| *name).collect();
            fields.sort_by(|a, b| a.0.cmp(b.0));
            self.record_write_order.entry(at).or_insert_with(|| {
                names
                    .into_iter()
                    .map(|name| {
                        fields
                            .binary_search_by_key(&name, |(n, _)| *n)
                            .expect("record field")
                    })
                    .collect()
            });
        }
        let layout = fields
            .iter()
            .map(|(name, field)| (name.to_string(), field.ty))
            .collect();
        Type::Record(*self.record_layouts.entry(layout).or_insert(at.0))
    }
    pub(super) fn match_pattern(
        &mut self,
        pattern: &crate::Pattern,
        text: &str,
        at: Span,
    ) -> Result<bool> {
        pattern
            .match_with_budget(text, &mut self.remaining)
            .map_err(|_| {
                self.exhausted.get_or_insert(at);
                at.limit()
            })
    }
    pub(super) fn charge_domain(&mut self, n: usize, at: Span) -> Result<()> {
        self.remaining = self.remaining.checked_sub(n).ok_or_else(|| {
            self.exhausted.get_or_insert(at);
            at.limit()
        })?;
        Ok(())
    }
}

fn atom<'a>(
    types: &Types<'a>,
    name: Name<'a>,
    constraint: Option<&Constraint>,
    budget: &mut Budget,
) -> Result<Option<Domain<'a>>> {
    let Some(mut d) = resolve(types, name)? else {
        return Ok(None);
    };
    if constraint.is_some() && d.stages.has_predicates() {
        d.post_predicate_constraints = true;
    }
    if d.element.is_some() {
        if let Some(constraint) = constraint {
            return array_domain(d, constraint, name.1, budget);
        }
    }
    if d.ty == Type::Rational {
        let span_set = constraint.and_then(RationalSet::from_constraint);
        if let Some((at, set)) = span_set {
            let set = Arc::new(set);
            d.stages.push(ValidationStage::Rational(set.clone()));
            d.rational = Some(if let Some(parent) = d.rational {
                budget.charge_domain(parent.points.len() + set.points.len(), at)?;
                Arc::new(parent.combine(&set, SetOp::Intersection))
            } else {
                set
            });
            d.correction = None;
            d.policy = None;
            return Ok(Some(d));
        }
    }
    if let Some(constraint) = constraint {
        let key = match constraint {
            Constraint::Bounds { base, ranges, .. } => format!("{base:?}:{ranges:?}"),
            Constraint::Integer(_, base, ranges) => format!("{base:?}:{ranges:?}"),
            Constraint::Float(_, ranges) => format!("float:{ranges:?}"),
            Constraint::Text(_, rules) => {
                let mut keys = rules
                    .iter()
                    .map(|rule| match rule.as_ref() {
                        TextRule::Bytes(a, b) => format!("bytes:{a}:{b}"),
                        TextRule::Len(a, b) => format!("len:{a}:{b}"),
                        TextRule::Prefix(s) => format!("prefix:{s:?}"),
                        TextRule::Suffix(s) => format!("suffix:{s:?}"),
                        TextRule::CharsExpr(expr) => format!("chars:{}", expr.key()),
                        TextRule::Chars(_, key) => format!("chars:{key}"),
                        TextRule::Pattern(pattern) => format!("pattern:{:?}", pattern.source),
                        TextRule::Unique(value) => format!("unique:{value}"),
                        TextRule::Sorted(order) => format!("sorted:{order:?}"),
                    })
                    .collect::<Vec<_>>();
                keys.sort();
                format!("text:{keys:?}")
            }
            _ => String::new(),
        };
        if !key.is_empty() {
            d.structure = Some(format!("{};{key}", d.structure.as_deref().unwrap_or("")).into());
        }
    }
    let (span, ranges) = match constraint {
        None => return Ok(Some(d)),
        Some(Constraint::Invalid(at, reason)) => {
            return Err(at.error(DiagnosticCode::InvalidDeclaration, *reason));
        }
        Some(Constraint::Unsupported(at, feature)) => return Err(at.gap(feature)),
        Some(Constraint::Extended { at, base, .. }) if *base == d.ty => {
            return Err(at.gap("extended range"));
        }
        Some(Constraint::Other(at)) if matches!(d.ty, Type::Int | Type::Char | Type::Rational) => {
            return Err(at.error(
                DiagnosticCode::InvalidDeclaration,
                "alternatives must match the base type",
            ));
        }
        Some(Constraint::Other(at)) => return Err(at.gap("other scalar alternatives")),
        Some(Constraint::Integer(span, base, ranges)) if *base == d.ty => {
            let predicate = Arc::new(IntegerPredicate::Ranges(ranges.clone().into()));
            let all = if d.ty == Type::Char {
                Arc::new(IntegerSet::from_intervals(vec![(
                    0.into(),
                    0x10f7ffu32.into(),
                )]))
            } else {
                Arc::new(IntegerSet::all())
            };
            let parent = d.integer.clone().unwrap_or_else(|| {
                Arc::new(IntegerPredicate::Set(
                    d.bounds.clone().unwrap_or_else(|| all.clone()),
                ))
            });
            d.integer = Some(Arc::new(IntegerPredicate::Combine(
                SetOp::Intersection,
                parent,
                predicate.clone(),
            )));
            d.stages.push(ValidationStage::Integer(predicate));
            let finite = ranges
                .iter()
                .map(|range| {
                    let mut lo = range.lo.clone()?;
                    let mut hi = range.hi.clone()?;
                    if !range.include_lo {
                        lo += 1u8;
                    }
                    if !range.include_hi {
                        hi -= 1u8;
                    }
                    Some((lo, hi))
                })
                .collect::<Option<Vec<_>>>();
            let envelope =
                Arc::new(finite.map_or_else(|| (*all).clone(), IntegerSet::from_intervals));
            d.bounds = Some(if let Some(parent) = d.bounds {
                budget.charge_domain(parent.cost() + envelope.cost(), *span)?;
                Arc::new(parent.intersection(&envelope))
            } else {
                envelope
            });
            d.correction = None;
            d.policy = None;
            return Ok(Some(d));
        }
        Some(Constraint::Float(_, ranges)) if d.ty == Type::Float => {
            let predicate = Arc::new(FloatPredicate::Ranges(ranges.clone().into()));
            d.float = Some(match d.float {
                Some(parent) => Arc::new(FloatPredicate::Intersection(parent, predicate.clone())),
                None => predicate.clone(),
            });
            d.stages.push(ValidationStage::Float(predicate));
            d.correction = None;
            d.policy = None;
            return Ok(Some(d));
        }
        Some(Constraint::Text(span, rules)) if d.ty == Type::String => {
            if rules
                .iter()
                .any(|rule| matches!(rule.as_ref(), TextRule::Unique(_) | TextRule::Sorted(_)))
            {
                return Err(span.error(
                    DiagnosticCode::InvalidDeclaration,
                    "unique and sorted apply only to arrays",
                ));
            }
            let mut resolved = Vec::with_capacity(rules.len());
            for rule in rules {
                if let TextRule::CharsExpr(expr) = rule.as_ref() {
                    let Some(set) = char_domain(types, expr, budget)? else {
                        return Ok(None);
                    };
                    resolved.push(Rc::new(TextRule::Chars(set, expr.key().into())));
                } else {
                    resolved.push(rule.clone());
                }
            }
            d.text.refine(&resolved, *span, budget)?;
            d.stages
                .push(ValidationStage::Text(text::TextRules::from_rules(
                    &resolved,
                )));
            return Ok(Some(d));
        }
        Some(Constraint::Bounds { span, base, ranges }) if *base == d.ty => (*span, ranges),
        Some(
            Constraint::Bounds { span, .. }
            | Constraint::Integer(span, ..)
            | Constraint::Float(span, _)
            | Constraint::Rational(span, _)
            | Constraint::Text(span, _)
            | Constraint::Array(span, _)
            | Constraint::Extended { span, .. },
        ) => {
            return Err(span.error(
                DiagnosticCode::InvalidDeclaration,
                "constraint does not apply to this type",
            ));
        }
    };
    let set = Arc::new(IntegerSet::from_intervals(ranges.clone()));
    d.stages.push(ValidationStage::Bounds(set.clone()));
    d.bounds = Some(if let Some(parent) = d.bounds {
        budget.charge_domain(parent.cost() + set.cost(), span)?;
        Arc::new(parent.intersection(&set))
    } else {
        set
    });
    d.correction = None;
    d.policy = None;
    Ok(Some(d))
}

fn char_domain(
    types: &Types<'_>,
    expr: &CharExpr,
    budget: &mut Budget,
) -> Result<Option<Arc<IntegerSet>>> {
    let mut stack: Vec<Arc<IntegerSet>> = Vec::new();
    for part in &expr.0 {
        match part {
            CharPart::Atom(name, at, constraint) => {
                if FixedInt::parse(name).is_some()
                    || matches!(
                        name.as_str(),
                        "int" | "rational" | "float" | "bool" | "string" | "void"
                    )
                {
                    return Err(at.error(
                        DiagnosticCode::WrongType,
                        "chars requires a character domain",
                    ));
                }
                let parent = if name == "char" {
                    None
                } else {
                    let Some(domain) = types.get(name.as_str()) else {
                        return Err(at.error(
                            DiagnosticCode::UnknownType,
                            format!("unknown type '{name}'"),
                        ));
                    };
                    let Some(domain) = domain else {
                        return Ok(None);
                    };
                    if domain.ty != Type::Char {
                        return Err(at.error(
                            DiagnosticCode::WrongType,
                            "chars requires a character domain",
                        ));
                    }
                    if domain.stages.has_predicates() || domain.post_predicate_constraints {
                        return Err(at.gap("character domains with predicates"));
                    }
                    domain.bounds.as_ref()
                };
                let mut set = parent.cloned().unwrap_or_else(|| {
                    Arc::new(IntegerSet::from_intervals(vec![(
                        0.into(),
                        0x10f7ffu32.into(),
                    )]))
                });
                if let Some(constraint) = constraint {
                    match constraint {
                        Constraint::Bounds {
                            base: Type::Char,
                            ranges,
                            span,
                        } => {
                            let refinement = IntegerSet::from_intervals(ranges.clone());
                            budget.charge_domain(set.cost() + refinement.cost(), *span)?;
                            set = Arc::new(set.intersection(&refinement));
                        }
                        Constraint::Integer(span, Type::Char, ranges) => {
                            let intervals = ranges
                                .iter()
                                .map(|range| {
                                    let mut lo = range.lo.clone().unwrap_or(BigInt::ZERO);
                                    let mut hi = range
                                        .hi
                                        .clone()
                                        .unwrap_or_else(|| BigInt::from(0x10f7ffu32));
                                    if !range.include_lo {
                                        lo += 1u8;
                                    }
                                    if !range.include_hi {
                                        hi -= 1u8;
                                    }
                                    (lo, hi)
                                })
                                .collect();
                            let refinement = IntegerSet::from_intervals(intervals);
                            budget.charge_domain(set.cost() + refinement.cost(), *span)?;
                            set = Arc::new(set.intersection(&refinement));
                        }
                        Constraint::Unsupported(span, name) => return Err(span.gap(name)),
                        Constraint::Invalid(span, reason) => {
                            return Err(span.error(DiagnosticCode::InvalidDeclaration, *reason));
                        }
                        Constraint::Extended { at, .. } => return Err(at.gap("extended range")),
                        Constraint::Bounds { span, .. }
                        | Constraint::Integer(span, ..)
                        | Constraint::Float(span, _)
                        | Constraint::Text(span, _)
                        | Constraint::Array(span, _)
                        | Constraint::Rational(span, _)
                        | Constraint::Other(span) => {
                            return Err(span.error(
                                DiagnosticCode::InvalidDeclaration,
                                "constraint does not apply to character domain",
                            ));
                        }
                    }
                }
                stack.push(set);
            }
            CharPart::Combine(op, at) => {
                let right = stack.pop().expect("parsed set operand");
                let left = stack.pop().expect("parsed set operand");
                budget.charge_domain(left.cost() + right.cost(), *at)?;
                stack.push(Arc::new(match op {
                    SetOp::Union => left.union(&right),
                    SetOp::Intersection => left.intersection(&right),
                    SetOp::Difference => left.difference(&right),
                }));
            }
            CharPart::Other(at) => {
                return Err(at.error(
                    DiagnosticCode::WrongType,
                    "chars requires a character domain",
                ));
            }
        }
    }
    Ok(stack.pop())
}

fn combine<'a>(
    a: Domain<'a>,
    b: Domain<'a>,
    op: SetOp,
    at: Span,
    budget: &mut Budget,
    functions: &predicates::ClosedFunctions<'a>,
) -> Result<Domain<'a>> {
    let compatible = match (a.ty, b.ty) {
        (Type::Array(_), Type::Array(_)) => a
            .element
            .as_ref()
            .zip(b.element.as_ref())
            .is_some_and(|(left, right)| left.same_component(right)),
        (Type::Record(_), Type::Record(_)) => {
            a.fields
                .as_ref()
                .zip(b.fields.as_ref())
                .is_some_and(|(left, right)| {
                    left.len() == right.len()
                        && left.iter().zip(right.iter()).all(
                            |((left_name, left), (right_name, right))| {
                                left_name == right_name && left.same_component(right)
                            },
                        )
                })
        }
        (Type::Enum(_), Type::Enum(_)) => a.enum_origin == b.enum_origin,
        _ => a.ty == b.ty,
    };
    if !compatible {
        return Err(at.error(DiagnosticCode::WrongType, "incompatible set operands"));
    }
    finite::zero_invariant(&a, functions, at, budget)?;
    finite::zero_invariant(&b, functions, at, budget)?;
    if a.stages.has_predicates()
        || b.stages.has_predicates()
        || !matches!(a.ty, Type::Int | Type::Char | Type::Rational)
    {
        budget.charge_domain(a.stages.len + b.stages.len + 1, at)?;
        let mut result = Domain::plain(a.ty, a.width.filter(|_| a.width == b.width));
        result.element = a.element.clone();
        result.fields = a.fields.clone();
        result.variants = a.variants.clone();
        result.enum_weights = a.enum_weights.clone();
        result.enum_names = a.enum_names.clone();
        result.enum_origin = a.enum_origin;
        result.annotation = a.annotation;
        result.stages = ValidationStages::default();
        result
            .stages
            .push(ValidationStage::Set(op, Rc::new(a), Rc::new(b)));
        return Ok(result);
    }
    if a.ty == Type::Rational {
        let all = RationalSet::all();
        let left = a.rational.as_deref().unwrap_or(&all);
        let right = b.rational.as_deref().unwrap_or(&all);
        budget.charge_domain(left.points.len() + right.points.len(), at)?;
        let set = Arc::new(left.combine(right, op));
        let mut result = resolve(&HashMap::new(), Name("rational", at))?.unwrap();
        result.stages.push(ValidationStage::Rational(set.clone()));
        result.rational = Some(set);
        return Ok(result);
    }
    if !matches!(a.ty, Type::Int | Type::Char) {
        return Err(at.gap("non-integer set operation"));
    }
    let all = if a.ty == Type::Char {
        IntegerSet::from_intervals(vec![(0.into(), 0x10f7ffu32.into())])
    } else {
        IntegerSet::all()
    };
    let custom = a.integer.is_some() || b.integer.is_some();
    let left_exact = a.integer.clone().unwrap_or_else(|| {
        Arc::new(IntegerPredicate::Set(
            a.bounds.clone().unwrap_or_else(|| Arc::new(all.clone())),
        ))
    });
    let right_exact = b.integer.clone().unwrap_or_else(|| {
        Arc::new(IntegerPredicate::Set(
            b.bounds.clone().unwrap_or_else(|| Arc::new(all.clone())),
        ))
    });
    let left = a.bounds.as_deref().unwrap_or(&all);
    let right = b.bounds.as_deref().unwrap_or(&all);
    budget.charge_domain(left.cost() + right.cost(), at)?;
    let set = match op {
        SetOp::Union => left.union(right),
        SetOp::Intersection => left.intersection(right),
        SetOp::Difference if custom => left.clone(),
        SetOp::Difference => left.difference(right),
    };
    let set = Arc::new(set);
    let mut stages = ValidationStages::default();
    let integer = custom.then(|| Arc::new(IntegerPredicate::Combine(op, left_exact, right_exact)));
    if let Some(predicate) = &integer {
        stages.push(ValidationStage::Integer(predicate.clone()));
    } else {
        stages.push(ValidationStage::Bounds(set.clone()));
    }
    Ok(Domain {
        ty: a.ty,
        width: a.width.filter(|_| a.width == b.width),
        name: None,
        annotation: None,
        element: None,
        fields: None,
        variants: None,
        enum_weights: None,
        enum_names: Arc::new(vec![]),
        enum_origin: None,
        family_members: None,
        family_root: None,
        structure: Some(
            format!(
                "combine:{}:{}:{}",
                op as u8,
                a.structure.as_deref().unwrap_or(""),
                b.structure.as_deref().unwrap_or("")
            )
            .into(),
        ),
        stages,
        post_predicate_constraints: false,
        correction: None,
        policy: None,
        text: Default::default(),
        bounds: Some(set),
        integer,
        float: None,
        rational: None,
    })
}

fn excludes_nan(domain: &Domain<'_>, at: Span, budget: &mut Budget) -> Result<bool> {
    let nan = Value::Float(crate::Binary64::new(f64::NAN));
    let functions = predicates::ClosedFunctions::default();
    if domain.stages.has_sets() {
        return Ok(finite::admits(&nan, domain, &functions, at, budget)? == Some(false));
    }
    let stages = domain.stages.ordered(at, budget)?;
    // Every explicit float range excludes NaN, regardless of predicate order.
    if stages
        .iter()
        .any(|stage| matches!(stage, ValidationStage::Float(_)))
    {
        return Ok(true);
    }
    for stage in stages {
        if let ValidationStage::Predicate(_, predicate) = stage {
            if predicates::evaluate_closed(predicate, &nan, domain, &functions, budget)?
                == Some(false)
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn has_equality(domain: &Domain<'_>, at: Span, budget: &mut Budget) -> Result<bool> {
    match domain.ty {
        Type::Float => excludes_nan(domain, at, budget),
        Type::Record(_) => {
            let Some(fields) = domain.fields.as_ref() else {
                return Ok(false);
            };
            for (_, field) in fields.iter() {
                if !has_equality(field, at, budget)? {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        Type::Array(_) => match domain.element.as_ref() {
            Some(element) => has_equality(element, at, budget),
            None => Ok(false),
        },
        _ => Ok(true),
    }
}

fn has_order(domain: &Domain<'_>, at: Span, budget: &mut Budget) -> Result<bool> {
    match domain.ty {
        Type::Int | Type::Rational | Type::Bool | Type::String | Type::Char => Ok(true),
        Type::Float => excludes_nan(domain, at, budget),
        Type::Array(_) => match domain.element.as_ref() {
            Some(element) => has_order(element, at, budget),
            None => Ok(false),
        },
        Type::Record(_) | Type::Enum(_) => Ok(false),
    }
}

fn membership_compatible(expected: &Domain<'_>, actual: &Domain<'_>) -> bool {
    match (expected.ty, actual.ty) {
        (Type::Record(_), Type::Record(_)) => {
            let (Some(want), Some(have)) = (expected.fields.as_ref(), actual.fields.as_ref())
            else {
                return false;
            };
            want.len() == have.len()
                && want.iter().all(|(name, target)| {
                    have.iter()
                        .find(|(other, _)| other == name)
                        .is_some_and(|(_, source)| membership_compatible(target, source))
                })
        }
        (Type::Array(_), Type::Array(_)) => expected
            .element
            .as_ref()
            .zip(actual.element.as_ref())
            .is_some_and(|(want, have)| membership_compatible(want, have)),
        (Type::Enum(_), Type::Enum(_)) => expected.enum_origin == actual.enum_origin,
        (want, have) => want == have,
    }
}

fn array_domain<'a>(
    mut domain: Domain<'a>,
    constraint: &Constraint,
    at: Span,
    budget: &mut Budget,
) -> Result<Option<Domain<'a>>> {
    let (span, parsed) = match constraint {
        Constraint::Array(span, rules) => (*span, rules),
        Constraint::Text(span, parsed) => {
            let rules = parsed
                .iter()
                .map(|rule| match rule.as_ref() {
                    TextRule::Len(lo, hi) => Some(ArrayRule::Len(lo.clone(), hi.clone())),
                    TextRule::Unique(value) => Some(ArrayRule::Unique(*value)),
                    TextRule::Sorted(order) => Some(ArrayRule::Sorted(*order)),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| {
                    span.error(
                        DiagnosticCode::InvalidDeclaration,
                        "only len, unique and sorted apply to arrays",
                    )
                })?;
            return array_domain(domain, &Constraint::Array(*span, rules), at, budget);
        }
        Constraint::Invalid(span, reason) => {
            return Err(span.error(DiagnosticCode::InvalidDeclaration, *reason));
        }
        Constraint::Unsupported(span, feature) => return Err(span.gap(feature)),
        Constraint::Bounds { span, .. }
        | Constraint::Integer(span, ..)
        | Constraint::Float(span, _)
        | Constraint::Rational(span, _)
        | Constraint::Extended { span, .. }
        | Constraint::Other(span) => {
            return Err(span.error(
                DiagnosticCode::InvalidDeclaration,
                "constraint does not apply to arrays",
            ));
        }
    };
    let mut rules = ArrayRules::default();
    for rule in parsed {
        match rule {
            ArrayRule::Len(lo, hi) => rules.len = Some((lo.clone(), hi.clone())),
            ArrayRule::Unique(value) => rules.unique = *value,
            ArrayRule::Sorted(order) => rules.sorted = Some(*order),
        }
    }
    let element = domain.element.as_deref().expect("array element");
    if rules.unique && !has_equality(element, span, budget)? {
        return Err(span.error(
            DiagnosticCode::InvalidDeclaration,
            "unique requires Eq on the array element type",
        ));
    }
    if rules.sorted.is_some() && !has_order(element, span, budget)? {
        return Err(span.error(
            DiagnosticCode::InvalidDeclaration,
            "sorted requires Ord on the array element type",
        ));
    }
    domain.annotation.get_or_insert(at);
    domain.structure = Some(
        format!(
            "{};array:{}",
            domain.structure.as_deref().unwrap_or(""),
            rules.key()
        )
        .into(),
    );
    let rules = Arc::new(rules);
    domain.stages.push(ValidationStage::Array(rules));
    Ok(Some(domain))
}

pub(super) fn domain<'a>(
    types: &Types<'a>,
    expr: &TypeExpr<'a>,
    errors: &mut Vec<Diagnostic>,
    budget: &mut Budget,
) -> Option<Domain<'a>> {
    domain_with_functions(
        types,
        expr,
        errors,
        budget,
        &predicates::ClosedFunctions::default(),
    )
}

pub(super) fn domain_with_functions<'a>(
    types: &Types<'a>,
    expr: &TypeExpr<'a>,
    errors: &mut Vec<Diagnostic>,
    budget: &mut Budget,
    functions: &predicates::ClosedFunctions<'a>,
) -> Option<Domain<'a>> {
    let mut stack = Vec::new();
    for part in &expr.0 {
        if budget.exhausted.is_some() {
            return None;
        }
        let value = match part {
            TypePart::Atom(name, c) => {
                record(errors, atom(types, *name, c.as_ref(), budget)).flatten()
            }
            TypePart::Record(fields, at) => {
                let resolved = fields
                    .iter()
                    .map(|field| {
                        field
                            .ty
                            .as_ref()
                            .and_then(|ty| {
                                domain_with_functions(types, ty, errors, budget, functions)
                            })
                            .map(|d| (field.name.0, d))
                    })
                    .collect::<Option<Vec<_>>>();
                resolved.map(|mut fields| Domain {
                    ty: budget.record_layout(*at, &mut fields),
                    width: None,
                    name: None,
                    annotation: Some(*at),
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
                })
            }
            TypePart::Enum(variants, weights, at) => {
                let mut seen = HashMap::new();
                for variant in variants {
                    if let Some(first) = seen.insert(variant.0, variant.1) {
                        errors.push(
                            variant
                                .1
                                .error(
                                    DiagnosticCode::DuplicateBinding,
                                    format!("duplicate enum variant '{}'", variant.0),
                                )
                                .related(first, "first variant"),
                        );
                    }
                }
                Some(Domain {
                    ty: Type::Enum(at.0),
                    width: None,
                    name: None,
                    annotation: None,
                    element: None,
                    fields: None,
                    variants: Some(Arc::new(variants.iter().map(|variant| variant.0).collect())),
                    enum_weights: Some(Arc::new(weights.clone())),
                    enum_names: Arc::new(vec![]),
                    enum_origin: Some(at.0),
                    family_members: None,
                    family_root: None,
                    structure: None,
                    stages: Default::default(),
                    post_predicate_constraints: false,
                    text: Default::default(),
                    rational: None,
                    bounds: None,
                    integer: None,
                    float: None,
                    correction: None,
                    policy: None,
                })
            }
            TypePart::Array(element, at, constraint) => domain_with_functions(
                types, element, errors, budget, functions,
            )
            .and_then(|element| {
                let mut array = Domain::array(element);
                array.annotation = Some(*at);
                if let Some(constraint) = constraint {
                    record(
                        errors,
                        array_domain(array, constraint.as_ref(), *at, budget),
                    )
                    .flatten()
                } else {
                    Some(array)
                }
            }),
            TypePart::Combine(op, at) => {
                let b = stack.pop().unwrap();
                let a: Option<Domain> = stack.pop().unwrap();
                a.zip(b)
                    .and_then(|(a, b)| record(errors, combine(a, b, *op, *at, budget, functions)))
            }
        };
        stack.push(value);
    }
    stack.pop().unwrap()
}

fn declared<'a>(
    types: &Types<'a>,
    d: &Decl<'a>,
    errors: &mut Vec<Diagnostic>,
    budget: &mut Budget,
    functions: &predicates::ClosedFunctions<'a>,
) -> Option<Domain<'a>> {
    let mut ty = domain_with_functions(types, &d.ty, errors, budget, functions)?;
    if let Some(names) = &d.family_members {
        ty.family_members = validate_family(types, names, d.name, errors, budget, functions);
        ty.family_members.as_ref()?;
        ty.family_root = Some(d.name.0);
    }
    if ty.family_members.is_some()
        && d.family_members.is_none()
        && (d.policy.is_some() || d.correction.is_some())
    {
        errors.push(d.name.1.error(
            DiagnosticCode::InvalidPolicy,
            "a family refinement cannot declare a boundary policy",
        ));
        return None;
    }
    ty.name = Some(d.name.0);
    if matches!(ty.ty, Type::Record(_)) {
        ty.ty = Type::Record(d.name.1.0);
    }
    if matches!(ty.ty, Type::Enum(_)) {
        Arc::make_mut(&mut ty.enum_names).push(d.name.0);
    }
    if let Some(predicate) = &d.predicate {
        ty.stages
            .push(ValidationStage::Predicate(predicate.0, predicate.1.clone()));
    }
    ty.correction = d.correction.map(|(kind, _)| kind);
    ty.policy = d.policy.clone();
    if let Some((kind, span)) = d.correction {
        if ty.ty != Type::Int || !ty.bounds.as_deref().is_some_and(IntegerSet::contiguous) {
            let policy = match kind {
                Correction::Wrap => "wrap",
                Correction::Clamp => "clamp",
                Correction::Bounce => "bounce",
            };
            errors.push(span.error(
                DiagnosticCode::InvalidPolicy,
                format!("{policy} requires a nonempty closed integer interval"),
            ));
            return None;
        }
    }
    if let Some(policy) = &d.policy {
        for (action, span) in policy.underflow.iter().chain(policy.overflow.iter()) {
            let ordered = ty.ty == Type::Int
                && ty.bounds.as_deref().and_then(IntegerSet::minimum).is_some()
                && ty.bounds.as_deref().and_then(IntegerSet::maximum).is_some();
            if !ordered {
                errors.push(span.error(
                    DiagnosticCode::InvalidPolicy,
                    "directional actions require a nonempty bounded integer domain",
                ));
                return None;
            }
            if matches!(action, BoundaryAction::Builtin(_))
                && !ty.bounds.as_deref().is_some_and(IntegerSet::contiguous)
            {
                errors.push(span.error(
                    DiagnosticCode::InvalidPolicy,
                    "built-in correction requires a contiguous integer interval",
                ));
                return None;
            }
        }
    }
    Some(ty)
}

fn validate_family<'a>(
    types: &Types<'a>,
    names: &[Name<'a>],
    family: Name<'a>,
    errors: &mut Vec<Diagnostic>,
    budget: &mut Budget,
    functions: &predicates::ClosedFunctions<'a>,
) -> Option<Rc<Vec<(Name<'a>, Domain<'a>)>>> {
    let mut members: Vec<(Name<'a>, Domain<'a>)> = Vec::with_capacity(names.len());
    let mut indices = HashMap::new();
    let mut first = HashMap::new();
    for &name in names {
        if let Some(&prior) = first.get(name.0) {
            errors.push(
                name.1
                    .error(DiagnosticCode::DuplicateBinding, "duplicate family member")
                    .related(prior, "first member"),
            );
            return None;
        }
        first.insert(name.0, name.1);
        let mut member = types.get(name.0).and_then(Option::as_ref)?.clone();
        if member.ty != Type::Int || member.family_members.is_some() {
            errors.push(name.1.error(
                DiagnosticCode::InvalidDeclaration,
                "family members require nonempty integer domains",
            ));
            return None;
        }
        // A set involving a predicate has no interval envelope. Its finite
        // admitted values still provide an exact routing boundary.
        if member.bounds.is_none()
            || member.stages.has_predicates()
            || member.integer.is_some()
            || member.stages.has_sets()
        {
            match record(
                errors,
                finite::values(&member, functions, name.1, budget, true),
            )? {
                Some(values) if !values.is_empty() => {
                    if member.bounds.is_none() {
                        let points = values
                            .into_iter()
                            .map(|value| match value {
                                Value::Int(value) => Some((value.clone(), value)),
                                _ => None,
                            })
                            .collect::<Option<Vec<_>>>()?;
                        member.bounds = Some(Arc::new(IntegerSet::from_intervals(points)));
                    }
                }
                Some(_) => {
                    errors.push(name.1.error(
                        DiagnosticCode::InvalidDeclaration,
                        "family members must admit at least one value",
                    ));
                    return None;
                }
                None => {
                    errors.push(name.1.error(
                        DiagnosticCode::MissingEvidence,
                        "cannot establish a nonempty family member",
                    ));
                    return None;
                }
            }
        }
        if member
            .bounds
            .as_ref()
            .is_none_or(|bounds| bounds.cardinality() == Some(BigInt::ZERO))
        {
            errors.push(name.1.error(
                DiagnosticCode::InvalidDeclaration,
                "family members require nonempty integer domains",
            ));
            return None;
        }
        if let Some((_, prior)) = members.first() {
            if member.width != prior.width {
                errors.push(name.1.error(
                    DiagnosticCode::InvalidDeclaration,
                    "family members require the same integer primitive",
                ));
                return None;
            }
        }
        for (earlier, previous) in &members {
            let overlap = member
                .bounds
                .as_ref()
                .unwrap()
                .intersection(previous.bounds.as_ref().unwrap());
            budget
                .charge_domain(overlap.cost(), name.1)
                .map_err(|error| errors.push(error))
                .ok()?;
            let intersects = if overlap.cardinality() == Some(BigInt::ZERO) {
                false
            } else if member.stages.has_predicates()
                || previous.stages.has_predicates()
                || member.stages.has_sets()
                || previous.stages.has_sets()
                || member.integer.is_some()
                || previous.integer.is_some()
            {
                let actual = record(
                    errors,
                    finite::values(&member, functions, name.1, budget, true),
                )?;
                let earlier_values = record(
                    errors,
                    finite::values(previous, functions, earlier.1, budget, true),
                )?;
                let (Some(actual), Some(earlier_values)) = (actual, earlier_values) else {
                    errors.push(name.1.error(
                        DiagnosticCode::MissingEvidence,
                        "cannot establish disjoint family member domains",
                    ));
                    return None;
                };
                actual.iter().any(|value| earlier_values.contains(value))
            } else {
                true
            };
            if intersects {
                errors.push(name.1.error(
                    DiagnosticCode::InvalidDeclaration,
                    format!("family members '{}' and '{}' overlap", earlier.0, name.0),
                ));
                return None;
            }
        }
        indices.insert(name.0, members.len());
        members.push((name, member));
    }
    let mut edges = vec![Vec::new(); members.len()];
    for (index, (_, member)) in members.iter().enumerate() {
        let Some(policy) = &member.policy else {
            continue;
        };
        for (action, span) in policy.underflow.iter().chain(policy.overflow.iter()) {
            let BoundaryAction::Evolve(target) = action else {
                continue;
            };
            let Some(&to) = indices.get(target.0) else {
                errors.push(span.error(
                    DiagnosticCode::InvalidPolicy,
                    format!(
                        "transition target '{}' is not in family '{}'",
                        target.0, family.0
                    ),
                ));
                return None;
            };
            if to == index {
                errors.push(span.error(
                    DiagnosticCode::InvalidPolicy,
                    "a transition must change family member",
                ));
                return None;
            }
            edges[index].push(to);
            edges[to].push(index);
        }
    }
    let mut seen = vec![false; members.len()];
    let mut stack = vec![0];
    while let Some(index) = stack.pop() {
        if seen[index] {
            continue;
        }
        seen[index] = true;
        stack.extend(edges[index].iter().copied());
    }
    if seen.contains(&false) {
        errors.push(family.1.error(
            DiagnosticCode::InvalidDeclaration,
            "family transition graph must be connected",
        ));
        return None;
    }
    Some(Rc::new(members))
}

pub(super) fn declarations<'a>(
    file: &File<'a>,
    errors: &mut Vec<Diagnostic>,
    budget: &mut Budget,
    invalid_types: &HashSet<&'a str>,
    require_entry: bool,
) -> Types<'a> {
    let closed_functions = predicates::closed_functions(file);
    let mut index: HashMap<&str, &Decl> = HashMap::new();
    let mut types: Types<'a> = invalid_types.iter().map(|&name| (name, None)).collect();
    for decl in &file.decls {
        let Name(name, _) = decl.name;
        if index.contains_key(name) {
            continue;
        }
        index.insert(name, decl);
    }

    // Multiple operands turn alias chains into a directed graph. Iterative
    // Kosaraju traversal keeps long forward-reference chains off the stack.
    let count = file.decls.len();
    let ids: HashMap<_, _> = file
        .decls
        .iter()
        .enumerate()
        .filter(|(_, d)| !types.contains_key(d.name.0))
        .map(|(i, d)| (d.name.0, i))
        .collect();
    let mut edges = vec![vec![]; count];
    let mut reverse = vec![vec![]; count];
    for (i, d) in file.decls.iter().enumerate() {
        if !ids.contains_key(d.name.0) {
            continue;
        }
        for name in &d.dependencies {
            if let Some(&j) = ids.get(name.0) {
                edges[i].push(j);
                reverse[j].push(i);
            } else if !matches!(
                name.0,
                "int" | "rational" | "float" | "bool" | "string" | "char" | "void"
            ) && FixedInt::parse(name.0).is_none()
                && !index.contains_key(name.0)
                && !invalid_types.contains(name.0)
                && !d
                    .ty
                    .0
                    .iter()
                    .any(|part| matches!(part, TypePart::Atom(direct, _) if direct.1 == name.1))
            {
                errors.push(name.1.error(
                    DiagnosticCode::UnknownType,
                    format!("unknown type '{}'", name.0),
                ));
            }
        }
    }
    let mut order = vec![];
    let mut seen = vec![false; count];
    for start in 0..count {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![(start, 0)];
        while let Some((i, next)) = stack.pop() {
            if let Some(&j) = edges[i].get(next) {
                stack.push((i, next + 1));
                if !seen[j] {
                    seen[j] = true;
                    stack.push((j, 0));
                }
            } else {
                order.push(i);
            }
        }
    }
    seen.fill(false);
    for &start in order.iter().rev() {
        if seen[start] {
            continue;
        }
        let mut members = vec![];
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            members.push(i);
            for &j in &reverse[i] {
                if !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        if members.len() == 1 && !edges[start].contains(&start) {
            continue;
        }
        members.sort_unstable();
        let first = file.decls[members[0]].name;
        let names = members
            .iter()
            .map(|&i| file.decls[i].name.0)
            .collect::<Vec<_>>()
            .join(", ");
        let mut error = first.1.error(
            DiagnosticCode::DependencyCycle,
            format!("type cycle involving {names}"),
        );
        for i in members {
            let name = file.decls[i].name;
            types.insert(name.0, None);
            if name.0 != first.0 {
                error = error.related(name.1, "cycle member");
            }
        }
        errors.push(error);
    }
    // Validate independent operands in cycles and duplicate declarations too.
    // Never publish their results or turn a failed dependency into UnknownType.
    // Stable partition preserves dependency order among the remaining declarations.
    order.sort_by_key(|&i| types.contains_key(file.decls[i].name.0));
    for (position, &i) in order.iter().enumerate() {
        let d = &file.decls[i];
        let ty = declared(&types, d, errors, budget, &closed_functions);
        if let Some(span) = budget.exhausted {
            // Forward references change traversal order. Pending declarations
            // and the entry body may still have earlier phase-four failures.
            let pending = order[position + 1..]
                .iter()
                .map(|&j| file.decls[j].name.1.1);
            let frontier = pending
                .chain(file.main.map(|s| s.1))
                .fold(span.0, usize::min);
            stop_at_limit(errors, span, frontier);
            break;
        }
        types.entry(d.name.0).or_insert(ty);
    }
    // Validate whole-type random policies after every declaration has been
    // resolved, so predicate references to forward enum aliases work too.
    let mut invalid_random = Vec::new();
    for decl in &file.decls {
        let Some((BoundaryAction::Random, at)) = decl
            .policy
            .as_ref()
            .and_then(|policy| policy.fallback.as_ref())
        else {
            continue;
        };
        let Some(domain) = types.get(decl.name.0).and_then(Option::as_ref) else {
            continue;
        };
        let plain_int = domain.ty == Type::Int
            && domain.integer.is_none()
            && !domain.stages.has_predicates()
            && !domain.stages.has_sets();
        let plain_bool =
            domain.ty == Type::Bool && !domain.stages.has_predicates() && !domain.stages.has_sets();
        let eligible = if plain_int {
            domain
                .bounds
                .as_deref()
                .and_then(IntegerSet::minimum)
                .is_some()
        } else if plain_bool {
            true
        } else {
            let mut domain = domain.clone();
            add_enum_aliases(&mut domain, &types);
            match finite::values(&domain, &closed_functions, *at, budget, true) {
                Ok(Some(values)) => !values.is_empty() && !values.iter().any(finite::contains_nan),
                Ok(None) => {
                    errors.push(at.error(
                        if finite::missing_finite_evidence(&domain) {
                            DiagnosticCode::MissingEvidence
                        } else {
                            DiagnosticCode::InvalidDomain
                        },
                        "random correction requires a proven nonempty finite domain",
                    ));
                    invalid_random.push(decl.name.0);
                    continue;
                }
                Err(error) => {
                    errors.push(error);
                    invalid_random.push(decl.name.0);
                    continue;
                }
            }
        };
        if !eligible {
            errors.push(at.error(
                DiagnosticCode::InvalidDomain,
                "random correction requires a proven nonempty finite domain",
            ));
            invalid_random.push(decl.name.0);
        }
    }
    for name in invalid_random {
        types.insert(name, None);
    }
    for decl in &file.decls {
        let Some(policy) = &decl.policy else { continue };
        for (action, at) in policy.underflow.iter().chain(policy.overflow.iter()) {
            let BoundaryAction::Evolve(target) = action else {
                continue;
            };
            let belongs_to_family = file.decls.iter().any(|family| {
                family.family_members.as_ref().is_some_and(|members| {
                    members.iter().any(|name| name.0 == decl.name.0)
                        && members.iter().any(|name| name.0 == target.0)
                })
            });
            if !belongs_to_family {
                errors.push(at.error(
                    DiagnosticCode::InvalidPolicy,
                    "evolve requires a valid family containing source and target",
                ));
            }
        }
    }
    if require_entry
        && file.main.is_none()
        && file.functions.is_empty()
        && file.families.is_empty()
        && !index.contains_key("main")
        && !errors.iter().any(|e| e.code == "UnsupportedCore")
    {
        errors.push(
            file.end
                .error(DiagnosticCode::InvalidEntry, "missing fn main()"),
        );
    }
    types
}

impl<'a> Checker<'a> {
    fn integer_predicate_test(
        &mut self,
        at: Span,
        input: Reg,
        predicate: &Arc<IntegerPredicate>,
    ) -> Result<Reg> {
        let mut pending = vec![(predicate.as_ref(), false)];
        let mut results = vec![];
        while let Some((current, visited)) = pending.pop() {
            match current {
                IntegerPredicate::Combine(_, left, right) if !visited => {
                    pending.push((current, true));
                    pending.push((right, false));
                    pending.push((left, false));
                }
                IntegerPredicate::Combine(op, _, _) => {
                    let right = results.pop().expect("integer predicate rhs");
                    let left = results.pop().expect("integer predicate lhs");
                    results.push(match op {
                        SetOp::Union => self.apply(at, Op::Either, vec![left, right])?,
                        SetOp::Intersection => self.apply(at, Op::Both, vec![left, right])?,
                        SetOp::Difference => {
                            let not = self.apply(at, Op::Not, vec![right])?;
                            self.apply(at, Op::Both, vec![left, not])?
                        }
                    });
                }
                IntegerPredicate::Set(set) => {
                    let mut combined = None;
                    for (lo, hi) in set.runs() {
                        let lower = self.constant(at, Value::Int(lo.clone()))?;
                        let upper = self.constant(at, Value::Int(hi))?;
                        let test = self.apply(at, Op::Between, vec![input, lower, upper])?;
                        combined = Some(match combined {
                            None => test,
                            Some(old) => self.apply(at, Op::Either, vec![old, test])?,
                        });
                    }
                    let test = match combined {
                        None => self.constant(at, Value::Bool(set.inverted()))?,
                        Some(test) if set.inverted() => self.apply(at, Op::Not, vec![test])?,
                        Some(test) => test,
                    };
                    results.push(test);
                }
                IntegerPredicate::Ranges(ranges) => {
                    let mut alternatives = None;
                    for range in ranges.iter() {
                        let mut test = None;
                        if let Some(lo) = &range.lo {
                            let bound = self.constant(at, Value::Int(lo.clone()))?;
                            let op = if range.include_lo { Op::Ge } else { Op::Gt };
                            test = Some(self.apply(at, op, vec![input, bound])?);
                        }
                        if let Some(hi) = &range.hi {
                            let bound = self.constant(at, Value::Int(hi.clone()))?;
                            let op = if range.include_hi { Op::Le } else { Op::Lt };
                            let upper = self.apply(at, op, vec![input, bound])?;
                            test = Some(match test {
                                Some(lower) => self.apply(at, Op::Both, vec![lower, upper])?,
                                None => upper,
                            });
                        }
                        if let Some(step) = &range.step {
                            let lo = self.constant(
                                at,
                                Value::Int(range.lo.as_ref().expect("stride lower").clone()),
                            )?;
                            let distance = self.apply(at, Op::Sub, vec![input, lo])?;
                            let step = self.constant(at, Value::Int(step.clone()))?;
                            let remainder = self.apply(at, Op::Rem, vec![distance, step])?;
                            let zero = self.constant(at, Value::Int(BigInt::ZERO))?;
                            let stride = self.apply(at, Op::Eq, vec![remainder, zero])?;
                            test = Some(match test {
                                Some(bounds) => self.apply(at, Op::Both, vec![bounds, stride])?,
                                None => stride,
                            });
                        }
                        let test = match test {
                            Some(test) => test,
                            None => self.constant(at, Value::Bool(true))?,
                        };
                        alternatives = Some(match alternatives {
                            Some(old) => self.apply(at, Op::Either, vec![old, test])?,
                            None => test,
                        });
                    }
                    results.push(match alternatives {
                        Some(test) => test,
                        None => self.constant(at, Value::Bool(false))?,
                    });
                }
            }
        }
        Ok(results.pop().expect("integer predicate result"))
    }

    fn float_predicate_test(
        &mut self,
        at: Span,
        input: Reg,
        predicate: &Arc<FloatPredicate>,
    ) -> Result<Reg> {
        let mut pending = vec![(predicate.as_ref(), false)];
        let mut results = vec![];
        while let Some((current, visited)) = pending.pop() {
            match current {
                FloatPredicate::Intersection(left, right) if !visited => {
                    pending.push((current, true));
                    pending.push((right, false));
                    pending.push((left, false));
                }
                FloatPredicate::Intersection(_, _) => {
                    let right = results.pop().expect("float predicate rhs");
                    let left = results.pop().expect("float predicate lhs");
                    results.push(self.apply(at, Op::Both, vec![left, right])?);
                }
                FloatPredicate::Ranges(ranges) => {
                    let mut alternatives = None;
                    for range in ranges.iter() {
                        let mut test = None;
                        if let Some(lo) = range.lo {
                            let bound = self.constant(at, Value::Float(lo))?;
                            let op = if range.include_lo { Op::Ge } else { Op::Gt };
                            test = Some(self.apply(at, op, vec![input, bound])?);
                        }
                        if let Some(hi) = range.hi {
                            let bound = self.constant(at, Value::Float(hi))?;
                            let op = if range.include_hi { Op::Le } else { Op::Lt };
                            let upper = self.apply(at, op, vec![input, bound])?;
                            test = Some(match test {
                                Some(lower) => self.apply(at, Op::Both, vec![lower, upper])?,
                                None => upper,
                            });
                        }
                        let test = match test {
                            Some(test) => test,
                            None => self.apply(at, Op::Eq, vec![input, input])?,
                        };
                        alternatives = Some(match alternatives {
                            Some(old) => self.apply(at, Op::Either, vec![old, test])?,
                            None => test,
                        });
                    }
                    results.push(match alternatives {
                        Some(test) => test,
                        None => self.constant(at, Value::Bool(false))?,
                    });
                }
            }
        }
        Ok(results.pop().expect("float predicate result"))
    }

    fn predicate_test(
        &mut self,
        at: Span,
        value: Candidate<'a>,
        domain: &Domain<'a>,
        predicate: &Expr<'a>,
    ) -> Result<Reg> {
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
        let result = self.expr(predicate).map(|candidate| candidate.id);
        self.locals.0.pop();
        result.ok_or_else(|| at.gap("predicate lowering"))
    }

    fn validation_stage_test(
        &mut self,
        at: Span,
        value: Candidate<'a>,
        domain: &Domain<'a>,
        stage: &ValidationStage<'a>,
    ) -> Result<Reg> {
        match stage {
            ValidationStage::Bounds(set) => {
                self.budget.charge_domain(2 * set.cost(), at)?;
                let input = if domain.ty == Type::Char {
                    self.apply(at, Op::ScalarRank, vec![value.id])?
                } else {
                    value.id
                };
                let mut combined = None;
                for (lo, hi) in set.runs() {
                    let lower = self.constant(at, Value::Int(lo.clone()))?;
                    let upper = self.constant(at, Value::Int(hi))?;
                    let test = self.apply(at, Op::Between, vec![input, lower, upper])?;
                    combined = Some(match combined {
                        None => test,
                        Some(old) => self.apply(at, Op::Either, vec![old, test])?,
                    });
                }
                match combined {
                    None => self.constant(at, Value::Bool(set.inverted())),
                    Some(test) if set.inverted() => self.apply(at, Op::Not, vec![test]),
                    Some(test) => Ok(test),
                }
            }
            ValidationStage::Integer(predicate) => {
                self.budget.charge_domain(predicate.cost(), at)?;
                let input = if domain.ty == Type::Char {
                    self.apply(at, Op::ScalarRank, vec![value.id])?
                } else {
                    value.id
                };
                self.integer_predicate_test(at, input, predicate)
            }
            ValidationStage::Float(predicate) => {
                self.budget.charge_domain(predicate.cost(), at)?;
                self.float_predicate_test(at, value.id, predicate)
            }
            ValidationStage::Rational(set) => {
                self.budget.charge_domain(set.points.len(), at)?;
                let mut included = set.initial;
                let mut previous = None;
                let mut tests = vec![];
                for (p, &(point, after)) in &set.points {
                    let bound = self.constant(at, Value::Rational(p.clone()))?;
                    if included {
                        let upper = self.apply(at, Op::Lt, vec![value.id, bound])?;
                        tests.push(if let Some(lower) = previous {
                            let lower = self.apply(at, Op::Gt, vec![value.id, lower])?;
                            self.apply(at, Op::Both, vec![lower, upper])?
                        } else {
                            upper
                        });
                    }
                    if point {
                        tests.push(self.apply(at, Op::Eq, vec![value.id, bound])?);
                    }
                    previous = Some(bound);
                    included = after;
                }
                if included {
                    let Some(lower) = previous else {
                        return self.constant(at, Value::Bool(true));
                    };
                    tests.push(self.apply(at, Op::Gt, vec![value.id, lower])?);
                }
                let mut terms = tests.into_iter();
                let Some(first) = terms.next() else {
                    return self.constant(at, Value::Bool(false));
                };
                terms.try_fold(first, |result, test| {
                    self.apply(at, Op::Either, vec![result, test])
                })
            }
            ValidationStage::Text(rules) => rules.membership(self, at, value),
            ValidationStage::Array(rules) => {
                let mut combined = None;
                if let Some((lo, hi)) = &rules.len {
                    let len = self.apply(at, Op::ArrayLen, vec![value.id])?;
                    let lo = self.constant(at, Value::Int(lo.clone()))?;
                    let hi = self.constant(at, Value::Int(hi.clone()))?;
                    combined = Some(self.apply(at, Op::Between, vec![len, lo, hi])?);
                }
                if let Some(order) = rules.sorted {
                    let op = if order == ArrayOrder::Asc {
                        Op::ArraySortedAsc
                    } else {
                        Op::ArraySortedDesc
                    };
                    let test = self.apply(at, op, vec![value.id])?;
                    combined = Some(match combined {
                        Some(old) => self.apply(at, Op::Both, vec![old, test])?,
                        None => test,
                    });
                }
                if rules.unique {
                    let test = self.apply(at, Op::ArrayUnique, vec![value.id])?;
                    combined = Some(match combined {
                        Some(old) => self.apply(at, Op::Both, vec![old, test])?,
                        None => test,
                    });
                }
                combined.map_or_else(|| self.constant(at, Value::Bool(true)), Ok)
            }
            ValidationStage::Set(op, left, right) => {
                let lhs = self.membership(at, value, left.as_ref().clone())?.id;
                let needed = match op {
                    SetOp::Union => matches!(self.fact(lhs), Value::Bool(false)),
                    SetOp::Intersection | SetOp::Difference => {
                        matches!(self.fact(lhs), Value::Bool(true))
                    }
                };
                let branch = self.mark(
                    at,
                    Inst::Branch(
                        lhs,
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
                let rhs_block = self.mark(at, Inst::Block);
                let was_skipped = self.skipped;
                let was_speculative = self.speculative_set_rhs;
                self.skipped |= !needed && value.knowledge != Knowledge::TypeOnly;
                self.speculative_set_rhs |= !needed;
                let rhs_result = self.membership(at, value, right.as_ref().clone());
                self.speculative_set_rhs = was_speculative;
                self.skipped = was_skipped;
                let rhs = rhs_result?.id;
                let rhs = if matches!(op, SetOp::Difference) {
                    self.apply(at, Op::Not, vec![rhs])?
                } else {
                    rhs
                };
                let fact = if needed {
                    self.fact(rhs).clone()
                } else {
                    self.fact(lhs).clone()
                };
                let join = self.program.0.len() + 1;
                self.mark(
                    at,
                    Inst::Jump(Edge {
                        target: join,
                        args: vec![rhs],
                    }),
                );
                self.mark(at, Inst::Block);
                let take_rhs = Edge {
                    target: rhs_block,
                    args: vec![],
                };
                let skip_rhs = Edge {
                    target: join,
                    args: vec![lhs],
                };
                self.program.0[branch].inst = match op {
                    SetOp::Union => Inst::Branch(lhs, skip_rhs, take_rhs),
                    SetOp::Intersection | SetOp::Difference => {
                        Inst::Branch(lhs, take_rhs, skip_rhs)
                    }
                };
                self.push(at, Inst::Param, Some(fact))
            }
            ValidationStage::Predicate(predicate_at, predicate) => {
                self.predicate_test(*predicate_at, value, domain, predicate)
            }
        }
    }

    pub(super) fn validation_stages(
        &mut self,
        at: Span,
        value: Candidate<'a>,
        domain: &Domain<'a>,
        mut combined: Option<Reg>,
    ) -> Result<Reg> {
        let stages = domain
            .stages
            .ordered(at, &mut self.budget)?
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        for stage in stages {
            let Some(old) = combined else {
                combined = Some(self.validation_stage_test(at, value, domain, &stage)?);
                continue;
            };
            let prior_truth = matches!(self.fact(old), Value::Bool(true));
            let branch = self.mark(
                at,
                Inst::Branch(
                    old,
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
            let rhs = self.mark(at, Inst::Block);
            let was_skipped = self.skipped;
            self.skipped |= !prior_truth && value.knowledge != Knowledge::TypeOnly;
            let test = self.validation_stage_test(at, value, domain, &stage)?;
            self.skipped = was_skipped;
            let fact = if prior_truth {
                self.fact(test).clone()
            } else {
                Value::Bool(false)
            };
            let join = self.program.0.len() + 1;
            self.mark(
                at,
                Inst::Jump(Edge {
                    target: join,
                    args: vec![test],
                }),
            );
            self.mark(at, Inst::Block);
            self.program.0[branch].inst = Inst::Branch(
                old,
                Edge {
                    target: rhs,
                    args: vec![],
                },
                Edge {
                    target: join,
                    args: vec![old],
                },
            );
            combined = Some(self.push(at, Inst::Param, Some(fact))?);
        }
        match combined {
            Some(id) => Ok(id),
            None => self.constant(at, Value::Bool(true)),
        }
    }

    pub(super) fn metadata(
        &mut self,
        name: Name<'a>,
        member: Name<'a>,
        span: Span,
    ) -> Option<Candidate<'a>> {
        let mut d = record(&mut self.errors, resolve(&self.types, name))??;
        add_enum_aliases(&mut d, &self.types);
        if matches!(d.ty, Type::Enum(_)) && member.0 != "size" {
            self.errors.push(member.1.error(
                DiagnosticCode::InvalidDomain,
                format!("enum '{}' has no {} metadata", name.0, member.0),
            ));
            return None;
        }
        let has_set = d.stages.has_sets();
        let shortcut = if !d.stages.has_predicates() && !has_set {
            match d.ty {
                Type::Int if d.integer.is_none() => {
                    let set = d.bounds.as_deref();
                    if member.0 == "size" {
                        if let Some(set) = set {
                            record(
                                &mut self.errors,
                                self.budget.charge_domain(set.cost(), member.1),
                            )?;
                        }
                    }
                    set.and_then(|set| integer_metadata(set, member.0))
                        .map(Value::Int)
                }
                Type::Rational => d.rational.as_ref().and_then(|set| set.metadata(member.0)),
                Type::Char => {
                    let all = IntegerSet::from_intervals(vec![(0.into(), 0x10f7ffu32.into())]);
                    let set = d.bounds.as_deref().unwrap_or(&all);
                    integer_metadata(set, member.0).map(|n| {
                        if member.0 == "size" {
                            Value::Int(n)
                        } else {
                            Value::Char(crate::ir::rank_char(&n))
                        }
                    })
                }
                Type::Enum(_) if member.0 == "size" => {
                    d.variants.as_ref().map(|v| Value::Int(v.len().into()))
                }
                _ => None,
            }
        } else {
            None
        };
        let value = if let Some(value) = shortcut {
            value
        } else {
            let functions = self.predicate_functions.clone();
            let values = record(
                &mut self.errors,
                finite::values(
                    &d,
                    &functions,
                    member.1,
                    &mut self.budget,
                    member.0 != "size",
                ),
            )?;
            let Some(values) = values else {
                let code = if finite::missing_finite_evidence(&d) {
                    DiagnosticCode::MissingEvidence
                } else {
                    DiagnosticCode::InvalidDomain
                };
                self.errors.push(member.1.error(
                    code,
                    format!("{} has no proven {} for this domain", name.0, member.0),
                ));
                return None;
            };
            match member.0 {
                "size" => {
                    if values.iter().any(finite::contains_nan) {
                        self.errors.push(member.1.error(
                            DiagnosticCode::InvalidDomain,
                            "size requires equality on admitted values",
                        ));
                        return None;
                    }
                    Value::Int(values.len().into())
                }
                "min" | "max" => {
                    if !finite::orderable(&d) || values.iter().any(finite::contains_nan) {
                        self.errors.push(member.1.error(
                            DiagnosticCode::InvalidDomain,
                            "extremum requires an ordered domain",
                        ));
                        return None;
                    }
                    let Some(value) = finite::extremum(&values, &d, member.0 == "min") else {
                        self.errors.push(member.1.error(
                            DiagnosticCode::InvalidDomain,
                            "empty domain has no extremum",
                        ));
                        return None;
                    };
                    value
                }
                _ => unreachable!("metadata name validated by parser"),
            }
        };
        let result = self.emit_value(span, &value);
        let id = record(&mut self.errors, result)?;
        self.metadata_values.insert(span, value);
        if matches!(d.ty, Type::Array(_) | Type::Record(_)) {
            self.aggregate_domains.insert(id, d.clone());
        }
        Some(Candidate {
            id,
            width: d.width.filter(|_| member.0 != "size"),
            name: if member.0 == "size" { None } else { d.name },
            knowledge: Knowledge::Constant,
            pending: false,
        })
    }

    fn array_membership_loop(
        &mut self,
        at: Span,
        array: Candidate<'a>,
        source: &Domain<'a>,
        target: &Domain<'a>,
    ) -> Result<Reg> {
        // A parameter or a loop-carried array has no fixed compile-time
        // length. Check its elements in KIR so the observation is exact for
        // the value at this site, including empty and nested arrays.
        let length = self.apply(at, Op::ArrayLen, vec![array.id])?;
        let zero = self.constant(at, Value::Int(BigInt::ZERO))?;
        let yes = self.constant(at, Value::Bool(true))?;
        let header = self.program.0.len() + 1;
        self.mark(
            at,
            Inst::Jump(Edge {
                target: header,
                args: vec![array.id, length, zero, yes],
            }),
        );
        self.mark(at, Inst::Block);
        let array_head = self.push(at, Inst::Param, Some(self.fact(array.id).clone()))?;
        let length_head = self.push(at, Inst::Param, Some(self.fact(length).clone()))?;
        let index_head = self.push(at, Inst::Param, Some(Value::Int(BigInt::ZERO)))?;
        let good_head = self.push(at, Inst::Param, Some(Value::Bool(true)))?;
        let within = self.apply(at, Op::Lt, vec![index_head, length_head])?;
        let active = self.apply(at, Op::Both, vec![within, good_head])?;
        let branch = self.mark(
            at,
            Inst::Branch(
                active,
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
        let body = self.mark(at, Inst::Block);
        let array_body = self.push(at, Inst::Param, Some(self.fact(array.id).clone()))?;
        let length_body = self.push(at, Inst::Param, Some(self.fact(length).clone()))?;
        let index_body = self.push(at, Inst::Param, Some(Value::Int(BigInt::ZERO)))?;
        let item = self.push(
            at,
            Inst::Apply(Op::Index, vec![array_body, index_body]),
            Some(Self::placeholder(source)),
        )?;
        if matches!(source.ty, Type::Array(_) | Type::Record(_)) {
            self.aggregate_domains.insert(item, source.clone());
        }
        let tested = self.membership(
            at,
            Candidate {
                id: item,
                width: source.width,
                name: source.name,
                knowledge: Knowledge::TypeOnly,
                pending: false,
            },
            target.clone(),
        )?;
        let one = self.constant(at, Value::Int(1.into()))?;
        let next_index = self.apply(at, Op::Add, vec![index_body, one])?;
        self.mark(
            at,
            Inst::Jump(Edge {
                target: header,
                args: vec![array_body, length_body, next_index, tested.id],
            }),
        );
        let exit = self.mark(at, Inst::Block);
        let result = self.push(at, Inst::Param, Some(Value::Bool(false)))?;
        self.program.0[branch].inst = Inst::Branch(
            active,
            Edge {
                target: body,
                args: vec![array_head, length_head, index_head],
            },
            Edge {
                target: exit,
                args: vec![good_head],
            },
        );
        Ok(result)
    }

    pub(super) fn membership(
        &mut self,
        at: Span,
        v: Candidate<'a>,
        d: Domain<'a>,
    ) -> Result<Candidate<'a>> {
        if d.stages.has_sets() {
            let source = self.aggregate_domains.get(&v.id).cloned().or_else(|| {
                v.name
                    .and_then(|name| self.types.get(name).cloned().flatten())
            });
            let compatible = source
                .as_ref()
                .is_some_and(|source| membership_compatible(&d, source));
            if self.fact(v.id).ty() != d.ty && !compatible {
                return Err(at.error(
                    DiagnosticCode::WrongType,
                    "membership requires compatible base types",
                ));
            }
            let id = self.validation_stages(at, v, &d, None)?;
            return Ok(Candidate {
                id,
                width: None,
                name: None,
                knowledge: v.knowledge,
                pending: false,
            });
        }
        if let Type::Array(expected) = d.ty {
            let target = d.element.as_ref().ok_or_else(|| {
                at.error(
                    DiagnosticCode::InternalError,
                    "array element domain is missing",
                )
            })?;
            let source = self.aggregate_domains.get(&v.id).cloned().or_else(|| {
                v.name
                    .and_then(|name| self.types.get(name).cloned().flatten())
            });
            let compatible = source
                .as_ref()
                .is_some_and(|source| membership_compatible(&d, source));
            if self.fact(v.id).ty() != Type::Array(expected) && !compatible {
                return Err(at.error(
                    DiagnosticCode::WrongType,
                    "membership requires a compatible array element type",
                ));
            }
            let element = source
                .as_ref()
                .and_then(|source| source.element.as_ref())
                .unwrap_or(target)
                .as_ref()
                .clone();
            let known = v.knowledge == Knowledge::Constant
                || v.knowledge == Knowledge::Flow
                    && !self.symbolic
                    && !self.skipped
                    && self.loop_site.is_none();
            let test = if known {
                let Value::Array(_, items) = self.fact(v.id) else {
                    unreachable!("array candidate has an array fact")
                };
                let items = items.to_vec();
                let mut combined = None;
                for (index, fact) in items.into_iter().enumerate() {
                    self.budget.charge_domain(1, at)?;
                    let prior_truth = combined
                        .map(|old| matches!(self.fact(old), Value::Bool(true)))
                        .unwrap_or(true);
                    let branch = combined.map(|old| {
                        self.mark(
                            at,
                            Inst::Branch(
                                old,
                                Edge {
                                    target: 0,
                                    args: vec![],
                                },
                                Edge {
                                    target: 0,
                                    args: vec![],
                                },
                            ),
                        )
                    });
                    let rhs = branch.map(|_| self.mark(at, Inst::Block));
                    let index = self.constant(at, Value::Int(index.into()))?;
                    let id =
                        self.push(at, Inst::Apply(Op::Index, vec![v.id, index]), Some(fact))?;
                    if matches!(element.ty, Type::Array(_) | Type::Record(_)) {
                        self.aggregate_domains.insert(id, element.clone());
                    }
                    let was_skipped = self.skipped;
                    self.skipped |= !prior_truth;
                    let tested = self.membership(
                        at,
                        Candidate {
                            id,
                            width: element.width,
                            name: element.name,
                            knowledge: v.knowledge,
                            pending: false,
                        },
                        target.as_ref().clone(),
                    );
                    self.skipped = was_skipped;
                    let next = tested?.id;
                    combined = Some(match (combined, branch, rhs) {
                        (None, _, _) => next,
                        (Some(old), Some(branch), Some(rhs)) => {
                            let fact = if prior_truth {
                                self.fact(next).clone()
                            } else {
                                Value::Bool(false)
                            };
                            let join = self.program.0.len() + 1;
                            self.mark(
                                at,
                                Inst::Jump(Edge {
                                    target: join,
                                    args: vec![next],
                                }),
                            );
                            self.mark(at, Inst::Block);
                            self.program.0[branch].inst = Inst::Branch(
                                old,
                                Edge {
                                    target: rhs,
                                    args: vec![],
                                },
                                Edge {
                                    target: join,
                                    args: vec![old],
                                },
                            );
                            self.push(at, Inst::Param, Some(fact))?
                        }
                        _ => unreachable!(),
                    });
                }
                combined.map_or_else(|| self.constant(at, Value::Bool(true)), Ok)?
            } else {
                self.array_membership_loop(at, v, &element, target)?
            };
            // The loop's compile-time Boolean is only a placeholder. Its
            // runtime result must not make later array rules look unreachable.
            let stage_knowledge = if known {
                v.knowledge
            } else {
                Knowledge::TypeOnly
            };
            let test = self.validation_stages(
                at,
                Candidate {
                    knowledge: stage_knowledge,
                    ..v
                },
                &d,
                Some(test),
            )?;
            return Ok(Candidate {
                id: test,
                width: None,
                name: None,
                knowledge: v.knowledge,
                pending: false,
            });
        }
        if let Type::Record(_) = d.ty {
            let source = self
                .aggregate_domains
                .get(&v.id)
                .cloned()
                .or_else(|| v.name.and_then(|n| self.types.get(n).cloned().flatten()));
            let (Some(source), Some(expected)) = (source, d.fields.as_ref()) else {
                return Err(at.error(
                    DiagnosticCode::WrongType,
                    "membership requires compatible record fields",
                ));
            };
            let Some(actual) = source.fields.as_ref() else {
                return Err(at.error(
                    DiagnosticCode::WrongType,
                    "membership requires compatible record fields",
                ));
            };
            self.record_membership_sources.insert(at, source.clone());
            if actual.len() != expected.len()
                || expected.iter().any(|(name, field)| {
                    actual
                        .iter()
                        .find(|(key, _)| key == name)
                        .is_none_or(|(_, source)| {
                            source.ty != field.ty
                                && !matches!(
                                    (source.ty, field.ty),
                                    (Type::Record(_), Type::Record(_))
                                )
                        })
                })
            {
                return Err(at.error(
                    DiagnosticCode::WrongType,
                    "membership requires compatible record fields",
                ));
            }
            let layout = actual.iter().map(|(_, field)| field.ty).collect::<Vec<_>>();
            let mut combined = None;
            for (name, target) in expected.iter() {
                let short =
                    combined.filter(|_| target.has_pattern() || target.stages.has_predicates());
                let prior_truth = short
                    .map(|old| matches!(self.fact(old), Value::Bool(true)))
                    .unwrap_or(true);
                let branch = short.map(|old| {
                    self.mark(
                        at,
                        Inst::Branch(
                            old,
                            Edge {
                                target: 0,
                                args: vec![],
                            },
                            Edge {
                                target: 0,
                                args: vec![],
                            },
                        ),
                    )
                });
                let rhs = branch.map(|_| self.mark(at, Inst::Block));
                let (index, (_, field)) = actual
                    .iter()
                    .enumerate()
                    .find(|(_, (key, _))| key == name)
                    .unwrap();
                let fact = match self.fact(v.id) {
                    Value::Record(_, fields) => fields
                        .get(index)
                        .cloned()
                        .unwrap_or_else(|| Self::placeholder(field)),
                    _ => Self::placeholder(field),
                };
                let id = self.push(
                    at,
                    Inst::Field {
                        record: v.id,
                        index,
                        layout: layout.clone(),
                    },
                    Some(fact),
                )?;
                if matches!(field.ty, Type::Record(_) | Type::Array(_)) {
                    self.aggregate_domains.insert(id, field.clone());
                }
                let was_skipped = self.skipped;
                self.skipped |= !prior_truth && v.knowledge != Knowledge::TypeOnly;
                let tested = self.membership(
                    at,
                    Candidate {
                        id,
                        width: field.width,
                        name: field.name,
                        pending: false,
                        knowledge: v.knowledge,
                    },
                    target.clone(),
                );
                self.skipped = was_skipped;
                let test = tested?.id;
                combined = Some(match combined {
                    None => test,
                    Some(old) if branch.is_some() => {
                        let fact = if prior_truth {
                            self.fact(test).clone()
                        } else {
                            Value::Bool(false)
                        };
                        let join = self.program.0.len() + 1;
                        self.mark(
                            at,
                            Inst::Jump(Edge {
                                target: join,
                                args: vec![test],
                            }),
                        );
                        self.mark(at, Inst::Block);
                        self.program.0[branch.unwrap()].inst = Inst::Branch(
                            old,
                            Edge {
                                target: rhs.unwrap(),
                                args: vec![],
                            },
                            Edge {
                                target: join,
                                args: vec![old],
                            },
                        );
                        self.push(at, Inst::Param, Some(fact))?
                    }
                    Some(old) => self.apply(at, Op::Both, vec![old, test])?,
                });
            }
            let id = match combined {
                Some(id) => id,
                None => self.constant(at, Value::Bool(true))?,
            };
            let id = self.validation_stages(at, v, &d, Some(id))?;
            return Ok(Candidate {
                id,
                width: None,
                name: None,
                pending: false,
                knowledge: v.knowledge,
            });
        }
        let same_enum_origin = matches!(d.ty, Type::Enum(_))
            && v.name
                .and_then(|name| self.types.get(name).cloned().flatten())
                .is_some_and(|source| source.enum_origin == d.enum_origin);
        if self.fact(v.id).ty() != d.ty && !same_enum_origin {
            return Err(at.error(
                DiagnosticCode::WrongType,
                "membership requires compatible base types",
            ));
        }
        let id = self.validation_stages(at, v, &d, None)?;
        Ok(Candidate {
            id,
            width: None,
            name: None,
            knowledge: v.knowledge,
            pending: false,
        })
    }
}

#[cfg(test)]
mod predicate_tests {
    use super::*;

    #[test]
    fn refinements_retain_inherited_predicate_identity_and_order() {
        let source = "type Positive is int where value>0;type Alias is Positive;type Small is Alias where value<10;fn main(){}";
        let tokens = crate::scan(source.as_bytes()).unwrap();
        let file = crate::parse::file(&tokens).unwrap();
        let mut errors = vec![];
        let modules = functions::register(&file, &mut errors);
        let mut budget = Budget::default();
        let types = declarations(
            &file,
            &mut errors,
            &mut budget,
            &modules.invalid_types,
            true,
        );
        assert!(errors.is_empty(), "{errors:?}");
        let positive = types["Positive"].as_ref().unwrap();
        let alias = types["Alias"].as_ref().unwrap();
        let small = types["Small"].as_ref().unwrap();
        assert_eq!(positive.stages.predicate_count, 1);
        assert_eq!(alias.stages.predicate_count, 1);
        assert_eq!(small.stages.predicate_count, 2);
        let positive_ids = positive.stages.predicate_ids().collect::<Vec<_>>();
        let small_ids = small.stages.predicate_ids().collect::<Vec<_>>();
        assert_eq!(positive_ids[0], small_ids[1]);
        let ordered = small.stages.ordered(Span(0, 0), &mut budget).unwrap();
        let predicates = ordered
            .into_iter()
            .filter_map(|stage| match stage {
                ValidationStage::Predicate(_, expr) => Some(expr),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            &source[predicates[1].span.0..predicates[1].span.1],
            "value<10"
        );
    }

    #[test]
    fn long_shared_validation_stage_chains_drop_iteratively() {
        std::thread::Builder::new()
            .stack_size(64 * 1024)
            .spawn(|| {
                let set = Arc::new(IntegerSet::from_intervals(vec![(0.into(), 1.into())]));
                let mut stages = ValidationStages::default();
                stages.push(ValidationStage::Bounds(set.clone()));
                let first = Rc::downgrade(stages.tail.as_ref().unwrap());
                for _ in 0..100_000 {
                    stages.push(ValidationStage::Bounds(set.clone()));
                }
                let shared = stages.clone();
                drop(stages);
                assert!(first.upgrade().is_some());
                drop(shared);
                assert!(first.upgrade().is_none());
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
