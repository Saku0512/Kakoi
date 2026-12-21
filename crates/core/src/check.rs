use crate::{BigInt, Result, Span, ir::*, parse::*};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone)]
struct Domain<'a> {
    ty: Type,
    name: Option<&'a str>,
    bounds: Option<Rc<(BigInt, BigInt)>>,
    wrap: bool,
}
type Types<'a> = HashMap<&'a str, Domain<'a>>;
fn resolve<'a>(types: &Types<'a>, Name(name, span): Name<'a>) -> Result<Domain<'a>> {
    let ty = match name {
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
    Ok(Domain {
        ty,
        name: None,
        bounds: None,
        wrap: false,
    })
}

fn domain<'a>(types: &Types<'a>, expr: &TypeExpr<'a>) -> Result<Domain<'a>> {
    let mut d = resolve(types, expr.base)?;
    if let Some((len, lo, hi)) = &expr.bounds {
        if !matches!((len, d.ty), (true, Type::String) | (false, Type::Int)) {
            return Err(expr.base.1.error(
                "InvalidDeclaration",
                "constraint does not apply to this type",
            ));
        }
        if *len && (lo < &BigInt::ZERO || hi < &BigInt::ZERO) {
            return Err(expr
                .base
                .1
                .error("InvalidDeclaration", "lengths cannot be negative"));
        }
        d.bounds = Some(Rc::new(match d.bounds.as_deref() {
            None => (lo.clone(), hi.clone()),
            Some((a, b)) => (a.max(lo).clone(), b.min(hi).clone()),
        }));
        d.wrap = false;
    }
    Ok(d)
}

fn declarations<'a>(file: &File<'a>) -> Result<Types<'a>> {
    let mut index = HashMap::new();
    for decl in &file.decls {
        let Name(name, span) = decl.name;
        if name == "print" || index.insert(name, decl).is_some() {
            return Err(span.error("DuplicateBinding", format!("cannot declare '{name}'")));
        }
        if name == "main" {
            if let Some(main) = file.main {
                return Err(if main.0 > span.0 { main } else { span }
                    .error("DuplicateBinding", "duplicate main"));
            }
            return Err(span.error("InvalidEntry", "main must be a function"));
        }
    }
    if file.main.is_none() {
        return Err(file.end.error("InvalidEntry", "missing fn main()"));
    }
    let mut types = Types::new();
    // Each supported declaration has at most one edge. Resolve chains iteratively.
    for decl in &file.decls {
        let mut path: Vec<&Decl> = vec![];
        let mut visiting = HashMap::new();
        let mut next = Some(decl);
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
                return Err(first
                    .name
                    .1
                    .error("DependencyCycle", format!("type cycle involving {names}")));
            }
            path.push(d);
            next = index.get(d.ty.base.0).copied();
        }
        for d in path.into_iter().rev() {
            let mut ty = domain(&types, &d.ty)?;
            ty.name = Some(d.name.0);
            ty.wrap = d.wrap.is_some();
            if let Some(span) = d.wrap {
                if ty.ty != Type::Int || !matches!(ty.bounds.as_deref(), Some((lo, hi)) if lo <= hi)
                {
                    return Err(span.error(
                        "InvalidPolicy",
                        "wrap requires a nonempty closed integer interval",
                    ));
                }
            }
            types.insert(d.name.0, ty);
        }
    }
    Ok(types)
}

#[derive(Clone, Copy)]
struct Candidate<'a> {
    id: Reg,
    name: Option<&'a str>,
    pending: bool,
}
struct Local<'a> {
    mutable: bool,
    domain: Domain<'a>,
    value: Candidate<'a>,
}
struct Checker<'a> {
    types: Types<'a>,
    locals: HashMap<&'a str, Local<'a>>,
    program: Program,
    // The straight-line subset has no external inputs. Retain exact payloads
    // for checking, but always emit the actual operations for both backends.
    facts: Vec<Option<Value>>,
    bits: u64,
}
impl<'a> Checker<'a> {
    fn fact(&self, id: Reg) -> &Value {
        self.facts[id].as_ref().unwrap()
    }
    fn push(&mut self, span: Span, inst: Inst, fact: Option<Value>) -> Result<Reg> {
        if let Some(Value::Int(n)) = &fact {
            self.bits += n.bits();
            if n.bits() > 1_048_576 || self.bits > 67_108_864 {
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
        let id = self.apply(span, op, args.iter().map(|a| a.id).collect())?;
        if matches!(op, Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge) {
            name = None
        }
        Ok(Candidate {
            id,
            name,
            pending: name.is_some(),
        })
    }
    fn write(&mut self, span: Span, d: &Domain<'a>, v: Candidate<'a>) -> Result<Candidate<'a>> {
        let mut id = v.id;
        let value = self.fact(id);
        if d.ty != value.ty() || v.name.is_some() && v.name != d.name {
            return Err(span.error(
                "WrongType",
                format!(
                    "expected {} ({:?}), got {} ({:?})",
                    d.name.unwrap_or("unnamed"),
                    d.ty,
                    v.name.unwrap_or("unnamed"),
                    value.ty()
                ),
            ));
        }
        if let Some((lo, hi)) = d.bounds.as_deref() {
            let (measure, what) = match value {
                Value::Int(n) => (n.clone(), "value"),
                Value::String(s) => (BigInt::from(s.chars().count()), "string length"),
                _ => unreachable!(),
            };
            if d.wrap {
                let a = self.constant(span, Value::Int(lo.clone()))?;
                let b = self.constant(span, Value::Int(hi.clone()))?;
                id = self.apply(span, Op::Wrap, vec![id, a, b])?;
            } else if &measure < lo || &measure > hi {
                return Err(span.error(
                    "ConstraintViolation",
                    format!("{what} {measure} is outside {lo}..{hi}"),
                ));
            }
        }
        Ok(Candidate {
            id,
            name: d.name,
            pending: false,
        })
    }
    fn read(&self, Name(name, span): Name<'a>) -> Result<Candidate<'a>> {
        self.locals
            .get(name)
            .map(|l| l.value)
            .ok_or_else(|| span.error("UnknownName", format!("unknown value '{name}'")))
    }
    fn call(&mut self, Name(name, span): Name<'a>, args: &[Expr<'a>]) -> Result<Candidate<'a>> {
        if self.locals.contains_key(name) || name == "print" {
            return Err(span.error(
                "InvalidOperation",
                format!("'{name}' cannot supply a call result"),
            ));
        }
        if name == "main" {
            return Err(span.gap("function call"));
        }
        let [arg] = args else {
            return Err(span.error("WrongArity", format!("{name} expects one argument")));
        };
        let v = self.expr(arg)?;
        if name == "base" {
            return Ok(Candidate {
                id: v.id,
                name: None,
                pending: false,
            });
        }
        let d = resolve(&self.types, Name(name, span))
            .map_err(|_| span.error("UnknownName", format!("unknown callee '{name}'")))?;
        self.write(arg.span, &d, v)
    }
    fn expr(&mut self, e: &Expr<'a>) -> Result<Candidate<'a>> {
        match &e.node {
            Node::Unsupported(span, feature) => Err(span.gap(feature)),
            Node::Lit(v) => Ok(Candidate {
                id: self.constant(e.span, v.clone())?,
                name: None,
                pending: false,
            }),
            Node::Read(name) => self.read(*name),
            Node::Call(name, args) => self.call(*name, args),
            Node::Apply(op, span, args) => {
                let values = args
                    .iter()
                    .map(|arg| self.expr(arg))
                    .collect::<Result<Vec<_>>>()?;
                self.operation(*op, *span, &values)
            }
        }
    }
    fn stmt(&mut self, stmt: Stmt<'a>) -> Result<()> {
        match stmt {
            Stmt::Bind(mutable, Name(name, span), annotation, expr) => {
                if self.locals.contains_key(name) {
                    return Err(span.error("DuplicateBinding", format!("duplicate '{name}'")));
                }
                let v = self.expr(&expr)?;
                let domain = match annotation {
                    Some(ty) => domain(&self.types, &ty)?,
                    None => match v.name {
                        Some(n) => self.types[n].clone(),
                        None => Domain {
                            ty: self.fact(v.id).ty(),
                            name: None,
                            bounds: None,
                            wrap: false,
                        },
                    },
                };
                let value = self.write(span, &domain, v)?;
                self.locals.insert(
                    name,
                    Local {
                        mutable,
                        domain,
                        value,
                    },
                );
            }
            Stmt::Set(dest, op, expr) => {
                let old = self.read(dest)?;
                let local = &self.locals[dest.0];
                if !local.mutable {
                    return Err(dest
                        .1
                        .error("NotMutable", format!("'{}' is immutable", dest.0)));
                }
                let d = local.domain.clone();
                let mut v = self.expr(&expr)?;
                if let Some((op, span)) = op {
                    v = self.operation(op, span, &[old, v])?
                }
                let value = self.write(dest.1, &d, v)?;
                self.locals.get_mut(dest.0).unwrap().value = value;
            }
            Stmt::Call(Name("print", span), args) if !self.locals.contains_key("print") => {
                let mut regs = vec![];
                for e in args {
                    let mut v = self.expr(&e)?;
                    if v.pending {
                        let d = self.types[v.name.unwrap()].clone();
                        v = self.write(e.span, &d, v)?;
                    }
                    regs.push(v.id);
                }
                self.push(span, Inst::Print(regs), None)?;
            }
            Stmt::Call(name, args) => {
                self.call(name, &args)?;
            }
        }
        Ok(())
    }
}
pub fn lower(file: File) -> Result<Program> {
    let mut c = Checker {
        types: declarations(&file)?,
        locals: HashMap::new(),
        program: Program::default(),
        facts: vec![],
        bits: 0,
    };
    for stmt in file.body {
        c.stmt(stmt)?
    }
    Ok(c.program)
}
