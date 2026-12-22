//! Parse type syntax before deciding whether this compiler can lower it.
//! A syntactically valid type can still make a main signature invalid.
use super::{Kind, Name, Parser, TypeExpr, other_scalar};
use crate::{BigInt, Diagnostic, Result, Span};

enum Form<'a> {
    Scalar(TypeExpr<'a>),
    Void(Span),
    Unsupported(Diagnostic),
}

enum Constraint {
    Bounds(bool, BigInt, BigInt),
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
                return Ok(Some(TypeExpr {
                    base: Name("void", span),
                    bounds: None,
                }));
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

    pub(super) fn membership_type(&mut self) -> Result<()> {
        self.type_expr(0)?;
        Ok(())
    }

    fn type_expr(&mut self, depth: usize) -> Result<Form<'a>> {
        let mut form = self.type_atom(depth)?;
        // All set operators are outside this subset. Validate every operand
        // without constructing a set AST or imposing an evaluation order.
        while matches!(self.peek().raw, "|" | "&" | "\\") {
            let op = self.peek();
            self.pos += 1;
            self.type_atom(depth)?;
            if !matches!(form, Form::Unsupported(_)) {
                form = Form::Unsupported(op.span.gap("set operation"));
            }
        }
        Ok(form)
    }

    fn type_atom(&mut self, depth: usize) -> Result<Form<'a>> {
        let t = self.peek();
        if depth >= 64 {
            return Err(t.span.limit());
        }
        let other = || Form::Unsupported(t.span.gap(t.raw));
        if self.take("(") {
            self.type_expr(depth + 1)?;
            self.expect(")")?;
            return Ok(other());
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
            Form::Scalar(TypeExpr { base, bounds: None })
        };
        if matches!(self.peek().raw, "[" | "(") {
            let start = self.peek().span.0;
            let constraint = self.constraint(depth)?;
            let span = Span(start, self.tokens[self.pos - 1].span.1);
            if let Form::Scalar(ty) = &mut form {
                match constraint {
                    Constraint::Bounds(len, lo, hi) => ty.bounds = Some((span, len, lo, hi)),
                    Constraint::Unsupported(gap) => form = Form::Unsupported(gap),
                }
            } else if matches!(form, Form::Void(_)) {
                form = Form::Scalar(TypeExpr {
                    base: Name("void", t.span),
                    bounds: None,
                });
            }
        }
        Ok(form)
    }

    fn constraint(&mut self, depth: usize) -> Result<Constraint> {
        let open = self.peek();
        self.pos += 1;
        let first = self.peek();
        let gap = || Constraint::Unsupported(open.span.gap("extended range"));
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
                if matches!(condition, Constraint::Bounds(..)) {
                    condition = match next {
                        Constraint::Unsupported(_) => next,
                        _ => Constraint::Unsupported(first.span.gap("multiple conditions")),
                    }
                }
            }
            self.expect("]")?;
            return Ok(condition);
        }
        let (bounds, is_span) = self.range(false)?;
        if is_span && self.take(")") {
            return Ok(gap());
        }
        if self.take("|") {
            loop {
                self.range(false)?;
                if !self.take("|") {
                    break;
                }
            }
            self.expect("]")?;
            return Ok(gap());
        }
        self.expect("]")?;
        Ok(match bounds {
            Some((lo, hi)) => Constraint::Bounds(false, lo, hi),
            None => gap(),
        })
    }

    fn condition(&mut self, depth: usize) -> Result<Constraint> {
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
                let (bounds, is_span) = self.range(value.kind != Kind::Integer)?;
                if !is_span && bounds.is_none() {
                    return Err(self.syntax("expected '..' after a fraction"));
                }
                if let ("len", Some((lo, hi))) = (key.raw, bounds) {
                    return Ok(Constraint::Bounds(true, lo, hi));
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
        Ok(Constraint::Unsupported(key.span.gap(key.raw)))
    }

    // A closed integer interval has payloads. Other well-formed alternatives
    // are consumed for syntax checking only. The flag distinguishes a span
    // (which can have an open end) from a singleton.
    fn range(&mut self, require_span: bool) -> Result<(Option<(BigInt, BigInt)>, bool)> {
        let has_lower = self.peek().raw != "..";
        let lo = if !has_lower {
            None
        } else {
            let n = self.constant()?;
            if self.peek().raw != ".." {
                if require_span {
                    return Err(self.syntax("expected '..'"));
                }
                return Ok((n.map(|v| (v.clone(), v)), false));
            }
            n
        };
        self.expect("..")?;
        let hi = if has_lower && matches!(self.peek().raw, "]" | ")" | "," | "|" | "step") {
            None
        } else {
            self.constant()?
        };
        if self.take("step") {
            self.number()?;
            return Ok((None, true));
        }
        Ok((lo.zip(hi), true))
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
