//! Module registration and source-order-independent function name resolution.
//! This pass checks every body, including uncalled functions and dead source.
//! Multi-function lowering follows validation in check::lower_module.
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
    tests: HashSet<&'a str>,
}

struct Signature<'a> {
    parameters: Vec<Option<Domain<'a>>>,
    result: Option<Domain<'a>>,
    nonvoid: bool,
}

pub(super) fn register<'a>(file: &File<'a>, errors: &mut Vec<Diagnostic>) -> Modules<'a> {
    let mut heads = file
        .decls
        .iter()
        .filter(|decl| decl.family_members.is_none())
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
        }
    }
    Modules {
        functions,
        invalid_types,
        tests: file
            .functions
            .iter()
            .filter(|function| function.test)
            .map(|function| function.name.0)
            .collect(),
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
    let closed_functions = Rc::new(predicates::closed_functions(file));
    let mut gap = None;
    let mut names = HashMap::new();
    let mut signatures = Vec::new();
    for fun in &file.functions {
        let parameters = fun
            .parameters
            .iter()
            .map(|param| {
                param.ty.as_ref().and_then(|ty| {
                    domains::domain_with_functions(types, ty, errors, budget, &closed_functions)
                })
            })
            .collect();
        let result = match &fun.result {
            ReturnType::Scalar(ty) => {
                domains::domain_with_functions(types, ty, errors, budget, &closed_functions)
            }
            ReturnType::Void | ReturnType::Unsupported => None,
        };
        if !fun.test
            && modules
                .functions
                .get(fun.name.0)
                .is_some_and(Option::is_some)
        {
            names.insert(fun.name.0, signatures.len());
        }
        signatures.push(Signature {
            parameters,
            result,
            nonvoid: matches!(&fun.result, ReturnType::Scalar(_)),
        });
    }
    // Keep the scalar checker private to this pass. Its temporary registers
    // represent only closed expressions and never escape as executable KIR.
    let mut scalar = Checker::new(
        types.clone(),
        HashMap::new(),
        closed_functions,
        Vec::new(),
        std::mem::take(budget),
    );
    scalar.call_sigs = file
        .functions
        .iter()
        .enumerate()
        .filter_map(|(index, fun)| {
            let signature = &signatures[index];
            let parameters = fun
                .parameters
                .iter()
                .zip(&signature.parameters)
                .map(|(param, domain)| Some((param.name, domain.clone()?)))
                .collect::<Option<Vec<_>>>()?;
            Some((
                fun.name.0,
                CallSig {
                    index,
                    parameters,
                    result: signature.result.clone(),
                },
            ))
        })
        .collect();
    predicates::validate(file, types, errors, &mut scalar.budget);
    for decl in &file.decls {
        let Some((span, predicate)) = &decl.predicate else {
            continue;
        };
        let Some(base) = domains::domain_with_functions(
            types,
            &decl.ty,
            errors,
            &mut scalar.budget,
            &scalar.predicate_functions,
        ) else {
            continue;
        };
        let value = Name("value", *span);
        let mut scope = Resolver {
            types,
            functions: &modules.functions,
            tests: &modules.tests,
            test_context: false,
            errors,
            frames: vec![HashMap::new()],
        };
        scope.bind(value, false);
        scope.expr(predicate);
        let mut returns = Returns {
            types,
            names: &names,
            signatures: &signatures,
            errors: scope.errors,
            scalar: &mut scalar,
            closed: HashMap::new(),
            frames: vec![HashMap::new()],
            result: None,
            nonvoid: false,
            test_context: false,
        };
        returns.bind(value, Some(base), None);
        if let Some(result) = returns.expr(predicate) {
            if result.ty != Type::Bool {
                returns.errors.push(
                    predicate
                        .span
                        .error(DiagnosticCode::WrongType, "predicate must return bool"),
                );
            }
        }
    }
    for (index, fun) in file.functions.iter().enumerate() {
        let Some(body) = &fun.body else { continue };
        gap.get_or_insert_with(|| fun.name.1.gap("user-defined function lowering"));
        let signature = &signatures[index];
        let before = errors.len();
        let mut scope = Resolver {
            types,
            functions: &modules.functions,
            tests: &modules.tests,
            test_context: fun.test,
            errors,
            frames: vec![HashMap::new()],
        };
        for param in &fun.parameters {
            scope.bind(param.name, false);
        }
        scope.statements(&body.body);
        let mut returns = Returns {
            types,
            names: &names,
            signatures: &signatures,
            errors: scope.errors,
            scalar: &mut scalar,
            closed: HashMap::new(),
            frames: vec![HashMap::new()],
            result: signature.result.clone(),
            nonvoid: signature.nonvoid,
            test_context: fun.test,
        };
        for (param, ty) in fun.parameters.iter().zip(&signature.parameters) {
            returns.bind(param.name, ty.clone(), None);
        }
        let exits = returns.statements(&body.body);
        returns.deferred(body, declaration_only);
        // Even a void body or a guaranteed return can contain reachable
        // writes. Mutable reads are flow facts, never closed constants.
        if errors.len() == before && body.gap.is_none() {
            let paths = flow::function_body(
                &mut scalar,
                &body.body,
                &fun.parameters,
                &signature.parameters,
            );
            errors.append(&mut scalar.errors);
            if record(errors, paths) == Some(true) && !exits && signature.result.is_some() {
                errors.push(body.end.error(
                    DiagnosticCode::MissingReturn,
                    format!(
                        "function '{}' may fall through without a return",
                        fun.name.0
                    ),
                ));
            }
        }
    }
    if declaration_only
        || gap.is_some()
        || file
            .entries
            .iter()
            .any(|entry| !entry.recovery && module_syntax(&entry.body))
    {
        for entry in &file.entries {
            let before = errors.len();
            let mut scope = Resolver {
                types,
                functions: &modules.functions,
                tests: &modules.tests,
                test_context: false,
                errors,
                frames: vec![HashMap::new()],
            };
            for param in &entry.parameters {
                scope.bind(*param, false);
            }
            scope.statements(&entry.body);
            let mut returns = Returns {
                types,
                names: &names,
                signatures: &signatures,
                errors: scope.errors,
                scalar: &mut scalar,
                closed: HashMap::new(),
                frames: vec![HashMap::new()],
                result: None,
                nonvoid: false,
                test_context: false,
            };
            for param in &entry.parameters {
                returns.bind(*param, None, None);
            }
            returns.statements(&entry.body);
            returns.deferred(entry, declaration_only);
            // The main body also needs boundary evidence before lowering.
            if errors.len() == before && entry.gap.is_none() {
                let paths = flow::function_body(&mut scalar, &entry.body, &[], &[]);
                errors.append(&mut scalar.errors);
                record(errors, paths);
            }
        }
    }
    *budget = scalar.budget;
    gap
}

struct Resolver<'a, 'b> {
    types: &'b Types<'a>,
    functions: &'b HashMap<&'a str, Option<Span>>,
    tests: &'b HashSet<&'a str>,
    test_context: bool,
    errors: &'b mut Vec<Diagnostic>,
    frames: Vec<HashMap<&'a str, (Span, bool)>>,
}

impl<'a> Resolver<'a, '_> {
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
        if !self
            .errors
            .iter()
            .any(|error| error.span == span && error.code == code.name())
        {
            self.errors.push(span.error(code, message));
        }
    }

    fn call(&mut self, name: Name<'a>, args: &[Expr<'a>]) {
        for arg in args {
            self.expr(arg);
        }
        if matches!(name.0, "assert" | "assert_eq") {
            if !self.test_context {
                self.errors.push(name.1.error(
                    DiagnosticCode::InvalidOperation,
                    format!("'{}' is available only inside test fn", name.0),
                ));
            }
            return;
        }
        if self.tests.contains(name.0) {
            self.errors.push(name.1.error(
                DiagnosticCode::InvalidOperation,
                "test functions cannot be called directly",
            ));
            return;
        }
        if self.local(name.0).is_some() {
            self.errors.push(name.1.error(
                DiagnosticCode::InvalidOperation,
                format!("'{}' is not callable", name.0),
            ));
        } else if !matches!(
            name.0,
            "" | "print"
                | "base"
                | "typeof"
                | "int"
                | "rational"
                | "float"
                | "bool"
                | "char"
                | "string"
        ) && !self.functions.contains_key(name.0)
            && !self.types.contains_key(name.0)
            && FixedInt::parse(name.0).is_none()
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
            Node::Draw(..) | Node::Metadata(..) => {}
            Node::Membership(_, value, _) => self.expr(value),
            Node::Record(entries) => {
                for (_, value) in entries {
                    self.expr(value);
                }
            }
            Node::Select(value, _, _) => {
                if !matches!(&value.node, Node::Read(name) if self.local(name.0).is_none() && self.types.contains_key(name.0))
                {
                    self.expr(value);
                }
            }
            Node::Array(args) | Node::Apply(_, _, args) | Node::Unsupported(_, _, args) => {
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
                Stmt::For(_, name, _, body) => {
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
                Stmt::Bind(mutable, name, _, value) => {
                    self.expr(value);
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
                Stmt::Update(name, selectors, _, value) => {
                    for selector in selectors {
                        if let Selector::Index(index, _) = selector {
                            self.expr(index);
                        }
                    }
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

#[derive(Clone)]
struct Binding<'a> {
    domain: Domain<'a>,
    constant: Option<Reg>,
}

// Check every body without executing calls. Only immutable, closed
// initializers carry a value, after the destination has finalized it.
struct Returns<'a, 'b> {
    types: &'b Types<'a>,
    names: &'b HashMap<&'a str, usize>,
    signatures: &'b [Signature<'a>],
    errors: &'b mut Vec<Diagnostic>,
    scalar: &'b mut Checker<'a>,
    closed: HashMap<Span, Reg>,
    frames: Vec<HashMap<&'a str, Option<Binding<'a>>>>,
    result: Option<Domain<'a>>,
    nonvoid: bool,
    test_context: bool,
}

impl<'a> Returns<'a, '_> {
    fn deferred(&mut self, entry: &Entry<'a>, declaration_only: bool) {
        if entry.recover_gaps {
            for &name in &entry.type_uses {
                record(self.errors, resolve(self.types, name));
            }
        }
        if !declaration_only {
            return;
        }
        if let Some(gap) = &entry.gap {
            self.errors.push(gap.span.error(
                DiagnosticCode::from_name(gap.code).unwrap_or(DiagnosticCode::InternalError),
                gap.message.clone(),
            ));
        }
    }

    fn bind(&mut self, name: Name<'a>, domain: Option<Domain<'a>>, constant: Option<Reg>) {
        self.frames
            .last_mut()
            .unwrap()
            .entry(name.0)
            .and_modify(|slot| *slot = None)
            .or_insert_with(|| domain.map(|domain| Binding { domain, constant }));
    }

    fn population(&mut self, ty: &TypeExpr<'a>) -> Option<Domain<'a>> {
        let result = self.scalar.draw_domain(ty);
        self.errors.append(&mut self.scalar.errors);
        result
    }

    fn plain(ty: Type) -> Domain<'a> {
        Domain::plain(ty, None)
    }

    fn ty(&mut self, ty: &TypeExpr<'a>) -> Option<Domain<'a>> {
        domains::domain_with_functions(
            self.types,
            ty,
            self.errors,
            &mut self.scalar.budget,
            &self.scalar.predicate_functions,
        )
    }

    fn local(&self, name: &str) -> Option<Option<Binding<'a>>> {
        self.frames
            .iter()
            .rev()
            .find_map(|frame| frame.get(name).cloned())
    }

    fn update_domain(
        &mut self,
        name: Name<'a>,
        selectors: &[Selector<'a>],
    ) -> Option<(Domain<'a>, Vec<(Span, Domain<'a>)>)> {
        let mut domain = self.local(name.0).flatten()?.domain;
        let mut parents = Vec::with_capacity(selectors.len());
        for selector in selectors {
            let parent = domain.clone();
            domain = match selector {
                Selector::Field(member, at) => {
                    let Some(fields) = domain.fields.as_ref() else {
                        self.errors.push(at.error(
                            DiagnosticCode::InvalidOperation,
                            "member update requires a record value",
                        ));
                        return None;
                    };
                    let Some((index, (_, field))) = fields
                        .iter()
                        .enumerate()
                        .find(|(_, (field, _))| *field == member.0)
                    else {
                        self.errors.push(member.1.error(
                            DiagnosticCode::UnknownName,
                            format!("unknown field '{}'", member.0),
                        ));
                        return None;
                    };
                    self.scalar.selections.insert(member.1, index);
                    field.clone()
                }
                Selector::Index(index, at) => {
                    let actual = self.expr(index);
                    if actual
                        .as_ref()
                        .is_some_and(|d| d.ty != Type::Int || d.name.is_some())
                    {
                        self.errors.push(index.span.error(
                            DiagnosticCode::WrongType,
                            "an array index must be an unnamed integer",
                        ));
                    }
                    let Some(element) = domain.element.as_ref() else {
                        self.errors.push(at.error(
                            DiagnosticCode::InvalidOperation,
                            "indexed update requires an array value",
                        ));
                        return None;
                    };
                    self.scalar.index_elements.insert(*at, Rc::clone(element));
                    element.as_ref().clone()
                }
            };
            let at = match selector {
                Selector::Field(_, at) | Selector::Index(_, at) => *at,
            };
            parents.push((at, parent));
        }
        Some((domain, parents))
    }

    fn compatible(expected: &Domain<'a>, actual: &Domain<'a>) -> bool {
        let same_outer = expected.ty == actual.ty
            || matches!((expected.ty, actual.ty), (Type::Record(_), Type::Record(_)))
                && actual.name.is_none();
        same_outer
            && match (&expected.element, &actual.element) {
                (Some(a), Some(b)) => a.same_component(b),
                (None, None) => true,
                _ => false,
            }
            && actual.name.is_none_or(|n| {
                expected.name == Some(n)
                    || expected
                        .family_members
                        .as_ref()
                        .is_some_and(|members| members.iter().any(|(member, _)| member.0 == n))
            })
            && if matches!(expected.ty, Type::Record(_)) && matches!(actual.ty, Type::Record(_)) {
                Self::same_record_components(expected, actual)
            } else {
                true
            }
    }

    fn same_record_components(expected: &Domain<'a>, actual: &Domain<'a>) -> bool {
        let (Some(want), Some(have)) = (expected.fields.as_ref(), actual.fields.as_ref()) else {
            return false;
        };
        want.len() == have.len()
            && want.iter().all(|(name, target)| {
                have.iter()
                    .find(|(key, _)| key == name)
                    .is_some_and(|(_, source)| target.same_component(source))
            })
    }

    fn membership_compatible(expected: &Domain<'a>, actual: &Domain<'a>) -> bool {
        match (expected.ty, actual.ty) {
            (Type::Enum(_), Type::Enum(_)) => expected.enum_origin == actual.enum_origin,
            (Type::Record(_), Type::Record(_)) => {
                let (Some(want), Some(have)) = (expected.fields.as_ref(), actual.fields.as_ref())
                else {
                    return false;
                };
                want.len() == have.len()
                    && want.iter().all(|(name, d)| {
                        have.iter()
                            .find(|(other, _)| other == name)
                            .is_some_and(|(_, source)| Self::membership_compatible(d, source))
                    })
            }
            (want, have) => want == have,
        }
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

    fn call(
        &mut self,
        name: Name<'a>,
        args: &[Expr<'a>],
        site: Option<Span>,
    ) -> Option<Domain<'a>> {
        if matches!(name.0, "assert" | "assert_eq") {
            let values = args.iter().map(|arg| self.expr(arg)).collect::<Vec<_>>();
            if !self.test_context {
                return None;
            }
            let expected = if name.0 == "assert" { 1 } else { 2 };
            if !matches!(args.len(), length if length == expected || length == expected + 1) {
                self.errors.push(name.1.error(
                    DiagnosticCode::WrongArity,
                    format!(
                        "{} expects {} arguments plus an optional message, got {}",
                        name.0,
                        expected,
                        args.len()
                    ),
                ));
                return None;
            }
            if args.len() == expected + 1
                && !matches!(args[expected].node, Node::Lit(Value::String(_)))
            {
                self.errors.push(args[expected].span.error(
                    DiagnosticCode::WrongType,
                    "assertion message must be a string literal",
                ));
            }
            if name.0 == "assert" {
                if values[0]
                    .as_ref()
                    .is_some_and(|value| value.ty != Type::Bool)
                {
                    self.errors.push(args[0].span.error(
                        DiagnosticCode::WrongType,
                        "assert condition must be Boolean",
                    ));
                }
            } else if let (Some(left), Some(right)) = (&values[0], &values[1]) {
                if !Self::compatible(left, right) || !Self::compatible(right, left) {
                    self.errors.push(args[1].span.error(
                        DiagnosticCode::WrongType,
                        "assert_eq operands must have the same type",
                    ));
                }
            }
            if site.is_some() {
                self.errors.push(name.1.error(
                    DiagnosticCode::InvalidOperation,
                    format!("{} cannot supply a call result", name.0),
                ));
            }
            return None;
        }
        let parameters = self
            .names
            .get(name.0)
            .map(|&index| self.signatures[index].parameters.clone());
        let constructor = self.types.get(name.0).cloned().flatten();
        let values = args
            .iter()
            .enumerate()
            .map(|(i, arg)| {
                let expected = parameters
                    .as_ref()
                    .and_then(|p| p.get(i))
                    .and_then(Option::as_ref)
                    .or(constructor.as_ref());
                self.expr_context(arg, expected)
            })
            .collect::<Vec<_>>();
        if self.local(name.0).is_some() {
            return None;
        }
        if let Some(&index) = self.names.get(name.0) {
            let signature = &self.signatures[index];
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
            for (i, (expected, actual)) in signature.parameters.iter().zip(&values).enumerate() {
                if let (Some(expected), Some(actual)) = (expected, actual) {
                    if !Self::compatible(expected, actual) {
                        self.require(args[i].span, expected, actual);
                        valid = false;
                    } else {
                        let expected = expected.clone();
                        if self
                            .write(
                                Name(name.0, args[i].span),
                                &expected,
                                args[i].span,
                                Some(actual),
                            )
                            .is_none()
                        {
                            valid = false;
                        }
                    }
                }
            }
            if site.is_some() && !signature.nonvoid {
                self.errors.push(name.1.error(
                    DiagnosticCode::InvalidOperation,
                    format!("void function '{}' cannot supply a value", name.0),
                ));
            }
            return valid.then(|| signature.result.clone()).flatten();
        }
        if matches!(name.0, "" | "print") {
            for (arg, value) in args.iter().zip(&values) {
                if matches!(arg.node, Node::Apply(..)) {
                    if let Some(n) = value.as_ref().and_then(|d| d.name) {
                        if let Some(Some(d)) = self.types.get(n) {
                            self.write(Name(n, arg.span), d, arg.span, value.as_ref());
                        }
                    }
                }
            }
            if site.is_some() {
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
            if let (Some(at), Some(&id)) = (site, self.closed.get(&args[0].span)) {
                self.remember(at, id);
            }
            return values.into_iter().next().flatten().map(|mut value| {
                value.name = None;
                value
            });
        }
        if name.0 == "typeof" {
            if args.len() != 1 {
                self.errors.push(name.1.error(
                    DiagnosticCode::WrongArity,
                    format!("typeof expects one argument, got {}", args.len()),
                ));
                return None;
            }
            let actual = values.into_iter().next().flatten()?;
            if actual.family_members.is_none() {
                self.errors.push(
                    args[0]
                        .span
                        .error(DiagnosticCode::WrongType, "typeof requires a family value"),
                );
                return None;
            }
            return Some(Domain::plain(Type::String, None));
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
            if name.0 == "rational" && actual.ty == Type::Int && actual.name.is_none() {
                if let (Some(at), Some(&input)) = (site, self.closed.get(&args[0].span)) {
                    let converted = self.scalar.apply(at, Op::ToRational, vec![input]);
                    let id = record(self.errors, converted)?;
                    self.remember(at, id);
                }
                return target;
            }
            if !Self::compatible(expected, actual) {
                self.require(args[0].span, expected, actual);
                return None;
            }
        }
        let target = target?;
        values.first()?.as_ref()?;
        let input = args[0].span;
        let value = self.write(Name(name.0, input), &target, input, values[0].as_ref())?;
        if let (Some(site), Some(id)) = (site, value) {
            self.remember(site, id);
        }
        Some(target)
    }

    fn remember(&mut self, span: Span, id: Reg) {
        self.closed.insert(span, id);
        self.scalar.constants.insert(span);
    }

    // None means a failed write. A successful open expression has no
    // constant register but still contributes its destination to flow.
    fn write(
        &mut self,
        name: Name<'a>,
        domain: &Domain<'a>,
        span: Span,
        actual: Option<&Domain<'a>>,
    ) -> Option<Option<Reg>> {
        // A named member or family value can cross this boundary through the
        // transition router. An unnamed value has no starting member, so its
        // full domain still needs a flow proof before entering the family.
        let unnamed_family_input =
            domain.family_members.is_some() && actual.is_some_and(|actual| actual.name.is_none());
        // A finite untagged domain may already be contained in the exact
        // admitted family values, even when predicates prevent the ordinary
        // interval proof from seeing that containment.
        let finite_family_input = unnamed_family_input
            && (domain.stages.has_predicates()
                || domain.stages.has_sets()
                || domain.integer.is_some())
            && actual.is_some_and(|actual| {
                let mut budget = self.scalar.budget.clone();
                let admitted = domains::finite::values(
                    domain,
                    &self.scalar.predicate_functions,
                    name.1,
                    &mut budget,
                    true,
                );
                let candidates = domains::finite::values(
                    actual,
                    &self.scalar.predicate_functions,
                    name.1,
                    &mut budget,
                    true,
                );
                let (Ok(Some(admitted)), Ok(Some(candidates))) = (admitted, candidates) else {
                    return false;
                };
                let admitted = admitted
                    .into_iter()
                    .filter_map(|value| match value {
                        Value::Int(value) => Some(value),
                        _ => None,
                    })
                    .collect::<HashSet<_>>();
                let proven = candidates.into_iter().all(|value| match value {
                    Value::Int(value) => admitted.contains(&value),
                    _ => false,
                });
                if proven {
                    self.scalar.budget = budget;
                }
                proven
            });
        if finite_family_input {
            return Some(None);
        }
        if domain.family_members.is_none() || unnamed_family_input {
            self.scalar
                .destinations
                .insert(name.1, (name, domain.clone()));
        }
        let Some(&id) = self.closed.get(&span) else {
            // A family completion is checked by the transition router when
            // the function body is lowered. Its candidate need not lie in
            // the union before the boundary action is applied.
            if domain.family_members.is_some() && !unnamed_family_input {
                return Some(None);
            }
            if let Some(actual) = actual {
                let guaranteed = record(
                    self.errors,
                    domain.guaranteed_by(actual, name.1, &mut self.scalar.budget),
                )?;
                if !guaranteed {
                    self.scalar.proof_sites.insert(name.1);
                }
            }
            return Some(None);
        };
        let value = Candidate {
            id,
            width: None,
            name: None, // nominal compatibility was checked by require
            pending: false,
            knowledge: Knowledge::Constant,
        };
        let result = self.scalar.write(name, domain, value);
        record(self.errors, result).map(|v| (v.knowledge == Knowledge::Constant).then_some(v.id))
    }

    fn expr(&mut self, expr: &Expr<'a>) -> Option<Domain<'a>> {
        self.expr_context(expr, None)
    }

    fn expr_context(
        &mut self,
        expr: &Expr<'a>,
        context: Option<&Domain<'a>>,
    ) -> Option<Domain<'a>> {
        if self.scalar.budget.exhausted.is_some() {
            return None;
        }
        match &expr.node {
            Node::Lit(value @ Value::Array(..)) if context.is_some_and(|d| d.element.is_some()) => {
                let domain = context?.clone();
                let result = self.scalar.restore_aggregate(expr.span, value, &domain);
                let id = record(self.errors, result)?;
                self.remember(expr.span, id);
                Some(domain)
            }
            Node::Lit(value) => {
                let id = record(self.errors, self.scalar.constant(expr.span, value.clone()))?;
                self.remember(expr.span, id);
                Some(Self::plain(value.ty()))
            }
            Node::Read(name) => {
                let local = self.local(name.0)??;
                if let Some(id) = local.constant {
                    self.remember(expr.span, id);
                }
                Some(local.domain)
            }
            Node::Draw(at, ty, count) => {
                let domain = self.population(ty)?;
                let eligible = self.scalar.draw_plan(*at, &domain).is_some();
                self.errors.append(&mut self.scalar.errors);
                if !eligible {
                    return None;
                }
                if let Some(count) = count {
                    let count = match usize::try_from(count) {
                        Ok(count) => count,
                        Err(_) => {
                            self.errors.push(at.limit());
                            return None;
                        }
                    };
                    let charged = self.scalar.budget.charge_domain(count, *at);
                    record(self.errors, charged)?;
                    Some(Domain::array(domain))
                } else {
                    Some(domain)
                }
            }
            Node::Metadata(name, member) => {
                let d = record(self.errors, resolve(self.types, *name))??;
                if matches!(d.ty, Type::Enum(_) | Type::Rational)
                    || d.stages.has_predicates()
                    || d.stages.has_sets()
                {
                    let value = self.scalar.metadata(*name, *member, expr.span);
                    self.errors.append(&mut self.scalar.errors);
                    let value = value?;
                    self.remember(expr.span, value.id);
                    let mut domain = Self::plain(self.scalar.fact(value.id).ty());
                    domain.name = value.name;
                    return Some(domain);
                }
                if d.ty != Type::Int {
                    self.errors.push(member.1.gap("non-integer metadata"));
                    return None;
                }
                let set = d.integer.is_none().then_some(d.bounds.as_deref()).flatten();
                if member.0 == "size" {
                    if let Some(set) = set {
                        record(
                            self.errors,
                            self.scalar.budget.charge_domain(set.cost(), member.1),
                        )?;
                    }
                }
                let value = set.and_then(|set| domains::integer_metadata(set, member.0));
                if value.is_none() {
                    self.errors.push(member.1.error(
                        DiagnosticCode::InvalidDomain,
                        format!("{} has no {} for this domain", name.0, member.0),
                    ));
                    return None;
                }
                let value = Value::Int(value?);
                self.scalar.metadata_values.insert(expr.span, value.clone());
                let constant = self.scalar.constant(expr.span, value);
                let id = record(self.errors, constant)?;
                self.remember(expr.span, id);
                if member.0 == "size" {
                    Some(Self::plain(Type::Int))
                } else {
                    Some(d)
                }
            }
            Node::Membership(at, value, ty) => {
                let actual = self.expr(value);
                let expected = self.ty(ty);
                let mut valid = true;
                if let (Some(actual), Some(expected)) = (&actual, &expected) {
                    if matches!(actual.ty, Type::Record(_)) {
                        self.scalar
                            .record_membership_sources
                            .insert(*at, actual.clone());
                    }
                    if !Self::membership_compatible(expected, actual) {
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
            Node::Array(elements) => {
                let expected = context.and_then(|d| d.element.as_deref());
                let mut inferred = None;
                let mut regs = Vec::with_capacity(elements.len());
                let mut valid = true;
                for entry in elements {
                    let Some(actual) = self.expr_context(entry, expected) else {
                        valid = false;
                        continue;
                    };
                    if expected.is_none() {
                        let component = match actual.name {
                            Some(n) => self.types.get(n)?.clone()?,
                            None if actual.fields.is_some() || actual.element.is_some() => {
                                actual.clone()
                            }
                            None => Domain::plain(actual.ty, actual.width),
                        };
                        if !Domain::infer_element(&mut inferred, component) {
                            self.errors.push(entry.span.error(
                                DiagnosticCode::WrongType,
                                "array elements have different types",
                            ));
                            valid = false;
                            continue;
                        }
                    }
                    let target = expected.or(inferred.as_ref())?;
                    self.require(entry.span, target, &actual);
                    if !Self::compatible(target, &actual) {
                        valid = false;
                        continue;
                    }
                    match self.write(
                        Name("array element", entry.span),
                        target,
                        entry.span,
                        Some(&actual),
                    ) {
                        Some(Some(id)) => regs.push(id),
                        Some(None) => {}
                        None => valid = false,
                    }
                }
                if !valid {
                    return None;
                }
                let Some(element) = expected.cloned().or(inferred) else {
                    self.errors.push(expr.span.error(
                        DiagnosticCode::WrongType,
                        "an empty array needs an element type",
                    ));
                    return None;
                };
                // The context supplies component destinations, while the
                // completed literal remains an unnamed array until its outer
                // write validates length, ordering, and uniqueness.
                let mut domain = Domain::array(element);
                domain.annotation = Some(expr.span);
                if regs.len() == elements.len() {
                    let Type::Array(ty) = domain.ty else {
                        unreachable!()
                    };
                    let fact = Value::Array(
                        ty,
                        regs.iter()
                            .map(|&id| self.scalar.fact(id).clone())
                            .collect(),
                    );
                    let result =
                        self.scalar
                            .push(expr.span, Inst::Array { ty, elements: regs }, Some(fact));
                    let id = record(self.errors, result)?;
                    self.scalar.aggregate_domains.insert(id, domain.clone());
                    self.remember(expr.span, id);
                }
                Some(domain)
            }
            Node::Record(entries) => {
                let mut fields = entries
                    .iter()
                    .map(|(name, value)| {
                        let expected = context
                            .and_then(|d| d.fields.as_ref())
                            .and_then(|fields| fields.iter().find(|(key, _)| *key == name.0))
                            .map(|(_, domain)| domain);
                        let actual = self.expr_context(value, expected);
                        if let (Some(expected), Some(actual)) = (expected, &actual) {
                            self.require(value.span, expected, actual);
                            if Self::compatible(expected, actual) {
                                self.write(
                                    Name(name.0, value.span),
                                    expected,
                                    value.span,
                                    Some(actual),
                                );
                            }
                        }
                        actual.map(|d| (name.0, d))
                    })
                    .collect::<Option<Vec<_>>>()?;
                let mut result =
                    Self::plain(self.scalar.budget.record_layout(expr.span, &mut fields));
                result.fields = Some(Rc::new(fields));
                if let Some(expected) = context.filter(|d| matches!(d.ty, Type::Record(_))) {
                    result.ty = expected.ty;
                    result.name = expected.name;
                    result.fields = expected.fields.clone();
                }
                if let Some(want) = result.fields.as_ref() {
                    self.scalar.record_orders.insert(
                        expr.span,
                        want.iter()
                            .map(|(name, _)| {
                                entries
                                    .iter()
                                    .position(|(entry, _)| entry.0 == *name)
                                    .unwrap_or(usize::MAX)
                            })
                            .collect(),
                    );
                }
                if entries
                    .iter()
                    .all(|(_, value)| self.closed.contains_key(&value.span))
                {
                    if let Some(candidate) = self.scalar.record_literal(expr, context) {
                        self.remember(expr.span, candidate.id);
                    }
                }
                Some(result)
            }
            Node::Select(value, member, at) => {
                if let Node::Read(type_name) = value.node {
                    if self.local(type_name.0).is_none() {
                        if let Some(Some(domain)) = self.types.get(type_name.0) {
                            if let Some(variants) = &domain.variants {
                                if variants.contains(&member.0) {
                                    let Type::Enum(owner) = domain.ty else {
                                        unreachable!()
                                    };
                                    let value = Value::Enum(owner, member.0.into());
                                    let id = self.scalar.constant(expr.span, value);
                                    let id = record(self.errors, id)?;
                                    let candidate = Candidate {
                                        id,
                                        width: None,
                                        name: domain.name,
                                        pending: false,
                                        knowledge: Knowledge::Constant,
                                    };
                                    let checked = self.scalar.write(
                                        Name(type_name.0, expr.span),
                                        domain,
                                        candidate,
                                    );
                                    let checked = record(self.errors, checked)?;
                                    if checked.knowledge == Knowledge::Constant {
                                        self.remember(expr.span, checked.id);
                                    }
                                    return Some(domain.clone());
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
                let parent = self.expr(value)?;
                let Some(fields) = parent.fields else {
                    self.errors.push(at.error(
                        DiagnosticCode::WrongType,
                        "member selection requires a record",
                    ));
                    return None;
                };
                let Some((index, (_, field))) = fields
                    .iter()
                    .enumerate()
                    .find(|(_, (name, _))| *name == member.0)
                else {
                    self.errors.push(member.1.error(
                        DiagnosticCode::UnknownName,
                        format!("unknown field '{}'", member.0),
                    ));
                    return None;
                };
                self.scalar.selections.insert(expr.span, index);
                Some(field.clone())
            }
            Node::Call(name, args) => self.call(*name, args, Some(expr.span)),
            Node::Apply(Op::Index, at, args) => {
                let receiver = self.expr(&args[0]);
                let index = self.expr(&args[1]);
                let (receiver, index) = receiver.zip(index)?;
                if receiver.ty == Type::String {
                    self.errors.push(at.gap("string indexing"));
                    return None;
                }
                let Some(element) = receiver.element else {
                    self.errors.push(at.error(
                        DiagnosticCode::InvalidOperation,
                        "indexing requires an array",
                    ));
                    return None;
                };
                if index.ty != Type::Int || index.name.is_some() {
                    self.errors.push(args[1].span.error(
                        DiagnosticCode::WrongType,
                        "an array index must be an unnamed integer",
                    ));
                    return None;
                }
                self.scalar
                    .index_elements
                    .insert(expr.span, element.clone());
                if let Some(&i) = self.closed.get(&args[1].span) {
                    let Value::Int(n) = self.scalar.fact(i) else {
                        unreachable!()
                    };
                    let length = match &args[0].node {
                        Node::Array(items) => Some(items.len()),
                        _ => self.closed.get(&args[0].span).and_then(|&id| {
                            match self.scalar.fact(id) {
                                Value::Array(_, items) => Some(items.len()),
                                _ => None,
                            }
                        }),
                    };
                    if n < &BigInt::ZERO || length.is_some_and(|len| n >= &BigInt::from(len)) {
                        self.errors.push(at.error(
                            DiagnosticCode::ConstraintViolation,
                            "array index is out of bounds",
                        ));
                        return None;
                    }
                    if let Some(&id) = self.closed.get(&args[0].span) {
                        let result = self.scalar.apply(*at, Op::Index, vec![id, i]);
                        let selected = record(self.errors, result)?;
                        self.scalar
                            .aggregate_domains
                            .insert(selected, element.as_ref().clone());
                        self.remember(expr.span, selected);
                    }
                }
                Some(element.as_ref().clone())
            }
            Node::Apply(op, at, args) => {
                let values = args.iter().map(|arg| self.expr(arg)).collect::<Vec<_>>();
                if values.iter().any(Option::is_none) {
                    return None;
                }
                let values = values.into_iter().flatten().collect::<Vec<_>>();
                if matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge)
                    && values[0].element.is_some()
                    && !values[0].comparison_compatible(&values[1], !matches!(op, Op::Eq | Op::Ne))
                {
                    self.errors.push(at.error(
                        DiagnosticCode::InvalidOperation,
                        "incompatible array comparison",
                    ));
                    return None;
                }
                if matches!(op, Op::Eq | Op::Ne)
                    || (values[0].element.is_some()
                        && matches!(op, Op::Lt | Op::Le | Op::Gt | Op::Ge))
                {
                    for domain in &values {
                        record(
                            self.errors,
                            self.scalar.check_comparison_components(*at, domain),
                        )?;
                    }
                }
                let types = values.iter().map(|v| v.ty).collect::<Vec<_>>();
                let Some(result) = op.result(&types) else {
                    self.errors.push(at.error(
                        DiagnosticCode::InvalidOperation,
                        format!("cannot apply {op:?} to {types:?}"),
                    ));
                    return None;
                };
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
                if let Some(regs) = args
                    .iter()
                    .map(|arg| self.closed.get(&arg.span).copied())
                    .collect::<Option<Vec<_>>>()
                {
                    let id = record(self.errors, self.scalar.apply(*at, *op, regs))?;
                    self.remember(expr.span, id);
                } else if matches!(op, Op::Div | Op::Rem)
                    && self
                        .closed
                        .get(&args[1].span)
                        .is_some_and(|&id| self.scalar.fact(id).is_zero())
                {
                    self.errors.push(
                        at.error(DiagnosticCode::ZeroDivisor, "division or remainder by zero"),
                    );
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

    fn block(&mut self, body: &[Stmt<'a>], binder: Option<(Name<'a>, Option<Domain<'a>>)>) -> bool {
        self.frames.push(HashMap::new());
        if let Some((name, value)) = binder {
            self.bind(name, value, None);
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
                    let expected = self.result.clone();
                    let actual = value
                        .as_ref()
                        .and_then(|value| self.expr_context(value, expected.as_ref()));
                    match (self.nonvoid, value, self.result.clone(), actual) {
                        (false, Some(value), _, Some(_)) => self.errors.push(value.span.error(
                            DiagnosticCode::WrongType,
                            "void function cannot return a value",
                        )),
                        (true, None, _, _) => self.errors.push(at.error(
                            DiagnosticCode::WrongType,
                            "non-void function must return a value",
                        )),
                        (true, Some(value), Some(expected), Some(actual)) => {
                            self.require(value.span, &expected, &actual);
                            if Self::compatible(&expected, &actual) {
                                self.write(
                                    Name("return", value.span),
                                    &expected,
                                    value.span,
                                    Some(&actual),
                                );
                            }
                        }
                        _ => {}
                    }
                    returned = true;
                }
                Stmt::Bind(mutable, name, annotation, value) => {
                    let annotation_domain = match annotation {
                        Annotation::Scalar(ty) => self.ty(ty),
                        _ => None,
                    };
                    let actual = self.expr_context(value, annotation_domain.as_ref());
                    let declared = match annotation {
                        Annotation::Scalar(_) => annotation_domain,
                        Annotation::Unsupported => None,
                    };
                    let written = declared
                        .as_ref()
                        .zip(actual)
                        .and_then(|(expected, actual)| {
                            self.require(name.1, expected, &actual);
                            if Self::compatible(expected, &actual) {
                                self.write(*name, expected, value.span, Some(&actual))
                            } else {
                                None
                            }
                        });
                    let constant = written.flatten().filter(|_| !*mutable);
                    self.bind(*name, declared.filter(|_| written.is_some()), constant);
                }
                Stmt::Set(name, op, value) => {
                    let expected = self.local(name.0).flatten().map(|b| b.domain);
                    let actual = self.expr_context(value, expected.as_ref());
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
                                if expected.family_members.is_none() {
                                    if matches!(
                                        record(
                                            self.errors,
                                            expected.guaranteed_by(
                                                &result,
                                                name.1,
                                                &mut self.scalar.budget,
                                            ),
                                        ),
                                        Some(false)
                                    ) {
                                        self.scalar.proof_sites.insert(name.1);
                                    }
                                    self.scalar.destinations.insert(name.1, (*name, expected));
                                }
                            }
                        } else {
                            self.require(name.1, &expected, &actual);
                            if Self::compatible(&expected, &actual)
                                && expected.family_members.is_none()
                            {
                                self.write(*name, &expected, value.span, Some(&actual));
                            }
                        }
                    }
                }
                Stmt::Update(name, selectors, op, value) => {
                    let target = self.update_domain(*name, selectors);
                    let actual = self.expr_context(value, target.as_ref().map(|(d, _)| d));
                    if let (Some((expected, parents)), Some(actual)) = (target, actual) {
                        let candidate = if let Some((operator, at)) = op {
                            if operator.result(&[expected.ty, actual.ty]) != Some(expected.ty) {
                                self.errors.push(at.error(
                                    DiagnosticCode::InvalidOperation,
                                    "invalid compound assignment",
                                ));
                                None
                            } else {
                                let mut result = Self::plain(expected.ty);
                                result.name = expected.name.or(actual.name);
                                Some(result)
                            }
                        } else {
                            Some(actual)
                        };
                        if let Some(candidate) = candidate {
                            self.require(value.span, &expected, &candidate);
                            if Self::compatible(&expected, &candidate) {
                                if expected.family_members.is_none() {
                                    self.write(
                                        Name(name.0, value.span),
                                        &expected,
                                        value.span,
                                        Some(&candidate),
                                    );
                                }
                                for (at, parent) in parents.into_iter().rev() {
                                    self.scalar
                                        .destinations
                                        .insert(at, (Name(name.0, name.1), parent.clone()));
                                    if parent.stages.has_predicates()
                                        || parent.stages.has_array_rules()
                                    {
                                        self.scalar.proof_sites.insert(at);
                                    }
                                }
                            }
                        }
                    }
                }
                Stmt::Call(name, args) => {
                    self.call(*name, args, None);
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
                    let d = ty.as_ref().and_then(|ty| self.population(ty));
                    let before = self.errors.len();
                    let mut eligibility_limit = None;
                    let plain_nonempty = d.as_ref().is_some_and(|d| {
                        d.ty == Type::Int
                            && d.integer.is_none()
                            && !d.stages.has_predicates()
                            && d.bounds
                                .as_deref()
                                .is_some_and(|set| !set.inverted() && set.minimum().is_some())
                    });
                    let definitely_nonempty = if plain_nonempty {
                        true
                    } else if let Some(domain) = &d {
                        let mut trial_budget = self.scalar.budget.clone();
                        match domains::finite::values(
                            domain,
                            &self.scalar.predicate_functions,
                            *at,
                            &mut trial_budget,
                            true,
                        ) {
                            Ok(Some(values)) => {
                                self.scalar.budget = trial_budget;
                                !values.is_empty()
                            }
                            Ok(None) => {
                                self.errors.push(at.error(
                                    if domains::finite::missing_finite_evidence(domain) {
                                        DiagnosticCode::MissingEvidence
                                    } else {
                                        DiagnosticCode::InvalidDomain
                                    },
                                    "iteration requires a proven finite domain",
                                ));
                                false
                            }
                            Err(error) if error.code == "ResourceLimit" => {
                                eligibility_limit = Some(error);
                                false
                            }
                            Err(error) => {
                                self.errors.push(error);
                                false
                            }
                        }
                    } else {
                        false
                    };
                    let body_returns = self.block(body, Some((*name, d)));
                    if let Some(limit) = eligibility_limit {
                        if self.errors.len() == before {
                            self.scalar.budget.exhausted.get_or_insert(*at);
                            self.errors.push(limit);
                        }
                    }
                    returned |= definitely_nonempty && body_returns;
                }
            }
        }
        returned
    }
}
