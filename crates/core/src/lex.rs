use crate::{Result, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Word,
    Integer,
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
    let bad = |end| Span(start, end).error("InvalidToken", "malformed quoted literal or escape");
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
                    let hex = chars.as_str();
                    let count = hex.bytes().take_while(u8::is_ascii_hexdigit).count();
                    if !(1..=6).contains(&count) || hex.as_bytes().get(count) != Some(&b'}') {
                        return Err(bad(s.len() - hex.len() + count));
                    }
                    chars.nth(count);
                    let n = u32::from_str_radix(&hex[..count], 16).unwrap();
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
    let s = std::str::from_utf8(bytes).map_err(|e| {
        let i = e.valid_up_to();
        Span(i, e.error_len().map_or(bytes.len(), |n| i + n))
            .error("InvalidEncoding", "expected UTF-8")
    })?;
    let mut tokens = Vec::new();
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
            b'/' if rest.starts_with("//") => {
                i += rest.find(['\r', '\n']).unwrap_or(rest.len());
                Kind::Trivia
            }
            b'/' if rest.starts_with("/*") => {
                i += 4 + rest[2..].find("*/").ok_or_else(|| {
                    Span(i, s.len()).error("InvalidToken", "unterminated comment")
                })?;
                Kind::Trivia
            }
            b'\'' | b'"' => {
                let (end, value) = quoted(s, i)?;
                if bytes[i] == b'\'' {
                    return Err(Span(i, end).gap("char"));
                }
                i = end;
                Kind::Text(value)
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
                    return Err(Span(
                        start,
                        i + 1 + s[i + 1..].bytes().take_while(u8::is_ascii_digit).count(),
                    )
                    .gap("float"));
                }
                Kind::Integer
            }
            _ => {
                if let Some(op) = [
                    "..", "=>", "->", "+=", "-=", "==", "!=", "<=", ">=", "&&", "||", "::",
                ]
                .into_iter()
                .find(|op| rest.starts_with(op))
                {
                    i += op.len();
                    if matches!(op, "&&" | "||") {
                        return Err(Span(start, i).gap("short-circuit logic"));
                    }
                } else if b"[](){}:;,=+-*/%!<>.|&\\?@".contains(&bytes[i]) {
                    i += 1;
                    if bytes[start] == b'@' {
                        return Err(
                            Span(start, i).error("UnsupportedExtension", "attributes are disabled")
                        );
                    }
                    if bytes[start] == b'?' {
                        return Err(Span(start, i).gap("draws"));
                    }
                } else {
                    return Err(Span(i, i + rest.chars().next().unwrap().len_utf8())
                        .error("InvalidToken", "unexpected character"));
                }
                Kind::Symbol
            }
        };
        tokens.push(Token {
            raw: &s[start..i],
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
