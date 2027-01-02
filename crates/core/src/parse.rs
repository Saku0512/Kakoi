mod declarations;
mod interactive;
pub(crate) use interactive::interactive;
mod types;
use crate::{
    BigInt, Diagnostic, DiagnosticCode, Kind, Result, Span, Token,
    ir::{Op, Type, Value},
};
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub struct Name<'a>(pub &'a str, pub Span);
// Postfix order keeps long, left-associative chains flat, including on drop.
pub struct TypeExpr<'a>(pub Vec<TypePart<'a>>);
pub enum TypePart<'a> {
    Atom(Name<'a>, Option<Constraint>),
    Record(Vec<Parameter<'a>>, Span),
    Enum(Vec<Name<'a>>, Vec<BigInt>, Span),
    Array(Box<TypeExpr<'a>>, Span, Option<Box<Constraint>>),
    Combine(SetOp, Span),
}
pub enum TextRule {
    Bytes(BigInt, BigInt),
    Len(BigInt, BigInt),
    Prefix(std::sync::Arc<str>),
    Suffix(std::sync::Arc<str>),
    CharsExpr(CharExpr),
    Chars(
        std::sync::Arc<crate::integer_set::IntegerSet>,
        std::sync::Arc<str>,
    ),
    Pattern(std::sync::Arc<crate::Pattern>),
    Unique(bool),
    Sorted(ArrayOrder),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArrayOrder {
    Asc,
    Desc,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ArrayRule {
    Len(BigInt, BigInt),
    Unique(bool),
    Sorted(ArrayOrder),
}
pub struct CharExpr(pub Vec<CharPart>);
pub enum CharPart {
    Atom(String, Span, Option<Constraint>),
    Combine(SetOp, Span),
    Other(Span),
}
impl CharExpr {
    pub fn key(&self) -> String {
        self.0
            .iter()
            .map(|part| match part {
                CharPart::Atom(name, _, constraint) => {
                    let c = match constraint {
                        None => String::new(),
                        Some(Constraint::Bounds { base, ranges, .. }) => {
                            format!("{base:?}:{ranges:?}")
                        }
                        _ => "unsupported".into(),
                    };
                    format!("atom:{}:{name}:{c}", name.len())
                }
                CharPart::Combine(op, _) => format!("op:{}", *op as u8),
                CharPart::Other(_) => "other".into(),
            })
            .collect::<Vec<_>>()
            .join(";")
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RationalRange {
    pub lo: Option<crate::Rational>,
    pub hi: Option<crate::Rational>,
    pub include_lo: bool,
    pub include_hi: bool,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct IntegerRange {
    pub lo: Option<BigInt>,
    pub hi: Option<BigInt>,
    pub include_lo: bool,
    pub include_hi: bool,
    pub step: Option<BigInt>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FloatRange {
    pub lo: Option<crate::Binary64>,
    pub hi: Option<crate::Binary64>,
    pub include_lo: bool,
    pub include_hi: bool,
}

pub enum Constraint {
    Rational(Span, Vec<RationalRange>),
    Integer(Span, Type, Vec<IntegerRange>),
    Float(Span, Vec<FloatRange>),
    Unsupported(Span, &'static str),
    Text(Span, Vec<std::rc::Rc<TextRule>>),
    Array(Span, Vec<ArrayRule>),
    Bounds {
        span: Span,
        base: Type,
        ranges: Vec<(BigInt, BigInt)>,
    },
    Other(Span),
    Invalid(Span, &'static str),
    Extended {
        span: Span,
        base: Type,
        at: Span,
        unbounded: bool,
        rational: Option<Vec<RationalRange>>,
    },
}
#[derive(Clone, Copy)]
pub enum SetOp {
    Union,
    Intersection,
    Difference,
}
impl<'a> TypeExpr<'a> {
    fn atom(name: Name<'a>) -> Self {
        Self(vec![TypePart::Atom(name, None)])
    }
}
#[derive(Clone, Copy)]
pub enum Correction {
    Wrap,
    Clamp,
    Bounce,
}
#[derive(Clone)]
pub enum BoundaryAction<'a> {
    Strict,
    Random,
    Evolve(Name<'a>),
    Builtin(Correction),
    Respawn(std::rc::Rc<Expr<'a>>),
    Custom(std::rc::Rc<Expr<'a>>),
}
#[derive(Clone, Default)]
pub struct BoundaryPolicy<'a> {
    pub underflow: Option<(BoundaryAction<'a>, Span)>,
    pub overflow: Option<(BoundaryAction<'a>, Span)>,
    pub fallback: Option<(BoundaryAction<'a>, Span)>,
}
impl Correction {
    pub fn op(self) -> Op {
        match self {
            Self::Wrap => Op::Wrap,
            Self::Clamp => Op::Clamp,
            Self::Bounce => Op::Bounce,
        }
    }
}
pub struct Decl<'a> {
    pub name: Name<'a>,
    pub ty: TypeExpr<'a>,
    pub family_members: Option<Vec<Name<'a>>>,
    pub dependencies: Vec<Name<'a>>,
    pub predicate: Option<(Span, std::rc::Rc<Expr<'a>>)>,
    pub correction: Option<(Correction, Span)>,
    pub policy: Option<BoundaryPolicy<'a>>,
}
pub struct Parameter<'a> {
    pub name: Name<'a>,
    pub ty: Option<TypeExpr<'a>>,
}
pub enum ReturnType<'a> {
    Void,
    Scalar(TypeExpr<'a>),
    Unsupported,
}
pub struct Function<'a> {
    pub name: Name<'a>,
    pub parameters: Vec<Parameter<'a>>,
    pub result: ReturnType<'a>,
    pub test: bool,
    // The main entry is retained in File::entries for the existing backend.
    pub body: Option<Entry<'a>>,
}
pub struct Entry<'a> {
    pub end: Span,
    pub draw: Option<Span>,
    pub recovery: bool,
    pub recover_gaps: bool,
    pub gap: Option<Diagnostic>,
    pub type_uses: Vec<Name<'a>>,
    pub parameters: Vec<Name<'a>>,
    pub body: Vec<Stmt<'a>>,
}
pub struct File<'a> {
    pub errors: Vec<Diagnostic>,
    pub decls: Vec<Decl<'a>>,
    pub functions: Vec<Function<'a>>,
    pub families: Vec<Name<'a>>,
    pub family_gap: Option<Diagnostic>,
    pub main: Option<Span>,
    pub entries: Vec<Entry<'a>>,
    pub end: Span,
}
pub struct Arm<'a> {
    pub condition: Option<Expr<'a>>,
    pub body: Vec<Stmt<'a>>,
}
pub enum Annotation<'a> {
    Scalar(TypeExpr<'a>),
    Unsupported,
}
pub enum Stmt<'a> {
    If(Span, Vec<Arm<'a>>),
    For(Span, Name<'a>, Option<TypeExpr<'a>>, Vec<Stmt<'a>>),
    Return(Span, Option<Expr<'a>>),
    Bind(bool, Name<'a>, Annotation<'a>, Expr<'a>),
    Set(Name<'a>, Option<(Op, Span)>, Expr<'a>),
    Update(Name<'a>, Vec<Selector<'a>>, Option<(Op, Span)>, Expr<'a>),
    Call(Name<'a>, Vec<Expr<'a>>),
}
pub enum Selector<'a> {
    Field(Name<'a>, Span),
    Index(Expr<'a>, Span),
}
pub struct Expr<'a> {
    height: usize,
    pub node: Node<'a>,
    pub span: Span,
}
pub enum Node<'a> {
    Draw(Span, TypeExpr<'a>, Option<BigInt>),
    Lit(Value),
    Unsupported(Span, &'static str, Vec<Expr<'a>>),
    Array(Vec<Expr<'a>>),
    Record(Vec<(Name<'a>, Expr<'a>)>),
    Select(Box<Expr<'a>>, Name<'a>, Span),
    Metadata(Name<'a>, Name<'a>),
    Membership(Span, Box<Expr<'a>>, std::rc::Rc<TypeExpr<'a>>),
    Read(Name<'a>),
    Call(Name<'a>, Vec<Expr<'a>>),
    Apply(Op, Span, Vec<Expr<'a>>),
    Logic {
        and: bool,
        operators: Vec<Span>,
        terms: Vec<Expr<'a>>,
    },
}

struct Parser<'a> {
    tokens: Vec<&'a Token<'a>>,
    pos: usize,
    // Type references never depend on value frames. Keep even the ones
    // inside a type expression whose domain cannot yet be represented.
    type_uses: Vec<Name<'a>>,
    declaration_uses: bool,
    // Grammar failures propagate immediately. These later-phase diagnostics
    // must never prevent a syntax check of the remaining tokens.
    deferred: Option<Diagnostic>,
    recover_gaps: bool,
    disabled: Option<Diagnostic>,
    draw: Option<Span>,
}
fn reserved(name: &str) -> bool {
    matches!(
        name,
        "type"
            | "family"
            | "is"
            | "fn"
            | "let"
            | "mut"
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
            | "rational"
            | "float"
            | "bool"
            | "char"
            | "string"
            | "void"
    ) || FixedInt::parse(name).is_some()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum FixedInt {
    Signed(u8),
    Unsigned(u8),
}

impl FixedInt {
    pub(super) fn parse(name: &str) -> Option<Self> {
        let (prefix, width) = name.as_bytes().split_first()?;
        let bits = match width {
            b"8" => 8,
            b"16" => 16,
            b"32" => 32,
            b"64" => 64,
            _ => return None,
        };
        match prefix {
            b'i' => Some(Self::Signed(bits)),
            b'u' => Some(Self::Unsigned(bits)),
            _ => None,
        }
    }
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token<'a>]) -> Self {
        Self {
            tokens: tokens.iter().filter(|t| t.kind != Kind::Trivia).collect(),
            pos: 0,
            type_uses: vec![],
            declaration_uses: false,
            deferred: None,
            recover_gaps: false,
            disabled: None,
            draw: None,
        }
    }
}

pub fn file<'a>(tokens: &'a [Token<'a>]) -> Result<File<'a>> {
    let mut p = Parser::new(tokens);
    let mut f = File {
        errors: vec![],
        decls: vec![],
        functions: vec![],
        families: vec![],
        family_gap: None,
        main: None,
        entries: vec![],
        end: tokens.last().unwrap().span,
    };
    while p.peek().kind != Kind::End {
        // `pub` is contextual: it modifies only a following top-level
        // declaration and remains an ordinary identifier everywhere else.
        let public = p.take("pub");
        let test = !public
            && p.peek().raw == "test"
            && p.tokens
                .get(p.pos + 1)
                .is_some_and(|token| token.raw == "fn");
        if test {
            p.pos += 1;
        }
        if p.take("type") {
            if let Some(decl) = p.type_decl()? {
                f.decls.push(decl);
            }
        } else if p.peek().raw == "family" {
            let decl = p.family_decl()?;
            f.families.push(decl.name);
            f.decls.push(decl);
        } else if p.take("fn") {
            let Name(name, span) = p.name()?;
            let before_signature = p.deferred.is_some();
            let (parameters, result) = p.signature()?;
            let valid_entry = parameters.is_empty() && matches!(&result, ReturnType::Void);
            if test && (!valid_entry || name == "main") {
                f.errors.push(span.error(
                    DiagnosticCode::InvalidEntry,
                    "expected test fn NAME() with a void result and a non-main name",
                ));
            }
            if name == "main" && !test && !valid_entry && !before_signature {
                // An unsupported result or parameter does not make an
                // invalid entry executable or outrank its entry error.
                p.deferred = None;
            }
            let primary = name == "main" && !test && f.main.is_none() && valid_entry;
            if name == "main" && !test {
                if let Some(first) = f.main {
                    f.errors.push(
                        span.error(DiagnosticCode::DuplicateBinding, "duplicate main")
                            .related(first, "first declaration"),
                    );
                } else {
                    f.main = Some(span);
                    if !valid_entry {
                        f.errors.push(span.error(
                            DiagnosticCode::InvalidEntry,
                            "expected fn main() with a void result",
                        ));
                    }
                }
            }
            let before = p.deferred.is_some();
            let entry = p.entry_body(
                parameters.iter().map(|param| param.name).collect(),
                !primary,
                false,
            )?;
            if name != "main" || test {
                f.functions.push(Function {
                    name: Name(name, span),
                    parameters,
                    result,
                    test,
                    body: Some(entry),
                });
            } else {
                f.functions.push(Function {
                    name: Name(name, span),
                    parameters,
                    result,
                    test,
                    body: None,
                });
                if p.deferred.is_none() {
                    f.entries.push(entry);
                } else if !primary && !before {
                    // Unsupported syntax in a discarded body must not replace
                    // its entry error or reach lowering. Grammar errors still win.
                    p.deferred = None;
                }
            }
        } else {
            return Err(p.syntax(if public {
                "expected type, family, or fn after 'pub'"
            } else {
                "expected type or fn"
            }));
        }
    }
    // A disabled family still reaches module registration. Earlier disabled
    // syntax takes precedence; the family otherwise outranks a core gap.
    if let Some(disabled) = p.disabled {
        if f.family_gap
            .as_ref()
            .is_none_or(|family| disabled.span.0 < family.span.0)
        {
            return Err(disabled);
        }
    }
    if f.family_gap.is_some() {
        return Ok(f);
    }
    p.deferred.map_or(Ok(f), Err)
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
        self.peek().span.error(DiagnosticCode::SyntaxError, why)
    }
    fn defer(&mut self, diagnostic: Diagnostic) {
        self.deferred.get_or_insert(diagnostic);
    }
    fn extension(&mut self) {
        self.disable_at(self.peek().span);
    }
    fn disable_at(&mut self, span: Span) {
        self.disabled.get_or_insert_with(|| {
            span.error(DiagnosticCode::UnsupportedExtension, "feature is disabled")
        });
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
    // Files and sessions share recovery rules. Only defer a gap to
    // lowering when it arose inside this body and independent checks can
    // still run. An earlier module-level gap stays with the parser.
    fn entry_body(
        &mut self,
        parameters: Vec<Name<'a>>,
        recovery: bool,
        interactive: bool,
    ) -> Result<Entry<'a>> {
        let before = self.deferred.is_some();
        self.type_uses.clear();
        self.recover_gaps = false;
        self.draw = None;
        let body = self.body(0, interactive)?;
        let gap = if !before && self.recover_gaps {
            self.deferred.take()
        } else {
            None
        };
        let end = if interactive {
            self.peek().span
        } else {
            self.tokens[self.pos - 1].span
        };
        Ok(Entry {
            end,
            recovery,
            draw: self.draw,
            recover_gaps: self.recover_gaps,
            gap,
            type_uses: std::mem::take(&mut self.type_uses),
            parameters,
            body,
        })
    }
    fn body(&mut self, depth: usize, interactive: bool) -> Result<Vec<Stmt<'a>>> {
        if depth >= 64 {
            return Err(self.peek().span.limit());
        }
        let mut statements = Vec::new();
        while if interactive {
            self.peek().kind != Kind::End
        } else {
            !self.take("}")
        } {
            let token = self.peek();
            if self.take("if") {
                self.recover_gaps = true;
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
                self.recover_gaps = true;
                self.expect("(")?;
                let name = self.name()?;
                self.expect("in")?;
                let domain = self.ty()?;
                self.expect(")")?;
                let body = self.block(depth + 1)?;
                statements.push(Stmt::For(token.span, name, domain, body));
            } else {
                if self.take("return") {
                    let result = if self.peek().raw == ";" {
                        None
                    } else {
                        Some(self.expr(0, 0)?)
                    };
                    statements.push(Stmt::Return(token.span, result));
                } else if interactive && self.is_expression() {
                    // An empty name is never a source identifier. Display an
                    // expression even when a user binding shadows print.
                    let expr = self.expr(0, 0)?;
                    statements.push(Stmt::Call(Name("", expr.span), vec![expr]));
                } else {
                    statements.push(self.stmt()?);
                }
                if !interactive || self.peek().kind != Kind::End {
                    self.expect(";")?;
                }
            }
        }
        Ok(statements)
    }
    fn block(&mut self, depth: usize) -> Result<Vec<Stmt<'a>>> {
        self.expect("{")?;
        self.body(depth, false)
    }

    fn stmt(&mut self) -> Result<Stmt<'a>> {
        let start = self.peek().span;
        if self.take("var") {
            return Err(start.error(
                DiagnosticCode::ObsoleteSyntax,
                "'var' was removed; use 'let mut'",
            ));
        }
        if self.take("let") {
            let mutable = self.take("mut");
            let name = self.name()?;
            if !self.take(":") {
                let message = if self.peek().raw == "="
                    && self.tokens.get(self.pos + 1).is_some_and(|token| {
                        token.kind == Kind::Word
                            && self
                                .tokens
                                .get(self.pos + 2)
                                .is_some_and(|next| next.raw == "(")
                    }) {
                    "constructor-style declarations were removed; write 'let name: Type = expression'"
                } else {
                    "bindings require an explicit declared type; write 'let name: Type = expression'"
                };
                return Err(self.peek().span.error(DiagnosticCode::MissingType, message));
            }
            let ty = self
                .ty()?
                .map_or(Annotation::Unsupported, Annotation::Scalar);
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
        let mut selectors = vec![];
        while matches!(self.peek().raw, "." | "[") {
            let at = self.peek().span;
            if self.take(".") {
                selectors.push(Selector::Field(self.name()?, at));
            } else {
                self.expect("[")?;
                let index = self.expr(0, 0)?;
                self.expect("]")?;
                selectors.push(Selector::Index(index, at));
            }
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
        let value = self.expr(0, 0)?;
        if selectors.is_empty() {
            Ok(Stmt::Set(name, op, value))
        } else {
            Ok(Stmt::Update(name, selectors, op, value))
        }
    }
    fn callee(&mut self) -> Result<Name<'a>> {
        let t = self.peek();
        if t.raw == "typeof" {
            self.pos += 1;
            return Ok(Name(t.raw, t.span));
        }
        if FixedInt::parse(t.raw).is_some()
            || matches!(
                t.raw,
                "int" | "rational" | "float" | "bool" | "char" | "string" | "base"
            )
        {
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
    // Keep entry names and byte spans so later passes can distinguish
    // record fields from positional array elements.
    fn aggregate(&mut self, depth: usize) -> Result<Node<'a>> {
        let mut values = vec![];
        let record = self.take("{");
        let close = if record {
            "}"
        } else {
            self.expect("[")?;
            "]"
        };
        if self.take(close) {
            return Ok(if record {
                Node::Record(vec![])
            } else {
                Node::Array(vec![])
            });
        }
        let mut entries = vec![];
        let mut first = HashMap::new();
        loop {
            let field = if record {
                let field = self.name()?;
                self.expect(":")?;
                Some(field)
            } else {
                None
            };
            let value = self.expr(0, depth + 1)?;
            if let Some(field) = field {
                if let Some(prior) = first.insert(field.0, field.1) {
                    self.defer(
                        field
                            .1
                            .error(
                                DiagnosticCode::DuplicateBinding,
                                format!("duplicate record entry '{}'", field.0),
                            )
                            .related(prior, "first entry"),
                    );
                }
                entries.push((field, value));
            } else {
                values.push(value);
            }
            if !self.take(",") {
                break;
            }
        }
        self.expect(close)?;
        Ok(if record {
            Node::Record(entries)
        } else {
            Node::Array(values)
        })
    }

    fn odds(&mut self, depth: usize) -> Result<()> {
        self.expect("odds")?;
        self.expect("{")?;
        while self.take("let") {
            self.name()?;
            if !self.take(":") {
                return Err(self.peek().span.error(
                    DiagnosticCode::MissingType,
                    "bindings require an explicit declared type; write 'let name: Type = expression'",
                ));
            }
            self.ty()?;
            self.expect("=")?;
            self.expr(0, depth + 1)?;
            self.expect(";")?;
        }
        self.expr(0, depth + 1)?;
        self.expect("}")
    }

    // Bound the actual tree as well as parser recursion. Deferred operators
    // still retain their children for name lookup, including skipped operands.
    fn expression(&self, start: Span, node: Node<'a>) -> Result<Expr<'a>> {
        let height = match &node {
            Node::Membership(_, value, _) => 1 + value.height,
            Node::Select(value, _, _) => 1 + value.height,
            Node::Record(entries) => {
                1 + entries
                    .iter()
                    .map(|(_, value)| value.height)
                    .max()
                    .unwrap_or(0)
            }
            Node::Array(args)
            | Node::Call(_, args)
            | Node::Apply(_, _, args)
            | Node::Unsupported(_, _, args)
            | Node::Logic { terms: args, .. } => {
                1 + args.iter().map(|arg| arg.height).max().unwrap_or(0)
            }
            _ => 1,
        };
        if height > 128 {
            return Err(start.limit());
        }
        Ok(Expr {
            height,
            node,
            span: Span(start.0, self.tokens[self.pos - 1].span.1),
        })
    }

    fn expr(&mut self, min: u8, depth: usize) -> Result<Expr<'a>> {
        use Op::*;
        let t = self.peek();
        if depth >= 64 {
            return Err(t.span.limit());
        }
        let mut draw = false;
        let node = match &t.kind {
            Kind::Float(value) => {
                self.pos += 1;
                Node::Lit(Value::Float(*value))
            }
            Kind::Char(c) => {
                self.pos += 1;
                Node::Lit(Value::Char(*c))
            }
            Kind::Integer => {
                let n = self.number()?;
                if self.peek().raw == "?" && t.span.1 == self.peek().span.0 {
                    self.pos += 1;
                    draw = true;
                    match self.single_draw_type()? {
                        Some(ty) => {
                            self.draw.get_or_insert(t.span);
                            self.recover_gaps = true;
                            Node::Draw(t.span, ty, Some(n))
                        }
                        None => Node::Unsupported(t.span, "counted draw", vec![]),
                    }
                } else {
                    Node::Lit(Value::Int(n))
                }
            }
            _ if self.take("?") => {
                draw = true;
                match self.single_draw_type()? {
                    Some(ty) => {
                        self.draw.get_or_insert(t.span);
                        self.recover_gaps = true;
                        Node::Draw(t.span, ty, None)
                    }
                    None => Node::Unsupported(t.span, "draw", vec![]),
                }
            }
            _ if matches!(t.raw, "[" | "{") => self.aggregate(depth)?,
            _ if t.raw == "odds" => {
                self.odds(depth)?;
                Node::Unsupported(t.span, "odds", vec![])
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
                // The grammar includes void among primitive receivers. Its
                // use as a value type is rejected by type resolution.
                let name = if t.raw == "void" && self.tokens[self.pos + 1].raw == "::" {
                    self.pos += 1;
                    Name(t.raw, t.span)
                } else {
                    self.callee()?
                };
                if !matches!(name.0, "base" | "typeof") && self.take("::") {
                    if !matches!(self.peek().raw, "min" | "max" | "size") {
                        return Err(self.syntax("expected min, max or size"));
                    }
                    self.recover_gaps = true;
                    let member = self.peek();
                    self.pos += 1;
                    Node::Metadata(name, Name(member.raw, member.span))
                } else if self.take("(") {
                    Node::Call(name, self.args(depth)?)
                } else if reserved(name.0) {
                    return Err(self.syntax("expected '('"));
                } else {
                    Node::Read(name)
                }
            }
        };
        let mut left = self.expression(t.span, node)?;
        if !draw {
            while matches!(self.peek().raw, "[" | ".") {
                let at = self.peek().span;
                if self.take(".") {
                    let field = self.name()?;
                    left = self.expression(t.span, Node::Select(Box::new(left), field, at))?;
                } else {
                    self.expect("[")?;
                    let index = self.expr(0, depth + 1)?;
                    self.expect("]")?;
                    left =
                        self.expression(t.span, Node::Apply(Op::Index, at, vec![left, index]))?;
                }
            }
        }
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
            self.recover_gaps = true;
            let node = match self.ty()? {
                Some(ty) => Node::Membership(span, Box::new(left), std::rc::Rc::new(ty)),
                None => Node::Unsupported(span, "membership", vec![left]),
            };
            left = self.expression(t.span, node)?;
        }
        if min == 0 && matches!(self.peek().raw, "&&" | "||") {
            let first = self.conjunction(left, depth)?;
            let mut terms = vec![first];
            let mut operators = vec![];
            while self.peek().raw == "||" {
                operators.push(self.peek().span);
                self.pos += 1;
                let next = self.expr(1, depth + 1)?;
                terms.push(self.conjunction(next, depth)?);
            }
            return self.logic(false, operators, terms);
        }
        Ok(left)
    }

    // Each level is a flat, left-to-right chain. Only parentheses and
    // nested expressions consume parser stack space.
    fn conjunction(&mut self, first: Expr<'a>, depth: usize) -> Result<Expr<'a>> {
        let mut terms = vec![first];
        let mut operators = vec![];
        while self.peek().raw == "&&" {
            operators.push(self.peek().span);
            self.pos += 1;
            terms.push(self.expr(1, depth + 1)?);
        }
        self.logic(true, operators, terms)
    }

    fn logic(
        &mut self,
        and: bool,
        operators: Vec<Span>,
        mut terms: Vec<Expr<'a>>,
    ) -> Result<Expr<'a>> {
        if operators.is_empty() {
            return Ok(terms.pop().unwrap());
        }
        self.recover_gaps = true;
        self.expression(
            terms[0].span,
            Node::Logic {
                and,
                operators,
                terms,
            },
        )
    }
}

#[cfg(test)]
mod function_tests {
    use super::*;

    #[test]
    fn type_and_family_declarations_use_is_instead_of_assignment() {
        let source = "type Count is int; family Number is Count | Other; fn main() {}";
        let tokens = crate::scan(source.as_bytes()).unwrap();
        let parsed = file(&tokens).unwrap();
        assert_eq!(parsed.decls.len(), 2);
        assert_eq!(parsed.families.len(), 1);
        assert_eq!(parsed.decls[1].family_members.as_ref().unwrap().len(), 2);

        for old in ["type Count = int;", "family Number = Count | Other;"] {
            let tokens = crate::scan(old.as_bytes()).unwrap();
            let error = match file(&tokens) {
                Ok(_) => panic!("accepted assignment-like declaration: {old}"),
                Err(error) => error,
            };
            assert_eq!(error.code, "SyntaxError", "{old}");
            assert_eq!(&old[error.span.0..error.span.1], "=", "{old}");
        }
    }

    #[test]
    fn declaration_predicates_retain_expressions_and_keyword_spans() {
        let source = "type Even is int where value % 2 == 0; type Pair is struct { a: int; b: int; } where { value.a < value.b }; fn main() {}";
        let tokens = crate::scan(source.as_bytes()).unwrap();
        let file = file(&tokens).unwrap();
        let (first, even) = file.decls[0].predicate.as_ref().unwrap();
        assert_eq!(&source[first.0..first.1], "where");
        assert_eq!(&source[even.span.0..even.span.1], "value % 2 == 0");
        assert!(matches!(&even.node, Node::Apply(Op::Eq, _, _)));
        let (second, pair) = file.decls[1].predicate.as_ref().unwrap();
        assert_eq!(&source[second.0..second.1], "where");
        assert_eq!(&source[pair.span.0..pair.span.1], "value.a < value.b");
        assert!(matches!(&pair.node, Node::Apply(Op::Lt, _, _)));
    }

    #[test]
    fn function_ast_keeps_typed_parameters_nested_calls_and_returns() {
        let source = "fn first(x: Later) -> int { if (true) { return second(first(x)); } for (i in int[1..2]) { first(i); return; } } type Later is int; fn second(y: Later) { return; } fn main() {}";
        let tokens = crate::scan(source.as_bytes()).unwrap();
        let file = file(&tokens).unwrap();
        assert_eq!(file.functions.len(), 3);
        let first = &file.functions[0];
        assert_eq!(first.name.0, "first");
        assert!(matches!(&first.result, ReturnType::Scalar(_)));
        assert_eq!(first.parameters[0].name.0, "x");
        assert!(first.parameters[0].ty.is_some());
        let body = &first.body.as_ref().unwrap().body;
        let Stmt::If(_, arms) = &body[0] else {
            panic!("missing conditional")
        };
        let Stmt::Return(
            _,
            Some(Expr {
                node: Node::Call(name, args),
                ..
            }),
        ) = &arms[0].body[0]
        else {
            panic!("missing return call")
        };
        assert_eq!(name.0, "second");
        assert_eq!(args.len(), 1);
        assert!(matches!(&args[0].node, Node::Call(Name("first", _), _)));
        let Stmt::For(_, _, _, loop_body) = &body[1] else {
            panic!("missing loop")
        };
        assert!(matches!(&loop_body[0], Stmt::Call(Name("first", _), _)));
        assert!(matches!(&loop_body[1], Stmt::Return(_, None)));
        assert!(matches!(&file.functions[1].result, ReturnType::Void));
        assert!(file.functions[2].body.is_none());
        assert_eq!(file.entries.len(), 1);
    }

    #[test]
    fn aggregates_keep_fields_variants_entries_selectors_and_byte_spans() {
        let source = "type Clock is struct { hour: int; name: string; }; // comment\ntype Status is enum { ok, failed, }; fn main() { let x: Clock = { hour: 7, name: \"é\" }; print(x.hour); print(Status.ok); }";
        let tokens = crate::scan(source.as_bytes()).unwrap();
        assert!(
            tokens
                .iter()
                .any(|token| token.kind == Kind::Trivia && token.raw == "// comment")
        );
        let file = file(&tokens).unwrap();
        assert_eq!(file.decls.len(), 2);
        let TypePart::Record(fields, _) = &file.decls[0].ty.0[0] else {
            panic!("record type lost")
        };
        assert_eq!(
            fields.iter().map(|f| f.name.0).collect::<Vec<_>>(),
            ["hour", "name"]
        );
        assert_eq!(
            fields[1].name.1,
            Span(
                source.find("name: string").unwrap(),
                source.find("name: string").unwrap() + 4
            )
        );
        let TypePart::Enum(variants, _, _) = &file.decls[1].ty.0[0] else {
            panic!("enum type lost")
        };
        assert_eq!(
            variants.iter().map(|v| v.0).collect::<Vec<_>>(),
            ["ok", "failed"]
        );
        let Stmt::Bind(_, _, _, literal) = &file.entries[0].body[0] else {
            panic!("literal lost")
        };
        let Node::Record(entries) = &literal.node else {
            panic!("entry names lost")
        };
        assert_eq!(
            entries[1].0.1,
            Span(
                source.find("name: \"é\"").unwrap(),
                source.find("name: \"é\"").unwrap() + 4
            )
        );
        for (statement, base, field) in [(1, "x", "hour"), (2, "Status", "ok")] {
            let Stmt::Call(_, args) = &file.entries[0].body[statement] else {
                panic!("call lost")
            };
            let Node::Select(value, member, dot) = &args[0].node else {
                panic!("selector lost")
            };
            assert_eq!(member.0, field);
            assert!(matches!(&value.node, Node::Read(Name(name, _)) if *name == base));
            let start = source.find(&format!("{base}.{field}")).unwrap() + base.len();
            assert_eq!(*dot, Span(start, start + 1));
        }
    }

    #[test]
    fn duplicate_aggregate_members_are_diagnosed() {
        for source in [
            "type R is struct { x: int; x: int; }; fn main() {}",
            "type E is enum { x, x }; fn main() {}",
            "fn main() { let r: struct { x: int; } = { x: 1, x: 2 }; }",
        ] {
            let tokens = crate::scan(source.as_bytes()).unwrap();
            assert_eq!(file(&tokens).err().unwrap().code, "DuplicateBinding");
        }
    }

    #[test]
    fn malformed_aggregate_delimiters_and_members_report_syntax_errors() {
        for source in [
            "type R is struct { x: int; fn main() {}",
            "type E is enum { ok, failed; fn main() {}",
            "fn main() { let x: struct { a: int; } = { a: 1; } ; }",
            "fn main() { let x: struct { a: int; } = { a: 1 }; print(x.); }",
        ] {
            let tokens = crate::scan(source.as_bytes()).unwrap();
            assert_eq!(file(&tokens).err().unwrap().code, "SyntaxError", "{source}");
        }
    }

    #[test]
    fn positional_literals_retain_their_elements() {
        let source = "fn main(){let xs:array<int>=[1,2];}";
        let tokens = crate::scan(source.as_bytes()).unwrap();
        let file = file(&tokens).unwrap();
        assert!(
            matches!(&file.entries[0].body[0], Stmt::Bind(_, _, _, Expr {node: Node::Array(elements), ..}) if elements.len() == 2)
        );
    }
}
