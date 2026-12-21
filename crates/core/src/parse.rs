use crate::{
    BigInt, Diagnostic, Kind, Result, Span, Token,
    ir::{Op, Value},
};

#[derive(Clone, Copy)]
pub struct Name<'a>(pub &'a str, pub Span);
pub struct TypeExpr<'a> {
    pub base: Name<'a>,
    pub bounds: Option<(bool, BigInt, BigInt)>, // true for len
}
pub struct Decl<'a> {
    pub name: Name<'a>,
    pub ty: TypeExpr<'a>,
    pub wrap: Option<Span>,
}
pub struct File<'a> {
    pub decls: Vec<Decl<'a>>,
    pub main: Option<Span>,
    pub body: Vec<Stmt<'a>>,
    pub end: Span,
}
pub enum Stmt<'a> {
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
    Read(Name<'a>),
    Call(Name<'a>, Vec<Expr<'a>>),
    Apply(Op, Span, Vec<Expr<'a>>),
}

struct Parser<'a> {
    tokens: Vec<&'a Token<'a>>,
    pos: usize,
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
    };
    let mut f = File {
        decls: vec![],
        main: None,
        body: vec![],
        end: tokens.last().unwrap().span,
    };
    while p.peek().kind != Kind::End {
        if p.take("type") {
            let name = p.name()?;
            p.expect("=")?;
            let ty = p.ty()?;
            let wrap = if p.take("=>") {
                let policy = p.peek();
                match policy.raw {
                    "wrap" => {
                        p.pos += 1;
                        Some(policy.span)
                    }
                    "strict" => {
                        p.pos += 1;
                        None
                    }
                    "clamp" | "bounce" | "random" | "respawn" | "{" => {
                        return Err(policy.span.gap("boundary policy"));
                    }
                    "die" | "evolve" => {
                        return Err(policy
                            .span
                            .error("UnsupportedExtension", "extension policy is disabled"));
                    }
                    _ => return Err(p.syntax("expected a boundary policy")),
                }
            } else {
                None
            };
            p.expect(";")?;
            f.decls.push(Decl { name, ty, wrap });
        } else if p.take("fn") {
            let Name(name, span) = p.name()?;
            if name != "main" {
                return Err(span.gap("user-defined function"));
            }
            if f.main.replace(span).is_some() {
                return Err(span.error("DuplicateBinding", "duplicate main"));
            }
            p.expect("(")?;
            if !p.take(")") || (p.take("->") && !p.take("void")) {
                return Err(span.error("InvalidEntry", "expected fn main() with a void result"));
            }
            p.expect("{")?;
            while !p.take("}") {
                f.body.push(p.stmt()?);
                p.expect(";")?;
            }
        } else {
            return Err(p.syntax("expected type or fn"));
        }
    }
    Ok(f)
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
        let t = self.peek();
        match t.raw {
            "odds" | "family" | "typeof" => {
                t.span.error("UnsupportedExtension", "feature is disabled")
            }
            "array" | "struct" | "enum" | "if" | "for" | "return" | "where" | "in" | "[" | "."
            | "::" | "{" | "|" | "&" | "\\" => t.span.gap(t.raw),
            _ => t.span.error("SyntaxError", why),
        }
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
    fn bound(&mut self) -> Result<BigInt> {
        if matches!(self.peek().raw, ".." | "true" | "false")
            || matches!(self.peek().kind, Kind::Text(_))
        {
            return Err(self.peek().span.gap("non-integer or open bound"));
        }
        let sign = self.take("-");
        let n = self.number()?;
        Ok(if sign { -n } else { n })
    }
    fn ty(&mut self) -> Result<TypeExpr<'a>> {
        let t = self.peek();
        if other_scalar(t.raw) || t.raw == "(" {
            return Err(t.span.gap(t.raw));
        }
        let base = match t.raw {
            "int" | "bool" | "string" => {
                self.pos += 1;
                Name(t.raw, t.span)
            }
            "void" => {
                return Err(t
                    .span
                    .error("InvalidDeclaration", "void is not a value type"));
            }
            _ => self.name()?,
        };
        if self.peek().raw == "(" {
            return Err(self.peek().span.gap("open range"));
        }
        let bounds = if self.take("[") {
            let len = self.take("len");
            if len {
                self.expect(":")?
            } else if self.peek().kind == Kind::Word {
                return Err(self.peek().span.gap("other constraints"));
            }
            let lo = self.bound()?;
            let hi = if self.take("..") {
                if matches!(self.peek().raw, "]" | ")") {
                    return Err(self.peek().span.gap("open range"));
                }
                self.bound()?
            } else {
                lo.clone()
            };
            if matches!(self.peek().raw, "step" | ")" | "," | "/") {
                return Err(self.peek().span.gap("extended constraint"));
            }
            self.expect("]")?;
            Some((len, lo, hi))
        } else {
            None
        };
        Ok(TypeExpr { base, bounds })
    }
    fn stmt(&mut self) -> Result<Stmt<'a>> {
        let mutable = self.take("var");
        if mutable || self.take("let") {
            let name = self.name()?;
            let ty = if self.take(":") {
                Some(self.ty()?)
            } else {
                None
            };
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
        if other_scalar(t.raw) {
            return Err(t.span.gap(t.raw));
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
    fn expr(&mut self, min: u8, depth: usize) -> Result<Expr<'a>> {
        use Op::*;
        let t = self.peek();
        if depth >= 64 {
            return Err(t.span.limit());
        }
        let node = match &t.kind {
            Kind::Integer => Node::Lit(Value::Int(self.number()?)),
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
                if self.take("(") {
                    Node::Call(name, self.args(depth)?)
                } else if reserved(name.0) {
                    return Err(self.syntax("expected '('"));
                } else {
                    Node::Read(name)
                }
            }
        };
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
        Ok(left)
    }
}
