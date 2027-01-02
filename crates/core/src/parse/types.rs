//! Parse type syntax before deciding whether this compiler can lower it.
//! A syntactically valid type can still make a main signature invalid.
use super::{
    ArrayOrder, ArrayRule, CharExpr, CharPart, Constraint, FloatRange, IntegerRange, Kind, Name,
    Parameter, Parser, RationalRange, ReturnType, SetOp, TextRule, Type, TypeExpr, TypePart,
};
use crate::{BigInt, Diagnostic, DiagnosticCode, Result, Span, ir::scalar_rank};
use std::{
    collections::{BTreeMap, HashMap},
    rc::Rc,
};

enum Form<'a> {
    Scalar(TypeExpr<'a>),
    Void(Span),
    Unsupported(Diagnostic),
}

// Preserve the supplied endpoints' type even when the range cannot be
// lowered. The destination may be a forward reference or a refinement.
enum Range {
    Point(Option<(Type, crate::Rational)>),
    Closed(Option<(Type, crate::Rational, crate::Rational)>),
    Float(FloatRange),
    Extended {
        base: Option<Type>,
        negative: bool,
        unbounded: bool,
        rational: Option<RationalRange>,
        integer: Option<IntegerRange>,
    },
    InvalidStep(Span),
}
impl Range {
    fn rational(&self) -> Option<RationalRange> {
        let (lo, hi) = match self {
            Self::Point(Some((Type::Int | Type::Rational, p))) => (p, p),
            Self::Closed(Some((Type::Int | Type::Rational, lo, hi))) => (lo, hi),
            Self::Extended { rational, .. } => return rational.clone(),
            Self::Float(_) => return None,
            _ => return None,
        };
        Some(RationalRange {
            lo: Some(lo.clone()),
            hi: Some(hi.clone()),
            include_lo: true,
            include_hi: true,
        })
    }
    fn bounds(self) -> Option<(Type, crate::Rational, crate::Rational)> {
        match self {
            Self::Point(n) => n.map(|(base, n)| (base, n.clone(), n)),
            Self::Closed(bounds) => bounds,
            Self::Extended { .. } | Self::InvalidStep(_) => None,
            Self::Float(_) => None,
        }
    }

    fn float(&self) -> Option<FloatRange> {
        match self {
            Self::Float(range) => Some(*range),
            _ => None,
        }
    }

    fn integer(&self) -> Option<IntegerRange> {
        let (lo, hi) = match self {
            Self::Point(Some((Type::Int | Type::Char, point))) => (point, point),
            Self::Closed(Some((Type::Int | Type::Char, lo, hi))) => (lo, hi),
            Self::Extended { integer, .. } => return integer.clone(),
            _ => return None,
        };
        Some(IntegerRange {
            lo: Some(lo.to_integer()),
            hi: Some(hi.to_integer()),
            include_lo: true,
            include_hi: true,
            step: None,
        })
    }
}

const STEP_ERROR: &str =
    "step requires an integer range, an included lower bound and a positive stride";

enum Condition {
    ExtendedCount,
    Rule(TextRule),
    Invalid(Option<Span>, &'static str),
    Unsupported,
}

enum ParsedConstraint {
    Extended(Type, Span, bool, Option<Vec<RationalRange>>),
    Rational(Vec<RationalRange>),
    Float(Vec<FloatRange>),
    Integer(Type, Vec<IntegerRange>),
    Invalid(Option<Span>, &'static str),
    Other,
    Text(Vec<Rc<TextRule>>),
    Bounds(Type, Vec<(BigInt, BigInt)>),
    Unsupported(Diagnostic),
}

fn array_constraint(constraint: Constraint) -> Constraint {
    let Constraint::Text(span, rules) = constraint else {
        return constraint;
    };
    let rules = rules
        .iter()
        .map(|rule| match rule.as_ref() {
            TextRule::Len(lo, hi) => Some(ArrayRule::Len(lo.clone(), hi.clone())),
            TextRule::Unique(value) => Some(ArrayRule::Unique(*value)),
            TextRule::Sorted(order) => Some(ArrayRule::Sorted(*order)),
            _ => None,
        })
        .collect::<Option<Vec<_>>>();
    rules.map_or_else(
        || Constraint::Invalid(span, "only len, unique and sorted apply to arrays"),
        |rules| Constraint::Array(span, rules),
    )
}

impl<'a> Parser<'a> {
    /// Consume the signature and opening brace before checking the function
    /// name. Preserve parameter names for recovery in an invalid entry.
    pub(super) fn signature(&mut self) -> Result<(Vec<Parameter<'a>>, ReturnType<'a>)> {
        self.expect("(")?;
        let mut parameters = vec![];
        if !self.take(")") {
            loop {
                let name = self.name()?;
                self.expect(":")?;
                let ty = match self.type_expr(0)? {
                    Form::Scalar(ty) => Some(ty),
                    Form::Void(at) => Some(TypeExpr::atom(Name("void", at))),
                    Form::Unsupported(gap) => {
                        self.defer(gap);
                        None
                    }
                };
                parameters.push(Parameter { name, ty });
                if !self.take(",") {
                    break;
                }
            }
            self.expect(")")?;
        }
        let result = if self.take("->") {
            match self.type_expr(0)? {
                Form::Scalar(ty) => ReturnType::Scalar(ty),
                Form::Void(_) => ReturnType::Void,
                Form::Unsupported(gap) => {
                    self.defer(gap);
                    ReturnType::Unsupported
                }
            }
        } else {
            ReturnType::Void
        };
        self.expect("{")?;
        Ok((parameters, result))
    }

    fn field(&mut self, depth: usize) -> Result<Parameter<'a>> {
        // Visibility is enforced by the project resolver. The single-file
        // semantic backend accepts and otherwise ignores this contextual word.
        self.take("pub");
        let name = self.name()?;
        self.expect(":")?;
        let ty = match self.type_expr(depth)? {
            Form::Scalar(ty) => Some(ty),
            Form::Void(at) => Some(TypeExpr::atom(Name("void", at))),
            Form::Unsupported(gap) => {
                self.defer(gap);
                None
            }
        };
        Ok(Parameter { name, ty })
    }

    pub(super) fn ty(&mut self) -> Result<Option<TypeExpr<'a>>> {
        self.parse_ty(false)
    }

    pub(super) fn declared_type(&mut self) -> Result<Option<TypeExpr<'a>>> {
        self.parse_ty(true)
    }

    fn parse_ty(&mut self, keep_uses: bool) -> Result<Option<TypeExpr<'a>>> {
        let start = self.type_uses.len();
        let diagnostic = match self.type_expr(0)? {
            Form::Scalar(ty) => {
                // This name already travels with its checked annotation.
                if !keep_uses && !self.declaration_uses {
                    self.type_uses.truncate(start);
                }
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

    // A draw consumes a single atom, not a following set operator.
    pub(super) fn single_draw_type(&mut self) -> Result<Option<TypeExpr<'a>>> {
        let start = self.type_uses.len();
        match self.type_atom(0)? {
            Form::Scalar(ty) => {
                if !self.declaration_uses {
                    self.type_uses.truncate(start);
                }
                Ok(Some(ty))
            }
            Form::Void(at) => Ok(Some(TypeExpr::atom(Name("void", at)))),
            Form::Unsupported(_) => Ok(None),
        }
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
        if self.take("(") {
            let inner = self.type_expr(depth + 1)?;
            self.expect(")")?;
            return Ok(inner);
        }
        if self.take("struct") {
            self.expect("{")?;
            let mut fields = vec![];
            let mut first = HashMap::new();
            while !self.take("}") {
                let field = self.field(depth + 1)?;
                if let Some(prior) = first.insert(field.name.0, field.name.1) {
                    self.defer(
                        field
                            .name
                            .1
                            .error(
                                DiagnosticCode::DuplicateBinding,
                                format!("duplicate field '{}'", field.name.0),
                            )
                            .related(prior, "first field"),
                    );
                }
                fields.push(field);
                self.expect(";")?;
            }
            return Ok(Form::Scalar(TypeExpr(vec![TypePart::Record(
                fields,
                Span(t.span.0, self.tokens[self.pos - 1].span.1),
            )])));
        }
        if self.take("enum") {
            self.expect("{")?;
            let mut variants = vec![];
            let mut weights = vec![];
            let mut first = HashMap::new();
            if self.peek().raw == "}" {
                return Err(self.syntax("expected enum variant"));
            }
            loop {
                let variant = self.name()?;
                if let Some(prior) = first.insert(variant.0, variant.1) {
                    self.defer(
                        variant
                            .1
                            .error(
                                DiagnosticCode::DuplicateBinding,
                                format!("duplicate variant '{}'", variant.0),
                            )
                            .related(prior, "first variant"),
                    );
                }
                variants.push(variant);
                let weight = if self.take("@") {
                    let at = self.tokens[self.pos - 1].span;
                    self.expect("weight")?;
                    self.expect("(")?;
                    let value = self.number()?;
                    self.expect(")")?;
                    if value <= BigInt::ZERO {
                        self.defer(at.error(
                            DiagnosticCode::InvalidDeclaration,
                            "enum weight must be positive",
                        ));
                    }
                    value
                } else {
                    BigInt::from(1u8)
                };
                weights.push(weight);
                if !self.take(",") || self.peek().raw == "}" {
                    break;
                }
            }
            self.expect("}")?;
            return Ok(Form::Scalar(TypeExpr(vec![TypePart::Enum(
                variants,
                weights,
                Span(t.span.0, self.tokens[self.pos - 1].span.1),
            )])));
        }
        let mut form = if self.take("array") {
            self.expect("<")?;
            let element = self.type_expr(depth + 1)?;
            self.expect(">")?;
            match element {
                Form::Scalar(ty) => Form::Scalar(TypeExpr(vec![TypePart::Array(
                    Box::new(ty),
                    Span(t.span.0, self.tokens[self.pos - 1].span.1),
                    None,
                )])),
                Form::Void(at) => Form::Scalar(TypeExpr(vec![TypePart::Array(
                    Box::new(TypeExpr::atom(Name("void", at))),
                    Span(t.span.0, self.tokens[self.pos - 1].span.1),
                    None,
                )])),
                Form::Unsupported(gap) => Form::Unsupported(gap),
            }
        } else if super::FixedInt::parse(t.raw).is_some() {
            self.pos += 1;
            Form::Scalar(TypeExpr::atom(Name(t.raw, t.span)))
        } else if self.take("void") {
            Form::Void(t.span)
        } else {
            let base = if matches!(
                t.raw,
                "int" | "rational" | "float" | "bool" | "char" | "string"
            ) {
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
                let constraint = match constraint {
                    ParsedConstraint::Bounds(base, ranges) => {
                        Constraint::Bounds { span, base, ranges }
                    }
                    ParsedConstraint::Invalid(at, reason) => {
                        Constraint::Invalid(at.unwrap_or(span), reason)
                    }
                    ParsedConstraint::Rational(ranges) => Constraint::Rational(span, ranges),
                    ParsedConstraint::Integer(base, ranges) => {
                        Constraint::Integer(span, base, ranges)
                    }
                    ParsedConstraint::Float(ranges) => Constraint::Float(span, ranges),
                    ParsedConstraint::Extended(base, at, unbounded, rational) => {
                        Constraint::Extended {
                            rational,
                            span,
                            base,
                            at,
                            unbounded,
                        }
                    }
                    ParsedConstraint::Other => Constraint::Other(span),
                    ParsedConstraint::Text(rules) => Constraint::Text(span, rules),
                    ParsedConstraint::Unsupported(gap) => {
                        Constraint::Unsupported(gap.span, "constraint")
                    }
                };
                if let TypePart::Atom(_, slot) = &mut ty.0[0] {
                    *slot = Some(constraint);
                } else if let TypePart::Array(_, _, slot) = &mut ty.0[0] {
                    *slot = Some(Box::new(array_constraint(constraint)));
                } else if let Constraint::Invalid(at, reason) = constraint {
                    self.defer(at.error(DiagnosticCode::InvalidDeclaration, reason));
                } else {
                    self.defer(span.gap("array constraint"));
                }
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
        if open.raw == "[" && first.kind == Kind::Word && !matches!(first.raw, "true" | "false") {
            // Validate one list independently of inherited conditions. Keep
            // parsing through later syntax errors, even after a feature gap.
            let mut local = BTreeMap::new();
            let mut gap = None;
            let mut invalid = None;
            loop {
                let key = self.peek();
                let rule = match self.condition(depth)? {
                    Condition::Rule(rule) => Some(Rc::new(rule)),
                    Condition::Invalid(at, reason) => {
                        invalid.get_or_insert(ParsedConstraint::Invalid(at, reason));
                        None
                    }
                    Condition::ExtendedCount => {
                        gap.get_or_insert(ParsedConstraint::Extended(
                            Type::String,
                            key.span,
                            false,
                            None,
                        ));
                        None
                    }
                    Condition::Unsupported => {
                        gap.get_or_insert_with(|| {
                            ParsedConstraint::Unsupported(key.span.gap(key.raw))
                        });
                        None
                    }
                };
                if local.insert(key.raw, rule).is_some() {
                    invalid.get_or_insert(ParsedConstraint::Invalid(
                        Some(key.span),
                        "duplicate condition name",
                    ));
                }
                if !self.take(",") {
                    break;
                }
            }
            self.expect("]")?;
            // ASCII order within this list, never across refinement layers.
            return Ok(invalid.or(gap).unwrap_or_else(|| {
                ParsedConstraint::Text(local.into_values().flatten().collect())
            }));
        }
        let mut ranges = vec![];
        let mut rational = Some(vec![]);
        let mut integer = Some(vec![]);
        let mut floats = Some(vec![]);
        let mut extended = open.raw == "(";
        let mut unbounded = false;
        let mut base = None;
        let mut incompatible = false;
        let mut bad_step = None;
        let first_pos = self.pos;
        loop {
            let first = self.pos == first_pos;
            let range = self.range(open.raw == "(", open.raw == "[")?;
            if let Some(spans) = rational.as_mut() {
                if let Some(mut span) = range.rational() {
                    span.include_lo = open.raw == "[";
                    span.include_hi = self.peek().raw != ")";
                    spans.push(span);
                } else {
                    rational = None;
                }
            }
            if let Some(spans) = integer.as_mut() {
                if let Some(mut span) = range.integer() {
                    span.include_lo = open.raw == "[";
                    span.include_hi = self.peek().raw != ")";
                    spans.push(span);
                } else {
                    integer = None;
                }
            }
            if let Some(spans) = floats.as_mut() {
                if let Some(mut span) = range.float() {
                    span.include_lo = open.raw == "[";
                    span.include_hi = self.peek().raw != ")";
                    spans.push(span);
                } else {
                    floats = None;
                }
            }
            let single_span = first && !matches!(range, Range::Point(_));
            let ty = match range {
                Range::InvalidStep(at) => {
                    bad_step.get_or_insert(at);
                    None
                }
                Range::Extended {
                    base,
                    unbounded: infinite,
                    ..
                } => {
                    unbounded |= infinite;
                    extended = true;
                    base
                }
                Range::Float(_) => {
                    extended |= open.raw == "(";
                    Some(Type::Float)
                }
                other => other.bounds().map(|(ty, lo, hi)| {
                    ranges.push((lo, hi));
                    ty
                }),
            };
            if let Some(ty) = ty {
                base = match base {
                    None => Some(ty),
                    Some(previous) if previous == ty => base,
                    Some(Type::Rational | Type::Int)
                        if matches!(ty, Type::Int | Type::Rational) =>
                    {
                        Some(Type::Rational)
                    }
                    _ => {
                        incompatible = true;
                        base
                    }
                };
            } else {
                incompatible = true;
            }
            if single_span && self.take(")") {
                extended = true;
                break;
            }
            if open.raw == "(" || !self.take("|") {
                self.expect("]")?;
                break;
            }
        }
        Ok(if let Some(at) = bad_step {
            ParsedConstraint::Invalid(Some(at), STEP_ERROR)
        } else if incompatible {
            ParsedConstraint::Other
        } else if let Some(base) = base {
            if base == Type::Rational {
                match rational {
                    Some(spans) => ParsedConstraint::Rational(spans),
                    None => ParsedConstraint::Invalid(None, STEP_ERROR),
                }
            } else if base == Type::Float {
                match floats {
                    Some(ranges) => ParsedConstraint::Float(ranges),
                    None => ParsedConstraint::Other,
                }
            } else if extended {
                if matches!(base, Type::Int | Type::Char) {
                    if let Some(ranges) = integer {
                        return Ok(ParsedConstraint::Integer(base, ranges));
                    }
                }
                ParsedConstraint::Extended(base, open.span, unbounded, rational)
            } else {
                ParsedConstraint::Bounds(
                    base,
                    ranges
                        .into_iter()
                        .map(|(lo, hi)| (lo.to_integer(), hi.to_integer()))
                        .collect(),
                )
            }
        } else {
            ParsedConstraint::Other
        })
    }

    fn condition(&mut self, depth: usize) -> Result<Condition> {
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
                let range = self.range(value.kind != Kind::Integer, true)?;
                if matches!(range, Range::Point(None | Some((Type::Rational, _)))) {
                    return Err(self.syntax("expected '..' after a fraction"));
                }
                match range {
                    Range::InvalidStep(at) => return Ok(Condition::Invalid(Some(at), STEP_ERROR)),
                    Range::Extended {
                        base: Some(Type::Int),
                        negative: false,
                        ..
                    } => return Ok(Condition::ExtendedCount),
                    _ => {}
                }
                if let Some((Type::Int, lo, hi)) = range.bounds() {
                    let (lo, hi) = (lo.to_integer(), hi.to_integer());
                    if lo >= BigInt::ZERO && hi >= BigInt::ZERO {
                        return Ok(Condition::Rule(if key.raw == "len" {
                            TextRule::Len(lo, hi)
                        } else {
                            TextRule::Bytes(lo, hi)
                        }));
                    }
                }
                return Ok(Condition::Invalid(
                    None,
                    "lengths require nonnegative integer constants",
                ));
            }
            "chars" => {
                let form = self.type_expr(depth + 1)?;
                if let Form::Void(at) = form {
                    return Ok(Condition::Invalid(
                        Some(at),
                        "chars requires a character domain",
                    ));
                }
                if let Form::Scalar(ty) = form {
                    let parts =
                        ty.0.into_iter()
                            .map(|part| match part {
                                TypePart::Atom(name, constraint) => {
                                    CharPart::Atom(name.0.to_owned(), name.1, constraint)
                                }
                                TypePart::Combine(op, span) => CharPart::Combine(op, span),
                                TypePart::Record(_, span)
                                | TypePart::Enum(_, _, span)
                                | TypePart::Array(_, span, _) => CharPart::Other(span),
                            })
                            .collect();
                    return Ok(Condition::Rule(TextRule::CharsExpr(CharExpr(parts))));
                }
            }
            "lex" => {
                self.range(true, true)?;
            }
            "pattern" if matches!(value.kind, Kind::Pattern(_)) => {
                let Kind::Pattern(pattern) = &value.kind else {
                    unreachable!()
                };
                self.pos += 1;
                return Ok(Condition::Rule(TextRule::Pattern(std::sync::Arc::new(
                    pattern.clone(),
                ))));
            }
            "prefix" | "suffix" | "contains" => {
                let Kind::Text(text) = &value.kind else {
                    return Err(self.syntax(&format!("invalid {} constraint value", key.raw)));
                };
                self.pos += 1;
                match key.raw {
                    "prefix" => return Ok(Condition::Rule(TextRule::Prefix(text.as_str().into()))),
                    "suffix" => return Ok(Condition::Rule(TextRule::Suffix(text.as_str().into()))),
                    _ => {}
                }
            }
            "unique" if matches!(value.raw, "true" | "false") => {
                self.pos += 1;
                return Ok(Condition::Rule(TextRule::Unique(value.raw == "true")));
            }
            "sorted" if matches!(value.raw, "asc" | "desc") => {
                self.pos += 1;
                return Ok(Condition::Rule(TextRule::Sorted(if value.raw == "asc" {
                    ArrayOrder::Asc
                } else {
                    ArrayOrder::Desc
                })));
            }
            _ => return Err(self.syntax(&format!("invalid {} constraint value", key.raw))),
        }
        Ok(Condition::Unsupported)
    }

    fn range(&mut self, require_span: bool, lower_included: bool) -> Result<Range> {
        let has_lower = self.peek().raw != "..";
        let lo_float = has_lower.then(|| self.float_constant()).flatten();
        let lo = if !has_lower {
            None
        } else {
            let n = self.constant()?;
            if self.peek().raw != ".." {
                if require_span {
                    return Err(self.syntax("expected '..'"));
                }
                if let Some(value) = lo_float {
                    return Ok(Range::Float(FloatRange {
                        lo: Some(value),
                        hi: Some(value),
                        include_lo: true,
                        include_hi: true,
                    }));
                }
                return Ok(Range::Point(n));
            }
            n
        };
        self.expect("..")?;
        let omitted = has_lower && matches!(self.peek().raw, "]" | ")" | "," | "|" | "step");
        let hi_float = (!omitted).then(|| self.float_constant()).flatten();
        let hi = if omitted { None } else { self.constant()? };
        let step = self.peek().span;
        let strided = self.take("step");
        let mut stride_value = None;
        if lo_float.is_some() || hi_float.is_some() {
            if strided {
                let _ = self.take("-");
                self.number()?;
                return Ok(Range::InvalidStep(step));
            }
            if has_lower != lo_float.is_some() || (!omitted && hi_float.is_none()) {
                return Ok(Range::Closed(None));
            }
            return Ok(Range::Float(FloatRange {
                lo: lo_float,
                hi: hi_float,
                include_lo: lower_included,
                include_hi: true,
            }));
        }
        if strided || !has_lower || omitted {
            let base = match (&lo, &hi) {
                (Some((a, _)), Some((b, _))) => common_base(*a, *b),
                (Some((a, _)), None) if omitted => Some(*a),
                (None, Some((b, _))) if !has_lower => Some(*b),
                _ => None,
            };
            if strided {
                let negative_stride = self.take("-");
                let stride = self.number()?;
                let stride = if negative_stride { -stride } else { stride };
                if !has_lower
                    || !lower_included
                    || base != Some(Type::Int)
                    || stride <= BigInt::ZERO
                {
                    return Ok(Range::InvalidStep(step));
                }
                stride_value = Some(stride);
            }
            let negative = lo.iter().chain(&hi).any(|(_, n)| n.numer() < &BigInt::ZERO);
            let integer = matches!(base, Some(Type::Int | Type::Char)).then(|| IntegerRange {
                lo: lo.as_ref().map(|(_, value)| value.to_integer()),
                hi: hi.as_ref().map(|(_, value)| value.to_integer()),
                include_lo: lower_included,
                include_hi: true,
                step: stride_value,
            });
            let rational =
                (!strided && matches!(base, Some(Type::Int | Type::Rational))).then(|| {
                    RationalRange {
                        lo: lo.map(|(_, n)| n),
                        hi: hi.map(|(_, n)| n),
                        include_lo: lower_included,
                        include_hi: true,
                    }
                });
            return Ok(Range::Extended {
                base,
                negative,
                unbounded: !has_lower || omitted,
                rational,
                integer,
            });
        }
        Ok(Range::Closed(lo.zip(hi).and_then(|((a, lo), (b, hi))| {
            common_base(a, b).map(|ty| (ty, lo, hi))
        })))
    }

    fn float_constant(&self) -> Option<crate::Binary64> {
        match &self.peek().kind {
            Kind::Float(value) => Some(*value),
            _ if self.peek().raw == "-" => match self.tokens.get(self.pos + 1).map(|t| &t.kind) {
                Some(Kind::Float(value)) => Some(crate::Binary64::new(-value.get())),
                _ => None,
            },
            _ => None,
        }
    }

    pub(super) fn constant(&mut self) -> Result<Option<(Type, crate::Rational)>> {
        let negative = self.take("-");
        let t = self.peek();
        if t.kind == Kind::Integer {
            let n = self.number()?;
            let n = if negative { -n } else { n };
            if self.take("/") {
                let at = self.peek().span;
                let denominator = self.number()?;
                if denominator == BigInt::ZERO {
                    self.defer(at.error(
                        DiagnosticCode::InvalidDeclaration,
                        "fraction denominator must be nonzero",
                    ));
                    return Ok(None);
                }
                return Ok(Some((Type::Rational, crate::Rational::new(n, denominator))));
            }
            return Ok(Some((Type::Int, n.into())));
        }
        if let Kind::Char(c) = t.kind {
            if negative {
                return Err(self.syntax("expected a number"));
            }
            self.pos += 1;
            return Ok(Some((Type::Char, scalar_rank(c).into())));
        }
        if matches!(t.kind, Kind::Float(_))
            || !negative && (matches!(t.kind, Kind::Text(_)) || matches!(t.raw, "true" | "false"))
        {
            self.pos += 1;
            return Ok(None);
        }
        Err(self.syntax("expected a constant"))
    }
}

fn common_base(a: Type, b: Type) -> Option<Type> {
    if a == b {
        Some(a)
    } else if matches!(
        (a, b),
        (Type::Int, Type::Rational) | (Type::Rational, Type::Int)
    ) {
        Some(Type::Rational)
    } else {
        None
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
