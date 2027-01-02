//! Parse a submission with stored declarations in front of it. Only the
//! top-level statement list ends at EOF. Nested blocks use the file grammar.
use super::*;

impl Parser<'_> {
    pub(super) fn is_expression(&self) -> bool {
        let first = self.peek().raw;
        let next = self.tokens[self.pos + 1].raw;
        !(matches!(first, "let" | "var")
            || matches!(next, "=" | "+=" | "-=")
            || first == "print" && next == "(")
    }
}

impl<'a> Parser<'a> {
    fn session_declarations(&mut self, file: &mut File<'a>, stop: usize) -> Result<()> {
        while self.peek().span.0 < stop {
            if self.take("type") {
                if let Some(decl) = self.type_decl()? {
                    file.decls.push(decl);
                }
            } else if self.take("fn") {
                let name = self.name()?;
                let (parameters, result) = self.signature()?;
                let names = parameters.iter().map(|param| param.name).collect();
                let body = self.entry_body(names, true, false)?;
                if name.0 == "main" {
                    file.errors.push(
                        name.1
                            .error(DiagnosticCode::DuplicateBinding, "duplicate main")
                            .related(crate::repl::EXPORT, "first declaration"),
                    );
                }
                file.functions.push(Function {
                    name,
                    parameters,
                    result,
                    test: false,
                    body: Some(body),
                });
            } else {
                break;
            }
        }
        Ok(())
    }
}

// A submission has to reach the capture of its final bindings. Returns
// inside declared functions are handled by the ordinary module checker.
fn session_return(body: &[Stmt<'_>]) -> Option<Span> {
    body.iter().find_map(|stmt| match stmt {
        Stmt::Return(at, _) => Some(*at),
        Stmt::If(_, arms) => arms.iter().find_map(|arm| session_return(&arm.body)),
        Stmt::For(_, _, _, body) => session_return(body),
        _ => None,
    })
}

pub(crate) fn interactive<'a>(
    tokens: &'a [Token<'a>],
    values: &[Value],
    start: usize,
) -> Result<(File<'a>, usize)> {
    let mut p = Parser::new(tokens);
    let mut file = File {
        errors: vec![],
        decls: vec![],
        functions: vec![],
        families: vec![],
        family_gap: None,
        main: Some(crate::repl::EXPORT),
        entries: vec![],
        end: tokens.last().unwrap().span,
    };
    p.session_declarations(&mut file, start)?;
    let mut body = vec![];
    for value in values {
        // The session stores declaration heads with a dummy initializer.
        // Restore values as AST literals, including arbitrary integers and
        // strings that cannot be round-tripped through display text.
        let mut stmt = p.stmt()?;
        p.expect(";")?;
        let Stmt::Bind(_, _, _, expr) = &mut stmt else {
            return Err(p.syntax("expected binding"));
        };
        expr.node = Node::Lit(value.clone());
        body.push(stmt);
    }
    let before = p.pos;
    p.session_declarations(&mut file, usize::MAX)?;
    let end = if before == p.pos {
        start
    } else {
        p.tokens[p.pos - 1].span.1
    };
    let mut entry = p.entry_body(vec![], false, true)?;
    if let Some(error) = p.disabled.or(p.deferred) {
        return Err(error);
    }
    if !file.functions.is_empty() {
        // The implicit return needs a nonempty span, just like the capture.
        entry.end = crate::repl::EXPORT;
        if let Some(at) = session_return(&entry.body) {
            entry.gap.get_or_insert_with(|| at.gap("session return"));
        }
        // A bare void call is a statement. Value calls, like other
        // expressions, still display their result through the implicit print.
        let void: std::collections::HashSet<_> = file
            .functions
            .iter()
            .filter(|f| matches!(f.result, ReturnType::Void))
            .map(|f| f.name.0)
            .collect();
        for stmt in &mut entry.body {
            if let Stmt::Call(Name("", _), args) = stmt {
                if let Node::Call(name, inputs) = &mut args[0].node {
                    if void.contains(name.0) {
                        *stmt = Stmt::Call(*name, std::mem::take(inputs));
                    }
                }
            }
        }
    }
    body.append(&mut entry.body);
    entry.body = body;
    file.entries.push(entry);
    Ok((file, end))
}
