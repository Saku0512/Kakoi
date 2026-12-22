//! Parse type syntax before deciding whether this compiler can lower it.
//! A syntactically valid type can still make a main signature invalid.
use super::{Constraint, Kind, Name, Parser, SetOp, TypeExpr, TypePart, other_scalar};
use crate::{BigInt, Diagnostic, Result, Span};

enum Form<'a> {
    Scalar(TypeExpr<'a>),
    Void(Span),
    Unsupported(Diagnostic),
}

// A closed alternative with a non-integer literal still needs its base
// checked after alias resolution. Open and strided ranges remain deferred.
enum Range {
    Point(Option<BigInt>),
    Closed(Option<(BigInt, BigInt)>),
    Extended,
}
impl Range {
    fn bounds(self) -> Option<(BigInt, BigInt)> {
        match self {
            Self::Point(n) => n.map(|n| (n.clone(), n)),
            Self::Closed(bounds) => bounds,
            Self::Extended => None,
        }
    }
}

enum ParsedConstraint {
    NonInteger,
    Bounds(bool, Vec<(BigInt, BigInt)>),
    Unsupported(Diagnostic),
}

impl<'a> Parser<'a> {
    /// Consume the signature and opening brace before checking the function
    /// name. Preserve parameter names for recovery in an invalid entry.
    pub(super) fn signature(&mut self) -> Result<(Vec<Name<'a>>, bool)> {
        self.expect("(")?;
        let mut parameters = vec![];
        if !self.take(")") {
            loop {
                parameters.push(self.field(0)?);
                if !self.take(",") {
                    break;
                }
            }
            self.expect(")")?;
        }
        let returns_void = !self.take("->") || matches!(self.type_expr(0)?, Form::Void(_));
        self.expect("{")?;
        Ok((parameters, returns_void))
    }

    fn field(&mut self, depth: usize) -> Result<Name<'a>> {
        let name = self.name()?;
        self.expect(":")?;
        self.type_expr(depth)?;
        Ok(name)
    }

    pub(super) fn ty(&mut self) -> Result<Option<TypeExpr<'a>>> {
        let start = self.type_uses.len();
        let diagnostic = match self.type_expr(0)? {
            Form::Scalar(ty) => {
                // This name already travels with its checked annotation.
                self.type_uses.truncate(start);
                return Ok(Some(ty));
            }
            Form::Void(span) => {
                return Ok(Some(TypeExpr::atom(Name("void", span))));
            }
            Form::Unsupported(gap) => gap,
        };
        self.defer(diagnostic);
        Ok(None)
    }

    pub(super) fn draw_type(&mut self) -> Result<()> {
        self.type_atom(0)?;
        Ok(())
    }

    fn type_expr(&mut self, depth: usize) -> Result<Form<'a>> {
        let mut form = self.set_term(depth)?;
        while self.peek().raw == "|" {
            let span = self.peek().span;
            self.pos += 1;
            form = form.combine(self.set_term(depth)?, SetOp::Union, span);
        }
        Ok(form)
    }

    fn set_term(&mut self, depth: usize) -> Result<Form<'a>> {
        let mut form = self.type_atom(depth)?;
        loop {
            let op = match self.peek().raw {
                "&" => SetOp::Intersection,
                "\\" => SetOp::Difference,
                _ => return Ok(form),
            };
            let span = self.peek().span;
            self.pos += 1;
            form = form.combine(self.type_atom(depth)?, op, span);
        }
    }

    fn type_atom(&mut self, depth: usize) -> Result<Form<'a>> {
        let t = self.peek();
        if depth >= 64 {
            return Err(t.span.limit());
        }
        let other = || Form::Unsupported(t.span.gap(t.raw));
        if self.take("(") {
            let inner = self.type_expr(depth + 1)?;
            self.expect(")")?;
            return Ok(inner);
        }
        if self.take("struct") {
            self.expect("{")?;
            while !self.take("}") {
                self.field(depth + 1)?;
                self.expect(";")?;
            }
            return Ok(other());
        }
        if self.take("enum") {
            self.expect("{")?;
            loop {
                self.name()?;
                if self.take("@") {
                    self.expect("weight")?;
                    self.expect("(")?;
                    self.number()?;
                    self.expect(")")?;
                }
                if !self.take(",") || self.peek().raw == "}" {
                    break;
                }
            }
            self.expect("}")?;
            return Ok(other());
        }
        let mut form = if self.take("array") {
            self.expect("<")?;
            self.type_expr(depth + 1)?;
            self.expect(">")?;
            other()
        } else if other_scalar(t.raw) {
            self.pos += 1;
            other()
        } else if self.take("void") {
            Form::Void(t.span)
        } else {
            let base = if matches!(t.raw, "int" | "bool" | "string") {
                self.pos += 1;
                Name(t.raw, t.span)
            } else {
                let name = self.name()?;
                self.type_uses.push(name);
                name
            };
            Form::Scalar(TypeExpr::atom(base))
        };
        if matches!(self.peek().raw, "[" | "(") {
            let start = self.peek().span.0;
            let constraint = self.constraint(depth)?;
            let span = Span(start, self.tokens[self.pos - 1].span.1);
            if let Form::Scalar(ty) = &mut form {
                let TypePart::Atom(_, slot) = &mut ty.0[0] else {
                    unreachable!()
                };
                *slot = Some(match constraint {
                    ParsedConstraint::Bounds(length, ranges) => Constraint::Bounds {
                        span,
                        length,
                        ranges,
                    },
                    ParsedConstraint::NonInteger => Constraint::NonInteger(span),
                    ParsedConstraint::Unsupported(gap) => return Ok(Form::Unsupported(gap)),
                });
            } else if matches!(form, Form::Void(_)) {
                form = Form::Scalar(TypeExpr::atom(Name("void", t.span)));
            }
        }
        Ok(form)
    }

    fn constraint(&mut self, depth: usize) -> Result<ParsedConstraint> {
        let open = self.peek();
        self.pos += 1;
        let first = self.peek();
        let gap = || ParsedConstraint::Unsupported(open.span.gap("extended range"));
        if open.raw == "(" {
            self.range(true)?;
            if !self.take("]") {
                self.expect(")")?
            }
            return Ok(gap());
        }
        if first.kind == Kind::Word && !matches!(first.raw, "true" | "false") {
            let mut condition = self.condition(depth)?;
            while self.take(",") {
                let next = self.condition(depth)?;
                if matches!(condition, ParsedConstraint::Bounds(..)) {
                    condition = match next {
                        ParsedConstraint::Unsupported(_) => next,
                        _ => ParsedConstraint::Unsupported(first.span.gap("multiple conditions")),
                    }
                }
            }
            self.expect("]")?;
            return Ok(condition);
        }
        let mut ranges = vec![];
        let first_pos = self.pos;
        let mut extended = false;
        let mut non_integer = false;
        loop {
            let first = self.pos == first_pos;
            let range = self.range(false)?;
            if first && !matches!(range, Range::Point(_)) && self.take(")") {
                return Ok(gap());
            }
            match range {
                Range::Extended => extended = true,
                other => match other.bounds() {
                    Some(pair) => ranges.push(pair),
                    None => non_integer = true,
                },
            }
            if !self.take("|") {
                break;
            }
        }
        self.expect("]")?;
        Ok(if non_integer {
            ParsedConstraint::NonInteger
        } else if extended {
            gap()
        } else {
            ParsedConstraint::Bounds(false, ranges)
        })
    }

    fn condition(&mut self, depth: usize) -> Result<ParsedConstraint> {
        let key = self.peek();
        if !matches!(
            key.raw,
            "len"
                | "bytes"
                | "chars"
                | "pattern"
                | "prefix"
                | "suffix"
                | "contains"
                | "lex"
                | "unique"
                | "sorted"
        ) {
            return Err(self.syntax("expected a constraint name or a constant"));
        }
        self.pos += 1;
        self.expect(":")?;
        let value = self.peek();
        match key.raw {
            "len" | "bytes" => {
                let range = self.range(value.kind != Kind::Integer)?;
                if matches!(range, Range::Point(None)) {
                    return Err(self.syntax("expected '..' after a fraction"));
                }
                if let ("len", Some((lo, hi))) = (key.raw, range.bounds()) {
                    return Ok(ParsedConstraint::Bounds(true, vec![(lo, hi)]));
                }
            }
            "chars" => {
                self.type_expr(depth + 1)?;
            }
            "lex" => {
                self.range(true)?;
            }
            "pattern" if value.kind == Kind::Pattern => self.pos += 1,
            "prefix" | "suffix" | "contains" if matches!(value.kind, Kind::Text(_)) => {
                self.pos += 1
            }
            "unique" if matches!(value.raw, "true" | "false") => self.pos += 1,
            "sorted" if matches!(value.raw, "asc" | "desc") => self.pos += 1,
            _ => return Err(self.syntax(&format!("invalid {} constraint value", key.raw))),
        }
        Ok(ParsedConstraint::Unsupported(key.span.gap(key.raw)))
    }

    fn range(&mut self, require_span: bool) -> Result<Range> {
        let has_lower = self.peek().raw != "..";
        let lo = if !has_lower {
            None
        } else {
            let n = self.constant()?;
            if self.peek().raw != ".." {
                if require_span {
                    return Err(self.syntax("expected '..'"));
                }
                return Ok(Range::Point(n));
            }
            n
        };
        self.expect("..")?;
        let omitted = has_lower && matches!(self.peek().raw, "]" | ")" | "," | "|" | "step");
        let hi = if omitted { None } else { self.constant()? };
        if self.take("step") {
            self.number()?;
            return Ok(Range::Extended);
        }
        Ok(if !has_lower || omitted {
            Range::Extended
        } else {
            Range::Closed(lo.zip(hi))
        })
    }

    pub(super) fn constant(&mut self) -> Result<Option<BigInt>> {
        let negative = self.take("-");
        let t = self.peek();
        if t.kind == Kind::Integer {
            let n = self.number()?;
            if self.take("/") {
                self.number()?;
                return Ok(None);
            }
            return Ok(Some(if negative { -n } else { n }));
        }
        if t.kind == Kind::Float
            || !negative
                && (matches!(t.kind, Kind::Char | Kind::Text(_))
                    || matches!(t.raw, "true" | "false"))
        {
            self.pos += 1;
            return Ok(None);
        }
        Err(self.syntax("expected a constant"))
    }
}

impl Form<'_> {
    fn combine(self, other: Self, op: SetOp, span: Span) -> Self {
        let scalar = |part| match part {
            Self::Scalar(ty) => ty,
            Self::Void(at) => TypeExpr::atom(Name("void", at)),
            Self::Unsupported(_) => unreachable!(),
        };
        match (self, other) {
            (Self::Unsupported(d), _) | (_, Self::Unsupported(d)) => Self::Unsupported(d),
            (left, right) => {
                let mut expr = scalar(left);
                expr.0.extend(scalar(right).0);
                expr.0.push(TypePart::Combine(op, span));
                Self::Scalar(expr)
            }
        }
    }
}
