//! Module registration and source-order-independent function name resolution.
//! This pass checks every body, including uncalled functions and dead source.
//! Call/return type checking and multi-function lowering belong to later work.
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
            // The parser already reports repeated main declarations, even
            // when their signatures are invalid.
            if !(name == "main" && kind == Kind::Function && prior_kind == Kind::Function) {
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
) -> Option<Diagnostic> {
    let mut gap = None;
    for fun in &file.functions {
        if let ReturnType::Scalar(ty) = &fun.result {
            domain(types, ty, errors, budget);
        }
        let mut scope = Resolver {
            types,
            functions: &modules.functions,
            errors,
            budget,
            frames: vec![HashMap::new()],
        };
        for param in &fun.parameters {
            if let Some(ty) = &param.ty {
                scope.ty(ty);
            }
            scope.bind(param.name, false);
        }
        if let Some(body) = &fun.body {
            gap.get_or_insert_with(|| fun.name.1.gap("user-defined function lowering"));
            scope.statements(&body.body);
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
