//! Resolve aggregate surface names before scalar lowering. The nominal owner
//! stays distinct from the shape, including through an alias or refinement.
use super::*;

#[derive(Clone)]
enum Shape<'a> {
    Record(Option<Span>, HashMap<&'a str, Shape<'a>>),
    Enum(Option<Span>, HashSet<&'a str>),
    EnumValue(Span),
    Array(Box<Shape<'a>>),
    Scalar,
    Other,
}

impl Shape<'_> {
    fn with_owner(mut self, owner: Span) -> Self {
        match &mut self {
            Self::Record(id, _) | Self::Enum(id, _) => *id = Some(owner),
            _ => {}
        }
        self
    }
}

struct Surface<'a, 'b> {
    decls: HashMap<&'a str, &'b Decl<'a>>,
    functions: HashSet<&'a str>,
    frames: Vec<HashMap<&'a str, Shape<'a>>>,
    errors: &'b mut Vec<Diagnostic>,
}

impl<'a> Surface<'a, '_> {
    fn shape(&self, ty: &TypeExpr<'a>, visited: &mut HashSet<&'a str>) -> Shape<'a> {
        let mut current = ty;
        let mut owner = None;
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
                TypePart::Enum(variants, _) => {
                    break Shape::Enum(owner, variants.iter().map(|name| name.0).collect());
                }
                TypePart::Array(element, _) => {
                    break Shape::Array(Box::new(self.shape(element, visited)));
                }
                TypePart::Atom(name, _) => {
                    let Some(decl) = self.decls.get(name.0) else {
                        break if matches!(name.0, "int" | "bool" | "char" | "string")
                            || other_scalar(name.0)
                        {
                            Shape::Scalar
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
                    Shape::Record(_, fields) => {
                        fields.get(member.0).cloned().unwrap_or_else(|| {
                            self.errors.push(member.1.error(
                                DiagnosticCode::UnknownName,
                                format!("unknown field '{}'", member.0),
                            ));
                            Shape::Other
                        })
                    }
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
                    Shape::Array(_) | Shape::Scalar => {
                        self.errors.push(member.1.error(
                            DiagnosticCode::InvalidOperation,
                            "member selection requires a record value or enum type",
                        ));
                        Shape::Other
                    }
                    Shape::Other => Shape::Other,
                }
            }
            Node::Unsupported(_, "index selector", operands) if operands.len() == 2 => {
                let base = self.expr(&operands[0]);
                self.expr(&operands[1]);
                if let Shape::Array(element) = base {
                    *element
                } else {
                    Shape::Other
                }
            }
            Node::Unsupported(_, _, args) | Node::Apply(_, _, args) | Node::Call(_, args) => {
                for arg in args {
                    self.expr(arg);
                }
                Shape::Other
            }
            Node::Membership(_, value, _) => {
                self.expr(value);
                Shape::Other
            }
            Node::Logic { terms, .. } => {
                for term in terms {
                    self.expr(term);
                }
                Shape::Other
            }
            Node::Draw(..) | Node::Metadata(..) => Shape::Other,
            Node::Lit(..) => Shape::Scalar,
        }
    }

    fn body(&mut self, body: &[Stmt<'a>]) {
        for stmt in body {
            match stmt {
                Stmt::Bind(_, name, annotation, value) => {
                    let inferred = self.expr(value);
                    let shape = match annotation {
                        Annotation::Scalar(ty) => self.annotated(ty),
                        _ => inferred,
                    };
                    self.frames.last_mut().unwrap().insert(name.0, shape);
                }
                Stmt::Set(_, _, value) => {
                    self.expr(value);
                }
                Stmt::Call(_, args) => {
                    for arg in args {
                        self.expr(arg);
                    }
                }
                Stmt::Return(_, value) => {
                    if let Some(value) = value {
                        self.expr(value);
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
        frames: vec![],
        errors,
    };
    for fun in &file.functions {
        if let Some(body) = &fun.body {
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
    fn nominal_owners_remain_distinct_across_equal_shapes_and_aliases() {
        let source =
            "type A = struct { x: int; }; type B = struct { x: int; }; type C = A; fn main() {}";
        let tokens = crate::scan(source.as_bytes()).unwrap();
        let file = crate::parse::file(&tokens).unwrap();
        let mut errors = vec![];
        let surface = Surface {
            decls: file.decls.iter().map(|decl| (decl.name.0, decl)).collect(),
            functions: file.functions.iter().map(|fun| fun.name.0).collect(),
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

        let enum_source = "type A = enum { ok }; type B = A; fn main() {}";
        let enum_tokens = crate::scan(enum_source.as_bytes()).unwrap();
        let enum_file = crate::parse::file(&enum_tokens).unwrap();
        let enum_surface = Surface {
            decls: enum_file
                .decls
                .iter()
                .map(|decl| (decl.name.0, decl))
                .collect(),
            functions: HashSet::new(),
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
        let shadow =
            "type Status=enum { ok, failed }; fn main(){let Status={ok:7};print(Status.ok);}";
        let errors = crate::check_all(shadow.as_bytes()).err().unwrap();
        assert!(
            !errors
                .iter()
                .any(|e| e.code == "UnknownName" || e.code == "InvalidOperation"),
            "{errors:?}"
        );

        let wrong = "type Status=enum { ok, failed }; fn main(){print(Status.missing);}";
        let errors = crate::check_all(wrong.as_bytes()).err().unwrap();
        assert!(
            errors
                .iter()
                .any(|e| e.code == "UnknownName" && &wrong[e.span.0..e.span.1] == "missing"),
            "{errors:?}"
        );

        let missing_field = "type R=struct { x: int; }; fn main(){let r:R={x:1};print(r.y);}";
        let errors = crate::check_all(missing_field.as_bytes()).err().unwrap();
        assert!(
            errors
                .iter()
                .any(|e| e.code == "UnknownName" && &missing_field[e.span.0..e.span.1] == "y"),
            "{errors:?}"
        );

        let wrong_type_receiver = "type R=struct { x: int; }; fn main(){print(R.x);}";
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

        let shadowed = "type Status=enum { ok }; fn main(){let Status={other:7};print(Status.ok);}";
        let errors = crate::check_all(shadowed.as_bytes()).err().unwrap();
        assert!(
            errors
                .iter()
                .any(|e| e.code == "UnknownName" && &shadowed[e.span.0..e.span.1] == "ok"),
            "{errors:?}"
        );

        let enum_value = "type Status=enum { ok }; fn main(){let s:Status=Status.ok;print(s.ok);}";
        let errors = crate::check_all(enum_value.as_bytes()).err().unwrap();
        assert!(
            errors
                .iter()
                .any(|e| e.code == "InvalidOperation" && &enum_value[e.span.0..e.span.1] == "ok"),
            "{errors:?}"
        );

        let scalar = "fn main(){let x=7;print(x.nope);}";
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
}
