//! Module registration and source-order-independent function name resolution.
//! This pass checks every body, including uncalled functions and dead source.
//! Multi-function lowering belongs to later work.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Type,
    Function,
    Family,
}

pub(super) struct Modules<'a> {
    pub functions: HashMap<&'a str, Option<Span>>,
    pub invalid_types: HashSet<&'a str>,
}

#[derive(Clone)]
struct Signature<'a> {
    parameters: Vec<Option<Domain<'a>>>,
    result: Option<Domain<'a>>,
    nonvoid: bool,
}

pub(super) fn register<'a>(file: &File<'a>, errors: &mut Vec<Diagnostic>) -> Modules<'a> {
    let mut heads = file
        .decls
        .iter()
        .map(|decl| (decl.name, Kind::Type))
        .chain(file.functions.iter().map(|fun| (fun.name, Kind::Function)))
        .chain(
            file.families
                .iter()
                .copied()
                .map(|name| (name, Kind::Family)),
        )
        .collect::<Vec<_>>();
    heads.sort_by_key(|(name, _)| name.1.0);
    let mut first = HashMap::<&str, (Span, Kind)>::new();
    let mut functions = HashMap::new();
    let mut invalid_types = HashSet::new();
    for (Name(name, span), kind) in heads {
        if name == "print" {
            errors.push(span.error(DiagnosticCode::DuplicateBinding, "cannot declare 'print'"));
            if kind != Kind::Function {
                invalid_types.insert(name);
            }
            if kind == Kind::Function {
                functions.insert(name, None);
            }
            continue;
        }
        if let Some(&(prior, prior_kind)) = first.get(name) {
            // The parser reports repeated main functions. A preceding type
            // or family named main was already diagnosed against file.main.
            if !(name == "main" && kind == Kind::Function) {
                errors.push(
                    span.error(
                        DiagnosticCode::DuplicateBinding,
                        format!("duplicate '{name}'"),
                    )
                    .related(prior, "first declaration"),
                );
            }
            if kind != Kind::Function || prior_kind != Kind::Function {
                invalid_types.insert(name);
            }
            if kind == Kind::Function || prior_kind == Kind::Function {
                functions.insert(name, None);
            }
            continue;
        }
        first.insert(name, (span, kind));
        if name == "main" && kind != Kind::Function {
            errors.push(match file.main {
                Some(main) => {
                    let (first, second) = if main.0 > span.0 {
                        (span, main)
                    } else {
                        (main, span)
                    };
                    second
                        .error(DiagnosticCode::DuplicateBinding, "duplicate main")
                        .related(first, "first declaration")
                }
                None => span.error(DiagnosticCode::InvalidEntry, "main must be a function"),
            });
            invalid_types.insert(name);
        }
        if kind == Kind::Function {
            functions.insert(name, Some(span));
        } else if kind == Kind::Family {
            // The feature is disabled, but its type-position name is reserved.
            invalid_types.insert(name);
        }
    }
    Modules {
        functions,
        invalid_types,
    }
}

pub(super) fn validate<'a>(
    file: &File<'a>,
    types: &Types<'a>,
    modules: &Modules<'a>,
    errors: &mut Vec<Diagnostic>,
    budget: &mut Budget,
    declaration_only: bool,
) -> Option<Diagnostic> {
    let mut gap = None;
    let mut names = HashMap::new();
    let mut signatures = Vec::new();
    for fun in &file.functions {
        let parameters = fun
            .parameters
            .iter()
            .map(|param| {
                param
                    .ty
                    .as_ref()
                    .and_then(|ty| domain(types, ty, errors, budget))
            })
            .collect();
        let result = match &fun.result {
            ReturnType::Scalar(ty) => domain(types, ty, errors, budget),
            ReturnType::Void | ReturnType::Unsupported => None,
        };
        names.entry(fun.name.0).or_insert(signatures.len());
        signatures.push(Signature {
            parameters,
            result,
            nonvoid: matches!(&fun.result, ReturnType::Scalar(_)),
        });
    }
    for (index, fun) in file.functions.iter().enumerate() {
        let mut scope = Resolver {
            types,
            functions: &modules.functions,
            errors,
            budget,
            frames: vec![HashMap::new()],
        };
        for param in &fun.parameters {
            scope.bind(param.name, false);
        }
        if let Some(body) = &fun.body {
            gap.get_or_insert_with(|| fun.name.1.gap("user-defined function lowering"));
            scope.statements(&body.body);
            let mut returns = Returns {
                types,
                names: &names,
                signatures: &signatures,
                errors: scope.errors,
                budget: scope.budget,
                frames: vec![HashMap::new()],
                result: signatures[index].result.clone(),
                nonvoid: signatures[index].nonvoid,
            };
            for (param, ty) in fun.parameters.iter().zip(&signatures[index].parameters) {
                returns.frames[0].entry(param.name.0).or_insert(ty.clone());
            }
            if !returns.statements(&body.body) && returns.nonvoid && returns.result.is_some() {
                returns.errors.push(fun.name.1.error(
                    DiagnosticCode::InvalidOperation,
                    format!(
                        "function '{}' may fall through without a return",
                        fun.name.0
                    ),
                ));
            }
            if declaration_only {
                if let Some(deferred) = &body.gap {
                    returns.errors.push(
                        deferred.span.error(
                            DiagnosticCode::from_name(deferred.code)
                                .unwrap_or(DiagnosticCode::InternalError),
                            deferred.message.clone(),
                        ),
                    );
                }
            }
        }
    }
    if declaration_only {
        for entry in &file.entries {
            let mut scope = Resolver {
                types,
                functions: &modules.functions,
                errors,
                budget,
                frames: vec![HashMap::new()],
            };
            scope.statements(&entry.body);
            let mut returns = Returns {
                types,
                names: &names,
                signatures: &signatures,
                errors: scope.errors,
                budget: scope.budget,
                frames: vec![HashMap::new()],
                result: None,
                nonvoid: false,
            };
            returns.statements(&entry.body);
            if let Some(deferred) = &entry.gap {
                returns.errors.push(
                    deferred.span.error(
                        DiagnosticCode::from_name(deferred.code)
                            .unwrap_or(DiagnosticCode::InternalError),
                        deferred.message.clone(),
                    ),
                );
            }
        }
    }
    gap
}

struct Resolver<'a, 'b> {
    types: &'b Types<'a>,
    functions: &'b HashMap<&'a str, Option<Span>>,
    errors: &'b mut Vec<Diagnostic>,
    budget: &'b mut Budget,
    frames: Vec<HashMap<&'a str, (Span, bool)>>,
}

impl<'a> Resolver<'a, '_> {
    fn ty(&mut self, ty: &TypeExpr<'a>) {
        domain(self.types, ty, self.errors, self.budget);
    }

    fn bind(&mut self, Name(name, span): Name<'a>, mutable: bool) {
        let frame = self.frames.last_mut().expect("function scope");
        if let Some(&(first, _)) = frame.get(name) {
            self.errors.push(
                span.error(
                    DiagnosticCode::DuplicateBinding,
                    format!("duplicate '{name}'"),
                )
                .related(first, "first binding"),
            );
        } else {
            frame.insert(name, (span, mutable));
        }
    }

    fn local(&self, name: &str) -> Option<(Span, bool)> {
        self.frames
            .iter()
            .rev()
            .find_map(|frame| frame.get(name).copied())
    }

    fn missing(&mut self, Name(name, span): Name<'a>) {
        let (code, message) = if name == "print" || self.functions.contains_key(name) {
            (
                DiagnosticCode::InvalidOperation,
                format!("function '{name}' is not a value"),
            )
        } else if let Some(value) = self.types.get(name) {
            if value.is_none() {
                return;
            }
            (
                DiagnosticCode::InvalidOperation,
                format!("type '{name}' is not a value"),
            )
        } else {
            (
                DiagnosticCode::UnknownName,
                format!("unknown value '{name}'"),
            )
        };
        self.errors.push(span.error(code, message));
    }

    fn call(&mut self, name: Name<'a>, args: &[Expr<'a>]) {
        for arg in args {
            self.expr(arg);
        }
        if self.local(name.0).is_some() {
            self.errors.push(name.1.error(
                DiagnosticCode::InvalidOperation,
                format!("'{}' is not callable", name.0),
            ));
        } else if !matches!(
            name.0,
            "print" | "base" | "int" | "bool" | "char" | "string"
        ) && !self.functions.contains_key(name.0)
            && !self.types.contains_key(name.0)
            && !other_scalar(name.0)
        {
            self.errors.push(name.1.error(
                DiagnosticCode::UnknownName,
                format!("unknown callee '{}'", name.0),
            ));
        }
    }

    fn expr(&mut self, expr: &Expr<'a>) {
        match &expr.node {
            Node::Read(name) if self.local(name.0).is_none() => self.missing(*name),
            Node::Read(_) | Node::Lit(_) => {}
            Node::Call(name, args) => self.call(*name, args),
            Node::Draw(_, ty) => self.ty(ty),
            Node::Membership(_, value, ty) => {
                self.expr(value);
                self.ty(ty);
            }
            Node::Metadata(name, _) => {
                record(self.errors, resolve(self.types, *name));
            }
            Node::Apply(_, _, args) | Node::Unsupported(_, _, args) => {
                for arg in args {
                    self.expr(arg);
                }
            }
            Node::Logic { terms, .. } => {
                for term in terms {
                    self.expr(term);
                }
            }
        }
    }

    fn statements(&mut self, body: &[Stmt<'a>]) {
        for stmt in body {
            match stmt {
                Stmt::If(_, arms) => {
                    for arm in arms {
                        if let Some(condition) = &arm.condition {
                            self.expr(condition);
                        }
                        self.frames.push(HashMap::new());
                        self.statements(&arm.body);
                        self.frames.pop();
                    }
                }
                Stmt::For(_, name, ty, body) => {
                    if let Some(ty) = ty {
                        self.ty(ty);
                    }
                    self.frames.push(HashMap::new());
                    self.bind(*name, false);
                    self.statements(body);
                    self.frames.pop();
                }
                Stmt::Return(_, value) => {
                    if let Some(value) = value {
                        self.expr(value);
                    }
                }
                Stmt::Bind(mutable, name, annotation, value) => {
                    self.expr(value);
                    if let Annotation::Scalar(ty) = annotation {
                        self.ty(ty);
                    }
                    self.bind(*name, *mutable);
                }
                Stmt::Set(name, _, value) => {
                    self.expr(value);
                    if let Some((first, false)) = self.local(name.0) {
                        self.errors.push(
                            name.1
                                .error(
                                    DiagnosticCode::NotMutable,
                                    format!("'{}' is immutable", name.0),
                                )
                                .related(first, "immutable binding"),
                        );
                    } else if self.local(name.0).is_none() {
                        self.missing(*name);
                    }
                }
                Stmt::Call(name, args) => self.call(*name, args),
            }
        }
    }
}

// This pass uses types rather than representative values. It checks all
// bodies, including uncalled functions, without executing recursive calls or
// walking the values of a finite interval.
struct Returns<'a, 'b> {
    types: &'b Types<'a>,
    names: &'b HashMap<&'a str, usize>,
    signatures: &'b [Signature<'a>],
    errors: &'b mut Vec<Diagnostic>,
    budget: &'b mut Budget,
    frames: Vec<HashMap<&'a str, Option<Domain<'a>>>>,
    result: Option<Domain<'a>>,
    nonvoid: bool,
}

impl<'a> Returns<'a, '_> {
    fn plain(ty: Type) -> Domain<'a> {
        Domain {
            ty,
            name: None,
            bounds: None,
            text: Default::default(),
            correction: None,
        }
    }

    fn ty(&mut self, ty: &TypeExpr<'a>) -> Option<Domain<'a>> {
        domain(self.types, ty, self.errors, self.budget)
    }

    fn local(&self, name: &str) -> Option<Option<Domain<'a>>> {
        self.frames
            .iter()
            .rev()
            .find_map(|frame| frame.get(name).cloned())
    }

    fn compatible(expected: &Domain<'a>, actual: &Domain<'a>) -> bool {
        expected.ty == actual.ty && actual.name.is_none_or(|n| expected.name == Some(n))
    }

    fn require(&mut self, span: Span, expected: &Domain<'a>, actual: &Domain<'a>) {
        if !Self::compatible(expected, actual) {
            self.errors.push(span.error(
                DiagnosticCode::WrongType,
                format!(
                    "expected {:?} {:?}, got {:?} {:?}",
                    expected.name, expected.ty, actual.name, actual.ty
                ),
            ));
        }
    }

    fn call(&mut self, name: Name<'a>, args: &[Expr<'a>], used: bool) -> Option<Domain<'a>> {
        let values = args.iter().map(|arg| self.expr(arg)).collect::<Vec<_>>();
        if self.local(name.0).is_some() {
            return None;
        }
        if let Some(&index) = self.names.get(name.0) {
            let signature = self.signatures[index].clone();
            let arity_matches = args.len() == signature.parameters.len();
            let mut valid = arity_matches
                && values.iter().all(Option::is_some)
                && signature.parameters.iter().all(Option::is_some);
            if !arity_matches {
                self.errors.push(name.1.error(
                    DiagnosticCode::WrongArity,
                    format!(
                        "{} expects {} arguments, got {}",
                        name.0,
                        signature.parameters.len(),
                        args.len()
                    ),
                ));
            }
            for (expected, actual) in signature.parameters.iter().zip(&values) {
                if let (Some(expected), Some(actual)) = (expected, actual) {
                    if !Self::compatible(expected, actual) {
                        self.require(name.1, expected, actual);
                        valid = false;
                    }
                }
            }
            if used && !signature.nonvoid {
                self.errors.push(name.1.error(
                    DiagnosticCode::InvalidOperation,
                    format!("void function '{}' cannot supply a value", name.0),
                ));
            }
            return valid.then_some(signature.result).flatten();
        }
        if name.0 == "print" {
            if used {
                self.errors.push(name.1.error(
                    DiagnosticCode::InvalidOperation,
                    "'print' cannot supply a call result",
                ));
            }
            return None;
        }
        if name.0 == "base" {
            if args.len() != 1 {
                self.errors.push(name.1.error(
                    DiagnosticCode::WrongArity,
                    format!("base expects one argument, got {}", args.len()),
                ));
                return None;
            }
            return values.into_iter().next().flatten().map(|mut value| {
                value.name = None;
                value
            });
        }
        let target = resolve(self.types, name).ok().flatten();
        if target.is_some() && args.len() != 1 {
            self.errors.push(name.1.error(
                DiagnosticCode::WrongArity,
                format!("{} expects one argument, got {}", name.0, args.len()),
            ));
            return None;
        }
        if let (Some(expected), Some(Some(actual))) = (&target, values.first()) {
            if !Self::compatible(expected, actual) {
                self.require(name.1, expected, actual);
                return None;
            }
        }
        target
            .zip(values.into_iter().next().flatten())
            .map(|(target, _)| target)
    }

    fn expr(&mut self, expr: &Expr<'a>) -> Option<Domain<'a>> {
        match &expr.node {
            Node::Lit(value) => Some(Self::plain(value.ty())),
            Node::Read(name) => self.local(name.0).flatten(),
            Node::Draw(at, ty) => {
                let d = self.ty(ty)?;
                match d.ty {
                    Type::Bool => Some(d),
                    Type::Int => {
                        if d.bounds.as_deref().and_then(IntegerSet::minimum).is_some() {
                            Some(d)
                        } else {
                            self.errors.push(at.error(
                                DiagnosticCode::InvalidDomain,
                                "a draw requires a finite nonempty integer domain",
                            ));
                            None
                        }
                    }
                    _ => {
                        self.errors.push(at.gap("non-integer or non-Boolean draw"));
                        None
                    }
                }
            }
            Node::Metadata(name, member) => {
                let d = record(self.errors, resolve(self.types, *name))??;
                if d.ty != Type::Int {
                    self.errors.push(member.1.gap("non-integer metadata"));
                    return None;
                }
                let set = d.bounds.as_deref();
                if member.0 == "size" {
                    if let Some(set) = set {
                        record(self.errors, self.budget.charge_domain(set.cost(), member.1))?;
                    }
                }
                let value = set.and_then(|set| match member.0 {
                    "size" => set.cardinality(),
                    "min" => set.minimum().cloned(),
                    "max" => set.maximum(),
                    _ => unreachable!(),
                });
                if value.is_none() {
                    self.errors.push(member.1.error(
                        DiagnosticCode::InvalidDomain,
                        format!("{} has no {} for this domain", name.0, member.0),
                    ));
                    return None;
                }
                let mut result = Self::plain(Type::Int);
                if member.0 != "size" {
                    result.name = d.name;
                }
                Some(result)
            }
            Node::Membership(at, value, ty) => {
                let actual = self.expr(value);
                let expected = self.ty(ty);
                let mut valid = true;
                if let (Some(actual), Some(expected)) = (&actual, &expected) {
                    if actual.ty != expected.ty {
                        self.errors.push(at.error(
                            DiagnosticCode::WrongType,
                            "membership requires compatible base types",
                        ));
                        valid = false;
                    }
                }
                actual
                    .zip(expected)
                    .filter(|_| valid)
                    .map(|_| Self::plain(Type::Bool))
            }
            Node::Unsupported(at, feature, args) => {
                for arg in args {
                    self.expr(arg);
                }
                self.errors.push(at.gap(feature));
                None
            }
            Node::Call(name, args) => self.call(*name, args, true),
            Node::Apply(op, at, args) => {
                let values = args.iter().map(|arg| self.expr(arg)).collect::<Vec<_>>();
                if values.iter().any(Option::is_none) {
                    return None;
                }
                let values = values.into_iter().flatten().collect::<Vec<_>>();
                let types = values.iter().map(|v| v.ty).collect::<Vec<_>>();
                let Some(result) = op.result(&types) else {
                    self.errors.push(at.error(
                        DiagnosticCode::InvalidOperation,
                        format!("cannot apply {op:?} to {types:?}"),
                    ));
                    return None;
                };
                if matches!(op, Op::Div | Op::Rem)
                    && args
                        .get(1)
                        .and_then(Self::closed_int)
                        .is_some_and(|n| n == BigInt::ZERO)
                {
                    self.errors.push(
                        at.error(DiagnosticCode::ZeroDivisor, "division or remainder by zero"),
                    );
                    return None;
                }
                let name = values.iter().filter_map(|v| v.name).next();
                if values
                    .iter()
                    .filter_map(|v| v.name)
                    .any(|n| Some(n) != name)
                {
                    self.errors.push(at.error(
                        DiagnosticCode::WrongType,
                        "operands have incompatible nominal types",
                    ));
                    return None;
                }
                let mut value = Self::plain(result);
                if !matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge) {
                    value.name = name;
                }
                Some(value)
            }
            Node::Logic {
                terms, operators, ..
            } => {
                let mut valid = true;
                let mut name = None;
                for (i, term) in terms.iter().enumerate() {
                    match self.expr(term) {
                        Some(value) if value.ty == Type::Bool => {
                            if let Some(current) = value.name {
                                if name.is_some_and(|previous| previous != current) {
                                    let at = operators
                                        .get(i.saturating_sub(1))
                                        .copied()
                                        .unwrap_or(term.span);
                                    self.errors.push(at.error(
                                        DiagnosticCode::WrongType,
                                        "logical operands have incompatible nominal types",
                                    ));
                                    valid = false;
                                } else {
                                    name = Some(current);
                                }
                            }
                        }
                        Some(_) => {
                            let at = operators
                                .get(i.saturating_sub(1))
                                .copied()
                                .unwrap_or(term.span);
                            self.errors.push(at.error(
                                DiagnosticCode::InvalidOperation,
                                "logical operands must be Boolean",
                            ));
                            valid = false;
                        }
                        None => valid = false,
                    }
                }
                valid.then(|| {
                    let mut result = Self::plain(Type::Bool);
                    result.name = name;
                    result
                })
            }
        }
    }

    // Bounded evaluation of pure integer operands diagnoses closed zero
    // divisors. It never executes a call, consumes a draw or expands a loop.
    fn closed_int(expr: &Expr<'a>) -> Option<BigInt> {
        match &expr.node {
            Node::Lit(Value::Int(n)) if n.bits() <= 128 => Some(n.clone()),
            Node::Apply(op, _, args) if args.len() <= 2 => {
                let values = args
                    .iter()
                    .map(Self::closed_int)
                    .collect::<Option<Vec<_>>>()?;
                let owned = values.into_iter().map(Value::Int).collect::<Vec<_>>();
                let refs = owned.iter().collect::<Vec<_>>();
                match op.eval(&refs).ok()? {
                    Value::Int(n) if n.bits() <= 128 => Some(n),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn block(&mut self, body: &[Stmt<'a>], binder: Option<(Name<'a>, Option<Domain<'a>>)>) -> bool {
        self.frames.push(HashMap::new());
        if let Some((name, value)) = binder {
            self.frames.last_mut().unwrap().insert(name.0, value);
        }
        let returns = self.statements(body);
        self.frames.pop();
        returns
    }

    fn statements(&mut self, body: &[Stmt<'a>]) -> bool {
        let mut returned = false;
        for stmt in body {
            match stmt {
                Stmt::Return(at, value) => {
                    let actual = value.as_ref().and_then(|value| self.expr(value));
                    match (self.nonvoid, value, self.result.clone()) {
                        (false, Some(_), _) => self.errors.push(at.error(
                            DiagnosticCode::WrongType,
                            "void function cannot return a value",
                        )),
                        (true, None, _) => self.errors.push(at.error(
                            DiagnosticCode::WrongType,
                            "non-void function must return a value",
                        )),
                        (true, Some(_), Some(expected)) => {
                            if let Some(actual) = actual {
                                self.require(*at, &expected, &actual);
                            }
                        }
                        _ => {}
                    }
                    returned = true;
                }
                Stmt::Bind(_, name, annotation, value) => {
                    let actual = self.expr(value);
                    let declared = match annotation {
                        Annotation::Scalar(ty) => self.ty(ty),
                        Annotation::Inferred => actual.clone(),
                        Annotation::Unsupported => None,
                    };
                    let compatible = match (&declared, &actual) {
                        (Some(expected), Some(actual)) => {
                            self.require(name.1, expected, actual);
                            Self::compatible(expected, actual)
                        }
                        _ => false,
                    };
                    self.frames
                        .last_mut()
                        .unwrap()
                        .entry(name.0)
                        .or_insert(if compatible { declared } else { None });
                }
                Stmt::Set(name, op, value) => {
                    let actual = self.expr(value);
                    let expected = self.local(name.0).flatten();
                    if let (Some(expected), Some(actual)) = (expected, actual) {
                        if let Some((op, at)) = op {
                            let result = op.result(&[expected.ty, actual.ty]);
                            if result != Some(expected.ty) {
                                self.errors.push(at.error(
                                    DiagnosticCode::InvalidOperation,
                                    "invalid compound assignment",
                                ));
                            } else if expected.name.is_some()
                                && actual.name.is_some()
                                && expected.name != actual.name
                            {
                                self.errors.push(at.error(
                                    DiagnosticCode::WrongType,
                                    "operands have incompatible nominal types",
                                ));
                            } else {
                                let mut result = Self::plain(expected.ty);
                                result.name = expected.name.or(actual.name);
                                self.require(name.1, &expected, &result);
                            }
                        } else {
                            self.require(name.1, &expected, &actual);
                        }
                    }
                }
                Stmt::Call(name, args) => {
                    self.call(*name, args, false);
                }
                Stmt::If(_, arms) => {
                    let mut all_return = true;
                    let mut remaining = true;
                    for arm in arms {
                        let literal = arm.condition.as_ref().and_then(|c| match &c.node {
                            Node::Lit(Value::Bool(value)) => Some(*value),
                            _ => None,
                        });
                        if let Some(condition) = &arm.condition {
                            if let Some(value) = self.expr(condition) {
                                if value.ty != Type::Bool {
                                    self.errors.push(condition.span.error(
                                        DiagnosticCode::WrongType,
                                        "if condition must be Boolean",
                                    ));
                                }
                            }
                        }
                        let branch_returns = self.block(&arm.body, None);
                        if remaining && literal != Some(false) {
                            all_return &= branch_returns;
                        }
                        if arm.condition.is_none() || literal == Some(true) {
                            remaining = false;
                        }
                    }
                    returned |= all_return && !remaining;
                }
                Stmt::For(at, name, ty, body) => {
                    let d = ty.as_ref().and_then(|ty| self.ty(ty));
                    if let Some(d) = &d {
                        if d.ty == Type::Int {
                            if d.bounds.as_deref().is_none_or(IntegerSet::inverted) {
                                self.errors.push(at.error(
                                    DiagnosticCode::InvalidDomain,
                                    "iteration requires a finite integer domain",
                                ));
                            }
                        } else if d.ty == Type::String && d.text.unrestricted() {
                            self.errors.push(at.error(
                                DiagnosticCode::InvalidDomain,
                                "the unrestricted string domain is infinite",
                            ));
                        } else {
                            self.errors.push(at.gap("non-integer iteration"));
                        }
                    }
                    let definitely_nonempty = d.as_ref().is_some_and(|d| {
                        d.ty == Type::Int
                            && d.bounds
                                .as_deref()
                                .is_some_and(|set| !set.inverted() && set.minimum().is_some())
                    });
                    let body_returns = self.block(body, Some((*name, d)));
                    returned |= definitely_nonempty && body_returns;
                }
            }
        }
        returned
    }
}
