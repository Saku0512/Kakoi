//! Browser-facing Kakoi checker and interpreter.
#![forbid(unsafe_code)]

use kakoi_core::{Diagnostic, Span, check_all, ir::RuntimeError, sampling::Choices};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

fn status(code: &str) -> u8 {
    match code {
        "UnsupportedCore" | "UnsupportedExtension" => 3,
        "ResourceLimit" => 4,
        "InternalError" => 5,
        _ => 1,
    }
}

fn prefix_at(source: &str, at: usize) -> &str {
    let mut end = at.min(source.len());
    while !source.is_char_boundary(end) {
        end -= 1;
    }
    &source[..end]
}

fn browser_offset(source: &str, at: usize) -> usize {
    prefix_at(source, at).encode_utf16().count()
}

fn position(source: &str, at: usize) -> (usize, usize) {
    let prefix = prefix_at(source, at);
    let line = prefix.bytes().filter(|byte| *byte == b'\n').count() + 1;
    let column = prefix
        .rsplit_once('\n')
        .map_or(prefix, |(_, line)| line)
        .chars()
        .count()
        + 1;
    (line, column)
}

fn diagnostic(source: &str, diagnostic: &Diagnostic) -> Value {
    let Span(start, end) = diagnostic.span;
    let (line, column) = position(source, start);
    json!({
        "code": diagnostic.code,
        "message": diagnostic.message,
        "phase": (diagnostic.phase != 0).then_some(diagnostic.phase),
        "span": {
            "start": browser_offset(source, start),
            "end": browser_offset(source, end),
        },
        "line": line,
        "column": column,
        "evidence": diagnostic.evidence.as_ref().map(|evidence| json!({
            "destination": evidence.destination,
            "expected": evidence.expected,
            "actual": evidence.actual,
        })),
        "related": diagnostic.related.iter().map(|related| {
            let (line, column) = position(source, related.span.0);
            json!({
                "message": related.message,
                "span": {
                    "start": browser_offset(source, related.span.0),
                    "end": browser_offset(source, related.span.1),
                },
                "line": line,
                "column": column,
            })
        }).collect::<Vec<_>>(),
    })
}

fn run_source(source: &str, seed: u32) -> Value {
    let program = match check_all(source.as_bytes()) {
        Ok(program) => program,
        Err(diagnostics) => {
            let code = diagnostics
                .first()
                .map_or("InternalError", |error| error.code);
            return json!({
                "ok": false,
                "status": status(code),
                "stdout": "",
                "diagnostics": diagnostics.iter()
                    .map(|error| diagnostic(source, error))
                    .collect::<Vec<_>>(),
                "runtimeError": null,
            });
        }
    };

    let mut output = Vec::new();
    let mut choices = Choices::from_seed(u64::from(seed));
    if let Err(error) = program.interpret_with(&mut output, &mut choices) {
        let runtime = error
            .get_ref()
            .and_then(|cause| cause.downcast_ref::<RuntimeError>());
        return json!({
            "ok": false,
            "status": runtime.map_or(5, RuntimeError::exit_status),
            "stdout": String::from_utf8_lossy(&output),
            "diagnostics": [],
            "runtimeError": runtime.map_or_else(
                || format!("Kakoi output error: {error}"),
                |cause| format!("Kakoi runtime error: {cause}"),
            ),
        });
    }

    json!({
        "ok": true,
        "status": 0,
        "stdout": String::from_utf8_lossy(&output),
        "diagnostics": [],
        "runtimeError": null,
    })
}

/// Compile and interpret one Kakoi program with a reproducible random seed.
#[wasm_bindgen]
pub fn run(source: &str, seed: u32) -> String {
    run_source(source, seed).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_a_program_and_reports_output() {
        let result = run_source("fn main(){print(40+2);}", 0);
        assert_eq!(result["ok"], true);
        assert_eq!(result["stdout"], "42\n");
    }

    #[test]
    fn reports_source_coordinates() {
        let result = run_source("fn main(){\n  print(missing);\n}", 0);
        assert_eq!(result["ok"], false);
        assert_eq!(result["diagnostics"][0]["code"], "UnknownName");
        assert_eq!(result["diagnostics"][0]["line"], 2);
        assert_eq!(result["diagnostics"][0]["column"], 9);
    }

    #[test]
    fn converts_utf8_spans_to_browser_offsets() {
        let source = "fn main(){print(\"日本語\", missing);}";
        let result = run_source(source, 0);
        let diagnostic = &result["diagnostics"][0];
        let expected = source.find("missing").unwrap();

        assert_eq!(diagnostic["column"], 24);
        assert_eq!(
            diagnostic["span"]["start"],
            browser_offset(source, expected)
        );
        assert_eq!(
            diagnostic["span"]["end"],
            browser_offset(source, expected + 7)
        );
    }
}
