use super::*;

impl<'a> Domain<'a> {
    pub(super) fn infer_element(inferred: &mut Option<Self>, mut next: Self) -> bool {
        if next.ty == Type::Int && next.name.is_none() {
            let width = match inferred {
                Some(previous) if previous.ty == Type::Int && previous.name.is_none() => {
                    next.width.filter(|width| Some(*width) == previous.width)
                }
                Some(_) => return false,
                None => next.width,
            };
            next = Self::plain(Type::Int, width);
        } else if inferred
            .as_ref()
            .is_some_and(|previous| !previous.same_component(&next))
        {
            return false;
        }
        *inferred = Some(next);
        true
    }

    pub(super) fn comparison_compatible(&self, other: &Self, ordered: bool) -> bool {
        if self.name.zip(other.name).is_some_and(|(a, b)| a != b) {
            return false;
        }
        if let Some((a, b)) = self.element.as_ref().zip(other.element.as_ref()) {
            return a.comparison_compatible(b, ordered);
        }
        if let Some((a, b)) = self.fields.as_ref().zip(other.fields.as_ref()) {
            return !ordered
                && a.len() == b.len()
                && a.iter()
                    .zip(b.iter())
                    .all(|((x, a), (y, b))| x == y && a.comparison_compatible(b, false));
        }
        self.ty == other.ty && !(ordered && matches!(self.ty, Type::Enum(_)))
    }

    pub(super) fn session_type(&self, source: &str) -> Option<String> {
        if let Some(name) = self.name {
            return Some(name.to_owned());
        }
        if let Some(at) = self.annotation {
            return source.get(at.0..at.1).map(str::to_owned);
        }
        Some(match self.ty {
            Type::Array(_) => format!("array<{}>", self.element.as_ref()?.session_type(source)?),
            Type::Record(_) => {
                let mut ty = String::from("struct{");
                for (name, field) in self.fields.as_ref()?.iter() {
                    ty.push_str(name);
                    ty.push(':');
                    ty.push_str(&field.session_type(source)?);
                    ty.push(';');
                }
                ty.push('}');
                ty
            }
            Type::Int => match self.width {
                Some(FixedInt::Signed(bits)) => format!("i{bits}"),
                Some(FixedInt::Unsigned(bits)) => format!("u{bits}"),
                None => "int".into(),
            },
            Type::Float => "float".into(),
            Type::Rational => "rational".into(),
            Type::Bool => "bool".into(),
            Type::String => "string".into(),
            Type::Char => "char".into(),
            Type::Enum(_) => return None,
        })
    }
}

impl<'a> Checker<'a> {
    // Saved REPL values are already finalized. Rebuild their current KIR
    // layouts without evaluating the original expressions or replaying writes.
    pub(super) fn restore_aggregate(
        &mut self,
        at: Span,
        value: &Value,
        domain: &Domain<'a>,
    ) -> Result<Reg> {
        self.budget.charge_domain(1, at)?;
        let (inst, fact) = match (value, domain.ty) {
            (Value::Array(_, items), Type::Array(ty)) => {
                let element = domain.element.as_ref().ok_or_else(|| {
                    at.error(DiagnosticCode::InternalError, "missing saved element type")
                })?;
                let elements = items
                    .iter()
                    .map(|v| self.restore_aggregate(at, v, element))
                    .collect::<Result<Vec<_>>>()?;
                let fact = Value::Array(
                    ty,
                    elements.iter().map(|&id| self.fact(id).clone()).collect(),
                );
                (Inst::Array { ty, elements }, fact)
            }
            (Value::Record(_, values), Type::Record(owner)) => {
                let fields = domain
                    .fields
                    .as_ref()
                    .filter(|f| f.len() == values.len())
                    .ok_or_else(|| {
                        at.error(DiagnosticCode::InternalError, "invalid saved record layout")
                    })?;
                let regs = fields
                    .iter()
                    .zip(values.iter())
                    .map(|((_, d), v)| self.restore_aggregate(at, v, d))
                    .collect::<Result<Vec<_>>>()?;
                let fact = Value::Record(
                    owner,
                    regs.iter().map(|&id| self.fact(id).clone()).collect(),
                );
                (
                    Inst::Record {
                        owner,
                        fields: regs,
                        layout: fields.iter().map(|(_, d)| d.ty).collect(),
                    },
                    fact,
                )
            }
            _ => return self.constant(at, value.clone()),
        };
        let id = self.push(at, inst, Some(fact))?;
        self.aggregate_domains.insert(id, domain.clone());
        Ok(id)
    }

    pub(super) fn contextual(
        &mut self,
        expr: &Expr<'a>,
        expected: Option<&Domain<'a>>,
    ) -> Option<Candidate<'a>> {
        match &expr.node {
            Node::Lit(value @ Value::Array(..))
                if expected.is_some_and(|d| d.element.is_some()) =>
            {
                let domain = expected?;
                let result = self.restore_aggregate(expr.span, value, domain);
                let id = record(&mut self.errors, result)?;
                Some(Candidate {
                    id,
                    width: None,
                    name: domain.name,
                    knowledge: Knowledge::Constant,
                    pending: false,
                })
            }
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
                if !Domain::infer_element(&mut inferred, actual) {
                    self.errors.push(expr.span.error(
                        DiagnosticCode::WrongType,
                        "array elements have different types",
                    ));
                    continue;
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
            width: None,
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
            width: element.width,
            name: element.name,
            pending: false,
            knowledge,
        })
    }
}
