//! In-memory compiler for the scalar Kakoi subset.
#![forbid(unsafe_code)]
mod binary64;
mod check;
pub use binary64::Binary64;
pub mod integer_set;
pub mod ir;
mod lex;
mod odds;
mod parse;
mod rational_set;
pub mod repl;
pub mod sampling;
pub use lex::{Kind, Pattern, PatternAtom, PatternLimit, PatternPart, Repetition, Token, scan};
pub use num_bigint::BigInt;
pub type Rational = num_rational::Ratio<BigInt>;

/// Both execution paths expose the same program-output failure to the shell.
pub fn output_failure(error: std::io::Error) -> (u8, String) {
    (5, format!("Kakoi output error: {error}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span(pub usize, pub usize);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub destination: String,
    pub expected: String,
    pub actual: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Related {
    pub span: Span,
    pub message: String,
}

// Preserve data behind the stable English related messages for other renderers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct NoteDetail {
    ranks: Box<[u32]>,
    evidence: Option<Box<Evidence>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub span: Span,
    /// Specification phase (1–7), or zero for compiler limitations and failures.
    pub phase: u8,
    pub evidence: Option<Box<Evidence>>,
    pub related: Vec<Related>,
    note_details: Vec<NoteDetail>,
    pub code: &'static str,
    pub message: String,
}
// Register each source code once. A new variant also needs an exhaustive
// match in the CLI's offline reference and Japanese renderer.
macro_rules! source_codes {
    ($($code:ident => $phase:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum DiagnosticCode { $($code),+ }

        impl DiagnosticCode {
            pub const ALL: &'static [Self] = &[$(Self::$code),+];

            pub const fn name(self) -> &'static str {
                match self { $(Self::$code => stringify!($code)),+ }
            }

            pub fn from_name(name: &str) -> Option<Self> {
                match name { $(stringify!($code) => Some(Self::$code),)+ _ => None }
            }

            fn phase(self) -> u8 {
                match self { $(Self::$code => $phase),+ }
            }
        }
    };
}

source_codes! {
    InvalidEncoding => 1, InvalidToken => 1,
    SyntaxError => 2, MissingType => 2, ObsoleteSyntax => 2,
    UnsupportedExtension => 3,
    DuplicateBinding => 4, InvalidEntry => 4, UnknownType => 4, UnknownName => 4,
    DependencyCycle => 4, InvalidDeclaration => 4,
    WrongArity => 5, NotMutable => 5, WrongType => 5, InvalidOperation => 5, InvalidPolicy => 5, InvalidEffect => 5,
    ZeroDivisor => 6, InvalidDomain => 6, InvalidCorrection => 6, ConstraintViolation => 6, MissingEvidence => 6, PredicateError => 6,
    MissingReturn => 7, InvalidOrigin => 7,
    InvalidOdds => 6,
    UnsupportedCore => 0, ResourceLimit => 0, InternalError => 0,
}

type Result<T> = std::result::Result<T, Diagnostic>;
impl Span {
    fn error(self, code: DiagnosticCode, message: impl Into<String>) -> Diagnostic {
        Diagnostic {
            span: self,
            phase: code.phase(),
            evidence: None,
            related: vec![],
            note_details: vec![],
            code: code.name(),
            message: message.into(),
        }
    }
    fn gap(self, feature: &str) -> Diagnostic {
        self.error(
            DiagnosticCode::UnsupportedCore,
            format!("{feature} is outside the supported compiler subset"),
        )
    }
    fn limit(self) -> Diagnostic {
        self.error(
            DiagnosticCode::ResourceLimit,
            "compiler work budget exceeded",
        )
    }
}
impl Diagnostic {
    fn recode(mut self, code: DiagnosticCode) -> Self {
        self.code = code.name();
        self.phase = code.phase();
        self
    }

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

    fn push_related(&mut self, note: Related, detail: NoteDetail) {
        self.related.push(note);
        self.note_details.push(detail);
    }

    /// Loop positions and any distinct evidence for a related message.
    pub fn related_details(&self, index: usize) -> (&[u32], Option<&Evidence>) {
        self.note_details
            .get(index)
            .map_or((&[], None), |n| (&n.ranks, n.evidence.as_deref()))
    }

    fn related(mut self, span: Span, message: &str) -> Self {
        self.push_related(
            Related {
                span,
                message: message.into(),
            },
            NoteDetail::default(),
        );
        self
    }

    fn ranks(&self) -> &[u32] {
        self.note_details
            .iter()
            .find(|n| !n.ranks.is_empty())
            .map_or(&[], |n| &n.ranks)
    }

    fn set_ranks(&mut self, ranks: &[u32]) {
        if self.phase == 7 && !ranks.is_empty() && self.ranks().is_empty() {
            self.push_related(
                Related {
                    span: self.span,
                    message: format!("zero-based loop ranks {ranks:?}"),
                },
                NoteDetail {
                    ranks: ranks.into(),
                    evidence: None,
                },
            );
        }
    }

    fn order(&self) -> (u8, usize, usize, &[u32], u8) {
        let tie = match self.code {
            "DuplicateBinding" | "WrongArity" | "ZeroDivisor" => 0,
            "InvalidEntry" | "NotMutable" | "InvalidDomain" => 1,
            "UnknownType" | "WrongType" | "ConstraintViolation" => 2,
            "UnknownName" | "InvalidOperation" | "MissingEvidence" => 3,
            "DependencyCycle" | "InvalidPolicy" => 4,
            "MissingReturn" => 10,
            _ => 5,
        };
        (self.phase, self.span.0, self.span.1, self.ranks(), tie)
    }
}

/// The primary diagnostic is always the first record returned by check_all.
pub fn check(bytes: &[u8]) -> Result<ir::Program> {
    check_all(bytes).map_err(|errors| errors.into_iter().next().unwrap())
}

/// Check one executable. No partial program escapes on failure.
pub fn check_all(bytes: &[u8]) -> std::result::Result<ir::Program, Vec<Diagnostic>> {
    let source = lex::decode(bytes).map_err(|e| vec![e])?;
    if source.contains("odds") {
        let tokens = lex::scan_text(source).map_err(|e| vec![e])?;
        let file = parse::file(&tokens).map_err(|e| vec![e])?;
        let (skeleton, skeleton_replacements) = odds::erase(source).map_err(|e| vec![e])?;
        let independent = if skeleton_replacements.is_empty() {
            None
        } else {
            check_plain(&skeleton).err().map(|mut errors| {
                odds::remap_errors(&mut errors, &skeleton_replacements);
                errors
            })
        };
        let (expanded, replacements) = odds::expand(source, &file).map_err(|error| {
            independent
                .filter(|errors| errors[0].phase <= 5 && errors[0].order() <= error.order())
                .unwrap_or_else(|| vec![error])
        })?;
        if !replacements.is_empty() {
            let mut program = check_plain(&expanded).map_err(|mut errors| {
                odds::remap_errors(&mut errors, &replacements);
                errors
            })?;
            odds::remap_program(&mut program, &replacements);
            program.verify_source(source).map_err(|message| {
                vec![Span(0, 0).error(DiagnosticCode::InternalError, message)]
            })?;
            return Ok(program);
        }
    }
    check_plain(source)
}

fn check_plain(source: &str) -> std::result::Result<ir::Program, Vec<Diagnostic>> {
    let tokens = lex::scan_text(source).map_err(|e| vec![e])?;
    let file = parse::file(&tokens).map_err(|e| vec![e])?;
    let program = check::lower(file)?;
    program
        .verify_source(source)
        .map_err(|message| vec![Span(0, 0).error(DiagnosticCode::InternalError, message)])?;
    Ok(program)
}

/// Validate with the same KIR verification and work limits as a build.
/// Neither path executes the program or consumes choices.
pub fn validate(bytes: &[u8]) -> std::result::Result<(), Vec<Diagnostic>> {
    check_all(bytes).map(drop)
}

/// Validate one source file through decoding, scanning, and parsing only.
///
/// Project compilation uses this before composing independently parsed
/// modules so punctuation in one file can never complete a declaration in
/// another file.
pub fn validate_syntax(bytes: &[u8]) -> std::result::Result<(), Vec<Diagnostic>> {
    let source = lex::decode(bytes).map_err(|error| vec![error])?;
    let tokens = lex::scan_text(source).map_err(|error| vec![error])?;
    parse::file(&tokens).map(drop).map_err(|error| vec![error])
}

/// Check declarations and every function body without requiring an executable
/// entry point or generating KIR.
pub fn validate_declarations(bytes: &[u8]) -> std::result::Result<(), Vec<Diagnostic>> {
    let source = lex::decode(bytes).map_err(|e| vec![e])?;
    let tokens = lex::scan_text(source).map_err(|e| vec![e])?;
    let file = parse::file(&tokens).map_err(|e| vec![e])?;
    if source.contains("odds") {
        let (skeleton, skeleton_replacements) = odds::erase(source).map_err(|e| vec![e])?;
        let independent = if skeleton_replacements.is_empty() {
            None
        } else {
            let skeleton_tokens = lex::scan_text(&skeleton).map_err(|e| vec![e])?;
            let skeleton_file = parse::file(&skeleton_tokens).map_err(|e| vec![e])?;
            check::declarations_only(skeleton_file)
                .err()
                .map(|mut errors| {
                    odds::remap_errors(&mut errors, &skeleton_replacements);
                    errors
                })
        };
        let (expanded, replacements) = odds::expand(source, &file).map_err(|error| {
            independent
                .filter(|errors| errors[0].phase <= 5 && errors[0].order() <= error.order())
                .unwrap_or_else(|| vec![error])
        })?;
        if !replacements.is_empty() {
            let expanded_tokens = lex::scan_text(&expanded).map_err(|e| vec![e])?;
            let expanded_file = parse::file(&expanded_tokens).map_err(|e| vec![e])?;
            return check::declarations_only(expanded_file).map_err(|mut errors| {
                odds::remap_errors(&mut errors, &replacements);
                errors
            });
        }
    }
    check::declarations_only(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregate_dependencies_reject_nested_cycles_before_execution() {
        for source in [
            "type A is struct { self: A; }; fn main() {}",
            "type A is struct { field: array<B>; }; type B is A; fn main() {}",
            "type A is string[chars: B]; type B is A; fn main() {}",
        ] {
            let diagnostics = check_all(source.as_bytes()).err().unwrap();
            assert!(
                diagnostics.iter().any(|d| d.code == "DependencyCycle"),
                "{source}: {diagnostics:?}"
            );
        }
    }

    #[test]
    fn aggregate_names_resolve_forward_and_reject_unknown_or_colliding_names() {
        let forward = "type R is struct { value: Later; }; type Later is int; fn main() {}";
        assert!(validate_declarations(forward.as_bytes()).is_ok());
        assert!(check_all(forward.as_bytes()).is_ok());
        let unknown = "type R is struct { value: Missing; }; fn main() {}";
        assert!(
            check_all(unknown.as_bytes())
                .err()
                .unwrap()
                .iter()
                .any(|d| d.code == "UnknownType")
        );
        let collision = "type R is enum { a }; fn R() {} fn main() {}";
        assert!(
            check_all(collision.as_bytes())
                .err()
                .unwrap()
                .iter()
                .any(|d| d.code == "DuplicateBinding")
        );
    }

    #[test]
    fn nested_aggregate_constraints_are_checked_without_panicking() {
        let constrained_array = "type R is struct { xs: array<int>[len: 1]; }; fn main() {}";
        validate_declarations(constrained_array.as_bytes())
            .expect("supported nested array constraint must validate");

        for source in [
            "type R is struct { x: int['a']; }; fn main() {}",
            "type R is struct { x: bool[1..3]; }; fn main() {}",
            "type R is struct { x: array<bool[1..3]>; }; fn main() {}",
        ] {
            let errors = validate_declarations(source.as_bytes()).err().unwrap();
            assert!(
                errors.iter().any(|e| e.code == "InvalidDeclaration"),
                "{source}: {errors:?}"
            );
        }
    }

    #[test]
    fn diagnostic_ties_compare_outer_then_inner_rank_before_code() {
        let error = |code, ranks: &[u32]| {
            let mut d = Span(10, 11).error(code, "").in_flow(true);
            d.set_ranks(ranks);
            d
        };
        let early = error(DiagnosticCode::MissingEvidence, &[0, 9]);
        let late = error(DiagnosticCode::ZeroDivisor, &[1, 0]);
        assert!(early.order() < late.order());
        assert!(error(DiagnosticCode::ConstraintViolation, &[0, 8]).order() < early.order());
        assert!(error(DiagnosticCode::ConstraintViolation, &[0, 9]).order() < early.order());
        assert!(
            Span(100, 101)
                .error(DiagnosticCode::InvalidDomain, "")
                .order()
                < early.order()
        );
    }
}
