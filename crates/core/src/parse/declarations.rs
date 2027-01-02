//! Recognize the complete declaration before reporting a feature gap.
use super::{BoundaryAction, BoundaryPolicy, Correction, Decl, Expr, Node, Parser, Value};
use crate::{DiagnosticCode, Result, Span, lex::Kind};
use std::rc::Rc;

type ParsedPolicy<'a> = (Option<(Correction, Span)>, Option<BoundaryPolicy<'a>>);

impl<'a> Parser<'a> {
    pub(super) fn type_decl(&mut self) -> Result<Option<Decl<'a>>> {
        let name = self.name()?;
        self.expect("is")?;
        let start = self.type_uses.len();
        self.declaration_uses = true;
        let ty = self.declared_type()?;
        let predicate_start = self.type_uses.len();
        let predicate = self.predicate()?;
        let predicate_end = self.type_uses.len();
        let (correction, policy) = if self.take("=>") {
            self.short_policy()?
        } else if self.take("{") {
            let mut policy = BoundaryPolicy::default();
            self.branch(&mut policy)?;
            if self.peek().raw != "}" {
                self.branch(&mut policy)?;
            }
            self.expect("}")?;
            (None, Some(policy))
        } else {
            (None, None)
        };
        self.attributes()?;
        self.expect(";")?;
        self.declaration_uses = false;
        let mut dependencies = self.type_uses.split_off(start);
        dependencies.drain(predicate_start - start..predicate_end - start);
        Ok(ty.map(|ty| Decl {
            name,
            ty,
            family_members: None,
            dependencies,
            predicate,
            correction,
            policy,
        }))
    }

    pub(super) fn family_decl(&mut self) -> Result<Decl<'a>> {
        self.expect("family")?;
        let name = self.name()?;
        self.expect("is")?;
        let mut members = vec![self.name()?];
        self.expect("|")?;
        members.push(self.name()?);
        while self.take("|") {
            members.push(self.name()?);
        }
        let predicate = self.predicate()?;
        self.attributes()?;
        self.expect(";")?;
        let mut ty = super::TypeExpr::atom(members[0]);
        for member in members.iter().skip(1) {
            ty.0.extend(super::TypeExpr::atom(*member).0);
            ty.0.push(super::TypePart::Combine(super::SetOp::Union, member.1));
        }
        Ok(Decl {
            name,
            ty,
            dependencies: members.clone(),
            family_members: Some(members),
            predicate,
            correction: None,
            policy: None,
        })
    }

    fn predicate(&mut self) -> Result<Option<(Span, Rc<Expr<'a>>)>> {
        let token = self.peek();
        if self.take("where") {
            let braced = self.take("{");
            let expression = self.expr(0, 0)?;
            if braced {
                self.expect("}")?;
            }
            return Ok(Some((token.span, Rc::new(expression))));
        }
        Ok(None)
    }

    fn short_policy(&mut self) -> Result<ParsedPolicy<'a>> {
        let action = self.peek();
        let correction = match action.raw {
            "wrap" => Some(Correction::Wrap),
            "clamp" => Some(Correction::Clamp),
            "bounce" => Some(Correction::Bounce),
            "strict" => None,
            "die" => {
                self.extension();
                None
            }
            "random" => {
                self.pos += 1;
                return Ok((
                    None,
                    Some(BoundaryPolicy {
                        fallback: Some((BoundaryAction::Random, action.span)),
                        ..BoundaryPolicy::default()
                    }),
                ));
            }
            "respawn" => {
                self.pos += 1;
                self.expect("(")?;
                let value = self.reset_constant()?;
                self.expect(")")?;
                return Ok((
                    None,
                    Some(BoundaryPolicy {
                        fallback: Some((BoundaryAction::Respawn(value), action.span)),
                        ..BoundaryPolicy::default()
                    }),
                ));
            }
            _ => return Err(self.syntax("expected a boundary policy")),
        };
        self.pos += 1;
        Ok((correction.map(|kind| (kind, action.span)), None))
    }

    fn branch(&mut self, policy: &mut BoundaryPolicy<'a>) -> Result<()> {
        let direction = self.peek();
        let underflow = if self.take("underflow") {
            true
        } else if self.take("overflow") {
            false
        } else {
            return Err(self.syntax("expected underflow or overflow"));
        };
        self.expect("=>")?;
        let action = self.peek();
        let value = match action.raw {
            "strict" if self.tokens[self.pos + 1].raw == ";" => {
                self.pos += 1;
                BoundaryAction::Strict
            }
            "random" if self.tokens[self.pos + 1].raw == ";" => {
                self.defer(action.span.gap("boundary policy"));
                self.pos += 1;
                BoundaryAction::Strict
            }
            "wrap" | "clamp" | "bounce" if self.tokens[self.pos + 1].raw == ";" => {
                self.pos += 1;
                BoundaryAction::Builtin(match action.raw {
                    "wrap" => Correction::Wrap,
                    "clamp" => Correction::Clamp,
                    _ => Correction::Bounce,
                })
            }
            "respawn" if self.standalone_action_call() => {
                self.pos += 2;
                let replacement = self.reset_constant()?;
                self.expect(")")?;
                BoundaryAction::Respawn(replacement)
            }
            "die" if self.tokens[self.pos + 1].raw == ";" => {
                self.disable_at(action.span);
                self.pos += 1;
                BoundaryAction::Custom(Rc::new(Expr {
                    height: 1,
                    node: super::Node::Read(super::Name("die", action.span)),
                    span: action.span,
                }))
            }
            "evolve" if self.standalone_action_call() => {
                self.pos += 1;
                self.expect("(")?;
                let target = self.name()?;
                self.expect(")")?;
                BoundaryAction::Evolve(target)
            }
            _ => BoundaryAction::Custom(Rc::new(self.expr(0, 0)?)),
        };
        self.expect(";")?;
        let slot = if underflow {
            &mut policy.underflow
        } else {
            &mut policy.overflow
        };
        if slot.is_some() {
            self.defer(direction.span.error(
                DiagnosticCode::InvalidPolicy,
                format!("duplicate {} action", direction.raw),
            ));
        } else {
            *slot = Some((value, action.span));
        }
        Ok(())
    }

    fn standalone_action_call(&self) -> bool {
        if self
            .tokens
            .get(self.pos + 1)
            .is_none_or(|token| token.raw != "(")
        {
            return false;
        }
        let mut depth = 0;
        for (index, token) in self.tokens.iter().enumerate().skip(self.pos + 1) {
            match token.raw {
                "(" => depth += 1,
                ")" => {
                    depth -= 1;
                    if depth == 0 {
                        return self
                            .tokens
                            .get(index + 1)
                            .is_some_and(|next| next.raw == ";");
                    }
                }
                _ => {}
            }
        }
        false
    }

    fn reset_constant(&mut self) -> Result<Rc<Expr<'a>>> {
        let start = self.peek().span;
        let negative = self.take("-");
        let token = self.peek();
        let value = match &token.kind {
            Kind::Integer => {
                let mut numerator = self.number()?;
                if negative {
                    numerator = -numerator;
                }
                if self.take("/") {
                    let denominator_at = self.peek().span;
                    let denominator = self.number()?;
                    if denominator == crate::BigInt::ZERO {
                        self.defer(denominator_at.error(
                            DiagnosticCode::InvalidDeclaration,
                            "fraction denominator must be nonzero",
                        ));
                        Value::Rational(crate::Rational::from_integer(crate::BigInt::ZERO))
                    } else {
                        Value::Rational(crate::Rational::new(numerator, denominator))
                    }
                } else {
                    Value::Int(numerator)
                }
            }
            Kind::Float(number) => {
                let number = *number;
                self.pos += 1;
                Value::Float(if negative {
                    crate::Binary64::new(-number.get())
                } else {
                    number
                })
            }
            Kind::Char(value) if !negative => {
                let value = *value;
                self.pos += 1;
                Value::Char(value)
            }
            Kind::Text(value) if !negative => {
                let value = value.as_str().into();
                self.pos += 1;
                Value::String(value)
            }
            _ if !negative && matches!(token.raw, "true" | "false") => {
                let value = token.raw == "true";
                self.pos += 1;
                Value::Bool(value)
            }
            _ if token.raw == ")" => return Err(self.syntax("expected a reset constant")),
            _ => {
                return Err(start.error(
                    DiagnosticCode::InvalidPolicy,
                    "respawn requires a literal reset constant",
                ));
            }
        };
        if self.peek().raw != ")" {
            return Err(start.error(
                DiagnosticCode::InvalidPolicy,
                "respawn requires a literal reset constant",
            ));
        }
        Ok(Rc::new(Expr {
            height: 1,
            node: Node::Lit(value),
            span: Span(start.0, self.tokens[self.pos - 1].span.1),
        }))
    }

    fn attributes(&mut self) -> Result<()> {
        while self.peek().raw == "@" {
            self.extension();
            self.pos += 1;
            if self.take("immortal") {
                continue;
            }
            let expires = self.take("expires");
            if !expires && !self.take("uses") && !self.take("writes") {
                return Err(self.syntax("expected a lifetime attribute"));
            }
            self.expect("(")?;
            let count = self.peek();
            self.number()?;
            if expires
                && (self.peek().span.0 != count.span.1 || !(self.take("s") || self.take("min")))
            {
                return Err(self.syntax("expected an adjacent duration unit"));
            }
            self.expect(")")?;
        }
        Ok(())
    }
}
