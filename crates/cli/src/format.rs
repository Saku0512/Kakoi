//! Only whitespace between tokens may change. Keep comments in the token
//! stream, including which side of a line break they occupy.
use super::{Error, Temp, diagnostics, failed};
use kakoi_core::{Kind, Token, scan, validate, validate_declarations};
use std::{
    ffi::OsString,
    fs,
    io::{self, Read, Write},
    path::Path,
};

fn layout(tokens: &[Token<'_>]) -> String {
    let mut out = String::new();
    let mut indent = 0;
    let mut braces = Vec::new();
    let mut prev = "";
    let mut syntax_prev = "";
    let mut prev_inline_close = false;
    let mut can_call = false;
    let mut operand = false;
    let mut unary = false;
    let mut newline = false;
    let mut after_comment = false;
    for (index, t) in tokens.iter().enumerate() {
        let s = t.raw;
        if t.kind == Kind::End {
            break;
        }
        let comment = t.kind == Kind::Trivia;
        if comment && !s.starts_with('/') {
            newline |= s.contains('\n');
            continue;
        }
        let next = || {
            tokens[index + 1..]
                .iter()
                .filter(|token| token.kind != Kind::Trivia && token.kind != Kind::End)
                .map(|token| token.raw)
        };
        let mut following = next();
        let first = following.next();
        let second = following.next();
        let inline_open = s == "{"
            && (matches!(syntax_prev, "struct" | "enum" | "where")
                || first.is_some_and(|raw| second == Some(":") && raw != "fn")
                || first == Some("}") && matches!(syntax_prev, "=" | "return" | "(" | "," | ":"));
        let inline_close = s == "}" && braces.last() == Some(&true);
        if s == "}" && !inline_close {
            indent -= 1;
        }
        let line = if comment || after_comment {
            newline || prev.starts_with("//")
        } else {
            (matches!(prev, "{" | ";") && s != "}" && !braces.last().copied().unwrap_or(false))
                || prev == "}" && !prev_inline_close && s != "else"
                || s == "}" && !inline_close && prev != "{"
        };
        if !out.is_empty() {
            if line {
                out.push('\n');
                if s == "fn" && prev == ";" && indent == 0 {
                    out.push('\n');
                }
                for _ in 0..indent {
                    out.push_str("    ");
                }
            } else if comment || after_comment {
                out.push_str(if s.starts_with("//") { "  " } else { " " });
            } else if !(matches!(s, ")" | "]" | "[" | "," | ";" | ":" | "." | "::" | "..")
                || matches!(prev, "(" | "[" | "." | "::" | ".." | "?" | "!")
                || unary
                || s == "(" && can_call
                || prev == "{" && s == "}")
            {
                out.push(' ');
            }
        }
        out.push_str(s);
        if s == "{" {
            braces.push(inline_open);
        }
        if s == "{" && !inline_open {
            indent += 1;
        }
        if s == "}" {
            braces.pop();
        }
        if !comment {
            unary = s == "-" && !operand;
            can_call = t.kind == Kind::Word && !matches!(s, "if" | "for" | "in" | "return");
            operand = s != "return"
                && (matches!(
                    t.kind,
                    Kind::Word | Kind::Integer | Kind::Char(_) | Kind::Text(_)
                ) || matches!(s, ")" | "]"));
        }
        after_comment = comment;
        newline = false;
        prev = s;
        prev_inline_close = inline_close;
        if !comment {
            syntax_prev = s;
        }
    }
    out.push('\n');
    out
}

fn significant(t: &&Token<'_>) -> bool {
    t.kind != Kind::Trivia || t.raw.starts_with('/')
}

fn replace(file: &Path, original: &[u8], text: &str) -> io::Result<()> {
    let meta = file.symlink_metadata()?;
    if !meta.is_file() || meta.permissions().readonly() {
        return Err(io::Error::other(
            "expected a writable regular file with a single link",
        ));
    }
    let before = kakoi_platform::snapshot(file)?;
    if before.links != 1 {
        return Err(io::Error::other(
            "expected a writable regular file with a single link",
        ));
    }
    // Check write access without truncation. Stage in the same directory so
    // a failed write or rename leaves the original source intact.
    let _access = fs::OpenOptions::new().write(true).open(file)?;
    let parent = file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = Temp::make(parent)?;
    let path = temp.0.join("formatted");
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut staged = options.open(&path)?;
    staged.write_all(text.as_bytes())?;
    staged.set_permissions(meta.permissions())?;
    staged.sync_all()?;
    let now = file.symlink_metadata()?;
    if !now.is_file() || kakoi_platform::snapshot(file)? != before || fs::read(file)? != original {
        return Err(io::Error::other("file changed while formatting"));
    }
    fs::rename(path, file)
}

pub(super) fn run(
    args: &[OsString],
    mut json: bool,
    path: &mut Option<std::path::PathBuf>,
) -> Result<u8, Error> {
    let mut check = false;
    let mut declarations = false;
    let mut file = None;
    for arg in args {
        match arg.to_str() {
            Some("--declarations") if !declarations => declarations = true,
            Some("--check") if !check => check = true,
            Some(super::JSON_FLAG) if !json => json = true,
            _ if file.is_none() && (arg == "-" || !arg.as_encoded_bytes().starts_with(b"-")) => {
                file = Some(Path::new(arg));
            }
            _ => {
                return Err((
                    2,
                    "Usage: kakoi fmt [--check] [--declarations] [FILE|-]".into(),
                ));
            }
        }
    }
    let file = file.unwrap_or(Path::new("-"));
    *path = Some(file.to_owned());
    let stdin = file == Path::new("-");
    let src = if stdin {
        let mut bytes = vec![];
        io::stdin().read_to_end(&mut bytes).map_err(failed)?;
        bytes
    } else {
        let meta = file.symlink_metadata().map_err(failed)?;
        if !meta.is_file() {
            return Err(failed("expected a regular source file"));
        }
        fs::read(file).map_err(failed)?
    };
    let verify = if declarations {
        validate_declarations
    } else {
        validate
    };
    if let Err(errors) = verify(&src) {
        let _ = diagnostics::report(file, &src, &errors, json, diagnostics::Language::English);
        return Ok(diagnostics::status(errors[0].code));
    }
    let tokens = scan(&src).expect("validated source");
    let text = layout(&tokens);
    let bytes = text.as_bytes();
    if src != bytes {
        // Token budgets include whitespace. Recheck before emitting anything.
        verify(bytes).map_err(|errors| {
            (
                diagnostics::status(errors[0].code),
                format!("formatted source failed verification: {}", errors[0].code),
            )
        })?;
        let next = scan(bytes).expect("validated layout");
        if !tokens
            .iter()
            .filter(significant)
            .map(|t| (&t.kind, t.raw))
            .eq(next.iter().filter(significant).map(|t| (&t.kind, t.raw)))
            || layout(&next) != text
        {
            return Err(failed(
                "formatter could not preserve the token stream and stable layout",
            ));
        }
    }
    if check {
        return Ok(if src == bytes { 0 } else { 6 });
    }
    if stdin {
        let mut out = io::stdout().lock();
        out.write_all(bytes)
            .and_then(|_| out.flush())
            .map_err(kakoi_core::output_failure)?;
    } else if src != bytes {
        replace(file, &src, &text).map_err(failed)?;
    }
    Ok(0)
}
