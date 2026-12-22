//! In-memory compiler for the scalar Kakoi subset.
#![forbid(unsafe_code)]
mod check;
pub mod integer_set;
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
pub struct Evidence {
    pub destination: String,
    pub expected: String,
    pub actual: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Related {
    pub span: Span,
    pub message: String,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub span: Span,
    /// Specification phase (1–7), or zero for compiler limitations and failures.
    pub phase: u8,
    pub evidence: Option<Box<Evidence>>,
    pub related: Vec<Related>,
    pub code: &'static str,
    pub message: String,
}
type Result<T> = std::result::Result<T, Diagnostic>;
impl Span {
    fn error(self, code: &'static str, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            span: self,
            phase: match code {
                "InvalidEncoding" | "InvalidToken" => 1,
                "SyntaxError" => 2,
                "UnsupportedExtension" => 3,
                "DuplicateBinding" | "InvalidEntry" | "UnknownType" | "UnknownName"
                | "DependencyCycle" | "InvalidDeclaration" => 4,
                "WrongArity" | "NotMutable" | "WrongType" | "InvalidOperation"
                | "InvalidPolicy" => 5,
                "ZeroDivisor" | "ConstraintViolation" | "InvalidDomain" => 6,
                _ => 0,
            },
            evidence: None,
            related: vec![],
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
impl Diagnostic {
    fn with_evidence(mut self, destination: &str, expected: String, actual: String) -> Self {
        self.evidence = Some(Box::new(Evidence {
            destination: destination.into(),
            expected,
            actual,
        }));
        self
    }

    fn in_flow(mut self, flow: bool) -> Self {
        if flow && self.phase == 6 {
            self.phase = 7;
        }
        self
    }

    fn related(mut self, span: Span, message: &str) -> Self {
        self.related.push(Related {
            span,
            message: message.into(),
        });
        self
    }

    // Only codes reachable in the scalar subset can tie here.
    fn order(&self) -> (u8, usize, usize, u8) {
        let tie = match self.code {
            "DuplicateBinding" | "WrongArity" | "ZeroDivisor" => 0,
            "InvalidEntry" | "NotMutable" | "ConstraintViolation" => 1,
            "UnknownType" | "WrongType" => 2,
            "UnknownName" | "InvalidOperation" => 3,
            "DependencyCycle" | "InvalidPolicy" => 4,
            _ => 5,
        };
        (self.phase, self.span.0, self.span.1, tie)
    }
}

/// The primary diagnostic is always the first record returned by check_all.
pub fn check(bytes: &[u8]) -> Result<ir::Program> {
    check_all(bytes).map_err(|errors| errors.into_iter().next().unwrap())
}

/// Check one executable. No partial program escapes on failure.
pub fn check_all(bytes: &[u8]) -> std::result::Result<ir::Program, Vec<Diagnostic>> {
    let source = lex::decode(bytes).map_err(|e| vec![e])?;
    let tokens = lex::scan_text(source).map_err(|e| vec![e])?;
    let file = parse::file(&tokens).map_err(|e| vec![e])?;
    let program = check::lower(file)?;
    program
        .verify_source(source)
        .map_err(|message| vec![Span(0, 0).error("InternalError", message)])?;
    Ok(program)
}
