use super::*;

impl<'a> Checker<'a> {
    pub(super) fn contextual(
        &mut self,
        expr: &Expr<'a>,
        expected: Option<&Domain<'a>>,
    ) -> Option<Candidate<'a>> {
        match &expr.node {
            Node::Array(elements) => self.array_literal(expr.span, elements, expected),
            Node::Record(_) => self.record_literal(expr, expected.filter(|d| d.fields.is_some())),
            _ => self.expr(expr),
        }
    }

    pub(super) fn array_literal(
        &mut self,
        at: Span,
        elements: &[Expr<'a>],
        expected: Option<&Domain<'a>>,
    ) -> Option<Candidate<'a>> {
        let context = expected.and_then(|d| d.element.as_deref());
        let mut inferred = None;
        let mut regs = Vec::with_capacity(elements.len());
        let mut knowledge = Knowledge::Constant;
        for expr in elements {
            let Some(value) = self.contextual(expr, context) else {
                continue;
            };
            if context.is_none() {
                let Some(actual) = self.infer(value) else {
                    continue;
                };
                if let Some(previous) = &inferred {
                    if !actual.same_component(previous) {
                        self.errors.push(expr.span.error(
                            DiagnosticCode::WrongType,
                            "array elements have different types",
                        ));
                        continue;
                    }
                } else {
                    inferred = Some(actual);
                }
            }
            let element = context.or(inferred.as_ref())?;
            let result = self.write(Name("array element", expr.span), element, value);
            let Some(checked) = record(&mut self.errors, result) else {
                continue;
            };
            regs.push(checked.id);
            knowledge = knowledge.max(checked.knowledge);
        }
        if regs.len() != elements.len() {
            return None;
        }
        let Some(element) = context.cloned().or(inferred) else {
            self.errors.push(at.error(
                DiagnosticCode::WrongType,
                "an empty array needs an element type",
            ));
            return None;
        };
        let domain = expected
            .filter(|d| d.element.is_some())
            .cloned()
            .unwrap_or_else(|| Domain::array(element));
        let Type::Array(ty) = domain.ty else {
            unreachable!()
        };
        let fact = Value::Array(ty, regs.iter().map(|&id| self.fact(id).clone()).collect());
        let result = self.push(at, Inst::Array { ty, elements: regs }, Some(fact));
        let id = record(&mut self.errors, result)?;
        let name = domain.name;
        self.aggregate_domains.insert(id, domain);
        Some(Candidate {
            id,
            name,
            pending: false,
            knowledge,
        })
    }

    pub(super) fn index(
        &mut self,
        site: Span,
        at: Span,
        args: &[Expr<'a>],
    ) -> Option<Candidate<'a>> {
        let receiver = self.expr(&args[0]);
        let index = self.expr(&args[1]);
        let (receiver, index) = receiver.zip(index)?;
        let domain = self.infer(receiver)?;
        if domain.ty == Type::String {
            return self.unsupported(at, "string indexing");
        }
        let Some(element) = domain.element.as_ref() else {
            self.errors.push(at.error(
                DiagnosticCode::InvalidOperation,
                "indexing requires an array",
            ));
            return None;
        };
        if self.fact(index.id).ty() != Type::Int || index.name.is_some() {
            self.errors.push(args[1].span.error(
                DiagnosticCode::WrongType,
                "an array index must be an unnamed integer",
            ));
            return None;
        }
        self.index_elements.insert(site, element.clone());
        let knowledge = receiver.knowledge.max(index.knowledge);
        let fact = Op::Index.eval(&[self.fact(receiver.id), self.fact(index.id)]);
        let known_length = receiver.knowledge == Knowledge::Constant
            || matches!(self.program.0[receiver.id].inst, Inst::Array { .. })
                && receiver.knowledge != Knowledge::TypeOnly;
        let negative = matches!(self.fact(index.id), Value::Int(n) if n < &BigInt::ZERO);
        let known_path = !self.symbolic && !self.skipped && knowledge != Knowledge::TypeOnly;
        if fact.is_err()
            && (known_path || index.knowledge == Knowledge::Constant && (known_length || negative))
        {
            self.errors.push(
                at.error(
                    DiagnosticCode::ConstraintViolation,
                    "array index is out of bounds",
                )
                .in_flow(known_path && knowledge == Knowledge::Flow),
            );
            return None;
        }
        let selected = fact.unwrap_or_else(|_| Self::placeholder(element));
        let result = self.push(
            at,
            Inst::Apply(Op::Index, vec![receiver.id, index.id]),
            Some(selected),
        );
        let id = record(&mut self.errors, result)?;
        if element.fields.is_some() || element.element.is_some() {
            self.aggregate_domains.insert(id, element.as_ref().clone());
        }
        Some(Candidate {
            id,
            name: element.name,
            pending: false,
            knowledge,
        })
    }
}
