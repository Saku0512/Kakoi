//! In-memory compiler for the straight-line Kakoi subset.
#![forbid(unsafe_code)]
mod check;
pub mod ir;
mod lex;
mod parse;
pub use lex::{Kind, Token, scan};
pub use num_bigint::BigInt;

/// Both execution paths expose the same program-output failure to the shell.
pub fn output_failure(error: std::io::Error) -> (u8, String) {
    (5, format!("Kakoi output error: {error}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span(pub usize, pub usize);
#[derive(Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub span: Span,
    pub code: &'static str,
    pub message: String,
}
type Result<T> = std::result::Result<T, Diagnostic>;
impl Span {
    fn error(self, code: &'static str, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            span: self,
            code,
            message: message.into(),
        }
    }
    fn gap(self, feature: &str) -> Diagnostic {
        self.error(
            "UnsupportedCore",
            format!("{feature} is outside the v0.1 compiler subset"),
        )
    }
    fn limit(self) -> Diagnostic {
        self.error("ResourceLimit", "compiler work budget exceeded")
    }
}
pub fn check(bytes: &[u8]) -> Result<ir::Program> {
    let tokens = scan(bytes)?;
    let file = parse::file(&tokens)?;
    let program = check::lower(file)?;
    program
        .verify()
        .map_err(|message| Span(0, 0).error("InternalError", message))?;
    Ok(program)
}
