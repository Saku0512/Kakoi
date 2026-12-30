use crate::{DiagnosticCode, Result, Span};
pub(crate) mod matcher;
pub(crate) mod pattern;
pub use matcher::PatternLimit;
pub use pattern::{Pattern, PatternAtom, PatternPart, Repetition};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Word,
    Integer,
    Float(crate::Binary64),
    Char(char),
    Pattern(Pattern),
    Text(String),
    Symbol,
    Trivia,
    End,
}
#[derive(Debug, Clone)]
pub struct Token<'a> {
    pub kind: Kind,
    pub raw: &'a str,
    pub span: Span,
}

fn quoted(s: &str, start: usize) -> Result<(usize, String)> {
    let mut chars = s[start..].char_indices();
    let quote = chars.next().unwrap().1;
    let mut value = String::new();
    let bad = |end| {
        Span(start, end).error(
            DiagnosticCode::InvalidToken,
            "malformed quoted literal or escape",
        )
    };
    while let Some((offset, c)) = chars.next() {
        let end = start + offset + c.len_utf8();
        if c == quote {
            if quote == '\'' && value.chars().count() != 1 {
                return Err(bad(end));
            }
            return Ok((end, value));
        }
        value.push(match c {
            '\n' | '\r' => return Err(bad(end)),
            '\\' => match chars.next().map(|(_, c)| c) {
                Some(c @ ('\\' | '"' | '\'')) => c,
                Some('n') => '\n',
                Some('r') => '\r',
                Some('t') => '\t',
                Some('u') => {
                    if chars.next().map(|(_, c)| c) != Some('{') {
                        return Err(bad(s.len() - chars.as_str().len()));
                    }
                    // Include the first offending scalar in the byte span, even
                    // for a non-ASCII digit. Stop at the seventh hex digit.
                    let mut n = 0;
                    let mut digits = 0;
                    loop {
                        let Some((_, ch)) = chars.next() else {
                            return Err(bad(s.len()));
                        };
                        if ch == '}' && digits > 0 {
                            break;
                        }
                        let Some(digit) = ch.to_digit(16).filter(|_| digits < 6) else {
                            return Err(bad(s.len() - chars.as_str().len()));
                        };
                        n = n * 16 + digit;
                        digits += 1;
                    }
                    char::from_u32(n).ok_or_else(|| bad(s.len() - chars.as_str().len()))?
                }
                _ => return Err(bad(s.len() - chars.as_str().len())),
            },
            _ => c,
        });
    }
    Err(bad(s.len()))
}

/// Retain separators for source tooling. All positions refer to original bytes.
pub fn scan(bytes: &[u8]) -> Result<Vec<Token<'_>>> {
    scan_text(decode(bytes)?)
}

pub(crate) fn decode(bytes: &[u8]) -> Result<&str> {
    std::str::from_utf8(bytes).map_err(|e| {
        let i = e.valid_up_to();
        Span(i, e.error_len().map_or(bytes.len(), |n| i + n))
            .error(DiagnosticCode::InvalidEncoding, "expected UTF-8")
    })
}

pub(crate) fn scan_text(s: &str) -> Result<Vec<Token<'_>>> {
    let bytes = s.as_bytes();
    let mut tokens = Vec::new();
    // Only an immediate constraint key introduces a pattern. Track nested
    // delimiters so a parameter or record field called pattern stays an ID.
    let mut delimiters = Vec::new();
    let mut recent = ["", "", ""];
    let mut angles = 0usize;
    let mut i = 0;
    while i < s.len() {
        let start = i;
        if tokens.len() >= 262144 {
            return Err(Span(i, i).limit());
        }
        let rest = &s[i..];
        let kind = match bytes[i] {
            b' ' | b'\t' | b'\n' => {
                i += rest
                    .bytes()
                    .take_while(|b| matches!(b, b' ' | b'\t' | b'\n'))
                    .count();
                Kind::Trivia
            }
            b'\r' if rest.starts_with("\r\n") => {
                i += 2;
                Kind::Trivia
            }
            b'/' if delimiters.last() == Some(&"[")
                && matches!(recent, ["[" | ",", "pattern", ":"]) =>
            {
                let (end, parsed) = pattern::scan(s, i)?;
                i = end;
                Kind::Pattern(parsed)
            }
            b'/' if rest.starts_with("//") => {
                i += rest.find(['\r', '\n']).unwrap_or(rest.len());
                Kind::Trivia
            }
            b'/' if rest.starts_with("/*") => {
                i += 4 + rest[2..].find("*/").ok_or_else(|| {
                    Span(i, s.len()).error(DiagnosticCode::InvalidToken, "unterminated comment")
                })?;
                Kind::Trivia
            }
            b'\'' | b'"' => {
                let (end, value) = quoted(s, i)?;
                i = end;
                if bytes[start] == b'\'' {
                    Kind::Char(value.chars().next().expect("one validated scalar"))
                } else {
                    Kind::Text(value)
                }
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                i += rest
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                    .count();
                Kind::Word
            }
            b'0'..=b'9' => {
                i += rest.bytes().take_while(u8::is_ascii_digit).count();
                if bytes.get(i) == Some(&b'.') && bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
                    i += 1 + s[i + 1..].bytes().take_while(u8::is_ascii_digit).count();
                    let value: f64 = s[start..i].parse().expect("decimal digits and point");
                    if value.is_infinite() {
                        return Err(Span(start, i).error(
                            DiagnosticCode::InvalidToken,
                            "float literal rounds to infinity",
                        ));
                    }
                    Kind::Float(crate::Binary64::new(value))
                } else {
                    Kind::Integer
                }
            }
            b'>' if angles > 0 => {
                angles -= 1;
                i += 1;
                Kind::Symbol
            }
            _ => {
                if let Some(op) = [
                    "..", "=>", "->", "+=", "-=", "==", "!=", "<=", ">=", "&&", "||", "::",
                ]
                .into_iter()
                .find(|op| rest.starts_with(op))
                {
                    i += op.len();
                } else if b"[](){}:;,=+-*/%!<>.|&\\?@".contains(&bytes[i]) {
                    i += 1;
                } else {
                    return Err(Span(i, i + rest.chars().next().unwrap().len_utf8())
                        .error(DiagnosticCode::InvalidToken, "unexpected character"));
                }
                Kind::Symbol
            }
        };
        let raw = &s[start..i];
        if kind != Kind::Trivia {
            match raw {
                "[" | "(" | "{" => delimiters.push(raw),
                "]" | ")" | "}" => {
                    delimiters.pop();
                }
                "<" if recent[2] == "array" => angles += 1,
                _ => {}
            }
            recent = [recent[1], recent[2], raw];
        }
        tokens.push(Token {
            raw,
            kind,
            span: Span(start, i),
        });
    }
    tokens.push(Token {
        raw: "",
        kind: Kind::End,
        span: Span(i, i),
    });
    Ok(tokens)
}
