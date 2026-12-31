//! Check effects and validation dependencies reachable from predicates.
use super::domains::ValidationStage;
use super::*;

struct NodeInfo<'a> {
    name: &'a str,
    at: Span,
    edges: Vec<(usize, Span)>,
    effects: Vec<(Span, &'static str)>,
}

struct Scanner<'a, 'b> {
    names: &'b HashMap<&'a str, usize>,
    random_types: &'b HashMap<&'a str, &'b Domain<'a>>,
    types: &'b Types<'a>,
    functions: &'b ClosedFunctions<'a>,
    budget: &'b mut Budget,
    scopes: Vec<HashSet<&'a str>>,
    integer_bounds: Vec<HashMap<&'a str, (BigInt, BigInt)>>,
    // An operation is reachable when at least one normal path can execute it.
    // Only a specified constant decision or definite prior failure removes it.
    certain: bool,
    edges: Vec<(usize, Span)>,
    effects: Vec<(Span, &'static str)>,
}

fn known_bool(expr: &Expr<'_>) -> Option<bool> {
    match &expr.node {
        Node::Lit(Value::Bool(value)) => Some(*value),
        Node::Apply(Op::Not, _, args) if args.len() == 1 => known_bool(&args[0]).map(|v| !v),
        Node::Logic { and, terms, .. } => {
            let mut unknown = false;
            for term in terms {
                match known_bool(term) {
                    Some(v) if v != *and => return Some(!and),
                    None => unknown = true,
                    _ => {}
                }
            }
            (!unknown).then_some(*and)
        }
        _ => None,
    }
}

fn loop_nonempty(ty: &TypeExpr<'_>) -> Option<bool> {
    let [TypePart::Atom(Name(name, _), constraint)] = ty.0.as_slice() else {
        return None;
    };
    match (FixedInt::parse(name), constraint) {
        (Some(_), None) => Some(true),
        (Some(width), Some(Constraint::Bounds { ranges, .. })) => {
            let set = width.bounds();
            let (min, max) = (set.minimum()?, set.maximum()?);
            Some(
                ranges
                    .iter()
                    .any(|(lo, hi)| lo <= hi && lo <= &max && hi >= min),
            )
        }
        (None, Some(Constraint::Bounds { ranges, .. })) if matches!(*name, "int" | "char") => {
            Some(ranges.iter().any(|(lo, hi)| lo <= hi))
        }
        _ => None,
    }
}

fn may_have_candidate(domain: &Domain<'_>) -> bool {
    match domain.ty {
        Type::Int | Type::Char => domain
            .bounds
            .as_deref()
            .is_none_or(|set| set.inverted() || set.minimum().is_some()),
        Type::Rational | Type::Float | Type::Bool | Type::String | Type::Array(_) => true,
        Type::Record(_) => domain
            .fields
            .as_ref()
            .is_some_and(|fields| fields.iter().all(|(_, field)| may_have_candidate(field))),
        Type::Enum(_) => domain
            .variants
            .as_ref()
            .is_some_and(|variants| !variants.is_empty()),
    }
}

fn integer_bounds(types: &Types<'_>, ty: &TypeExpr<'_>) -> Option<(BigInt, BigInt)> {
    let [TypePart::Atom(Name(name, _), constraint)] = ty.0.as_slice() else {
        return None;
    };
    let width = FixedInt::parse(name).map(FixedInt::bounds);
    let inherited = if let Some(set) = width.as_deref() {
        Some(set)
    } else if *name == "int" {
        None
    } else {
        let domain = types.get(name)?.as_ref()?;
        if domain.ty != Type::Int {
            return None;
        }
        domain.bounds.as_deref()
    };
    let refinement = match constraint {
        Some(Constraint::Bounds {
            base: Type::Int,
            ranges,
            ..
        }) => Some(IntegerSet::from_intervals(ranges.clone())),
        None => None,
        _ => return None,
    };
    let combined;
    let set = match (inherited, refinement.as_ref()) {
        (Some(parent), Some(child)) => {
            combined = parent.intersection(child);
            &combined
        }
        (Some(parent), None) => parent,
        (None, Some(child)) => child,
        (None, None) => return None,
    };
    if set.inverted() {
        return None;
    }
    Some((set.minimum()?.clone(), set.maximum()?))
}

fn definitely_fails(expr: &Expr<'_>) -> bool {
    match &expr.node {
        Node::Apply(Op::Div | Op::Rem, _, args) => {
            matches!(args.get(1).map(|arg| &arg.node), Some(Node::Lit(Value::Int(n))) if n == &BigInt::ZERO)
                || args.iter().any(definitely_fails)
        }
        Node::Logic { and, terms, .. } => {
            for term in terms {
                if definitely_fails(term) {
                    return true;
                }
                match known_bool(term) {
                    Some(value) if value != *and => return false,
                    Some(_) => {}
                    // This term can short-circuit successfully, so no later
                    // failure is inevitable.
                    None => return false,
                }
            }
            false
        }
        Node::Array(args) | Node::Apply(_, _, args) => args.iter().any(definitely_fails),
        Node::Record(entries) => entries.iter().any(|(_, value)| definitely_fails(value)),
        Node::Select(value, _, _) => definitely_fails(value),
        Node::Call(..)
        | Node::Draw(..)
        | Node::Membership(..)
        | Node::Metadata(..)
        | Node::Unsupported(..)
        | Node::Read(_)
        | Node::Lit(_) => false,
    }
}

impl<'a> Scanner<'a, '_> {
    fn local(&self, name: &str) -> bool {
        self.scopes.iter().rev().any(|scope| scope.contains(name))
    }
    fn name(&mut self, name: Name<'a>) {
        self.reference(name.0, name.1);
    }

    fn closed_candidate(&mut self, expr: &Expr<'a>) -> Option<Value> {
        fn closed(expr: &Expr<'_>) -> bool {
            match &expr.node {
                Node::Lit(_) => true,
                Node::Apply(_, _, args) => args.iter().all(closed),
                Node::Logic { terms, .. } => terms.iter().all(closed),
                Node::Call(name, args) if name.0 == "base" => args.iter().all(closed),
                _ => false,
            }
        }
        if let Some((lo, hi)) = self.known_integer(expr) {
            if lo == hi {
                return Some(Value::Int(lo));
            }
        }
        if !closed(expr) {
            return None;
        }
        let domain = Domain::plain(Type::Int, None);
        evaluate_closed_value(
            expr,
            &Value::Int(BigInt::ZERO),
            &domain,
            self.functions,
            self.budget,
        )
        .ok()
        .flatten()
    }

    fn may_correct_domain_value(&mut self, domain: &Domain<'a>, value: Option<Value>) -> bool {
        let mut domain = domain.clone();
        if domain.ty == Type::Bool && !domain.stages.has_predicates() && !domain.stages.has_sets() {
            return false;
        }
        let Some(value) = value else {
            return true;
        };
        domains::add_enum_aliases(&mut domain, self.types);
        domains::finite::admits(&value, &domain, self.functions, Span(0, 0), self.budget)
            .ok()
            .flatten()
            != Some(true)
    }

    fn may_correct_value(&mut self, name: &str, value: Option<Value>) -> bool {
        let Some(domain) = self.random_types.get(name).map(|domain| (*domain).clone()) else {
            return false;
        };
        self.may_correct_domain_value(&domain, value)
    }

    fn candidate_for(&mut self, domain: &Domain<'a>, expr: &Expr<'a>) -> Option<Value> {
        match (domain.ty, &expr.node) {
            (Type::Array(ty), Node::Array(items)) => {
                let element = domain.element.as_deref()?;
                let items = items
                    .iter()
                    .map(|item| self.candidate_for(element, item))
                    .collect::<Option<Vec<_>>>()?;
                Some(Value::Array(ty, items.into()))
            }
            (Type::Record(owner), Node::Record(entries)) => {
                let fields = domain.fields.as_ref()?;
                if entries.len() != fields.len() {
                    return None;
                }
                let values = fields
                    .iter()
                    .map(|(name, field)| {
                        let (_, expr) = entries.iter().find(|(entry, _)| entry.0 == *name)?;
                        self.candidate_for(field, expr)
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(Value::Record(owner, values.into()))
            }
            _ => self.closed_candidate(expr),
        }
    }

    fn domain_may_correct(&mut self, domain: &Domain<'a>, value: Option<&Expr<'a>>) -> bool {
        if domain
            .policy
            .as_ref()
            .is_some_and(|policy| matches!(policy.fallback, Some((BoundaryAction::Random, _))))
        {
            let candidate = value.and_then(|expr| self.candidate_for(domain, expr));
            if self.may_correct_domain_value(domain, candidate) {
                return true;
            }
        }
        if let Some(element) = domain.element.as_deref() {
            return match value.map(|expr| &expr.node) {
                Some(Node::Array(items)) => items
                    .iter()
                    .any(|item| self.domain_may_correct(element, Some(item))),
                _ => self.domain_may_correct(element, None),
            };
        }
        if let Some(fields) = &domain.fields {
            return fields.iter().any(|(name, field)| {
                let candidate = match value.map(|expr| &expr.node) {
                    Some(Node::Record(entries)) => entries
                        .iter()
                        .find(|(entry, _)| entry.0 == *name)
                        .map(|(_, expr)| expr),
                    _ => None,
                };
                self.domain_may_correct(field, candidate)
            });
        }
        false
    }

    fn may_correct(&mut self, name: &str, value: Option<&Expr<'a>>) -> bool {
        let Some(domain) = self.types.get(name).and_then(Option::as_ref).cloned() else {
            return false;
        };
        self.domain_may_correct(&domain, value)
    }

    fn random_type(&mut self, ty: &TypeExpr<'a>, at: Span, value: Option<&Expr<'a>>) {
        fn contains<'a>(
            scan: &mut Scanner<'a, '_>,
            ty: &TypeExpr<'a>,
            value: Option<&Expr<'a>>,
        ) -> bool {
            ty.0.iter().any(|part| match part {
                TypePart::Atom(name, _) => scan.may_correct(name.0, value),
                TypePart::Array(element, _, _) => match value.map(|expr| &expr.node) {
                    Some(Node::Array(items)) => {
                        items.iter().any(|item| contains(scan, element, Some(item)))
                    }
                    _ => contains(scan, element, None),
                },
                TypePart::Record(fields, _) => fields.iter().any(|field| {
                    let candidate = match value.map(|expr| &expr.node) {
                        Some(Node::Record(entries)) => entries
                            .iter()
                            .find(|(name, _)| name.0 == field.name.0)
                            .map(|(_, expr)| expr),
                        _ => None,
                    };
                    field
                        .ty
                        .as_ref()
                        .is_some_and(|ty| contains(scan, ty, candidate))
                }),
                _ => false,
            })
        }
        if self.certain && contains(self, ty, value) {
            self.effects.push((at, "random correction"));
        }
    }

    fn known_integer(&self, expr: &Expr<'a>) -> Option<(BigInt, BigInt)> {
        match &expr.node {
            Node::Lit(Value::Int(value)) => Some((value.clone(), value.clone())),
            Node::Read(name) => self
                .scopes
                .iter()
                .zip(&self.integer_bounds)
                .rev()
                .find(|(scope, _)| scope.contains(name.0))
                .and_then(|(_, bounds)| bounds.get(name.0).cloned()),
            _ => None,
        }
    }

    fn known_bool(&self, expr: &Expr<'a>) -> Option<bool> {
        match &expr.node {
            Node::Lit(Value::Bool(value)) => Some(*value),
            Node::Apply(Op::Not, _, args) if args.len() == 1 => {
                self.known_bool(&args[0]).map(|value| !value)
            }
            Node::Apply(op @ (Op::Eq | Op::Ne | Op::Gt | Op::Ge | Op::Lt | Op::Le), _, args)
                if args.len() == 2 =>
            {
                let (a_lo, a_hi) = self.known_integer(&args[0])?;
                let (b_lo, b_hi) = self.known_integer(&args[1])?;
                match op {
                    Op::Eq if a_lo == a_hi && b_lo == b_hi => Some(a_lo == b_lo),
                    Op::Eq if a_hi < b_lo || b_hi < a_lo => Some(false),
                    Op::Ne if a_lo == a_hi && b_lo == b_hi => Some(a_lo != b_lo),
                    Op::Ne if a_hi < b_lo || b_hi < a_lo => Some(true),
                    Op::Gt if a_lo > b_hi => Some(true),
                    Op::Gt if a_hi <= b_lo => Some(false),
                    Op::Ge if a_lo >= b_hi => Some(true),
                    Op::Ge if a_hi < b_lo => Some(false),
                    Op::Lt if a_hi < b_lo => Some(true),
                    Op::Lt if a_lo >= b_hi => Some(false),
                    Op::Le if a_hi <= b_lo => Some(true),
                    Op::Le if a_lo > b_hi => Some(false),
                    _ => None,
                }
            }
            Node::Logic { and, terms, .. } => {
                let mut unknown = false;
                for term in terms {
                    match self.known_bool(term) {
                        Some(value) if value != *and => return Some(!and),
                        None => unknown = true,
                        _ => {}
                    }
                }
                (!unknown).then_some(*and)
            }
            _ => known_bool(expr),
        }
    }

    fn reference(&mut self, name: &str, at: Span) {
        if self.certain {
            if let Some(&target) = self.names.get(name) {
                self.edges.push((target, at));
            }
        }
    }

    fn constraint(&mut self, constraint: &Constraint) {
        if let Constraint::Text(_, rules) = constraint {
            for rule in rules {
                if let TextRule::CharsExpr(expr) = rule.as_ref() {
                    for part in &expr.0 {
                        if let CharPart::Atom(name, at, nested) = part {
                            self.reference(name, *at);
                            if let Some(nested) = nested {
                                self.constraint(nested);
                            }
                        }
                    }
                }
            }
        }
    }

    fn ty(&mut self, ty: &TypeExpr<'a>) {
        for part in &ty.0 {
            match part {
                TypePart::Atom(name, constraint) => {
                    self.name(*name);
                    if let Some(constraint) = constraint {
                        self.constraint(constraint);
                    }
                }
                TypePart::Record(fields, _) => {
                    for field in fields {
                        if let Some(ty) = &field.ty {
                            self.ty(ty);
                        }
                    }
                }
                TypePart::Array(element, _, constraint) => {
                    self.ty(element);
                    if let Some(constraint) = constraint {
                        self.constraint(constraint);
                    }
                }
                TypePart::Enum(..) | TypePart::Combine(..) => {}
            }
        }
    }

    fn expr(&mut self, expr: &Expr<'a>) {
        match &expr.node {
            Node::Draw(at, ty, count) => {
                self.ty(ty);
                if self.certain && count.as_ref().is_none_or(|n| n != &BigInt::ZERO) {
                    self.effects.push((*at, "draw"));
                }
            }
            Node::Call(name, args) => {
                for arg in args {
                    self.expr(arg);
                }
                if self.local(name.0) {
                } else if name.0 == "print" {
                    if self.certain {
                        self.effects.push((name.1, "output"));
                    }
                } else {
                    if self.certain && self.may_correct(name.0, args.first()) {
                        self.effects.push((name.1, "random correction"));
                    }
                    self.name(*name);
                }
            }
            Node::Metadata(name, _) => self.name(*name),
            Node::Membership(_, value, ty) => {
                self.expr(value);
                self.ty(ty);
            }
            Node::Select(value, field, at) => {
                if let Node::Read(name) = &value.node {
                    if self.certain && !self.local(name.0) {
                        let candidate = self.random_types.get(name.0).and_then(|domain| {
                            let Type::Enum(owner) = domain.ty else {
                                return None;
                            };
                            Some(Value::Enum(owner, field.0.into()))
                        });
                        if self.may_correct_value(name.0, candidate) {
                            self.effects.push((*at, "random correction"));
                        }
                    }
                }
                self.expr(value)
            }
            Node::Record(entries) => {
                for (_, value) in entries {
                    self.expr(value);
                }
            }
            Node::Unsupported(at, "counted draw", args) => {
                for arg in args {
                    self.expr(arg);
                }
                if self.certain {
                    self.effects.push((*at, "draw"));
                }
            }
            Node::Array(args) | Node::Apply(_, _, args) | Node::Unsupported(_, _, args) => {
                for arg in args {
                    self.expr(arg);
                }
            }
            Node::Logic { and, terms, .. } => {
                for term in terms {
                    self.expr(term);
                    if self.known_bool(term).is_some_and(|value| value != *and) {
                        break;
                    }
                }
            }
            Node::Read(_) | Node::Lit(_) => {}
        }
        self.certain &= !definitely_fails(expr);
    }

    fn statements(&mut self, statements: &[Stmt<'a>]) {
        for statement in statements {
            match statement {
                Stmt::Return(_, value) => {
                    if let Some(value) = value {
                        self.expr(value);
                    }
                    self.certain = false;
                    break;
                }
                Stmt::Bind(_, name, annotation, value) => {
                    let bounds = self.known_integer(value);
                    self.expr(value);
                    if let Annotation::Scalar(ty) = annotation {
                        self.random_type(ty, name.1, Some(value));
                        self.ty(ty);
                    }
                    self.scopes.last_mut().unwrap().insert(name.0);
                    if let Some(bounds) = bounds {
                        self.integer_bounds
                            .last_mut()
                            .unwrap()
                            .insert(name.0, bounds);
                    }
                }
                Stmt::Set(name, _, value) => {
                    self.expr(value);
                    if let Some((_, bounds)) = self
                        .scopes
                        .iter()
                        .zip(&mut self.integer_bounds)
                        .rev()
                        .find(|(scope, _)| scope.contains(name.0))
                    {
                        bounds.remove(name.0);
                    }
                    if self.certain {
                        self.effects.push((name.1, "mutation"));
                    }
                }
                Stmt::Update(name, selectors, _, value) => {
                    for selector in selectors {
                        if let Selector::Index(index, _) = selector {
                            self.expr(index);
                        }
                    }
                    self.expr(value);
                    if let Some((_, bounds)) = self
                        .scopes
                        .iter()
                        .zip(&mut self.integer_bounds)
                        .rev()
                        .find(|(scope, _)| scope.contains(name.0))
                    {
                        bounds.remove(name.0);
                    }
                    if self.certain {
                        self.effects.push((name.1, "mutation"));
                    }
                }
                Stmt::Call(name, args) => {
                    for arg in args {
                        self.expr(arg);
                    }
                    if self.local(name.0) {
                        continue;
                    } else if name.0 == "print" {
                        if self.certain {
                            self.effects.push((name.1, "output"));
                        }
                    } else {
                        if self.certain && self.may_correct(name.0, args.first()) {
                            self.effects.push((name.1, "random correction"));
                        }
                        self.name(*name);
                    }
                }
                Stmt::For(_, name, ty, body) => {
                    if let Some(ty) = ty {
                        self.ty(ty);
                    }
                    let nonempty = ty.as_ref().and_then(loop_nonempty);
                    if nonempty != Some(false) {
                        let before = self.certain;
                        self.scopes.push(HashSet::from([name.0]));
                        self.integer_bounds.push(HashMap::new());
                        self.statements(body);
                        self.integer_bounds.pop();
                        self.scopes.pop();
                        let body_falls_through = self.certain;
                        let may_skip = nonempty != Some(true);
                        self.certain = body_falls_through || (before && may_skip);
                    }
                }
                Stmt::If(_, arms) => {
                    let mut remaining = self.certain;
                    let mut after = false;
                    for arm in arms {
                        self.certain = remaining;
                        let known = arm
                            .condition
                            .as_ref()
                            .and_then(|expr| self.known_bool(expr));
                        if let Some(condition) = &arm.condition {
                            self.expr(condition);
                        }
                        let condition_completed = self.certain;
                        if known != Some(false) {
                            self.certain = condition_completed;
                            self.scopes.push(HashSet::new());
                            self.integer_bounds.push(HashMap::new());
                            self.statements(&arm.body);
                            self.integer_bounds.pop();
                            self.scopes.pop();
                            after |= self.certain;
                        }
                        if arm.condition.is_none() || known == Some(true) {
                            remaining = false;
                            break;
                        }
                        remaining = condition_completed;
                    }
                    self.certain = after || remaining;
                }
            }
        }
    }
}

pub(super) fn validate<'a>(
    file: &File<'a>,
    types: &Types<'a>,
    errors: &mut Vec<Diagnostic>,
    budget: &mut Budget,
) {
    if file
        .decls
        .iter()
        .all(|decl| decl.predicate.is_none() && decl.policy.is_none())
    {
        return;
    }
    let mut names = HashMap::new();
    let functions = closed_functions(file);
    let random_types = types
        .iter()
        .filter_map(|(name, domain)| {
            let domain = domain.as_ref()?;
            domain
                .policy
                .as_ref()
                .is_some_and(|policy| matches!(policy.fallback, Some((BoundaryAction::Random, _))))
                .then_some((*name, domain))
        })
        .collect::<HashMap<_, _>>();
    let mut nodes = Vec::new();
    for decl in &file.decls {
        names.entry(decl.name.0).or_insert_with(|| {
            let index = nodes.len();
            nodes.push(NodeInfo {
                name: decl.name.0,
                at: decl.name.1,
                edges: vec![],
                effects: vec![],
            });
            index
        });
    }
    for function in &file.functions {
        names.entry(function.name.0).or_insert_with(|| {
            let index = nodes.len();
            nodes.push(NodeInfo {
                name: function.name.0,
                at: function.name.1,
                edges: vec![],
                effects: vec![],
            });
            index
        });
    }
    for decl in &file.decls {
        let Some(&id) = names.get(decl.name.0) else {
            continue;
        };
        let mut scan = Scanner {
            names: &names,
            random_types: &random_types,
            types,
            functions: &functions,
            budget,
            scopes: vec![HashSet::from(["value"])],
            integer_bounds: vec![
                integer_bounds(types, &decl.ty)
                    .map(|bounds| HashMap::from([("value", bounds)]))
                    .unwrap_or_default(),
            ],
            certain: true,
            edges: vec![],
            effects: vec![],
        };
        for dependency in &decl.dependencies {
            scan.name(*dependency);
        }
        if let Some((_, predicate)) = &decl.predicate {
            scan.expr(predicate);
        }
        if let Some(policy) = &decl.policy {
            for (action, _) in policy
                .underflow
                .iter()
                .chain(policy.overflow.iter())
                .chain(policy.fallback.iter())
            {
                if let BoundaryAction::Respawn(expr) | BoundaryAction::Custom(expr) = action {
                    scan.expr(expr);
                }
            }
        }
        nodes[id].edges = scan.edges;
        nodes[id].effects = scan.effects;
    }
    for function in &file.functions {
        let Some(&id) = names.get(function.name.0) else {
            continue;
        };
        let mut scan = Scanner {
            names: &names,
            random_types: &random_types,
            types,
            functions: &functions,
            budget,
            scopes: vec![
                function
                    .parameters
                    .iter()
                    .map(|param| param.name.0)
                    .collect(),
            ],
            integer_bounds: vec![
                function
                    .parameters
                    .iter()
                    .filter_map(|parameter| {
                        Some((
                            parameter.name.0,
                            integer_bounds(types, parameter.ty.as_ref()?)?,
                        ))
                    })
                    .collect(),
            ],
            certain: true,
            edges: vec![],
            effects: vec![],
        };
        for parameter in &function.parameters {
            if let Some(ty) = &parameter.ty {
                scan.random_type(ty, parameter.name.1, None);
                scan.ty(ty);
            }
        }
        if let ReturnType::Scalar(ty) = &function.result {
            scan.random_type(ty, function.name.1, None);
        }
        if let Some(body) = &function.body {
            scan.statements(&body.body);
        }
        nodes[id].edges = scan.edges;
        nodes[id].effects = scan.effects;
    }
    let mut marks = vec![(0usize, 0u8); nodes.len()];
    let mut epoch = 0usize;
    for decl in &file.decls {
        let mut sites = Vec::new();
        if let Some((at, predicate)) = &decl.predicate {
            sites.push((*at, predicate.as_ref(), "predicate"));
        }
        if let Some(policy) = &decl.policy {
            for (action, at) in policy
                .underflow
                .iter()
                .chain(policy.overflow.iter())
                .chain(policy.fallback.iter())
            {
                if let BoundaryAction::Respawn(expr) | BoundaryAction::Custom(expr) = action {
                    sites.push((*at, expr.as_ref(), "boundary action"));
                }
            }
        }
        for (at, expr, subject) in sites {
            if !types
                .get(decl.name.0)
                .and_then(Option::as_ref)
                .is_some_and(may_have_candidate)
            {
                continue;
            }
            let Some(&root) = names.get(decl.name.0) else {
                continue;
            };
            // A referenced type can reach any of its validation expressions,
            // so its graph node above intentionally combines them. The
            // expression currently being checked is a narrower entry point:
            // keep it separate to avoid attributing a sibling action's effect
            // or cycle to this site.
            let mut scan = Scanner {
                names: &names,
                random_types: &random_types,
                types,
                functions: &functions,
                budget,
                scopes: vec![HashSet::from(["value"])],
                integer_bounds: vec![
                    integer_bounds(types, &decl.ty)
                        .map(|bounds| HashMap::from([("value", bounds)]))
                        .unwrap_or_default(),
                ],
                certain: true,
                edges: vec![],
                effects: vec![],
            };
            for dependency in &decl.dependencies {
                scan.name(*dependency);
            }
            scan.expr(expr);
            let entry = nodes.len();
            nodes.push(NodeInfo {
                name: decl.name.0,
                at,
                edges: scan.edges,
                effects: scan.effects,
            });
            marks.push((0, 0));
            epoch += 1;
            let mut path = vec![entry];
            let mut stack = vec![(entry, 0usize)];
            marks[entry] = (epoch, 1);
            while let Some((node, edge)) = stack.pop() {
                if let Err(error) = budget.charge_domain(1, at) {
                    errors.push(error);
                    return;
                }
                if edge == 0 {
                    if let Some((site, kind)) = nodes[node].effects.first() {
                        let mut error = at.error(
                            DiagnosticCode::InvalidEffect,
                            format!("{subject} may perform {kind}"),
                        );
                        for &member in &path[1..] {
                            error = error.related(nodes[member].at, "validation dependency");
                        }
                        errors.push(error.related(*site, "prohibited effect"));
                        break;
                    }
                }
                if let Some(&(next, site)) = nodes[node].edges.get(edge) {
                    stack.push((node, edge + 1));
                    let color = if marks[next].0 == epoch {
                        marks[next].1
                    } else {
                        0
                    };
                    if color == 1 {
                        let first = path.iter().position(|&member| member == next).unwrap_or(0);
                        let cycle = path[first..]
                            .iter()
                            .map(|&member| nodes[member].name)
                            .chain(std::iter::once(nodes[next].name))
                            .collect::<Vec<_>>()
                            .join(" -> ");
                        let mut error = at.error(
                            DiagnosticCode::InvalidEffect,
                            format!("validation dependency cycle: {cycle}"),
                        );
                        for &member in &path[first..] {
                            error = error.related(nodes[member].at, "cycle member");
                        }
                        errors.push(error.related(site, "cycle closes here"));
                        break;
                    }
                    if color == 0 {
                        marks[next] = (epoch, 1);
                        path.push(next);
                        stack.push((next, 0));
                    }
                } else {
                    marks[node] = (epoch, 2);
                    path.pop();
                }
            }
            nodes.pop();
            marks.pop();
            debug_assert_eq!(names.get(decl.name.0), Some(&root));
        }
    }

    let functions = closed_functions(file);
    for decl in &file.decls {
        let Some(domain) = types.get(decl.name.0).and_then(Option::as_ref) else {
            continue;
        };
        let Some(policy) = &decl.policy else {
            continue;
        };
        for (action, at) in policy
            .underflow
            .iter()
            .chain(policy.overflow.iter())
            .chain(policy.fallback.iter())
        {
            let BoundaryAction::Respawn(expr) = action else {
                continue;
            };
            let valid =
                evaluate_closed_value(expr, &placeholder(domain), domain, &functions, budget)
                    .ok()
                    .flatten()
                    .map(|value| match (domain.ty, value) {
                        (Type::Rational, Value::Int(value)) => {
                            Value::Rational(crate::Rational::from_integer(value))
                        }
                        (_, value) => value,
                    })
                    .is_some_and(|value| {
                        replacement_satisfies(&value, domain, &functions, budget).unwrap_or(false)
                    });
            if !valid {
                errors.push(at.error(
                    DiagnosticCode::InvalidPolicy,
                    "respawn requires a constant inside the complete destination domain",
                ));
            }
        }
    }
}

// Closed predicates can be decided without treating an unknown helper or
// unimplemented operation as either true or false. The caller keeps the
// implementation gap when this returns None. Keep a small owned copy of the
// pure expression language because the checker consumes entry bodies while
// retaining source-name lifetimes.
#[derive(Clone)]
enum ClosedExpr<'a> {
    Lit(Span, Value),
    Read(Span, &'a str),
    Select(Span, Box<ClosedExpr<'a>>, &'a str),
    Apply(Span, Op, Vec<ClosedExpr<'a>>),
    Logic(Span, bool, Vec<ClosedExpr<'a>>),
    Call(Span, &'a str, Vec<ClosedExpr<'a>>),
    IntMembership(Span, Box<ClosedExpr<'a>>, Rc<TypeExpr<'a>>),
    Unsupported(Span),
}

impl<'a> ClosedExpr<'a> {
    fn from_expr(expr: &Expr<'a>) -> Self {
        match &expr.node {
            Node::Lit(value) => Self::Lit(expr.span, value.clone()),
            Node::Read(name) => Self::Read(expr.span, name.0),
            Node::Select(parent, field, _) => {
                Self::Select(expr.span, Box::new(Self::from_expr(parent)), field.0)
            }
            Node::Apply(op, _, args) => {
                Self::Apply(expr.span, *op, args.iter().map(Self::from_expr).collect())
            }
            Node::Logic { and, terms, .. } => {
                Self::Logic(expr.span, *and, terms.iter().map(Self::from_expr).collect())
            }
            Node::Metadata(name, member) => FixedInt::parse(name.0)
                .and_then(|width| domains::integer_metadata(&width.bounds(), member.0))
                .map_or(Self::Unsupported(expr.span), |n| {
                    Self::Lit(expr.span, Value::Int(n))
                }),
            Node::Membership(_, arg, ty)
                if ty.0.iter().all(|part| match part {
                    TypePart::Atom(name, _) => name.0 == "int" || FixedInt::parse(name.0).is_some(),
                    TypePart::Combine(..) => true,
                    _ => false,
                }) =>
            {
                Self::IntMembership(expr.span, Box::new(Self::from_expr(arg)), Rc::clone(ty))
            }
            Node::Call(name, args) => Self::Call(
                expr.span,
                name.0,
                args.iter().map(Self::from_expr).collect(),
            ),
            _ => Self::Unsupported(expr.span),
        }
    }

    fn span(&self) -> Span {
        match self {
            Self::Lit(span, _)
            | Self::Read(span, _)
            | Self::Select(span, _, _)
            | Self::Apply(span, _, _)
            | Self::Logic(span, _, _)
            | Self::IntMembership(span, _, _)
            | Self::Call(span, _, _)
            | Self::Unsupported(span) => *span,
        }
    }
}

#[derive(Clone)]
enum ClosedStmt<'a> {
    Bind(&'a str, ClosedExpr<'a>),
    Return(ClosedExpr<'a>),
    If(Vec<(Option<ClosedExpr<'a>>, Vec<ClosedStmt<'a>>)>),
    Unsupported,
}

#[derive(Clone)]
pub(super) struct ClosedFunction<'a> {
    parameters: Vec<&'a str>,
    body: Vec<ClosedStmt<'a>>,
}

pub(super) type ClosedFunctions<'a> = HashMap<&'a str, ClosedFunction<'a>>;

pub(super) fn calls_closed_function(expr: &Expr<'_>, functions: &ClosedFunctions<'_>) -> bool {
    match &expr.node {
        Node::Call(name, args) => {
            functions.contains_key(name.0)
                || args.iter().any(|arg| calls_closed_function(arg, functions))
        }
        Node::Apply(_, _, args) | Node::Array(args) | Node::Unsupported(_, _, args) => {
            args.iter().any(|arg| calls_closed_function(arg, functions))
        }
        Node::Logic { terms, .. } => terms
            .iter()
            .any(|term| calls_closed_function(term, functions)),
        Node::Select(parent, _, _) | Node::Membership(_, parent, _) => {
            calls_closed_function(parent, functions)
        }
        Node::Record(fields) => fields
            .iter()
            .any(|(_, value)| calls_closed_function(value, functions)),
        _ => false,
    }
}

enum ClosedControl<T> {
    Continue,
    Return(T),
    Unknown,
}

fn closed_statements<'a>(statements: &[Stmt<'a>]) -> Vec<ClosedStmt<'a>> {
    statements
        .iter()
        .map(|statement| match statement {
            Stmt::Bind(false, name, _, expr) => {
                ClosedStmt::Bind(name.0, ClosedExpr::from_expr(expr))
            }
            Stmt::Return(_, Some(expr)) => ClosedStmt::Return(ClosedExpr::from_expr(expr)),
            Stmt::If(_, arms) => ClosedStmt::If(
                arms.iter()
                    .map(|arm| {
                        (
                            arm.condition.as_ref().map(ClosedExpr::from_expr),
                            closed_statements(&arm.body),
                        )
                    })
                    .collect(),
            ),
            _ => ClosedStmt::Unsupported,
        })
        .collect()
}

pub(super) fn closed_functions<'a>(file: &File<'a>) -> ClosedFunctions<'a> {
    file.functions
        .iter()
        .filter_map(|function| {
            function.body.as_ref().map(|body| {
                (
                    function.name.0,
                    ClosedFunction {
                        parameters: function.parameters.iter().map(|p| p.name.0).collect(),
                        body: closed_statements(&body.body),
                    },
                )
            })
        })
        .collect()
}

#[derive(Clone)]
struct View<'d, 'a> {
    value: Value,
    domain: Option<&'d Domain<'a>>,
}

fn charge_value(value: &Value, at: Span, budget: &mut Budget) -> Result<()> {
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        let cost = match value {
            Value::Int(n) => 1 + (n.bits() / 64) as usize,
            Value::Rational(r) => 1 + ((r.numer().bits() + r.denom().bits()) / 64) as usize,
            Value::String(s) | Value::Enum(_, s) => 1 + s.len() / 8,
            Value::Array(_, fields) | Value::Record(_, fields) => {
                pending.extend(fields.iter());
                1 + fields.len()
            }
            Value::Bool(_) | Value::Float(_) | Value::Char(_) => 1,
        };
        budget.charge_domain(cost, at)?;
    }
    Ok(())
}

fn evaluate<'d, 'a>(
    expr: &ClosedExpr<'a>,
    candidate: &View<'d, 'a>,
    functions: &ClosedFunctions<'a>,
    locals: &HashMap<&'a str, View<'d, 'a>>,
    depth: usize,
    budget: &mut Budget,
) -> Result<Option<View<'d, 'a>>> {
    let at = expr.span();
    budget.charge_domain(1, at)?;
    let plain = |value| {
        Some(View {
            value,
            domain: None,
        })
    };
    match expr {
        ClosedExpr::Lit(_, value) => {
            charge_value(value, at, budget)?;
            Ok(plain(value.clone()))
        }
        ClosedExpr::Read(_, name) if locals.contains_key(name) => {
            let value = locals.get(name).unwrap();
            charge_value(&value.value, at, budget)?;
            Ok(Some(value.clone()))
        }
        ClosedExpr::Read(_, "value") => {
            charge_value(&candidate.value, expr.span(), budget)?;
            Ok(Some(candidate.clone()))
        }
        ClosedExpr::Select(_, parent, field) => {
            if let (ClosedExpr::Read(_, type_name), Some(domain)) =
                (parent.as_ref(), candidate.domain)
            {
                if let Type::Enum(owner) = domain.ty {
                    if domain.enum_names.contains(type_name)
                        && domain
                            .variants
                            .as_ref()
                            .is_some_and(|variants| variants.contains(field))
                    {
                        return Ok(plain(Value::Enum(owner, (*field).into())));
                    }
                }
            }
            let Some(parent) = evaluate(parent, candidate, functions, locals, depth, budget)?
            else {
                return Ok(None);
            };
            let (Some(domain), Value::Record(_, values)) = (parent.domain, parent.value) else {
                return Ok(None);
            };
            let Some(fields) = &domain.fields else {
                return Ok(None);
            };
            let Some((index, (_, field_domain))) = fields
                .iter()
                .enumerate()
                .find(|(_, (name, _))| name == field)
            else {
                return Ok(None);
            };
            Ok(values.get(index).cloned().map(|value| View {
                value,
                domain: Some(field_domain),
            }))
        }
        ClosedExpr::Apply(at, op, args) => {
            let mut values = Vec::with_capacity(args.len());
            for arg in args {
                let Some(value) = evaluate(arg, candidate, functions, locals, depth, budget)?
                else {
                    return Ok(None);
                };
                values.push(value.value);
            }
            if matches!(op, Op::Mul) {
                let bits = values
                    .iter()
                    .filter_map(|value| match value {
                        Value::Int(n) => Some(n.bits()),
                        _ => None,
                    })
                    .sum::<u64>();
                if bits > 1_048_576 {
                    return Err(at.limit());
                }
            }
            let refs = values.iter().collect::<Vec<_>>();
            for value in &values {
                charge_value(value, *at, budget)?;
            }
            let value = op.eval(&refs).map_err(|code| {
                at.error(
                    DiagnosticCode::from_name(code).unwrap_or(DiagnosticCode::InternalError),
                    format!("predicate operation failed: {code}"),
                )
            })?;
            if let Value::Int(n) = &value {
                if n.bits() > 1_048_576 {
                    return Err(at.limit());
                }
                budget.charge_domain(1 + (n.bits() / 64) as usize, *at)?;
            }
            Ok(plain(value))
        }
        ClosedExpr::Logic(_, and, terms) => {
            for term in terms {
                let Some(value) = evaluate(term, candidate, functions, locals, depth, budget)?
                else {
                    return Ok(None);
                };
                let Value::Bool(value) = value.value else {
                    return Ok(None);
                };
                if value != *and {
                    return Ok(plain(Value::Bool(value)));
                }
            }
            Ok(plain(Value::Bool(*and)))
        }
        ClosedExpr::Call(_, "rational", args) if args.len() == 1 => {
            let Some(arg) = evaluate(&args[0], candidate, functions, locals, depth, budget)? else {
                return Ok(None);
            };
            match arg.value {
                Value::Int(n) => Ok(plain(Value::Rational(n.into()))),
                v @ Value::Rational(_) => Ok(plain(v)),
                _ => Ok(None),
            }
        }
        ClosedExpr::Call(_, "float", args) if args.len() == 1 => {
            let Some(arg) = evaluate(&args[0], candidate, functions, locals, depth, budget)? else {
                return Ok(None);
            };
            match arg.value {
                value @ Value::Float(_) => Ok(plain(value)),
                _ => Ok(None),
            }
        }
        ClosedExpr::IntMembership(_, arg, ty) => {
            let Some(view) = evaluate(arg, candidate, functions, locals, depth, budget)? else {
                return Ok(None);
            };
            let Value::Int(n) = view.value else {
                return Ok(None);
            };
            let mut errors = Vec::new();
            let target = domain(&Types::new(), ty, &mut errors, budget);
            if let Some(error) = errors.into_iter().next() {
                return Err(error);
            }
            let Some(target) = target else {
                return Ok(None);
            };
            if let Some(predicate) = target.integer {
                budget.charge_domain(predicate.cost(), at)?;
                Ok(plain(Value::Bool(predicate.contains(&n))))
            } else if let Some(set) = target.bounds {
                budget.charge_domain(set.cost(), at)?;
                Ok(plain(Value::Bool(set.contains(&n))))
            } else {
                Ok(plain(Value::Bool(true)))
            }
        }
        ClosedExpr::Call(_, name, args) => {
            if let ("base", [arg]) = (*name, args.as_slice()) {
                return evaluate(arg, candidate, functions, locals, depth, budget);
            }
            if let (Some(width), [arg]) = (FixedInt::parse(name), args.as_slice()) {
                let Some(view) = evaluate(arg, candidate, functions, locals, depth, budget)? else {
                    return Ok(None);
                };
                let Value::Int(n) = view.value else {
                    return Ok(None);
                };
                let bounds = width.bounds();
                budget.charge_domain(bounds.cost(), at)?;
                if !bounds.contains(&n) {
                    return Err(at.error(
                        DiagnosticCode::ConstraintViolation,
                        format!("{n} is outside {name}"),
                    ));
                }
                return Ok(plain(Value::Int(n)));
            }
            if depth >= 256 {
                return Ok(None);
            }
            let Some(function) = functions.get(name) else {
                return Ok(None);
            };
            if function.parameters.len() != args.len() {
                return Ok(None);
            }
            let mut call_locals = HashMap::new();
            for (parameter, arg) in function.parameters.iter().zip(args) {
                let Some(value) = evaluate(arg, candidate, functions, locals, depth, budget)?
                else {
                    return Ok(None);
                };
                call_locals.insert(*parameter, value);
            }
            match evaluate_statements(
                &function.body,
                candidate,
                functions,
                &mut call_locals,
                depth + 1,
                budget,
            )? {
                ClosedControl::Return(value) => Ok(Some(value)),
                ClosedControl::Continue | ClosedControl::Unknown => Ok(None),
            }
        }
        ClosedExpr::Read(..) | ClosedExpr::Unsupported(..) => Ok(None),
    }
}

fn evaluate_statements<'d, 'a>(
    statements: &[ClosedStmt<'a>],
    candidate: &View<'d, 'a>,
    functions: &ClosedFunctions<'a>,
    locals: &mut HashMap<&'a str, View<'d, 'a>>,
    depth: usize,
    budget: &mut Budget,
) -> Result<ClosedControl<View<'d, 'a>>> {
    for statement in statements {
        match statement {
            ClosedStmt::Bind(name, expr) => {
                let Some(value) = evaluate(expr, candidate, functions, locals, depth, budget)?
                else {
                    return Ok(ClosedControl::Unknown);
                };
                locals.insert(*name, value);
            }
            ClosedStmt::Return(expr) => {
                return Ok(
                    match evaluate(expr, candidate, functions, locals, depth, budget)? {
                        Some(value) => ClosedControl::Return(value),
                        None => ClosedControl::Unknown,
                    },
                );
            }
            ClosedStmt::If(arms) => {
                for (condition, body) in arms {
                    let selected = match condition {
                        None => true,
                        Some(condition) => {
                            let Some(value) =
                                evaluate(condition, candidate, functions, locals, depth, budget)?
                            else {
                                return Ok(ClosedControl::Unknown);
                            };
                            let Value::Bool(value) = value.value else {
                                return Ok(ClosedControl::Unknown);
                            };
                            value
                        }
                    };
                    if selected {
                        let mut arm_locals = locals.clone();
                        match evaluate_statements(
                            body,
                            candidate,
                            functions,
                            &mut arm_locals,
                            depth,
                            budget,
                        )? {
                            ClosedControl::Return(value) => {
                                return Ok(ClosedControl::Return(value));
                            }
                            ClosedControl::Unknown => return Ok(ClosedControl::Unknown),
                            ClosedControl::Continue => break,
                        }
                    }
                }
            }
            ClosedStmt::Unsupported => return Ok(ClosedControl::Unknown),
        }
    }
    Ok(ClosedControl::Continue)
}

pub(super) fn evaluate_closed<'a>(
    expr: &Expr<'a>,
    value: &Value,
    domain: &Domain<'a>,
    functions: &ClosedFunctions<'a>,
    budget: &mut Budget,
) -> Result<Option<bool>> {
    let candidate = View {
        value: value.clone(),
        domain: Some(domain),
    };
    Ok(evaluate(
        &ClosedExpr::from_expr(expr),
        &candidate,
        functions,
        &HashMap::new(),
        0,
        budget,
    )?
    .and_then(|view| match view.value {
        Value::Bool(result) => Some(result),
        _ => None,
    }))
}

pub(super) fn evaluate_closed_value<'a>(
    expr: &Expr<'a>,
    value: &Value,
    domain: &Domain<'a>,
    functions: &ClosedFunctions<'a>,
    budget: &mut Budget,
) -> Result<Option<Value>> {
    let candidate = View {
        value: value.clone(),
        domain: Some(domain),
    };
    Ok(evaluate(
        &ClosedExpr::from_expr(expr),
        &candidate,
        functions,
        &HashMap::new(),
        0,
        budget,
    )?
    .map(|view| view.value))
}

fn placeholder(domain: &Domain<'_>) -> Value {
    match domain.ty {
        Type::Int => Value::Int(BigInt::ZERO),
        Type::Rational => Value::Rational(BigInt::ZERO.into()),
        Type::Float => Value::Float(crate::Binary64::new(0.0)),
        Type::Bool => Value::Bool(false),
        Type::String => Value::String(String::new().into()),
        Type::Char => Value::Char('\0'),
        Type::Array(ty) => Value::Array(ty, Vec::new().into()),
        Type::Record(owner) => Value::Record(
            owner,
            domain
                .fields
                .as_ref()
                .map(|fields| fields.iter().map(|(_, field)| placeholder(field)).collect())
                .unwrap_or_default(),
        ),
        Type::Enum(owner) => Value::Enum(
            owner,
            domain
                .variants
                .as_ref()
                .and_then(|variants| variants.first().copied())
                .unwrap_or("")
                .into(),
        ),
    }
}

pub(super) fn replacement_satisfies<'a>(
    value: &Value,
    domain: &Domain<'a>,
    functions: &ClosedFunctions<'a>,
    budget: &mut Budget,
) -> Result<bool> {
    if value.ty() != domain.ty {
        return Ok(false);
    }
    for stage in domain.stages.ordered(Span(0, 0), budget)? {
        let valid = match stage {
            ValidationStage::Bounds(set) => match value {
                Value::Int(n) => set.contains(n),
                Value::Char(c) => set.contains(&scalar_rank(*c)),
                _ => false,
            },
            ValidationStage::Integer(predicate) => match value {
                Value::Int(n) => predicate.contains(n),
                Value::Char(c) => predicate.contains(&scalar_rank(*c)),
                _ => false,
            },
            ValidationStage::Float(predicate) => {
                matches!(value, Value::Float(n) if predicate.contains(*n))
            }
            ValidationStage::Rational(set) => {
                matches!(value, Value::Rational(n) if set.contains(n))
            }
            ValidationStage::Text(rules) => match value {
                Value::String(text) => rules
                    .check(text, domain.name, "respawn", Span(0, 0), budget)
                    .is_ok(),
                _ => false,
            },
            ValidationStage::Array(rules) => {
                matches!(value, Value::Array(_, values) if rules.violation(values).is_none())
            }
            ValidationStage::Set(op, left, right) => {
                let lhs = replacement_satisfies(value, left, functions, budget)?;
                match op {
                    SetOp::Union if lhs => true,
                    SetOp::Intersection | SetOp::Difference if !lhs => false,
                    SetOp::Union | SetOp::Intersection => {
                        replacement_satisfies(value, right, functions, budget)?
                    }
                    SetOp::Difference => !replacement_satisfies(value, right, functions, budget)?,
                }
            }
            ValidationStage::Predicate(_, predicate) => {
                evaluate_closed(predicate, value, domain, functions, budget)? == Some(true)
            }
        };
        if !valid {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_dependency_cycles_use_bounded_iterative_traversal() {
        let count = 2_048;
        let mut source = String::from("type T is int where f0(value);");
        for i in 0..count {
            let next = (i + 1) % count;
            source.push_str(&format!("fn f{i}(x:int)->bool{{return f{next}(x);}}"));
        }
        source.push_str("fn main(){}");
        let tokens = crate::scan(source.as_bytes()).unwrap();
        let file = crate::parse::file(&tokens).unwrap();
        let mut errors = vec![];
        let mut budget = Budget::default();
        let types = domains::declarations(&file, &mut errors, &mut budget, &HashSet::new(), false);
        validate(&file, &types, &mut errors, &mut budget);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, "InvalidEffect");
        assert_eq!(errors[0].related.len(), count + 1);
    }
}
