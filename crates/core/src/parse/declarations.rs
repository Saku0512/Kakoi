//! Recognize the complete declaration before reporting a feature gap.
use super::{Correction, Decl, Expr, Node, Parser};
use crate::{Result, Span};
use std::rc::Rc;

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
        let correction = if self.take("=>") {
            self.short_policy()?
        } else {
            let open = self.peek();
            if self.take("{") {
                self.defer(open.span.gap("directional policy"));
                self.branch()?;
                if self.peek().raw != "}" {
                    self.branch()?;
                }
                self.expect("}")?;
            }
            None
        };
        self.attributes()?;
        self.expect(";")?;
        self.declaration_uses = false;
        let mut dependencies = self.type_uses.split_off(start);
        dependencies.drain(predicate_start - start..predicate_end - start);
        Ok(ty.map(|ty| Decl {
            name,
            ty,
            dependencies,
            predicate,
            correction,
        }))
    }

    pub(super) fn family_decl(&mut self) -> Result<super::Name<'a>> {
        self.expect("family")?;
        let name = self.name()?;
        self.expect("is")?;
        self.name()?;
        self.expect("|")?;
        self.name()?;
        while self.take("|") {
            self.name()?;
        }
        self.predicate()?;
        self.attributes()?;
        self.expect(";")?;
        Ok(name)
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

    fn short_policy(&mut self) -> Result<Option<(Correction, Span)>> {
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
            "random" | "respawn" => {
                self.defer(action.span.gap("boundary policy"));
                None
            }
            _ => return Err(self.syntax("expected a boundary policy")),
        };
        self.pos += 1;
        if action.raw == "respawn" {
            self.expect("(")?;
            self.constant()?;
            self.expect(")")?;
        }
        Ok(correction.map(|kind| (kind, action.span)))
    }

    fn branch(&mut self) -> Result<()> {
        if !self.take("underflow") && !self.take("overflow") {
            return Err(self.syntax("expected underflow or overflow"));
        }
        self.expect("=>")?;
        // Only a complete, unparenthesized action selects a contextual
        // built-in. In a longer expression these spellings are ordinary IDs.
        let start = self.pos;
        let action = self.peek();
        let expr = self.expr(0, 0)?;
        match (action.raw, expr.node) {
            ("die", Node::Read(_)) => self.disable_at(action.span),
            ("evolve", Node::Call(_, _)) => {
                self.disable_at(action.span);
                self.pos = start + 2;
                self.name()?;
                self.expect(")")?;
            }
            ("respawn", Node::Call(_, _)) => {
                self.pos = start + 2;
                self.constant()?;
                self.expect(")")?;
            }
            _ => {}
        }
        self.expect(";")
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
