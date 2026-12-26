//! Scan and parse the regular pattern terminal without expanding repetitions.
use crate::{DiagnosticCode, Result, Span};
use std::str::Chars;
use std::sync::Arc;

/// A flat representation keeps even deeply nested groups safe to traverse and drop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    /// Original interior, retained for the language's structural identity rule.
    pub source: Arc<str>,
    pub parts: Vec<PatternPart>,
    pub anchored_start: bool,
    pub anchored_end: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternPart {
    Atom(PatternAtom),
    GroupStart,
    GroupEnd,
    Alternative,
    Repeat(Repetition),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternAtom {
    Literal(char),
    Any,
    Class {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
}

/// Counts are decimal strings: valid counts are not limited to machine integers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repetition {
    pub min: String,
    pub max: Option<String>,
}

const MAX_PATTERN_BYTES: usize = 1_048_576;

pub(super) fn scan(source: &str, start: usize) -> Result<(usize, Pattern)> {
    let mut escaped = false;
    for (i, ch) in source[start + 1..].char_indices() {
        let pos = start + 1 + i;
        if pos - start > MAX_PATTERN_BYTES {
            return Err(Span(start, pos).limit());
        }
        match ch {
            '\r' | '\n' => {
                return Err(
                    Span(start, pos).error(DiagnosticCode::InvalidToken, "unterminated pattern")
                );
            }
            '/' if !escaped => {
                let body = &source[start + 1..pos];
                let parsed = parse(body).ok_or_else(|| {
                    Span(start, pos + 1).error(DiagnosticCode::InvalidToken, "malformed pattern")
                })?;
                return Ok((pos + 1, parsed));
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
fn class(input: &mut Chars<'_>) -> Option<PatternAtom> {
    let negated = take(input, '^');
    let mut ranges = Vec::new();
    loop {
        let first = class_char(input)?;
        let last = if take(input, '-') {
            class_char(input)?
        } else {
            first
        };
        if last < first {
            return None;
        }
        ranges.push((first, last));
        if take(input, ']') {
            return Some(PatternAtom::Class { negated, ranges });
        }
    }
}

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
    (n > 0).then(|| {
        let normalized = before[..n].trim_start_matches('0');
        if normalized.is_empty() {
            "0"
        } else {
            normalized
        }
    })
}
fn repetition(input: &mut Chars<'_>) -> Option<Repetition> {
    let lo = count(input)?;
    let hi = if take(input, ',') {
        if input.as_str().starts_with('}') {
            None
        } else {
            Some(count(input)?)
        }
    } else {
        Some(lo)
    };
    if hi.is_some_and(|hi| (lo.len(), lo) > (hi.len(), hi)) || !take(input, '}') {
        return None;
    }
    Some(Repetition {
        min: lo.to_owned(),
        max: hi.map(str::to_owned),
    })
}

pub(crate) fn parse(body: &str) -> Option<Pattern> {
    let mut input = body.chars();
    let anchored_start = take(&mut input, '^');
    let mut anchored_end = false;
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut has_atom = false;
    while let Some(ch) = input.next() {
        match ch {
            '$' if input.as_str().is_empty() => {
                anchored_end = true;
                break;
            }
            '^' | '$' | '?' | '*' | '+' | ']' | '{' | '}' => return None,
            '(' => {
                depth += 1;
                has_atom = false;
                parts.push(PatternPart::GroupStart);
                continue;
            }
            ')' => {
                if depth == 0 || !has_atom {
                    return None;
                }
                depth -= 1;
                parts.push(PatternPart::GroupEnd);
            }
            '|' => {
                if !has_atom {
                    return None;
                }
                has_atom = false;
                parts.push(PatternPart::Alternative);
                continue;
            }
            '[' => parts.push(PatternPart::Atom(class(&mut input)?)),
            '\\' => parts.push(PatternPart::Atom(PatternAtom::Literal(escaped(
                &mut input,
            )?))),
            '.' => parts.push(PatternPart::Atom(PatternAtom::Any)),
            ch => parts.push(PatternPart::Atom(PatternAtom::Literal(ch))),
        }
        has_atom = true;
        let repeat = if take(&mut input, '{') {
            Some(repetition(&mut input)?)
        } else {
            match input.clone().next() {
                Some('?') => {
                    input.next();
                    Some(Repetition {
                        min: "0".into(),
                        max: Some("1".into()),
                    })
                }
                Some('*') => {
                    input.next();
                    Some(Repetition {
                        min: "0".into(),
                        max: None,
                    })
                }
                Some('+') => {
                    input.next();
                    Some(Repetition {
                        min: "1".into(),
                        max: None,
                    })
                }
                _ => None,
            }
        };
        if let Some(repeat) = repeat {
            parts.push(PatternPart::Repeat(repeat));
        }
    }
    (depth == 0 && has_atom).then_some(Pattern {
        source: body.into(),
        parts,
        anchored_start,
        anchored_end,
    })
}
