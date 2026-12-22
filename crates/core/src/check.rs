use crate::{BigInt, Diagnostic, Result, Span, ir::*, parse::*};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone)]
struct Domain<'a> {
    ty: Type,
    name: Option<&'a str>,
    bounds: Option<Rc<(BigInt, BigInt)>>,
    wrap: bool,
}
// None reserves a declared name whose prerequisites failed. It must not
// produce another UnknownType or expose an incomplete domain to a user.
type Types<'a> = HashMap<&'a str, Option<Domain<'a>>>;
fn record<T>(errors: &mut Vec<Diagnostic>, result: Result<T>) -> Option<T> {
    result.map_err(|e| errors.push(e)).ok()
}
fn resolve<'a>(types: &Types<'a>, Name(name, span): Name<'a>) -> Result<Option<Domain<'a>>> {
    let ty = match name {
        "void" => return Err(span.error("InvalidDeclaration", "void is not a value type")),
        "int" => Type::Int,
        "bool" => Type::Bool,
        "string" => Type::String,
        _ => {
            return types
                .get(name)
                .cloned()
                .ok_or_else(|| span.error("UnknownType", format!("unknown type '{name}'")));
        }
    };
    Ok(Some(Domain {
        ty,
        name: None,
        bounds: None,
        wrap: false,
    }))
}

fn domain<'a>(types: &Types<'a>, expr: &TypeExpr<'a>) -> Result<Option<Domain<'a>>> {
    let Some(mut d) = resolve(types, expr.base)? else {
        return Ok(None);
    };
    if let Some((span, len, lo, hi)) = &expr.bounds {
        if !matches!((len, d.ty), (true, Type::String) | (false, Type::Int)) {
            return Err(span.error(
                "InvalidDeclaration",
                "constraint does not apply to this type",
            ));
        }
        if *len && (lo < &BigInt::ZERO || hi < &BigInt::ZERO) {
            return Err(span.error("InvalidDeclaration", "lengths cannot be negative"));
        }
        d.bounds = Some(Rc::new(match d.bounds.as_deref() {
            None => (lo.clone(), hi.clone()),
            Some((a, b)) => (a.max(lo).clone(), b.min(hi).clone()),
        }));
        d.wrap = false;
    }
    Ok(Some(d))
}

fn declared_domain<'a>(types: &Types<'a>, d: &Decl<'a>) -> Result<Option<Domain<'a>>> {
    let Some(mut ty) = domain(types, &d.ty)? else {
        return Ok(None);
    };
    ty.name = Some(d.name.0);
    ty.wrap = d.wrap.is_some();
    if let Some(span) = d.wrap {
        if ty.ty != Type::Int || !matches!(ty.bounds.as_deref(), Some((lo, hi)) if lo <= hi) {
            return Err(span.error(
                "InvalidPolicy",
                "wrap requires a nonempty closed integer interval",
            ));
        }
    }
    Ok(Some(ty))
}

fn declarations<'a>(file: &File<'a>, errors: &mut Vec<Diagnostic>) -> Types<'a> {
    let mut index: HashMap<&str, &Decl> = HashMap::new();
    let mut types = Types::new();
    for decl in &file.decls {
        let Name(name, span) = decl.name;
        if let Some(first) = index.get(name) {
            errors.push(
                span.error("DuplicateBinding", format!("duplicate '{name}'"))
                    .related(first.name.1, "first declaration"),
            );
            types.insert(name, None);
            continue;
        }
        index.insert(name, decl);
        if name == "print" {
            errors.push(span.error("DuplicateBinding", "cannot declare 'print'"));
            types.insert(name, None);
        }
        if name == "main" {
            errors.push(match file.main {
                Some(main) => {
                    let (first, second) = if main.0 > span.0 {
                        (span, main)
                    } else {
                        (main, span)
                    };
                    second
                        .error("DuplicateBinding", "duplicate main")
                        .related(first, "first declaration")
                }
                None => span.error("InvalidEntry", "main must be a function"),
            });
            types.insert(name, None);
        }
    }
    if file.main.is_none() && !index.contains_key("main") {
        errors.push(file.end.error("InvalidEntry", "missing fn main()"));
    }
    // A conflicting declaration cannot export a domain. Still validate each
    // right-hand side once the unambiguous names have been resolved.
    let conflicts: Vec<_> = file
        .decls
        .iter()
        .filter(|d| types.contains_key(d.name.0))
        .collect();
    // Resolve each chain iteratively. Mark the entire cycle before visiting
    // its dependents, so each component is reported exactly once.
    for decl in &file.decls {
        let mut path: Vec<&Decl> = vec![];
        let mut visiting = HashMap::new();
        let mut next = index.get(decl.name.0).copied();
        while let Some(d) = next {
            if types.contains_key(d.name.0) {
                break;
            }
            if let Some(start) = visiting.insert(d.name.0, path.len()) {
                let cycle = &path[start..];
                let first = cycle.iter().min_by_key(|d| d.name.1.0).unwrap();
                let names = cycle
                    .iter()
                    .map(|d| d.name.0)
                    .collect::<Vec<_>>()
                    .join(", ");
                let mut error = first
                    .name
                    .1
                    .error("DependencyCycle", format!("type cycle involving {names}"));
                for member in cycle {
                    types.insert(member.name.0, None);
                    if member.name.0 != first.name.0 {
                        error = error.related(member.name.1, "cycle member");
                    }
                }
                errors.push(error);
                path.truncate(start);
                break;
            }
            path.push(d);
            next = index.get(d.ty.base.0).copied();
        }
        for d in path.into_iter().rev() {
            let ty = record(errors, declared_domain(&types, d)).flatten();
            types.insert(d.name.0, ty);
        }
    }
    for decl in conflicts {
        record(errors, declared_domain(&types, decl));
    }
    types
}

#[derive(Clone, Copy)]
struct Candidate<'a> {
    id: Reg,
    name: Option<&'a str>,
    pending: bool,
    flow: bool,
}
struct Local<'a> {
    // None reserves a conflicting or unresolved binding during recovery.
    // Such a slot shadows outer names but cannot justify a call/write error.
    mutable: Option<bool>,
    span: Span,
    domain: Option<Domain<'a>>,
    value: Option<Candidate<'a>>,
}
// A declaration owns its slot (identified in diagnostics by its source span).
// Inner frames do not clone the outer environment: an unshadowed write
// updates the original slot, while popping a frame drops only its bindings.
#[derive(Default)]
struct Scopes<'a>(Vec<HashMap<&'a str, Local<'a>>>);
impl<'a> Scopes<'a> {
    fn get(&self, name: &str) -> Option<&Local<'a>> {
        self.0.iter().rev().find_map(|frame| frame.get(name))
    }
    fn get_mut(&mut self, name: &str) -> Option<&mut Local<'a>> {
        self.0
            .iter_mut()
            .rev()
            .find_map(|frame| frame.get_mut(name))
    }
    fn current(&mut self) -> &mut HashMap<&'a str, Local<'a>> {
        self.0.last_mut().expect("entry scope")
    }
    fn insert(&mut self, name: &'a str, local: Local<'a>) {
        self.current().insert(name, local);
    }
}
struct Checker<'a> {
    // Until source control flow is compiled, resolve all lexical obligations
    // without evaluating skipped expressions or committing speculative writes.
    names_only: bool,
    recovering_entry: bool,
    errors: Vec<Diagnostic>,
    types: Types<'a>,
    locals: Scopes<'a>,
    program: Program,
    // The straight-line subset has no external inputs. Retain exact payloads
    // for checking, but always emit the actual operations for both backends.
    facts: Vec<Option<Value>>,
    bits: u64,
    exhausted: Option<Span>,
}
impl<'a> Checker<'a> {
    fn new(types: Types<'a>, errors: Vec<Diagnostic>) -> Self {
        Self {
            names_only: false,
            recovering_entry: false,
            errors,
            types,
            locals: Scopes::default(),
            program: Program::default(),
            facts: vec![],
            bits: 0,
            exhausted: None,
        }
    }

    fn fact(&self, id: Reg) -> &Value {
        self.facts[id].as_ref().unwrap()
    }
    fn push(&mut self, span: Span, inst: Inst, fact: Option<Value>) -> Result<Reg> {
        if let Some(Value::Int(n)) = &fact {
            self.bits += n.bits();
            if n.bits() > 1_048_576 || self.bits > 67_108_864 {
                self.exhausted = Some(span);
                return Err(span.limit());
            }
        }
        let id = self.facts.len();
        self.program.0.push(Step {
            span,
            ty: fact.as_ref().map(Value::ty),
            inst,
        });
        self.facts.push(fact);
        Ok(id)
    }
    fn constant(&mut self, span: Span, v: Value) -> Result<Reg> {
        self.push(span, Inst::Const(v.clone()), Some(v))
    }
    fn apply(&mut self, span: Span, op: Op, args: Vec<Reg>) -> Result<Reg> {
        let values = args.iter().map(|&id| self.fact(id)).collect::<Vec<_>>();
        let types = values.iter().map(|v| v.ty()).collect::<Vec<_>>();
        if op.result(&types).is_none() {
            return Err(span.error(
                "InvalidOperation",
                format!("cannot apply {op:?} to {types:?}"),
            ));
        }
        let value = op
            .eval(&values)
            .map_err(|code| span.error(code, "division or remainder by zero"))?;
        self.push(span, Inst::Apply(op, args), Some(value))
    }
    fn operation(&mut self, op: Op, span: Span, args: &[Candidate<'a>]) -> Result<Candidate<'a>> {
        let mut name = None;
        for arg in args {
            if let Some(n) = arg.name {
                if name.is_some_and(|x| x != n) {
                    return Err(span.error(
                        "WrongType",
                        format!("incompatible names {} and {n}", name.unwrap()),
                    ));
                }
                name = Some(n)
            }
        }
        let flow = args.iter().any(|a| a.flow);
        let id = self
            .apply(span, op, args.iter().map(|a| a.id).collect())
            .map_err(|e| e.in_flow(flow))?;
        if matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge) {
            name = None
        }
        Ok(Candidate {
            id,
            name,
            pending: name.is_some(),
            flow,
        })
    }
    fn write(
        &mut self,
        Name(dest, span): Name<'_>,
        d: &Domain<'a>,
        v: Candidate<'a>,
    ) -> Result<Candidate<'a>> {
        let mut id = v.id;
        let value = self.fact(id);
        if d.ty != value.ty() || v.name.is_some() && v.name != d.name {
            let describe = |name: Option<&str>, ty: Type| {
                let base = match ty {
                    Type::Int => "int",
                    Type::Bool => "bool",
                    Type::String => "string",
                };
                name.map_or_else(|| base.into(), |n| format!("{n} ({base})"))
            };
            let expected = describe(d.name, d.ty);
            let actual = describe(v.name, value.ty());
            return Err(span
                .error(
                    "WrongType",
                    format!("'{dest}' expects {expected}, got {actual}"),
                )
                .with_evidence(dest, expected, actual));
        }
        if let Some((lo, hi)) = d.bounds.as_deref() {
            let (measure, what, base) = match value {
                Value::Int(n) => (n.clone(), "value", "int"),
                Value::String(s) => (BigInt::from(s.chars().count()), "string length", "string"),
                _ => unreachable!(),
            };
            if d.wrap {
                let a = self.constant(span, Value::Int(lo.clone()))?;
                let b = self.constant(span, Value::Int(hi.clone()))?;
                id = self.apply(span, Op::Wrap, vec![id, a, b])?;
            } else if &measure < lo || &measure > hi {
                let key = if d.ty == Type::String { "len: " } else { "" };
                let expected = if lo > hi {
                    format!("{} (empty domain)", d.name.unwrap_or(base))
                } else {
                    format!("{}[{key}{lo}..{hi}]", d.name.unwrap_or(base))
                };
                return Err(span
                    .error(
                        "ConstraintViolation",
                        format!("'{dest}' requires {expected}, got {what} {measure}"),
                    )
                    .with_evidence(dest, expected, measure.to_string())
                    .in_flow(v.flow));
            }
        }
        Ok(Candidate {
            id,
            name: d.name,
            pending: false,
            flow: v.flow,
        })
    }

    // A module name can resolve successfully without denoting a local
    // variable. Never turn an invalid type declaration into an unknown use.
    fn missing_local(&mut self, Name(name, span): Name<'a>) {
        let error = match self.types.get(name) {
            Some(None) => return,
            Some(Some(_)) => {
                span.error("InvalidOperation", format!("type '{name}' is not a value"))
            }
            None if matches!(name, "print" | "main") => span.error(
                "InvalidOperation",
                format!("function '{name}' is not a value"),
            ),
            None => span.error("UnknownName", format!("unknown value '{name}'")),
        };
        self.errors.push(error);
    }

    fn read(&mut self, Name(name, span): Name<'a>) -> Option<Candidate<'a>> {
        match self.locals.get(name) {
            Some(local) => local.value.map(|mut v| {
                v.flow |= local.mutable == Some(true);
                v
            }),
            None => {
                self.missing_local(Name(name, span));
                None
            }
        }
    }

    // Visit every sibling even when an earlier operand failed. Only combine
    // values when all prerequisites succeeded.
    fn operands(&mut self, args: &[Expr<'a>]) -> Vec<Candidate<'a>> {
        args.iter().filter_map(|e| self.expr(e)).collect()
    }

    fn call(&mut self, Name(name, span): Name<'a>, args: &[Expr<'a>]) -> Option<Candidate<'a>> {
        let values = self.operands(args);
        if let Some(local) = self.locals.get(name) {
            if local.mutable.is_some() {
                self.errors
                    .push(span.error("InvalidOperation", format!("'{name}' is not callable")));
            }
            return None;
        }
        if name == "print" {
            self.errors
                .push(span.error("InvalidOperation", "'print' cannot supply a call result"));
            return None;
        }
        if other_scalar(name) {
            return self.unsupported(span, name);
        }
        if name == "main" {
            return self.unsupported(span, "function call");
        }
        let target = if name == "base" {
            None
        } else {
            match resolve(&self.types, Name(name, span)) {
                Ok(Some(d)) => Some(d),
                Ok(None) => return None,
                Err(_) => {
                    self.errors
                        .push(span.error("UnknownName", format!("unknown callee '{name}'")));
                    return None;
                }
            }
        };
        let [arg] = args else {
            self.errors.push(span.error(
                "WrongArity",
                format!("{name} expects one argument, got {}", args.len()),
            ));
            return None;
        };
        let v = *values.first()?;
        if let Some(d) = target {
            let result = self.write(Name(name, arg.span), &d, v);
            record(&mut self.errors, result)
        } else {
            Some(Candidate {
                id: v.id,
                name: None,
                pending: false,
                flow: v.flow,
            })
        }
    }

    fn unsupported(&mut self, span: Span, feature: &str) -> Option<Candidate<'a>> {
        // A duplicate or invalid entry is already rejected. An implementation
        // gap encountered only during recovery cannot change that verdict.
        if !self.recovering_entry && !self.names_only {
            self.errors.push(span.gap(feature));
        }
        None
    }

    fn expr(&mut self, e: &Expr<'a>) -> Option<Candidate<'a>> {
        if self.exhausted.is_some() {
            return None;
        }
        let result = match &e.node {
            Node::Unsupported(span, feature, operands) => {
                if self.names_only {
                    self.operands(operands);
                }
                return self.unsupported(*span, feature);
            }
            Node::Lit(_) if self.names_only => return None,
            Node::Lit(v) => self.constant(e.span, v.clone()).map(|id| Candidate {
                id,
                name: None,
                pending: false,
                flow: false,
            }),
            Node::Read(name) => return self.read(*name),
            Node::Call(name, args) => return self.call(*name, args),
            Node::Apply(op, span, args) => {
                let values = self.operands(args);
                if values.len() != args.len() {
                    return None;
                }
                self.operation(*op, *span, &values)
            }
        };
        record(&mut self.errors, result)
    }

    fn reserve(&mut self, Name(name, span): Name<'a>) -> bool {
        if let Some(first) = self.locals.current().get_mut(name) {
            self.errors.push(
                span.error("DuplicateBinding", format!("duplicate '{name}'"))
                    .related(first.span, "first binding"),
            );
            first.mutable = None;
            first.domain = None;
            first.value = None;
            return false;
        }
        true
    }

    fn block(&mut self, binder: Option<(Name<'a>, Option<Domain<'a>>)>, body: Vec<Stmt<'a>>) {
        self.locals.0.push(HashMap::new());
        if let Some((Name(name, span), domain)) = binder {
            self.locals.insert(
                name,
                Local {
                    mutable: Some(false),
                    span,
                    domain,
                    value: None,
                },
            );
        }
        for stmt in body {
            self.stmt(stmt);
            if self.exhausted.is_some() {
                break;
            }
        }
        self.locals.0.pop();
    }

    fn stmt(&mut self, stmt: Stmt<'a>) {
        match stmt {
            Stmt::If(span, arms) => {
                if !self.names_only {
                    self.unsupported(span, "if");
                    return;
                }
                for arm in arms {
                    if let Some(condition) = arm.condition {
                        self.expr(&condition);
                    }
                    self.block(None, arm.body);
                }
            }
            Stmt::For(span, name, ty, body) => {
                if !self.names_only {
                    self.unsupported(span, "for");
                    return;
                }
                let d =
                    ty.and_then(|ty| record(&mut self.errors, domain(&self.types, &ty)).flatten());
                self.block(Some((name, d)), body);
            }
            Stmt::Return(span, result) => {
                if self.names_only {
                    if let Some(expr) = result {
                        self.expr(&expr);
                    }
                } else {
                    self.unsupported(span, "return");
                }
            }
            Stmt::Bind(mutable, dest @ Name(name, span), annotation, expr) => {
                let before = self.errors.len();
                let candidate = self.expr(&expr);
                let inferred = annotation.is_none();
                let domain = match annotation {
                    Some(ty) => record(&mut self.errors, domain(&self.types, &ty)).flatten(),
                    None => candidate.and_then(|v| self.infer(v)),
                };
                if !self.reserve(dest) {
                    return;
                }
                let value = domain.as_ref().zip(candidate).and_then(|(d, v)| {
                    let result = self.write(dest, d, v);
                    record(&mut self.errors, result)
                });
                self.locals.insert(
                    name,
                    Local {
                        span,
                        mutable: (domain.is_some()
                            || (self.names_only && inferred && before == self.errors.len()))
                        .then_some(mutable),
                        domain,
                        value,
                    },
                );
            }
            Stmt::Set(dest, op, expr) => {
                let rhs = self.expr(&expr);
                let Some(local) = self.locals.get_mut(dest.0) else {
                    self.missing_local(dest);
                    return;
                };
                if local.mutable == Some(false) {
                    local.value = None;
                    self.errors.push(
                        dest.1
                            .error("NotMutable", format!("'{}' is immutable", dest.0))
                            .related(local.span, "immutable binding"),
                    );
                    return;
                }
                if self.names_only {
                    return;
                }
                let Some(d) = local.domain.clone() else {
                    return;
                };
                let candidate = match op {
                    Some((op, span)) => self.read(dest).zip(rhs).and_then(|(old, v)| {
                        let result = self.operation(op, span, &[old, v]);
                        record(&mut self.errors, result)
                    }),
                    None => rhs,
                };
                let value = candidate.and_then(|v| {
                    let result = self.write(dest, &d, v);
                    record(&mut self.errors, result)
                });
                self.locals.get_mut(dest.0).unwrap().value = value;
            }
            Stmt::Call(Name("print", span), args) if self.locals.get("print").is_none() => {
                let mut regs = vec![];
                for e in &args {
                    let Some(mut v) = self.expr(e) else { continue };
                    if v.pending {
                        let name = v.name.unwrap();
                        let d = self.types[name].clone().unwrap();
                        let result = self.write(Name(name, e.span), &d, v);
                        let Some(done) = record(&mut self.errors, result) else {
                            continue;
                        };
                        v = done;
                    }
                    regs.push(v.id);
                }
                if !self.names_only && regs.len() == args.len() {
                    let result = self.push(span, Inst::Print(regs), None);
                    record(&mut self.errors, result);
                }
            }
            Stmt::Call(name, args) => {
                self.call(name, &args);
            }
        }
    }

    fn infer(&self, v: Candidate<'a>) -> Option<Domain<'a>> {
        match v.name {
            Some(n) => self.types[n].clone(),
            None => Some(Domain {
                ty: self.fact(v.id).ty(),
                name: None,
                bounds: None,
                wrap: false,
            }),
        }
    }
}

pub fn lower(mut file: File) -> std::result::Result<Program, Vec<Diagnostic>> {
    let mut errors = std::mem::take(&mut file.errors);
    let types = declarations(&file, &mut errors);
    let mut gap = None;
    let mut c = Checker::new(types, errors);
    'entries: for entry in file.entries {
        // Only valid programs contain exactly one parameterless entry.
        // In recovery, names never leak across duplicate entry bodies.
        c.recovering_entry = entry.recovery;
        c.names_only = entry.control.is_some();
        if c.names_only {
            for name in entry.type_uses {
                record(&mut c.errors, resolve(&c.types, name));
            }
        }
        if !entry.recovery && gap.is_none() {
            gap = entry.control;
        }
        c.locals.0.clear();
        c.locals.0.push(HashMap::new());
        for param in entry.parameters {
            if c.reserve(param) {
                c.locals.insert(
                    param.0,
                    Local {
                        span: param.1,
                        // Even without argument values, scope checking
                        // knows that a parameter cannot be reassigned.
                        mutable: c.names_only.then_some(false),
                        domain: None,
                        value: None,
                    },
                );
            }
        }
        for stmt in entry.body {
            c.stmt(stmt);
            if let Some(span) = c.exhausted {
                // Recovery never licenses work past the integer budget. An
                // earlier resolution error already outranks all later statements.
                c.errors.retain(|e| e.phase == 4 && e.span.0 < span.0);
                if c.errors.is_empty() {
                    return Err(vec![span.limit()]);
                }
                break 'entries;
            }
        }
    }
    if c.errors.is_empty() {
        if let Some(error) = gap {
            return Err(vec![error]);
        }
        return Ok(c.program);
    }
    c.errors.sort_by_key(Diagnostic::order);
    c.errors.dedup_by_key(|d| (d.code, d.span));
    Err(c.errors)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Select exactly one parsed arm independently of the branch selector
    // in #28. Exercise the real statement lowering path in each test.
    fn with_selected_arm(source: &str, inspect: impl FnOnce(&Checker<'_>)) {
        let tokens = crate::scan(source.as_bytes()).unwrap();
        let mut file = crate::parse::file(&tokens).unwrap();
        let mut errors = vec![];
        let types = declarations(&file, &mut errors);
        let mut c = Checker::new(types, errors);
        c.locals.0.push(HashMap::new());
        for stmt in file.entries.pop().unwrap().body {
            match stmt {
                Stmt::If(_, arms) => c.block(None, arms.into_iter().next().unwrap().body),
                other => c.stmt(other),
            }
        }
        inspect(&c);
    }

    #[test]
    fn straight_line_lowering_never_executes_nested_control_speculatively() {
        let source = "fn main(){if(true){
            if(false){print(1);}else{print(2);}
            for(i in int[1]){print(i);}
            return;
        }}";
        with_selected_arm(source, |c| {
            assert!(c.program.0.is_empty());
            assert_eq!(c.errors.len(), 3);
            assert!(c.errors.iter().all(|e| e.code == "UnsupportedCore"));
        });
    }

    #[test]
    fn lowering_reports_the_inner_immutable_slot_and_expired_names() {
        let source = "fn main(){var x=3;if(true){let x=x;let inner=x;x=4;}x+=1;print(inner);}";
        with_selected_arm(source, |c| {
            assert_eq!(c.errors.len(), 2);
            assert_eq!(c.errors[0].code, "NotMutable");
            assert_eq!(c.errors[0].related[0].span.0, source.find("x=x").unwrap());
            assert_eq!(c.errors[1].code, "UnknownName");
            assert_eq!(c.errors[1].span.0, source.rfind("inner").unwrap());
            let outer = c.locals.get("x").unwrap().value.unwrap();
            assert_eq!(c.fact(outer.id), &Value::Int(4.into()));
        });
    }

    #[test]
    fn lowering_a_selected_arm_keeps_outer_writes_and_drops_shadows() {
        let source = "type X=int; fn main(){
            var x=3; var y=1;
            if(true){ let x=x+1; let X:X=7; y+=x; print(x,X); }
            print(x,y);
        }";
        with_selected_arm(source, |c| {
            assert!(c.errors.is_empty(), "{:?}", c.errors);
            assert!(c.locals.get("X").is_none());
            c.program.verify_source(source).unwrap();
            let mut out = Vec::new();
            c.program.interpret(&mut out).unwrap();
            assert_eq!(out, b"4 7\n3 5\n");
        });
    }
}
