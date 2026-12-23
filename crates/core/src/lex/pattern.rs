//! Recognize the REGEX terminal without executing or compiling a pattern.
//! Scan the delimiter first so even a malformed body has a complete byte span.
use crate::{DiagnosticCode, Result, Span};
use std::str::Chars;

pub(super) fn end(source: &str, start: usize) -> Result<usize> {
    let mut escaped = false;
    for (i, ch) in source[start + 1..].char_indices() {
        let pos = start + 1 + i;
        match ch {
            '\r' | '\n' => {
                return Err(
                    Span(start, pos).error(DiagnosticCode::InvalidToken, "unterminated pattern")
                );
            }
            '/' if !escaped => {
                let body = &source[start + 1..pos];
                if !valid(body) {
                    return Err(Span(start, pos + 1)
                        .error(DiagnosticCode::InvalidToken, "malformed pattern"));
                }
                return Ok(pos + 1);
            }
            _ => escaped = ch == '\\' && !escaped,
        }
    }
    Err(Span(start, source.len()).error(DiagnosticCode::InvalidToken, "unterminated pattern"))
}

fn take(input: &mut Chars<'_>, ch: char) -> bool {
    if input.as_str().starts_with(ch) {
        input.next();
        true
    } else {
        false
    }
}

fn escaped(input: &mut Chars<'_>) -> Option<char> {
    match input.next()? {
        'n' => Some('\n'),
        'r' => Some('\r'),
        't' => Some('\t'),
        ch if r".^$|?*+()[]{}-/\".contains(ch) => Some(ch),
        'u' if take(input, '{') => {
            let mut n = 0;
            for i in 0..=6 {
                if i > 0 && take(input, '}') {
                    return char::from_u32(n);
                }
                n = n * 16 + input.next()?.to_digit(16)?;
            }
            None
        }
        _ => None,
    }
}

fn class_char(input: &mut Chars<'_>) -> Option<char> {
    match input.next()? {
        '\\' => escaped(input),
        '-' | ']' => None,
        ch => Some(ch),
    }
}
fn class(input: &mut Chars<'_>) -> Option<()> {
    take(input, '^');
    loop {
        let first = class_char(input)?;
        if take(input, '-') && class_char(input)? < first {
            return None;
        }
        if take(input, ']') {
            return Some(());
        }
    }
}

// Compare decimal counts directly. Quantifiers can exceed machine integers.
fn count<'a>(input: &mut Chars<'a>) -> Option<&'a str> {
    let before = input.as_str();
    while input
        .as_str()
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_digit)
    {
        input.next();
    }
    let n = before.len() - input.as_str().len();
    (n > 0).then(|| before[..n].trim_start_matches('0'))
}
fn repetition(input: &mut Chars<'_>) -> Option<()> {
    let lo = count(input)?;
    if take(input, ',') && !input.as_str().starts_with('}') {
        let hi = count(input)?;
        if (lo.len(), lo) > (hi.len(), hi) {
            return None;
        }
    }
    take(input, '}').then_some(())
}

fn valid(body: &str) -> bool {
    let mut input = body.chars();
    take(&mut input, '^');
    // Groups all require a nonempty final branch. Closing a group supplies
    // an atom to its parent, so validation needs only a nesting counter.
    let mut depth = 0usize;
    let mut has_atom = false;
    while let Some(ch) = input.next() {
        match ch {
            '$' if input.as_str().is_empty() => break,
            '^' | '$' | '?' | '*' | '+' | ']' | '{' | '}' => return false,
            '(' => {
                depth += 1;
                has_atom = false;
                continue;
            }
            ')' => {
                if depth == 0 || !has_atom {
                    return false;
                }
                depth -= 1;
            }
            '|' => {
                if !has_atom {
                    return false;
                }
                has_atom = false;
                continue;
            }
            '[' if class(&mut input).is_none() => return false,
            '\\' if escaped(&mut input).is_none() => return false,
            _ => {}
        }
        has_atom = true;
        if take(&mut input, '{') {
            if repetition(&mut input).is_none() {
                return false;
            }
        } else if matches!(input.clone().next(), Some('?' | '*' | '+')) {
            input.next();
        }
    }
    depth == 0 && has_atom
}
