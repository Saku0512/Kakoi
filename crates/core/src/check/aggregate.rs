//! Resolve aggregate surface names before scalar lowering. The nominal owner
//! stays distinct from the shape, including through an alias or refinement.
use super::*;

#[derive(Clone)]
enum Shape<'a> {
    Record(Option<Span>, Vec<(&'a str, Shape<'a>)>),
    Enum(Option<Span>, HashSet<&'a str>),
    EnumValue(Span),
    Array(Box<Shape<'a>>),
    Scalar(Option<Span>, Option<Type>, Vec<String>),
    Other,
}

impl Shape<'_> {
    fn with_owner(mut self, owner: Span) -> Self {
        match &mut self {
            Self::Record(id, _) | Self::Enum(id, _) | Self::Scalar(id, _, _) => *id = Some(owner),
            _ => {}
        }
        self
    }

    fn same_component(&self, actual: &Self) -> bool {
        match (self, actual) {
            (Self::Scalar(a, at, ac), Self::Scalar(b, bt, bc)) => a == b && at == bt && ac == bc,
            (Self::Record(a, af), Self::Record(b, bf)) => {
                a == b
                    && af.len() == bf.len()
                    && af.iter().all(|(name, field)| {
                        bf.iter()
                            .find(|(other, _)| name == other)
                            .is_some_and(|(_, value)| field.same_component(value))
                    })
            }
            (Self::Enum(a, _), Self::Enum(b, _)) => a == b,
            (Self::EnumValue(a), Self::EnumValue(b)) => a == b,
            (Self::Array(a), Self::Array(b)) => a.same_component(b),
            (Self::Other, _) | (_, Self::Other) => true,
            _ => false,
        }
    }

    fn accepts_completed(&self, actual: &Self) -> bool {
        match (self, actual) {
            (Self::Record(expected, fields), Self::Record(got, values)) => {
                (got.is_none() || got == expected)
                    && fields.len() == values.len()
                    && fields.iter().all(|(name, field)| {
                        values
                            .iter()
                            .find(|(other, _)| name == other)
                            .is_some_and(|(_, value)| field.same_component(value))
                    })
            }
            _ => self.same_component(actual),
        }
    }
}

struct Surface<'a, 'b> {
    decls: HashMap<&'a str, &'b Decl<'a>>,
    functions: HashSet<&'a str>,
    function_defs: HashMap<&'a str, &'b Function<'a>>,
    return_shape: Option<Shape<'a>>,
    frames: Vec<HashMap<&'a str, Shape<'a>>>,
    errors: &'b mut Vec<Diagnostic>,
}

impl<'a> Surface<'a, '_> {
    fn constraint_key(constraint: &Constraint) -> String {
        match constraint {
            Constraint::Rational(_, ranges) => format!("Rational:{ranges:?}"),
            Constraint::Integer(_, base, ranges) => format!("{base:?}:{ranges:?}"),
            Constraint::Float(_, ranges) => format!("Float:{ranges:?}"),
            Constraint::Bounds { base, ranges, .. } => format!("{base:?}:{ranges:?}"),
            Constraint::Text(_, rules) => {
                let mut keys = rules
                    .iter()
                    .map(|rule| match rule.as_ref() {
                        TextRule::Bytes(a, b) => format!("bytes:{a}:{b}"),
                        TextRule::Len(a, b) => format!("len:{a}:{b}"),
                        TextRule::Prefix(value) => format!("prefix:{value:?}"),
                        TextRule::Suffix(value) => format!("suffix:{value:?}"),
                        TextRule::CharsExpr(expr) => format!("chars:{}", expr.key()),
                        TextRule::Chars(_, key) => format!("chars:{key}"),
                        TextRule::Pattern(pattern) => format!("pattern:{:?}", pattern.source),
                        TextRule::Unique(value) => format!("unique:{value}"),
                        TextRule::Sorted(order) => format!("sorted:{order:?}"),
                    })
                    .collect::<Vec<_>>();
                keys.sort();
                format!("text:{keys:?}")
            }
            Constraint::Array(_, rules) => format!("array:{rules:?}"),
            Constraint::Extended {
                base, unbounded, ..
            } => format!("extended:{base:?}:{unbounded}"),
            Constraint::Other(_) => "other".into(),
            Constraint::Invalid(_, reason) | Constraint::Unsupported(_, reason) => {
                reason.to_string()
            }
        }
    }

    fn shape(&self, ty: &TypeExpr<'a>, visited: &mut HashSet<&'a str>) -> Shape<'a> {
        let mut current = ty;
        let mut owner = None;
        let mut refinements = Vec::new();
        let mut inserted = vec![];
        let shape = loop {
            let [part] = current.0.as_slice() else {
                break Shape::Other;
            };
            match part {
                TypePart::Record(fields, _) => {
                    break Shape::Record(
                        owner,
                        fields
                            .iter()
                            .map(|f| {
                                (
                                    f.name.0,
                                    f.ty.as_ref()
                                        .map_or(Shape::Other, |ty| self.shape(ty, visited)),
                                )
                            })
                            .collect(),
                    );
                }
                TypePart::Enum(variants, _, _) => {
                    break Shape::Enum(owner, variants.iter().map(|name| name.0).collect());
                }
                TypePart::Array(element, _, _) => {
                    break Shape::Array(Box::new(self.shape(element, visited)));
                }
                TypePart::Atom(name, constraint) => {
                    if let Some(constraint) = constraint {
                        refinements.push(constraint);
                    }
                    let Some(decl) = self.decls.get(name.0) else {
                        break if matches!(
                            name.0,
                            "int" | "rational" | "float" | "bool" | "char" | "string"
                        ) || FixedInt::parse(name.0).is_some()
                        {
                            Shape::Scalar(
                                owner,
                                match name.0 {
                                    _ if FixedInt::parse(name.0).is_some() => Some(Type::Int),
                                    "int" => Some(Type::Int),
                                    "rational" => Some(Type::Rational),
                                    "float" => Some(Type::Float),
                                    "bool" => Some(Type::Bool),
                                    "char" => Some(Type::Char),
                                    "string" => Some(Type::String),
                                    _ => None,
                                },
                                refinements
                                    .into_iter()
                                    .map(|c| {
                                        if name.0 == "rational" {
                                            if let Some((_, set)) = RationalSet::from_constraint(c)
                                            {
                                                return format!("rational:{set:?}");
                                            }
                                        }
                                        Self::constraint_key(c)
                                    })
                                    .chain(FixedInt::parse(name.0).map(|_| name.0.to_owned()))
                                    .collect(),
                            )
                        } else {
                            Shape::Other
                        };
                    };
                    if !visited.insert(name.0) {
                        break Shape::Other;
                    }
                    inserted.push(name.0);
                    owner.get_or_insert(decl.name.1);
                    current = &decl.ty;
                }
                TypePart::Combine(..) => break Shape::Other,
            }
        };
        for name in inserted {
            visited.remove(name);
        }
        shape
    }

    fn annotated(&self, ty: &TypeExpr<'a>) -> Shape<'a> {
        self.shape(ty, &mut HashSet::new())
    }

    fn local(&self, name: &str) -> Option<&Shape<'a>> {
        self.frames.iter().rev().find_map(|frame| frame.get(name))
    }

    fn update_shape(&mut self, name: Name<'a>, selectors: &[Selector<'a>]) -> Shape<'a> {
        let mut shape = self.local(name.0).cloned().unwrap_or(Shape::Other);
        for selector in selectors {
            shape = match (selector, shape) {
                (Selector::Field(member, _), Shape::Record(_, fields)) => fields
                    .into_iter()
                    .find(|(field, _)| *field == member.0)
                    .map(|(_, shape)| shape)
                    .unwrap_or_else(|| {
                        self.errors.push(member.1.error(
                            DiagnosticCode::UnknownName,
                            format!("unknown field '{}'", member.0),
                        ));
                        Shape::Other
                    }),
                (Selector::Field(_, at), _) => {
                    self.errors.push(at.error(
                        DiagnosticCode::InvalidOperation,
                        "member update requires a record value",
                    ));
                    Shape::Other
                }
                (Selector::Index(index, _), Shape::Array(element)) => {
                    self.expr(index);
                    *element
                }
                (Selector::Index(index, at), _) => {
                    self.expr(index);
                    self.errors.push(at.error(
                        DiagnosticCode::InvalidOperation,
                        "indexed update requires an array value",
                    ));
                    Shape::Other
                }
            };
        }
        shape
    }

    // A literal is checked against the destination's fields in declaration
    // order, even when the source lists them in a different order. The
    // parser has already reported duplicate entry names at their own spans.
    fn record_fields(&mut self, expected: &Shape<'a>, value: &Expr<'a>) {
        if let (Shape::Array(element), Node::Array(values)) = (expected, &value.node) {
            for value in values {
                self.record_fields(element, value);
            }
            return;
        }
        let (Shape::Record(_, fields), Node::Record(entries)) = (expected, &value.node) else {
            return;
        };
        for (name, field) in entries {
            if !fields.iter().any(|(required, _)| required == &name.0) {
                self.errors.push(name.1.error(
                    DiagnosticCode::WrongType,
                    format!("unknown record field '{}'", name.0),
                ));
            } else {
                let shape = &fields
                    .iter()
                    .find(|(required, _)| required == &name.0)
                    .unwrap()
                    .1;
                self.record_fields(shape, field);
            }
        }
        for (required, _) in fields {
            if !entries.iter().any(|(name, _)| name.0 == *required) {
                let end = Span(value.span.1 - 1, value.span.1);
                self.errors.push(end.error(
                    DiagnosticCode::WrongType,
                    format!("missing record field '{required}'"),
                ));
            }
        }
    }

    fn completed_write(&mut self, expected: &Shape<'a>, actual: &Shape<'a>, value: &Expr<'a>) {
        if matches!(expected, Shape::Record(..))
            && !matches!(value.node, Node::Record(..) | Node::Array(..))
            && !expected.accepts_completed(actual)
        {
            self.errors.push(value.span.error(
                DiagnosticCode::WrongType,
                "completed aggregate has incompatible component types",
            ));
        }
    }

    fn call(&mut self, name: Name<'a>, args: &[Expr<'a>]) -> Shape<'a> {
        let actual = args.iter().map(|arg| self.expr(arg)).collect::<Vec<_>>();
        if let Some(fun) = self.function_defs.get(name.0).copied() {
            let expected = fun
                .parameters
                .iter()
                .map(|p| p.ty.as_ref().map(|ty| self.annotated(ty)))
                .collect::<Vec<_>>();
            for ((arg, actual), shape) in args.iter().zip(&actual).zip(expected) {
                if let Some(shape) = shape {
                    self.record_fields(&shape, arg);
                    self.completed_write(&shape, actual, arg);
                }
            }
            if let ReturnType::Scalar(ty) = &fun.result {
                self.annotated(ty)
            } else {
                Shape::Other
            }
        } else if let Some(decl) = self.decls.get(name.0).copied() {
            let expected = self.annotated(&decl.ty).with_owner(decl.name.1);
            if let [arg] = args {
                self.record_fields(&expected, arg);
                self.completed_write(&expected, &actual[0], arg);
            }
            expected
        } else {
            Shape::Other
        }
    }

    fn expr(&mut self, expr: &Expr<'a>) -> Shape<'a> {
        match &expr.node {
            Node::Read(name) => self.local(name.0).cloned().unwrap_or(Shape::Other),
            Node::Record(entries) => Shape::Record(
                None,
                entries
                    .iter()
                    .map(|(name, value)| (name.0, self.expr(value)))
                    .collect(),
            ),
            Node::Select(value, member, _) => {
                let mut type_receiver = false;
                let receiver = if let Node::Read(name) = &value.node {
                    if self.local(name.0).is_none() {
                        let declared = self.decls.get(name.0).map(|decl| {
                            type_receiver = true;
                            self.annotated(&decl.ty).with_owner(decl.name.1)
                        });
                        if declared.is_none() {
                            let (code, message) =
                                if self.functions.contains(name.0) || name.0 == "print" {
                                    (
                                        DiagnosticCode::InvalidOperation,
                                        format!("function '{}' is not a record value", name.0),
                                    )
                                } else {
                                    (
                                        DiagnosticCode::UnknownName,
                                        format!("unknown value '{}'", name.0),
                                    )
                                };
                            if !self
                                .errors
                                .iter()
                                .any(|e| e.span == name.1 && e.code == code.name())
                            {
                                self.errors.push(name.1.error(code, message));
                            }
                        }
                        declared
                    } else {
                        None
                    }
                } else {
                    None
                };
                let receiver = receiver.unwrap_or_else(|| self.expr(value));
                if type_receiver && !matches!(receiver, Shape::Enum(..)) {
                    self.errors.push(member.1.error(
                        DiagnosticCode::InvalidOperation,
                        "only an enum type can select a variant",
                    ));
                    return Shape::Other;
                }
                match receiver {
                    Shape::Record(_, fields) => fields
                        .iter()
                        .find(|(name, _)| *name == member.0)
                        .map(|(_, shape)| shape.clone())
                        .unwrap_or_else(|| {
                            self.errors.push(member.1.error(
                                DiagnosticCode::UnknownName,
                                format!("unknown field '{}'", member.0),
                            ));
                            Shape::Other
                        }),
                    Shape::Enum(owner, variants) => {
                        if !type_receiver {
                            self.errors.push(member.1.error(
                                DiagnosticCode::InvalidOperation,
                                "an enum value has no record fields",
                            ));
                        } else if !variants.contains(member.0) {
                            self.errors.push(member.1.error(
                                DiagnosticCode::UnknownName,
                                format!("unknown variant '{}'", member.0),
                            ));
                        }
                        owner
                            .filter(|_| type_receiver && variants.contains(member.0))
                            .map_or(Shape::Other, Shape::EnumValue)
                    }
                    Shape::EnumValue(owner) => {
                        let _ = owner;
                        self.errors.push(member.1.error(
                            DiagnosticCode::InvalidOperation,
                            "an enum value has no record fields",
                        ));
                        Shape::Other
                    }
                    Shape::Array(_) | Shape::Scalar(..) => {
                        self.errors.push(member.1.error(
                            DiagnosticCode::InvalidOperation,
                            "member selection requires a record value or enum type",
                        ));
                        Shape::Other
                    }
                    Shape::Other => Shape::Other,
                }
            }
            Node::Array(elements) => {
                let mut shapes = elements.iter().map(|e| self.expr(e));
                let element = shapes.next().unwrap_or(Shape::Other);
                shapes.for_each(drop);
                Shape::Array(Box::new(element))
            }
            Node::Apply(Op::Index, _, operands) => {
                let base = self.expr(&operands[0]);
                self.expr(&operands[1]);
                if let Shape::Array(element) = base {
                    *element
                } else {
                    Shape::Other
                }
            }
            Node::Call(name, args) => self.call(*name, args),
            Node::Unsupported(_, _, args) | Node::Apply(_, _, args) => {
                for arg in args {
                    self.expr(arg);
                }
                Shape::Other
            }
            Node::Membership(_, value, ty) => {
                self.expr(value);
                let expected = self.annotated(ty);
                self.record_fields(&expected, value);
                Shape::Other
            }
            Node::Logic { terms, .. } => {
                for term in terms {
                    self.expr(term);
                }
                Shape::Other
            }
            Node::Draw(..) | Node::Metadata(..) => Shape::Other,
            Node::Lit(Value::Record(owner, _)) => self
                .decls
                .values()
                .find(|decl| decl.name.1.0 == *owner)
                .map(|decl| self.annotated(&decl.ty).with_owner(decl.name.1))
                .unwrap_or(Shape::Other),
            Node::Lit(Value::Enum(owner, _)) => self
                .decls
                .values()
                .find(|decl| decl.name.1.0 == *owner)
                .map_or(Shape::Other, |decl| Shape::EnumValue(decl.name.1)),
            Node::Lit(value) => Shape::Scalar(None, Some(value.ty()), vec![]),
        }
    }

    fn body(&mut self, body: &[Stmt<'a>]) {
        for stmt in body {
            match stmt {
                Stmt::Bind(_, name, annotation, value) => {
                    let inferred = self.expr(value);
                    let shape = match annotation {
                        Annotation::Scalar(ty) => {
                            let expected = self.annotated(ty);
                            self.record_fields(&expected, value);
                            self.completed_write(&expected, &inferred, value);
                            expected
                        }
                        _ => inferred,
                    };
                    self.frames.last_mut().unwrap().insert(name.0, shape);
                }
                Stmt::Set(name, _, value) => {
                    let actual = self.expr(value);
                    if let Some(expected) = self.local(name.0).cloned() {
                        self.record_fields(&expected, value);
                        self.completed_write(&expected, &actual, value);
                    }
                }
                Stmt::Update(name, selectors, _, value) => {
                    let expected = self.update_shape(*name, selectors);
                    let actual = self.expr(value);
                    self.record_fields(&expected, value);
                    self.completed_write(&expected, &actual, value);
                }
                Stmt::Call(name, args) => {
                    self.call(*name, args);
                }
                Stmt::Return(_, value) => {
                    if let Some(value) = value {
                        let actual = self.expr(value);
                        if let Some(expected) = self.return_shape.clone() {
                            self.record_fields(&expected, value);
                            self.completed_write(&expected, &actual, value);
                        }
                    }
                }
                Stmt::If(_, arms) => {
                    for arm in arms {
                        if let Some(test) = &arm.condition {
                            self.expr(test);
                        }
                        self.frames.push(HashMap::new());
                        self.body(&arm.body);
                        self.frames.pop();
                    }
                }
                Stmt::For(_, name, domain, body) => {
                    let shape = domain
                        .as_ref()
                        .map_or(Shape::Other, |ty| self.annotated(ty));
                    self.frames.push(HashMap::from([(name.0, shape)]));
                    self.body(body);
                    self.frames.pop();
                }
            }
        }
    }
}

pub(super) fn validate(file: &File<'_>, errors: &mut Vec<Diagnostic>) {
    let decls = file.decls.iter().map(|decl| (decl.name.0, decl)).collect();
    let functions = file.functions.iter().map(|fun| fun.name.0).collect();
    let mut surface = Surface {
        decls,
        functions,
        function_defs: file.functions.iter().map(|fun| (fun.name.0, fun)).collect(),
        return_shape: None,
        frames: vec![],
        errors,
    };
    for fun in &file.functions {
        if let Some(body) = &fun.body {
            surface.return_shape = match &fun.result {
                ReturnType::Scalar(ty) => Some(surface.annotated(ty)),
                _ => None,
            };
            surface.frames.push(
                fun.parameters
                    .iter()
                    .map(|p| {
                        (
                            p.name.0,
                            p.ty.as_ref()
                                .map_or(Shape::Other, |ty| surface.annotated(ty)),
                        )
                    })
                    .collect(),
            );
            surface.body(&body.body);
            surface.frames.pop();
            surface.return_shape = None;
        }
    }
    for entry in &file.entries {
        surface.frames.push(
            entry
                .parameters
                .iter()
                .map(|name| (name.0, Shape::Other))
                .collect(),
        );
        surface.body(&entry.body);
        surface.frames.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_component_refinements_are_invariant() {
        let source = "type A is struct{x:int[0..1];};type B is struct{x:int[1..2];};";
        let tokens = crate::scan(source.as_bytes()).unwrap();
        let file = crate::parse::file(&tokens).unwrap();
        let mut errors = vec![];
        let surface = Surface {
            decls: file.decls.iter().map(|d| (d.name.0, d)).collect(),
            functions: HashSet::new(),
            function_defs: HashMap::new(),
            return_shape: None,
            frames: vec![],
            errors: &mut errors,
        };
        let a = surface.annotated(&file.decls[0].ty);
        let b = surface.annotated(&file.decls[1].ty);
        assert!(!a.same_component(&b));
    }

    #[test]
    fn nominal_owners_remain_distinct_across_equal_shapes_and_aliases() {
        let source =
            "type A is struct { x: int; }; type B is struct { x: int; }; type C is A; fn main() {}";
        let tokens = crate::scan(source.as_bytes()).unwrap();
        let file = crate::parse::file(&tokens).unwrap();
        let mut errors = vec![];
        let surface = Surface {
            decls: file.decls.iter().map(|decl| (decl.name.0, decl)).collect(),
            functions: file.functions.iter().map(|fun| fun.name.0).collect(),
            function_defs: file.functions.iter().map(|fun| (fun.name.0, fun)).collect(),
            return_shape: None,
            frames: vec![],
            errors: &mut errors,
        };
        let identities = file
            .decls
            .iter()
            .map(|decl| {
                let Shape::Record(Some(owner), _) =
                    surface.annotated(&decl.ty).with_owner(decl.name.1)
                else {
                    panic!("lost record identity")
                };
                owner
            })
            .collect::<HashSet<_>>();
        assert_eq!(identities.len(), 3);

        let enum_source = "type A is enum { ok }; type B is A; fn main() {}";
        let enum_tokens = crate::scan(enum_source.as_bytes()).unwrap();
        let enum_file = crate::parse::file(&enum_tokens).unwrap();
        let enum_surface = Surface {
            decls: enum_file
                .decls
                .iter()
                .map(|decl| (decl.name.0, decl))
                .collect(),
            functions: HashSet::new(),
            function_defs: HashMap::new(),
            return_shape: None,
            frames: vec![],
            errors: &mut errors,
        };
        let enum_owners = enum_file
            .decls
            .iter()
            .map(|decl| {
                let Shape::Enum(Some(owner), _) =
                    enum_surface.annotated(&decl.ty).with_owner(decl.name.1)
                else {
                    panic!("lost enum identity")
                };
                owner
            })
            .collect::<HashSet<_>>();
        assert_eq!(enum_owners.len(), 2);
    }

    #[test]
    fn selectors_use_local_bindings_before_enum_declarations() {
        let shadow = "type Status is enum { ok, failed }; fn main(){let Status:struct{ok:int;}={ok:7};print(Status.ok);}";
        let program = crate::check(shadow.as_bytes()).unwrap();
        let mut output = Vec::new();
        program.interpret(&mut output).unwrap();
        assert_eq!(output, b"7\n");

        let wrong = "type Status is enum { ok, failed }; fn main(){print(Status.missing);}";
        let errors = crate::check_all(wrong.as_bytes()).err().unwrap();
        assert!(
            errors
                .iter()
                .any(|e| e.code == "UnknownName" && &wrong[e.span.0..e.span.1] == "missing"),
            "{errors:?}"
        );

        let missing_field = "type R is struct { x: int; }; fn main(){let r:R={x:1};print(r.y);}";
        let errors = crate::check_all(missing_field.as_bytes()).err().unwrap();
        assert!(
            errors
                .iter()
                .any(|e| e.code == "UnknownName" && &missing_field[e.span.0..e.span.1] == "y"),
            "{errors:?}"
        );

        let wrong_type_receiver = "type R is struct { x: int; }; fn main(){print(R.x);}";
        let errors = crate::check_all(wrong_type_receiver.as_bytes())
            .err()
            .unwrap();
        assert!(
            errors
                .iter()
                .any(|e| e.code == "InvalidOperation"
                    && &wrong_type_receiver[e.span.0..e.span.1] == "x"),
            "{errors:?}"
        );

        let shadowed = "type Status is enum { ok }; fn main(){let Status:struct{other:int;}={other:7};print(Status.ok);}";
        let errors = crate::check_all(shadowed.as_bytes()).err().unwrap();
        assert!(
            errors
                .iter()
                .any(|e| e.code == "UnknownName" && &shadowed[e.span.0..e.span.1] == "ok"),
            "{errors:?}"
        );

        let enum_value =
            "type Status is enum { ok }; fn main(){let s:Status=Status.ok;print(s.ok);}";
        let errors = crate::check_all(enum_value.as_bytes()).err().unwrap();
        assert!(
            errors
                .iter()
                .any(|e| e.code == "InvalidOperation" && &enum_value[e.span.0..e.span.1] == "ok"),
            "{errors:?}"
        );

        let scalar = "fn main(){let x:int=7;print(x.nope);}";
        let errors = crate::check_all(scalar.as_bytes()).err().unwrap();
        assert!(
            errors
                .iter()
                .any(|e| e.code == "InvalidOperation" && &scalar[e.span.0..e.span.1] == "nope"),
            "{errors:?}"
        );

        let unresolved = "fn main(){print(Missing.field);}";
        let errors = crate::check_all(unresolved.as_bytes()).err().unwrap();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            (
                errors[0].code,
                &unresolved[errors[0].span.0..errors[0].span.1]
            ),
            ("UnknownName", "Missing")
        );
    }

    #[test]
    fn record_shape_errors_take_precedence_over_execution_gaps() {
        for (source, message, fragment) in [
            (
                "type R is struct {x:int; y:int;}; fn main(){let r:R={x:1};}",
                "missing record field 'y'",
                "}",
            ),
            (
                "type R is struct {x:int;}; fn main(){let r:R={x:1, extra:2};}",
                "unknown record field 'extra'",
                "extra",
            ),
            (
                "type Inner is struct {x:int;}; type R is struct {inner:Inner;}; \
              fn main(){let r:R={inner:{other:1}};}",
                "unknown record field 'other'",
                "other",
            ),
        ] {
            let errors = crate::check_all(source.as_bytes()).err().unwrap();
            assert!(
                errors.iter().any(|error| error.code == "WrongType"
                    && error.message == message
                    && &source[error.span.0..error.span.1] == fragment),
                "{source}: {errors:?}"
            );
        }
    }

    #[test]
    fn completed_fields_are_invariant_across_bindings_and_calls() {
        let source = "type Hour is int[0..23] => wrap; type Clock is struct {hour:Hour;}; \
            fn consume(c:Clock) {} fn main(){let raw:struct{hour:int;}={hour:24};let c:Clock=raw;consume(raw);}";
        let errors = crate::check_all(source.as_bytes()).err().unwrap();
        assert!(
            errors.iter().any(|e| e.code == "WrongType"
                && e.message == "completed aggregate has incompatible component types"
                && &source[e.span.0..e.span.1] == "raw"),
            "{errors:?}"
        );
    }
}
