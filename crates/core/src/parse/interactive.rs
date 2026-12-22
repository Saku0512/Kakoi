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

pub(crate) fn interactive<'a>(
    tokens: &'a [Token<'a>],
    values: &[Value],
    start: usize,
) -> Result<(File<'a>, usize)> {
    let mut p = Parser::new(tokens);
    let mut decls = vec![];
    let mut body = vec![];
    while p.peek().span.0 < start && p.take("type") {
        if let Some(decl) = p.type_decl()? {
            decls.push(decl);
        }
    }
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
    let mut end = start;
    while p.take("type") {
        if let Some(decl) = p.type_decl()? {
            decls.push(decl);
        }
        end = p.tokens[p.pos - 1].span.1;
    }
    body.extend(p.body(0, true)?);
    if let Some(error) = p.disabled.or(p.deferred) {
        return Err(error);
    }
    let entry = Entry {
        draw: p.draw,
        recovery: false,
        recover_gaps: p.recover_gaps,
        gap: None,
        type_uses: p.type_uses,
        parameters: vec![],
        body,
    };
    Ok((
        File {
            errors: vec![],
            decls,
            main: Some(crate::repl::EXPORT),
            entries: vec![entry],
            end: tokens.last().unwrap().span,
        },
        end,
    ))
}
