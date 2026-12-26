//! Check effects and validation dependencies reachable from predicates.
use super::*;

struct NodeInfo<'a> {
    name: &'a str,
    at: Span,
    edges: Vec<(usize, Span)>,
    effects: Vec<(Span, &'static str)>,
}

struct Scanner<'a, 'b> {
    names: &'b HashMap<&'a str, usize>,
    scopes: Vec<HashSet<&'a str>>,
    // Unknown reachability remains an implementation gap until the
    // reference flow analysis can establish it; do not reject it here.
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

fn certainly_empty(ty: &TypeExpr<'_>) -> bool {
    matches!(ty.0.as_slice(), [TypePart::Atom(Name("int" | "char", _), Some(Constraint::Bounds { ranges, .. }))] if ranges.iter().all(|(lo, hi)| lo > hi))
}

fn certainly_nonempty(ty: &TypeExpr<'_>) -> bool {
    matches!(ty.0.as_slice(), [TypePart::Atom(Name("int" | "char", _), Some(Constraint::Bounds { ranges, .. }))] if ranges.iter().any(|(lo, hi)| lo <= hi))
}

fn unrestricted_primitive(ty: &TypeExpr<'_>) -> bool {
    matches!(
        ty.0.as_slice(),
        [TypePart::Atom(
            Name("int" | "bool" | "char" | "string", _),
            None
        )]
    )
}

fn may_return(body: &[Stmt<'_>]) -> bool {
    body.iter().any(|statement| match statement {
        Stmt::Return(..) => true,
        Stmt::If(_, arms) => arms.iter().any(|arm| may_return(&arm.body)),
        Stmt::For(_, _, _, body) => may_return(body),
        _ => false,
    })
}

// Until dynamic predicate execution and ordered refinements are implemented,
// only this closed subset can supply a phase-six predicate verdict.
pub(super) fn closed_subset(expr: &Expr<'_>) -> bool {
    match &expr.node {
        Node::Lit(_) | Node::Read(Name("value", _)) => true,
        Node::Select(value, _, _) => closed_subset(value),
        Node::Apply(_, _, args) | Node::Logic { terms: args, .. } => args.iter().all(closed_subset),
        _ => false,
    }
}

fn may_fail(expr: &Expr<'_>) -> bool {
    match &expr.node {
        Node::Call(..)
        | Node::Draw(..)
        | Node::Membership(..)
        | Node::Metadata(..)
        | Node::Unsupported(..) => true,
        Node::Apply(Op::Div | Op::Rem, _, args) => {
            !matches!(args.get(1).map(|arg| &arg.node), Some(Node::Lit(Value::Int(n))) if n != &BigInt::ZERO)
                || args.iter().any(may_fail)
        }
        Node::Logic { and, terms, .. } => {
            for term in terms {
                if may_fail(term) {
                    return true;
                }
                if known_bool(term).is_some_and(|value| value != *and) {
                    break;
                }
            }
            false
        }
        Node::Apply(_, _, args) => args.iter().any(may_fail),
        Node::Record(entries) => entries.iter().any(|(_, value)| may_fail(value)),
        Node::Select(value, _, _) => may_fail(value),
        Node::Read(_) | Node::Lit(_) => false,
    }
}

impl<'a> Scanner<'a, '_> {
    fn local(&self, name: &str) -> bool {
        self.scopes.iter().rev().any(|scope| scope.contains(name))
    }
    fn name(&mut self, name: Name<'a>) {
        self.reference(name.0, name.1);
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
                TypePart::Array(element, _) => self.ty(element),
                TypePart::Enum(..) | TypePart::Combine(..) => {}
            }
        }
    }

    fn expr(&mut self, expr: &Expr<'a>) {
        match &expr.node {
            Node::Draw(at, ty) => {
                self.ty(ty);
                if self.certain {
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
                    self.name(*name);
                }
            }
            Node::Metadata(name, _) => self.name(*name),
            Node::Membership(_, value, ty) => {
                self.expr(value);
                self.ty(ty);
            }
            Node::Select(value, _, _) => self.expr(value),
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
            Node::Apply(_, _, args) | Node::Unsupported(_, _, args) => {
                for arg in args {
                    self.expr(arg);
                }
            }
            Node::Logic { and, terms, .. } => {
                let before = self.certain;
                for term in terms {
                    self.expr(term);
                    match known_bool(term) {
                        Some(value) if value != *and => break,
                        None => self.certain = false,
                        _ => {}
                    }
                }
                self.certain = before;
            }
            Node::Read(_) | Node::Lit(_) => {}
        }
        self.certain &= !may_fail(expr);
    }

    fn statements(&mut self, statements: &[Stmt<'a>]) {
        for statement in statements {
            match statement {
                Stmt::Return(_, value) => {
                    if let Some(value) = value {
                        self.expr(value);
                    }
                    break;
                }
                Stmt::Bind(_, name, annotation, value) => {
                    self.expr(value);
                    if let Annotation::Scalar(ty) = annotation {
                        self.ty(ty);
                    }
                    self.scopes.last_mut().unwrap().insert(name.0);
                }
                Stmt::Set(name, _, value) => {
                    self.expr(value);
                    // Whether a write commits depends on its destination's
                    // constraints. Defer this to the flow-aware pass.
                    let _ = name;
                    self.certain = false;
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
                        self.name(*name);
                    }
                    self.certain = false;
                }
                Stmt::For(_, name, ty, body) => {
                    if let Some(ty) = ty {
                        self.ty(ty);
                    }
                    if !ty.as_ref().is_some_and(certainly_empty) {
                        let before = self.certain;
                        self.certain &= ty.as_ref().is_some_and(certainly_nonempty);
                        self.scopes.push(HashSet::from([name.0]));
                        self.statements(body);
                        self.scopes.pop();
                        self.certain = before && body.is_empty();
                    }
                }
                Stmt::If(_, arms) => {
                    let before = self.certain;
                    let mut fallthrough = before;
                    let mut possible_return = false;
                    let mut possible_failure = false;
                    for arm in arms {
                        self.certain = fallthrough;
                        let known = arm.condition.as_ref().and_then(known_bool);
                        if let Some(condition) = &arm.condition {
                            self.expr(condition);
                            possible_failure |= may_fail(condition);
                        }
                        let condition_completed = self.certain;
                        if known != Some(false) {
                            self.certain = condition_completed
                                && (arm.condition.is_none() || known == Some(true));
                            possible_return |= may_return(&arm.body);
                            self.scopes.push(HashSet::new());
                            self.statements(&arm.body);
                            self.scopes.pop();
                        }
                        if arm.condition.is_none() || known == Some(true) {
                            break;
                        }
                        fallthrough = condition_completed && known == Some(false);
                    }
                    self.certain = before && !possible_return && !possible_failure;
                }
            }
        }
    }
}

pub(super) fn validate<'a>(file: &File<'a>, errors: &mut Vec<Diagnostic>, budget: &mut Budget) {
    if file.decls.iter().all(|decl| decl.predicate.is_none()) {
        return;
    }
    let mut names = HashMap::new();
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
    let mut safe_follow = vec![false; nodes.len()];
    for decl in &file.decls {
        if let Some(&id) = names.get(decl.name.0) {
            safe_follow[id] = unrestricted_primitive(&decl.ty);
        }
    }
    for function in &file.functions {
        if let Some(&id) = names.get(function.name.0) {
            safe_follow[id] = function
                .parameters
                .iter()
                .all(|parameter| parameter.ty.as_ref().is_some_and(unrestricted_primitive));
        }
    }
    for decl in &file.decls {
        let Some(&id) = names.get(decl.name.0) else {
            continue;
        };
        let mut scan = Scanner {
            names: &names,
            scopes: vec![HashSet::from(["value"])],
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
        nodes[id].edges = scan.edges;
        nodes[id].effects = scan.effects;
    }
    for function in &file.functions {
        let Some(&id) = names.get(function.name.0) else {
            continue;
        };
        let mut scan = Scanner {
            names: &names,
            scopes: vec![
                function
                    .parameters
                    .iter()
                    .map(|param| param.name.0)
                    .collect(),
            ],
            certain: true,
            edges: vec![],
            effects: vec![],
        };
        for parameter in &function.parameters {
            if let Some(ty) = &parameter.ty {
                scan.ty(ty);
            }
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
        let Some((at, _)) = &decl.predicate else {
            continue;
        };
        if !unrestricted_primitive(&decl.ty) && !certainly_nonempty(&decl.ty) {
            continue;
        }
        let Some(&root) = names.get(decl.name.0) else {
            continue;
        };
        epoch += 1;
        let mut path = vec![root];
        let mut stack = vec![(root, 0usize)];
        marks[root] = (epoch, 1);
        while let Some((node, edge)) = stack.pop() {
            if let Err(error) = budget.charge_domain(1, *at) {
                errors.push(error);
                return;
            }
            if edge == 0 {
                if let Some((site, kind)) = nodes[node].effects.first() {
                    let mut error = at.error(
                        DiagnosticCode::InvalidEffect,
                        format!("predicate may perform {kind}"),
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
                if !safe_follow[next] {
                    continue;
                }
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
    }
}

// Closed predicates can be decided without treating an unknown helper or
// unimplemented operation as either true or false. The caller keeps the
// implementation gap when this returns None.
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
            Value::String(s) | Value::Enum(_, s) => 1 + s.len() / 8,
            Value::Record(_, fields) => {
                pending.extend(fields.iter());
                1 + fields.len()
            }
            Value::Bool(_) | Value::Char(_) => 1,
        };
        budget.charge_domain(cost, at)?;
    }
    Ok(())
}

fn evaluate<'d, 'a>(
    expr: &Expr<'a>,
    candidate: &View<'d, 'a>,
    budget: &mut Budget,
) -> Result<Option<View<'d, 'a>>> {
    budget.charge_domain(1, expr.span)?;
    let plain = |value| {
        Some(View {
            value,
            domain: None,
        })
    };
    match &expr.node {
        Node::Lit(value) => {
            charge_value(value, expr.span, budget)?;
            Ok(plain(value.clone()))
        }
        Node::Read(Name("value", _)) => {
            charge_value(&candidate.value, expr.span, budget)?;
            Ok(Some(candidate.clone()))
        }
        Node::Select(parent, field, _) => {
            let Some(parent) = evaluate(parent, candidate, budget)? else {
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
                .find(|(_, (name, _))| *name == field.0)
            else {
                return Ok(None);
            };
            Ok(values.get(index).cloned().map(|value| View {
                value,
                domain: Some(field_domain),
            }))
        }
        Node::Apply(op, at, args) => {
            let mut values = Vec::with_capacity(args.len());
            for arg in args {
                let Some(value) = evaluate(arg, candidate, budget)? else {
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
        Node::Logic { and, terms, .. } => {
            for term in terms {
                let Some(value) = evaluate(term, candidate, budget)? else {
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
        Node::Read(_)
        | Node::Draw(..)
        | Node::Call(..)
        | Node::Membership(..)
        | Node::Metadata(..)
        | Node::Record(..)
        | Node::Unsupported(..) => Ok(None),
    }
}

pub(super) fn evaluate_closed<'a>(
    expr: &Expr<'a>,
    value: &Value,
    domain: &Domain<'a>,
    budget: &mut Budget,
) -> Result<Option<bool>> {
    let candidate = View {
        value: value.clone(),
        domain: Some(domain),
    };
    Ok(
        evaluate(expr, &candidate, budget)?.and_then(|view| match view.value {
            Value::Bool(result) => Some(result),
            _ => None,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_dependency_cycles_use_bounded_iterative_traversal() {
        let count = 2_048;
        let mut source = String::from("type T=int where f0(value);");
        for i in 0..count {
            let next = (i + 1) % count;
            source.push_str(&format!("fn f{i}(x:int)->bool{{return f{next}(x);}}"));
        }
        source.push_str("fn main(){}");
        let tokens = crate::scan(source.as_bytes()).unwrap();
        let file = crate::parse::file(&tokens).unwrap();
        let mut errors = vec![];
        let mut budget = Budget::default();
        validate(&file, &mut errors, &mut budget);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].code, "InvalidEffect");
        assert_eq!(errors[0].related.len(), count + 1);
    }
}
