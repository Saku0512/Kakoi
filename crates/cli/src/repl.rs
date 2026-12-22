use super::{Error, diagnostics, failed};
use kakoi_core::{
    ir::RuntimeError,
    repl::{Session, Submission},
    sampling::Choices,
};
use std::io::{self, BufRead, IsTerminal, Write};

pub(super) fn run() -> Result<u8, Error> {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();
    let prompt = input.is_terminal() && io::stderr().is_terminal();
    let mut session = Session::default();
    let mut choices = Choices::from_env();
    let mut buffer = vec![];
    let mut status = 0;
    loop {
        if prompt {
            let mut err = io::stderr().lock();
            err.write_all(if buffer.is_empty() {
                b"kakoi> "
            } else {
                b"  ...> "
            })
            .and_then(|_| err.flush())
            .map_err(failed)?;
        }
        let start = buffer.len();
        if input.read_until(b'\n', &mut buffer).map_err(failed)? == 0 {
            if !buffer.is_empty() {
                return Err((1, "SyntaxError: incomplete input at end of session".into()));
            }
            break;
        }
        match buffer[start..].trim_ascii() {
            b":reset" if start == 0 => {
                session = Session::default();
                choices = Choices::from_env();
                buffer.clear();
                continue;
            }
            b":quit" if start == 0 => break,
            _ => {}
        }
        match session.submit(&buffer, &mut out, &mut choices) {
            Ok(Submission::Incomplete) => continue,
            Ok(Submission::Complete) => {}
            Ok(Submission::Rejected(errors)) => {
                let code = diagnostics::status(errors[0].code);
                diagnostics::report(
                    "<repl>".as_ref(),
                    &buffer,
                    &errors,
                    false,
                    diagnostics::Language::English,
                )
                .map_err(failed)?;
                if code == 5 {
                    return Ok(code);
                }
                status = 1;
            }
            Err(e) if e.get_ref().is_some_and(|cause| cause.is::<RuntimeError>()) => {
                writeln!(io::stderr().lock(), "Kakoi runtime error: {e}").map_err(failed)?;
                status = 1;
            }
            Err(e) => return Err(kakoi_core::output_failure(e)),
        }
        buffer.clear();
    }
    Ok(status)
}
