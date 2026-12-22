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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    ranks: Box<[u32]>,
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
                "ZeroDivisor" | "ConstraintViolation" | "InvalidDomain" | "MissingEvidence" => 6,
                _ => 0,
            },
            evidence: None,
            related: vec![],
            ranks: Box::default(),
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

    fn set_ranks(&mut self, ranks: &[u32]) {
        if self.phase == 7 && !ranks.is_empty() && self.ranks.is_empty() {
            self.ranks = ranks.into();
            self.related.push(Related {
                span: self.span,
                message: format!("zero-based loop ranks {ranks:?}"),
            });
        }
    }

    fn order(&self) -> (u8, usize, usize, &[u32], u8) {
        let tie = match self.code {
            "DuplicateBinding" | "WrongArity" | "ZeroDivisor" => 0,
            "InvalidEntry" | "NotMutable" | "InvalidDomain" => 1,
            "UnknownType" | "WrongType" | "ConstraintViolation" => 2,
            "UnknownName" | "InvalidOperation" | "MissingEvidence" => 3,
            "DependencyCycle" | "InvalidPolicy" => 4,
            _ => 5,
        };
        (self.phase, self.span.0, self.span.1, &self.ranks, tie)
    }
}

/// The primary diagnostic is always the first record returned by check_all.
pub fn check(bytes: &[u8]) -> Result<ir::Program> {
    check_all(bytes).map_err(|errors| errors.into_iter().next().unwrap())
}

/// Check one executable. No partial program escapes on failure.
pub fn check_all(bytes: &[u8]) -> std::result::Result<ir::Program, Vec<Diagnostic>> {
    analyze(bytes, false)?
        .ok_or_else(|| vec![Span(0, 0).error("InternalError", "missing executable program")])
}

/// Validate source without requesting executable code. Single integer and
/// Boolean draws can supply static facts before runtime sampling is available.
pub fn validate(bytes: &[u8]) -> std::result::Result<(), Vec<Diagnostic>> {
    analyze(bytes, true).map(drop)
}

fn analyze(
    bytes: &[u8],
    static_only: bool,
) -> std::result::Result<Option<ir::Program>, Vec<Diagnostic>> {
    let source = lex::decode(bytes).map_err(|e| vec![e])?;
    let tokens = lex::scan_text(source).map_err(|e| vec![e])?;
    let file = parse::file(&tokens).map_err(|e| vec![e])?;
    let Some(program) = check::lower(file, static_only)? else {
        return Ok(None);
    };
    program
        .verify_source(source)
        .map_err(|message| vec![Span(0, 0).error("InternalError", message)])?;
    Ok(Some(program))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_ties_compare_outer_then_inner_rank_before_code() {
        let error = |code, ranks: &[u32]| {
            let mut d = Span(10, 11).error(code, "").in_flow(true);
            d.set_ranks(ranks);
            d
        };
        let early = error("MissingEvidence", &[0, 9]);
        let late = error("ZeroDivisor", &[1, 0]);
        assert!(early.order() < late.order());
        assert!(error("ConstraintViolation", &[0, 8]).order() < early.order());
        assert!(error("ConstraintViolation", &[0, 9]).order() < early.order());
        assert!(Span(100, 101).error("InvalidDomain", "").order() < early.order());
    }
}
