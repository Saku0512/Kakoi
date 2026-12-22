mod declarations;
mod types;
use crate::{
    BigInt, Diagnostic, Kind, Result, Span, Token,
    ir::{Op, Value},
};

#[derive(Clone, Copy)]
pub struct Name<'a>(pub &'a str, pub Span);
pub struct TypeExpr<'a> {
    pub base: Name<'a>,
    pub bounds: Option<(Span, bool, BigInt, BigInt)>, // true for len
}
pub struct Decl<'a> {
    pub name: Name<'a>,
    pub ty: TypeExpr<'a>,
    pub wrap: Option<Span>,
}
pub struct Entry<'a> {
    pub recovery: bool,
    pub parameters: Vec<Name<'a>>,
    pub body: Vec<Stmt<'a>>,
}
pub struct File<'a> {
    pub errors: Vec<Diagnostic>,
    pub decls: Vec<Decl<'a>>,
    pub main: Option<Span>,
    pub entries: Vec<Entry<'a>>,
    pub end: Span,
}
pub struct Arm<'a> {
    pub condition: Option<Expr<'a>>,
    pub body: Vec<Stmt<'a>>,
}
pub enum Stmt<'a> {
    If(Span, Vec<Arm<'a>>),
    For(Span, Name<'a>, TypeExpr<'a>, Vec<Stmt<'a>>),
    Bind(bool, Name<'a>, Option<TypeExpr<'a>>, Expr<'a>),
    Set(Name<'a>, Option<(Op, Span)>, Expr<'a>),
    Call(Name<'a>, Vec<Expr<'a>>),
}
pub struct Expr<'a> {
    height: usize,
    pub node: Node<'a>,
    pub span: Span,
}
pub enum Node<'a> {
    Lit(Value),
    Unsupported(Span, &'static str),
    Read(Name<'a>),
    Call(Name<'a>, Vec<Expr<'a>>),
    Apply(Op, Span, Vec<Expr<'a>>),
}

struct Parser<'a> {
    tokens: Vec<&'a Token<'a>>,
    pos: usize,
    // Grammar failures propagate immediately. These later-phase diagnostics
    // must never prevent a syntax check of the remaining tokens.
    deferred: Option<Diagnostic>,
    disabled: Option<Diagnostic>,
}
fn reserved(name: &str) -> bool {
    matches!(
        name,
        "type"
            | "family"
            | "fn"
            | "let"
            | "var"
            | "if"
            | "else"
            | "for"
            | "in"
            | "return"
            | "where"
            | "struct"
            | "enum"
            | "array"
            | "true"
            | "false"
            | "odds"
            | "base"
            | "typeof"
            | "int"
            | "bool"
            | "string"
            | "void"
    ) || other_scalar(name)
}
fn other_scalar(name: &str) -> bool {
    matches!(
        name,
        "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "float" | "rational" | "char"
    )
}

pub fn file<'a>(tokens: &'a [Token<'a>]) -> Result<File<'a>> {
    let mut p = Parser {
        tokens: tokens.iter().filter(|t| t.kind != Kind::Trivia).collect(),
        pos: 0,
        deferred: None,
        disabled: None,
    };
    let mut f = File {
        errors: vec![],
        decls: vec![],
        main: None,
        entries: vec![],
        end: tokens.last().unwrap().span,
    };
    while p.peek().kind != Kind::End {
        if p.take("type") {
            if let Some(decl) = p.type_decl()? {
                f.decls.push(decl);
            }
        } else if p.peek().raw == "family" {
            p.family_decl()?;
        } else if p.take("fn") {
            let Name(name, span) = p.name()?;
            let (parameters, returns_void) = p.signature()?;
            let valid_entry = parameters.is_empty() && returns_void;
            let primary = name == "main" && f.main.is_none() && valid_entry;
            if name != "main" {
                p.defer(span.gap("user-defined function"));
            } else if let Some(first) = f.main {
                f.errors.push(
                    span.error("DuplicateBinding", "duplicate main")
                        .related(first, "first declaration"),
                );
            } else {
                f.main = Some(span);
                if !valid_entry {
                    f.errors
                        .push(span.error("InvalidEntry", "expected fn main() with a void result"));
                }
            }
            let before = p.deferred.is_some();
            let body = p.body(0)?;
            if name == "main" && p.deferred.is_none() {
                f.entries.push(Entry {
                    recovery: !primary,
                    parameters,
                    body,
                });
            } else if name == "main" && !primary && !before {
                // Unsupported syntax in a discarded body must not replace
                // its entry error or reach lowering. Grammar errors still win.
                p.deferred = None;
            }
        } else {
            return Err(p.syntax("expected type or fn"));
        }
    }
    // Syntax-only productions never reach type checking or code generation.
    match p.disabled.or(p.deferred) {
        Some(diagnostic) => Err(diagnostic),
        None => Ok(f),
    }
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &'a Token<'a> {
        self.tokens[self.pos]
    }
    fn take(&mut self, s: &str) -> bool {
        if self.peek().raw != s {
            return false;
        }
        self.pos += 1;
        true
    }
    fn syntax(&self, why: &str) -> Diagnostic {
        self.peek().span.error("SyntaxError", why)
    }
    fn defer(&mut self, diagnostic: Diagnostic) {
        self.deferred.get_or_insert(diagnostic);
    }
    fn extension(&mut self) {
        self.disable_at(self.peek().span);
    }
    fn disable_at(&mut self, span: Span) {
        self.disabled
            .get_or_insert_with(|| span.error("UnsupportedExtension", "feature is disabled"));
    }
    fn expect(&mut self, s: &str) -> Result<()> {
        if self.take(s) {
            Ok(())
        } else {
            Err(self.syntax(&format!("expected '{s}'")))
        }
    }
    fn name(&mut self) -> Result<Name<'a>> {
        let t = self.peek();
        if t.kind != Kind::Word || reserved(t.raw) {
            return Err(self.syntax("expected identifier"));
        }
        self.pos += 1;
        Ok(Name(t.raw, t.span))
    }
    fn number(&mut self) -> Result<BigInt> {
        let t = self.peek();
        if t.kind != Kind::Integer {
            return Err(self.syntax("expected integer"));
        }
        if t.raw.len() > 65536 {
            return Err(t.span.limit());
        }
        self.pos += 1;
        Ok(t.raw.parse().unwrap())
    }
    fn body(&mut self, depth: usize) -> Result<Vec<Stmt<'a>>> {
        if depth >= 64 {
            return Err(self.peek().span.limit());
        }
        let mut statements = Vec::new();
        while !self.take("}") {
            let token = self.peek();
            if self.take("if") {
                // Keep an else-if chain flat. Only brace nesting consumes depth.
                let mut arms = Vec::new();
                loop {
                    self.expect("(")?;
                    let condition = Some(self.expr(0, 0)?);
                    self.expect(")")?;
                    arms.push(Arm {
                        condition,
                        body: self.block(depth + 1)?,
                    });
                    if !self.take("else") {
                        break;
                    }
                    if !self.take("if") {
                        arms.push(Arm {
                            condition: None,
                            body: self.block(depth + 1)?,
                        });
                        break;
                    }
                }
                statements.push(Stmt::If(token.span, arms));
            } else if self.take("for") {
                self.expect("(")?;
                let name = self.name()?;
                self.expect("in")?;
                let domain = self.ty()?;
                self.expect(")")?;
                let body = self.block(depth + 1)?;
                if let Some(domain) = domain {
                    statements.push(Stmt::For(token.span, name, domain, body));
                }
            } else {
                if self.take("return") {
                    self.defer(token.span.gap("return"));
                    if self.peek().raw != ";" {
                        self.expr(0, 0)?;
                    }
                } else {
                    statements.push(self.stmt()?);
                }
                self.expect(";")?;
            }
        }
        Ok(statements)
    }
    fn block(&mut self, depth: usize) -> Result<Vec<Stmt<'a>>> {
        self.expect("{")?;
        self.body(depth)
    }

    fn stmt(&mut self) -> Result<Stmt<'a>> {
        let mutable = self.take("var");
        if mutable || self.take("let") {
            let name = self.name()?;
            let ty = if self.take(":") { self.ty()? } else { None };
            self.expect("=")?;
            return Ok(Stmt::Bind(mutable, name, ty, self.expr(0, 0)?));
        }
        let name = self.callee()?;
        if self.take("(") {
            return Ok(Stmt::Call(name, self.args(0)?));
        }
        if reserved(name.0) {
            return Err(self.syntax("expected '('"));
        }
        let span = self.peek().span;
        let op = if self.take("+=") {
            Some((Op::Add, span))
        } else if self.take("-=") {
            Some((Op::Sub, span))
        } else {
            self.expect("=")?;
            None
        };
        Ok(Stmt::Set(name, op, self.expr(0, 0)?))
    }
    fn callee(&mut self) -> Result<Name<'a>> {
        let t = self.peek();
        if t.raw == "typeof" {
            self.extension();
            self.pos += 1;
            return Ok(Name(t.raw, t.span));
        }
        if other_scalar(t.raw) {
            self.defer(t.span.gap(t.raw));
            self.pos += 1;
            return Ok(Name(t.raw, t.span));
        }
        if matches!(t.raw, "int" | "bool" | "string" | "base") {
            self.pos += 1;
            Ok(Name(t.raw, t.span))
        } else {
            self.name()
        }
    }
    fn args(&mut self, depth: usize) -> Result<Vec<Expr<'a>>> {
        let mut args = vec![];
        if !self.take(")") {
            loop {
                args.push(self.expr(0, depth + 1)?);
                if !self.take(",") {
                    break;
                }
            }
            self.expect(")")?;
        }
        Ok(args)
    }
    // Aggregate and extension syntax is checked, but no values are
    // constructed. Only parenthesized draws may be followed by selectors.
    fn aggregate(&mut self, depth: usize) -> Result<()> {
        let record = self.take("{");
        let close = if record {
            "}"
        } else {
            self.expect("[")?;
            "]"
        };
        if self.take(close) {
            return Ok(());
        }
        loop {
            if record {
                self.name()?;
                self.expect(":")?;
            }
            self.expr(0, depth + 1)?;
            if !self.take(",") {
                break;
            }
        }
        self.expect(close)
    }

    fn odds(&mut self, depth: usize) -> Result<()> {
        self.extension();
        self.expect("odds")?;
        self.expect("{")?;
        while self.take("let") {
            self.name()?;
            if self.take(":") {
                self.ty()?;
            }
            self.expect("=")?;
            self.expr(0, depth + 1)?;
            self.expect(";")?;
        }
        self.expr(0, depth + 1)?;
        self.expect("}")
    }

    fn expr(&mut self, min: u8, depth: usize) -> Result<Expr<'a>> {
        use Op::*;
        let t = self.peek();
        if depth >= 64 {
            return Err(t.span.limit());
        }
        let mut draw = false;
        let mut node = match &t.kind {
            Kind::Float | Kind::Char => {
                self.pos += 1;
                Node::Unsupported(
                    t.span,
                    if t.kind == Kind::Float {
                        "float"
                    } else {
                        "char"
                    },
                )
            }
            Kind::Integer => {
                let n = self.number()?;
                if self.peek().raw == "?" && t.span.1 == self.peek().span.0 {
                    self.pos += 1;
                    self.draw_type()?;
                    draw = true;
                    Node::Unsupported(t.span, "counted draw")
                } else {
                    Node::Lit(Value::Int(n))
                }
            }
            _ if self.take("?") => {
                self.draw_type()?;
                draw = true;
                Node::Unsupported(t.span, "draw")
            }
            _ if matches!(t.raw, "[" | "{") => {
                self.aggregate(depth)?;
                Node::Unsupported(t.span, "aggregate literal")
            }
            _ if t.raw == "odds" => {
                self.odds(depth)?;
                Node::Unsupported(t.span, "odds")
            }
            Kind::Text(s) => {
                self.pos += 1;
                Node::Lit(Value::String(s.as_str().into()))
            }
            _ if self.take("true") || self.take("false") => Node::Lit(Value::Bool(t.raw == "true")),
            _ if self.take("(") => {
                let inner = self.expr(0, depth + 1)?;
                self.expect(")")?;
                inner.node
            }
            _ if self.take("-") || self.take("!") => Node::Apply(
                if t.raw == "-" { Neg } else { Not },
                t.span,
                vec![self.expr(4, depth + 1)?],
            ),
            _ => {
                let name = self.callee()?;
                let op = self.peek();
                if !matches!(name.0, "base" | "typeof") && self.take("::") {
                    if !matches!(self.peek().raw, "min" | "max" | "size") {
                        return Err(self.syntax("expected min, max or size"));
                    }
                    self.pos += 1;
                    Node::Unsupported(op.span, "type metadata")
                } else if self.take("(") {
                    Node::Call(name, self.args(depth)?)
                } else if reserved(name.0) {
                    return Err(self.syntax("expected '('"));
                } else {
                    Node::Read(name)
                }
            }
        };
        if !draw && matches!(self.peek().raw, "[" | ".") {
            node = Node::Unsupported(self.peek().span, "selector");
            loop {
                if self.take(".") {
                    self.name()?;
                } else if self.take("[") {
                    self.expr(0, depth + 1)?;
                    self.expect("]")?;
                } else {
                    break;
                }
            }
        }
        // Nested groups can hide long left-associative spines. Bound the
        // actual tree as well as parser recursion, including on error paths.
        let height = match &node {
            Node::Call(_, args) | Node::Apply(_, _, args) => {
                1 + args.iter().map(|arg| arg.height).max().unwrap_or(0)
            }
            _ => 1,
        };
        if height > 128 {
            return Err(t.span.limit());
        }
        let mut left = Expr {
            height,
            node,
            span: Span(t.span.0, self.tokens[self.pos - 1].span.1),
        };
        let mut comparison = false;

        loop {
            let token = self.peek();
            let (op, prec) = match token.raw {
                "==" => (Eq, 1),
                "!=" => (Ne, 1),
                "<" => (Lt, 1),
                "<=" => (Le, 1),
                ">" => (Gt, 1),
                ">=" => (Ge, 1),
                "+" => (Add, 2),
                "-" => (Sub, 2),
                "*" => (Mul, 3),
                "/" => (Div, 3),
                "%" => (Rem, 3),
                _ => break,
            };
            if prec < min {
                break;
            }
            if comparison {
                return Err(self.syntax("comparisons cannot be chained"));
            }
            comparison = prec == 1;
            self.pos += 1;
            let right = self.expr(prec + 1, depth + 1)?;
            let height = 1 + left.height.max(right.height);
            if height > 128 {
                return Err(token.span.limit());
            }
            left = Expr {
                height,
                span: Span(t.span.0, right.span.1),
                node: Node::Apply(op, token.span, vec![left, right]),
            }
        }
        if min <= 1 && !comparison && self.peek().raw == "in" {
            let span = self.peek().span;
            self.pos += 1;
            self.membership_type()?;
            left.node = Node::Unsupported(span, "membership");
            left.span.1 = self.tokens[self.pos - 1].span.1;
        }
        if min == 0 && matches!(self.peek().raw, "&&" | "||") {
            let span = self.peek().span;
            while self.take("&&") || self.take("||") {
                left.span.1 = self.expr(1, depth + 1)?.span.1;
            }
            left.node = Node::Unsupported(span, "short-circuit logic");
        }
        Ok(left)
    }
}
