//! Incremental scalar sessions. Store declarations and committed values,
//! never previous user expressions, output, branches or draws.
use crate::{Diagnostic, Span, check, ir::Value, lex, parse, sampling::Choices};
use std::io::{self, Write};

// The synthetic leading newline cannot be a user instruction.
pub(crate) const EXPORT: Span = Span(0, 1);

#[derive(Default)]
pub struct Session {
    types: String,
    bindings: String,
    values: Vec<Value>,
}

pub enum Submission {
    Complete,
    Incomplete,
    Rejected(Vec<Diagnostic>),
}

fn rejected(mut errors: Vec<Diagnostic>, start: usize) -> Submission {
    // Rebase the primary locations to the entry. A saved binding has no
    // source line in this submission.
    for e in &mut errors {
        e.span = Span(
            e.span.0.saturating_sub(start),
            e.span.1.saturating_sub(start),
        );
        let mut index = 0;
        e.related.retain_mut(|note| {
            if note.span.0 < start {
                // Never attribute a declaration from history to line 1.
                if note.span == EXPORT {
                    e.message.push_str(" (the session has an implicit main)");
                } else {
                    e.message
                        .push_str(&format!(" ({} in an earlier entry)", note.message));
                }
                e.note_details.remove(index);
                return false;
            }
            note.span = Span(note.span.0 - start, note.span.1 - start);
            index += 1;
            true
        });
    }
    Submission::Rejected(errors)
}

impl Session {
    pub fn submit(
        &mut self,
        input: &[u8],
        out: impl Write,
        choices: &mut Choices,
    ) -> io::Result<Submission> {
        let text = match lex::decode(input) {
            Ok(text) => text,
            Err(e) => return Ok(Submission::Rejected(vec![e])),
        };
        let mut source = format!("\n{}{}", self.types, self.bindings);
        let start = source.len();
        source.push_str(text);
        let tokens = match lex::scan_text(&source) {
            Ok(tokens) => tokens,
            Err(e) if e.message == "unterminated comment" => return Ok(Submission::Incomplete),
            Err(e) => return Ok(rejected(vec![e], start)),
        };
        let (file, end) = match parse::interactive(&tokens, &self.values, start) {
            Ok(parsed) => parsed,
            Err(e) if e.code == "SyntaxError" && e.span.0 == source.len() => {
                return Ok(Submission::Incomplete);
            }
            Err(e) => return Ok(rejected(vec![e], start)),
        };
        // Retain explicit annotations verbatim, including inline restrictions.
        // For inferred types the checker supplies any nominal identity.
        let mut bindings = vec![];
        for stmt in &file.entries[0].body {
            if let parse::Stmt::Bind(mutable, name, annotation, rhs) = stmt {
                let keyword = if *mutable { "var" } else { "let" };
                let head = match annotation {
                    parse::Annotation::Scalar(_) => Some(&source[name.1.1..rhs.span.0]),
                    _ => None,
                };
                bindings.push((keyword, name.0, head));
            }
        }
        let mut names = vec![];
        let program = match check::lower_with_exports(file, Some(&mut names)) {
            Ok(program) => program,
            Err(errors) => return Ok(rejected(errors, start)),
        };
        program.verify_source(&source).map_err(io::Error::other)?;
        let values = program.execute(out, choices, Some(EXPORT))?;
        if values.len() != bindings.len() || names.len() != bindings.len() {
            return Err(io::Error::other("incorrect session result count"));
        }
        let mut declarations = String::new();
        for ((keyword, name, head), nominal) in bindings.into_iter().zip(names) {
            declarations.push_str(keyword);
            declarations.push(' ');
            declarations.push_str(name);
            if let Some(head) = head {
                declarations.push_str(head);
            } else {
                if let Some(ty) = nominal {
                    declarations.push(':');
                    declarations.push_str(&ty);
                }
                declarations.push('=');
            }
            declarations.push_str("0;\n");
        }
        if end > start {
            self.types.push_str(&source[start..end]);
            self.types.push('\n');
        }
        self.bindings = declarations;
        self.values = values;
        Ok(Submission::Complete)
    }
}
